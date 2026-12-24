//! Durable capture publication (SMO-363): raw pixels are stored first, the PNG
//! derivative second, and an asset is only described once both are on disk.
use owl_core::blob_store::{BlobKind, BlobStore};
use owl_core::capture_state::{CaptureAsset, CaptureMachine, RawCapture};
use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};
use owl_platform_windows::{CapturedImage, MAX_CAPTURE_PIXELS};
use serde::Serialize;

/// Largest blob a capture can produce: one RGBA image at the platform budget.
pub const MAX_CAPTURE_BLOB_BYTES: u64 = MAX_CAPTURE_PIXELS * 4;

/// Why a capture did not become an asset. `raw` is set when the pixels were
/// saved and only the processing step needs to run again.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureFailure {
    pub message: String,
    pub raw: Option<RawCapture>,
}

impl From<String> for CaptureFailure {
    fn from(message: String) -> Self {
        Self { message, raw: None }
    }
}

/// Build the asset for pixels that are already stored.
pub fn retry_publish(
    store: &BlobStore,
    raw: RawCapture,
    asset_id: String,
) -> Result<CaptureAsset, CaptureFailure> {
    let pixels = store
        .read_verified(&raw.raw_hash)
        .map_err(|error| format!("could not read the saved pixels: {error}"));
    pixels
        .and_then(|rgba| write_derivative(store, &raw.raw_hash, raw.width, raw.height, rgba))
        .map(|output_hash| png_asset(asset_id, &raw, output_hash))
        .map_err(|message| CaptureFailure {
            message,
            raw: Some(raw),
        })
}

fn png_asset(asset_id: String, raw: &RawCapture, output_hash: String) -> CaptureAsset {
    CaptureAsset {
        asset_id,
        raw_hash: raw.raw_hash.clone(),
        output_hash,
        width: raw.width,
        height: raw.height,
        format: OutputFormat::Png.mime().to_string(),
    }
}

/// Store a captured image and drive `machine` from `Capturing` to `Ready`.
///
/// On a processing failure the machine stays in `Processing` and the raw blob,
/// if it was written, remains in the store.
pub fn publish_capture(
    store: &BlobStore,
    machine: &mut CaptureMachine,
    capture: CapturedImage,
    asset_id: String,
    now_ms: &dyn Fn() -> u64,
) -> Result<CaptureAsset, CaptureFailure> {
    let CapturedImage {
        width,
        height,
        rgba,
    } = capture;
    let raw_record = match store.put_bytes(&rgba) {
        Ok(record) => record,
        Err(error) => {
            let message = format!("could not store the captured pixels: {error}");
            machine
                .capture_failed(message.clone(), now_ms())
                .map_err(|error| error.to_string())?;
            return Err(message.into());
        }
    };
    let raw = RawCapture {
        raw_hash: raw_record.hash,
        width,
        height,
    };
    machine
        .capture_succeeded(raw.clone(), now_ms())
        .map_err(|error| error.to_string())?;
    match write_derivative(store, &raw.raw_hash, width, height, rgba) {
        Ok(output_hash) => {
            let asset = png_asset(asset_id, &raw, output_hash);
            machine
                .processing_succeeded(asset.clone(), now_ms())
                .map_err(|error| error.to_string())?;
            Ok(asset)
        }
        Err(message) => {
            machine
                .processing_failed(message.clone(), now_ms())
                .map_err(|error| error.to_string())?;
            Err(CaptureFailure {
                message,
                raw: Some(raw),
            })
        }
    }
}

