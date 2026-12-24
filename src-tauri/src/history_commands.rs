//! Persisted capture history (SMO-374): record, list, thumbnail, pin, delete.
use owl_core::blob_store::BlobStore;
use owl_core::capture_state::CaptureAsset;
use owl_core::codec::RawImage;
use owl_core::derivative_cache::{CacheKey, DerivativeCache};
use owl_core::history_store::{HistoryError, HistoryRecord, HistoryStore, set_aside};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager};

const THUMBNAIL_EDGE: u32 = 320;
const CACHE_QUOTA_BYTES: u64 = 64 * 1024 * 1024;

/// Captures publish together; a delete runs alone. Otherwise a delete could
/// remove files an identical capture has just stored but not yet recorded.
static FILES: RwLock<()> = RwLock::new(());

/// Tell the window that a saved capture is missing from History.
pub fn warn_unrecorded(app: &AppHandle, message: String) {
    if let Err(error) = app.emit("owl://history-failed", message) {
        eprintln!("OWL_HISTORY_WARNING {error}");
    }
}

/// What the History screen needs to know about a failure.
#[derive(Debug, Serialize)]
pub struct HistoryFailure {
    pub message: String,
    /// The database can only be used again after being set aside.
    pub damaged: bool,
}

impl From<HistoryError> for HistoryFailure {
    fn from(error: HistoryError) -> Self {
        Self {
            damaged: matches!(error, HistoryError::Damaged(_)),
            message: error.to_string(),
        }
    }
}

fn failure(message: impl ToString) -> HistoryFailure {
    HistoryFailure {
        message: message.to_string(),
        damaged: false,
    }
}

/// The files history works with, all under the app data directory.
#[derive(Debug, Clone)]
pub struct Library {
    pub database: PathBuf,
    pub assets: PathBuf,
    pub cache: PathBuf,
}

impl Library {
    pub fn under(root: &Path) -> Self {
        Self {
            database: root.join("history.db"),
            assets: root.join("assets"),
            cache: root.join("thumbnails"),
        }
    }

    pub fn of(app: &AppHandle) -> Result<Self, String> {
        app.path()
            .app_data_dir()
            .map(|root| Self::under(&root))
            .map_err(|error| format!("could not locate the app data directory: {error}"))
    }

    fn blobs(&self) -> Result<BlobStore, HistoryFailure> {
        BlobStore::open(&self.assets, crate::capture_service::MAX_CAPTURE_BLOB_BYTES)
            .map_err(failure)
    }

    fn thumbnails(&self) -> Result<DerivativeCache, HistoryFailure> {
        DerivativeCache::open(&self.cache, CACHE_QUOTA_BYTES).map_err(failure)
    }

    fn open(&self) -> Result<HistoryStore, HistoryFailure> {
        Ok(HistoryStore::open(&self.database)?)
    }

    /// Add a capture to history.
    pub fn record(&self, asset: &CaptureAsset) -> Result<(), HistoryFailure> {
        Ok(self.open()?.record(asset, now_ms())?)
    }

    /// Store a capture's files and add it to history as one step. The capture
    /// is safe once stored, so a history failure is passed to `warn` and the
    /// capture still succeeds.
    pub fn publish<E>(
        &self,
        warn: impl FnOnce(String),
        work: impl FnOnce() -> Result<CaptureAsset, E>,
    ) -> Result<CaptureAsset, E> {
        let _files = FILES.read().unwrap_or_else(PoisonError::into_inner);
        let asset = work()?;
        if let Err(failure) = self.record(&asset) {
            eprintln!("OWL_HISTORY_WARNING {}", failure.message);
            warn(failure.message);
        }
        Ok(asset)
    }

    pub fn list(&self) -> Result<Vec<HistoryRecord>, HistoryFailure> {
        Ok(self.open()?.list()?)
    }

    pub fn pin(&self, asset_id: &str, pinned: bool) -> Result<(), HistoryFailure> {
        Ok(self.open()?.set_pinned(asset_id, pinned)?)
    }

    /// Delete an entry and the files no other capture uses. Files the user
    /// saved elsewhere are theirs and stay.
    pub fn delete(&self, asset_id: &str) -> Result<(), HistoryFailure> {
        let _files = FILES.write().unwrap_or_else(PoisonError::into_inner);
        let blobs = self.blobs()?;
        let thumbnails = self.thumbnails()?;
        self.open()?.delete(asset_id, |released| {
            for hash in released {
                thumbnails.invalidate_input(hash).map_err(failure)?;
                blobs.remove(hash).map_err(failure)?;
            }
            Ok(())
        })
    }

