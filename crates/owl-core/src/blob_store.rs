//! Immutable content-addressed storage for captured pixels and media.
//!
//! The store deliberately knows nothing about UI state. A blob is named by the
//! BLAKE3 digest of its bytes; writes land in a temp file first and are only
//! visible under the digest after a complete sync + rename.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use thiserror::Error;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Error)]
pub enum BlobError {
    #[error("blob I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("blob exceeds {limit} bytes (got {actual})")]
    TooLarge { limit: u64, actual: u64 },
    #[error("invalid blob hash: {0}")]
    InvalidHash(String),
    #[error("blob integrity check failed for {expected} (actual {actual})")]
    Corrupt { expected: String, actual: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlobRecord {
    pub hash: String,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlobKind {
    Original,
    Derivative,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageRecord {
    pub blob: String,
    pub kind: BlobKind,
    pub parent: Option<String>,
    pub operation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IntegrityReport {
    pub checked: usize,
    pub corrupt: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GcReport {
    pub kept: usize,
    pub protected: usize,
    pub removed: Vec<String>,
    pub reclaimed_bytes: u64,
}

/// Content-addressed blob directory with streaming-safe atomic writes.
pub struct BlobStore {
    root: PathBuf,
    max_blob_bytes: u64,
}

impl BlobStore {
    pub fn open(root: impl Into<PathBuf>, max_blob_bytes: u64) -> Result<Self, BlobError> {
        let root = root.into();
        fs::create_dir_all(root.join("blobs"))?;
        fs::create_dir_all(root.join("tmp"))?;
        fs::create_dir_all(root.join("lineage"))?;
        Ok(Self {
            root,
            max_blob_bytes,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn blob_path(&self, hash: &str) -> Result<PathBuf, BlobError> {
        validate_hash(hash)?;
        Ok(self.root.join("blobs").join(&hash[..2]).join(hash))
    }

    pub fn put_bytes(&self, bytes: &[u8]) -> Result<BlobRecord, BlobError> {
        self.put_reader(Cursor::new(bytes))
    }

    /// Stream a source into a temp file while hashing, enforce a size ceiling,
    /// sync it, and only then atomically publish it under its digest.
    pub fn put_reader<R: Read>(&self, mut reader: R) -> Result<BlobRecord, BlobError> {
        let tmp_dir = self.root.join("tmp");
        fs::create_dir_all(&tmp_dir)?;
        let seq = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp_path = tmp_dir.join(format!("{}-{seq}.part", std::process::id()));
        let mut temp = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)?;
        let mut hasher = blake3::Hasher::new();
        let mut size: u64 = 0;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let read = match reader.read(&mut buffer) {
                Ok(read) => read,
                Err(error) => {
                    drop(temp);
                    let _ = fs::remove_file(&temp_path);
                    return Err(error.into());
                }
            };
            if read == 0 {
                break;
            }
            size = size.saturating_add(read as u64);
            if size > self.max_blob_bytes {
                drop(temp);
                let _ = fs::remove_file(&temp_path);
                return Err(BlobError::TooLarge {
                    limit: self.max_blob_bytes,
                    actual: size,
                });
            }
            hasher.update(&buffer[..read]);
            if let Err(error) = temp.write_all(&buffer[..read]) {
                drop(temp);
                let _ = fs::remove_file(&temp_path);
                return Err(error.into());
            }
        }
        if let Err(error) = temp.sync_all() {
            drop(temp);
            let _ = fs::remove_file(&temp_path);
            return Err(error.into());
        }
        drop(temp);
        let hash = hasher.finalize().to_hex().to_string();
        let destination = self.blob_path(&hash)?;
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        // A copy that no longer matches its name is replaced by these bytes.
        if destination.exists() && self.verify(&hash).is_ok() {
            let _ = fs::remove_file(&temp_path);
        } else if let Err(error) = fs::rename(&temp_path, &destination) {
            let _ = fs::remove_file(&temp_path);
            // Another writer may have got there first; its copy must be good.
            if self.verify(&hash).is_err() {
                return Err(error.into());
            }
        }
        Ok(BlobRecord { hash, size })
    }

    pub fn hash_file(path: &Path) -> Result<(String, u64), BlobError> {
        let mut file = File::open(path)?;
        let mut hasher = blake3::Hasher::new();
        let mut size = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            size += read as u64;
            hasher.update(&buffer[..read]);
        }
        Ok((hasher.finalize().to_hex().to_string(), size))
    }

    pub fn verify(&self, hash: &str) -> Result<(), BlobError> {
        let path = self.blob_path(hash)?;
        let (actual, _) = Self::hash_file(&path)?;
        if actual != hash {
            return Err(BlobError::Corrupt {
                expected: hash.to_string(),
                actual,
            });
        }
        Ok(())
    }

    pub fn read_verified(&self, hash: &str) -> Result<Vec<u8>, BlobError> {
        self.verify(hash)?;
        Ok(fs::read(self.blob_path(hash)?)?)
    }

    pub fn verify_all(&self) -> Result<IntegrityReport, BlobError> {
        let mut report = IntegrityReport::default();
        for (hash, _) in self.iter_blobs()? {
            report.checked += 1;
            if self.verify(&hash).is_err() {
                report.corrupt.push(hash);
            }
        }
        Ok(report)
    }

    /// Record where a derivative came from. Lineage is metadata; blob bytes
    /// remain immutable and content-addressed.
    pub fn record_lineage(
        &self,
        blob: &str,
        kind: BlobKind,
        parent: Option<&str>,
        operation: Option<&str>,
    ) -> Result<(), BlobError> {
        self.verify(blob)?;
        if let Some(parent_hash) = parent {
            self.verify(parent_hash)?;
        }
        let record = LineageRecord {
            blob: blob.to_string(),
            kind,
            parent: parent.map(str::to_string),
            operation: operation.map(str::to_string),
        };
        let tmp = self.root.join("tmp").join(format!("lineage-{blob}.part"));
        fs::write(
            &tmp,
            serde_json::to_vec(&record).expect("lineage serializes"),
        )?;
        fs::rename(&tmp, self.root.join("lineage").join(format!("{blob}.json")))?;
        Ok(())
    }

    pub fn lineage(&self, blob: &str) -> Result<Option<LineageRecord>, BlobError> {
        let path = self.root.join("lineage").join(format!("{blob}.json"));
        match fs::read(path) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes).map_err(|_| {
                BlobError::InvalidHash(format!("invalid lineage record for {blob}"))
            })?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Delete one blob and its lineage. The caller must know nothing refers to
    /// it. Removing a blob that is already gone succeeds.
    pub fn remove(&self, hash: &str) -> Result<(), BlobError> {
        let blob = self.blob_path(hash)?;
        let lineage = self.root.join("lineage").join(format!("{hash}.json"));
        for path in [blob, lineage] {
            match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// Delete unreferenced blobs older than `grace`. Callers pass all hashes
    /// held by history, projects and pins; referenced blobs are never touched.
    pub fn garbage_collect(
        &self,
        referenced: &HashSet<String>,
        grace: Duration,
        now: SystemTime,
    ) -> Result<GcReport, BlobError> {
        let mut report = GcReport::default();
        for (hash, path) in self.iter_blobs()? {
            if referenced.contains(&hash) {
                report.protected += 1;
                continue;
            }
            let modified = fs::metadata(&path)?.modified().unwrap_or(now);
            let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
            if age < grace {
                report.kept += 1;
                continue;
            }
            let bytes = fs::metadata(&path)?.len();
            fs::remove_file(&path)?;
            report.removed.push(hash);
            report.reclaimed_bytes += bytes;
        }
        Ok(report)
    }

    /// Copy only verified, content-addressed blobs and lineage to a backup root.
    pub fn backup_to(&self, destination: &Path) -> Result<usize, BlobError> {
        let backup = BlobStore::open(destination, self.max_blob_bytes)?;
        let mut count = 0;
        for (_, path) in self.iter_blobs()? {
            let mut file = File::open(&path)?;
            let original = backup.put_reader(&mut file)?;
            if original.hash != file_path_hash(&path)? {
                return Err(BlobError::InvalidHash(original.hash));
            }
            count += 1;
        }
        for entry in fs::read_dir(self.root.join("lineage"))? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                fs::copy(
                    entry.path(),
                    backup.root.join("lineage").join(entry.file_name()),
                )?;
            }
        }
        Ok(count)
    }

    pub fn restore_from(source: &Path) -> Result<Self, BlobError> {
        let source_store = BlobStore::open(source, u64::MAX)?;
        let integrity = source_store.verify_all()?;
        if let Some(first) = integrity.corrupt.first() {
            return Err(BlobError::Corrupt {
                expected: first.clone(),
                actual: "source backup failed verification".into(),
            });
        }
        Ok(source_store)
    }

    fn iter_blobs(&self) -> Result<Vec<(String, PathBuf)>, BlobError> {
        let mut results = Vec::new();
        for bucket in fs::read_dir(self.root.join("blobs"))? {
            let bucket = bucket?;
            if !bucket.file_type()?.is_dir() {
                continue;
            }
            for item in fs::read_dir(bucket.path())? {
                let item = item?;
                if !item.file_type()?.is_file() {
                    continue;
                }
                let name = item.file_name().to_string_lossy().to_string();
                if validate_hash(&name).is_ok() {
                    results.push((name, item.path()));
                }
            }
        }
        results.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(results)
    }
}

fn file_path_hash(path: &Path) -> Result<String, BlobError> {
    Ok(BlobStore::hash_file(path)?.0)
}

fn validate_hash(hash: &str) -> Result<(), BlobError> {
    if hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        Ok(())
    } else {
        Err(BlobError::InvalidHash(hash.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Read};

    fn test_tempdir() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }

    fn store() -> (tempfile::TempDir, BlobStore) {
        let dir = test_tempdir();
        let store = BlobStore::open(dir.path(), 1024 * 1024).unwrap();
        (dir, store)
    }

    #[test]
    fn put_read_roundtrip_is_content_addressed_and_deduplicated() {
        let (_dir, store) = store();
        let a = store.put_bytes(b"owl-capture").unwrap();
        let b = store.put_bytes(b"owl-capture").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.size, 11);
        assert_eq!(store.read_verified(&a.hash).unwrap(), b"owl-capture");
        assert_eq!(store.verify_all().unwrap().corrupt.len(), 0);
    }

    #[test]
    fn storing_the_same_bytes_again_repairs_a_damaged_blob() {
        let (_dir, store) = store();
        let record = store.put_bytes(b"original").unwrap();
        fs::write(store.blob_path(&record.hash).unwrap(), b"rotted").unwrap();

        assert_eq!(store.put_bytes(b"original").unwrap(), record);
        assert_eq!(store.read_verified(&record.hash).unwrap(), b"original");
    }

    #[test]
    fn a_damaged_blob_that_cannot_be_replaced_is_an_error() {
        let (_dir, store) = store();
        let record = store.put_bytes(b"original").unwrap();
        let path = store.blob_path(&record.hash).unwrap();
        // A folder in the way can neither be read nor written over.
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();

        assert!(store.put_bytes(b"original").is_err());
    }

    #[test]
    fn detects_corruption_and_rejects_bad_hashes() {
        let (_dir, store) = store();
        let record = store.put_bytes(b"secret").unwrap();
        let path = store.blob_path(&record.hash).unwrap();
        fs::write(&path, b"tampered").unwrap();
        assert!(matches!(
            store.read_verified(&record.hash),
            Err(BlobError::Corrupt { .. })
        ));
        assert!(matches!(
            store.blob_path("../escape"),
            Err(BlobError::InvalidHash(_))
        ));
    }

    #[test]
    fn enforces_size_limit_and_leaves_no_partial_blob() {
        let dir = test_tempdir();
        let store = BlobStore::open(dir.path(), 8).unwrap();
        assert!(matches!(
            store.put_bytes(b"123456789"),
            Err(BlobError::TooLarge { .. })
        ));
        assert_eq!(fs::read_dir(dir.path().join("tmp")).unwrap().count(), 0);
        assert_eq!(fs::read_dir(dir.path().join("blobs")).unwrap().count(), 0);
    }

    struct InterruptedReader {
        sent: bool,
    }
    impl Read for InterruptedReader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if !self.sent {
                self.sent = true;
                buf[..3].copy_from_slice(b"owl");
                Ok(3)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::ConnectionReset,
                    "interrupted",
                ))
            }
        }
    }

    #[test]
    fn interrupted_stream_never_publishes_blob() {
        let (dir, store) = store();
        assert!(store.put_reader(InterruptedReader { sent: false }).is_err());
        assert_eq!(fs::read_dir(dir.path().join("blobs")).unwrap().count(), 0);
        assert_eq!(fs::read_dir(dir.path().join("tmp")).unwrap().count(), 0);
    }

    #[test]
    fn gc_preserves_referenced_and_recent_blobs() {
        let (_dir, store) = store();
        let protected = store.put_bytes(b"avatar-original").unwrap();
        let orphan = store.put_bytes(b"old-orphan").unwrap();
        let recent = store.put_bytes(b"recent-orphan").unwrap();
        let mut refs = HashSet::new();
        refs.insert(protected.hash.clone());
        let report = store
            .garbage_collect(&refs, Duration::from_secs(60), SystemTime::now())
            .unwrap();
        assert!(report.removed.is_empty());
        assert_eq!(report.protected, 1);
        assert_eq!(report.kept, 2);
        // Simulate both orphans being old by setting them just past a zero grace.
        let report = store
            .garbage_collect(
                &refs,
                Duration::from_secs(0),
                SystemTime::now() + Duration::from_secs(2),
            )
            .unwrap();
        assert!(report.removed.contains(&orphan.hash));
        assert!(report.removed.contains(&recent.hash));
        assert!(store.verify(&protected.hash).is_ok());
    }

    #[test]
    fn lineage_and_backup_restore_work() {
        let (_dir, store) = store();
        let raw = store.put_bytes(b"raw").unwrap();
        let edited = store.put_bytes(b"redacted").unwrap();
        store
            .record_lineage(
                &edited.hash,
                BlobKind::Derivative,
                Some(&raw.hash),
                Some("redact"),
            )
            .unwrap();
        let record = store.lineage(&edited.hash).unwrap().unwrap();
        assert_eq!(record.parent.as_deref(), Some(raw.hash.as_str()));
        assert_eq!(record.kind, BlobKind::Derivative);
        let backup_dir = test_tempdir();
        assert_eq!(store.backup_to(backup_dir.path()).unwrap(), 2);
        let restored = BlobStore::restore_from(backup_dir.path()).unwrap();
        assert_eq!(restored.read_verified(&raw.hash).unwrap(), b"raw");
        assert_eq!(restored.lineage(&edited.hash).unwrap().unwrap(), record);
    }
}
