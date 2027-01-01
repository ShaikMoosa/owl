//! Reading text out of an image (SMO-376).
//!
//! The engine sits behind [`TextRecognizer`]; everything else is here, so it
//! behaves the same whichever engine reads the pixels. Nothing is sent or kept.

use crate::codec::RawImage;
use crate::image_transform::{TransformOp, apply_transform};
use serde::Serialize;
use thiserror::Error;

/// A box in the pixels of the image that was read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct TextBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    pub bounds: TextBox,
}

/// What an engine found, line by line, in the pixels it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineText {
    pub lines: Vec<Vec<Word>>,
    /// The language tag it read with.
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextLine {
    pub text: String,
    pub bounds: TextBox,
    /// How sure the engine is, if it says. Windows does not.
    pub confidence: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Recognition {
    pub lines: Vec<TextLine>,
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OcrError {
    #[error(
        "Windows cannot read text in {requested}. Installed: {installed}. Add a language in \
         Windows Settings, Time & language."
    )]
    LanguageUnavailable {
        requested: String,
        installed: String,
    },
    #[error("text could not be read: {0}")]
    Engine(String),
}

pub trait TextRecognizer {
    /// The longest side, in pixels, the engine accepts.
    fn max_side(&self) -> u32;

    /// Read `image` in `language`, or in the user's own languages for `None`.
    fn recognize(&self, image: &RawImage, language: Option<&str>) -> Result<EngineText, OcrError>;
}

/// Pictures up to this many pixels are doubled first: small text reads poorly.
const ENLARGE_BELOW: u64 = 1_500_000;

/// Read the text of `image`. `languages` is tried in order; `auto` means the
/// user's own Windows languages.
pub fn read_text(
    engine: &dyn TextRecognizer,
    image: &RawImage,
    languages: &[String],
) -> Result<Recognition, OcrError> {
    let (prepared, scale_x, scale_y) = prepare(image, engine.max_side())?;
    let wanted: Vec<Option<&str>> = if languages.is_empty() {
        vec![None]
    } else {
        languages
            .iter()
            .map(|tag| Some(tag.as_str()).filter(|tag| *tag != "auto"))
            .collect()
    };
    let mut unavailable = None;
    for language in wanted {
        match engine.recognize(&prepared, language) {
            Ok(text) => return Ok(map_back(text, image, scale_x, scale_y)),
            Err(OcrError::LanguageUnavailable { installed, .. }) => unavailable = Some(installed),
            Err(error) => return Err(error),
        }
    }
    Err(OcrError::LanguageUnavailable {
        requested: languages.join(", "),
        installed: unavailable.unwrap_or_default(),
    })
}

/// The picture to hand the engine: on white paper, within its size limit, and
/// enlarged if it is small. Also how much each side was scaled.
fn prepare(image: &RawImage, max_side: u32) -> Result<(RawImage, f64, f64), OcrError> {
    let engine_error = |error: &dyn std::fmt::Display| OcrError::Engine(error.to_string());
    let mut paper = image.clone();
    for pixel in paper.rgba_mut().as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * alpha + 255 * (255 - alpha)) / 255) as u8;
        }
        pixel[3] = 255;
    }
    let (width, height) = (image.width(), image.height());
    let long = width.max(height);
    let pixels = u64::from(width) * u64::from(height);
    let factor = if long > max_side {
        f64::from(max_side) / f64::from(long)
    } else if pixels <= ENLARGE_BELOW && long.saturating_mul(2) <= max_side {
        2.0
    } else {
        return Ok((paper, 1.0, 1.0));
    };
    let scaled = |side: u32| ((f64::from(side) * factor).round() as u32).max(1);
    let (to_width, to_height) = (scaled(width), scaled(height));
    let resized = apply_transform(
        &paper,
        TransformOp::Resize {
            width: to_width as i32,
            height: to_height as i32,
            lock_aspect: false,
        },
    )
    .map_err(|error| engine_error(&error))?;
    Ok((
        resized,
        f64::from(to_width) / f64::from(width),
        f64::from(to_height) / f64::from(height),
    ))
}

