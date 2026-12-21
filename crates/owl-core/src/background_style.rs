//! ANN-07 background studio style and deterministic layout calculation.
use crate::annotation_presets::AspectPreset;
use crate::color_style::RgbaColor;
use crate::geometry::RectI;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackgroundPaint {
    Solid(RgbaColor),
    Gradient {
        start: RgbaColor,
        end: RgbaColor,
        angle_degrees: i16,
    },
    Wallpaper {
        preset: String,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundStyle {
    pub paint: BackgroundPaint,
    pub padding: u32,
    pub shadow: bool,
    pub corner_radius: u32,
    pub aspect: Option<AspectPreset>,
}
impl Default for BackgroundStyle {
    fn default() -> Self {
        Self {
            paint: BackgroundPaint::Solid(RgbaColor {
                r: 7,
                g: 12,
                b: 24,
                a: 255,
            }),
            padding: 64,
            shadow: true,
            corner_radius: 16,
            aspect: None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundLayout {
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub source_rect: RectI,
}
impl BackgroundStyle {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.padding > 512 || self.corner_radius > 256 {
            return Err("padding/radius out of range");
        }
        if let Some(a) = &self.aspect {
            a.validate()?;
        }
        if let BackgroundPaint::Wallpaper { preset } = &self.paint {
            if preset.trim().is_empty() {
                return Err("wallpaper preset empty");
            }
        }
        Ok(())
    }
    pub fn layout(&self, source_w: u32, source_h: u32) -> Result<BackgroundLayout, &'static str> {
        self.validate()?;
        if source_w == 0 || source_h == 0 {
            return Err("source dimensions required");
        }
        let required_w = source_w
            .checked_add(self.padding * 2)
            .ok_or("canvas overflow")?;
        let required_h = source_h
            .checked_add(self.padding * 2)
            .ok_or("canvas overflow")?;
        let (canvas_w, canvas_h) = if let Some(aspect) = &self.aspect {
            let mut w = required_w.max(
                (required_h as u64 * aspect.width as u64).div_ceil(aspect.height as u64) as u32,
            );
            let h;
            loop {
                let want_h =
                    ((w as u64 * aspect.height as u64).div_ceil(aspect.width as u64)) as u32;
                if want_h >= required_h {
                    h = want_h;
                    break;
                }
                w = w.saturating_add(1);
            }
            (w, h)
        } else {
            (required_w, required_h)
        };
        let x = ((canvas_w - source_w) / 2) as i32;
        let y = ((canvas_h - source_h) / 2) as i32;
        Ok(BackgroundLayout {
            canvas_width: canvas_w,
            canvas_height: canvas_h,
            source_rect: RectI::new(x, y, source_w as i32, source_h as i32),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn padding_and_aspect_layout_centers_source_exactly() {
        let mut s = BackgroundStyle::default();
        let plain = s.layout(800, 600).unwrap();
        assert_eq!((plain.canvas_width, plain.canvas_height), (928, 728));
        assert_eq!(plain.source_rect, RectI::new(64, 64, 800, 600));
        s.aspect = Some(AspectPreset {
            width: 1,
            height: 1,
        });
        let square = s.layout(800, 600).unwrap();
        assert_eq!(square.canvas_width, square.canvas_height);
        assert_eq!(
            square.source_rect,
            RectI::new(
                (square.canvas_width as i32 - 800) / 2,
                (square.canvas_height as i32 - 600) / 2,
                800,
                600
            )
        );
        assert!(square.source_rect.x >= 64 && square.source_rect.y >= 64);
    }
    #[test]
    fn invalid_settings_are_rejected_and_wallpaper_serializes() {
        assert!(
            BackgroundStyle {
                aspect: Some(AspectPreset {
                    width: 0,
                    height: 1
                }),
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            BackgroundStyle {
                padding: 513,
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            BackgroundStyle {
                paint: BackgroundPaint::Wallpaper { preset: " ".into() },
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        let style = BackgroundStyle {
            paint: BackgroundPaint::Gradient {
                start: RgbaColor {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 255,
                },
                end: RgbaColor {
                    r: 255,
                    g: 255,
                    b: 255,
                    a: 255,
                },
                angle_degrees: 45,
            },
            ..Default::default()
        };
        assert_eq!(
            serde_json::from_str::<BackgroundStyle>(&serde_json::to_string(&style).unwrap())
                .unwrap(),
            style
        );
        assert!(style.layout(0, 1).is_err());
    }
}
