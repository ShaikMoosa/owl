//! Real Windows display capture through GDI.
use crate::PlatformError;
use serde::{Deserialize, Serialize};

pub const MAX_CAPTURE_PIXELS: u64 = 100_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CaptureOptions {
    pub include_cursor: bool,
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
        DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        SetThreadDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    use windows::Win32::UI::WindowsAndMessaging::{
        CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetIconInfo, ICONINFO,
    };

    /// Temporarily promotes this thread to physical-pixel coordinates and restores
    /// the prior awareness context when dropped.
    pub(super) struct DpiAwarenessGuard(Option<DPI_AWARENESS_CONTEXT>);
    impl DpiAwarenessGuard {
        pub(super) fn per_monitor_v2() -> Self {
            // SAFETY: SetThreadDpiAwarenessContext only affects the current thread.
            let previous =
                unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            Self((!previous.0.is_null()).then_some(previous))
        }
    }
    impl Drop for DpiAwarenessGuard {
        fn drop(&mut self) {
            if let Some(previous) = self.0 {
                // SAFETY: restores the exact previous thread context returned by Windows.
                unsafe {
                    SetThreadDpiAwarenessContext(previous);
                }
            }
        }
    }

    struct GdiResources {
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
            // SAFETY: handles are owned by this guard and released exactly once.
            unsafe {
                let _ = DeleteObject(self.bitmap.into());
                let _ = DeleteDC(self.memory);
            }
        }
    }

    fn validate_capture_size(width: i32, height: i32) -> Result<(u32, u32, usize), PlatformError> {
        if width <= 0 || height <= 0 {
            return Err(PlatformError::Windows(
                "display capture requires positive dimensions".into(),
            ));
        }
        let width_u32 = width as u32;
        let height_u32 = height as u32;
        let pixels = u64::from(width_u32) * u64::from(height_u32);
        if pixels > MAX_CAPTURE_PIXELS {
            return Err(PlatformError::CaptureTooLarge {
                width: width_u32,
                height: height_u32,
            });
        }
        let bytes = usize::try_from(pixels * 4).map_err(|_| {
            PlatformError::CaptureAllocation("byte count does not fit usize".into())
        })?;
        Ok((width_u32, height_u32, bytes))
    }

    /// Composite the visible system cursor when it falls inside the captured rect.
    unsafe fn draw_cursor(memory: HDC, source_x: i32, source_y: i32, width: i32, height: i32) {
        let mut cursor = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetCursorInfo(&mut cursor) }.is_err()
            || cursor.flags.0 & CURSOR_SHOWING.0 == 0
            || cursor.hCursor.is_invalid()
        {
            return;
        }
        let cursor_x = cursor.ptScreenPos.x - source_x;
        let cursor_y = cursor.ptScreenPos.y - source_y;
        if cursor_x < 0 || cursor_y < 0 || cursor_x >= width || cursor_y >= height {
            return;
        }
        let mut info = ICONINFO::default();
        if unsafe { GetIconInfo(cursor.hCursor.into(), &mut info) }.is_err() {
            return;
        }
        let _ = unsafe {
            DrawIconEx(
                memory,
                cursor_x - info.xHotspot as i32,
                cursor_y - info.yHotspot as i32,
                cursor.hCursor.into(),
                0,
                0,
                0,
                None,
                DI_NORMAL,
            )
        };
        unsafe {
            if !info.hbmMask.0.is_null() {
                let _ = DeleteObject(info.hbmMask.into());
            }
            if !info.hbmColor.0.is_null() {
                let _ = DeleteObject(info.hbmColor.into());
            }
        }
    }

    /// Copy a rectangle from a source device context into an opaque RGBA image.
    fn capture_rect_from_hdc(
        source: HDC,
        source_x: i32,
        source_y: i32,
        width: i32,
        height: i32,
        include_cursor: bool,
    ) -> Result<CapturedImage, PlatformError> {
        let (width_u32, height_u32, expected_bytes) = validate_capture_size(width, height)?;
        let mut bgra = Vec::new();
        bgra.try_reserve_exact(expected_bytes)
            .map_err(|error| PlatformError::CaptureAllocation(error.to_string()))?;
        bgra.resize(expected_bytes, 0);

        // SAFETY: source is valid for the duration of this call; every GDI handle
        // created below is owned by `GdiResources` and released on every exit path.
        unsafe {
            let memory = CreateCompatibleDC(Some(source));
            if memory.0.is_null() {
                return Err(PlatformError::Windows("CreateCompatibleDC failed".into()));
            }
            let bitmap = CreateCompatibleBitmap(source, width, height);
            if bitmap.0.is_null() {
                let _ = DeleteDC(memory);
                return Err(PlatformError::Windows(
                    "CreateCompatibleBitmap failed".into(),
                ));
            }
            let mut resources = GdiResources {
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
                Some(source),
                source_x,
                source_y,
                SRCCOPY | CAPTUREBLT,
            )
            .map_err(|error| PlatformError::Windows(format!("BitBlt failed: {error}")))?;
            if include_cursor {
                draw_cursor(memory, source_x, source_y, width, height);
            }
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
        }
        Ok(CapturedImage {
            width: width_u32,
            height: height_u32,
            rgba: convert_bgra_top_down(bgra)?,
        })
    }

    pub(super) fn capture_display_with_options(
        display_id: Option<&str>,
        options: CaptureOptions,
    ) -> Result<CapturedImage, PlatformError> {
        let _dpi_guard = DpiAwarenessGuard::per_monitor_v2();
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
        validate_capture_size(width, height)?;
        // SAFETY: GetDC screen handle is released exactly once after capture.
        let screen = unsafe { GetDC(None) };
        if screen.0.is_null() {
            return Err(PlatformError::Windows(
                "GetDC returned a null screen DC".into(),
            ));
        }
        let result = capture_rect_from_hdc(
            screen,
            monitor.bounds.x,
            monitor.bounds.y,
            width,
            height,
            options.include_cursor,
        );
        // SAFETY: screen was returned by GetDC(None) above.
        unsafe {
            ReleaseDC(None, screen);
        }
        result
    }

    #[cfg(test)]
    pub(super) fn capture_test_bitmap() -> Result<CapturedImage, PlatformError> {
        use windows::Win32::Foundation::COLORREF;
        use windows::Win32::Graphics::Gdi::SetPixel;

        let _dpi_guard = DpiAwarenessGuard::per_monitor_v2();
        // SAFETY: test-only GDI fixture; handles are restored/deleted below.
        unsafe {
            let screen = GetDC(None);
            if screen.0.is_null() {
                return Err(PlatformError::Windows("test GetDC failed".into()));
            }
            let source = CreateCompatibleDC(Some(screen));
            if source.0.is_null() {
                ReleaseDC(None, screen);
                return Err(PlatformError::Windows(
                    "test CreateCompatibleDC failed".into(),
                ));
            }
            let bitmap = CreateCompatibleBitmap(screen, 2, 2);
            if bitmap.0.is_null() {
                let _ = DeleteDC(source);
                ReleaseDC(None, screen);
                return Err(PlatformError::Windows(
                    "test CreateCompatibleBitmap failed".into(),
                ));
            }
            let previous = SelectObject(source, bitmap.into());
            let colors = [
                COLORREF(0x000000ff), // top-left red
                COLORREF(0x0000ff00), // top-right green
                COLORREF(0x00ff0000), // bottom-left blue
                COLORREF(0x00ffffff), // bottom-right white
            ];
            for (index, color) in colors.iter().enumerate() {
                SetPixel(source, (index % 2) as i32, (index / 2) as i32, *color);
            }
            let result = capture_rect_from_hdc(source, 0, 0, 2, 2, false);
            SelectObject(source, previous);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(source);
            ReleaseDC(None, screen);
            result
        }
    }
}