fn map_back(text: EngineText, image: &RawImage, scale_x: f64, scale_y: f64) -> Recognition {
    let along =
        |value: u32, scale: f64, side: u32| ((f64::from(value) / scale).round() as u32).min(side);
    let spaced = !runs_words_together(&text.language);
    let lines = text
        .lines
        .into_iter()
        .filter(|words| !words.is_empty())
        .map(|words| {
            let left = words.iter().map(|w| w.bounds.x).min().unwrap_or(0);
            let top = words.iter().map(|w| w.bounds.y).min().unwrap_or(0);
            let right = words
                .iter()
                .map(|w| w.bounds.x + w.bounds.width)
                .max()
                .unwrap_or(0);
            let bottom = words
                .iter()
                .map(|w| w.bounds.y + w.bounds.height)
                .max()
                .unwrap_or(0);
            let x = along(left, scale_x, image.width());
            let y = along(top, scale_y, image.height());
            let words: Vec<String> = words.into_iter().map(|w| w.text).collect();
            TextLine {
                text: words.join(if spaced { " " } else { "" }),
                bounds: TextBox {
                    x,
                    y,
                    width: along(right, scale_x, image.width()) - x,
                    height: along(bottom, scale_y, image.height()) - y,
                },
                confidence: None,
            }
        })
        .collect();
    Recognition {
        lines,
        language: text.language,
    }
}

/// Japanese and Chinese are written without spaces between words.
fn runs_words_together(language: &str) -> bool {
    language.starts_with("ja") || language.starts_with("zh")
}

/// The lines as one piece of text.
pub fn assemble(lines: &[TextLine], keep_line_breaks: bool, language: &str) -> String {
    let between = match (keep_line_breaks, runs_words_together(language)) {
        (true, _) => "\n",
        (false, false) => " ",
        (false, true) => "",
    };
    lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join(between)
}

