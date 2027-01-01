//! Native IPC boundary for validated still-image transforms and composition.
use owl_core::background_style::{BackgroundPaint, BackgroundStyle, MAX_COMPOSITE_PIXELS};
use owl_core::codec::{
    DecodedStill, EncodeOptions, OutputFormat, RawImage, decode_still, encode_still,
    peek_dimensions,
};
use owl_core::collage::grid_layout;
use owl_core::color_style::RgbaColor;
use owl_core::image_compose::{render_background, render_background_with_uploaded, render_collage};
use owl_core::image_transform::{
    MAX_TRANSFORM_PIXELS, TransformError, TransformOp, apply_transform, resize_size,
};

const MAX_PIXELS: u64 = MAX_TRANSFORM_PIXELS;
const MAX_COLLAGE_INPUT_BYTES: usize = 16 * 1024 * 1024;
const MAX_UPLOADED_BACKGROUND_BYTES: usize = 16 * 1024 * 1024;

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
fn transform_png_blocking(png: Vec<u8>, op: TransformOp) -> Result<Vec<u8>, String> {
    let raw = decode_png(&png)?;
    if let TransformOp::Resize {
        width,
        height,
        lock_aspect,
    } = op
    {
        let _ = resize_size(
            raw.width() as i32,
            raw.height() as i32,
            width,
            height,
            lock_aspect,
        )
        .map_err(|e: TransformError| e.to_string())?;
    }
    let transformed = apply_transform(&raw, op).map_err(|e: TransformError| e.to_string())?;
    encode_png(&transformed)
}
/// Apply one validated non-destructive transform to an encoded PNG.
#[tauri::command]
pub async fn transform_png(png: Vec<u8>, op: TransformOp) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || transform_png_blocking(png, op))
        .await
        .map_err(|e| format!("image transform task failed: {e}"))?
}
#[cfg(test)]
fn compose_background_png_blocking(
    png: Vec<u8>,
    style: BackgroundStyle,
) -> Result<Vec<u8>, String> {
    compose_background_png_with_uploaded_blocking(png, style, None)
}
fn compose_background_png_with_uploaded_blocking(
    png: Vec<u8>,
    style: BackgroundStyle,
    background_png: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    let raw = decode_png(&png)?;
    let layout = style
        .layout(raw.width(), raw.height())
        .map_err(str::to_string)?;
    if u64::from(layout.canvas_width) * u64::from(layout.canvas_height) > MAX_COMPOSITE_PIXELS {
        return Err("composition exceeds the output pixel budget".into());
    }
    let uploaded = match background_png {
        Some(bytes) => {
            if bytes.len() > MAX_UPLOADED_BACKGROUND_BYTES {
                return Err("uploaded background exceeds the 16 MB byte budget".into());
            }
            Some(decode_png(&bytes)?)
        }
        None => None,
    };
    let rendered = if matches!(&style.paint, BackgroundPaint::UploadedBackground) {
        render_background_with_uploaded(&raw, &style, uploaded.as_ref()).map_err(str::to_string)?
    } else {
        render_background(&raw, &style).map_err(str::to_string)?
    };
    encode_png(&rendered)
}
/// Render a source PNG onto a solid/gradient background and return PNG bytes.
#[tauri::command]
pub async fn compose_background_png(
    png: Vec<u8>,
    style: BackgroundStyle,
    background_png: Option<Vec<u8>>,
) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        compose_background_png_with_uploaded_blocking(png, style, background_png)
    })
    .await
    .map_err(|e| format!("image composition task failed: {e}"))?
}
fn compose_collage_png_blocking(
    pngs: Vec<Vec<u8>>,
    width: u32,
    height: u32,
    gap: i32,
    padding: i32,
    background: RgbaColor,
) -> Result<Vec<u8>, String> {
    if pngs.len() < 2 || pngs.len() > 9 {
        return Err("collage requires between 2 and 9 PNG images".into());
    }
    let width = i32::try_from(width).map_err(|_| "collage width is too large".to_string())?;
    let height = i32::try_from(height).map_err(|_| "collage height is too large".to_string())?;
    let mut total_bytes = 0usize;
    let mut total_pixels = 0u64;
    for png in &pngs {
        total_bytes = total_bytes
            .checked_add(png.len())
            .ok_or_else(|| "collage input bytes overflow".to_string())?;
        if total_bytes > MAX_COLLAGE_INPUT_BYTES {
            return Err("collage inputs exceed the 16 MB aggregate byte budget".into());
        }
        let (input_width, input_height) =
            peek_dimensions(png, OutputFormat::Png).map_err(|e| e.to_string())?;
        let pixels = u64::from(input_width)
            .checked_mul(u64::from(input_height))
            .ok_or_else(|| "collage input pixels overflow".to_string())?;
        total_pixels = total_pixels
            .checked_add(pixels)
            .ok_or_else(|| "collage aggregate pixels overflow".to_string())?;
        if total_pixels > MAX_PIXELS {
            return Err("collage inputs exceed the aggregate decoded pixel budget".into());
        }
    }
    let layout = grid_layout(pngs.len(), width, height, gap, padding).map_err(str::to_string)?;
    let mut images = Vec::with_capacity(pngs.len());
    for png in pngs {
        images.push(decode_png(&png)?);
    }
    let rendered = render_collage(&images, &layout, background, 0).map_err(str::to_string)?;
    encode_png(&rendered)
}
/// Compose 2–9 PNG captures into a responsive grid with checked pixel budgets.
#[tauri::command]
pub async fn compose_collage_png(
    pngs: Vec<Vec<u8>>,
    width: u32,
    height: u32,
    gap: i32,
    padding: i32,
    background: RgbaColor,
) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        compose_collage_png_blocking(pngs, width, height, gap, padding, background)
    })
    .await
    .map_err(|e| format!("collage task failed: {e}"))?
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
        let bytes = transform_png_blocking(source_png(), TransformOp::FlipHorizontal).unwrap();
        let decoded = decode_still(&bytes, OutputFormat::Png, MAX_PIXELS).unwrap();
        assert_eq!((decoded.width, decoded.height), (2, 1));
        assert_eq!(&decoded.rgba[0..4], &[0, 0, 255, 255]);
        assert_eq!(&decoded.rgba[4..8], &[255, 0, 0, 255]);
        let cropped =
            transform_png_blocking(source_png(), TransformOp::Crop(RectI::new(1, 0, 1, 1)))
                .unwrap();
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
        let bytes = compose_background_png_blocking(source_png(), style).unwrap();
        let decoded = decode_still(&bytes, OutputFormat::Png, MAX_PIXELS).unwrap();
        assert_eq!((decoded.width, decoded.height), (4, 3));
        assert_eq!(&decoded.rgba[0..4], &[10, 20, 30, 255]);
        assert_eq!(&decoded.rgba[20..24], &[255, 0, 0, 255]);
        assert!(transform_png_blocking(vec![0, 1, 2], TransformOp::FlipVertical).is_err());
        assert!(compose_background_png_blocking(vec![], BackgroundStyle::default()).is_err());
        assert!(
            transform_png_blocking(
                source_png(),
                TransformOp::Resize {
                    width: 50_000,
                    height: 50_000,
                    lock_aspect: false
                }
            )
            .is_err()
        );
        let huge = BackgroundStyle {
            padding: 512,
            aspect: Some(owl_core::annotation_presets::AspectPreset {
                width: 20_000,
                height: 1,
            }),
            ..Default::default()
        };
        assert!(compose_background_png_blocking(source_png(), huge).is_err());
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
    #[test]
    fn ipc_uploaded_background_requires_png_and_composes_under_source() {
        let style = BackgroundStyle {
            paint: owl_core::background_style::BackgroundPaint::UploadedBackground,
            padding: 1,
            ..Default::default()
        };
        assert!(compose_background_png_blocking(source_png(), style.clone()).is_err());
        let background = RawImage::new(1, 1, vec![0, 0, 255, 255]).unwrap();
        let background_png = encode_still(&background, &EncodeOptions::new(OutputFormat::Png))
            .unwrap()
            .bytes;
        let bytes = compose_background_png_with_uploaded_blocking(
            source_png(),
            style.clone(),
            Some(background_png),
        )
        .unwrap();
        let decoded = decode_still(&bytes, OutputFormat::Png, MAX_PIXELS).unwrap();
        assert_eq!((decoded.width, decoded.height), (4, 3));
        assert_eq!(&decoded.rgba[0..4], &[0, 0, 255, 255]);
        assert_eq!(&decoded.rgba[20..24], &[255, 0, 0, 255]);
        assert!(
            compose_background_png_with_uploaded_blocking(source_png(), style, Some(vec![0, 1, 2]))
                .is_err()
        );
    }
    #[test]
    fn ipc_collage_renders_two_pngs_and_validates_count_and_canvas() {
        let first = source_png();
        let second_raw = RawImage::new(1, 1, vec![0, 255, 0, 255]).unwrap();
        let second = encode_still(&second_raw, &EncodeOptions::new(OutputFormat::Png))
            .unwrap()
            .bytes;
        let color = RgbaColor {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        let bytes = compose_collage_png_blocking(vec![first.clone(), second], 100, 50, 4, 4, color)
            .unwrap();
        let decoded = decode_still(&bytes, OutputFormat::Png, MAX_PIXELS).unwrap();
        assert_eq!((decoded.width, decoded.height), (100, 50));
        assert!(
            decoded
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > 100 && p[1] < 100)
        );
        assert!(compose_collage_png_blocking(vec![first.clone()], 100, 50, 4, 4, color).is_err());
        assert!(compose_collage_png_blocking(vec![first; 10], 100, 50, 4, 4, color).is_err());
        assert!(
            compose_collage_png_blocking(
                vec![source_png(), vec![0; MAX_COLLAGE_INPUT_BYTES]],
                100,
                50,
                4,
                4,
                color
            )
            .is_err()
        );
    }
}
