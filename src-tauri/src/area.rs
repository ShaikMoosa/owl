//! Area selection (SMO-354): freeze a display, let the overlay pick a
//! rectangle, and publish the cropped pixels.
use crate::capture_ipc::{blob_root, new_asset_id, open_store};
use crate::capture_service::{CaptureFailure, publish_capture};
use crate::history_commands::{Library, warn_unrecorded};
use crate::show_main;
use owl_core::capture_state::{CaptureAsset, CaptureMachine};
use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};
use owl_core::geometry::{MonitorGeometry, MonitorLayout, PointI, RectI};
use owl_core::previous_area::{
    FallbackReason, PreviousAreaResolution, PreviousAreaStore, SavedArea,
};
#[cfg(windows)]
use owl_platform_windows::disable_window_transitions;
use owl_platform_windows::{
    CaptureOptions, CapturedImage, WindowGeometry, capture_display_with_options, list_monitors,
};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::ipc::Response;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindowBuilder,
};

pub mod window_pick;

pub const AREA_WINDOW: &str = "area";
/// Time for the main window to leave the screen before it is frozen.
const HIDE_SETTLE: Duration = Duration::from_millis(200);

/// The display under the overlay, as it was frozen.
struct Frozen {
    /// Tells this overlay from the ones before it.
    number: u64,
    monitor: MonitorGeometry,
    image: CapturedImage,
}

/// What the selection is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Capture,
    Text,
    /// The overlay with the mode bar, for either.
    AllInOne,
    /// One window rather than an area.
    Window,
}

/// The frozen display while the overlay is open.
#[derive(Default)]
pub struct AreaSession {
    frozen: Mutex<Option<Frozen>>,
    /// How many displays have been frozen.
    frozen_so_far: AtomicU64,
    /// The windows last offered to the picker, front first.
    windows: Mutex<Vec<WindowGeometry>>,
    /// Why the overlay is open, when it was not what was asked for.
    notice: Mutex<Option<&'static str>>,
    starting: AtomicBool,
    /// Owl was not on screen when text was asked for, so it stays that way.
    stay_hidden: AtomicBool,
    /// Owl was not on screen when the overlay was asked for.
    was_hidden: AtomicBool,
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

    fn offer(&self, windows: Vec<WindowGeometry>) {
        if let Ok(mut offered) = self.windows.lock() {
            *offered = windows;
        }
    }

    fn windows(&self) -> Vec<WindowGeometry> {
        self.windows
            .lock()
            .map(|windows| windows.clone())
            .unwrap_or_default()
    }

    /// Where the frozen display is among the others.
    fn display(&self) -> Option<RectI> {
        let frozen = self.frozen.lock().ok()?;
        frozen.as_ref().map(|frozen| frozen.monitor.bounds)
    }

    /// Freeze this picture under a new overlay.
    fn show(&self, monitor: MonitorGeometry, image: CapturedImage) -> Result<(), String> {
        let number = self.frozen_so_far.fetch_add(1, Ordering::SeqCst);
        *self.frozen.lock().map_err(|_| "area state unavailable")? = Some(Frozen {
            number,
            monitor,
            image,
        });
        Ok(())
    }

    /// Which overlay is up, to tell it from a later one.
    fn showing(&self) -> Option<u64> {
        self.frozen
            .lock()
            .ok()?
            .as_ref()
            .map(|frozen| frozen.number)
    }

    /// Take what was frozen, if overlay `number` is still the one up.
    fn take_shown(&self, number: u64) -> Option<Frozen> {
        self.frozen
            .lock()
            .ok()?
            .take_if(|frozen| frozen.number == number)
    }

    /// The selected pixels of the frozen display, which stays in place.
    pub fn cut(&self, selection: Selection) -> Result<CapturedImage, String> {
        let frozen = self.frozen.lock().map_err(|_| "area state unavailable")?;
        let frozen = frozen.as_ref().ok_or("no area capture is in progress")?;
        crop(&frozen.image, selection)
    }

