//! Unsaved drawings kept on disk while they are being made (SMO-373).
//!
//! Each editor window has a folder of its own under the app data directory, so
//! two editors on one capture never write over each other. The folder holds the
//! drawing, never the picture, and is removed once the drawing is saved or
//! given up. One that is still there at the next start is offered back.
use owl_core::project_journal::ProjectJournal;
use owl_core::scene::Scene;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const FORMAT: &str = "owl-draft";
const SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    format: String,
    schema: u32,
    /// The capture's name in the store.
    pub output_hash: String,
    /// The project's name and file, if it was one.
    pub name: Option<String>,
    pub path: Option<PathBuf>,
    pub scene: Scene,
    pub zoom: Option<f32>,
    /// How many things differ from what was last saved.
    pub changes: u32,
}

impl Draft {
    pub fn new(output_hash: String, scene: Scene, zoom: Option<f32>, changes: u32) -> Self {
        Self {
            format: FORMAT.into(),
            schema: SCHEMA,
            output_hash,
            name: None,
            path: None,
            scene,
            zoom,
            changes,
        }
    }
}

/// A name for a new draft's folder.
pub fn new_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("could not name the draft: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn is_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The drafts under the app data directory.
pub struct Drafts {
    root: PathBuf,
}

impl Drafts {
    pub fn under(app_data: &Path) -> Self {
        Self {
            root: app_data.join("autosave"),
        }
    }

    fn folder(&self, id: &str) -> Result<PathBuf, String> {
        if is_id(id) {
            Ok(self.root.join(id))
        } else {
            Err("that is not a draft".into())
        }
    }

    /// Keep `draft`, all of it or, if this fails, what was there before.
    pub fn write(&self, id: &str, draft: &Draft) -> Result<(), String> {
        let folder = self.folder(id)?;
        let failed = |error: &dyn std::fmt::Display| format!("could not autosave: {error}");
        let state = serde_json::to_string(draft).map_err(|error| failed(&error))?;
        let journal = ProjectJournal::new(&folder).map_err(|error| failed(&error))?;
        let held = journal.recover().map_err(|error| failed(&error))?;
        if held.state.is_none() {
            journal.start_session(&state).map(|_| ())
        } else {
            journal.checkpoint(&state).map(|_| ())
        }
        .map_err(|error| failed(&error))
    }

    pub fn discard(&self, id: &str) -> Result<(), String> {
        match fs::remove_dir_all(self.folder(id)?) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("could not remove the autosave: {error}"))
            }
            _ => Ok(()),
        }
    }

    /// Every draft on disk, oldest first; one that cannot be read says why.
    pub fn list(&self) -> Vec<(String, Result<Draft, String>)> {
        let Ok(entries) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut found: Vec<_> = entries
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let id = entry.file_name().into_string().ok()?;
                let written = entry.metadata().ok()?.modified().ok()?;
                (is_id(&id) && entry.path().is_dir()).then_some((written, id))
            })
            .collect();
        found.sort();
        found
            .into_iter()
            .filter_map(|(_, id)| {
                let read = self.read(&id).transpose()?;
                Some((id, read))
            })
            .collect()
    }

    /// The draft in a folder; `None` if nothing was ever written there.
    pub fn read(&self, id: &str) -> Result<Option<Draft>, String> {
        let damaged = |error: &dyn std::fmt::Display| format!("the autosave is damaged: {error}");
        let journal = ProjectJournal::new(self.folder(id)?).map_err(|error| damaged(&error))?;
        let Some(state) = journal.recover().map_err(|error| damaged(&error))?.state else {
            return Ok(None);
        };
        let draft: Draft = serde_json::from_str(&state).map_err(|error| damaged(&error))?;
        if draft.format != FORMAT || draft.schema != SCHEMA {
            return Err("the autosave was written by a newer version of Owl".into());
        }
        draft.scene.validate().map_err(|error| damaged(&error))?;
        Ok(Some(draft))
    }

    /// Keep a draft that cannot be used, but stop offering it.
    pub fn set_aside(&self, id: &str) -> Result<(), String> {
        let folder = self.folder(id)?;
        fs::rename(&folder, folder.with_extension("damaged"))
            .map_err(|error| format!("could not set the autosave aside: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folder() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }

    fn draft(changes: u32) -> Draft {
        let shapes: Vec<_> = (0..changes)
            .map(|i| {
                json!({
                    "id": format!("s{i}"), "kind": "box",
                    "start": { "x": 1, "y": 2 }, "end": { "x": 30, "y": 40 },
                    "color": "#F5245F", "width": 4, "opacity": 100
                })
            })
            .collect();
        let scene = serde_json::from_value(json!({ "shapes": shapes, "frame": { "angle": 0 } }));
        Draft::new("ab".repeat(32), scene.unwrap(), Some(1.0), changes)
    }

    #[test]
    fn the_last_drawing_kept_is_the_one_offered_back() {
        let root = folder();
        let drafts = Drafts::under(root.path());
        let id = new_id().unwrap();
        for changes in 1..=3 {
            drafts.write(&id, &draft(changes)).unwrap();
            // A new process reads what this one left when it was ended.
            let after = Drafts::under(root.path());
            assert_eq!(after.list(), vec![(id.clone(), Ok(draft(changes)))]);
        }
    }

    #[test]
    fn a_write_cut_off_at_any_byte_leaves_the_drawing_before_it() {
        let root = folder();
        let drafts = Drafts::under(root.path());
        let id = new_id().unwrap();
        drafts.write(&id, &draft(1)).unwrap();
        let folder = root.path().join("autosave").join(&id);
        let next = serde_json::to_vec(&draft(2)).unwrap();
        for cut in [0, 1, next.len() / 2, next.len()] {
            fs::write(folder.join(".snapshot.1.999.tmp"), &next[..cut]).unwrap();
            assert_eq!(drafts.read(&id).unwrap(), Some(draft(1)), "cut={cut}");
            fs::write(folder.join("journal.log"), &next[..cut]).unwrap();
            assert_eq!(drafts.read(&id).unwrap(), Some(draft(1)), "cut={cut}");
        }
        drafts.write(&id, &draft(2)).unwrap();
        assert_eq!(drafts.read(&id).unwrap(), Some(draft(2)));
    }

    /// SMO-450: what is kept on disk names the capture and never holds it.
    #[test]
    fn a_kept_drawing_holds_no_picture() {
        let root = folder();
        let drafts = Drafts::under(root.path());
        let id = new_id().unwrap();
        drafts.write(&id, &draft(1)).unwrap();
        let mut files = 0;
        for entry in std::fs::read_dir(root.path().join("autosave").join(&id)).unwrap() {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            for picture in [&b"PNG\r\n"[..], b"iVBOR", b"JFIF", b"WEBP"] {
                assert!(
                    !bytes.windows(picture.len()).any(|at| at == picture),
                    "{picture:?}"
                );
            }
            assert!(bytes.len() < 64 * 1024);
            files += 1;
        }
        assert!(files > 0);
    }

    #[test]
    fn two_editors_keep_their_drawings_apart() {
        let root = folder();
        let drafts = Drafts::under(root.path());
        let (first, second) = (new_id().unwrap(), new_id().unwrap());
        assert_ne!(first, second);
        drafts.write(&first, &draft(1)).unwrap();
        drafts.write(&second, &draft(2)).unwrap();
        assert_eq!(drafts.read(&first).unwrap(), Some(draft(1)));
        assert_eq!(drafts.read(&second).unwrap(), Some(draft(2)));
    }

    #[test]
    fn a_saved_or_given_up_drawing_leaves_nothing() {
        let root = folder();
        let drafts = Drafts::under(root.path());
        let id = new_id().unwrap();
        drafts.write(&id, &draft(1)).unwrap();
        drafts.discard(&id).unwrap();
        drafts.discard(&id).unwrap();
        assert!(drafts.list().is_empty());
        assert!(!root.path().join("autosave").join(&id).exists());
    }

    #[test]
    fn a_damaged_draft_is_reported_and_kept() {
        let root = folder();
        let drafts = Drafts::under(root.path());
        let id = new_id().unwrap();
        drafts.write(&id, &draft(1)).unwrap();
        let snapshot = root.path().join("autosave").join(&id).join("snapshot.json");
        fs::write(&snapshot, b"{\"revision\":0}").unwrap();
        assert!(matches!(&drafts.list()[..], [(_, Err(why))] if why.contains("damaged")));
        assert!(drafts.write(&id, &draft(2)).is_err());
        assert_eq!(fs::read(&snapshot).unwrap(), b"{\"revision\":0}");
        drafts.set_aside(&id).unwrap();
        assert!(drafts.list().is_empty());
        let kept = root.path().join("autosave").join(format!("{id}.damaged"));
        assert!(kept.join("snapshot.json").is_file());
    }

    #[test]
    fn only_a_draft_name_reaches_the_disk() {
        let root = folder();
        let drafts = Drafts::under(root.path());
        for id in ["..", "a/b", "", &"A".repeat(32), &"a".repeat(31)] {
            assert!(drafts.write(id, &draft(1)).is_err(), "{id}");
            assert!(drafts.discard(id).is_err(), "{id}");
        }
    }
}
