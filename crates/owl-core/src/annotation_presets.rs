//! ANN-08 deterministic named presets with built-in reset and undoable edits.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AspectPreset {
    pub width: u32,
    pub height: u32,
}
impl AspectPreset {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.width == 0 || self.height == 0 || self.width > 20000 || self.height > 20000 {
            Err("aspect dimensions must be 1..20000")
        } else {
            Ok(())
        }
    }
    pub fn ratio(&self) -> f64 {
        self.width as f64 / self.height as f64
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrandPreset {
    pub id: String,
    pub version: u32,
    pub aspect: AspectPreset,
    pub background: String,
    pub padding: u32,
    pub alignment: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetLibrary {
    pub brand: BrandPreset,
    pub builtin: Vec<AspectPreset>,
    pub custom: Vec<AspectPreset>,
    pub history: Vec<BrandPreset>,
    pub redo: Vec<BrandPreset>,
}
impl PresetLibrary {
    pub fn new() -> Self {
        let brand = BrandPreset {
            id: "owl-default".into(),
            version: 1,
            aspect: AspectPreset {
                width: 16,
                height: 9,
            },
            background: "midnight".into(),
            padding: 64,
            alignment: "center".into(),
        };
        let builtin = vec![
            AspectPreset {
                width: 1,
                height: 1,
            },
            AspectPreset {
                width: 16,
                height: 9,
            },
            AspectPreset {
                width: 4,
                height: 3,
            },
            AspectPreset {
                width: 9,
                height: 16,
            },
        ];
        Self {
            brand,
            builtin,
            custom: vec![],
            history: vec![],
            redo: vec![],
        }
    }
    pub fn save(&mut self, next: BrandPreset) -> Result<(), &'static str> {
        next.aspect.validate()?;
        if next.id.trim().is_empty() || next.padding > 512 {
            return Err("preset id/padding invalid");
        }
        let before = self.brand.clone();
        let mut next = next;
        let highest = std::iter::once(&self.brand)
            .chain(self.history.iter())
            .chain(self.redo.iter())
            .map(|preset| preset.version)
            .max()
            .unwrap_or(0);
        next.version = highest.saturating_add(1);
        self.history.push(before);
        self.redo.clear();
        self.brand = next;
        Ok(())
    }
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.history.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.brand, prev));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.history.push(std::mem::replace(&mut self.brand, next));
        true
    }
    pub fn reset_builtin(&mut self) {
        self.custom.clear();
    }
    pub fn add_custom(&mut self, aspect: AspectPreset) -> Result<(), &'static str> {
        aspect.validate()?;
        if !self.custom.contains(&aspect) {
            self.custom.push(aspect);
        }
        Ok(())
    }
}
impl Default for PresetLibrary {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brand_changes_version_and_undo_redo_deterministically() {
        let mut l = PresetLibrary::new();
        let before = l.brand.clone();
        let mut next = l.brand.clone();
        next.padding = 96;
        next.background = "paper".into();
        l.save(next.clone()).unwrap();
        assert_eq!(l.brand.version, 2);
        assert_eq!(l.brand.padding, 96);
        assert_eq!(l.brand.background, "paper");
        assert_eq!(l.brand.id, "owl-default");
        assert!(l.undo());
        assert_eq!(l.brand, before);
        assert!(l.redo());
        assert_eq!(l.brand.version, 2);
        assert!(l.undo());
        let mut alternate = l.brand.clone();
        alternate.background = "forest".into();
        l.save(alternate).unwrap();
        assert_eq!(l.brand.version, 3);
        assert_eq!(l.brand.background, "forest");
    }
    #[test]
    fn invalid_dims_rejected_and_builtin_reset_keeps_brand() {
        let mut l = PresetLibrary::new();
        assert!(
            l.add_custom(AspectPreset {
                width: 0,
                height: 9
            })
            .is_err()
        );
        l.add_custom(AspectPreset {
            width: 2,
            height: 1,
        })
        .unwrap();
        let mut bad = l.brand.clone();
        bad.aspect.height = 0;
        assert!(l.save(bad).is_err());
        assert_eq!(l.brand.version, 1);
        l.reset_builtin();
        assert!(l.custom.is_empty());
        assert_eq!(l.brand.id, "owl-default");
    }
}
