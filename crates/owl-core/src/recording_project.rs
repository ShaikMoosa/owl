//! REC-08 recording capability manifest for Standard vs Studio reopen flows.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

static MANIFEST_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Error)]
pub enum RecordingProjectError {
    #[error("recording manifest I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid recording manifest: {0}")]
    Invalid(String),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingMode {
    Standard,
    Gif,
    Studio,
}
impl RecordingMode {
    pub fn copy(self) -> &'static str {
        match self {
            Self::Standard => {
                "Standard: finalized video plus optional audio; separate editable raw tracks are not guaranteed."
            }
            Self::Gif => {
                "GIF: short silent shareable loop; audio/camera/editing tracks are unavailable."
            }
            Self::Studio => {
                "Studio: editable video, microphone, system audio, camera and input-signal tracks are preserved when captured."
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackCapability {
    pub available: bool,
    pub reason: Option<String>,
}
impl TrackCapability {
    fn yes() -> Self {
        Self {
            available: true,
            reason: None,
        }
    }
    fn no(r: &str) -> Self {
        Self {
            available: false,
            reason: Some(r.into()),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingManifest {
    pub schema_version: u32,
    pub title: String,
    pub mode: RecordingMode,
    pub mode_copy: String,
    pub duration_ms: u64,
    pub source_tracks: BTreeMap<String, TrackCapability>,
    pub capture_track_ids: BTreeMap<String, String>,
}
/// Capability flags are explicitly unavailable in restricted modes so UI never
/// promises editing controls that the recording can no longer support.
pub fn build_manifest(
    title: impl Into<String>,
    mode: RecordingMode,
    duration_ms: u64,
    captured: &BTreeMap<String, String>,
) -> Result<RecordingManifest, RecordingProjectError> {
    let title = title.into();
    if title.trim().is_empty() {
        return Err(RecordingProjectError::Invalid("title is empty".into()));
    }
    let mut source_tracks = BTreeMap::new();
    let mut capture_track_ids = BTreeMap::new();
    for (name, present) in [
        ("video", true),
        ("microphone", mode == RecordingMode::Studio),
        ("system_audio", mode == RecordingMode::Studio),
        ("camera", mode == RecordingMode::Studio),
        ("input_signals", mode == RecordingMode::Studio),
        ("editable_raw_tracks", mode == RecordingMode::Studio),
    ] {
        if present {
            source_tracks.insert(name.into(), TrackCapability::yes());
            if let Some(id) = captured.get(name) {
                capture_track_ids.insert(name.into(), id.clone());
            } else if name != "editable_raw_tracks" {
                source_tracks.insert(
                    name.into(),
                    TrackCapability::no("No source was captured for this optional track"),
                );
            }
        } else {
            source_tracks.insert(name.into(), TrackCapability::no(match mode { RecordingMode::Gif => "GIF mode records no separate editable tracks", _ => "Standard mode does not preserve this editable raw track; record in Studio to edit it" }));
        }
    }
    Ok(RecordingManifest {
        schema_version: 1,
        title,
        mode,
        mode_copy: mode.copy().into(),
        duration_ms,
        source_tracks,
        capture_track_ids,
    })
}
/// Atomically publish manifest bytes: temp in same directory, sync, rename.
pub fn finalize_manifest_atomic(
    path: &Path,
    manifest: &RecordingManifest,
) -> Result<(), RecordingProjectError> {
    if manifest.duration_ms == 0 {
        return Err(RecordingProjectError::Invalid(
            "duration must be positive".into(),
        ));
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".{}.{}.{}.part",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("recording"),
        std::process::id(),
        MANIFEST_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let bytes = serde_json::to_vec_pretty(manifest)
        .map_err(|e| RecordingProjectError::Invalid(e.to_string()))?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}
pub fn reopen_manifest(path: &Path) -> Result<RecordingManifest, RecordingProjectError> {
    let bytes = fs::read(path)?;
    let manifest: RecordingManifest = serde_json::from_slice(&bytes)
        .map_err(|e| RecordingProjectError::Invalid(e.to_string()))?;
    if manifest.schema_version != 1 {
        return Err(RecordingProjectError::Invalid(format!(
            "unsupported schema {}",
            manifest.schema_version
        )));
    }
    Ok(manifest)
}
impl RecordingManifest {
    pub fn missing_editable_tracks(&self) -> Vec<&str> {
        self.source_tracks
            .iter()
            .filter(|(_, c)| !c.available)
            .map(|(k, _)| k.as_str())
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn tmp() -> tempfile::TempDir {
        let b = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        fs::create_dir_all(&b).unwrap();
        tempfile::tempdir_in(b).unwrap()
    }
    #[test]
    fn standard_and_gif_explicitly_report_unavailable_studio_tracks() {
        let mut captured = BTreeMap::new();
        captured.insert("video".into(), "v1".into());
        let standard = build_manifest("Demo", RecordingMode::Standard, 5000, &captured).unwrap();
        assert!(standard.source_tracks["video"].available);
        for k in ["camera", "input_signals", "editable_raw_tracks"] {
            assert!(!standard.source_tracks[k].available);
            assert!(standard.source_tracks[k].reason.is_some());
        }
        assert!(standard.mode_copy.contains("Standard"));
        assert!(standard.missing_editable_tracks().contains(&"camera"));
        let gif = build_manifest("Loop", RecordingMode::Gif, 1000, &captured).unwrap();
        for k in ["microphone", "system_audio", "camera", "input_signals"] {
            assert!(!gif.source_tracks[k].available);
        }
    }
    #[test]
    fn studio_reports_available_captured_tracks_and_missing_optional_with_reason() {
        let mut captured = BTreeMap::new();
        for (k, v) in [
            ("video", "v"),
            ("microphone", "m"),
            ("system_audio", "s"),
            ("camera", "c"),
            ("input_signals", "i"),
        ] {
            captured.insert(k.into(), v.into());
        }
        let m = build_manifest("Studio", RecordingMode::Studio, 9000, &captured).unwrap();
        assert_eq!(m.mode_copy, RecordingMode::Studio.copy());
        assert_eq!(m.capture_track_ids["microphone"], "m");
        for k in [
            "video",
            "microphone",
            "system_audio",
            "camera",
            "input_signals",
            "editable_raw_tracks",
        ] {
            assert!(m.source_tracks[k].available, "{k}");
        }
        let partial = build_manifest("Studio", RecordingMode::Studio, 1, &BTreeMap::new()).unwrap();
        assert!(!partial.source_tracks["camera"].available);
        assert!(partial.source_tracks["camera"].reason.is_some());
        assert!(build_manifest("", RecordingMode::Studio, 1, &captured).is_err());
    }
    #[test]
    fn manifest_roundtrips_and_atomic_finalize_rejects_zero_duration() {
        let dir = tmp();
        let p = dir.path().join("capture.owlrec.json");
        let mut c = BTreeMap::new();
        c.insert("video".into(), "v".into());
        let m = build_manifest("Demo", RecordingMode::Standard, 5000, &c).unwrap();
        finalize_manifest_atomic(&p, &m).unwrap();
        assert_eq!(reopen_manifest(&p).unwrap(), m);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        let mut updated = m.clone();
        updated.duration_ms = 6000;
        finalize_manifest_atomic(&p, &updated).unwrap();
        assert_eq!(reopen_manifest(&p).unwrap(), updated);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        let bad = RecordingManifest {
            duration_ms: 0,
            ..m
        };
        assert!(finalize_manifest_atomic(&p, &bad).is_err());
        assert!(reopen_manifest(&p).is_ok());
    }
}
