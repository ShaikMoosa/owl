//! DAT-03 crash-safe project snapshots and append-only journal.

use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Error)]
pub enum JournalError {
    #[error("project journal I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("project journal is corrupt: {0}")]
    Corrupt(String),
    #[error("project revision {got} is not the expected next revision {expected}")]
    Revision { expected: u64, got: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryReport {
    pub state: Option<String>,
    pub revision: u64,
    pub unclean_shutdown: bool,
    pub discarded_partial_tail: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    revision: u64,
    state: String,
    checksum: String,
}
#[derive(Debug, Serialize, Deserialize)]
struct JournalRecord {
    revision: u64,
    state: String,
    checksum: String,
}

fn checksum(revision: u64, state: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(&revision.to_le_bytes());
    hasher.update(state.as_bytes());
    hasher.finalize().to_hex().to_string()
}

pub struct ProjectJournal {
    root: PathBuf,
}

impl ProjectJournal {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, JournalError> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    fn snapshot_path(&self) -> PathBuf {
        self.root.join("snapshot.json")
    }
    fn journal_path(&self) -> PathBuf {
        self.root.join("journal.log")
    }
    fn dirty_path(&self) -> PathBuf {
        self.root.join("dirty.marker")
    }

    /// Start a write session. Existing valid state is retained; a missing
    /// snapshot receives the initial state at revision 0.
    pub fn start_session(&self, initial_state: &str) -> Result<RecoveryReport, JournalError> {
        let recovered = self.recover()?;
        if recovered.state.is_none() {
            self.write_snapshot(0, initial_state)?;
        }
        File::create(self.dirty_path())?.sync_all()?;
        self.recover()
    }
    pub fn mark_clean(&self) -> Result<(), JournalError> {
        match fs::remove_file(self.dirty_path()) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Append and durably sync one acknowledged revision. A torn tail is
    /// ignored by recovery; callers must treat only Ok(()) as acknowledged.
    pub fn append(&self, state: &str) -> Result<u64, JournalError> {
        let current = self.recover()?;
        let expected = current.revision.saturating_add(1);
        let record = JournalRecord {
            revision: expected,
            state: state.into(),
            checksum: checksum(expected, state),
        };
        let mut bytes =
            serde_json::to_vec(&record).map_err(|e| JournalError::Corrupt(e.to_string()))?;
        bytes.push(b'\n');
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.journal_path())?;
        file.write_all(&bytes)?;
        file.sync_data()?;
        Ok(expected)
    }

    /// Atomically publish latest state as snapshot then clear journal. Dirty
    /// marker is caller-controlled so a crash during autosave remains detectable.
    pub fn checkpoint(&self, state: &str) -> Result<u64, JournalError> {
        let current = self.recover()?;
        let revision = current.revision.saturating_add(1);
        self.write_snapshot(revision, state)?;
        File::create(self.journal_path())?.sync_all()?;
        Ok(revision)
    }

    pub fn recover(&self) -> Result<RecoveryReport, JournalError> {
        let mut state = None;
        let mut revision = 0u64;
        if self.snapshot_path().exists() {
            let snapshot: Snapshot = serde_json::from_slice(&fs::read(self.snapshot_path())?)
                .map_err(|e| JournalError::Corrupt(format!("snapshot JSON: {e}")))?;
            if snapshot.checksum != checksum(snapshot.revision, &snapshot.state) {
                return Err(JournalError::Corrupt("snapshot checksum mismatch".into()));
            }
            state = Some(snapshot.state);
            revision = snapshot.revision;
        }
        let mut discarded_partial_tail = false;
        if self.journal_path().exists() {
            let bytes = fs::read(self.journal_path())?;
            for line in bytes.split_inclusive(|b| *b == b'\n') {
                if !line.ends_with(b"\n") {
                    discarded_partial_tail = true;
                    break;
                }
                let parsed: JournalRecord = match serde_json::from_slice(line) {
                    Ok(record) => record,
                    Err(_) => {
                        discarded_partial_tail = true;
                        break;
                    }
                };
                if parsed.checksum != checksum(parsed.revision, &parsed.state) {
                    discarded_partial_tail = true;
                    break;
                }
                if parsed.revision != revision.saturating_add(1) {
                    discarded_partial_tail = true;
                    break;
                }
                revision = parsed.revision;
                state = Some(parsed.state);
            }
        }
        Ok(RecoveryReport {
            state,
            revision,
            unclean_shutdown: self.dirty_path().exists(),
            discarded_partial_tail,
        })
    }

    fn write_snapshot(&self, revision: u64, state: &str) -> Result<(), JournalError> {
        let snapshot = Snapshot {
            revision,
            state: state.into(),
            checksum: checksum(revision, state),
        };
        let bytes =
            serde_json::to_vec(&snapshot).map_err(|e| JournalError::Corrupt(e.to_string()))?;
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .root
            .join(format!(".snapshot.{}.{seq}.tmp", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, self.snapshot_path())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }
    #[test]
    fn journal_survives_torn_tail_at_every_byte() {
        let dir = temp();
        let j = ProjectJournal::new(dir.path()).unwrap();
        let report = j.start_session("base").unwrap();
        assert!(report.unclean_shutdown && report.state.as_deref() == Some("base"));
        assert_eq!(j.append("one").unwrap(), 1);
        assert_eq!(j.append("two").unwrap(), 2);
        let full = fs::read(j.journal_path()).unwrap();
        for cut in 0..=full.len() {
            fs::write(j.journal_path(), &full[..cut]).unwrap();
            let recovered = j.recover().unwrap();
            assert!(
                matches!(
                    recovered.state.as_deref(),
                    Some("base") | Some("one") | Some("two")
                ),
                "cut={cut}"
            );
            assert!(recovered.revision <= 2);
            assert_eq!(
                recovered.state.as_deref() == Some("two"),
                recovered.revision == 2 && !recovered.discarded_partial_tail
            );
        }
    }
    #[test]
    fn clean_close_clears_only_unclean_flag_and_checkpoint_compacts() {
        let dir = temp();
        let j = ProjectJournal::new(dir.path()).unwrap();
        j.start_session("base").unwrap();
        j.append("one").unwrap();
        assert_eq!(j.checkpoint("two").unwrap(), 2);
        assert_eq!(fs::metadata(j.journal_path()).unwrap().len(), 0);
        j.mark_clean().unwrap();
        let recovered = j.recover().unwrap();
        assert_eq!(recovered.state.as_deref(), Some("two"));
        assert_eq!(recovered.revision, 2);
        assert!(!recovered.unclean_shutdown);
        assert!(!recovered.discarded_partial_tail);
        assert_eq!(j.append("three").unwrap(), 3);
    }
    #[test]
    fn corrupt_snapshot_fails_loudly() {
        let dir = temp();
        let j = ProjectJournal::new(dir.path()).unwrap();
        j.start_session("base").unwrap();
        fs::write(j.snapshot_path(), b"{\"revision\":0}").unwrap();
        assert!(matches!(j.recover(), Err(JournalError::Corrupt(_))));
    }
}
