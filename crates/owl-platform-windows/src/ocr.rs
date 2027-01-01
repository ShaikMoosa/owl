//! Text recognition with the engine built into Windows (SMO-376). It runs on
//! this computer, reads the languages Windows has installed, and gives no
//! confidence score.
use owl_core::codec::RawImage;
use owl_core::ocr::{EngineText, OcrError, TextRecognizer};

pub struct WindowsOcr;

impl WindowsOcr {
    /// The language tags that can be read on this computer.
    pub fn installed_languages() -> Vec<String> {
        #[cfg(windows)]
        return imp::languages();
        #[cfg(not(windows))]
        Vec::new()
    }
}

#[cfg(windows)]
mod imp {
    use super::{EngineText, OcrError, RawImage};
    use owl_core::ocr::{TextBox, Word};
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::core::HSTRING;

    fn failed(error: windows::core::Error) -> OcrError {
        OcrError::Engine(error.to_string())
    }

    pub fn max_side() -> u32 {
        OcrEngine::MaxImageDimension().unwrap_or(2600)
    }

    /// The language tags Windows can read here.
    pub fn languages() -> Vec<String> {
        OcrEngine::AvailableRecognizerLanguages()
            .map(|languages| {
                languages
                    .into_iter()
                    .filter_map(|language| language.LanguageTag().ok())
                    .map(|tag| tag.to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// [`languages`] as an error message says them.
    fn installed() -> String {
        let tags = languages();
        if tags.is_empty() {
            "none".into()
        } else {
            tags.join(", ")
        }
    }

    fn engine(language: Option<&str>) -> Result<OcrEngine, OcrError> {
        let engine = match language {
            Some(tag) => Language::CreateLanguage(&HSTRING::from(tag))
                .and_then(|language| OcrEngine::TryCreateFromLanguage(&language)),
            None => OcrEngine::TryCreateFromUserProfileLanguages(),
        };
        // Windows reports a missing language as "no engine", not as a reason.
        engine.map_err(|_| OcrError::LanguageUnavailable {
            requested: language.unwrap_or("your Windows languages").into(),
            installed: installed(),
        })
    }

    pub fn recognize(image: &RawImage, language: Option<&str>) -> Result<EngineText, OcrError> {
        let engine = engine(language)?;
        let writer = DataWriter::new().map_err(failed)?;
        writer.WriteBytes(image.rgba()).map_err(failed)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &writer.DetachBuffer().map_err(failed)?,
            BitmapPixelFormat::Rgba8,
            image.width() as i32,
            image.height() as i32,
        )
        .map_err(failed)?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(failed)?
            .join()
            .map_err(failed)?;
        let mut lines = Vec::new();
        for line in result.Lines().map_err(failed)? {
            let mut words = Vec::new();
            for word in line.Words().map_err(failed)? {
                let rect = word.BoundingRect().map_err(failed)?;
                let pixel = |value: f32| value.max(0.0).round() as u32;
                words.push(Word {
                    text: word.Text().map_err(failed)?.to_string(),
                    bounds: TextBox {
                        x: pixel(rect.X),
                        y: pixel(rect.Y),
                        width: pixel(rect.Width),
                        height: pixel(rect.Height),
                    },
                });
            }
            lines.push(words);
        }
        let language = engine
            .RecognizerLanguage()
            .and_then(|language| language.LanguageTag())
            .map_err(failed)?
            .to_string();
        Ok(EngineText { lines, language })
    }
}

#[cfg(windows)]
impl TextRecognizer for WindowsOcr {
    fn max_side(&self) -> u32 {
        imp::max_side()
    }

    fn recognize(&self, image: &RawImage, language: Option<&str>) -> Result<EngineText, OcrError> {
        imp::recognize(image, language)
    }
}

#[cfg(not(windows))]
impl TextRecognizer for WindowsOcr {
    fn max_side(&self) -> u32 {
        2600
    }

    fn recognize(
        &self,
        _image: &RawImage,
        _language: Option<&str>,
    ) -> Result<EngineText, OcrError> {
        Err(OcrError::Engine(
            "text recognition is only available on Windows".into(),
        ))
    }
}
