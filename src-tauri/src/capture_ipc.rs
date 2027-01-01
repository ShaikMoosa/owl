//! Real Windows display capture, published to the local blob store.
use crate::capture_service::{
    CaptureFailure, MAX_CAPTURE_BLOB_BYTES, publish_capture, retry_publish,
};
use crate::delivery;
use crate::history_commands::{Library, warn_unrecorded};
use crate::text::CopyOrder;
use owl_core::blob_store::BlobStore;
use owl_core::capture_state::{CaptureAsset, CaptureMachine, RawCapture};
use owl_core::codec::{OutputFormat, decode_still};
use owl_platform_windows::{
    CaptureOptions, CapturedImage, MAX_CAPTURE_PIXELS, capture_display_with_options, clipboard,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager};

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
static ASSET_SEQUENCE: AtomicU64 = AtomicU64::new(1);

pub(crate) fn new_asset_id() -> String {
    let unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or_default();
    let sequence = ASSET_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    format!("cap-{unix_ms}-{sequence}")
}

pub(crate) fn open_store(root: PathBuf) -> Result<BlobStore, String> {
    BlobStore::open(root, MAX_CAPTURE_BLOB_BYTES).map_err(|error| error.to_string())
}

pub(crate) fn blob_root(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|directory| directory.join("assets"))
        .map_err(|error| format!("could not locate the capture store: {error}"))
}

fn capture_asset_blocking(
    root: PathBuf,
    display_id: Option<String>,
    options: CaptureOptions,
) -> Result<CaptureAsset, CaptureFailure> {
    let store = open_store(root)?;
    let started = Instant::now();
    let now_ms = move || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut machine = CaptureMachine::new(0);
    // Fullscreen capture has no interactive selection step.
    machine
        .begin_selection(now_ms())
        .and_then(|()| machine.confirm_selection(now_ms()))
        .map_err(|error| error.to_string())?;
    let capture = capture_display_with_options(display_id.as_deref(), options)
        .map_err(|error| error.to_string())?;
    let asset = publish_capture(&store, &mut machine, capture, new_asset_id(), &now_ms)?;
    let timing = machine.timing_snapshot(now_ms());
    eprintln!(
        "OWL_CAPTURE_TIMING total_ms={} stages={:?}",
        timing.total_ms, timing.stages
    );
    Ok(asset)
}

pub(crate) fn read_png_blocking(root: PathBuf, output_hash: String) -> Result<Vec<u8>, String> {
    let bytes = open_store(root)?
        .read_verified(&output_hash)
        .map_err(|error| error.to_string())?;
    if !bytes.starts_with(&PNG_SIGNATURE) {
        return Err("the requested capture is not a PNG".into());
    }
    Ok(bytes)
}

/// A larger file is refused before it is decoded.
const MAX_IMPORT_BYTES: usize = 64 * 1024 * 1024;

/// The pixels of a file the user chose, told apart by what it holds, not its name.
pub(crate) fn imported_image(bytes: &[u8]) -> Result<CapturedImage, String> {
    let format = if bytes.starts_with(&PNG_SIGNATURE) {
        OutputFormat::Png
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        OutputFormat::Jpeg
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        OutputFormat::Webp
    } else {
        return Err("Owl can open PNG, JPEG and WebP images.".into());
    };
    let still = decode_still(bytes, format, MAX_CAPTURE_PIXELS)
        .map_err(|error| format!("The image could not be opened: {error}"))?;
    Ok(CapturedImage {
        width: still.width,
        height: still.height,
        rgba: still.rgba,
    })
}

/// Bring an image the user opened, dropped or pasted into Owl, like a capture.
#[tauri::command]
pub async fn import_image(app: AppHandle, request: Request<'_>) -> Result<CaptureAsset, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("no image was sent".into());
    };
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err("The image file is larger than 64 MB.".into());
    }
    let bytes = bytes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::area::publish_selection(&app, imported_image(&bytes)?)
            .map_err(|failure| failure.message)
    })
    .await
    .map_err(|error| format!("opening the image failed: {error}"))?
}

/// Capture the cursor display (or an explicit Owl monitor id) into the store.
#[tauri::command]
pub async fn capture_asset(
    app: AppHandle,
    display_id: Option<String>,
    include_cursor: Option<bool>,
    hide_desktop_icons: Option<bool>,
) -> Result<CaptureAsset, CaptureFailure> {
    let root = blob_root(&app)?;
    let options = CaptureOptions {
        include_cursor: include_cursor.unwrap_or(false),
        hide_desktop_icons: hide_desktop_icons.unwrap_or(false),
    };
    let library = Library::of(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        library.publish(
            |message| warn_unrecorded(&app, message),
            || capture_asset_blocking(root, display_id, options),
        )
    })
    .await
    .map_err(|error| format!("display capture task failed: {error}"))?
}

