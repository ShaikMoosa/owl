//! Picking one window to capture (SMO-355).
use super::{
    AREA_WINDOW, AreaSession, Purpose, Selection, capture_options, close_overlay, deliver,
    select_area,
};
use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};
use owl_core::geometry::RectI;
use owl_platform_windows::{WindowGeometry, capture_window, list_windows, window_icon};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

/// A window as the overlay offers it, measured in the frozen image's pixels.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowChoice {
    id: usize,
    title: String,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    /// The window's icon as PNG, if it has one.
    icon: Option<Vec<u8>>,
}

/// The windows with something on this display, front first. Each comes with its
/// place in the whole list, which is the name the overlay knows it by, and its
/// position measured from the display's corner.
fn on_display(windows: &[WindowGeometry], display: RectI) -> Vec<(usize, RectI)> {
    windows
        .iter()
        .enumerate()
        .filter(|(_, window)| window.bounds.intersection(&display).is_some())
        .map(|(id, window)| {
            let bounds = window.bounds;
            let moved = RectI::new(
                bounds.x - display.x,
                bounds.y - display.y,
                bounds.width,
                bounds.height,
            );
            (id, moved)
        })
        .collect()
}

fn icon_png(handle: isize) -> Option<Vec<u8>> {
    let picture = window_icon(handle)?;
    let raw = RawImage::new(picture.width, picture.height, picture.rgba).ok()?;
    let mut options = EncodeOptions::new(OutputFormat::Png);
    options.max_thumbnail_edge = 0;
    encode_still(&raw, &options)
        .ok()
        .map(|encoded| encoded.bytes)
}

/// Open the overlay to capture one window.
#[tauri::command]
pub async fn begin_window_capture(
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
    let options = capture_options(include_cursor, hide_desktop_icons);
    select_area(&app, options, None, Purpose::Window).await
}

/// The windows the overlay can offer on the display it covers.
#[tauri::command]
pub async fn area_windows(session: State<'_, AreaSession>) -> Result<Vec<WindowChoice>, String> {
    let display = session.display().ok_or("no area capture is in progress")?;
    // Owl's own windows are never listed, so the overlay is not among them.
    let (windows, choices) = tauri::async_runtime::spawn_blocking(move || {
        let windows = list_windows().map_err(|error| error.to_string())?;
        let choices = on_display(&windows, display)
            .into_iter()
            .map(|(id, bounds)| WindowChoice {
                id,
                title: windows[id].title.clone(),
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
                icon: windows[id].icon_handle.and_then(icon_png),
            })
            .collect::<Vec<_>>();
        Ok::<_, String>((windows, choices))
    })
    .await
    .map_err(|error| format!("window list task failed: {error}"))??;
    session.offer(windows);
    Ok(choices)
}

/// Capture the picked window. On an error the overlay stays, for another pick.
#[tauri::command]
pub async fn capture_area_window(app: AppHandle, id: usize) -> Result<(), String> {
    let session = app.state::<AreaSession>();
    let (hwnd, process_id) = session
        .windows()
        .get(id)
        .map(|window| (window.hwnd, window.process_id))
        .ok_or("that window is not in this capture")?;
    let shown = session.showing().ok_or("no area capture is in progress")?;
    let image = tauri::async_runtime::spawn_blocking(move || {
        capture_window(hwnd, process_id).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("window capture task failed: {error}"))??;
    // A slow window can finish after Esc, or after another overlay has opened.
    if session.take_shown(shown).is_none() {
        return Ok(());
    }
    let editor = close_overlay(&app, true);
    let whole = Selection {
        x: 0,
        y: 0,
        width: image.width,
        height: image.height,
    };
    deliver(&app, image, whole, editor).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(x: i32, y: i32, width: i32, height: i32) -> WindowGeometry {
        WindowGeometry {
            hwnd: 1,
            title: "A window".into(),
            class_name: "Test".into(),
            owner_hwnd: None,
            bounds: RectI::new(x, y, width, height),
            z_order: 0,
            visible: true,
            minimized: false,
            process_id: 7,
            icon_handle: None,
        }
    }

    #[test]
    fn windows_on_the_frozen_display_are_offered_from_its_corner() {
        // The display is to the left of the main one.
        let display = RectI::new(-1920, 0, 1920, 1080);
        let windows = [
            window(100, 100, 800, 600),
            window(-1900, 50, 800, 600),
            // Spans both displays.
            window(-200, 10, 500, 300),
            // Only touches the shared edge.
            window(0, 0, 400, 400),
        ];
        assert_eq!(
            on_display(&windows, display),
            [
                (1, RectI::new(20, 50, 800, 600)),
                (2, RectI::new(1720, 10, 500, 300)),
            ]
        );
    }
}
