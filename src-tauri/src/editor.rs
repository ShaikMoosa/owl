//! The Annotate editor window (SMO-382, SMO-383): opening it, and drawing its
//! shapes into a copy of the capture for Copy and Save as (PNG, JPEG or WebP).
//! The stored capture is only ever read.
pub mod draft_commands;
pub mod project_commands;

use crate::capture_ipc::{blob_root, read_png_blocking};
use crate::delivery;
use crate::text::{CopyOrder, TextResult, read_png_and_copy};
use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, decode_still, encode_still};
use owl_core::image_compose::draw_annotations;
use owl_core::image_transform::{Frame, apply_frame};
use owl_core::owl_project::Project;
use owl_core::scene::Scene;
use owl_core::vector_shapes::VectorShape;
use owl_platform_windows::{MAX_CAPTURE_PIXELS, clipboard};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::{
    AppHandle, Manager, Runtime, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};

/// A counter is sent as a circle and its digit strokes, so this is not marks.
const MAX_SHAPES: usize = 2000;

pub use draft_commands::offer_recovery;
pub use project_commands::{open_empty_editor, open_failed, open_project_path};

/// What one editor window is working on.
#[derive(Debug, Default, Clone)]
struct Session {
    /// The capture's bytes, kept so Copy and Save still work after History
    /// deletes it.
    capture: Option<Arc<[u8]>>,
    /// The capture's name in the store.
    output_hash: Option<String>,
    /// The project file Save writes to, and the project's name.
    path: Option<PathBuf>,
    name: Option<String>,
    /// What the window starts with.
    scene: Option<Scene>,
    zoom: Option<f32>,
    /// What it starts with is in no file: recovered, or its original replaced.
    unsaved: bool,
    /// A project whose original is gone.
    missing: Option<Box<Project>>,
    /// Why nothing could be opened.
    error: Option<String>,
    /// The folder this window's drawing is autosaved in.
    draft: Option<String>,
}

/// What open editors are working on, and why Owl should end once the last of
/// them closes.
#[derive(Default)]
pub struct Editors {
    /// By window label.
    sessions: Mutex<HashMap<String, Session>>,
    /// The empty editor waiting for an area capture to open.
    capturing: Mutex<Option<String>>,
    quitting: AtomicBool,
    main_closed: AtomicBool,
}

impl Editors {
    fn sessions(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start(&self, label: &str, session: Session) {
        self.sessions().insert(label.into(), session);
    }

    fn session(&self, label: &str) -> Session {
        self.sessions().get(label).cloned().unwrap_or_default()
    }

    /// The window working on the project file at `path`, if one is.
    fn holding(&self, path: &Path) -> Option<String> {
        // Resolved, so another spelling of the name is the same file.
        let resolve = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
        let wanted = resolve(path);
        // Taken out first: the disk is not read while every window waits.
        let held: Vec<(String, PathBuf)> = self
            .sessions()
            .iter()
            .filter_map(|(label, session)| Some((label.clone(), session.path.clone()?)))
            .collect();
        held.into_iter()
            .find(|(_, held)| resolve(held) == wanted)
            .map(|(label, _)| label)
    }

    fn change(&self, label: &str, change: impl FnOnce(&mut Session)) {
        change(self.sessions().entry(label.into()).or_default());
    }

    fn held(&self, label: &str) -> Option<Arc<[u8]>> {
        self.sessions().get(label).and_then(|s| s.capture.clone())
    }

    fn release(&self, label: &str) {
        self.sessions().remove(label);
    }

    fn await_capture(&self, label: Option<String>) {
        *self
            .capturing
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = label;
    }

    /// The empty editor an area capture was started from, if any; asked once.
    pub fn take_awaited(&self) -> Option<String> {
        self.capturing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    fn request_quit(&self) {
        self.quitting.store(true, Ordering::SeqCst);
    }

    fn keep_open(&self) {
        self.quitting.store(false, Ordering::SeqCst);
    }

    fn close_main(&self) {
        self.main_closed.store(true, Ordering::SeqCst);
    }

    /// Owl's window is wanted again.
    pub fn reopen(&self) {
        self.keep_open();
        self.main_closed.store(false, Ordering::SeqCst);
    }

    /// Asked when the last editor has gone.
    fn should_exit(&self, main_visible: bool) -> bool {
        self.quitting.load(Ordering::SeqCst)
            || (self.main_closed.load(Ordering::SeqCst) && !main_visible)
    }
}

/// The bytes an editor opened, or the stored ones if it holds none.
fn capture_png(
    held: Option<Arc<[u8]>>,
    root: PathBuf,
    output_hash: String,
) -> Result<Vec<u8>, String> {
    match held {
        Some(png) => Ok(png.to_vec()),
        None => read_png_blocking(root, output_hash),
    }
}

/// JPEG has no transparency, so the clear corners of a free turn become white.
fn flatten_on_white(image: &mut RawImage) {
    for pixel in image.rgba_mut().as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            let mixed = u32::from(*channel) * alpha + 255 * (255 - alpha);
            *channel = ((mixed + 127) / 255) as u8;
        }
        pixel[3] = 255;
    }
}

