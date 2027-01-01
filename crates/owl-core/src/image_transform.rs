//! ANN-06 pure crop/resize/flip/quarter-turn planning.
use crate::codec::RawImage;
use crate::geometry::RectI;
use thiserror::Error;

pub const MAX_TRANSFORM_PIXELS: u64 = 25_000_000;
/// What a framed capture may come to: as much as a capture itself can hold, so
/// a large display can still be turned or resized.
pub const MAX_FRAMED_PIXELS: u64 = 100_000_000;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TransformError {
    #[error("crop rectangle must be non-empty and contained in image bounds")]
    InvalidCrop,
    #[error("target dimensions must be positive")]
    InvalidSize,
    #[error("target image exceeds the output pixel budget or dimension limits")]
    OutputTooLarge,
}
pub fn crop_rect(
    bounds_width: i32,
    bounds_height: i32,
    crop: RectI,
) -> Result<RectI, TransformError> {
    let bounds = RectI::new(0, 0, bounds_width.max(0), bounds_height.max(0));
    if crop.is_empty() || bounds.intersection(&crop) != Some(crop) {
        return Err(TransformError::InvalidCrop);
    }
    Ok(crop)
}
/// Target size inside original aspect ratio; `None` means free resize.
pub fn resize_size(
    orig_w: i32,
    orig_h: i32,
    requested_w: i32,
    requested_h: i32,
    lock_aspect: bool,
) -> Result<(i32, i32), TransformError> {
    resize_within(
        (orig_w, orig_h),
        (requested_w, requested_h),
        lock_aspect,
        MAX_TRANSFORM_PIXELS,
    )
}