    /// A small PNG of a capture, generated on first use.
    pub fn thumbnail(&self, asset_id: &str) -> Result<Vec<u8>, HistoryFailure> {
        let record = self
            .open()?
            .get(asset_id)?
            .ok_or_else(|| failure("that capture is no longer in history"))?;
        let cache = self.thumbnails()?;
        let key = CacheKey {
            input_hash: record.asset.raw_hash.clone(),
            recipe: "history-thumbnail".into(),
            revision: 0,
            version: 1,
        };
        if let Some(png) = cache.get(&key).map_err(failure)? {
            return Ok(png);
        }
        let pixels = self
            .blobs()?
            .read_verified(&record.asset.raw_hash)
            .map_err(failure)?;
        let raw =
            RawImage::new(record.asset.width, record.asset.height, pixels).map_err(failure)?;
        let png = cache
            .cache_thumbnail(&raw, &key, THUMBNAIL_EDGE)
            .map_err(failure)?;
        cache.enforce_quota().map_err(failure)?;
        Ok(png)
    }

    /// Keep a damaged database under another name so a new one can be made.
    pub fn reset(&self) -> Result<String, HistoryFailure> {
        match HistoryStore::open(&self.database) {
            Err(HistoryError::Damaged(_)) => {
                Ok(set_aside(&self.database, now_ms())?.display().to_string())
            }
            Err(error) => Err(error.into()),
            Ok(_) => Err(failure("the history database is not damaged")),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Run one library operation off the UI thread.
async fn blocking<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(Library) -> Result<T, HistoryFailure> + Send + 'static,
) -> Result<T, HistoryFailure> {
    let library = Library::of(&app).map_err(failure)?;
    tauri::async_runtime::spawn_blocking(move || work(library))
        .await
        .map_err(|error| failure(format!("history task failed: {error}")))?
}

#[tauri::command]
pub async fn history_list(app: AppHandle) -> Result<Vec<HistoryRecord>, HistoryFailure> {
    blocking(app, |library| library.list()).await
}

#[tauri::command]
pub async fn history_pin(
    app: AppHandle,
    asset_id: String,
    pinned: bool,
) -> Result<(), HistoryFailure> {
    blocking(app, move |library| library.pin(&asset_id, pinned)).await
}

#[tauri::command]
pub async fn history_delete(app: AppHandle, asset_id: String) -> Result<(), HistoryFailure> {
    blocking(app, move |library| library.delete(&asset_id)).await
}

#[tauri::command]
pub async fn history_thumbnail(
    app: AppHandle,
    asset_id: String,
) -> Result<Response, HistoryFailure> {
    blocking(app, move |library| library.thumbnail(&asset_id))
        .await
        .map(Response::new)
}

#[tauri::command]
pub async fn history_reset(app: AppHandle) -> Result<String, HistoryFailure> {
    blocking(app, |library| library.reset()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture_service::publish_capture;
    use owl_core::capture_state::CaptureMachine;
    use owl_core::codec::{OutputFormat, decode_still};
    use owl_platform_windows::CapturedImage;

    fn temp_library() -> (tempfile::TempDir, Library) {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        let root = tempfile::tempdir_in(base).unwrap();
        let library = Library::under(root.path());
        (root, library)
    }

    fn capture(library: &Library, id: &str) -> CaptureAsset {
        let mut machine = CaptureMachine::new(0);
        machine.begin_selection(0).unwrap();
        machine.confirm_selection(0).unwrap();
        let image = CapturedImage {
            width: 640,
            height: 320,
            rgba: vec![200; 640 * 320 * 4],
        };
        let store = library.blobs().unwrap();
        let asset = publish_capture(&store, &mut machine, image, id.into(), &|| 1).unwrap();
        library.record(&asset).unwrap();
        asset
    }

    #[test]
    fn thumbnails_are_bounded_and_keep_the_aspect_ratio() {
        let (_root, library) = temp_library();
        capture(&library, "a");

        let png = library.thumbnail("a").unwrap();

        let decoded = decode_still(&png, OutputFormat::Png, 1_000_000).unwrap();
        assert_eq!((decoded.width, decoded.height), (320, 160));
        assert_eq!(library.thumbnail("a").unwrap(), png);
    }

    #[test]
    fn delete_removes_the_captured_pixels_from_disk() {
        let (_root, library) = temp_library();
        let asset = capture(&library, "a");
        library.thumbnail("a").unwrap();

        library.delete("a").unwrap();

        let blobs = library.blobs().unwrap();
        assert!(!blobs.blob_path(&asset.raw_hash).unwrap().exists());
        assert!(!blobs.blob_path(&asset.output_hash).unwrap().exists());
        assert_eq!(library.thumbnails().unwrap().usage().unwrap().0, 0);
        assert!(library.list().unwrap().is_empty());
    }

    #[test]
    fn only_a_damaged_database_can_be_reset() {
        let (_root, library) = temp_library();
        capture(&library, "a");
        assert!(library.reset().is_err());

        std::fs::write(&library.database, "not a database\n".repeat(64)).unwrap();
        for suffix in ["-wal", "-shm"] {
            let mut side = library.database.as_os_str().to_owned();
            side.push(suffix);
            let _ = std::fs::remove_file(side);
        }
        assert!(library.list().unwrap_err().damaged);
        library.reset().unwrap();
        assert!(library.list().unwrap().is_empty());
    }

    #[test]
    fn thumbnails_made_at_the_same_time_all_succeed() {
        for _ in 0..5 {
            let (_root, library) = temp_library();
            for n in 0..12 {
                capture(&library, &n.to_string());
            }
            std::thread::scope(|scope| {
                let workers: Vec<_> = (0..12)
                    .map(|n| {
                        let library = &library;
                        scope.spawn(move || library.thumbnail(&n.to_string()))
                    })
                    .collect();
                for worker in workers {
                    worker.join().unwrap().unwrap();
                }
            });
        }
    }

    #[test]
    fn a_delete_that_cannot_remove_the_files_keeps_the_entry() {
        let (_root, library) = temp_library();
        let asset = capture(&library, "a");
        let raw = library.blobs().unwrap().blob_path(&asset.raw_hash).unwrap();
        let output = library
            .blobs()
            .unwrap()
            .blob_path(&asset.output_hash)
            .unwrap();
        let pixels = std::fs::read(&raw).unwrap();
        // A directory where the file was cannot be removed as a file.
        std::fs::remove_file(&raw).unwrap();
        std::fs::create_dir(&raw).unwrap();

        assert!(library.delete("a").is_err());
        assert_eq!(library.list().unwrap().len(), 1);

        std::fs::remove_dir(&raw).unwrap();
        std::fs::write(&raw, pixels).unwrap();
        library.delete("a").unwrap();
        assert!(!raw.exists() && !output.exists());
        assert!(library.list().unwrap().is_empty());
    }

    fn publish(library: &Library, id: &str) -> CaptureAsset {
        let mut machine = CaptureMachine::new(0);
        machine.begin_selection(0).unwrap();
        machine.confirm_selection(0).unwrap();
        let image = CapturedImage {
            width: 8,
            height: 8,
            rgba: vec![7; 8 * 8 * 4],
        };
        let store = library.blobs().unwrap();
        publish_capture(&store, &mut machine, image, id.into(), &|| 1).unwrap()
    }

    #[test]
    fn a_capture_history_cannot_record_is_reported_and_kept() {
        let (_root, library) = temp_library();
        std::fs::write(&library.database, "not a database\n".repeat(64)).unwrap();
        let mut warning = None;

        let asset = library
            .publish(
                |message| warning = Some(message),
                || Ok::<_, ()>(publish(&library, "a")),
            )
            .unwrap();

        assert!(warning.unwrap().contains("damaged"));
        assert!(library.blobs().unwrap().verify(&asset.raw_hash).is_ok());
    }

    #[test]
    fn a_delete_waits_for_an_identical_capture_being_published() {
        let (_root, library) = temp_library();
        library.record(&publish(&library, "old")).unwrap();
        let (stored, when_stored) = std::sync::mpsc::channel();

        let asset = std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                library.publish(
                    |message| panic!("{message}"),
                    || {
                        // Same pixels as "old": the files are already there.
                        let asset = publish(&library, "new");
                        stored.send(()).unwrap();
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        Ok::<_, ()>(asset)
                    },
                )
            });
            when_stored.recv().unwrap();
            library.delete("old").unwrap();
            worker.join().unwrap().unwrap()
        });

        let blobs = library.blobs().unwrap();
        assert!(blobs.verify(&asset.raw_hash).is_ok());
        assert!(blobs.verify(&asset.output_hash).is_ok());
    }
}