    /// Text is being read from this overlay: a hidden Owl stays hidden.
    pub fn reading_text(&self) {
        if self.was_hidden.load(Ordering::SeqCst) {
            self.stay_hidden.store(true, Ordering::SeqCst);
        }
    }

    /// A capture is on its way, which Owl comes back to show.
    fn keeping_a_capture(&self) {
        self.stay_hidden.store(false, Ordering::SeqCst);
    }

    fn bring_back(&self, app: &AppHandle) {
        if !self.stay_hidden.swap(false, Ordering::SeqCst) {
            show_main(app);
        }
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
    if let Some(session) = app.try_state::<AreaSession>()
        && let Ok(mut frozen) = session.frozen.lock()
        && frozen.take().is_some()
    {
        session.bring_back(app);
        show_awaiting_editor(app, awaiting_editor(app));
    }
}

/// The empty editor this capture was started from, if it was.
fn awaiting_editor(app: &AppHandle) -> Option<String> {
    app.try_state::<crate::editor::Editors>()?.take_awaited()
}

/// Nothing came of it: put that editor back.
fn show_awaiting_editor(app: &AppHandle, label: Option<String>) {
    if let Some(window) = label.and_then(|label| app.get_webview_window(&label)) {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn saved_area(monitor: &MonitorGeometry, selection: Selection) -> SavedArea {
    SavedArea {
        monitor_id: monitor.id.clone(),
        physical: RectI::new(
            monitor.bounds.x + selection.x as i32,
            monitor.bounds.y + selection.y as i32,
            selection.width as i32,
            selection.height as i32,
        ),
    }
}

fn load_area(path: &Path) -> Option<SavedArea> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn save_area(path: &Path, area: &SavedArea) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let json = serde_json::to_vec(area).map_err(|error| error.to_string())?;
    std::fs::write(path, json).map_err(|error| error.to_string())
}

fn area_file(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|folder| folder.join("previous-area.json"))
        .map_err(|error| error.to_string())
}

/// What "Capture previous area" does with today's displays.
enum Plan {
    /// Take these pixels of this display, without an overlay.
    Recapture {
        monitor: MonitorGeometry,
        selection: Selection,
    },
    /// Open the overlay, saying why if an area was chosen before.
    Overlay(Option<&'static str>),
}

fn plan_previous(saved: Option<SavedArea>, monitors: Vec<MonitorGeometry>) -> Plan {
    let mut store = PreviousAreaStore::new();
    if let Some(saved) = saved {
        store.restore(saved);
    }
    let layout = MonitorLayout { monitors };
    match store.resolve(&layout) {
        PreviousAreaResolution::None => Plan::Overlay(None),
        PreviousAreaResolution::FallbackToArea { reason, .. } => {
            Plan::Overlay(Some(match reason {
                FallbackReason::DisplayDisconnected => {
                    "Your last area was on a display that is no longer connected"
                }
                FallbackReason::BoundsChanged => "Your last area no longer fits on that display",
            }))
        }
        PreviousAreaResolution::Recapture {
            monitor_id,
            physical_rect,
            ..
        } => match layout.monitors.into_iter().find(|m| m.id == monitor_id) {
            Some(monitor) => {
                // The frozen image starts at the display's own corner.
                let selection = Selection {
                    x: (physical_rect.x - monitor.bounds.x) as u32,
                    y: (physical_rect.y - monitor.bounds.y) as u32,
                    width: physical_rect.width as u32,
                    height: physical_rect.height as u32,
                };
                Plan::Recapture { monitor, selection }
            }
            None => Plan::Overlay(None),
        },
    }
}

fn monitor_under_cursor(app: &AppHandle) -> Result<MonitorGeometry, String> {
    let cursor = app.cursor_position().map_err(|error| error.to_string())?;
    let cursor = PointI::new(cursor.x as i32, cursor.y as i32);
    list_monitors()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|monitor| monitor.bounds.contains(cursor))
        .ok_or_else(|| "no display is under the cursor".into())
}

/// Take Owl off the screen and capture a display.
async fn freeze(
    app: &AppHandle,
    display_id: String,
    options: CaptureOptions,
) -> Result<CapturedImage, String> {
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
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(HIDE_SETTLE);
        capture_display_with_options(Some(&display_id), options).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("display capture task failed: {error}"))
    .and_then(|result| result)
}

