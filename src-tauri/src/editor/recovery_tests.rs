//! Text-recovery tests for redaction (SMO-390), which ADR 0004 makes release
//! blocking. Windows' own OCR reads what the editor exports, after putting a
//! framed picture back the way it was, and must not find what was redacted.
use super::*;
use serde_json::{Value, json};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

/// Two pictures that differ only where they are redacted.
const PICTURE: &[u8] = include_bytes!("../../tests/fixtures/redaction/secret-a.png");
const OTHER: &[u8] = include_bytes!("../../tests/fixtures/redaction/secret-b.png");
/// Outside every redaction, so it shows the OCR read the picture at all.
const HEADER: &str = "redactiontest";
const SECRETS: [&str; 7] = ["4417", "8265", "3901", "7742", "harbor", "tulip", "seven"];
const MODES: [&str; 3] = ["pixelate", "blur", "solid"];
const FORMATS: [OutputFormat; 3] = [OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::Webp];
/// The formats OCR reads. WebP is lossless here, so it holds the PNG's pixels.
const READ: [OutputFormat; 2] = [OutputFormat::Png, OutputFormat::Jpeg];

/// A redaction over both secret lines.
fn redaction(mode: &str, strength: u8) -> VectorShape {
    serde_json::from_value(json!({
        "id": "r",
        "kind": { "Redaction": { "mode": mode, "strength": strength } },
        "bounds": { "x": 20, "y": 90, "width": 680, "height": 130 },
        "style": {
            "stroke": { "r": 0, "g": 0, "b": 0, "a": 255 }, "fill": null,
            "stroke_width": 1, "opacity": 100
        },
        "rotation_degrees": 0
    }))
    .unwrap()
}

/// Every way of framing the export, as the editor sends it.
fn frames() -> Vec<Value> {
    vec![
        json!({}),
        json!({ "crop": { "x": 10, "y": 10, "width": 700, "height": 215 } }),
        json!({ "flipH": true }),
        json!({ "flipV": true }),
        json!({ "angle": 90 }),
        json!({ "angle": 180 }),
        json!({ "angle": -90 }),
        json!({ "angle": 12 }),
        json!({ "size": { "width": 1440, "height": 480 } }),
        json!({ "size": { "width": 540, "height": 180 } }),
        json!({
            "crop": { "x": 10, "y": 10, "width": 700, "height": 215 },
            "flipH": true, "angle": 90, "size": { "width": 323, "height": 1050 }
        }),
    ]
}

fn export(picture: &[u8], shapes: &[VectorShape], frame: &Value, format: OutputFormat) -> Vec<u8> {
    let frame: Frame = serde_json::from_value(frame.clone()).unwrap();
    // The best JPEG there is, which keeps the most of whatever was left in.
    export_capture(picture.to_vec(), shapes, &frame, format, Some(100)).unwrap()
}

fn pixels(file: &[u8], format: OutputFormat) -> RawImage {
    let image = decode_still(file, format, MAX_CAPTURE_PIXELS).unwrap();
    RawImage::new(image.width, image.height, image.rgba).unwrap()
}

/// What someone holding the export would do first: undo the resize, the turn
/// and the flips, so the text stands upright for the OCR.
fn put_back(file: &[u8], frame: &Value, format: OutputFormat) -> RawImage {
    let mut image = pixels(file, format);
    let apply = |image: RawImage, frame: Value| {
        apply_frame(image, &serde_json::from_value(frame).unwrap()).unwrap()
    };
    if frame.get("size").is_some() {
        let mut unsized_frame = frame.clone();
        unsized_frame.as_object_mut().unwrap().remove("size");
        let before = pixels(
            &export(PICTURE, &[], &unsized_frame, OutputFormat::Png),
            OutputFormat::Png,
        );
        let size = json!({ "width": before.width(), "height": before.height() });
        image = apply(image, json!({ "size": size }));
    }
    if let Some(angle) = frame["angle"].as_i64() {
        image = apply(image, json!({ "angle": -angle }));
    }
    apply(
        image,
        json!({ "flipH": frame["flipH"] == true, "flipV": frame["flipV"] == true }),
    )
}

/// The letters and digits OCR finds, run together and in lower case.
fn read(image: &RawImage) -> String {
    // A free turn leaves clear corners; show them as white paper.
    let bytes: Vec<u8> = image
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            if p[3] == 0 {
                [255; 4]
            } else {
                [p[0], p[1], p[2], 255]
            }
        })
        .collect();
    let writer = DataWriter::new().unwrap();
    writer.WriteBytes(&bytes).unwrap();
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer().unwrap(),
        BitmapPixelFormat::Rgba8,
        image.width() as i32,
        image.height() as i32,
    )
    .unwrap();
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .expect("these tests need a Windows OCR language");
    let result = engine.RecognizeAsync(&bitmap).unwrap().join().unwrap();
    result
        .Text()
        .unwrap()
        .to_string()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase()
}

#[test]
fn without_a_redaction_every_secret_is_read_back() {
    // The control: the same method does recover text that was not redacted.
    for (frame, format) in frames().iter().flat_map(|f| READ.map(|format| (f, format))) {
        let file = export(PICTURE, &[], frame, format);
        let found = read(&put_back(&file, frame, format));
        for wanted in SECRETS.iter().chain([&HEADER]) {
            assert!(
                found.contains(wanted),
                "{format:?} {frame}: no {wanted} in {found}"
            );
        }
    }
}

#[test]
fn a_redacted_export_gives_no_secret_back() {
    for (frame, format) in frames().iter().flat_map(|f| READ.map(|format| (f, format))) {
        for mode in MODES {
            // The weakest strength the editor offers.
            let shapes = [redaction(mode, 10)];
            let file = export(PICTURE, &shapes, frame, format);
            let found = read(&put_back(&file, frame, format));
            let case = format!("{format:?} {mode} {frame}");
            assert!(found.contains(HEADER), "{case}: read only {found}");
            for secret in SECRETS {
                assert!(!found.contains(secret), "{case}: {found}");
            }
        }
    }
}

/// Stronger than any OCR: two different secrets export the same bytes, so
/// nothing about either is left to recover.
#[test]
fn a_redacted_export_is_the_same_whatever_it_covers() {
    for (frame, format) in frames()
        .iter()
        .flat_map(|f| FORMATS.map(|format| (f, format)))
    {
        // They do differ until they are redacted.
        assert!(export(PICTURE, &[], frame, format) != export(OTHER, &[], frame, format));
        for mode in MODES {
            for strength in [10, 100] {
                let shapes = [redaction(mode, strength)];
                assert!(
                    export(PICTURE, &shapes, frame, format)
                        == export(OTHER, &shapes, frame, format),
                    "{format:?} {mode} at {strength}, {frame}"
                );
            }
        }
    }
}
