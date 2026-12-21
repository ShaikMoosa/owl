//! Real Windows display capture through GDI.
use crate::PlatformError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::list_monitors;
    use owl_core::geometry::PointI;
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
        CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HBITMAP, HDC,
        HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    struct GdiResources {
        screen: HDC,
        memory: HDC,
        bitmap: HBITMAP,
        selected: Option<HGDIOBJ>,
    }
    impl GdiResources {
        fn deselect(&mut self) {
            if let Some(previous) = self.selected.take() {
                // SAFETY: restoring the exact object returned by SelectObject on this DC.
                unsafe {
                    SelectObject(self.memory, previous);
                }
            }
        }
    }
    impl Drop for GdiResources {
        fn drop(&mut self) {
            self.deselect();
            // SAFETY: handles are owned by this guard and released once in reverse order.
            unsafe {
                let _ = DeleteObject(self.bitmap.into());
                let _ = DeleteDC(self.memory);
                ReleaseDC(None, self.screen);
            }
        }
    }

    pub(super) fn capture_display(
        display_id: Option<&str>,
    ) -> Result<CapturedImage, PlatformError> {
        // SAFETY: sets per-thread DPI awareness; returned previous context is ignored.
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let monitors = list_monitors()?;
        let monitor = if let Some(id) = display_id {
            monitors
                .iter()
                .find(|monitor| monitor.id == id)
                .ok_or_else(|| PlatformError::DisplayNotFound(id.to_string()))?
        } else {
            let mut cursor = POINT::default();
            // SAFETY: cursor is a valid writable POINT for this call.
            let cursor = if unsafe { GetCursorPos(&mut cursor) }.is_ok() {
                Some(PointI::new(cursor.x, cursor.y))
            } else {
                None
            };
            cursor
                .and_then(|point| {
                    monitors
                        .iter()
                        .find(|monitor| monitor.bounds.contains(point))
                })
                .or_else(|| monitors.iter().find(|monitor| monitor.primary))
                .unwrap_or(&monitors[0])
        };
        let width = monitor.bounds.width;
        let height = monitor.bounds.height;
        if width <= 0 || height <= 0 {
            return Err(PlatformError::Windows(
                "selected display has empty bounds".into(),
            ));
        }
        let width_u32 = width as u32;
        let height_u32 = height as u32;

        // SAFETY: this block uses GDI handles created below; RAII restores/deletes them.
        let result = unsafe {
            let screen = GetDC(None);
            if screen.0.is_null() {
                return Err(PlatformError::Windows(
                    "GetDC returned a null screen DC".into(),
                ));
            }
            let memory = CreateCompatibleDC(Some(screen));
            if memory.0.is_null() {
                ReleaseDC(None, screen);
                return Err(PlatformError::Windows("CreateCompatibleDC failed".into()));
            }
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            if bitmap.0.is_null() {
                let _ = DeleteDC(memory);
                ReleaseDC(None, screen);
                return Err(PlatformError::Windows(
                    "CreateCompatibleBitmap failed".into(),
                ));
            }
            let mut resources = GdiResources {
                screen,
                memory,
                bitmap,
                selected: None,
            };
            let previous = SelectObject(memory, bitmap.into());
            if previous.0.is_null() {
                return Err(PlatformError::Windows("SelectObject failed".into()));
            }
            resources.selected = Some(previous);
            BitBlt(
                memory,
                0,
                0,
                width,
                height,
                Some(screen),
                monitor.bounds.x,
                monitor.bounds.y,
                SRCCOPY | CAPTUREBLT,
            )
            .map_err(|error| PlatformError::Windows(format!("BitBlt failed: {error}")))?;
            resources.deselect();

            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bgra = vec![0u8; width_u32 as usize * height_u32 as usize * 4];
            let lines = GetDIBits(
                memory,
                bitmap,
                0,
                height_u32,
                Some(bgra.as_mut_ptr().cast::<c_void>()),
                &mut info,
                DIB_RGB_COLORS,
            );
            if lines != height {
                return Err(PlatformError::Windows(format!(
                    "GetDIBits returned {lines} of {height} lines"
                )));
            }
            bgra
        };
        let rgba = convert_bgra_top_down(&result)?;
        Ok(CapturedImage {
            width: width_u32,
            height: height_u32,
            rgba,
        })
    }
}

/// Convert top-down 32-bit BGRA rows to opaque RGBA.
pub fn convert_bgra_top_down(bgra: &[u8]) -> Result<Vec<u8>, PlatformError> {
    if bgra.len() % 4 != 0 {
        return Err(PlatformError::Windows(
            "BGRA buffer length is not a multiple of four".into(),
        ));
    }
    let mut rgba = Vec::with_capacity(bgra.len());
    for pixel in bgra.chunks_exact(4) {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
    Ok(rgba)
}

#[cfg(windows)]
pub fn capture_display(display_id: Option<&str>) -> Result<CapturedImage, PlatformError> {
    imp::capture_display(display_id)
}

#[cfg(not(windows))]
pub fn capture_display(_display_id: Option<&str>) -> Result<CapturedImage, PlatformError> {
    Err(PlatformError::Unsupported("display capture"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list_monitors;

    #[test]
    fn bgra_rows_become_opaque_rgba() {
        let rgba = convert_bgra_top_down(&[10, 20, 30, 0, 40, 50, 60, 128]).unwrap();
        assert_eq!(rgba, vec![30, 20, 10, 255, 60, 50, 40, 255]);
        assert!(convert_bgra_top_down(&[1, 2, 3]).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn captures_a_real_display_with_matching_pixel_buffer() {
        let monitors = list_monitors().unwrap();
        let capture = capture_display(None).unwrap();
        assert!(capture.width > 0 && capture.height > 0);
        assert!(
            monitors.iter().any(|monitor| {
                monitor.bounds.width == capture.width as i32
                    && monitor.bounds.height == capture.height as i32
            }),
            "cursor display capture must match one enumerated monitor"
        );
        assert_eq!(
            capture.rgba.len(),
            capture.width as usize * capture.height as usize * 4
        );
        assert!(capture.rgba.chunks_exact(4).all(|pixel| pixel[3] == 255));
        let target = &monitors[0];
        let selected = capture_display(Some(&target.id)).unwrap();
        assert_eq!(selected.width as i32, target.bounds.width);
        assert_eq!(selected.height as i32, target.bounds.height);
        assert!(matches!(
            capture_display(Some("win:missing-display")),
            Err(PlatformError::DisplayNotFound(_))
        ));
    }
}
