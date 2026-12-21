//! Native IPC boundary for validated still-image transforms and composition.
use owl_core::background_style::BackgroundStyle;
use owl_core::codec::{
    DecodedStill, EncodeOptions, OutputFormat, RawImage, decode_still, encode_still,
};
use owl_core::image_compose::render_background;
use owl_core::image_transform::{TransformError, TransformOp, apply_transform};

const MAX_PIXELS: u64 = 100_000_000;

fn decode_png(bytes: &[u8]) -> Result<RawImage, String> {
    let DecodedStill {
        width,
        height,
        rgba,
        ..
    } = decode_still(bytes, OutputFormat::Png, MAX_PIXELS).map_err(|e| e.to_string())?;
    RawImage::new(width, height, rgba).map_err(|e| e.to_string())
}
fn encode_png(raw: &RawImage) -> Result<Vec<u8>, String> {
    encode_still(raw, &EncodeOptions::new(OutputFormat::Png))
        .map(|e| e.bytes)
        .map_err(|e| e.to_string())
}
/// Apply one validated non-destructive transform to an encoded PNG.
#[tauri::command]
pub fn transform_png(png: Vec<u8>, op: TransformOp) -> Result<Vec<u8>, String> {
    let raw = decode_png(&png)?;
    let transformed = apply_transform(&raw, op).map_err(|e: TransformError| e.to_string())?;
    encode_png(&transformed)
}
/// Render a source PNG onto a solid/gradient background and return PNG bytes.
#[tauri::command]
pub fn compose_background_png(png: Vec<u8>, style: BackgroundStyle) -> Result<Vec<u8>, String> {
    let raw = decode_png(&png)?;
    let rendered = render_background(&raw, &style).map_err(str::to_string)?;
    encode_png(&rendered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::background_style::BackgroundPaint;
    use owl_core::codec::CodecError;
    use owl_core::color_style::RgbaColor;
    use owl_core::geometry::RectI;

    fn source_png() -> Vec<u8> {
        let raw = RawImage::new(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        encode_still(&raw, &EncodeOptions::new(OutputFormat::Png))
            .unwrap()
            .bytes
    }
    #[test]
    fn ipc_transform_decodes_applies_and_encodes_losslessly() {
        let bytes = transform_png(source_png(), TransformOp::FlipHorizontal).unwrap();
        let decoded = decode_still(&bytes, OutputFormat::Png, MAX_PIXELS).unwrap();
        assert_eq!((decoded.width, decoded.height), (2, 1));
        assert_eq!(&decoded.rgba[0..4], &[0, 0, 255, 255]);
        assert_eq!(&decoded.rgba[4..8], &[255, 0, 0, 255]);
        let cropped =
            transform_png(source_png(), TransformOp::Crop(RectI::new(1, 0, 1, 1))).unwrap();
        assert_eq!(
            decode_still(&cropped, OutputFormat::Png, MAX_PIXELS)
                .unwrap()
                .rgba,
            vec![0, 0, 255, 255]
        );
    }
    #[test]
    fn ipc_compose_returns_decodable_padded_png_and_rejects_bad_png() {
        let style = BackgroundStyle {
            paint: BackgroundPaint::Solid(RgbaColor {
                r: 10,
                g: 20,
                b: 30,
                a: 255,
            }),
            padding: 1,
            ..Default::default()
        };
        let bytes = compose_background_png(source_png(), style).unwrap();
        let decoded = decode_still(&bytes, OutputFormat::Png, MAX_PIXELS).unwrap();
        assert_eq!((decoded.width, decoded.height), (4, 3));
        assert_eq!(&decoded.rgba[0..4], &[10, 20, 30, 255]);
        assert_eq!(&decoded.rgba[20..24], &[255, 0, 0, 255]);
        assert!(transform_png(vec![0, 1, 2], TransformOp::FlipVertical).is_err());
        assert!(compose_background_png(vec![], BackgroundStyle::default()).is_err());
    }
    #[test]
    fn ipc_op_type_serializes_as_typed_json_for_renderer_calls() {
        let op = TransformOp::Resize {
            width: 20,
            height: 10,
            lock_aspect: true,
        };
        let json = serde_json::to_string(&op).unwrap();
        assert_eq!(serde_json::from_str::<TransformOp>(&json).unwrap(), op);
    }
    #[test]
    fn ipc_smoke_error_type_is_displayable_for_bad_input() {
        let _ = CodecError::PixelLimit { limit: 1 }.to_string();
    }
}
