//! Area selection (SMO-354): freeze a display, let the overlay pick a
//! rectangle, and publish the cropped pixels.
use crate::capture_ipc::{blob_root, new_asset_id, open_store};
use crate::capture_service::{CaptureFailure, publish_capture};
use crate::history_commands::{Library, warn_unrecorded};
use crate::show_main;
use owl_core::capture_state::{CaptureAsset, CaptureMachine};
use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};
use owl_core::geometry::PointI;
#[cfg(windows)]
use owl_platform_windows::disable_window_transitions;
use owl_platform_windows::{
    CaptureOptions, CapturedImage, capture_display_with_options, list_monitors,
};
use serde::Deserialize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::ipc::Response;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindowBuilder,
};

pub const AREA_WINDOW: &str = "area";
/// Time for the main window to leave the screen before it is frozen.
const HIDE_SETTLE: Duration = Duration::from_millis(200);

/// The frozen display while the overlay is open.
#[derive(Default)]
pub struct AreaSession {
    frozen: Mutex<Option<CapturedImage>>,
    starting: AtomicBool,
}

/// Held while an overlay is being opened; released on drop.
pub struct StartClaim<'a>(&'a AtomicBool);

impl Drop for StartClaim<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl AreaSession {
    /// The overlay window only exists once the display has been frozen, so a
    /// second start in that gap has to be refused here.
    pub fn claim_start(&self) -> Option<StartClaim<'_>> {
        (!self.starting.swap(true, Ordering::SeqCst)).then(|| StartClaim(&self.starting))
    }
}

/// A selection in the frozen image's physical pixels.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Selection {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Copy the selected pixels; the selection is clipped to the image.
pub fn crop(image: &CapturedImage, selection: Selection) -> Result<CapturedImage, String> {
    let width = selection.width.min(image.width.saturating_sub(selection.x));
    let height = selection
        .height
        .min(image.height.saturating_sub(selection.y));
    if width == 0 || height == 0 {
        return Err("the selected area is empty".into());
    }
    let stride = image.width as usize * 4;
    let row_bytes = width as usize * 4;
    let mut rgba = Vec::with_capacity(row_bytes * height as usize);
    for row in selection.y..selection.y + height {
        let start = row as usize * stride + selection.x as usize * 4;
        let pixels = image
            .rgba
            .get(start..start + row_bytes)
            .ok_or("the frozen image is shorter than its dimensions")?;
        rgba.extend_from_slice(pixels);
    }
    Ok(CapturedImage {
        width,
        height,
        rgba,
    })
}

/// Forget the frozen image and bring Owl back.
pub fn abandon(app: &AppHandle) {
    if let Some(session) = app.try_state::<AreaSession>() {
        if let Ok(mut frozen) = session.frozen.lock() {
            if frozen.take().is_some() {
                show_main(app);
            }
        }
    }
}

/// Freeze the display under the cursor and open the selection overlay on it.
#[tauri::command]
pub async fn begin_area_capture(
    app: AppHandle,
    include_cursor: Option<bool>,
    hide_desktop_icons: Option<bool>,
) -> Result<(), String> {
    let session = app.state::<AreaSession>();
    let Some(_claim) = session.claim_start() else {
        return Ok(());
    };
    if app.get_webview_window(AREA_WINDOW).is_some() {
        return Ok(());
    }
    let cursor = app.cursor_position().map_err(|error| error.to_string())?;
    let cursor = PointI::new(cursor.x as i32, cursor.y as i32);
    let monitor = list_monitors()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|monitor| monitor.bounds.contains(cursor))
        .ok_or("no display is under the cursor")?;
    let options = CaptureOptions {
        include_cursor: include_cursor.unwrap_or(false),
        hide_desktop_icons: hide_desktop_icons.unwrap_or(false),
    };
    if let Some(window) = app.get_webview_window("main") {
        // Without this Owl is still fading out when the display is frozen. If
        // it fails the capture still works, so the error is only logged.
        #[cfg(windows)]
        if let Err(error) = window
            .hwnd()
            .map_err(|error| error.to_string())
            .and_then(|hwnd| {
                disable_window_transitions(hwnd.0 as isize).map_err(|error| error.to_string())
            })
        {
            eprintln!("OWL_CAPTURE_WARNING {error}");
        }
        let _ = window.hide();
    }
    let display_id = monitor.id.clone();
    let frozen = tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(HIDE_SETTLE);
        capture_display_with_options(Some(&display_id), options).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("display capture task failed: {error}"))
    .and_then(|result| result);
    let opened = frozen.and_then(|image| {
        *session
            .frozen
            .lock()
            .map_err(|_| "area state unavailable")? = Some(image);
        open_overlay(&app, monitor.bounds).map_err(|error| error.to_string())
    });
    if opened.is_err() {
        abandon(&app);
        show_main(&app);
    }
    opened
}