/// Web and mail addresses in `text`, once each, in the order they appear.
pub fn find_links(text: &str) -> Vec<String> {
    let mut links: Vec<String> = Vec::new();
    for token in text.split_whitespace() {
        let token = token
            .trim_start_matches(['(', '[', '{', '<', '"', '\''])
            .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '>', '"', '\'']);
        let lower = token.to_ascii_lowercase();
        let has_domain = |rest: &str| {
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            host.split('.').count() > 1 && host.split('.').all(|part| !part.is_empty())
        };
        let web = ["https://", "http://"].iter().any(|scheme| {
            lower
                .strip_prefix(scheme)
                .is_some_and(|rest| !rest.is_empty())
        }) || lower.strip_prefix("www.").is_some_and(has_domain);
        let mail = lower
            .split_once('@')
            .is_some_and(|(name, host)| !name.is_empty() && has_domain(host));
        if (web || mail) && !links.iter().any(|link| link == token) {
            links.push(token.to_string());
        }
    }
    links
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn word(text: &str, x: u32, y: u32, width: u32, height: u32) -> Word {
        Word {
            text: text.into(),
            bounds: TextBox {
                x,
                y,
                width,
                height,
            },
        }
    }

    /// Reads two words wherever they are asked for, and notes what it was given.
    struct FakeEngine {
        installed: Vec<&'static str>,
        lines: Vec<Vec<Word>>,
        seen: RefCell<Vec<(u32, u32, [u8; 4])>>,
    }

    impl FakeEngine {
        fn new(lines: Vec<Vec<Word>>) -> Self {
            Self {
                installed: vec!["en-GB", "ja"],
                lines,
                seen: RefCell::new(Vec::new()),
            }
        }
    }

    impl TextRecognizer for FakeEngine {
        fn max_side(&self) -> u32 {
            100
        }

        fn recognize(
            &self,
            image: &RawImage,
            language: Option<&str>,
        ) -> Result<EngineText, OcrError> {
            let pixel = image.rgba()[..4].try_into().unwrap();
            self.seen
                .borrow_mut()
                .push((image.width(), image.height(), pixel));
            let language = language.unwrap_or("en-GB");
            if !self.installed.contains(&language) {
                return Err(OcrError::LanguageUnavailable {
                    requested: language.into(),
                    installed: self.installed.join(", "),
                });
            }
            Ok(EngineText {
                lines: self.lines.clone(),
                language: language.into(),
            })
        }
    }

    fn picture(width: u32, height: u32) -> RawImage {
        RawImage::new(width, height, vec![0; (width * height * 4) as usize]).unwrap()
    }

    fn languages(list: &[&str]) -> Vec<String> {
        list.iter().map(|tag| tag.to_string()).collect()
    }

    fn auto() -> Vec<String> {
        languages(&["auto"])
    }

    #[test]
    fn lines_come_back_with_a_box_round_their_words() {
        let engine = FakeEngine::new(vec![vec![
            word("Hello", 20, 10, 40, 20),
            word("there", 70, 12, 30, 22),
        ]]);
        let read = read_text(&engine, &picture(200, 100), &auto()).unwrap();
        // 200 wide is past the engine's 100, so it saw a half-size picture and
        // its boxes are doubled on the way back.
        assert_eq!(engine.seen.borrow()[0].0, 100);
        assert_eq!(read.lines[0].text, "Hello there");
        assert_eq!(
            read.lines[0].bounds,
            TextBox {
                x: 40,
                y: 20,
                width: 160,
                height: 48
            }
        );
        assert_eq!(read.lines[0].confidence, None);
        assert_eq!(read.language, "en-GB");
    }

    #[test]
    fn a_small_picture_is_enlarged_and_clear_pixels_become_paper() {
        let engine = FakeEngine::new(vec![vec![word("a", 20, 10, 8, 8)]]);
        let read = read_text(&engine, &picture(40, 20), &auto()).unwrap();
        assert_eq!(engine.seen.borrow()[0], (80, 40, [255; 4]));
        assert_eq!(
            read.lines[0].bounds,
            TextBox {
                x: 10,
                y: 5,
                width: 4,
                height: 4
            }
        );
    }

    #[test]
    fn a_wide_strip_is_not_shrunk_to_nothing() {
        let engine = FakeEngine::new(vec![]);
        read_text(&engine, &picture(400, 1), &auto()).unwrap();
        assert_eq!(engine.seen.borrow()[0].1, 1);
    }

    #[test]
    fn the_first_installed_language_is_used_or_the_reason_is_given() {
        let engine = FakeEngine::new(vec![]);
        let read = read_text(&engine, &picture(10, 10), &languages(&["fr", "ja"])).unwrap();
        assert_eq!(read.language, "ja");
        let error = read_text(&engine, &picture(10, 10), &languages(&["fr", "de"])).unwrap_err();
        assert_eq!(
            error.to_string(),
            "Windows cannot read text in fr, de. Installed: en-GB, ja. Add a language in \
             Windows Settings, Time & language."
        );
    }

    #[test]
    fn words_in_japanese_and_chinese_are_not_spaced_apart() {
        let lines = vec![vec![word("日", 0, 0, 5, 5), word("本", 6, 0, 5, 5)]];
        let engine = FakeEngine::new(lines);
        let read = read_text(&engine, &picture(100, 100), &languages(&["ja"])).unwrap();
        assert_eq!(read.lines[0].text, "日本");
    }

    #[test]
    fn line_breaks_are_kept_or_folded_into_spaces() {
        let line = |text: &str| TextLine {
            text: text.into(),
            bounds: TextBox::default(),
            confidence: None,
        };
        let lines = [line("first line"), line("second")];
        assert_eq!(assemble(&lines, true, "en-GB"), "first line\nsecond");
        assert_eq!(assemble(&lines, false, "en-GB"), "first line second");
        assert_eq!(assemble(&lines, false, "zh-Hans-CN"), "first linesecond");
    }

    #[test]
    fn links_are_picked_out_without_the_punctuation_after_them() {
        let text = "See https://owl.example/a?b=1, or (www.example.org). \
                    Mail help@example.com! v0.1.1 and e.g. are not links. \
                    https://owl.example/a?b=1";
        assert_eq!(
            find_links(text),
            [
                "https://owl.example/a?b=1",
                "www.example.org",
                "help@example.com"
            ]
        );
    }
}
