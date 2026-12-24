//! Durable capture publication (SMO-363): raw pixels are stored first, the PNG
//! derivative second, and an asset is only described once both are on disk.
use owl_core::blob_store::{BlobKind, BlobStore};
use owl_core::capture_state::{CaptureAsset, CaptureMachine, RawCapture};
use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};
use owl_platform_windows::{CapturedImage, MAX_CAPTURE_PIXELS};

/// Largest blob a capture can produce: one RGBA image at the platform budget.
pub const MAX_CAPTURE_BLOB_BYTES: u64 = MAX_CAPTURE_PIXELS * 4;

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
) -> Result<CaptureAsset, String> {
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
            return Err(message);
        }
    };
    machine
        .capture_succeeded(
            RawCapture {
                raw_hash: raw_record.hash.clone(),
                width,
                height,
            },
            now_ms(),
        )
        .map_err(|error| error.to_string())?;
    match write_derivative(store, &raw_record.hash, width, height, rgba) {
        Ok(output_hash) => {
            let asset = CaptureAsset {
                asset_id,
                raw_hash: raw_record.hash,
                output_hash,
                width,
                height,
                format: OutputFormat::Png.mime().to_string(),
            };
            machine
                .processing_succeeded(asset.clone(), now_ms())
                .map_err(|error| error.to_string())?;
            Ok(asset)
        }
        Err(message) => {
            machine
                .processing_failed(message.clone(), now_ms())
                .map_err(|error| error.to_string())?;
            Err(message)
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
}
