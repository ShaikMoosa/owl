//! SQLite index of captured assets (SMO-371). Pixels stay in the blob store;
//! the database only holds hashes and metadata.
use crate::capture_state::CaptureAsset;
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use thiserror::Error;

const SCHEMA_VERSION: u32 = 1;

/// Switching a new database to WAL fails at once instead of waiting when
/// another connection is doing the same, so this process opens one at a time.
static OPENING: Mutex<()> = Mutex::new(());

/// Migration 001. Deleting an asset removes everything that describes it.
const SCHEMA: &str = "
    CREATE TABLE assets (
        asset_id TEXT PRIMARY KEY,
        raw_hash TEXT NOT NULL,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        created_at_ms INTEGER NOT NULL
    );
    CREATE TABLE derivatives (
        asset_id TEXT NOT NULL REFERENCES assets(asset_id) ON DELETE CASCADE,
        kind TEXT NOT NULL,
        hash TEXT NOT NULL,
        format TEXT NOT NULL,
        PRIMARY KEY (asset_id, kind)
    );
    CREATE TABLE history_entries (
        asset_id TEXT PRIMARY KEY REFERENCES assets(asset_id) ON DELETE CASCADE,
        pinned INTEGER NOT NULL DEFAULT 0
    );
";

const SELECT: &str = "
    SELECT a.asset_id, a.raw_hash, d.hash, a.width, a.height, d.format,
           a.created_at_ms, h.pinned
    FROM history_entries h
    JOIN assets a ON a.asset_id = h.asset_id
    JOIN derivatives d ON d.asset_id = a.asset_id AND d.kind = 'output'
";

#[derive(Debug, Error)]
pub enum HistoryError {
    #[error("the history database is damaged: {0}")]
    Damaged(rusqlite::Error),
    #[error("the history database was written by a newer Owl (version {0})")]
    TooNew(u32),
    #[error("history database error: {0}")]
    Database(rusqlite::Error),
    #[error("history file error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<rusqlite::Error> for HistoryError {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => Self::Damaged(error),
            _ => Self::Database(error),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    #[serde(flatten)]
    pub asset: CaptureAsset,
    pub created_at_ms: u64,
    pub pinned: bool,
}

fn record_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryRecord> {
    Ok(HistoryRecord {
        asset: CaptureAsset {
            asset_id: row.get(0)?,
            raw_hash: row.get(1)?,
            output_hash: row.get(2)?,
            width: row.get(3)?,
            height: row.get(4)?,
            format: row.get(5)?,
        },
        created_at_ms: row.get::<_, i64>(6)?.max(0) as u64,
        pinned: row.get(7)?,
    })
}

/// One connection to the history database. SQLite serializes writers, so each
/// caller may open its own.
pub struct HistoryStore {
    connection: Connection,
}

