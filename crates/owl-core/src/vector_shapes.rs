//! ANN-03 vector annotation shape data model and drag creation geometry.
use crate::color_style::AnnotationStyle;
use crate::geometry::{PointI, RectI};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VectorShapeKind {
    Arrow {
        head_size: u16,
        curved: bool,
    },
    Rectangle {
        corner_radius: u16,
    },
    Ellipse,
    Line,
    /// A freehand stroke through `points`.
    Pencil {
        points: Vec<PointI>,
    },
    /// Hides what it covers; drawn without reading those pixels.
    Redaction {
        mode: RedactionMode,
        strength: u8,
    },
    /// Multiplies its stroke colour into what is under it.
    Highlight,
    /// Darkens everything outside every spotlight by `dim` percent.
    Spotlight {
        dim: u8,
    },
    /// A picture laid over the capture at `bounds.x, bounds.y`: text the
    /// webview has drawn.
    Bitmap {
        png: Vec<u8>,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RedactionMode {
    Pixelate,
    Blur,
    Solid,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VectorShape {
    pub id: String,
    pub kind: VectorShapeKind,
    pub bounds: RectI,
    pub style: AnnotationStyle,
    pub rotation_degrees: i16,
    #[serde(default)]
    pub drag_start: Option<PointI>,
    #[serde(default)]
    pub drag_end: Option<PointI>,
    /// The point a curved arrow bends towards.
    #[serde(default)]
    pub control: Option<PointI>,
    #[serde(default)]
    pub arrow_style: ArrowStyle,
    #[serde(default)]
    pub shadow: bool,
}
/// How an arrow is finished.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArrowStyle {
    #[default]
    Single,
    /// A head at both ends.
    Double,
    /// A filled wedge that widens towards the head.
    Tapered,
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
    if matches!(kind, VectorShapeKind::Arrow { curved: true, .. }) {
        return Err("curved arrow rasterization is not implemented");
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
        drag_start: Some(start),
        drag_end: Some(end),
        control: None,
        arrow_style: ArrowStyle::Single,
        shadow: false,
    })
}
pub fn hit_test(shape: &VectorShape, point: PointI) -> bool {
    let b = shape.bounds;
    if shape.rotation_degrees % 360 == 0 {
        return b.contains(point);
    }
    let theta = f64::from(shape.rotation_degrees).to_radians();
    let (sin, cos) = theta.sin_cos();
    let dx = f64::from(point.x) - (f64::from(b.x) + f64::from(b.width) / 2.0);
    let dy = f64::from(point.y) - (f64::from(b.y) + f64::from(b.height) / 2.0);
    let local_x = dx * cos + dy * sin;
    let local_y = -dx * sin + dy * cos;
    local_x.abs() < f64::from(b.width) / 2.0 && local_y.abs() < f64::from(b.height) / 2.0
}
pub fn resize(shape: &VectorShape, width: i32, height: i32) -> Result<VectorShape, &'static str> {
    if width <= 0 || height <= 0 {
        return Err("shape dimensions must be positive");
    }
    let mut next = shape.clone();
    next.bounds.width = width;
    next.bounds.height = height;
    next.drag_start = None;
    next.drag_end = None;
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
                curved: false,
            },
            VectorShapeKind::Rectangle { corner_radius: 0 },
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
            assert_eq!(s.drag_start, Some(PointI::new(100, 120)));
            assert_eq!(s.drag_end, Some(PointI::new(10, 20)));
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
        assert!(
            from_drag(
                "curved",
                VectorShapeKind::Arrow {
                    head_size: 8,
                    curved: true
                },
                PointI::new(0, 0),
                PointI::new(5, 5),
                style()
            )
            .is_err()
        );
        let bar = from_drag(
            "bar",
            VectorShapeKind::Rectangle { corner_radius: 0 },
            PointI::new(0, 95),
            PointI::new(199, 104),
            style(),
        )
        .unwrap();
        let rotated = rotate(&bar, 90).unwrap();
        assert!(hit_test(&rotated, PointI::new(100, 5)));
        assert!(!hit_test(&rotated, PointI::new(5, 100)));
        assert!(hit_test(&bar, PointI::new(5, 100)));
        assert!(!hit_test(&bar, PointI::new(100, 5)));
    }
}
