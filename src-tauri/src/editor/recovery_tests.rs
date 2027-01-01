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

/// What someone holding the export of `picture` would do first: undo the
/// resize, the turn and the flips, so the text stands upright for the OCR.
fn put_back(picture: &[u8], file: &[u8], frame: &Value, format: OutputFormat) -> RawImage {
    let mut image = pixels(file, format);
    let apply = |image: RawImage, frame: Value| {
        apply_frame(image, &serde_json::from_value(frame).unwrap()).unwrap()
    };
    if frame.get("size").is_some() {
        let mut unsized_frame = frame.clone();
        unsized_frame.as_object_mut().unwrap().remove("size");
        let before = pixels(
            &export(picture, &[], &unsized_frame, OutputFormat::Png),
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
        let found = read(&put_back(PICTURE, &file, frame, format));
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
            let found = read(&put_back(PICTURE, &file, frame, format));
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

/// Pictures across fonts, sizes, light and dark, turned text and display scales
/// (SMO-450), each drawn twice with a different secret. `make-paired.ps1` draws
/// them; the header above `60 px × scale` is the same in both.
macro_rules! paired {
    ($($name:literal at $scale:literal),+ $(,)?) => {
        &[$((
            $name,
            $scale,
            include_bytes!(concat!("../../tests/fixtures/redaction/paired/", $name, "-a.png")),
            include_bytes!(concat!("../../tests/fixtures/redaction/paired/", $name, "-b.png")),
        )),+]
    };
}
const PAIRS: &[(&str, f32, &[u8], &[u8])] = paired!(
    "segoe-10" at 1.0,
    "times-16" at 1.0,
    "consolas-24-dark" at 1.0,
    "arial-48" at 1.0,
    "segoe-18-turned" at 1.0,
    "georgia-14-dark" at 1.25,
    "segoe-14-150" at 1.5,
    "calibri-12-200" at 2.0,
);

/// The box around everything either picture has under its header, with no
/// margin at all: the tightest redaction that can still cover both.
fn tight(a: &[u8], b: &[u8], scale: f32, mode: &str) -> VectorShape {
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for picture in [a, b] {
        let image = pixels(picture, OutputFormat::Png);
        let paper: [u8; 4] = image.rgba()[..4].try_into().unwrap();
        for (at, pixel) in image.rgba().as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (at as u32 % image.width(), at as u32 / image.width());
            if y >= (60.0 * scale) as u32 && *pixel != paper {
                (left, top) = (left.min(x), top.min(y));
                (right, bottom) = (right.max(x), bottom.max(y));
            }
        }
    }
    assert!(left < right && top < bottom, "no text found");
    let mut shape = redaction(mode, 10);
    shape.bounds.x = left as i32;
    shape.bounds.y = top as i32;
    shape.bounds.width = (right - left + 1) as i32;
    shape.bounds.height = (bottom - top + 1) as i32;
    shape
}

fn paired_frames() -> Vec<Value> {
    vec![
        json!({}),
        json!({ "flipH": true, "angle": 90 }),
        json!({ "angle": 7 }),
        json!({ "size": { "width": 900, "height": 430 } }),
    ]
}

/// Every mode, framing and format for one pair; returns how many were compared.
fn compare_pair(name: &str, scale: f32, a: &[u8], b: &[u8]) -> usize {
    let mut cases = 0;
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
    std::fs::create_dir_all(&base).unwrap();
    let root = tempfile::tempdir_in(base).unwrap();
    let projects = crate::projects::Projects::under(root.path());
    for frame in paired_frames() {
        // They do differ until they are redacted.
        let bare = |picture| export(picture, &[], &frame, OutputFormat::Png);
        assert!(bare(a) != bare(b), "{name} {frame}");
        for mode in MODES {
            let shapes = [tight(a, b, scale, mode)];
            for format in FORMATS {
                let case = format!("{name} {format:?} {mode} {frame}");
                let exported = export(a, &shapes, &frame, format);
                assert!(exported == export(b, &shapes, &frame, format), "{case}");
                no_metadata(&exported, format, &case);
                cases += 1;
            }
            // A project keeps this picture and never the original.
            let preview = |picture: &[u8]| {
                let scene = owl_core::scene::Scene {
                    frame: serde_json::from_value(frame.clone()).unwrap(),
                    ..Default::default()
                };
                let project = projects
                    .build("0123", picture, scene, None, &shapes)
                    .unwrap();
                project.preview_png().unwrap()
            };
            assert!(preview(a) == preview(b), "{name} .owl {mode} {frame}");
            cases += 1;
        }
    }
    cases
}

#[test]
fn paired_pictures_export_the_same_bytes_and_project_preview() {
    // One thread a pair: a debug build takes minutes to do them in turn.
    let cases: usize = std::thread::scope(|threads| {
        let running: Vec<_> = PAIRS
            .iter()
            .map(|(name, scale, a, b)| threads.spawn(|| compare_pair(name, *scale, a, b)))
            .collect();
        running.into_iter().map(|pair| pair.join().unwrap()).sum()
    });
    println!(
        "paired pictures: {} pairs, {cases} cases, identical",
        PAIRS.len()
    );
}

#[test]
fn a_tightly_redacted_picture_gives_no_secret_back() {
    let words = ["4417", "8265", "harbor", "tulip"];
    let mut readable = Vec::new();
    for (name, scale, a, b) in PAIRS {
        let frame = json!({});
        let found = |shapes: &[VectorShape]| {
            let file = export(a, shapes, &frame, OutputFormat::Png);
            read(&put_back(a, &file, &frame, OutputFormat::Png))
        };
        // OCR cannot read every one of these even before redaction; those prove
        // nothing here and rest on the identical bytes above.
        let before = found(&[]);
        if !words.iter().any(|word| before.contains(word)) {
            continue;
        }
        readable.push(*name);
        for mode in MODES {
            let after = found(&[tight(a, b, *scale, mode)]);
            for word in words {
                assert!(!after.contains(word), "{name} {mode}: {after}");
            }
        }
    }
    println!("OCR read before redaction, and not after: {readable:?}");
    assert!(readable.len() >= 5, "OCR read only {readable:?}");
}

/// A redaction one pixel wide, against an edge of the picture or running off
/// it, still covers what is under it however the export is framed.
#[test]
fn a_redaction_at_the_edge_or_a_pixel_wide_covers_it() {
    let picture = |secret: u8| {
        let mut rgba = [255, 255, 255, 255].repeat(40 * 30);
        // The left column, the bottom row and one column inside.
        for (x, y) in (0..30)
            .flat_map(|y| [(0, y), (17, y)])
            .chain((0..40).map(|x| (x, 29)))
        {
            rgba[(y * 40 + x) * 4] = secret;
        }
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        encode_still(&RawImage::new(40, 30, rgba).unwrap(), &options)
            .unwrap()
            .bytes
    };
    let (a, b) = (picture(10), picture(200));
    let covers: Vec<VectorShape> = [(0, -5, 1, 40), (17, 0, 1, 30), (-5, 29, 60, 1)]
        .into_iter()
        .map(|(x, y, width, height)| {
            let mut shape = redaction("pixelate", 10);
            shape.bounds.x = x;
            shape.bounds.y = y;
            shape.bounds.width = width;
            shape.bounds.height = height;
            shape
        })
        .collect();
    let frames = [
        json!({}),
        json!({ "flipH": true, "flipV": true }),
        json!({ "angle": 90 }),
        json!({ "angle": 33 }),
        json!({ "crop": { "x": 0, "y": 10, "width": 20, "height": 20 } }),
        json!({ "size": { "width": 13, "height": 11 } }),
        json!({ "size": { "width": 160, "height": 120 } }),
    ];
    for frame in frames {
        for format in FORMATS {
            assert!(
                export(&a, &[], &frame, format) != export(&b, &[], &frame, format),
                "{format:?} {frame}"
            );
            assert!(
                export(&a, &covers, &frame, format) == export(&b, &covers, &frame, format),
                "{format:?} {frame}"
            );
        }
    }
}

/// No text, EXIF or XMP travels with an export.
fn no_metadata(file: &[u8], format: OutputFormat, case: &str) {
    let blocks: Vec<&[u8]> = match format {
        OutputFormat::Png => {
            let mut at = 8;
            let mut names = Vec::new();
            while at + 8 <= file.len() {
                let length = u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
                names.push(&file[at + 4..at + 8]);
                at += 12 + length as usize;
            }
            names
        }
        OutputFormat::Webp => {
            let mut at = 12;
            let mut names = Vec::new();
            while at + 8 <= file.len() {
                let length = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap());
                names.push(&file[at..at + 4]);
                at += 8 + length as usize + (length as usize & 1);
            }
            names
        }
        OutputFormat::Jpeg => {
            // Segments up to the start of the picture data.
            let mut at = 2;
            let mut names = Vec::new();
            while at + 4 <= file.len() && file[at] == 0xFF && file[at + 1] != 0xDA {
                names.push(&file[at + 1..at + 2]);
                at += 2 + usize::from(u16::from_be_bytes(file[at + 2..at + 4].try_into().unwrap()));
            }
            names
        }
    };
    assert!(!blocks.is_empty(), "{case}");
    for block in blocks {
        let metadata = match format {
            OutputFormat::Png => matches!(block, b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf" | b"tIME"),
            OutputFormat::Webp => matches!(block, b"EXIF" | b"XMP "),
            // APP1 is EXIF and XMP, APP13 is IPTC, FE is a comment.
            OutputFormat::Jpeg => matches!(block, [0xE1] | [0xED] | [0xFE]),
        };
        assert!(!metadata, "{case}: {block:?}");
    }
}
