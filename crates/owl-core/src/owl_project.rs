//! `.owl` project files (SMO-391): the scene over a capture, and a flattened
//! preview. The original is only referred to, by names keyed to one PC, so a
//! project never carries what a redaction covers.
//!
//! A project may come from anyone, so reading one checks everything the editor
//! relies on before any of it is used.
use crate::codec::{OutputFormat, peek_dimensions};
use crate::export_save::replace_file;
use crate::image_transform::MAX_FRAMED_PIXELS;
use crate::scene::Scene;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::Path;
use thiserror::Error;

pub const PROJECT_FORMAT: &str = "owl-project";
pub const PROJECT_SCHEMA: u32 = 1;
pub const MAX_PROJECT_BYTES: u64 = 128 * 1024 * 1024;
/// The longest side a saved picture or resize may have.
const MAX_SIDE: i32 = 16_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Project {
    pub format: String,
    pub schema: u32,
    pub source: Source,
    pub scene: Scene,
    /// Capture pixels per screen pixel; absent means fitted to the window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f32>,
    /// The picture as exported, as a base64 PNG.
    pub preview: String,
}

/// Which capture the project is drawn on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    /// [`keyed_id`] of the capture's name in the store.
    pub capture: String,
    /// [`pixel_id`] of its pixels, to know it again in a file.
    pub pixels: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("the project could not be read or written: {0}")]
    Io(#[from] std::io::Error),
    #[error("that file is too large to be an Owl project")]
    TooLarge,
    #[error("that file is not an Owl project, or only part of one")]
    NotAProject,
    #[error("that project was made by a newer Owl; update Owl to open it")]
    Newer,
    #[error("that project is damaged: {0}")]
    Damaged(&'static str),
}

/// A name for `bytes` that only the holder of `key` can work out or check, so
/// it cannot be used to confirm a guess about what the bytes are.
pub fn keyed_id(key: &[u8; 32], bytes: &[u8]) -> String {
    blake3::keyed_hash(key, bytes).to_hex().to_string()
}

/// [`keyed_id`] of a picture: the same for any lossless copy of it.
pub fn pixel_id(key: &[u8; 32], width: u32, height: u32, rgba: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new_keyed(key);
    hasher.update(&width.to_le_bytes());
    hasher.update(&height.to_le_bytes());
    hasher.update(rgba);
    hasher.finalize().to_hex().to_string()
}

fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

fn is_id(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Project {
    pub fn new(source: Source, scene: Scene, zoom: Option<f32>, preview_png: &[u8]) -> Self {
        Self {
            format: PROJECT_FORMAT.into(),
            schema: PROJECT_SCHEMA,
            source,
            scene,
            zoom,
            preview: encode(preview_png),
        }
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProjectError> {
        /// Read first, so a newer project is named as one and not as damaged.
        #[derive(Deserialize)]
        struct Header {
            format: String,
            schema: u32,
        }
        if bytes.len() as u64 > MAX_PROJECT_BYTES {
            return Err(ProjectError::TooLarge);
        }
        let header: Header =
            serde_json::from_slice(bytes).map_err(|_| ProjectError::NotAProject)?;
        if header.format != PROJECT_FORMAT || header.schema == 0 {
            return Err(ProjectError::NotAProject);
        }
        if header.schema > PROJECT_SCHEMA {
            return Err(ProjectError::Newer);
        }
        let project: Self = serde_json::from_slice(bytes)
            .map_err(|_| ProjectError::Damaged("it holds something unexpected"))?;
        project.check()?;
        Ok(project)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, ProjectError> {
        serde_json::to_vec(self).map_err(|_| ProjectError::Damaged("it could not be written"))
    }

    pub fn preview_png(&self) -> Result<Vec<u8>, ProjectError> {
        STANDARD
            .decode(&self.preview)
            .map_err(|_| ProjectError::Damaged("its preview cannot be read"))
    }

    fn check(&self) -> Result<(), ProjectError> {
        let damaged = ProjectError::Damaged;
        let Source {
            capture,
            pixels,
            width,
            height,
        } = &self.source;
        if !is_id(capture) || !is_id(pixels) {
            return Err(damaged("it does not say which capture it is for"));
        }
        let side = 1..=MAX_SIDE as u32 * 4;
        if !side.contains(width)
            || !side.contains(height)
            || u64::from(*width) * u64::from(*height) > MAX_FRAMED_PIXELS
        {
            return Err(damaged("its capture has no usable size"));
        }
        self.scene.validate().map_err(damaged)?;
        // The editor keeps its shapes on the capture, turned ones nearly so.
        let reach = (*width).max(*height) as i32 * 2 + 1_000;
        let far = self.scene.shapes.iter().any(|shape| {
            shape
                .points
                .iter()
                .flatten()
                .chain(shape.control.iter())
                .chain([&shape.start, &shape.end])
                .any(|point| point.x.abs() > reach || point.y.abs() > reach)
        });
        if far {
            return Err(damaged("a shape is far outside its capture"));
        }
        let frame = &self.scene.frame;
        if let Some(crop) = frame.crop {
            let inside = crop.x >= 0
                && crop.y >= 0
                && crop.width > 0
                && crop.height > 0
                && i64::from(crop.x) + i64::from(crop.width) <= i64::from(*width)
                && i64::from(crop.y) + i64::from(crop.height) <= i64::from(*height);
            if !inside {
                return Err(damaged("its crop is outside the capture"));
            }
        }
        if let Some(size) = frame.size {
            let sides = 1..=MAX_SIDE;
            if !sides.contains(&size.width)
                || !sides.contains(&size.height)
                || (size.width as u64) * (size.height as u64) > MAX_FRAMED_PIXELS
            {
                return Err(damaged("its size is too large"));
            }
        }
        if self
            .zoom
            .is_some_and(|zoom| !zoom.is_finite() || !(0.05..=8.0).contains(&zoom))
        {
            return Err(damaged("its zoom is not one Owl offers"));
        }
        let preview = self.preview_png()?;
        let (across, down) = peek_dimensions(&preview, OutputFormat::Png)
            .map_err(|_| damaged("its preview is not a picture"))?;
        if u64::from(across) * u64::from(down) > MAX_FRAMED_PIXELS {
            return Err(damaged("its preview is too large"));
        }
        Ok(())
    }
}

/// The project at `path`, and the bytes it was read from.
pub fn read_project(path: &Path) -> Result<(Project, Vec<u8>), ProjectError> {
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > MAX_PROJECT_BYTES {
        return Err(ProjectError::TooLarge);
    }
    // Bounded here too, in case the file grows while it is read.
    let mut bytes = Vec::new();
    file.take(MAX_PROJECT_BYTES + 1).read_to_end(&mut bytes)?;
    Ok((Project::from_bytes(&bytes)?, bytes))
}

/// Write the whole project or leave what was there.
pub fn write_project(path: &Path, project: &Project) -> Result<(), ProjectError> {
    let bytes = project.to_bytes()?;
    // Nothing is written that would not open again.
    Project::from_bytes(&bytes)?;
    replace_file(path, &bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};
    use serde_json::{Value, json};

    fn preview() -> Vec<u8> {
        let raw = RawImage::new(4, 3, [9, 9, 9, 255].repeat(12)).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        encode_still(&raw, &options).unwrap().bytes
    }

    fn project() -> Project {
        let scene: Scene =
            serde_json::from_str(include_str!("../../../contracts/scene.golden.json")).unwrap();
        let key = [7; 32];
        let source = Source {
            capture: keyed_id(&key, b"capture"),
            pixels: pixel_id(&key, 800, 600, b"pixels"),
            width: 800,
            height: 600,
        };
        Project::new(source, scene, Some(2.0), &preview())
    }

    /// The project's JSON after `change`, as if someone else had written it.
    fn altered(change: impl FnOnce(&mut Value)) -> Result<Project, ProjectError> {
        let mut value = serde_json::to_value(project()).unwrap();
        change(&mut value);
        Project::from_bytes(&serde_json::to_vec(&value).unwrap())
    }

    fn folder() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }

    #[test]
    fn a_project_round_trips_through_a_file() {
        let folder = folder();
        let path = folder.path().join("Notes.owl");
        let written = project();
        write_project(&path, &written).unwrap();
        let (read, bytes) = read_project(&path).unwrap();
        assert_eq!(read, written);
        assert_eq!(bytes, std::fs::read(&path).unwrap());
        assert_eq!(read.preview_png().unwrap(), preview());
        // Saving again replaces it and leaves nothing else behind.
        write_project(&path, &written).unwrap();
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_project_from_a_newer_owl_is_refused_as_such() {
        let result = altered(|value| {
            value["schema"] = json!(2);
            value["somethingNew"] = json!(true);
        });
        assert!(matches!(result, Err(ProjectError::Newer)), "{result:?}");
    }

    #[test]
    fn a_file_that_is_not_a_whole_project_is_refused() {
        let bytes = project().to_bytes().unwrap();
        for file in [&bytes[..bytes.len() / 2], b"", b"{}", b"\x89PNG"] {
            let result = Project::from_bytes(file);
            assert!(
                matches!(result, Err(ProjectError::NotAProject)),
                "{result:?}"
            );
        }
        assert!(altered(|value| value["format"] = json!("other")).is_err());
    }

    #[test]
    fn what_could_not_have_come_from_the_editor_is_refused() {
        let spoils: [fn(&mut Value); 8] = [
            |v| v["source"]["capture"] = json!("../../settings.json"),
            |v| v["source"]["pixels"] = json!("AB"),
            |v| v["source"]["width"] = json!(0),
            |v| v["preview"] = json!("not base64!"),
            |v| v["zoom"] = json!(1000.0),
            |v| v["scene"]["shapes"][0]["start"]["x"] = json!(900_000),
            |v| v["scene"]["frame"]["size"] = json!({ "width": 100_000, "height": 100_000 }),
            |v| {
                v["scene"]["frame"]["crop"] =
                    json!({ "x": 700, "y": 0, "width": 200, "height": 10 })
            },
        ];
        for (index, spoil) in spoils.into_iter().enumerate() {
            let result = altered(spoil);
            assert!(
                matches!(result, Err(ProjectError::Damaged(_))),
                "{index}: {result:?}"
            );
        }
    }

    #[test]
    fn a_preview_too_large_to_show_is_refused() {
        // A PNG header alone, claiming 100000 by 100000 pixels.
        let mut png = preview();
        png[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        png[20..24].copy_from_slice(&100_000u32.to_be_bytes());
        let mut huge = project();
        huge.preview = encode(&png);
        let result = Project::from_bytes(&huge.to_bytes().unwrap());
        assert!(result.is_err());
    }

    #[test]
    fn an_enormous_file_is_not_read_into_memory() {
        let folder = folder();
        let path = folder.path().join("Huge.owl");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MAX_PROJECT_BYTES + 1)
            .unwrap();
        assert!(matches!(read_project(&path), Err(ProjectError::TooLarge)));
    }

    #[test]
    fn the_same_thing_has_a_different_name_under_another_key() {
        assert_eq!(keyed_id(&[1; 32], b"x"), keyed_id(&[1; 32], b"x"));
        assert_ne!(keyed_id(&[1; 32], b"x"), keyed_id(&[2; 32], b"x"));
        assert_ne!(
            pixel_id(&[1; 32], 2, 1, &[0; 8]),
            pixel_id(&[1; 32], 1, 2, &[0; 8])
        );
    }
}