/// Freeze the display under the cursor and open the selection overlay on it.
async fn select_area(
    app: &AppHandle,
    options: CaptureOptions,
    notice: Option<&'static str>,
    purpose: Purpose,
) -> Result<(), String> {
    let session = app.state::<AreaSession>();
    let on_screen = app
        .get_webview_window("main")
        .is_some_and(|window| window.is_visible().unwrap_or(true));
    session.was_hidden.store(!on_screen, Ordering::SeqCst);
    session
        .stay_hidden
        .store(purpose == Purpose::Text && !on_screen, Ordering::SeqCst);
    let monitor = monitor_under_cursor(app)?;
    let frozen = freeze(app, monitor.id.clone(), options).await;
    let bounds = monitor.bounds;
    let opened = frozen.and_then(|image| {
        session.show(monitor, image)?;
        *session
            .notice
            .lock()
            .map_err(|_| "area state unavailable")? = notice;
        open_overlay(app, bounds, purpose).map_err(|error| error.to_string())
    });
    if opened.is_err() {
        abandon(app);
        session.stay_hidden.store(false, Ordering::SeqCst);
        show_main(app);
    }
    opened
}

fn capture_options(
    include_cursor: Option<bool>,
    hide_desktop_icons: Option<bool>,
) -> CaptureOptions {
    CaptureOptions {
        include_cursor: include_cursor.unwrap_or(false),
        hide_desktop_icons: hide_desktop_icons.unwrap_or(false),
    }
}

#[tauri::command]
pub async fn begin_area_capture(
    app: AppHandle,
    include_cursor: Option<bool>,
    hide_desktop_icons: Option<bool>,
) -> Result<(), String> {
    start_area_capture(app, include_cursor, hide_desktop_icons)
        .await
        .map(|_| ())
}

/// Open the overlay to capture an area, unless a capture is already up or
/// starting. Whether this one was started.
pub(crate) async fn start_area_capture(
    app: AppHandle,
    include_cursor: Option<bool>,
    hide_desktop_icons: Option<bool>,
) -> Result<bool, String> {
    let session = app.state::<AreaSession>();
    let Some(_claim) = session.claim_start() else {
        return Ok(false);
    };
    if app.get_webview_window(AREA_WINDOW).is_some() {
        return Ok(false);
    }
    select_area(
        &app,
        capture_options(include_cursor, hide_desktop_icons),
        None,
        Purpose::Capture,
    )
    .await
    .map(|()| true)
}

/// Open the overlay to choose text to copy, not an area to keep.
#[tauri::command]
pub async fn begin_text_capture(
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
    select_area(&app, options, None, Purpose::Text).await
}

/// Open the overlay with the All-In-One mode bar.
#[tauri::command]
pub async fn begin_all_in_one(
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
    select_area(&app, options, None, Purpose::AllInOne).await
}

/// Capture the last chosen area again, or open the overlay if it cannot be.
#[tauri::command]
pub async fn capture_previous_area(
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
    let saved = load_area(&area_file(&app)?);
    let monitors = list_monitors().map_err(|error| error.to_string())?;
    match plan_previous(saved, monitors) {
        Plan::Overlay(notice) => select_area(&app, options, notice, Purpose::Capture).await,
        Plan::Recapture { monitor, selection } => {
            let frozen = freeze(&app, monitor.id, options).await;
            show_main(&app);
            publish(&app, frozen?, selection).await.map(|_| ())
        }
    }
}

