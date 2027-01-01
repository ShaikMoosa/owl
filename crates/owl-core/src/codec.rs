//! Deterministic still-image encoding and derivative thumbnails.

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CodecError {
    #[error("image dimensions are invalid or overflow")]
    InvalidDimensions,
    #[error("RGBA buffer length {actual} does not match dimensions (expected {expected})")]
    PixelLength { expected: usize, actual: usize },
    #[error("image exceeds pixel budget of {limit} pixels")]
    PixelLimit { limit: u64 },
    #[error("JPEG cannot represent transparency; use PNG or WebP")]
    TransparentJpeg,
    #[error("image codec error: {0}")]
    Image(#[from] image::ImageError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl RawImage {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, CodecError> {
        validate_layout(width, height, rgba.len())?;
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
    pub fn rgba_mut(&mut self) -> &mut [u8] {
        &mut self.rgba
    }
    pub fn into_rgba(self) -> Vec<u8> {
        self.rgba
    }
}

fn validate_layout(width: u32, height: u32, actual: usize) -> Result<(), CodecError> {
    if width == 0 || height == 0 {
        return Err(CodecError::InvalidDimensions);
    }
    let pixels = width
        .checked_mul(height)
        .ok_or(CodecError::InvalidDimensions)?;
    let expected = usize::try_from(pixels.checked_mul(4).ok_or(CodecError::InvalidDimensions)?)
        .map_err(|_| CodecError::InvalidDimensions)?;
    if actual != expected {
        return Err(CodecError::PixelLength { expected, actual });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    Png,
    Jpeg,
    Webp,
}

impl OutputFormat {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }

    fn image_format(self) -> ImageFormat {
        match self {
            Self::Png => ImageFormat::Png,
            Self::Jpeg => ImageFormat::Jpeg,
            Self::Webp => ImageFormat::WebP,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodeOptions {
    pub format: OutputFormat,
    pub jpeg_quality: Option<u8>,
    pub max_thumbnail_edge: u32,
    pub max_pixels: u64,
}

impl EncodeOptions {
    pub fn new(format: OutputFormat) -> Self {
        Self {
            format,
            jpeg_quality: Some(90),
            max_thumbnail_edge: 512,
            max_pixels: 100_000_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedStill {
    pub bytes: Vec<u8>,
    pub thumbnail: Option<Vec<u8>>,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub raw_hash: String,
    pub raw_len: u64,
    pub derivative_hash: String,
    pub thumbnail_hash: Option<String>,
    pub srgb: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedStill {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub has_alpha: bool,
}

pub fn encode_still(raw: &RawImage, options: &EncodeOptions) -> Result<EncodedStill, CodecError> {
    validate_layout(raw.width, raw.height, raw.rgba.len())?;
    let pixels = u64::from(raw.width) * u64::from(raw.height);
    if pixels > options.max_pixels {
        return Err(CodecError::PixelLimit {
            limit: options.max_pixels,
        });
    }
    if raw.width.checked_mul(raw.height).is_none() {
        return Err(CodecError::InvalidDimensions);
    }
    let image = RgbaImage::from_raw(raw.width, raw.height, raw.rgba.clone())
        .ok_or(CodecError::InvalidDimensions)?;
    let has_alpha = raw
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[3] < 255);
    if options.format == OutputFormat::Jpeg && has_alpha {
        return Err(CodecError::TransparentJpeg);
    }
    let bytes = encode_rgba(&image, options)?;
    let (thumbnail, thumbnail_hash) = if options.max_thumbnail_edge > 0 {
        let edge = options.max_thumbnail_edge;
        let thumb = if raw.width > edge || raw.height > edge {
            DynamicImage::ImageRgba8(image.clone())
                .thumbnail(edge, edge)
                .to_rgba8()
        } else {
            image.clone()
        };
        let bytes = encode_rgba(&thumb, options)?;
        let hash = blake3::hash(&bytes).to_hex().to_string();
        (Some(bytes), Some(hash))
    } else {
        (None, None)
    };
    Ok(EncodedStill {
        thumbnail,
        mime: options.format.mime(),
        width: raw.width,
        height: raw.height,
        raw_hash: blake3::hash(&raw.rgba).to_hex().to_string(),
        raw_len: raw.rgba.len() as u64,
        derivative_hash: blake3::hash(&bytes).to_hex().to_string(),
        thumbnail_hash,
        srgb: true,
        bytes,
    })
}
/// Encode only the bounded thumbnail derivative. Unlike `encode_still`, this
/// does not encode or hash the full-resolution primary image first.
pub fn encode_thumbnail(
    raw: &RawImage,
    options: &EncodeOptions,
) -> Result<Option<Vec<u8>>, CodecError> {
    validate_layout(raw.width, raw.height, raw.rgba.len())?;
    if u64::from(raw.width) * u64::from(raw.height) > options.max_pixels {
        return Err(CodecError::PixelLimit {
            limit: options.max_pixels,
        });
    }
    if options.max_thumbnail_edge == 0 {
        return Ok(None);
    }
    if options.format == OutputFormat::Jpeg
        && raw
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] < 255)
    {
        return Err(CodecError::TransparentJpeg);
    }
    let image = RgbaImage::from_raw(raw.width, raw.height, raw.rgba.clone())
        .ok_or(CodecError::InvalidDimensions)?;
    let edge = options.max_thumbnail_edge;
    let thumb = if raw.width > edge || raw.height > edge {
        DynamicImage::ImageRgba8(image)
            .thumbnail(edge, edge)
            .to_rgba8()
    } else {
        image
    };
    encode_rgba(&thumb, options).map(Some)
}

fn encode_rgba(image: &RgbaImage, options: &EncodeOptions) -> Result<Vec<u8>, CodecError> {
    let mut bytes = Vec::new();
    match options.format {
        OutputFormat::Png | OutputFormat::Webp => {
            DynamicImage::ImageRgba8(image.clone()).write_to(
                &mut std::io::Cursor::new(&mut bytes),
                options.format.image_format(),
            )?;
        }
        OutputFormat::Jpeg => {
            let rgb = DynamicImage::ImageRgba8(image.clone()).to_rgb8();
            let quality = options.jpeg_quality.unwrap_or(90).clamp(1, 100);
            JpegEncoder::new_with_quality(&mut bytes, quality)
                .encode_image(&DynamicImage::ImageRgb8(rgb))?;
        }
    }
    Ok(bytes)
}

/// Read dimensions without allocating the decoded pixel buffer.
pub fn peek_dimensions(bytes: &[u8], format: OutputFormat) -> Result<(u32, u32), CodecError> {
    ImageReader::with_format(std::io::Cursor::new(bytes), format.image_format())
        .into_dimensions()
        .map_err(CodecError::from)
}

pub fn decode_still(
    bytes: &[u8],
    format: OutputFormat,
    max_pixels: u64,
) -> Result<DecodedStill, CodecError> {
    let (width, height) = peek_dimensions(bytes, format)?;
    if u64::from(width) * u64::from(height) > max_pixels {
        return Err(CodecError::PixelLimit { limit: max_pixels });
    }
    let mut decoder = ImageReader::with_format(std::io::Cursor::new(bytes), format.image_format())
        .into_decoder()?;
    // A camera may store a photo sideways and say how to turn it. A note that
    // cannot be read leaves the pixels as stored.
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder)?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    let (width, height) = (image.width(), image.height());
    let rgba = image.to_rgba8().into_raw();
    let has_alpha = rgba.as_chunks::<4>().0.iter().any(|pixel| pixel[3] < 255);
    Ok(DecodedStill {
        width,
        height,
        rgba,
        has_alpha,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_marked_as_turned_is_decoded_upright() {
        // Stored 16 wide with red on the left; marked "turn a quarter clockwise".
        let stored: Vec<u8> = (0..8 * 16)
            .flat_map(|i| {
                if i % 16 < 8 {
                    [220, 20, 20, 255]
                } else {
                    [20, 20, 220, 255]
                }
            })
            .collect();
        let raw = RawImage::new(16, 8, stored).unwrap();
        let jpeg = encode_still(&raw, &EncodeOptions::new(OutputFormat::Jpeg))
            .unwrap()
            .bytes;
        // An Exif block holding only the orientation tag (6), put after the file's start.
        let tiff = [
            b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0,
            0,
        ];
        let mut marked = jpeg[..2].to_vec();
        marked.extend([0xFF, 0xE1, 0, (2 + 6 + tiff.len()) as u8]);
        marked.extend(b"Exif\0\0");
        marked.extend(tiff);
        marked.extend(&jpeg[2..]);

        let still = decode_still(&marked, OutputFormat::Jpeg, 1_000).unwrap();

        assert_eq!((still.width, still.height), (8, 16));
        let red_at = |x: usize, y: usize| still.rgba[(y * 8 + x) * 4] > 150;
        assert!(red_at(4, 3), "the left side is now on top");
        assert!(!red_at(4, 12));
    }

    fn sample(alpha: u8) -> RawImage {
        let pixels = vec![
            255, 0, 0, alpha, 0, 255, 0, alpha, 0, 0, 255, alpha, 255, 255, 0, alpha, 0, 255, 255,
            alpha, 255, 0, 255, alpha,
        ];
        RawImage::new(3, 2, pixels).unwrap()
    }

    #[test]
    fn validates_raw_dimensions_and_length() {
        assert!(matches!(
            RawImage::new(0, 1, vec![]),
            Err(CodecError::InvalidDimensions)
        ));
        assert!(matches!(
            RawImage::new(2, 2, vec![0; 3]),
            Err(CodecError::PixelLength { .. })
        ));
        assert!(matches!(
            RawImage::new(u32::MAX, 2, vec![]),
            Err(CodecError::InvalidDimensions)
        ));
    }

    #[test]
    fn png_roundtrip_preserves_alpha_hash_and_dimensions() {
        let raw = sample(128);
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        let encoded = encode_still(&raw, &options).unwrap();
        assert_eq!(encoded.mime, "image/png");
        assert_eq!((encoded.width, encoded.height), (3, 2));
        assert!(encoded.srgb);
        assert_eq!(encoded.raw_hash.len(), 64);
        assert_eq!(encoded.derivative_hash.len(), 64);
        assert_ne!(encoded.raw_hash, encoded.derivative_hash);
        assert_eq!(encoded.thumbnail, None);
        let decoded = decode_still(&encoded.bytes, OutputFormat::Png, 100).unwrap();
        assert_eq!((decoded.width, decoded.height), (3, 2));
        assert_eq!(decoded.rgba, raw.rgba);
        assert!(decoded.has_alpha);
    }

    #[test]
    fn jpeg_rejects_transparency_and_encodes_opaque_pixels() {
        let mut options = EncodeOptions::new(OutputFormat::Jpeg);
        options.max_thumbnail_edge = 0;
        assert!(matches!(
            encode_still(&sample(128), &options),
            Err(CodecError::TransparentJpeg)
        ));
        let encoded = encode_still(&sample(255), &options).unwrap();
        assert_eq!(encoded.mime, "image/jpeg");
        let decoded = decode_still(&encoded.bytes, OutputFormat::Jpeg, 100).unwrap();
        assert_eq!((decoded.width, decoded.height), (3, 2));
        assert!(!decoded.rgba.is_empty());
    }

    #[test]
    fn webp_roundtrip_keeps_dimensions_and_alpha() {
        let mut options = EncodeOptions::new(OutputFormat::Webp);
        options.max_thumbnail_edge = 0;
        let encoded = encode_still(&sample(64), &options).unwrap();
        assert_eq!(encoded.mime, "image/webp");
        let decoded = decode_still(&encoded.bytes, OutputFormat::Webp, 100).unwrap();
        assert_eq!((decoded.width, decoded.height), (3, 2));
        assert_eq!(decoded.rgba, sample(64).rgba);
    }

    #[test]
    fn same_input_and_options_are_byte_deterministic() {
        for format in [OutputFormat::Png, OutputFormat::Jpeg, OutputFormat::Webp] {
            let options = EncodeOptions::new(format);
            let a = encode_still(&sample(255), &options).unwrap();
            let b = encode_still(&sample(255), &options).unwrap();
            assert_eq!(a.bytes, b.bytes, "format={format:?}");
            assert_eq!(a.thumbnail, b.thumbnail, "format={format:?}");
            assert_eq!(a.derivative_hash, b.derivative_hash);
        }
    }

    #[test]
    fn thumbnail_is_bounded_separate_and_never_upscales() {
        let raw = RawImage::new(800, 400, vec![200; 800 * 400 * 4]).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 100;
        let encoded = encode_still(&raw, &options).unwrap();
        let thumbnail = encode_still(
            &raw,
            &EncodeOptions {
                max_thumbnail_edge: 0,
                ..options.clone()
            },
        )
        .unwrap()
        .bytes;
        assert_eq!(encoded.bytes, thumbnail);
        let thumb_bytes = encoded.thumbnail.unwrap();
        assert_ne!(thumb_bytes, encoded.bytes);
        let thumb = decode_still(&thumb_bytes, OutputFormat::Png, 10_000).unwrap();
        assert_eq!((thumb.width, thumb.height), (100, 50));
        assert!(encoded.thumbnail_hash.is_some());
        let tiny = RawImage::new(10, 10, vec![255; 10 * 10 * 4]).unwrap();
        let result = encode_still(
            &tiny,
            &EncodeOptions {
                max_thumbnail_edge: 100,
                ..options
            },
        )
        .unwrap();
        assert_eq!(
            decode_still(&result.thumbnail.unwrap(), OutputFormat::Png, 100)
                .unwrap()
                .width,
            10
        );
    }

    #[test]
    fn corrupt_input_and_pixel_limits_fail_gracefully() {
        assert!(decode_still(b"not an image", OutputFormat::Png, 100).is_err());
        let raw = sample(255);
        let options = EncodeOptions {
            max_pixels: 5,
            ..EncodeOptions::new(OutputFormat::Png)
        };
        assert!(matches!(
            encode_still(&raw, &options),
            Err(CodecError::PixelLimit { .. })
        ));
        let png = encode_still(&raw, &EncodeOptions::new(OutputFormat::Png)).unwrap();
        assert!(matches!(
            decode_still(&png.bytes, OutputFormat::Png, 5),
            Err(CodecError::PixelLimit { .. })
        ));
        assert!(decode_still(&png.bytes, OutputFormat::Png, 6).is_ok());
    }

    #[test]
    fn encode_revalidates_layout_for_internal_struct_literals() {
        let overlong = RawImage {
            width: 2,
            height: 2,
            rgba: vec![0; 17],
        };
        assert!(matches!(
            encode_still(&overlong, &EncodeOptions::new(OutputFormat::Png)),
            Err(CodecError::PixelLength { .. })
        ));
        let zero = RawImage {
            width: 0,
            height: 2,
            rgba: vec![],
        };
        assert!(matches!(
            encode_still(&zero, &EncodeOptions::new(OutputFormat::Png)),
            Err(CodecError::InvalidDimensions)
        ));
    }
}