impl HistoryStore {
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let _opening = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        // Read the version first: a newer or damaged file must not be changed.
        let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(HistoryError::TooNew(version));
        }
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        if version == 0 {
            // Immediate, so two processes cannot both run the migration.
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let version: u32 =
                transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
            if version == 0 {
                transaction.execute_batch(SCHEMA)?;
                transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            transaction.commit()?;
        }
        Ok(Self { connection })
    }

    /// Add a capture. Recording the same asset again changes nothing.
    pub fn record(&mut self, asset: &CaptureAsset, now_ms: u64) -> Result<(), HistoryError> {
        let transaction = self.connection.transaction()?;
        let added = transaction.execute(
            "INSERT OR IGNORE INTO assets VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                asset.asset_id,
                asset.raw_hash,
                asset.width,
                asset.height,
                i64::try_from(now_ms).unwrap_or(i64::MAX)
            ],
        )?;
        if added == 1 {
            transaction.execute(
                "INSERT INTO derivatives VALUES (?1, 'output', ?2, ?3)",
                params![asset.asset_id, asset.output_hash, asset.format],
            )?;
            transaction.execute(
                "INSERT INTO history_entries (asset_id) VALUES (?1)",
                params![asset.asset_id],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Every entry, newest first.
    pub fn list(&self) -> Result<Vec<HistoryRecord>, HistoryError> {
        let mut statement = self.connection.prepare(&format!(
            "{SELECT} ORDER BY a.created_at_ms DESC, a.asset_id"
        ))?;
        let records = statement.query_map([], record_from)?;
        Ok(records.collect::<Result<_, _>>()?)
    }

    pub fn get(&self, asset_id: &str) -> Result<Option<HistoryRecord>, HistoryError> {
        Ok(self
            .connection
            .query_row(
                &format!("{SELECT} WHERE a.asset_id = ?1"),
                params![asset_id],
                record_from,
            )
            .optional()?)
    }

    pub fn set_pinned(&mut self, asset_id: &str, pinned: bool) -> Result<(), HistoryError> {
        self.connection.execute(
            "UPDATE history_entries SET pinned = ?2 WHERE asset_id = ?1",
            params![asset_id, pinned],
        )?;
        Ok(())
    }

    /// Remove a capture. `release` is given the blob hashes nothing else refers
    /// to and must remove those files; if it fails, the entry stays so the
    /// delete can be tried again.
    pub fn delete<E: From<HistoryError>>(
        &mut self,
        asset_id: &str,
        release: impl FnOnce(&[String]) -> Result<(), E>,
    ) -> Result<(), E> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(HistoryError::from)?;
        let released = Self::unlink(&transaction, asset_id)?;
        release(&released)?;
        transaction.commit().map_err(HistoryError::from)?;
        Ok(())
    }

    /// Delete the rows for an asset and list the hashes that leaves unused.
    fn unlink(transaction: &Connection, asset_id: &str) -> Result<Vec<String>, HistoryError> {
        let hashes: Vec<String> = {
            let mut statement = transaction.prepare(
                "SELECT raw_hash FROM assets WHERE asset_id = ?1
                 UNION SELECT hash FROM derivatives WHERE asset_id = ?1",
            )?;
            let rows = statement.query_map(params![asset_id], |row| row.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        transaction.execute("DELETE FROM assets WHERE asset_id = ?1", params![asset_id])?;
        let mut released = Vec::new();
        for hash in hashes {
            let used: bool = transaction.query_row(
                "SELECT EXISTS (SELECT 1 FROM assets WHERE raw_hash = ?1)
                     OR EXISTS (SELECT 1 FROM derivatives WHERE hash = ?1)",
                params![hash],
                |row| row.get(0),
            )?;
            if !used {
                released.push(hash);
            }
        }
        Ok(released)
    }
}

/// Move a damaged database out of the way, keeping it for recovery.
pub fn set_aside(path: &Path, now_ms: u64) -> Result<PathBuf, HistoryError> {
    let kept = path.with_extension(format!("damaged-{now_ms}.db"));
    std::fs::rename(path, &kept)?;
    let beside = |file: &Path, suffix: &str| {
        let mut name = file.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    // The write-ahead log may hold recent entries: it stays with the copy.
    match std::fs::rename(beside(path, "-wal"), beside(&kept, "-wal")) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    // The shared-memory index is rebuilt from the other two.
    let _ = std::fs::remove_file(beside(path, "-shm"));
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Under `target/`, like the other test modules: the system temp folder is
    // closed to test programs when the checkout is marked Low integrity.
    fn temp() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }

    fn asset(id: &str, raw: &str, output: &str) -> CaptureAsset {
        CaptureAsset {
            asset_id: id.into(),
            raw_hash: raw.into(),
            output_hash: output.into(),
            width: 4,
            height: 2,
            format: "image/png".into(),
        }
    }

    fn ids(store: &HistoryStore) -> Vec<String> {
        store
            .list()
            .unwrap()
            .into_iter()
            .map(|r| r.asset.asset_id)
            .collect()
    }

    fn released_by_deleting(store: &mut HistoryStore, id: &str) -> Vec<String> {
        let mut released = Vec::new();
        store
            .delete::<HistoryError>(id, |hashes| {
                released = hashes.to_vec();
                Ok(())
            })
            .unwrap();
        released.sort();
        released
    }

    #[test]
    fn records_survive_reopening_newest_first() {
        let dir = temp();
        let path = dir.path().join("history.db");
        {
            let mut store = HistoryStore::open(&path).unwrap();
            store.record(&asset("a", "r1", "o1"), 10).unwrap();
            store.record(&asset("b", "r2", "o2"), 20).unwrap();
        }
        let store = HistoryStore::open(&path).unwrap();
        assert_eq!(ids(&store), ["b", "a"]);
        let first = store.get("a").unwrap().unwrap();
        assert_eq!(first.asset, asset("a", "r1", "o1"));
        assert_eq!((first.created_at_ms, first.pinned), (10, false));
    }

    #[test]
    fn recording_the_same_asset_twice_keeps_one_entry() {
        let dir = temp();
        let mut store = HistoryStore::open(&dir.path().join("history.db")).unwrap();
        store.record(&asset("a", "r1", "o1"), 10).unwrap();
        store.set_pinned("a", true).unwrap();
        store.record(&asset("a", "r1", "o1"), 99).unwrap();
        let records = store.list().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!((records[0].created_at_ms, records[0].pinned), (10, true));
    }

    #[test]
    fn delete_releases_only_blobs_no_other_capture_uses() {
        let dir = temp();
        let mut store = HistoryStore::open(&dir.path().join("history.db")).unwrap();
        // Two identical captures share their blobs.
        store.record(&asset("a", "r1", "o1"), 1).unwrap();
        store.record(&asset("b", "r1", "o1"), 2).unwrap();

        assert!(released_by_deleting(&mut store, "a").is_empty());
        let released = released_by_deleting(&mut store, "b");
        assert_eq!(released, ["o1", "r1"]);
        assert!(ids(&store).is_empty());
        assert!(released_by_deleting(&mut store, "b").is_empty());
    }

    #[test]
    fn a_failed_record_leaves_nothing_behind() {
        let dir = temp();
        let mut store = HistoryStore::open(&dir.path().join("history.db")).unwrap();
        store
            .connection
            .execute_batch(
                "CREATE TRIGGER refuse BEFORE INSERT ON history_entries
                 BEGIN SELECT RAISE(ABORT, 'refused'); END;",
            )
            .unwrap();
        assert!(store.record(&asset("a", "r1", "o1"), 1).is_err());
        let assets: i64 = store
            .connection
            .query_row("SELECT count(*) FROM assets", [], |row| row.get(0))
            .unwrap();
        assert_eq!(assets, 0);
    }

    #[test]
    fn opening_while_another_capture_is_recorded_does_not_fail() {
        for _ in 0..20 {
            let dir = temp();
            let path = dir.path().join("history.db");
            std::thread::scope(|scope| {
                let workers: Vec<_> = (0..8)
                    .map(|n| {
                        let path = &path;
                        scope.spawn(move || {
                            let mut store = HistoryStore::open(path)?;
                            store.record(&asset(&n.to_string(), "r", "o"), n)?;
                            store.list().map(drop)
                        })
                    })
                    .collect();
                for worker in workers {
                    worker.join().unwrap().unwrap();
                }
            });
            assert_eq!(ids(&HistoryStore::open(&path).unwrap()).len(), 8);
        }
    }

    #[test]
    fn a_damaged_file_is_reported_and_can_be_set_aside() {
        let dir = temp();
        let path = dir.path().join("history.db");
        std::fs::write(&path, "this is not a database, only text\n".repeat(64)).unwrap();

        assert!(matches!(
            HistoryStore::open(&path),
            Err(HistoryError::Damaged(_))
        ));
        let kept = set_aside(&path, 42).unwrap();

        assert!(
            std::fs::read_to_string(&kept)
                .unwrap()
                .starts_with("this is not")
        );
        assert!(ids(&HistoryStore::open(&path).unwrap()).is_empty());
    }

    #[test]
    fn a_database_from_a_newer_owl_is_refused_untouched() {
        let dir = temp();
        let path = dir.path().join("history.db");
        rusqlite::Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();
        assert!(matches!(
            HistoryStore::open(&path),
            Err(HistoryError::TooNew(99))
        ));
    }

    #[test]
    fn setting_aside_keeps_the_recent_changes_file() {
        let dir = temp();
        let path = dir.path().join("history.db");
        std::fs::write(&path, "damaged").unwrap();
        std::fs::write(dir.path().join("history.db-wal"), "recent").unwrap();

        let kept = set_aside(&path, 42).unwrap();

        let mut wal = kept.into_os_string();
        wal.push("-wal");
        assert_eq!(std::fs::read_to_string(wal).unwrap(), "recent");
        assert!(!dir.path().join("history.db-wal").exists());
    }
}