/// Re-run processing for a capture whose pixels were saved.
#[tauri::command]
pub async fn retry_capture(
    app: AppHandle,
    raw: RawCapture,
) -> Result<CaptureAsset, CaptureFailure> {
    let root = blob_root(&app)?;
    let library = Library::of(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        library.publish(
            |message| warn_unrecorded(&app, message),
            || retry_publish(&open_store(root)?, raw, new_asset_id()),
        )
    })
    .await
    .map_err(|error| format!("capture retry task failed: {error}"))?
}

/// Put a published capture on the clipboard.
#[tauri::command]
pub async fn copy_capture(app: AppHandle, output_hash: String) -> Result<(), String> {
    let root = blob_root(&app)?;
    #[cfg(windows)]
    let owner = app
        .get_webview_window("main")
        .ok_or("the Owl window is not available")?
        .hwnd()
        .map_err(|error| error.to_string())?
        .0 as isize;
    #[cfg(not(windows))]
    let owner = 0;
    // Claimed now, so a text read still running cannot replace the picture.
    let request = app.state::<CopyOrder>().request();
    tauri::async_runtime::spawn_blocking(move || {
        let payload = delivery::clipboard_payload(read_png_blocking(root, output_hash)?)?;
        request.copy(|| {
            clipboard::copy_image(owner, &payload.dib_v5, &payload.png)
                .map_err(|error| error.to_string())
        })
    })
    .await
    .map_err(|error| format!("copy task failed: {error}"))?
}

/// Save a published capture to Pictures/Owl and return the file path.
#[tauri::command]
pub async fn save_capture(
    app: AppHandle,
    output_hash: String,
    date: String,
    time: String,
) -> Result<String, String> {
    let root = blob_root(&app)?;
    let directory = app
        .path()
        .picture_dir()
        .map_err(|error| format!("could not locate the Pictures folder: {error}"))?
        .join("Owl");
    tauri::async_runtime::spawn_blocking(move || {
        let png = read_png_blocking(root, output_hash)?;
        delivery::save_png(&directory, date, time, &png).map(|path| path.display().to_string())
    })
    .await
    .map_err(|error| format!("save task failed: {error}"))?
}

/// Return the verified PNG derivative of a published capture as raw bytes.
#[tauri::command]
pub async fn read_capture_png(app: AppHandle, output_hash: String) -> Result<Response, String> {
    let root = blob_root(&app)?;
    let bytes = tauri::async_runtime::spawn_blocking(move || read_png_blocking(root, output_hash))
        .await
        .map_err(|error| format!("capture read task failed: {error}"))??;
    Ok(Response::new(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};

    fn temp_root() -> tempfile::TempDir {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn real_display_capture_is_published_and_readable_as_png() {
        let root = temp_root();
        let asset =
            capture_asset_blocking(root.path().to_path_buf(), None, CaptureOptions::default())
                .unwrap();
        assert!(asset.width > 0 && asset.height > 0);
        let png = read_png_blocking(root.path().to_path_buf(), asset.output_hash).unwrap();
        assert!(png.starts_with(&PNG_SIGNATURE));
        assert!(
            read_png_blocking(root.path().to_path_buf(), asset.raw_hash).is_err(),
            "raw pixels are not served as a PNG"
        );
    }

    #[test]
    fn reading_rejects_path_like_hashes() {
        let root = temp_root();
        assert!(
            read_png_blocking(root.path().to_path_buf(), "../../settings.json".into()).is_err()
        );
    }

    fn picture(format: OutputFormat) -> Vec<u8> {
        let raw = RawImage::new(3, 2, [200, 90, 20, 255].repeat(6)).unwrap();
        encode_still(&raw, &EncodeOptions::new(format))
            .unwrap()
            .bytes
    }

    #[test]
    fn png_jpeg_and_webp_pictures_can_be_opened() {
        for format in [OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::Webp] {
            let image = imported_image(&picture(format)).unwrap();
            assert_eq!((image.width, image.height, image.rgba.len()), (3, 2, 24));
        }
    }

    #[test]
    fn other_files_are_refused_by_what_they_hold() {
        for bytes in [&b"GIF89a......"[..], b"just text", b"", b"RIFF....WAVE"] {
            assert_eq!(
                imported_image(bytes).unwrap_err(),
                "Owl can open PNG, JPEG and WebP images."
            );
        }
        // A picture cut short is reported, not opened.
        assert!(imported_image(&picture(OutputFormat::Png)[..20]).is_err());
    }

    #[test]
    fn asset_ids_are_unique() {
        assert_ne!(new_asset_id(), new_asset_id());
    }
}
