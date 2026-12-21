//! ANN-06 pure crop/resize/flip/quarter-turn planning.
use crate::geometry::RectI;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TransformError {
    #[error("crop rectangle must be non-empty and contained in image bounds")]
    InvalidCrop,
    #[error("target dimensions must be positive")]
    InvalidSize,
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
    if orig_w <= 0 || orig_h <= 0 || requested_w <= 0 || requested_h <= 0 {
        return Err(TransformError::InvalidSize);
    }
    if lock_aspect {
        Ok((
            requested_w,
            ((requested_w as i64 * orig_h as i64 + orig_w as i64 / 2) / orig_w as i64).max(1)
                as i32,
        ))
    } else {
        Ok((requested_w, requested_h))
    }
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
    }
}
