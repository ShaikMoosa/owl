//! ANN-05 color parsing and saved palette model.
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ColorError {
    #[error("color must be #RRGGBB or #RRGGBBAA")]
    InvalidHex,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}
impl RgbaColor {
    pub fn parse_hex(input: &str) -> Result<Self, ColorError> {
        let hex = input.strip_prefix('#').ok_or(ColorError::InvalidHex)?;
        if hex.len() != 6 && hex.len() != 8 {
            return Err(ColorError::InvalidHex);
        }
        let byte = |start: usize| {
            u8::from_str_radix(&hex[start..start + 2], 16).map_err(|_| ColorError::InvalidHex)
        };
        Ok(Self {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
            a: if hex.len() == 8 { byte(6)? } else { 255 },
        })
    }
    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnotationStyle {
    pub stroke: RgbaColor,
    pub fill: Option<RgbaColor>,
    pub stroke_width: u16,
    pub opacity: u8,
}
impl AnnotationStyle {
    pub fn validate(&self) -> Result<(), ColorError> {
        if self.opacity > 100 || self.stroke_width == 0 || self.stroke_width > 100 {
            return Err(ColorError::InvalidHex);
        }
        Ok(())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ColorPalette {
    pub recent: Vec<RgbaColor>,
    pub saved: Vec<RgbaColor>,
}
impl ColorPalette {
    pub fn remember(&mut self, color: RgbaColor) {
        self.recent.retain(|c| *c != color);
        self.recent.insert(0, color);
        self.recent.truncate(8);
    }
    pub fn save(&mut self, color: RgbaColor) {
        if !self.saved.contains(&color) {
            self.saved.push(color);
        }
    }
    pub fn remove_saved(&mut self, color: RgbaColor) -> bool {
        let before = self.saved.len();
        self.saved.retain(|c| *c != color);
        before != self.saved.len()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_rgb_rgba_roundtrip_and_invalid_rejected() {
        let c = RgbaColor::parse_hex("#3585FF").unwrap();
        assert_eq!(c.to_hex(), "#3585ff");
        assert_eq!((c.r, c.a), (0x35, 255));
        assert_eq!(
            RgbaColor::parse_hex("#01020304").unwrap().to_hex(),
            "#01020304"
        );
        for bad in ["35FF", "#GGGGGG", "#123", "", "#123456789"] {
            assert_eq!(RgbaColor::parse_hex(bad), Err(ColorError::InvalidHex));
        }
    }
    #[test]
    fn recent_is_deduped_mru_and_saved_palette_persists() {
        let colors: Vec<_> = (0..10)
            .map(|i| RgbaColor {
                r: i,
                g: 0,
                b: 0,
                a: 255,
            })
            .collect();
        let mut p = ColorPalette::default();
        for c in &colors {
            p.remember(*c);
        }
        p.remember(colors[3]);
        assert_eq!(p.recent.len(), 8);
        assert_eq!(p.recent[0], colors[3]);
        assert_eq!(p.recent.iter().filter(|c| **c == colors[3]).count(), 1);
        p.save(colors[1]);
        p.save(colors[1]);
        assert_eq!(p.saved.len(), 1);
        let restored: ColorPalette =
            serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(restored, p);
        assert!(p.remove_saved(colors[1]));
        assert!(p.saved.is_empty());
    }
    #[test]
    fn style_validation_bounds() {
        let color = RgbaColor {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        let mut s = AnnotationStyle {
            stroke: color,
            fill: None,
            stroke_width: 2,
            opacity: 100,
        };
        assert!(s.validate().is_ok());
        s.opacity = 101;
        assert!(s.validate().is_err());
        s.opacity = 50;
        s.stroke_width = 0;
        assert!(s.validate().is_err());
    }
}
