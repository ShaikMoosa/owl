//! QAH-03 pure clipboard representations: PNG + CF_DIBV5 + CF_HDROP list.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardPayload {
    pub png: Vec<u8>,
    pub dib_v5: Vec<u8>,
    pub path_utf16: Vec<u16>,
}
impl ClipboardPayload {
    pub fn build(
        width: u32,
        height: u32,
        rgba: &[u8],
        png: Vec<u8>,
        path: &str,
    ) -> Result<Self, &'static str> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|p| p.checked_mul(4))
            .ok_or("image dimensions overflow")?;
        if width == 0 || height == 0 || rgba.len() != expected {
            return Err("RGBA buffer length does not match dimensions");
        }
        // BITMAPV5HEADER (124 bytes), 32-bit BGRA top-down, BI_BITFIELDS.
        let mut dib = Vec::with_capacity(124 + rgba.len());
        dib.extend_from_slice(&124u32.to_le_bytes());
        dib.extend_from_slice(&(width as i32).to_le_bytes());
        dib.extend_from_slice(&(-(height as i32)).to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
        dib.extend_from_slice(&((rgba.len()) as u32).to_le_bytes());
        for _ in 0..4 {
            dib.extend_from_slice(&0i32.to_le_bytes());
        } // resolution + clr used/important
        dib.extend_from_slice(&0x00ff0000u32.to_le_bytes());
        dib.extend_from_slice(&0x0000ff00u32.to_le_bytes());
        dib.extend_from_slice(&0x000000ffu32.to_le_bytes());
        dib.extend_from_slice(&0xff000000u32.to_le_bytes());
        dib.extend_from_slice(b"BGRs"); // LCS_sRGB
        dib.extend_from_slice(&[0u8; 64]);
        for pixel in rgba.as_chunks::<4>().0 {
            dib.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
        let mut path_utf16: Vec<u16> = path.encode_utf16().collect();
        if path_utf16.contains(&0) {
            return Err("path contains NUL");
        }
        path_utf16.push(0);
        path_utf16.push(0);
        Ok(Self {
            png,
            dib_v5: dib,
            path_utf16,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dib_header_alpha_and_bgra_order_are_correct() {
        let p = ClipboardPayload::build(
            2,
            1,
            &[255, 0, 0, 128, 10, 20, 30, 255],
            b"png".to_vec(),
            r"C:\Pictures\shot.png",
        )
        .unwrap();
        assert_eq!(&p.dib_v5[0..4], &124u32.to_le_bytes());
        assert_eq!(&p.dib_v5[4..8], &2i32.to_le_bytes());
        assert_eq!(&p.dib_v5[8..12], &(-1i32).to_le_bytes());
        assert_eq!(u32::from_le_bytes(p.dib_v5[16..20].try_into().unwrap()), 3);
        assert_eq!(&p.dib_v5[124..128], &[0, 0, 255, 128]);
        assert_eq!(p.png, b"png");
        assert_eq!(p.path_utf16.last(), Some(&0));
        assert_eq!(p.path_utf16[p.path_utf16.len() - 2], 0);
    }
    #[test]
    fn invalid_buffer_or_nul_path_rejected() {
        assert!(ClipboardPayload::build(1, 1, &[0; 3], vec![], "x").is_err());
        assert!(ClipboardPayload::build(1, 1, &[0; 4], vec![], "bad\0path").is_err());
    }
}
