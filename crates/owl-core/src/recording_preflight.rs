//! REC-01 capability/permission preflight with actionable remediation.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingMode {
    Standard,
    Gif,
    Studio,
}
impl RecordingMode {
    pub fn explanation(self) -> &'static str {
        match self {
            Self::Standard => {
                "Standard: captures the screen and optional audio into a finalized video."
            }
            Self::Gif => {
                "GIF: short silent clip optimized for sharing; video encoding not required."
            }
            Self::Studio => {
                "Studio: records editable screen/audio/input tracks plus encoder; may feel heavier."
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CapabilityState {
    Ready { detail: String },
    Optional { detail: String, remediation: String },
    Error { detail: String, remediation: String },
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingCapabilities {
    pub displays: u32,
    pub windows: u32,
    pub devices: Vec<String>,
    pub microphones: u32,
    pub system_audio: bool,
    pub cameras: u32,
    pub h264_encoder: bool,
    pub signals_supported: bool,
    pub screen_permission: bool,
    pub microphone_permission: bool,
    pub disk_free_mb: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightReport {
    pub mode: RecordingMode,
    pub ready: bool,
    pub explanation: String,
    pub capabilities: BTreeMap<String, CapabilityState>,
    pub default_source: Option<String>,
    pub requirements: Vec<String>,
}

pub fn evaluate(
    mode: RecordingMode,
    caps: &RecordingCapabilities,
    last_used: Option<&str>,
) -> PreflightReport {
    let mut capabilities = BTreeMap::new();
    let screen_ok = caps.screen_permission && caps.displays > 0;
    capabilities.insert(
        "screen".into(),
        if screen_ok {
            CapabilityState::Ready {
                detail: format!("{} display(s), {} window(s)", caps.displays, caps.windows),
            }
        } else {
            CapabilityState::Error {
                detail: "Screen capture permission or display unavailable".into(),
                remediation:
                    "Enable screen recording permission in system settings and rescan displays."
                        .into(),
            }
        },
    );
    let disk_ok = caps.disk_free_mb >= 100;
    capabilities.insert("disk".into(), if disk_ok { CapabilityState::Ready { detail: format!("{} MB free", caps.disk_free_mb) } } else {
        CapabilityState::Error { detail: "Less than 100 MB free".into(), remediation: "Free disk space or choose a different export location before recording.".into() }
    });
    let encoder_required = matches!(mode, RecordingMode::Standard | RecordingMode::Studio);
    capabilities.insert("encoder".into(), if caps.h264_encoder { CapabilityState::Ready { detail: "H.264 encoder available".into() } }
        else if encoder_required { CapabilityState::Error { detail: "No H.264 encoder detected".into(), remediation: "Install/update the platform media encoder or choose GIF mode for a silent short clip.".into() } }
        else { CapabilityState::Optional { detail: "GIF mode does not require H.264".into(), remediation: "Use Standard/Studio only after installing an encoder.".into() } });
    let mic_ok = caps.microphone_permission && caps.microphones > 0;
    capabilities.insert("microphone".into(), if mic_ok { CapabilityState::Ready { detail: format!("{} microphone(s) available", caps.microphones) } }
        else if mode == RecordingMode::Studio { CapabilityState::Error { detail: "Studio narration track unavailable".into(), remediation: "Connect a microphone and allow microphone permission, or switch to Standard without narration.".into() } }
        else { CapabilityState::Optional { detail: "No microphone available".into(), remediation: "Connect a microphone and grant permission, or record without narration.".into() } });
    capabilities.insert("system_audio".into(), if caps.system_audio { CapabilityState::Ready { detail: "System audio loopback available".into() } }
        else { CapabilityState::Optional { detail: "System audio is unavailable".into(), remediation: "Select a loopback output device in sound settings or continue without system audio.".into() } });
    capabilities.insert(
        "camera".into(),
        if caps.cameras > 0 {
            CapabilityState::Ready {
                detail: format!("{} camera(s) available", caps.cameras),
            }
        } else {
            CapabilityState::Optional {
                detail: "No camera available".into(),
                remediation: "Connect a camera or continue without a camera bubble.".into(),
            }
        },
    );
    capabilities.insert(
        "signals".into(),
        if caps.signals_supported {
            CapabilityState::Ready {
                detail: "Pointer/keyboard signal capture available".into(),
            }
        } else if mode == RecordingMode::Studio {
            CapabilityState::Error {
                detail: "Studio input signals are unsupported on this build".into(),
                remediation: "Update Owl or choose Standard recording.".into(),
            }
        } else {
            CapabilityState::Optional {
                detail: "Input signal track not available in this mode".into(),
                remediation:
                    "Use Studio with a build that supports signals to capture input tracks.".into(),
            }
        },
    );
    let ready = !capabilities
        .values()
        .any(|c| matches!(c, CapabilityState::Error { .. }));
    let default_source = last_used
        .filter(|id| caps.devices.iter().any(|d| d == id))
        .map(str::to_string)
        .or_else(|| caps.devices.first().cloned());
    let requirements = match mode {
        RecordingMode::Gif => vec!["screen".into(), "disk".into()],
        RecordingMode::Standard => vec!["screen".into(), "disk".into(), "encoder".into()],
        RecordingMode::Studio => vec![
            "screen".into(),
            "disk".into(),
            "encoder".into(),
            "microphone".into(),
            "signals".into(),
        ],
    };
    PreflightReport {
        mode,
        ready,
        explanation: mode.explanation().into(),
        capabilities,
        default_source,
        requirements,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn caps() -> RecordingCapabilities {
        RecordingCapabilities {
            displays: 1,
            windows: 4,
            devices: vec!["Display 1".into(), "Display 2".into()],
            microphones: 1,
            system_audio: true,
            cameras: 1,
            h264_encoder: true,
            signals_supported: true,
            screen_permission: true,
            microphone_permission: true,
            disk_free_mb: 2048,
        }
    }
    #[test]
    fn ready_machine_reuses_last_source_and_falls_back() {
        let c = caps();
        let r = evaluate(RecordingMode::Standard, &c, Some("Display 2"));
        assert!(r.ready);
        assert_eq!(r.default_source.as_deref(), Some("Display 2"));
        assert_eq!(
            evaluate(RecordingMode::Standard, &c, Some("gone"))
                .default_source
                .as_deref(),
            Some("Display 1")
        );
        assert!(evaluate(RecordingMode::Studio, &c, None).ready);
    }
    #[test]
    fn permission_and_disk_failures_are_actionable() {
        let mut c = caps();
        c.screen_permission = false;
        c.disk_free_mb = 5;
        let r = evaluate(RecordingMode::Standard, &c, None);
        assert!(!r.ready);
        for key in ["screen", "disk"] {
            match &r.capabilities[key] {
                CapabilityState::Error { remediation, .. } => assert!(!remediation.is_empty()),
                _ => panic!("{key} must error"),
            }
        }
    }
    #[test]
    fn missing_optional_devices_have_remediation_and_modes_explain_requirements() {
        let mut c = caps();
        c.microphones = 0;
        c.cameras = 0;
        c.system_audio = false;
        let r = evaluate(RecordingMode::Standard, &c, None);
        assert!(r.ready);
        for key in ["microphone", "camera", "system_audio"] {
            assert!(matches!(
                r.capabilities[key],
                CapabilityState::Optional { .. }
            ));
        }
        let studio = evaluate(RecordingMode::Studio, &c, None);
        assert!(!studio.ready);
        assert!(studio.explanation.contains("Studio"));
        let mut gif = caps();
        gif.h264_encoder = false;
        assert!(evaluate(RecordingMode::Gif, &gif, None).ready);
        assert!(
            evaluate(RecordingMode::Standard, &gif, None).capabilities["encoder"]
                != CapabilityState::Ready { detail: "x".into() }
        );
    }
}
