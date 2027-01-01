//! The editor's scene (SMO-381): the shapes over a capture and how the picture
//! is framed. `src/lib/annotate.ts` holds the same model, and
//! `contracts/scene.golden.json` keeps the two the same. Project files and
//! autosave store it, so it is checked as something that came from disk.
use crate::geometry::PointI;
use crate::image_transform::Frame;
use crate::vector_shapes::RedactionMode;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// What the editor can export, so a scene can always be drawn.
pub const MAX_SCENE_SHAPES: usize = 2000;
/// Far past any capture, and small enough that arithmetic on it cannot overflow.
pub const MAX_COORDINATE: i32 = 1_000_000;
/// Points in one pencil stroke.
pub const MAX_POINTS: usize = 100_000;
pub const MAX_TEXT_BYTES: usize = 20_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// Bottom-most first.
    pub shapes: Vec<SceneShape>,
    pub frame: Frame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShapeKind {
    Box,
    FilledBox,
    Ellipse,
    Line,
    Arrow,
    Redact,
    Highlighter,
    Spotlight,
    Pencil,
    Counter,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArrowKind {
    Straight,
    Curved,
    Tapered,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextFont {
    Sans,
    Serif,
    Mono,
}

/// One mark, in the capture's own pixels. A setting is absent when the editor
/// never set it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SceneShape {
    pub id: String,
    pub kind: ShapeKind,
    pub start: PointI,
    pub end: PointI,
    /// `#RRGGBB`.
    pub color: String,
    pub width: u16,
    pub opacity: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<ArrowKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<RedactionMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<TextAlign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<TextFont>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<PointI>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<Vec<PointI>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    /// A counter that starts the numbering again at 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart: Option<bool>,
}

fn is_color(value: &str) -> bool {
    value
        .strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn on_the_plane(point: &PointI) -> bool {
    point.x.abs() <= MAX_COORDINATE && point.y.abs() <= MAX_COORDINATE
}

impl Scene {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.shapes.len() > MAX_SCENE_SHAPES {
            return Err("there are too many shapes");
        }
        let mut ids = HashSet::new();
        for shape in &self.shapes {
            if shape.id.is_empty() || shape.id.len() > 64 || !ids.insert(shape.id.as_str()) {
                return Err("a shape has no name of its own");
            }
            if !is_color(&shape.color) {
                return Err("a shape has no usable colour");
            }
            // The limits of what the editor offers and the exporter accepts.
            if !(1..=64).contains(&shape.width)
                || shape.opacity > 100
                || shape.strength.is_some_and(|strength| strength > 100)
                || shape.dim.is_some_and(|dim| dim > 95)
                || shape
                    .font_size
                    .is_some_and(|size| !(1..=500).contains(&size))
                || shape
                    .rotation
                    .is_some_and(|turn| !(-360..=360).contains(&turn))
            {
                return Err("a shape has a setting Owl does not offer");
            }
            let points = shape.points.as_deref().unwrap_or_default();
            if points.len() > MAX_POINTS {
                return Err("a stroke is too long");
            }
            if !points
                .iter()
                .chain(shape.control.iter())
                .chain([&shape.start, &shape.end])
                .all(on_the_plane)
            {
                return Err("a shape is far outside the picture");
            }
            if shape
                .text
                .as_ref()
                .is_some_and(|t| t.len() > MAX_TEXT_BYTES)
            {
                return Err("a text is too long");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const GOLDEN: &str = include_str!("../../../contracts/scene.golden.json");

    fn golden() -> Value {
        serde_json::from_str(GOLDEN).unwrap()
    }

    #[test]
    fn a_scene_round_trips_without_loss() {
        let scene: Scene = serde_json::from_str(GOLDEN).unwrap();
        scene.validate().unwrap();
        assert_eq!(scene.shapes.len(), 12);
        assert_eq!(serde_json::to_value(&scene).unwrap(), golden());
    }

    /// Dropping what it does not know would lose it at the next save.
    #[test]
    fn a_scene_with_something_unknown_is_refused() {
        for (pointer, field) in [("", "extra"), ("/shapes/0", "extra"), ("/frame", "extra")] {
            let mut value = golden();
            value.pointer_mut(pointer).unwrap()[field] = json!(1);
            assert!(serde_json::from_value::<Scene>(value).is_err(), "{pointer}");
        }
    }

    #[test]
    fn a_scene_that_could_not_have_been_drawn_is_refused() {
        let scene: Scene = serde_json::from_str(GOLDEN).unwrap();
        let spoiled = |change: fn(&mut Scene)| {
            let mut copy = scene.clone();
            change(&mut copy);
            copy.validate().is_err()
        };
        assert!(spoiled(|s| s.shapes[1].id = s.shapes[0].id.clone()));
        assert!(spoiled(|s| s.shapes[0].id.clear()));
        assert!(spoiled(|s| s.shapes[0].color = "red".into()));
        assert!(spoiled(|s| s.shapes[0].start.x = MAX_COORDINATE + 1));
        assert!(spoiled(|s| s.shapes[0].width = 0));
        assert!(spoiled(|s| s.shapes[0].width = 500));
        assert!(spoiled(|s| s.shapes[0].opacity = 101));
        assert!(spoiled(|s| s.shapes[0].rotation = Some(1000)));
        assert!(spoiled(|s| s.shapes[6].strength = Some(101)));
        assert!(spoiled(|s| s.shapes[8].dim = Some(96)));
        assert!(spoiled(|s| s.shapes[11].font_size = Some(0)));
        assert!(spoiled(|s| s.shapes[11].font_size = Some(5000)));
        assert!(spoiled(
            |s| s.shapes[9].points = Some(vec![PointI::new(0, 0); MAX_POINTS + 1])
        ));
        assert!(spoiled(
            |s| s.shapes[11].text = Some("a".repeat(MAX_TEXT_BYTES + 1))
        ));
        assert!(spoiled(
            |s| s.shapes = vec![s.shapes[0].clone(); MAX_SCENE_SHAPES + 1]
        ));
    }
}
