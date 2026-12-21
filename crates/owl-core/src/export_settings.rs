//! EXP-02 deterministic video export settings validation and size estimate.
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ExportSettingsError {
    #[error("frame rate must be between 1 and 120 fps")]
    InvalidFps,
    #[error("quality must be between 1 and 100")]
    InvalidQuality,
    #[error("source dimensions must be positive")]
    InvalidSource,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExportResolution {
    #[default]
    Source,
    P1080,
    P4K,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExportContainer {
    #[default]
    Mp4H264,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VideoExportSettings {
    pub resolution: ExportResolution,
    pub fps: u32,
    pub quality: u8,
    pub include_audio: bool,
    pub container: ExportContainer,
}
impl Default for VideoExportSettings {
    fn default() -> Self {
        Self {
            resolution: ExportResolution::P1080,
            fps: 30,
            quality: 80,
            include_audio: true,
            container: ExportContainer::Mp4H264,
        }
    }
}
impl VideoExportSettings {
    pub fn validate(&self) -> Result<(), ExportSettingsError> {
        if self.fps == 0 || self.fps > 120 {
            return Err(ExportSettingsError::InvalidFps);
        }
        if self.quality == 0 || self.quality > 100 {
            return Err(ExportSettingsError::InvalidQuality);
        }
        Ok(())
    }
    pub fn dimensions(
        &self,
        source_w: u32,
        source_h: u32,
    ) -> Result<(u32, u32), ExportSettingsError> {
        if source_w == 0 || source_h == 0 {
            return Err(ExportSettingsError::InvalidSource);
        }
        Ok(match self.resolution {
            ExportResolution::Source => (source_w, source_h),
            ExportResolution::P1080 => (1920, 1080),
            ExportResolution::P4K => (3840, 2160),
        })
    }
    /// Conservative planning estimate only; actual encoder output is recorded by EXP-06.
    pub fn plan(
        &self,
        source_w: u32,
        source_h: u32,
        duration_ms: u64,
    ) -> Result<ExportPlan, ExportSettingsError> {
        self.validate()?;
        let (w, h) = self.dimensions(source_w, source_h)?;
        let pixels = u64::from(w) * u64::from(h);
        let quality_factor = 250 + u64::from(self.quality) * 8; // bits/sec coefficient heuristic
        let fps_factor = u64::from(self.fps);
        let video_bps = pixels / 1000 * quality_factor * fps_factor / 100;
        let audio_bps = if self.include_audio { 128_000 } else { 0 };
        let total_bps = video_bps + audio_bps;
        let estimated_bytes = total_bps.saturating_mul(duration_ms) / 8000;
        let mut warnings = Vec::new();
        if self.resolution != ExportResolution::Source && (source_w < w || source_h < h) {
            warnings.push("Upscaling source may soften detail".into());
        }
        if self.resolution == ExportResolution::Source && (w > 3840 || h > 2160) {
            warnings.push("Source resolution exceeds 4K; export may be slow".into());
        }
        Ok(ExportPlan {
            width: w,
            height: h,
            fps: self.fps,
            container: self.container,
            include_audio: self.include_audio,
            estimated_bytes,
            warnings,
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPlan {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub container: ExportContainer,
    pub include_audio: bool,
    pub estimated_bytes: u64,
    pub warnings: Vec<String>,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_bounds_and_plan_resolution() {
        let s = VideoExportSettings::default();
        assert_eq!(s.dimensions(800, 600).unwrap(), (1920, 1080));
        assert_eq!(
            s.plan(800, 600, 60_000).unwrap().warnings,
            vec!["Upscaling source may soften detail".to_string()]
        );
        assert_eq!(
            VideoExportSettings {
                fps: 0,
                ..s.clone()
            }
            .validate(),
            Err(ExportSettingsError::InvalidFps)
        );
        assert_eq!(
            VideoExportSettings {
                fps: 121,
                ..s.clone()
            }
            .validate(),
            Err(ExportSettingsError::InvalidFps)
        );
        assert_eq!(
            VideoExportSettings {
                quality: 0,
                ..s.clone()
            }
            .validate(),
            Err(ExportSettingsError::InvalidQuality)
        );
        assert_eq!(s.dimensions(0, 1), Err(ExportSettingsError::InvalidSource));
        assert_eq!(
            VideoExportSettings {
                resolution: ExportResolution::Source,
                ..s
            }
            .dimensions(2560, 1440)
            .unwrap(),
            (2560, 1440)
        );
    }
    #[test]
    fn estimate_increases_with_quality_fps_and_duration_and_roundtrips() {
        let s = VideoExportSettings::default();
        let base = s.plan(1920, 1080, 10_000).unwrap().estimated_bytes;
        assert!(
            VideoExportSettings {
                quality: 95,
                ..s.clone()
            }
            .plan(1920, 1080, 10_000)
            .unwrap()
            .estimated_bytes
                > base
        );
        assert!(
            VideoExportSettings {
                fps: 60,
                ..s.clone()
            }
            .plan(1920, 1080, 10_000)
            .unwrap()
            .estimated_bytes
                > base
        );
        assert!(s.plan(1920, 1080, 20_000).unwrap().estimated_bytes > base);
        assert_eq!(
            serde_json::from_str::<VideoExportSettings>(&serde_json::to_string(&s).unwrap())
                .unwrap(),
            s
        );
    }
}
