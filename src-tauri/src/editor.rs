//! The Annotate editor window (SMO-382, SMO-383): opening it, and drawing its
//! shapes into a copy of the capture for Copy and Save as. The stored capture
//! is only ever read.
use crate::capture_ipc::{blob_root, read_png_blocking};
use crate::delivery;
use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, decode_still, encode_still};
use owl_core::image_compose::rasterize_vector;
use owl_core::vector_shapes::VectorShape;
use owl_platform_windows::{MAX_CAPTURE_PIXELS, clipboard};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const MAX_SHAPES: usize = 500;

/// The capture with `shapes` drawn over it, bottom-most first.
fn annotate_png(png: Vec<u8>, shapes: &[VectorShape]) -> Result<Vec<u8>, String> {
    if shapes.len() > MAX_SHAPES {
        return Err(format!("a capture can hold at most {MAX_SHAPES} shapes"));
    }
    if shapes.is_empty() {
        return Ok(png);
    }
    let image = decode_still(&png, OutputFormat::Png, MAX_CAPTURE_PIXELS)
        .map_err(|error| error.to_string())?;
    let mut canvas =
        RawImage::new(image.width, image.height, image.rgba).map_err(|error| error.to_string())?;
    for shape in shapes {
        rasterize_vector(&mut canvas, shape)?;
    }
    let mut options = EncodeOptions::new(OutputFormat::Png);
    options.max_thumbnail_edge = 0;
    encode_still(&canvas, &options)
        .map(|encoded| encoded.bytes)
        .map_err(|error| error.to_string())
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

pub fn any_open(app: &AppHandle) -> bool {
    app.webview_windows().keys().any(|label| is_editor(label))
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
    let page = format!("index.html#annotate={output_hash}");
    WebviewWindowBuilder::new(&app, label, WebviewUrl::App(page.into()))
        .title("Owl Annotate")
        .inner_size(1240.0, 780.0)
        .min_inner_size(960.0, 600.0)
        .prevent_overflow()
        .center()
        // The design draws its own title bar.
        .decorations(false)
        .build()
        .map(|_| ())
        .map_err(|error| format!("could not open the editor: {error}"))
}

/// Put the annotated capture on the clipboard.
#[tauri::command]
pub async fn copy_annotated(
    app: AppHandle,
    window: WebviewWindow,
    output_hash: String,
    shapes: Vec<VectorShape>,
) -> Result<(), String> {
    let root = blob_root(&app)?;
    #[cfg(windows)]
    let owner = window.hwnd().map_err(|error| error.to_string())?.0 as isize;
    #[cfg(not(windows))]
    let owner = {
        let _ = window;
        0
    };
    tauri::async_runtime::spawn_blocking(move || {
        let png = annotate_png(read_png_blocking(root, output_hash)?, &shapes)?;
        let payload = delivery::clipboard_payload(png)?;
        clipboard::copy_image(owner, &payload.dib_v5, &payload.png)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("copy task failed: {error}"))?
}

/// Save the annotated capture as a new PNG in Pictures/Owl and return its path.
#[tauri::command]
pub async fn save_annotated(
    app: AppHandle,
    output_hash: String,
    shapes: Vec<VectorShape>,
    name: String,
) -> Result<String, String> {
    let root = blob_root(&app)?;
    let directory = app
        .path()
        .picture_dir()
        .map_err(|error| format!("could not locate the Pictures folder: {error}"))?
        .join("Owl");
    tauri::async_runtime::spawn_blocking(move || {
        let png = annotate_png(read_png_blocking(root, output_hash)?, &shapes)?;
        delivery::save_named_png(&directory, name, &png).map(|path| path.display().to_string())
    })
    .await
    .map_err(|error| format!("save task failed: {error}"))?
}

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
        let annotated = annotate_png(original.clone(), &[white_box()]).unwrap();
        let image = decode_still(&annotated, OutputFormat::Png, MAX_CAPTURE_PIXELS).unwrap();
        assert_eq!((image.width, image.height), (16, 16));
        assert_eq!(&image.rgba[(2 * 16 + 2) * 4..][..4], &[255, 255, 255, 255]);
        assert_eq!(&image.rgba[..4], &[0, 0, 0, 255]);
        assert_eq!(original, black_png());
    }

    #[test]
    fn a_capture_without_shapes_is_passed_through_untouched() {
        assert_eq!(annotate_png(black_png(), &[]).unwrap(), black_png());
    }

    #[test]
    fn an_unreasonable_number_of_shapes_is_refused() {
        let shapes = vec![white_box(); MAX_SHAPES + 1];
        assert!(annotate_png(black_png(), &shapes).is_err());
    }

    /// The same file pins what the editor sends (`src/lib/annotate.test.ts`).
    #[test]
    fn what_the_editor_sends_can_be_drawn() {
        let shapes: Vec<VectorShape> =
            serde_json::from_str(include_str!("../../contracts/annotate_shapes.golden.json"))
                .unwrap();
        assert_eq!(shapes.len(), 5);
        let raw = RawImage::new(128, 96, [0, 0, 0, 255].repeat(128 * 96)).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        let png = encode_still(&raw, &options).unwrap().bytes;
        assert_ne!(annotate_png(png.clone(), &shapes).unwrap(), png);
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