/// The capture with `shapes` drawn over it, bottom-most first, then framed, as
/// a file of `format`. `quality` is JPEG's; PNG and WebP keep every pixel.
pub(crate) fn export_capture(
    png: Vec<u8>,
    shapes: &[VectorShape],
    frame: &Frame,
    format: OutputFormat,
    quality: Option<u8>,
) -> Result<Vec<u8>, String> {
    if shapes.len() > MAX_SHAPES {
        return Err(format!("a capture can hold at most {MAX_SHAPES} shapes"));
    }
    if format == OutputFormat::Png && shapes.is_empty() && frame.is_identity() {
        return Ok(png);
    }
    let image = decode_still(&png, OutputFormat::Png, MAX_CAPTURE_PIXELS)
        .map_err(|error| error.to_string())?;
    let mut canvas =
        RawImage::new(image.width, image.height, image.rgba).map_err(|error| error.to_string())?;
    draw_annotations(&mut canvas, shapes)?;
    // Framed last, so a redaction is already in the pixels that get moved.
    let mut canvas = apply_frame(canvas, frame).map_err(|error| error.to_string())?;
    if format == OutputFormat::Jpeg {
        flatten_on_white(&mut canvas);
    }
    let mut options = EncodeOptions::new(format);
    options.jpeg_quality = quality.or(options.jpeg_quality);
    options.max_thumbnail_edge = 0;
    encode_still(&canvas, &options)
        .map(|encoded| encoded.bytes)
        .map_err(|error| error.to_string())
}

/// [`export_capture`] as the clipboard wants it.
fn annotate_png(png: Vec<u8>, shapes: &[VectorShape], frame: &Frame) -> Result<Vec<u8>, String> {
    export_capture(png, shapes, frame, OutputFormat::Png, None)
}

/// One editor per capture. The hash also goes into the page address, so only
/// a plain hash is accepted.
fn window_label(output_hash: &str) -> Result<String, String> {
    if output_hash.is_empty()
        || output_hash.len() > 128
        || !output_hash.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("that is not a capture".into());
    }
    Ok(format!("editor-{output_hash}"))
}

fn is_editor(label: &str) -> bool {
    label.starts_with("editor-")
}

pub(crate) fn any_open<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.webview_windows().keys().any(|label| is_editor(label))
}

/// Quit Owl. An editor with unsaved drawings asks first, and Owl ends when the
/// last editor has closed.
pub fn quit<R: Runtime>(app: &AppHandle<R>) {
    if !any_open(app) {
        app.exit(0);
        return;
    }
    app.state::<Editors>().request_quit();
    for (label, window) in app.webview_windows() {
        if is_editor(&label) {
            let _ = window.unminimize();
            let _ = window.set_focus();
            let _ = window.close();
        }
    }
}

pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let app = window.app_handle();
    match event {
        // With an editor open, closing Owl's window would not end the app, so
        // it is hidden and Owl ends when the last editor closes.
        WindowEvent::CloseRequested { api, .. } if window.label() == "main" && any_open(app) => {
            api.prevent_close();
            app.state::<Editors>().close_main();
            let _ = window.hide();
        }
        WindowEvent::Destroyed if is_editor(window.label()) => {
            let editors = app.state::<Editors>();
            editors.release(window.label());
            let others = app
                .webview_windows()
                .keys()
                .any(|label| is_editor(label) && label != window.label());
            if others {
                return;
            }
            let main_visible = app
                .get_webview_window("main")
                .is_some_and(|main| main.is_visible().unwrap_or(true));
            if editors.should_exit(main_visible) {
                app.exit(0);
            } else {
                editors.reopen();
            }
        }
        _ => {}
    }
}

/// The user backed out of closing an editor, so Owl is no longer quitting.
#[tauri::command]
pub fn keep_open(editors: State<'_, Editors>) {
    editors.keep_open();
}

/// Open the editor on a capture, or bring its open editor forward.
#[tauri::command]
pub async fn open_editor(app: AppHandle, output_hash: String) -> Result<(), String> {
    let label = window_label(&output_hash)?;
    if let Some(window) = app.get_webview_window(&label) {
        return window
            .unminimize()
            .and_then(|()| window.set_focus())
            .map_err(|error| error.to_string());
    }
    // Kept for Copy and Save as, which must still work after the capture is
    // deleted from History. If it can't be read, the editor says so itself.
    let root = blob_root(&app)?;
    let hash = output_hash.clone();
    let read = tauri::async_runtime::spawn_blocking(move || read_png_blocking(root, hash))
        .await
        .map_err(|error| format!("could not open the editor: {error}"))?;
    let session = Session {
        capture: read.ok().map(Into::into),
        output_hash: Some(output_hash.clone()),
        ..Session::default()
    };
    show_editor(&app, &label, &output_hash, session)
}

/// Build the editor window `label` for `session`; `shows` goes in its address.
fn show_editor<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    shows: &str,
    session: Session,
) -> Result<(), String> {
    let editors = app.state::<Editors>();
    editors.keep_open();
    editors.start(label, session);
    let page = format!("index.html#annotate={shows}");
    let built = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .title("Owl Annotate")
        .inner_size(1240.0, 780.0)
        .min_inner_size(960.0, 600.0)
        .prevent_overflow()
        .center()
        // The design draws its own title bar.
        .decorations(false)
        .build();
    match built {
        Ok(_) => Ok(()),
        // A second request for the same capture arrived while the first was
        // still reading it: the one editor, and what it holds, serves both.
        Err(_) if app.get_webview_window(label).is_some() => Ok(()),
        Err(error) => {
            editors.release(label);
            Err(format!("could not open the editor: {error}"))
        }
    }
}

/// Put the annotated capture on the clipboard.
#[tauri::command]
pub async fn copy_annotated(
    app: AppHandle,
    window: WebviewWindow,
    output_hash: String,
    shapes: Vec<VectorShape>,
    frame: Option<Frame>,
) -> Result<(), String> {
    let root = blob_root(&app)?;
    let held = app.state::<Editors>().held(window.label());
    window_label(&output_hash)?;
    #[cfg(windows)]
    let owner = window.hwnd().map_err(|error| error.to_string())?.0 as isize;
    #[cfg(not(windows))]
    let owner = {
        let _ = window;
        0
    };
    // Claimed now, so a text read still running cannot replace the picture.
    let request = app.state::<CopyOrder>().request();
    tauri::async_runtime::spawn_blocking(move || {
        let frame = frame.unwrap_or_default();
        let png = annotate_png(capture_png(held, root, output_hash)?, &shapes, &frame)?;
        let payload = delivery::clipboard_payload(png)?;
        request.copy(|| {
            clipboard::copy_image(owner, &payload.dib_v5, &payload.png)
                .map_err(|error| error.to_string())
        })
    })
    .await
    .map_err(|error| format!("copy task failed: {error}"))?
}