/// Encode the PNG derivative of a stored raw blob and record its lineage.
fn write_derivative(
    store: &BlobStore,
    raw_hash: &str,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
) -> Result<String, String> {
    let raw = RawImage::new(width, height, rgba).map_err(|error| error.to_string())?;
    let mut options = EncodeOptions::new(OutputFormat::Png);
    options.max_thumbnail_edge = 0;
    let png = encode_still(&raw, &options)
        .map_err(|error| error.to_string())?
        .bytes;
    let record = store.put_bytes(&png).map_err(|error| error.to_string())?;
    store
        .record_lineage(raw_hash, BlobKind::Original, None, None)
        .and_then(|()| {
            store.record_lineage(
                &record.hash,
                BlobKind::Derivative,
                Some(raw_hash),
                Some("encode_png"),
            )
        })
        .map_err(|error| error.to_string())?;
    Ok(record.hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::capture_state::CaptureStage;
    use owl_core::codec::decode_still;
    use std::path::Path;

    fn temp_root() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }

    const PIXELS: [u8; 8] = [255, 0, 0, 255, 0, 0, 255, 255];

    fn fixture() -> CapturedImage {
        CapturedImage {
            width: 2,
            height: 1,
            rgba: PIXELS.to_vec(),
        }
    }

    fn capturing() -> CaptureMachine {
        let mut machine = CaptureMachine::new(0);
        machine.begin_selection(0).unwrap();
        machine.confirm_selection(0).unwrap();
        machine
    }

    #[test]
    fn publishes_immutable_raw_and_png_derivative() {
        let root = temp_root();
        let store = BlobStore::open(root.path(), MAX_CAPTURE_BLOB_BYTES).unwrap();
        let mut machine = capturing();

        let asset =
            publish_capture(&store, &mut machine, fixture(), "cap-1".into(), &|| 7).unwrap();

        assert_eq!(machine.stage(), CaptureStage::Ready);
        assert_eq!(machine.asset(), Some(&asset));
        assert_eq!((asset.width, asset.height), (2, 1));
        assert_eq!(asset.format, "image/png");
        assert_eq!(store.read_verified(&asset.raw_hash).unwrap(), PIXELS);
        let png = store.read_verified(&asset.output_hash).unwrap();
        let decoded = decode_still(&png, OutputFormat::Png, 100).unwrap();
        assert_eq!(decoded.rgba, PIXELS);
        let lineage = store.lineage(&asset.output_hash).unwrap().unwrap();
        assert_eq!(lineage.parent.as_deref(), Some(asset.raw_hash.as_str()));
    }

    #[test]
    fn publishing_the_same_pixels_again_reuses_the_blobs() {
        let root = temp_root();
        let store = BlobStore::open(root.path(), MAX_CAPTURE_BLOB_BYTES).unwrap();

        let first =
            publish_capture(&store, &mut capturing(), fixture(), "cap-1".into(), &|| 1).unwrap();
        let second =
            publish_capture(&store, &mut capturing(), fixture(), "cap-2".into(), &|| 2).unwrap();

        assert_eq!(first.raw_hash, second.raw_hash);
        assert_eq!(first.output_hash, second.output_hash);
        assert_eq!(store.verify_all().unwrap().checked, 2);
    }

    #[test]
    fn encode_failure_keeps_raw_blob_and_publishes_no_asset() {
        let root = temp_root();
        let store = BlobStore::open(root.path(), MAX_CAPTURE_BLOB_BYTES).unwrap();
        let mut machine = capturing();
        // Claims 4x4 but carries only two pixels, so encoding is rejected.
        let broken = CapturedImage {
            width: 4,
            height: 4,
            rgba: PIXELS.to_vec(),
        };

        assert!(publish_capture(&store, &mut machine, broken, "cap-1".into(), &|| 1).is_err());

        assert_eq!(machine.stage(), CaptureStage::Processing);
        assert!(machine.asset().is_none());
        assert!(machine.last_failure().is_some());
        let raw_hash = machine.raw().unwrap().raw_hash.clone();
        assert_eq!(store.read_verified(&raw_hash).unwrap(), PIXELS);
    }

    #[test]
    fn failed_raw_write_is_a_capture_failure_with_no_asset() {
        let root = temp_root();
        let store = BlobStore::open(root.path(), 4).unwrap();
        let mut machine = capturing();

        assert!(publish_capture(&store, &mut machine, fixture(), "cap-1".into(), &|| 1).is_err());

        assert_eq!(machine.stage(), CaptureStage::Capturing);
        assert!(machine.raw().is_none() && machine.asset().is_none());
        assert!(machine.last_failure().is_some());
    }

    #[test]
    fn retry_publishes_the_asset_from_the_preserved_raw_pixels() {
        let root = temp_root();
        let store = BlobStore::open(root.path(), MAX_CAPTURE_BLOB_BYTES).unwrap();
        // Raw pixels are on disk, as after a failed PNG step.
        let raw = RawCapture {
            raw_hash: store.put_bytes(&PIXELS).unwrap().hash,
            width: 2,
            height: 1,
        };

        let asset = retry_publish(&store, raw.clone(), "cap-2".into()).unwrap();

        assert_eq!(asset.raw_hash, raw.raw_hash);
        let png = store.read_verified(&asset.output_hash).unwrap();
        assert_eq!(
            decode_still(&png, OutputFormat::Png, 100).unwrap().rgba,
            PIXELS
        );
    }

    #[test]
    fn a_processing_failure_reports_the_raw_capture_to_retry() {
        let root = temp_root();
        let store = BlobStore::open(root.path(), MAX_CAPTURE_BLOB_BYTES).unwrap();
        let broken = CapturedImage {
            width: 4,
            height: 4,
            rgba: PIXELS.to_vec(),
        };

        let failure =
            publish_capture(&store, &mut capturing(), broken, "cap-1".into(), &|| 1).unwrap_err();

        let raw = failure.raw.expect("the raw capture must be reported");
        assert_eq!((raw.width, raw.height), (4, 4));
        assert_eq!(store.read_verified(&raw.raw_hash).unwrap(), PIXELS);
    }
}
