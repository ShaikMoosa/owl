//! What the desktop app keeps about `.owl` projects (SMO-391): the key that
//! names captures in them, the recent list, and matching a project to its
//! capture.
use crate::editor::export_capture;
use owl_core::codec::{OutputFormat, RawImage, decode_still};
use owl_core::owl_project::{Project, Source, keyed_id, pixel_id};
use owl_core::scene::Scene;
use owl_core::vector_shapes::VectorShape;
use owl_platform_windows::MAX_CAPTURE_PIXELS;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MAX_RECENT: usize = 8;

/// Whether a file's bytes look like a project rather than a picture.
pub fn is_project(bytes: &[u8]) -> bool {
    bytes.trim_ascii_start().starts_with(b"{")
}

fn format_of(bytes: &[u8]) -> Result<OutputFormat, String> {
    if bytes.starts_with(b"\x89PNG") {
        Ok(OutputFormat::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Ok(OutputFormat::Jpeg)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Ok(OutputFormat::Webp)
    } else {
        Err("Owl can open PNG, JPEG and WebP images.".into())
    }
}

/// Under the app data directory.
pub struct Projects {
    root: PathBuf,
}

impl Projects {
    pub fn under(root: &Path) -> Self {
        Self { root: root.into() }
    }

    /// This PC's key, made the first time. A key that cannot be read is an
    /// error and is left alone: a new one would orphan every project.
    pub fn key(&self) -> Result<[u8; 32], String> {
        let path = self.root.join("project.key");
        let failed = |error: std::io::Error| format!("could not use the project key: {error}");
        fs::create_dir_all(&self.root).map_err(failed)?;
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                let mut key = [0; 32];
                let written = getrandom::fill(&mut key)
                    .map_err(|error| format!("could not make the project key: {error}"))
                    .and_then(|()| {
                        file.write_all(&key)
                            .and_then(|()| file.sync_all())
                            .map_err(failed)
                    });
                if written.is_err() {
                    let _ = fs::remove_file(&path);
                }
                written.map(|()| key)
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => fs::read(&path)
                .map_err(failed)?
                .try_into()
                .map_err(|_| "the project key is damaged".into()),
            Err(error) => Err(failed(error)),
        }
    }

    /// The project for `scene` over the capture `png`. `drawn` is the same
    /// scene as the exporter takes it; the preview is what it exports.
    pub fn build(
        &self,
        capture_hash: &str,
        png: &[u8],
        scene: Scene,
        zoom: Option<f32>,
        drawn: &[VectorShape],
    ) -> Result<Project, String> {
        let key = self.key()?;
        let image = decode_still(png, OutputFormat::Png, MAX_CAPTURE_PIXELS)
            .map_err(|error| error.to_string())?;
        let source = Source {
            capture: keyed_id(&key, capture_hash.as_bytes()),
            pixels: pixel_id(&key, image.width, image.height, &image.rgba),
            width: image.width,
            height: image.height,
        };
        let preview = export_capture(png.to_vec(), drawn, &scene.frame, OutputFormat::Png, None)?;
        Ok(Project::new(source, scene, zoom, &preview))
    }

    /// Which of `hashes`, names in the capture store, the project is drawn on.
    pub fn capture_among<'a>(
        &self,
        source: &Source,
        mut hashes: impl Iterator<Item = &'a String>,
    ) -> Option<String> {
        let key = self.key().ok()?;
        hashes
            .find(|hash| keyed_id(&key, hash.as_bytes()) == source.capture)
            .cloned()
    }

    /// Whether the picture in `file` is the one the project was drawn on.
    pub fn is_original(&self, source: &Source, file: &[u8]) -> Result<bool, String> {
        let image = decode_still(file, format_of(file)?, MAX_CAPTURE_PIXELS)
            .map_err(|error| format!("The image could not be opened: {error}"))?;
        let image = RawImage::new(image.width, image.height, image.rgba)
            .map_err(|error| error.to_string())?;
        Ok(pixel_id(&self.key()?, image.width(), image.height(), image.rgba()) == source.pixels)
    }

    fn recent_file(&self) -> PathBuf {
        self.root.join("recent.json")
    }

    /// Projects saved or opened lately that are still there, newest first.
    pub fn recent(&self) -> Vec<PathBuf> {
        let listed: Vec<PathBuf> = fs::read(self.recent_file())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        listed.into_iter().filter(|path| path.is_file()).collect()
    }

    pub fn remember(&self, path: &Path) -> Result<(), String> {
        let mut recent = self.recent();
        recent.retain(|other| other != path);
        recent.insert(0, path.into());
        recent.truncate(MAX_RECENT);
        let bytes = serde_json::to_vec(&recent).map_err(|error| error.to_string())?;
        fs::create_dir_all(&self.root)
            .and_then(|()| owl_core::export_save::replace_file(&self.recent_file(), &bytes))
            .map_err(|error| format!("could not update recent projects: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::codec::{EncodeOptions, encode_still};
    use serde_json::json;

    const A: &[u8] = include_bytes!("../tests/fixtures/redaction/secret-a.png");
    const B: &[u8] = include_bytes!("../tests/fixtures/redaction/secret-b.png");

    fn folder() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }

    fn redaction() -> (Scene, Vec<VectorShape>) {
        let scene = serde_json::from_value(json!({
            "shapes": [{
                "id": "r", "kind": "redact",
                "start": { "x": 20, "y": 90 }, "end": { "x": 699, "y": 219 },
                "color": "#000000", "width": 4, "opacity": 100, "mode": "pixelate", "strength": 10
            }],
            "frame": { "angle": 0 }
        }))
        .unwrap();
        let drawn = serde_json::from_value(json!([{
            "id": "r",
            "kind": { "Redaction": { "mode": "pixelate", "strength": 10 } },
            "bounds": { "x": 20, "y": 90, "width": 680, "height": 130 },
            "style": {
                "stroke": { "r": 0, "g": 0, "b": 0, "a": 255 }, "fill": null,
                "stroke_width": 4, "opacity": 100
            },
            "rotation_degrees": 0
        }]))
        .unwrap();
        (scene, drawn)
    }

    #[test]
    fn a_key_is_made_once_and_never_replaced() {
        let root = folder();
        let projects = Projects::under(root.path());
        let key = projects.key().unwrap();
        assert_ne!(key, [0; 32]);
        assert_eq!(projects.key().unwrap(), key);
        // A damaged key is reported: a new one would orphan every project.
        std::fs::write(root.path().join("project.key"), b"short").unwrap();
        assert!(projects.key().is_err());
        assert_eq!(
            std::fs::read(root.path().join("project.key")).unwrap(),
            b"short"
        );
    }

    /// A project must not give away what a redaction covers (SMO-450).
    #[test]
    fn projects_over_pictures_that_differ_only_under_a_redaction_differ_only_in_names() {
        let root = folder();
        let projects = Projects::under(root.path());
        let (scene, drawn) = redaction();
        let a = projects
            .build("aa", A, scene.clone(), None, &drawn)
            .unwrap();
        let b = projects.build("bb", B, scene, None, &drawn).unwrap();
        assert_eq!(a.preview, b.preview);
        assert_eq!(a.scene, b.scene);
        assert_ne!(a.source.capture, b.source.capture);
        assert_ne!(a.source.pixels, b.source.pixels);
    }

    #[test]
    fn a_project_finds_its_capture_and_no_other() {
        let root = folder();
        let projects = Projects::under(root.path());
        let (scene, drawn) = redaction();
        let project = projects.build("aa", A, scene, None, &drawn).unwrap();
        let stored = ["bb".to_string(), "aa".to_string()];
        assert_eq!(
            projects.capture_among(&project.source, stored.iter()),
            Some("aa".to_string())
        );
        assert_eq!(
            projects.capture_among(&project.source, stored[..1].iter()),
            None
        );
        // Another PC's key does not find it.
        let elsewhere = folder();
        assert_eq!(
            Projects::under(elsewhere.path()).capture_among(&project.source, stored.iter()),
            None
        );
    }

    #[test]
    fn only_the_same_picture_is_accepted_as_the_original() {
        let root = folder();
        let projects = Projects::under(root.path());
        let (scene, drawn) = redaction();
        let project = projects.build("aa", A, scene, None, &drawn).unwrap();
        assert!(projects.is_original(&project.source, A).unwrap());
        assert!(!projects.is_original(&project.source, B).unwrap());
        // A lossless copy in another format is the same picture.
        let image = decode_still(A, OutputFormat::Png, MAX_CAPTURE_PIXELS).unwrap();
        let raw = RawImage::new(image.width, image.height, image.rgba).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Webp);
        options.max_thumbnail_edge = 0;
        let webp = encode_still(&raw, &options).unwrap().bytes;
        assert!(projects.is_original(&project.source, &webp).unwrap());
        assert!(
            projects
                .is_original(&project.source, b"not a picture")
                .is_err()
        );
    }

    #[test]
    fn the_recent_list_is_newest_first_without_repeats_or_missing_files() {
        let root = folder();
        let projects = Projects::under(root.path());
        let paths: Vec<PathBuf> = (0..10)
            .map(|i| root.path().join(format!("{i}.owl")))
            .collect();
        for path in &paths {
            std::fs::write(path, b"x").unwrap();
            projects.remember(path).unwrap();
        }
        projects.remember(&paths[5]).unwrap();
        std::fs::remove_file(&paths[9]).unwrap();
        let recent = projects.recent();
        assert_eq!(recent.len(), MAX_RECENT - 1);
        assert_eq!(recent[0], paths[5]);
        assert_eq!(recent[1], paths[8]);
        assert_eq!(recent.iter().filter(|p| **p == paths[5]).count(), 1);
        std::fs::write(root.path().join("recent.json"), b"{").unwrap();
        assert!(projects.recent().is_empty());
    }

    #[test]
    fn a_project_is_told_apart_from_a_picture_by_what_it_holds() {
        assert!(is_project(br#"{"format":"owl-project"}"#));
        assert!(!is_project(A));
        assert!(!is_project(b""));
    }
}
