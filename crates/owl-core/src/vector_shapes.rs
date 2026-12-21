//! ANN-03 vector annotation shape data model and drag creation geometry.
use crate::color_style::AnnotationStyle;
use crate::geometry::{PointI, RectI};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VectorShapeKind {
    Arrow { head_size: u16, curved: bool },
    Rectangle { corner_radius: u16 },
    Ellipse,
    Line,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VectorShape {
    pub id: String,
    pub kind: VectorShapeKind,
    pub bounds: RectI,
    pub style: AnnotationStyle,
    pub rotation_degrees: i16,
}
pub fn from_drag(
    id: impl Into<String>,
    kind: VectorShapeKind,
    start: PointI,
    end: PointI,
    style: AnnotationStyle,
) -> Result<VectorShape, &'static str> {
    style.validate().map_err(|_| "invalid stroke/opacity")?;
    if matches!(&kind, VectorShapeKind::Rectangle { corner_radius } if *corner_radius > 512) {
        return Err("corner radius too large");
    }
    let x = start.x.min(end.x);
    let y = start.y.min(end.y);
    let width = (end.x - start.x).abs().max(1) + 1;
    let height = (end.y - start.y).abs().max(1) + 1;
    Ok(VectorShape {
        id: id.into(),
        kind,
        bounds: RectI::new(x, y, width, height),
        style,
        rotation_degrees: 0,
    })
}
pub fn hit_test(shape: &VectorShape, point: PointI) -> bool {
    shape.bounds.contains(point)
}
pub fn resize(shape: &VectorShape, width: i32, height: i32) -> Result<VectorShape, &'static str> {
    if width <= 0 || height <= 0 {
        return Err("shape dimensions must be positive");
    }
    let mut next = shape.clone();
    next.bounds.width = width;
    next.bounds.height = height;
    Ok(next)
}
pub fn rotate(shape: &VectorShape, degrees: i16) -> Result<VectorShape, &'static str> {
    if !(-360..=360).contains(&degrees) {
        return Err("rotation must be -360..360");
    }
    let mut next = shape.clone();
    next.rotation_degrees = degrees;
    Ok(next)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::color_style::RgbaColor;
    fn style() -> AnnotationStyle {
        AnnotationStyle {
            stroke: RgbaColor {
                r: 255,
                g: 0,
                b: 0,
                a: 255,
            },
            fill: None,
            stroke_width: 2,
            opacity: 100,
        }
    }
    #[test]
    fn drag_in_all_directions_normalizes_bounds_and_hit_tests() {
        let kinds = [
            VectorShapeKind::Arrow {
                head_size: 12,
                curved: true,
            },
            VectorShapeKind::Rectangle { corner_radius: 8 },
            VectorShapeKind::Ellipse,
            VectorShapeKind::Line,
        ];
        for (i, k) in kinds.into_iter().enumerate() {
            let s = from_drag(
                format!("s{i}"),
                k.clone(),
                PointI::new(100, 120),
                PointI::new(10, 20),
                style(),
            )
            .unwrap();
            assert_eq!(s.bounds, RectI::new(10, 20, 91, 101));
            assert_eq!(s.kind, k);
            assert!(hit_test(&s, PointI::new(10, 20)));
            assert!(!hit_test(&s, PointI::new(101, 21)));
        }
    }
    #[test]
    fn resize_rotate_validate_and_roundtrip_style() {
        let s = from_drag(
            "a",
            VectorShapeKind::Ellipse,
            PointI::new(0, 0),
            PointI::new(10, 10),
            style(),
        )
        .unwrap();
        let r = resize(&s, 20, 30).unwrap();
        assert_eq!((r.bounds.width, r.bounds.height), (20, 30));
        assert!(resize(&s, 0, 1).is_err());
        let rot = rotate(&s, -45).unwrap();
        assert_eq!(rot.rotation_degrees, -45);
        assert!(rotate(&s, 400).is_err());
        assert_eq!(
            serde_json::from_str::<VectorShape>(&serde_json::to_string(&rot).unwrap()).unwrap(),
            rot
        );
        assert!(
            from_drag(
                "a",
                VectorShapeKind::Line,
                PointI::new(0, 0),
                PointI::new(1, 1),
                AnnotationStyle {
                    opacity: 101,
                    ..style()
                }
            )
            .is_err()
        );
        assert!(
            from_drag(
                "a",
                VectorShapeKind::Rectangle { corner_radius: 600 },
                PointI::new(0, 0),
                PointI::new(1, 1),
                style()
            )
            .is_err()
        );
    }
}
