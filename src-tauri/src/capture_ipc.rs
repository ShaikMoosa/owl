//! Real Windows display capture exposed to the renderer as PNG bytes.
use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};
use owl_platform_windows::{CaptureOptions, CapturedImage, capture_display_with_options};
use tauri::ipc::Response;

fn encode_capture(capture: CapturedImage) -> Result<Vec<u8>, String> {
    let raw = RawImage::new(capture.width, capture.height, capture.rgba)
        .map_err(|error| error.to_string())?;
    let mut options = EncodeOptions::new(OutputFormat::Png);
    options.max_thumbnail_edge = 0;
    encode_still(&raw, &options)
        .map(|encoded| encoded.bytes)
        .map_err(|error| error.to_string())
}

fn capture_display_png_blocking(
    display_id: Option<String>,
    include_cursor: bool,
    hide_desktop_icons: bool,
) -> Result<Vec<u8>, String> {
    let capture = capture_display_with_options(
        display_id.as_deref(),
        CaptureOptions {
            include_cursor,
            hide_desktop_icons,
        },
    )
    .map_err(|error| error.to_string())?;
    encode_capture(capture)
}

/// Capture the cursor display (or an explicit Owl monitor id) as lossless PNG.
#[tauri::command]
pub async fn capture_display_png(
    display_id: Option<String>,
    include_cursor: Option<bool>,
    hide_desktop_icons: Option<bool>,
) -> Result<Response, String> {
    let include_cursor = include_cursor.unwrap_or(false);
    let hide_desktop_icons = hide_desktop_icons.unwrap_or(false);
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        capture_display_png_blocking(display_id, include_cursor, hide_desktop_icons)
    })
    .await
    .map_err(|error| format!("display capture task failed: {error}"))??;
    Ok(Response::new(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::codec::decode_still;

    #[test]
    fn captured_rgba_is_encoded_as_lossless_decodable_png() {
        let bytes = encode_capture(CapturedImage {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
        })
        .unwrap();
        let decoded = decode_still(&bytes, OutputFormat::Png, 100).unwrap();
        assert_eq!((decoded.width, decoded.height), (2, 1));
        assert_eq!(decoded.rgba, vec![255, 0, 0, 255, 0, 0, 255, 255]);
    }

    #[cfg(windows)]
    #[test]
    fn real_display_capture_returns_a_decodable_png() {
        let bytes = capture_display_png_blocking(None, false, false).unwrap();
        assert!(bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        let decoded = decode_still(&bytes, OutputFormat::Png, 100_000_000).unwrap();
        assert!(decoded.width > 0 && decoded.height > 0);
        assert_eq!(
            decoded.rgba.len(),
            decoded.width as usize * decoded.height as usize * 4
        );
    }
}