/// Read the annotated capture and copy what it says. It reads what would be
/// exported, so words under a redaction stay unread.
#[tauri::command]
pub async fn read_annotated_text(
    app: AppHandle,
    window: WebviewWindow,
    output_hash: String,
    shapes: Vec<VectorShape>,
    frame: Option<Frame>,
) -> Result<TextResult, String> {
    let root = blob_root(&app)?;
    let held = app.state::<Editors>().held(window.label());
    window_label(&output_hash)?;
    read_png_and_copy(&window, &app, move || {
        let png = capture_png(held, root, output_hash)?;
        annotate_png(png, &shapes, &frame.unwrap_or_default())
    })
    .await
}

/// Save the annotated capture as a new file in Pictures/Owl and return its path.
#[tauri::command]
pub async fn save_annotated(
    window: WebviewWindow,
    output_hash: String,
    shapes: Vec<VectorShape>,
    name: String,
    frame: Option<Frame>,
    format: Option<OutputFormat>,
    quality: Option<u8>,
) -> Result<String, String> {
    let app = window.app_handle().clone();
    let root = blob_root(&app)?;
    let directory = app
        .path()
        .picture_dir()
        .map_err(|error| format!("could not locate the Pictures folder: {error}"))?
        .join("Owl");
    let held = app.state::<Editors>().held(window.label());
    window_label(&output_hash)?;
    tauri::async_runtime::spawn_blocking(move || {
        let format = format.unwrap_or(OutputFormat::Png);
        let file = export_capture(
            capture_png(held, root, output_hash)?,
            &shapes,
            &frame.unwrap_or_default(),
            format,
            quality,
        )?;
        delivery::save_named(&directory, name, format, &file).map(|path| path.display().to_string())
    })
    .await
    .map_err(|error| format!("save task failed: {error}"))?
}

