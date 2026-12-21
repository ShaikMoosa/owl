//! ANN-07 background studio style and deterministic layout calculation.
use crate::annotation_presets::AspectPreset;
use crate::color_style::RgbaColor;
use crate::geometry::RectI;
use serde::{Deserialize, Serialize};
pub const MAX_COMPOSITE_PIXELS: u64 = 25_000_000;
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
    BlurredSource {
        radius: u32,
    },
    UploadedBackground,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundAlignment {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundStyle {
    pub paint: BackgroundPaint,
    pub padding: u32,
    pub shadow: bool,
    pub corner_radius: u32,
    pub aspect: Option<AspectPreset>,
    #[serde(default)]
    pub alignment: BackgroundAlignment,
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
            shadow: false,
            corner_radius: 0,
            aspect: None,
            alignment: BackgroundAlignment::Center,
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
        let required_w = u64::from(source_w)
            .checked_add(u64::from(self.padding) * 2)
            .ok_or("canvas overflow")?;
        let required_h = u64::from(source_h)
            .checked_add(u64::from(self.padding) * 2)
            .ok_or("canvas overflow")?;
        if required_w > u64::from(u32::MAX) || required_h > u64::from(u32::MAX) {
            return Err("canvas dimensions exceed platform limits");
        }
        let (canvas_w, canvas_h) = if let Some(aspect) = &self.aspect {
            let aw = i128::from(aspect.width);
            let ah = i128::from(aspect.height);
            let req_w = i128::from(required_w);
            let req_h = i128::from(required_h);
            let w = req_w.max((req_h * aw + ah - 1) / ah);
            let h = (w * ah + aw - 1) / aw;
            if w > i128::from(u32::MAX) || h > i128::from(u32::MAX) {
                return Err("canvas dimensions exceed platform limits");
            }
            (w as u64, h as u64)
        } else {
            (required_w, required_h)
        };
        if canvas_w.saturating_mul(canvas_h) > MAX_COMPOSITE_PIXELS {
            return Err("canvas exceeds the output pixel budget");
        }
        let canvas_w = canvas_w as u32;
        let canvas_h = canvas_h as u32;
        let extra_w = i64::from(canvas_w - source_w);
        let extra_h = i64::from(canvas_h - source_h);
        let padding = i64::from(self.padding);
        let horizontal = match self.alignment {
            BackgroundAlignment::TopLeft
            | BackgroundAlignment::Left
            | BackgroundAlignment::BottomLeft => padding,
            BackgroundAlignment::TopRight
            | BackgroundAlignment::Right
            | BackgroundAlignment::BottomRight => extra_w - padding,
            _ => extra_w / 2,
        };
        let vertical = match self.alignment {
            BackgroundAlignment::TopLeft
            | BackgroundAlignment::Top
            | BackgroundAlignment::TopRight => padding,
            BackgroundAlignment::BottomLeft
            | BackgroundAlignment::Bottom
            | BackgroundAlignment::BottomRight => extra_h - padding,
            _ => extra_h / 2,
        };
        let x = horizontal.clamp(0, extra_w) as i32;
        let y = vertical.clamp(0, extra_h) as i32;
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
        let skinny = BackgroundStyle {
            paint: BackgroundPaint::Solid(RgbaColor {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            }),
            padding: 0,
            aspect: Some(AspectPreset {
                width: 20_000,
                height: 1,
            }),
            ..Default::default()
        };
        assert!(skinny.layout(1, 300_000).is_err());
        let huge = BackgroundStyle {
            padding: 0,
            aspect: Some(AspectPreset {
                width: 500,
                height: 1,
            }),
            ..Default::default()
        };
        assert!(huge.layout(1920, 1080).is_err());
    }
    #[test]
    fn alignment_presets_anchor_source_inside_padded_canvas() {
        let mut style = BackgroundStyle {
            aspect: Some(AspectPreset {
                width: 4,
                height: 1,
            }),
            padding: 64,
            ..Default::default()
        };
        let centered = style.layout(800, 600).unwrap();
        assert_eq!(centered.canvas_width, 2912);
        assert_eq!(centered.source_rect.x, 1056);
        style.alignment = BackgroundAlignment::TopLeft;
        assert_eq!(style.layout(800, 600).unwrap().source_rect.x, 64);
        style.alignment = BackgroundAlignment::BottomRight;
        assert_eq!(style.layout(800, 600).unwrap().source_rect.x, 2048);
        style.alignment = BackgroundAlignment::Bottom;
        assert_eq!(style.layout(800, 600).unwrap().source_rect.x, 1056);
    }
}
