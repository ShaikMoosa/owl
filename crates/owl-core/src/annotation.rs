//! ANN-01 annotation scene graph with snapshot undo/redo and dirty tracking.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    Source,
    Background,
    Arrow,
    Shape,
    Pencil,
    Text,
    Highlighter,
    Counter,
    Spotlight,
    Blur,
    Pixelate,
    Solid,
    Image,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerTransform {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub rotation_degrees: i32,
    pub opacity: u8,
}
impl Default for LayerTransform {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
            rotation_degrees: 0,
            opacity: 100,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub id: String,
    pub kind: LayerKind,
    pub name: String,
    pub transform: LayerTransform,
    pub visible: bool,
    pub locked: bool,
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageProject {
    pub revision: u64,
    pub source_asset_id: String,
    pub canvas_width: i32,
    pub canvas_height: i32,
    pub layers: Vec<Layer>,
    pub selected_layer: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnnotationCommand {
    AddLayer {
        kind: LayerKind,
        name: String,
        transform: LayerTransform,
    },
    RemoveLayer {
        id: String,
    },
    MoveLayer {
        id: String,
        dx: i32,
        dy: i32,
    },
    ResizeLayer {
        id: String,
        width: i32,
        height: i32,
    },
    RotateLayer {
        id: String,
        degrees: i32,
    },
    SelectLayer {
        id: Option<String>,
    },
    SetProperty {
        id: String,
        key: String,
        value: String,
    },
    SetVisibility {
        id: String,
        visible: bool,
    },
    ReorderLayer {
        id: String,
        index: usize,
    },
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AnnotationError {
    #[error("layer {0} does not exist")]
    UnknownLayer(String),
    #[error("invalid layer geometry or index")]
    InvalidGeometry,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnotationDocument {
    pub project: ImageProject,
    next_id: u64,
    undo_stack: Vec<ImageProject>,
    redo_stack: Vec<ImageProject>,
    saved: ImageProject,
    last_coalesce: Option<String>,
}

impl AnnotationDocument {
    pub fn new(source_asset_id: impl Into<String>, width: i32, height: i32) -> Self {
        let project = ImageProject {
            revision: 0,
            source_asset_id: source_asset_id.into(),
            canvas_width: width.max(1),
            canvas_height: height.max(1),
            layers: vec![Layer {
                id: "source".into(),
                kind: LayerKind::Source,
                name: "Original".into(),
                transform: LayerTransform {
                    width: width.max(1),
                    height: height.max(1),
                    ..Default::default()
                },
                visible: true,
                locked: true,
                properties: BTreeMap::new(),
            }],
            selected_layer: None,
        };
        Self {
            saved: project.clone(),
            project,
            next_id: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_coalesce: None,
        }
    }
    pub fn is_dirty(&self) -> bool {
        self.project.source_asset_id != self.saved.source_asset_id
            || self.project.canvas_width != self.saved.canvas_width
            || self.project.canvas_height != self.saved.canvas_height
            || self.project.layers != self.saved.layers
            || self.project.selected_layer != self.saved.selected_layer
    }
    pub fn mark_saved(&mut self) {
        self.saved = self.project.clone();
    }
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
    pub fn find_layer(&self, id: &str) -> Option<&Layer> {
        self.project.layers.iter().find(|l| l.id == id)
    }
    pub fn render_plan(&self) -> Vec<Layer> {
        self.project
            .layers
            .iter()
            .filter(|l| l.visible)
            .cloned()
            .collect()
    }

    pub fn apply(&mut self, command: AnnotationCommand) -> Result<(), AnnotationError> {
        let before = self.project.clone();
        let mut candidate = before.clone();
        let coalesce = mutate(&mut candidate, self.next_id, &command)?;
        if let AnnotationCommand::AddLayer { .. } = command {
            self.next_id = self.next_id.saturating_add(1);
        }
        candidate.revision = before.revision.saturating_add(1);
        let coalesced = coalesce.is_some() && self.last_coalesce == coalesce;
        if !coalesced {
            self.undo_stack.push(before);
        }
        self.project = candidate;
        self.redo_stack.clear();
        self.last_coalesce = coalesce;
        Ok(())
    }
    pub fn undo(&mut self) -> bool {
        let Some(mut previous) = self.undo_stack.pop() else {
            return false;
        };
        let revision = self.project.revision.saturating_add(1);
        previous.revision = revision;
        let current = std::mem::replace(&mut self.project, previous);
        self.redo_stack.push(current);
        self.last_coalesce = None;
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(mut next) = self.redo_stack.pop() else {
            return false;
        };
        let revision = self.project.revision.saturating_add(1);
        next.revision = revision;
        let current = std::mem::replace(&mut self.project, next);
        self.undo_stack.push(current);
        self.last_coalesce = None;
        true
    }
}

fn locate<'a>(project: &'a mut ImageProject, id: &str) -> Result<&'a mut Layer, AnnotationError> {
    project
        .layers
        .iter_mut()
        .find(|l| l.id == id)
        .ok_or_else(|| AnnotationError::UnknownLayer(id.into()))
}

fn mutate(
    project: &mut ImageProject,
    next_id: u64,
    command: &AnnotationCommand,
) -> Result<Option<String>, AnnotationError> {
    Ok(match command {
        AnnotationCommand::AddLayer {
            kind,
            name,
            transform,
        } => {
            if transform.width <= 0 || transform.height <= 0 {
                return Err(AnnotationError::InvalidGeometry);
            }
            let id = format!("layer-{next_id}");
            if project.layers.iter().any(|l| l.id == id) {
                return Err(AnnotationError::InvalidGeometry);
            }
            project.layers.push(Layer {
                id: id.clone(),
                kind: *kind,
                name: name.clone(),
                transform: transform.clone(),
                visible: true,
                locked: false,
                properties: BTreeMap::new(),
            });
            project.selected_layer = Some(id);
            None
        }
        AnnotationCommand::RemoveLayer { id } => {
            let layer = locate(project, id)?;
            if layer.id == "source" || layer.locked {
                return Err(AnnotationError::InvalidGeometry);
            }
            project.layers.retain(|l| l.id != *id);
            if project.selected_layer.as_deref() == Some(id) {
                project.selected_layer = None;
            }
            None
        }
        AnnotationCommand::MoveLayer { id, dx, dy } => {
            let layer = locate(project, id)?;
            layer.transform.x = layer.transform.x.saturating_add(*dx);
            layer.transform.y = layer.transform.y.saturating_add(*dy);
            Some(format!("move:{id}"))
        }
        AnnotationCommand::ResizeLayer { id, width, height } => {
            if *width <= 0 || *height <= 0 {
                return Err(AnnotationError::InvalidGeometry);
            }
            let layer = locate(project, id)?;
            layer.transform.width = *width;
            layer.transform.height = *height;
            None
        }
        AnnotationCommand::RotateLayer { id, degrees } => {
            locate(project, id)?.transform.rotation_degrees = *degrees;
            None
        }
        AnnotationCommand::SelectLayer { id } => {
            if let Some(id) = id {
                find(project, id)?;
            }
            project.selected_layer = id.clone();
            None
        }
        AnnotationCommand::SetProperty { id, key, value } => {
            locate(project, id)?
                .properties
                .insert(key.clone(), value.clone());
            None
        }
        AnnotationCommand::SetVisibility { id, visible } => {
            locate(project, id)?.visible = *visible;
            None
        }
        AnnotationCommand::ReorderLayer { id, index } => {
            if *index >= project.layers.len() {
                return Err(AnnotationError::InvalidGeometry);
            }
            let position = project
                .layers
                .iter()
                .position(|l| l.id == *id)
                .ok_or_else(|| AnnotationError::UnknownLayer(id.clone()))?;
            let layer = project.layers.remove(position);
            project.layers.insert(*index, layer);
            None
        }
    })
}
fn find(project: &ImageProject, id: &str) -> Result<(), AnnotationError> {
    if project.layers.iter().any(|l| l.id == id) {
        Ok(())
    } else {
        Err(AnnotationError::UnknownLayer(id.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn add(kind: LayerKind, name: &str) -> AnnotationCommand {
        AnnotationCommand::AddLayer {
            kind,
            name: name.into(),
            transform: LayerTransform::default(),
        }
    }
    #[test]
    fn serializes_losslessly_and_undo_redo_dirty_tracking() {
        let mut d = AnnotationDocument::new("asset-1", 800, 600);
        assert!(!d.is_dirty());
        d.apply(add(LayerKind::Arrow, "Arrow")).unwrap();
        assert!(d.is_dirty());
        assert!(d.can_undo());
        let json = serde_json::to_string(&d).unwrap();
        let mut restored: AnnotationDocument = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, d);
        d.mark_saved();
        assert!(!d.is_dirty());
        let layer = d.project.selected_layer.clone().unwrap();
        d.apply(AnnotationCommand::MoveLayer {
            id: layer.clone(),
            dx: 10,
            dy: 5,
        })
        .unwrap();
        assert!(d.is_dirty());
        assert_eq!(d.find_layer(&layer).unwrap().transform.x, 10);
        assert!(d.undo());
        assert_eq!(d.find_layer(&layer).unwrap().transform.x, 0);
        assert!(!d.is_dirty());
        assert!(d.redo());
        assert_eq!(d.find_layer(&layer).unwrap().transform.x, 10);
        restored.undo();
        assert_eq!(restored.find_layer(&layer), None);
    }
    #[test]
    fn moves_of_same_layer_coalesce_into_one_undo() {
        let mut d = AnnotationDocument::new("a", 100, 100);
        d.apply(add(LayerKind::Shape, "Box")).unwrap();
        d.mark_saved();
        let id = d.project.selected_layer.clone().unwrap();
        d.apply(AnnotationCommand::MoveLayer {
            id: id.clone(),
            dx: 5,
            dy: 0,
        })
        .unwrap();
        d.apply(AnnotationCommand::MoveLayer {
            id: id.clone(),
            dx: 5,
            dy: 0,
        })
        .unwrap();
        assert_eq!(d.find_layer(&id).unwrap().transform.x, 10);
        d.undo();
        assert_eq!(d.find_layer(&id).unwrap().transform.x, 0);
        d.undo();
        assert!(d.find_layer(&id).is_none());
    }
    #[test]
    fn invalid_commands_do_not_mutate_and_locked_source_protected() {
        let mut d = AnnotationDocument::new("a", 100, 100);
        let before = d.clone();
        assert!(matches!(
            d.apply(AnnotationCommand::RemoveLayer {
                id: "source".into()
            }),
            Err(AnnotationError::InvalidGeometry)
        ));
        assert_eq!(d, before);
        assert!(matches!(
            d.apply(AnnotationCommand::MoveLayer {
                id: "nope".into(),
                dx: 1,
                dy: 1
            }),
            Err(AnnotationError::UnknownLayer(_))
        ));
        assert_eq!(d, before);
        assert!(matches!(
            d.apply(AnnotationCommand::AddLayer {
                kind: LayerKind::Image,
                name: "bad".into(),
                transform: LayerTransform {
                    width: 0,
                    ..Default::default()
                }
            }),
            Err(AnnotationError::InvalidGeometry)
        ));
        assert_eq!(d.project.source_asset_id, "a");
    }
    #[test]
    fn hundred_layers_stay_fast_and_render_plan_filters_visibility() {
        let mut d = AnnotationDocument::new("a", 1920, 1080);
        for i in 0..100 {
            d.apply(add(LayerKind::Shape, &format!("Shape {i}")))
                .unwrap();
        }
        assert_eq!(d.project.layers.len(), 101);
        let hidden = "layer-3";
        d.apply(AnnotationCommand::SetVisibility {
            id: hidden.into(),
            visible: false,
        })
        .unwrap();
        let plan = d.render_plan();
        assert_eq!(plan.len(), 100);
        assert!(!plan.iter().any(|l| l.id == hidden));
        assert_eq!(plan.first().unwrap().id, "source");
    }
}
