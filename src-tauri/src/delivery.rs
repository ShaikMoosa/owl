//! Copy and Save for a published capture (SMO-366).
use owl_core::clipboard_payload::ClipboardPayload;
use owl_core::codec::{OutputFormat, decode_still};
use owl_core::export_save::{ExportService, NamingContext, OverwritePolicy};
use owl_platform_windows::MAX_CAPTURE_PIXELS;
use std::path::{Path, PathBuf};

const TEMPLATE: &str = "{name} {date} {time}{counter}.{ext}";

/// Build the clipboard representations of a PNG capture.
pub fn clipboard_payload(png: Vec<u8>) -> Result<ClipboardPayload, String> {
    let image = decode_still(&png, OutputFormat::Png, MAX_CAPTURE_PIXELS)
        .map_err(|error| error.to_string())?;
    ClipboardPayload::build(image.width, image.height, &image.rgba, png, "").map_err(str::to_string)
}

/// Write a new file in `directory`; an existing file is never replaced.
pub fn save_png(
    directory: &Path,
    date: String,
    time: String,
    png: &[u8],
) -> Result<PathBuf, String> {
    let context = NamingContext {
        name: "Owl".into(),
        ext: "png".into(),
        date,
        time,
    };
    ExportService::open(directory)
        .and_then(|service| service.save(&context, TEMPLATE, png, OverwritePolicy::Unique))
        .map(|saved| saved.path)
        .map_err(|error| format!("could not save the capture: {error}"))
}

/// Like [`save_png`], in any still format and under a name the user typed.
pub fn save_named(
    directory: &Path,
    name: String,
    format: OutputFormat,
    file: &[u8],
) -> Result<PathBuf, String> {
    let ext = match format {
        OutputFormat::Png => "png",
        OutputFormat::Jpeg => "jpg",
        OutputFormat::Webp => "webp",
    };
    save_named_as(directory, name, ext, file)
}

/// [`save_named`] for a file with the extension `ext`.
pub fn save_named_as(
    directory: &Path,
    name: String,
    ext: &str,
    file: &[u8],
) -> Result<PathBuf, String> {
    let context = NamingContext {
        name,
        ext: ext.into(),
        date: String::new(),
        time: String::new(),
    };
    ExportService::open(directory)
        .and_then(|service| {
            service.save(
                &context,
                "{name}{counter}.{ext}",
                file,
                OverwritePolicy::Unique,
            )
        })
        .map(|saved| saved.path)
        .map_err(|error| format!("could not save the capture: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::codec::{EncodeOptions, RawImage, encode_still};

    fn png() -> Vec<u8> {
        let raw = RawImage::new(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        encode_still(&raw, &options).unwrap().bytes
    }

    #[test]
    fn saving_twice_keeps_both_files() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        let root = tempfile::tempdir_in(base).unwrap();
        let save =
            || save_png(root.path(), "2026-12-24".into(), "12-00-00".into(), &png()).unwrap();

        let (first, second) = (save(), save());

        assert_eq!(first.file_name().unwrap(), "Owl 2026-12-24 12-00-00.png");
        assert_eq!(second.file_name().unwrap(), "Owl 2026-12-24 12-00-00 1.png");
        assert_eq!(std::fs::read(first).unwrap(), png());
    }

    #[test]
    fn a_typed_name_takes_the_extension_of_its_format() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        let root = tempfile::tempdir_in(base).unwrap();
        for (format, file) in [
            (OutputFormat::Png, "Overview.png"),
            (OutputFormat::Jpeg, "Overview.jpg"),
            (OutputFormat::Webp, "Overview.webp"),
        ] {
            let saved = save_named(root.path(), "Overview".into(), format, b"file").unwrap();
            assert_eq!(saved.file_name().unwrap(), file);
        }
    }

    #[test]
    fn a_typed_name_becomes_the_file_name_inside_the_folder() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        let root = tempfile::tempdir_in(base).unwrap();
        let save =
            |name: &str| save_named(root.path(), name.into(), OutputFormat::Png, &png()).unwrap();

        assert_eq!(save("Overview").file_name().unwrap(), "Overview.png");
        assert_eq!(save("Overview").file_name().unwrap(), "Overview 1.png");
        assert_eq!(save("../up").parent().unwrap(), root.path());
    }

    #[test]
    fn clipboard_payload_carries_the_pixels_as_bgra() {
        let payload = clipboard_payload(png()).unwrap();
        assert_eq!(&payload.dib_v5[124..], &[0, 0, 255, 255, 255, 0, 0, 255]);
        assert_eq!(payload.png, png());
    }
}