/// Convert top-down 32-bit BGRA rows to opaque RGBA in place.
pub fn convert_bgra_top_down(mut bgra: Vec<u8>) -> Result<Vec<u8>, PlatformError> {
    if bgra.len() % 4 != 0 {
        return Err(PlatformError::Windows(
            "BGRA buffer length is not a multiple of four".into(),
        ));
    }
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Ok(bgra)
}

#[cfg(windows)]
pub fn capture_display(display_id: Option<&str>) -> Result<CapturedImage, PlatformError> {
    capture_display_with_options(display_id, CaptureOptions::default())
}

#[cfg(windows)]
pub fn capture_display_with_options(
    display_id: Option<&str>,
    options: CaptureOptions,
) -> Result<CapturedImage, PlatformError> {
    imp::capture_display_with_options(display_id, options)
}

#[cfg(not(windows))]
pub fn capture_display(_display_id: Option<&str>) -> Result<CapturedImage, PlatformError> {
    Err(PlatformError::Unsupported("display capture"))
}

#[cfg(not(windows))]
pub fn capture_display_with_options(
    _display_id: Option<&str>,
    _options: CaptureOptions,
) -> Result<CapturedImage, PlatformError> {
    Err(PlatformError::Unsupported("display capture"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list_monitors;

    #[test]
    fn bgra_rows_become_opaque_rgba() {
        let rgba = convert_bgra_top_down(vec![10, 20, 30, 0, 40, 50, 60, 128]).unwrap();
        assert_eq!(rgba, vec![30, 20, 10, 255, 60, 50, 40, 255]);
        assert!(convert_bgra_top_down(vec![1, 2, 3]).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn dpi_guard_restores_previous_thread_context() {
        use windows::Win32::UI::HiDpi::GetThreadDpiAwarenessContext;
        let before = unsafe { GetThreadDpiAwarenessContext() };
        {
            let _guard = imp::DpiAwarenessGuard::per_monitor_v2();
        }
        assert_eq!(unsafe { GetThreadDpiAwarenessContext() }, before);
    }

    #[cfg(windows)]
    #[test]
    fn deterministic_gdi_bitmap_keeps_pixel_order_and_colors() {
        let image = imp::capture_test_bitmap().unwrap();
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(
            image.rgba,
            vec![
                255, 0, 0, 255, // top-left red
                0, 255, 0, 255, // top-right green
                0, 0, 255, 255, // bottom-left blue
                255, 255, 255, 255, // bottom-right white
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn captures_a_real_display_with_matching_pixel_buffer() {
        let _dpi = imp::DpiAwarenessGuard::per_monitor_v2();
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
        let with_cursor = capture_display_with_options(
            Some(&target.id),
            CaptureOptions {
                include_cursor: true,
            },
        )
        .unwrap();
        assert_eq!(
            (with_cursor.width, with_cursor.height),
            (selected.width, selected.height)
        );
        assert!(
            with_cursor
                .rgba
                .chunks_exact(4)
                .all(|pixel| pixel[3] == 255)
        );
        assert!(matches!(
            capture_display(Some("win:missing-display")),
            Err(PlatformError::DisplayNotFound(_))
        ));
    }
}
