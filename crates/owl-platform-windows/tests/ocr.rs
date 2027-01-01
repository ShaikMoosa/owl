//! Text recognition with the engine Windows ships, on the synthetic pictures in
//! `fixtures/ocr`. Needs a Windows OCR language (English).
//!
//! `cargo test -p owl-platform-windows --test ocr -- --nocapture` prints the
//! accuracy and time recorded in `docs/ocr-benchmark.md`.
#![cfg(windows)]

use owl_core::codec::{OutputFormat, RawImage, decode_still};
use owl_core::ocr::{OcrError, Recognition, assemble, find_links, read_text};
use owl_platform_windows::WindowsOcr;
use std::time::Instant;

fn fixture(name: &str) -> (RawImage, String) {
    let folder = format!("{}/tests/fixtures/ocr", env!("CARGO_MANIFEST_DIR"));
    let png = std::fs::read(format!("{folder}/{name}.png")).unwrap();
    let still = decode_still(&png, OutputFormat::Png, 10_000_000).unwrap();
    let image = RawImage::new(still.width, still.height, still.rgba).unwrap();
    let text = std::fs::read_to_string(format!("{folder}/{name}.txt")).unwrap();
    (image, text)
}

fn read(image: &RawImage) -> Recognition {
    read_text(&WindowsOcr, image, &["auto".to_string()]).unwrap()
}

/// How much of `wanted` was read, by character edits, ignoring spacing.
fn accuracy(found: &str, wanted: &str) -> f64 {
    let letters = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<Vec<_>>()
    };
    let (found, wanted) = (letters(found), letters(wanted));
    let mut row: Vec<usize> = (0..=found.len()).collect();
    for (i, expected) in wanted.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, actual) in found.iter().enumerate() {
            let replace = diagonal + usize::from(actual != expected);
            diagonal = row[j + 1];
            row[j + 1] = replace.min(row[j] + 1).min(row[j + 1] + 1);
        }
    }
    1.0 - row[found.len()] as f64 / wanted.len() as f64
}

#[test]
fn the_fixtures_are_read_well_enough() {
    let floors = [
        ("small-ui", 0.95),
        ("paragraph", 0.97),
        ("dark-code", 0.75),
        ("links", 0.90),
    ];
    for (name, floor) in floors {
        let (image, wanted) = fixture(name);
        let started = Instant::now();
        let found = read(&image);
        let took = started.elapsed();
        let text = assemble(&found.lines, true, &found.language);
        let score = accuracy(&text, &wanted);
        println!(
            "{name}: {}x{} {:.1}% in {} ms with {}\n{text}\n",
            image.width(),
            image.height(),
            score * 100.0,
            took.as_millis(),
            found.language
        );
        assert!(
            score >= floor,
            "{name}: {score:.3} is below {floor}: {text}"
        );
    }
}

#[test]
fn boxes_are_where_the_lines_are_drawn() {
    let (image, _) = fixture("paragraph");
    let lines = read(&image).lines;
    assert_eq!(lines.len(), 3);
    // Drawn 24 px high, 43 px apart, starting at (24, 24).
    for (line, top) in lines.iter().zip([24, 67, 110]) {
        let bounds = line.bounds;
        assert!(bounds.x.abs_diff(28) <= 8, "{bounds:?}");
        assert!(bounds.y.abs_diff(top + 6) <= 8, "{bounds:?}");
        assert!(bounds.height.abs_diff(22) <= 8, "{bounds:?}");
        assert!(bounds.x + bounds.width <= image.width());
    }
}

#[test]
fn links_in_a_picture_are_found() {
    let (image, _) = fixture("links");
    let found = read(&image);
    let text = assemble(&found.lines, true, &found.language);
    assert!(!find_links(&text).is_empty(), "{text}");
}

#[test]
fn a_very_large_picture_is_shrunk_and_read() {
    let image = RawImage::new(6000, 4000, vec![255; 6000 * 4000 * 4]).unwrap();
    assert!(read(&image).lines.is_empty());
}

#[test]
#[ignore = "needs the Japanese OCR language, which CI installs"]
fn japanese_is_read_when_windows_has_it() {
    let (image, wanted) = fixture("japanese");
    let found = read_text(&WindowsOcr, &image, &["ja".to_string()]).unwrap();
    let text = assemble(&found.lines, true, &found.language);
    let score = accuracy(&text, &wanted);
    println!(
        "japanese: {:.1}% with {}\n{text}",
        score * 100.0,
        found.language
    );
    assert!(score >= 0.8, "{score:.3}: {text}");
}

#[test]
fn a_language_windows_lacks_is_named() {
    let (image, _) = fixture("small-ui");
    let error = read_text(&WindowsOcr, &image, &["zu-ZA".to_string()]).unwrap_err();
    assert!(
        matches!(&error, OcrError::LanguageUnavailable { requested, installed }
            if requested == "zu-ZA" && installed.contains("en-")),
        "{error}"
    );
}

#[test]
fn the_languages_windows_can_read_are_listed() {
    let languages = WindowsOcr::installed_languages();
    assert!(
        languages.iter().any(|tag| tag.starts_with("en-")),
        "{languages:?}"
    );
}