#[cfg(all(test, windows))]
mod recovery_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::codec::{EncodeOptions, RawImage, encode_still};
    use owl_core::color_style::{AnnotationStyle, RgbaColor};
    use owl_core::geometry::PointI;
    use owl_core::vector_shapes::{VectorShapeKind, from_drag};

    fn black_png() -> Vec<u8> {
        let raw = RawImage::new(16, 16, [0, 0, 0, 255].repeat(256)).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        encode_still(&raw, &options).unwrap().bytes
    }

    fn white_box() -> VectorShape {
        let white = RgbaColor {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        };
        from_drag(
            "box",
            VectorShapeKind::Rectangle { corner_radius: 0 },
            PointI::new(2, 2),
            PointI::new(12, 12),
            AnnotationStyle {
                stroke: white,
                fill: None,
                stroke_width: 1,
                opacity: 100,
            },
        )
        .unwrap()
    }

    #[test]
    fn shapes_are_drawn_into_a_copy_of_the_capture() {
        let original = black_png();
        let annotated = annotate_png(original.clone(), &[white_box()], &Frame::default()).unwrap();
        let image = decode_still(&annotated, OutputFormat::Png, MAX_CAPTURE_PIXELS).unwrap();
        assert_eq!((image.width, image.height), (16, 16));
        assert_eq!(&image.rgba[(2 * 16 + 2) * 4..][..4], &[255, 255, 255, 255]);
        assert_eq!(&image.rgba[..4], &[0, 0, 0, 255]);
        assert_eq!(original, black_png());
    }

    #[test]
    fn a_capture_without_shapes_is_passed_through_untouched() {
        assert_eq!(
            annotate_png(black_png(), &[], &Frame::default()).unwrap(),
            black_png()
        );
    }

    fn decoded(bytes: &[u8], format: OutputFormat) -> owl_core::codec::DecodedStill {
        decode_still(bytes, format, MAX_CAPTURE_PIXELS).unwrap()
    }

    #[test]
    fn a_capture_can_be_exported_as_jpeg_or_webp() {
        for format in [OutputFormat::Jpeg, OutputFormat::Webp] {
            let file = export_capture(black_png(), &[white_box()], &Frame::default(), format, None)
                .unwrap();
            let image = decoded(&file, format);
            assert_eq!((image.width, image.height), (16, 16), "{format:?}");
            assert!(image.rgba[(2 * 16 + 2) * 4] > 200, "{format:?}");
            assert!(image.rgba[0] < 40, "{format:?}");
        }
    }

    /// Only a PNG export of an untouched capture is the stored file as it is.
    #[test]
    fn an_untouched_capture_is_re_encoded_for_another_format() {
        for format in [OutputFormat::Jpeg, OutputFormat::Webp] {
            let file = export_capture(black_png(), &[], &Frame::default(), format, None).unwrap();
            assert_eq!(decoded(&file, format).width, 16, "{format:?}");
        }
    }

    #[test]
    fn the_clear_corners_of_a_turned_capture_are_white_in_a_jpeg() {
        let turned: Frame = serde_json::from_value(serde_json::json!({ "angle": 45 })).unwrap();
        let file = export_capture(black_png(), &[], &turned, OutputFormat::Jpeg, None).unwrap();
        let image = decoded(&file, OutputFormat::Jpeg);
        assert!(image.rgba[0] > 200, "corner is {}", image.rgba[0]);
        let middle = ((image.height / 2 * image.width + image.width / 2) * 4) as usize;
        assert!(image.rgba[middle] < 40, "middle is {}", image.rgba[middle]);
        // PNG and WebP keep them clear.
        for format in [OutputFormat::Png, OutputFormat::Webp] {
            let file = export_capture(black_png(), &[], &turned, format, None).unwrap();
            assert_eq!(decoded(&file, format).rgba[3], 0, "{format:?}");
        }
    }

    #[test]
    fn a_lower_jpeg_quality_makes_a_smaller_file() {
        let noise: Vec<u8> = (0..64u32 * 64)
            .flat_map(|at| {
                let value = (at.wrapping_mul(2_654_435_761) >> 24) as u8;
                [value, value, value, 255]
            })
            .collect();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        let png = encode_still(&RawImage::new(64, 64, noise).unwrap(), &options)
            .unwrap()
            .bytes;
        let size = |quality| {
            export_capture(
                png.clone(),
                &[],
                &Frame::default(),
                OutputFormat::Jpeg,
                Some(quality),
            )
            .unwrap()
            .len()
        };
        assert!(size(20) < size(95));
    }

    /// A busy picture must still export without a wait (SMO-381).
    /// Two pixels of the capture, `left` and `right` halves.
    fn two_tone(left: [u8; 4], right: [u8; 4]) -> Vec<u8> {
        let row: Vec<u8> = [left.repeat(8), right.repeat(8)].concat();
        let raw = RawImage::new(16, 16, row.repeat(16)).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        encode_still(&raw, &options).unwrap().bytes
    }

    fn pixel(png: &[u8], x: usize, y: usize) -> [u8; 4] {
        let image = decode_still(png, OutputFormat::Png, MAX_CAPTURE_PIXELS).unwrap();
        image.rgba[(y * 16 + x) * 4..][..4].try_into().unwrap()
    }

    fn covering(kind: VectorShapeKind, color: [u8; 3]) -> VectorShape {
        let [r, g, b] = color;
        let color = RgbaColor { r, g, b, a: 255 };
        from_drag(
            "cover",
            kind,
            PointI::new(0, 0),
            PointI::new(15, 15),
            AnnotationStyle {
                stroke: color,
                fill: Some(color),
                stroke_width: 1,
                opacity: 100,
            },
        )
        .unwrap()
    }

    /// SMO-384: a highlighter colours what is light and leaves dark text dark.
    #[test]
    fn black_stays_black_under_a_highlight() {
        let png = two_tone([0, 0, 0, 255], [255, 255, 255, 255]);
        let highlight = covering(VectorShapeKind::Highlight, [255, 216, 77]);
        let out = annotate_png(png, &[highlight], &Frame::default()).unwrap();
        assert_eq!(pixel(&out, 3, 8), [0, 0, 0, 255]);
        let tinted = pixel(&out, 12, 8);
        assert_ne!(tinted, [255, 255, 255, 255]);
        assert!(tinted[0] > tinted[2], "{tinted:?}");
    }

    /// SMO-385: what the eyedropper picked is the colour that gets exported.
    #[test]
    fn a_picked_colour_is_the_exported_colour() {
        let png = two_tone([0, 0, 0, 255], [255, 255, 255, 255]);
        let filled = covering(
            VectorShapeKind::Rectangle { corner_radius: 0 },
            [58, 123, 213],
        );
        let out = annotate_png(png, &[filled], &Frame::default()).unwrap();
        for x in [3, 12] {
            assert_eq!(pixel(&out, x, 8), [58, 123, 213, 255]);
        }
    }

    #[test]
    fn a_hundred_shapes_export_quickly() {
        let raw = RawImage::new(1920, 1080, [128, 128, 128, 255].repeat(1920 * 1080)).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        let png = encode_still(&raw, &options).unwrap().bytes;
        let shapes: Vec<VectorShape> =
            serde_json::from_str(include_str!("../../contracts/annotate_shapes.golden.json"))
                .unwrap();
        let busy: Vec<VectorShape> = shapes.iter().cycle().take(100).cloned().collect();
        let started = std::time::Instant::now();
        annotate_png(png, &busy, &Frame::default()).unwrap();
        // Generous: tests are built without optimisation.
        let took = started.elapsed();
        assert!(took.as_secs() < 30, "{took:?}");
    }

    #[test]
    fn an_unreasonable_number_of_shapes_is_refused() {
        let shapes = vec![white_box(); MAX_SHAPES + 1];
        assert!(annotate_png(black_png(), &shapes, &Frame::default()).is_err());
    }

    /// The same file pins what the editor sends (`src/lib/annotate.test.ts`).
    #[test]
    fn what_the_editor_sends_can_be_drawn() {
        let shapes: Vec<VectorShape> =
            serde_json::from_str(include_str!("../../contracts/annotate_shapes.golden.json"))
                .unwrap();
        assert_eq!(shapes.len(), 13);
        // Each on its own, so one that cannot be drawn does not hide behind the rest.
        // Grey, so that darkening and tinting show too.
        let raw = RawImage::new(128, 96, [128, 128, 128, 255].repeat(128 * 96)).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        let png = encode_still(&raw, &options).unwrap().bytes;
        for shape in &shapes {
            let one = std::slice::from_ref(shape);
            assert_ne!(
                annotate_png(png.clone(), one, &Frame::default()).unwrap(),
                png,
                "{}",
                shape.id
            );
        }
    }

    #[test]
    fn an_open_editor_keeps_its_capture_after_history_deletes_it() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        let emptied = tempfile::tempdir_in(base).unwrap();
        let read = |editors: &Editors| {
            capture_png(
                editors.held("editor-ab"),
                emptied.path().into(),
                "ab".repeat(32),
            )
        };
        let editors = Editors::default();
        editors.start(
            "editor-ab",
            Session {
                capture: Some(black_png().into()),
                ..Session::default()
            },
        );
        assert_eq!(read(&editors).unwrap(), black_png());
        editors.release("editor-ab");
        assert!(read(&editors).is_err());
    }

    #[test]
    fn owl_outlives_its_last_editor_unless_it_was_quitting_or_closed() {
        let editors = Editors::default();
        assert!(
            !editors.should_exit(false),
            "hidden to the tray is not closed"
        );
        editors.close_main();
        assert!(editors.should_exit(false));
        assert!(!editors.should_exit(true), "the window came back");
        editors.reopen();
        assert!(!editors.should_exit(false));
        editors.request_quit();
        assert!(editors.should_exit(true));
        editors.keep_open();
        assert!(!editors.should_exit(true));
    }

    #[test]
    fn editor_windows_are_told_apart_from_the_others() {
        assert!(is_editor(&window_label("ab12").unwrap()));
        assert!(!is_editor("main"));
        assert!(!is_editor("area"));
    }

    #[test]
    fn each_capture_gets_its_own_editor_window() {
        let first = window_label(&"a1".repeat(32)).unwrap();
        let second = window_label(&"b2".repeat(32)).unwrap();
        assert!(first.starts_with("editor-"));
        assert_ne!(first, second);
        assert!(window_label("../settings.json").is_err());
        assert!(window_label("").is_err());
    }
}