fn open_overlay(app: &AppHandle, bounds: owl_core::geometry::RectI) -> tauri::Result<()> {
    let window =
        WebviewWindowBuilder::new(app, AREA_WINDOW, WebviewUrl::App("index.html#area".into()))
            .title("Owl area selection")
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .visible(false)
            .build()?;
    window.set_position(PhysicalPosition::new(bounds.x, bounds.y))?;
    window.set_size(PhysicalSize::new(bounds.width, bounds.height))?;
    window.set_fullscreen(true)?;
    window.show()?;
    window.set_focus()
}

/// The frozen display as PNG, for the overlay to draw.
#[tauri::command]
pub async fn area_backdrop(session: State<'_, AreaSession>) -> Result<Response, String> {
    let (width, height, rgba) = {
        let frozen = session
            .frozen
            .lock()
            .map_err(|_| "area state unavailable")?;
        let image = frozen.as_ref().ok_or("no area capture is in progress")?;
        (image.width, image.height, image.rgba.clone())
    };
    let png = tauri::async_runtime::spawn_blocking(move || {
        let raw = RawImage::new(width, height, rgba).map_err(|error| error.to_string())?;
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        encode_still(&raw, &options)
            .map(|encoded| encoded.bytes)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("backdrop task failed: {error}"))??;
    Ok(Response::new(png))
}

fn publish_selection(
    app: &AppHandle,
    image: CapturedImage,
) -> Result<CaptureAsset, CaptureFailure> {
    let store = open_store(blob_root(app)?)?;
    let started = Instant::now();
    let now_ms = move || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut machine = CaptureMachine::new(0);
    machine
        .begin_selection(now_ms())
        .and_then(|()| machine.confirm_selection(now_ms()))
        .map_err(|error| error.to_string())?;
    Library::of(app)?.publish(
        |message| warn_unrecorded(app, message),
        || publish_capture(&store, &mut machine, image, new_asset_id(), &now_ms),
    )
}

/// Close the overlay. With a selection, publish it and tell the main window.
#[tauri::command]
pub async fn finish_area_capture(
    app: AppHandle,
    selection: Option<Selection>,
) -> Result<(), String> {
    let frozen = app
        .state::<AreaSession>()
        .frozen
        .lock()
        .map_err(|_| "area state unavailable")?
        .take();
    if let Some(window) = app.get_webview_window(AREA_WINDOW) {
        let _ = window.destroy();
    }
    show_main(&app);
    let (Some(image), Some(selection)) = (frozen, selection) else {
        return Ok(());
    };
    let handle = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        publish_selection(&handle, crop(&image, selection)?)
    })
    .await
    .map_err(|error| format!("area capture task failed: {error}"))?;
    match outcome {
        Ok(asset) => app.emit("owl://captured", asset),
        Err(failure) => app.emit("owl://capture-failed", failure),
    }
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3x2 image whose red channel is the pixel index.
    fn image() -> CapturedImage {
        CapturedImage {
            width: 3,
            height: 2,
            rgba: (0..6).flat_map(|index| [index, 0, 0, 255]).collect(),
        }
    }

    fn reds(image: &CapturedImage) -> Vec<u8> {
        image.rgba.chunks_exact(4).map(|pixel| pixel[0]).collect()
    }

    #[test]
    fn crop_takes_exactly_the_selected_pixels() {
        let cropped = crop(
            &image(),
            Selection {
                x: 1,
                y: 0,
                width: 2,
                height: 2,
            },
        )
        .unwrap();
        assert_eq!((cropped.width, cropped.height), (2, 2));
        assert_eq!(reds(&cropped), vec![1, 2, 4, 5]);
    }

    #[test]
    fn crop_clips_to_the_image_and_rejects_empty_selections() {
        let clipped = crop(
            &image(),
            Selection {
                x: 2,
                y: 1,
                width: 9,
                height: 9,
            },
        )
        .unwrap();
        assert_eq!(reds(&clipped), vec![5]);
        assert!(
            crop(
                &image(),
                Selection {
                    x: 3,
                    y: 0,
                    width: 1,
                    height: 1
                }
            )
            .is_err()
        );
        assert!(
            crop(
                &image(),
                Selection {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 1
                }
            )
            .is_err()
        );
    }

    #[test]
    fn a_second_start_is_refused_until_the_first_finishes() {
        let session = AreaSession::default();
        let first = session.claim_start();
        assert!(first.is_some());
        assert!(session.claim_start().is_none());
        drop(first);
        assert!(session.claim_start().is_some());
    }
}