/// Why the overlay opened in place of the previous area, if it did.
#[tauri::command]
pub fn area_notice(session: State<'_, AreaSession>) -> Option<&'static str> {
    session.notice.lock().ok().and_then(|notice| *notice)
}

fn open_overlay(
    app: &AppHandle,
    bounds: owl_core::geometry::RectI,
    purpose: Purpose,
) -> tauri::Result<()> {
    let page = match purpose {
        Purpose::Capture => "index.html#area",
        Purpose::Text => "index.html#area-text",
        Purpose::AllInOne => "index.html#area-all",
        Purpose::Window => "index.html#area-window",
    };
    let window = WebviewWindowBuilder::new(app, AREA_WINDOW, WebviewUrl::App(page.into()))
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
        let image = &frozen
            .as_ref()
            .ok_or("no area capture is in progress")?
            .image;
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

pub(crate) fn publish_selection(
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
/// `remember: false` leaves "Capture previous area" as it was.
#[tauri::command]
pub async fn finish_area_capture(
    app: AppHandle,
    selection: Option<Selection>,
    remember: Option<bool>,
) -> Result<(), String> {
    let frozen = app
        .state::<AreaSession>()
        .frozen
        .lock()
        .map_err(|_| "area state unavailable")?
        .take();
    let editor = close_overlay(&app, selection.is_some());
    let (Some(Frozen { monitor, image, .. }), Some(selection)) = (frozen, selection) else {
        show_awaiting_editor(&app, editor);
        return Ok(());
    };
    // Kept for "Capture previous area". Losing it costs only a drag, so a
    // failure to write it does not stop the capture.
    let chosen = crop(&image, selection).map(|cut| Selection {
        width: cut.width,
        height: cut.height,
        ..selection
    });
    if let Some(chosen) = chosen.ok().filter(|_| remember.unwrap_or(true))
        && let Err(error) =
            area_file(&app).and_then(|path| save_area(&path, &saved_area(&monitor, chosen)))
    {
        eprintln!("OWL_CAPTURE_WARNING could not remember the area: {error}");
    }
    deliver(&app, image, selection, editor).await
}

/// Take the overlay down and bring Owl back, once what was frozen has been
/// taken. Gives the empty editor this capture was started from.
fn close_overlay(app: &AppHandle, keeping: bool) -> Option<String> {
    let session = app.state::<AreaSession>();
    if let Some(window) = app.get_webview_window(AREA_WINDOW) {
        let _ = window.destroy();
    }
    if keeping {
        session.keeping_a_capture();
    }
    session.bring_back(app);
    awaiting_editor(app)
}

/// Publish what was captured, into the waiting editor if there is one.
async fn deliver(
    app: &AppHandle,
    image: CapturedImage,
    selection: Selection,
    editor: Option<String>,
) -> Result<(), String> {
    match (publish(app, image, selection).await?, editor) {
        (Some(hash), Some(label)) => match crate::editor::open_editor(app.clone(), hash).await {
            Ok(()) => {
                if let Some(window) = app.get_webview_window(&label) {
                    let _ = window.destroy();
                }
            }
            // The empty editor must not stay hidden.
            Err(error) => {
                show_awaiting_editor(app, Some(label));
                return Err(error);
            }
        },
        (_, editor) => show_awaiting_editor(app, editor),
    }
    Ok(())
}

/// Publish the selected pixels and tell the main window. Returns the capture's
/// name in the store, if there is one.
async fn publish(
    app: &AppHandle,
    image: CapturedImage,
    selection: Selection,
) -> Result<Option<String>, String> {
    let handle = app.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        publish_selection(&handle, crop(&image, selection)?)
    })
    .await
    .map_err(|error| format!("area capture task failed: {error}"))?;
    match outcome {
        Ok(asset) => {
            let hash = asset.output_hash.clone();
            app.emit("owl://captured", asset).map(|()| Some(hash))
        }
        Err(failure) => app.emit("owl://capture-failed", failure).map(|()| None),
    }
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::geometry::Dpi;

    /// 3x2 image whose red channel is the pixel index.
    fn image() -> CapturedImage {
        CapturedImage {
            width: 3,
            height: 2,
            rgba: (0..6).flat_map(|index| [index, 0, 0, 255]).collect(),
        }
    }

    fn reds(image: &CapturedImage) -> Vec<u8> {
        image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[0])
            .collect()
    }

    #[test]
    fn a_result_for_an_overlay_that_has_closed_is_not_taken() {
        let session = AreaSession::default();
        assert_eq!(session.showing(), None);
        session.show(display("one", 0, 1920), image()).unwrap();
        let first = session.showing().unwrap();
        // Cancelled, and another capture started.
        session.frozen.lock().unwrap().take();
        assert!(session.take_shown(first).is_none());
        session.show(display("one", 0, 1920), image()).unwrap();
        assert!(session.take_shown(first).is_none());
        // The newer overlay is untouched, and its own result is taken once.
        let second = session.showing().unwrap();
        assert!(session.take_shown(second).is_some());
        assert!(session.take_shown(second).is_none());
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

    fn temp_folder() -> tempfile::TempDir {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-area");
        std::fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }

    fn display(id: &str, x: i32, width: i32) -> MonitorGeometry {
        MonitorGeometry {
            id: id.into(),
            device_name: id.into(),
            bounds: RectI::new(x, 0, width, 1080),
            work_area: RectI::new(x, 0, width, 1040),
            dpi: Dpi::new(96, 96),
            refresh_hz: None,
            primary: x == 0,
        }
    }

    /// Chosen on a display to the left of the main one.
    fn chosen() -> SavedArea {
        saved_area(
            &display("win:left", -1920, 1920),
            Selection {
                x: 1000,
                y: 100,
                width: 640,
                height: 360,
            },
        )
    }

    #[test]
    fn the_chosen_area_comes_back_as_the_same_pixels_of_that_display() {
        let dir = temp_folder();
        let path = dir.path().join("previous-area.json");
        assert_eq!(load_area(&path), None);
        save_area(&path, &chosen()).unwrap();
        let loaded = load_area(&path);
        assert_eq!(loaded, Some(chosen()));
        let monitors = vec![
            display("win:main", 0, 2560),
            display("win:left", -1920, 1920),
        ];
        let Plan::Recapture { monitor, selection } = plan_previous(loaded, monitors) else {
            panic!("expected a recapture");
        };
        assert_eq!(monitor.id, "win:left");
        assert_eq!(
            (selection.x, selection.y, selection.width, selection.height),
            (1000, 100, 640, 360)
        );
    }

    #[test]
    fn a_missing_or_smaller_display_asks_for_a_new_area() {
        let gone = plan_previous(Some(chosen()), vec![display("win:main", 0, 2560)]);
        assert!(matches!(
            gone,
            Plan::Overlay(Some(
                "Your last area was on a display that is no longer connected"
            ))
        ));
        let smaller = plan_previous(Some(chosen()), vec![display("win:left", -800, 800)]);
        assert!(matches!(
            smaller,
            Plan::Overlay(Some("Your last area no longer fits on that display"))
        ));
        assert!(matches!(plan_previous(None, vec![]), Plan::Overlay(None)));
    }

    #[test]
    fn a_damaged_file_is_as_if_nothing_was_chosen() {
        let dir = temp_folder();
        let path = dir.path().join("previous-area.json");
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(load_area(&path), None);
    }

    #[test]
    fn text_read_from_the_bar_keeps_a_hidden_owl_hidden_until_there_is_a_capture() {
        let session = AreaSession::default();
        let hidden = || session.stay_hidden.load(Ordering::SeqCst);
        session.reading_text();
        assert!(!hidden(), "Owl was on screen");
        session.was_hidden.store(true, Ordering::SeqCst);
        session.reading_text();
        assert!(hidden());
        session.keeping_a_capture();
        assert!(!hidden(), "a capture is shown in Owl");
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