fn resize_within(
    (orig_w, orig_h): (i32, i32),
    (requested_w, requested_h): (i32, i32),
    lock_aspect: bool,
    budget: u64,
) -> Result<(i32, i32), TransformError> {
    if orig_w <= 0 || orig_h <= 0 || requested_w <= 0 || requested_h <= 0 {
        return Err(TransformError::InvalidSize);
    }
    let (w, h) = if lock_aspect {
        let w = i64::from(requested_w);
        let h = ((w * i64::from(orig_h) + i64::from(orig_w) / 2) / i64::from(orig_w)).max(1);
        (w, h)
    } else {
        (i64::from(requested_w), i64::from(requested_h))
    };
    if w > i64::from(i32::MAX)
        || h > i64::from(i32::MAX)
        || w as u64 > budget
        || h as u64 > budget
        || (w as u64).saturating_mul(h as u64) > budget
    {
        return Err(TransformError::OutputTooLarge);
    }
    Ok((w as i32, h as i32))
}
pub fn rotate_size(
    width: i32,
    height: i32,
    clockwise_quarters: u8,
) -> Result<(i32, i32), TransformError> {
    if width <= 0 || height <= 0 {
        return Err(TransformError::InvalidSize);
    }
    Ok(if clockwise_quarters % 2 == 1 {
        (height, width)
    } else {
        (width, height)
    })
}
pub fn rotate_point_90_cw(x: i32, y: i32, _width: i32, height: i32) -> (i32, i32) {
    (height - 1 - y, x)
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum TransformOp {
    Crop(RectI),
    Resize {
        width: i32,
        height: i32,
        lock_aspect: bool,
    },
    RotateQuarter(u8),
    FlipHorizontal,
    FlipVertical,
    RotateFree(f32),
}

/// How an annotated capture is cut and turned before it leaves the editor.
/// `src/lib/frame.ts` shows the same thing.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Frame {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<RectI>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flip_h: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flip_v: bool,
    /// Clockwise degrees.
    pub angle: i16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<FrameSize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameSize {
    pub width: i32,
    pub height: i32,
}

impl Frame {
    pub fn is_identity(&self) -> bool {
        self.crop.is_none()
            && !self.flip_h
            && !self.flip_v
            && self.angle.rem_euclid(360) == 0
            && self.size.is_none()
    }
}

/// Crop, flip, turn and resize, in that order.
pub fn apply_frame(mut image: RawImage, frame: &Frame) -> Result<RawImage, TransformError> {
    let angle = frame.angle.rem_euclid(360);
    let turn = match angle {
        0 => None,
        // Whole quarters move pixels without resampling them.
        90 | 180 | 270 => Some(TransformOp::RotateQuarter((angle / 90) as u8)),
        _ => Some(TransformOp::RotateFree(f32::from(angle))),
    };
    let steps = [
        frame.crop.map(TransformOp::Crop),
        frame.flip_h.then_some(TransformOp::FlipHorizontal),
        frame.flip_v.then_some(TransformOp::FlipVertical),
        turn,
        frame.size.map(|size| TransformOp::Resize {
            width: size.width,
            height: size.height,
            lock_aspect: false,
        }),
    ];
    for step in steps.into_iter().flatten() {
        image = transform_within(&image, step, MAX_FRAMED_PIXELS)?;
    }
    Ok(image)
}

/// Apply a non-destructive pixel transform, always returning new RGBA bytes.
pub fn apply_transform(raw: &RawImage, op: TransformOp) -> Result<RawImage, TransformError> {
    transform_within(raw, op, MAX_TRANSFORM_PIXELS)
}

/// `apply_transform`, refusing a result of more than `budget` pixels.
fn transform_within(
    raw: &RawImage,
    op: TransformOp,
    budget: u64,
) -> Result<RawImage, TransformError> {
    let image = image::RgbaImage::from_raw(raw.width(), raw.height(), raw.rgba().to_vec())
        .ok_or(TransformError::InvalidSize)?;
    let result = match op {
        TransformOp::Crop(rect) => {
            let checked = crop_rect(raw.width() as i32, raw.height() as i32, rect)?;
            image::imageops::crop_imm(
                &image,
                checked.x as u32,
                checked.y as u32,
                checked.width as u32,
                checked.height as u32,
            )
            .to_image()
        }
        TransformOp::Resize {
            width,
            height,
            lock_aspect,
        } => {
            let (w, h) = resize_within(
                (raw.width() as i32, raw.height() as i32),
                (width, height),
                lock_aspect,
                budget,
            )?;
            image::imageops::resize(
                &image,
                w as u32,
                h as u32,
                image::imageops::FilterType::Lanczos3,
            )
        }
        TransformOp::RotateQuarter(turns) => match turns % 4 {
            1 => image::imageops::rotate90(&image),
            2 => image::imageops::rotate180(&image),
            3 => image::imageops::rotate270(&image),
            _ => image.clone(),
        },
        TransformOp::FlipHorizontal => image::imageops::flip_horizontal(&image),
        TransformOp::FlipVertical => image::imageops::flip_vertical(&image),
        TransformOp::RotateFree(degrees) => rotate_free(&image, degrees, budget)?,
    };
    let (w, h) = result.dimensions();
    RawImage::new(w, h, result.into_raw()).map_err(|_| TransformError::InvalidSize)
}

fn rotate_free(
    image: &image::RgbaImage,
    degrees: f32,
    budget: u64,
) -> Result<image::RgbaImage, TransformError> {
    let (w, h) = image.dimensions();
    let radians = degrees.to_radians();
    let (sin, cos) = radians.sin_cos();
    if !degrees.is_finite() {
        return Err(TransformError::InvalidSize);
    }
    let ow_f = (f64::from(w) * f64::from(cos.abs()) + f64::from(h) * f64::from(sin.abs())).ceil();
    let oh_f = (f64::from(w) * f64::from(sin.abs()) + f64::from(h) * f64::from(cos.abs())).ceil();
    if ow_f > f64::from(i32::MAX)
        || oh_f > f64::from(i32::MAX)
        || ow_f.max(1.0) * oh_f.max(1.0) > budget as f64
    {
        return Err(TransformError::OutputTooLarge);
    }
    let ow = (ow_f as u32).max(1);
    let oh = (oh_f as u32).max(1);
    let mut out = image::RgbaImage::from_pixel(ow, oh, image::Rgba([0, 0, 0, 0]));
    let cx = (ow as f32) / 2.0;
    let cy = (oh as f32) / 2.0;
    let sx = (w as f32) / 2.0;
    let sy = (h as f32) / 2.0;
    for oy in 0..oh {
        for ox in 0..ow {
            let dx = ox as f32 + 0.5 - cx;
            let dy = oy as f32 + 0.5 - cy;
            let fx = cos * dx + sin * dy + sx;
            let fy = -sin * dx + cos * dy + sy;
            if fx >= 0.0 && fy >= 0.0 && fx < w as f32 && fy < h as f32 {
                out.put_pixel(
                    ox,
                    oy,
                    *image.get_pixel(fx.floor() as u32, fy.floor() as u32),
                );
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod pixel_tests {
    use super::*;
    fn raw() -> RawImage {
        RawImage::new(
            2,
            2,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        )
        .unwrap()
    }
    #[test]
    fn crop_flip_and_quarter_turns_are_pixel_exact() {
        let flipped = apply_transform(&raw(), TransformOp::FlipHorizontal).unwrap();
        assert_eq!(&flipped.rgba()[0..4], &[0, 255, 0, 255]);
        let cropped = apply_transform(&raw(), TransformOp::Crop(RectI::new(1, 1, 1, 1))).unwrap();
        assert_eq!(cropped.rgba(), &[255, 255, 255, 255]);
        assert_eq!((cropped.width(), cropped.height()), (1, 1));
        let rotated = apply_transform(&raw(), TransformOp::RotateQuarter(1)).unwrap();
        assert_eq!((rotated.width(), rotated.height()), (2, 2));
        assert_eq!(&rotated.rgba()[0..4], &[0, 0, 255, 255]);
        assert!(apply_transform(&raw(), TransformOp::Crop(RectI::new(5, 5, 1, 1))).is_err());
    }
    #[test]
    fn free_rotation_has_transparent_bounds_and_source_is_unchanged() {
        let original = raw();
        let before = original.rgba().to_vec();
        let rotated = apply_transform(&original, TransformOp::RotateFree(45.0)).unwrap();
        assert_eq!(original.rgba(), before.as_slice());
        assert_eq!((rotated.width(), rotated.height()), (3, 3));
        assert_eq!(&rotated.rgba()[0..4], &[0, 0, 0, 0]);
        assert!(
            rotated
                .rgba()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] == 255)
        );
    }
    #[test]
    fn resize_preserves_bounds_and_aspect_request() {
        let resized = apply_transform(
            &raw(),
            TransformOp::Resize {
                width: 4,
                height: 99,
                lock_aspect: true,
            },
        )
        .unwrap();
        assert_eq!((resized.width(), resized.height()), (4, 4));
        assert!(
            apply_transform(
                &raw(),
                TransformOp::Resize {
                    width: 0,
                    height: 4,
                    lock_aspect: false
                }
            )
            .is_err()
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crop_is_exact_and_rejects_out_of_bounds_or_empty() {
        let r = RectI::new(10, 20, 100, 50);
        assert_eq!(crop_rect(800, 600, r).unwrap(), r);
        assert_eq!(
            crop_rect(800, 600, RectI::new(0, 0, 0, 10)),
            Err(TransformError::InvalidCrop)
        );
        assert_eq!(
            crop_rect(800, 600, RectI::new(750, 0, 100, 10)),
            Err(TransformError::InvalidCrop)
        );
    }
    #[test]
    fn aspect_resize_rounds_and_quarters_rotate_bounds() {
        assert_eq!(resize_size(1920, 1080, 960, 1, true).unwrap(), (960, 540));
        assert_eq!(
            resize_size(1920, 1080, 960, 999, false).unwrap(),
            (960, 999)
        );
        assert_eq!(
            resize_size(0, 1, 10, 10, false),
            Err(TransformError::InvalidSize)
        );
        assert_eq!(rotate_size(800, 600, 1).unwrap(), (600, 800));
        assert_eq!(rotate_size(800, 600, 2).unwrap(), (800, 600));
        assert_eq!(rotate_point_90_cw(0, 0, 800, 600), (599, 0));
        assert_eq!(
            resize_size(2, 1, 20_000, 20_000, false),
            Err(TransformError::OutputTooLarge)
        );
        assert_eq!(
            resize_size(2, 100, 100_000_000, 1, true),
            Err(TransformError::OutputTooLarge)
        );
        assert!(!resize_size(2, 1, 20_000, 1, false).is_err());
    }
    #[test]
    fn rotation_rejects_non_finite_and_unbounded_outputs() {
        let sample = RawImage::new(2, 2, vec![0; 16]).unwrap();
        assert_eq!(
            apply_transform(&sample, TransformOp::RotateFree(f32::NAN)),
            Err(TransformError::InvalidSize)
        );
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    /// 4x2, the red channel numbering the pixels.
    fn numbered() -> RawImage {
        RawImage::new(4, 2, (0..8).flat_map(|n| [n, 0, 0, 255]).collect()).unwrap()
    }

    fn reds(image: &RawImage) -> Vec<u8> {
        image
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[0])
            .collect()
    }

    fn frame(json: &str) -> Frame {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn crop_comes_before_flip_and_turn() {
        let out = apply_frame(
            numbered(),
            &frame(r#"{"crop":{"x":1,"y":0,"width":2,"height":2},"flipH":true,"angle":90}"#),
        )
        .unwrap();
        // Cropped 1 2 / 5 6, flipped 2 1 / 6 5, turned 6 2 / 5 1.
        assert_eq!(reds(&out), [6, 2, 5, 1]);
    }

    #[test]
    fn a_quarter_turn_is_exact_and_a_free_one_has_clear_corners() {
        let turned = apply_frame(numbered(), &frame(r#"{"angle":-90}"#)).unwrap();
        assert_eq!((turned.width(), turned.height()), (2, 4));
        let free = apply_frame(numbered(), &frame(r#"{"angle":45}"#)).unwrap();
        assert_eq!(free.rgba()[3], 0);
    }

    #[test]
    fn resizing_gives_the_size_asked_for_within_limits() {
        let out = apply_frame(
            numbered(),
            &frame(r#"{"angle":0,"size":{"width":8,"height":3}}"#),
        )
        .unwrap();
        assert_eq!((out.width(), out.height()), (8, 3));
        let huge = frame(r#"{"angle":0,"size":{"width":100000,"height":100000}}"#);
        assert!(apply_frame(numbered(), &huge).is_err());
        let outside = frame(r#"{"angle":0,"crop":{"x":3,"y":0,"width":2,"height":2}}"#);
        assert!(apply_frame(numbered(), &outside).is_err());
    }

    #[test]
    fn a_framed_capture_may_be_as_large_as_a_capture() {
        // A thin strip turned 45 degrees needs a square of about 32 megapixels,
        // as a 5K capture does.
        let strip = RawImage::new(8000, 1, vec![255; 8000 * 4]).unwrap();
        let turned = apply_frame(strip, &frame(r#"{"angle":45}"#)).unwrap();
        assert!(u64::from(turned.width()) * u64::from(turned.height()) > MAX_TRANSFORM_PIXELS);
    }

    #[test]
    fn an_empty_frame_changes_nothing() {
        assert!(Frame::default().is_identity());
        assert!(frame(r#"{"angle":360}"#).is_identity());
        assert!(!frame(r#"{"angle":0,"flipV":true}"#).is_identity());
    }
}
