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
    pub hide_desktop_icons: bool,
}

#[cfg(windows)]
pub(crate) mod imp {
    use super::*;
    use crate::list_monitors;
    use owl_core::geometry::PointI;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::thread::sleep;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT};
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
        CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HBITMAP, HDC,
        HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetSystemMetricsForDpi,
        SetThreadDpiAwarenessContext,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, EnumWindows, FindWindowExW,
        GetClassNameW, GetCursorInfo, GetCursorPos, GetIconInfo, GetSystemMetrics, ICONINFO,
        IsWindowVisible, SHOW_WINDOW_CMD, SM_CXCURSOR, SM_CYCURSOR, SW_HIDE, SW_SHOW,
        ShowWindowAsync,
    };
    use windows::core::{BOOL, PCWSTR, w};

    /// Temporarily promotes this thread to physical-pixel coordinates and restores
    /// the prior awareness context when dropped.
    pub(crate) struct DpiAwarenessGuard(Option<DPI_AWARENESS_CONTEXT>);
    impl DpiAwarenessGuard {
        pub(crate) fn per_monitor_v2() -> Self {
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

    unsafe extern "system" fn find_desktop_view(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam points to the stack-owned Option<HWND> in find_desktop_icons.
        let slot = unsafe { &mut *(lparam.0 as *mut Option<HWND>) };
        let is_desktop_shell = unsafe {
            let mut class = [0u16; 64];
            let length = GetClassNameW(hwnd, &mut class);
            let name = String::from_utf16_lossy(&class[..length.max(0) as usize]);
            name == "Progman" || name == "WorkerW"
        };
        if !is_desktop_shell {
            return BOOL(1);
        }
        // The icons are the list view, usually nested in SHELLDLL_DefView. Only
        // the list may be hidden: the view around it also paints the wallpaper.
        let view =
            unsafe { FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), PCWSTR::null()) }
                .ok()
                .filter(|view| !view.0.is_null());
        let parent = view.unwrap_or(hwnd);
        if let Ok(list) =
            unsafe { FindWindowExW(Some(parent), None, w!("SysListView32"), PCWSTR::null()) }
            && !list.0.is_null()
        {
            *slot = Some(list);
            return BOOL(0);
        }
        BOOL(1)
    }

    fn find_desktop_icons() -> Option<HWND> {
        let mut icons: Option<HWND> = None;
        // SAFETY: callback only writes the stack-owned `icons` slot synchronously.
        let _ = unsafe {
            EnumWindows(
                Some(find_desktop_view),
                LPARAM((&mut icons as *mut Option<HWND>) as isize),
            )
        };
        icons
    }

    fn wait_for_visibility(hwnd: HWND, expected: bool, timeout: Duration) -> bool {
        let started = Instant::now();
        loop {
            // SAFETY: hwnd was obtained from a Windows window lookup.
            if unsafe { IsWindowVisible(hwnd) }.as_bool() == expected {
                return true;
            }
            if started.elapsed() >= timeout {
                return false;
            }
            sleep(Duration::from_millis(10));
        }
    }

    /// Time given to Explorer to repaint behind the hidden icon view.
    const REPAINT_SETTLE: Duration = Duration::from_millis(50);

    /// The visibility flag changes before the screen does, so give Explorer time
    /// to repaint and wait for that frame to be composed before copying pixels.
    fn wait_for_redraw() {
        sleep(REPAINT_SETTLE);
        // SAFETY: DwmFlush takes no arguments and only blocks this thread.
        // A failure leaves the settle delay above as the only wait.
        let _ = unsafe { DwmFlush() };
    }

    enum VisibilityError {
        /// Windows refused to post the request, so nothing changed.
        Rejected(windows::core::Error),
        TimedOut,
    }
    impl std::fmt::Display for VisibilityError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::Rejected(error) => write!(f, "Windows rejected the request: {error}"),
                Self::TimedOut => write!(f, "timed out after 500 ms"),
            }
        }
    }

    struct DesktopIconsGuard {
        target: HWND,
        restore_visible: bool,
    }
    impl DesktopIconsGuard {
        fn request_visibility(
            target: HWND,
            command: SHOW_WINDOW_CMD,
            expected: bool,
        ) -> Result<(), VisibilityError> {
            // SAFETY: target is the desktop icon list; ShowWindowAsync only posts a
            // show-state request and cannot block on an unresponsive Explorer.
            unsafe { ShowWindowAsync(target, command) }
                .ok()
                .map_err(VisibilityError::Rejected)?;
            if wait_for_visibility(target, expected, Duration::from_millis(500)) {
                Ok(())
            } else {
                Err(VisibilityError::TimedOut)
            }
        }

        fn hide() -> Result<Self, PlatformError> {
            let target = find_desktop_icons().ok_or_else(|| {
                PlatformError::Windows("the desktop icon window could not be located".into())
            })?;
            // SAFETY: target is a valid window handle from the lookup above.
            let was_visible = unsafe { IsWindowVisible(target) }.as_bool();
            if was_visible {
                if let Err(error) = Self::request_visibility(target, SW_HIDE, false) {
                    let mut message =
                        format!("desktop icons could not be hidden for capture: {error}");
                    // A posted request may still be applied late, so undo it.
                    if matches!(error, VisibilityError::TimedOut)
                        && let Err(error) = Self::request_visibility(target, SW_SHOW, true)
                    {
                        message.push_str(&format!(
                            "; restoring their visibility also failed: {error}"
                        ));
                    }
                    return Err(PlatformError::Windows(message));
                }
                wait_for_redraw();
            }
            Ok(Self {
                target,
                restore_visible: was_visible,
            })
        }

        fn restore(&mut self) -> Result<(), PlatformError> {
            if !self.restore_visible {
                return Ok(());
            }
            Self::request_visibility(self.target, SW_SHOW, true).map_err(|error| {
                PlatformError::Windows(format!("desktop icons were left hidden: {error}"))
            })?;
            self.restore_visible = false;
            Ok(())
        }
    }
    impl Drop for DesktopIconsGuard {
        fn drop(&mut self) {
            if self.restore_visible {
                // Best-effort panic/unwind fallback; normal paths call restore().
                let _ = Self::request_visibility(self.target, SW_SHOW, true);
                self.restore_visible = false;
            }
        }
    }

    /// Asks to hide a handle that names no window, which Windows rejects.
    #[cfg(test)]
    pub(super) fn hide_missing_window() -> Result<(), String> {
        let missing = HWND(usize::MAX as *mut c_void);
        DesktopIconsGuard::request_visibility(missing, SW_HIDE, false)
            .map_err(|error| error.to_string())
    }

    #[cfg(test)]
    pub(super) fn desktop_icons_visibility_probe(
        _options: CaptureOptions,
    ) -> Result<Option<(bool, bool)>, PlatformError> {
        let Some(target) = find_desktop_icons() else {
            return Ok(None);
        };
        // SAFETY: the target was found through the desktop shell lookup.
        if !unsafe { IsWindowVisible(target) }.as_bool() {
            return Ok(None);
        }
        let mut guard = DesktopIconsGuard::hide()?;
        let hidden = !unsafe { IsWindowVisible(guard.target) }.as_bool();
        guard.restore()?;
        let restored = unsafe { IsWindowVisible(target) }.as_bool();
        Ok(Some((hidden, restored)))
    }

    #[cfg(test)]
    pub(super) fn desktop_icons_target_class() -> Option<String> {
        let target = find_desktop_icons()?;
        let mut class = [0u16; 64];
        // SAFETY: the buffer outlives the call and its length is passed with it.
        let length = unsafe { GetClassNameW(target, &mut class) };
        Some(String::from_utf16_lossy(&class[..length.max(0) as usize]))
    }

    #[cfg(test)]
    pub(super) fn desktop_icons_still_visible_after_capture() -> Result<bool, PlatformError> {
        let target = find_desktop_icons().ok_or_else(|| {
            PlatformError::Windows("the desktop icon window could not be located".into())
        })?;
        // SAFETY: the target was found through the desktop shell lookup.
        Ok(unsafe { IsWindowVisible(target) }.as_bool())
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

    pub(super) fn scaled_hotspot(
        hotspot_x: u32,
        hotspot_y: u32,
        native_size: (i32, i32),
        target_size: Option<(i32, i32)>,
    ) -> (i32, i32) {
        let Some((target_w, target_h)) = target_size else {
            return (hotspot_x as i32, hotspot_y as i32);
        };
        if target_w <= 0 || target_h <= 0 {
            return (hotspot_x as i32, hotspot_y as i32);
        }
        (
            (hotspot_x as f32 * target_w as f32 / native_size.0.max(1) as f32).round() as i32,
            (hotspot_y as f32 * target_h as f32 / native_size.1.max(1) as f32).round() as i32,
        )
    }
    unsafe fn draw_cursor_icon(
        memory: HDC,
        cursor: windows::Win32::UI::WindowsAndMessaging::HCURSOR,
        cursor_x: i32,
        cursor_y: i32,
        hotspot: (i32, i32),
        cursor_size: Option<(i32, i32)>,
    ) -> bool {
        let (draw_width, draw_height) = cursor_size.unwrap_or((0, 0));
        unsafe {
            DrawIconEx(
                memory,
                cursor_x - hotspot.0,
                cursor_y - hotspot.1,
                cursor.into(),
                draw_width,
                draw_height,
                0,
                None,
                DI_NORMAL,
            )
        }
        .is_ok()
    }

    /// Composite the visible system cursor when it falls inside the captured rect.
    unsafe fn draw_cursor(
        memory: HDC,
        source_x: i32,
        source_y: i32,
        width: i32,
        height: i32,
        cursor_size: Option<(i32, i32)>,
    ) {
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
        let native_width = unsafe { GetSystemMetrics(SM_CXCURSOR) }.max(1);
        let native_height = unsafe { GetSystemMetrics(SM_CYCURSOR) }.max(1);
        let hotspot = scaled_hotspot(
            info.xHotspot,
            info.yHotspot,
            (native_width, native_height),
            cursor_size,
        );
        let _ = unsafe {
            draw_cursor_icon(
                memory,
                cursor.hCursor,
                cursor_x,
                cursor_y,
                hotspot,
                cursor_size,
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

    /// Draw into a bitmap made like `reference` and read its pixels back as
    /// opaque RGBA.
    pub(crate) fn render_bitmap(
        reference: HDC,
        width: i32,
        height: i32,
        draw: impl FnOnce(HDC) -> Result<(), PlatformError>,
    ) -> Result<CapturedImage, PlatformError> {
        let (width_u32, height_u32, expected_bytes) = validate_capture_size(width, height)?;
        let mut bgra = Vec::new();
        bgra.try_reserve_exact(expected_bytes)
            .map_err(|error| PlatformError::CaptureAllocation(error.to_string()))?;
        bgra.resize(expected_bytes, 0);

        // SAFETY: reference is valid for the duration of this call; every GDI
        // handle created below is owned by `GdiResources` and released on every
        // exit path.
        unsafe {
            let memory = CreateCompatibleDC(Some(reference));
            if memory.0.is_null() {
                return Err(PlatformError::Windows("CreateCompatibleDC failed".into()));
            }
            let bitmap = CreateCompatibleBitmap(reference, width, height);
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
            draw(memory)?;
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

    /// Copy a rectangle from a source device context into an opaque RGBA image.
    fn capture_rect_from_hdc(
        source: HDC,
        source_x: i32,
        source_y: i32,
        width: i32,
        height: i32,
        include_cursor: bool,
        cursor_size: Option<(i32, i32)>,
    ) -> Result<CapturedImage, PlatformError> {
        render_bitmap(source, width, height, |memory| {
            // SAFETY: both device contexts are valid while this runs.
            unsafe {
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
                    draw_cursor(memory, source_x, source_y, width, height, cursor_size);
                }
            }
            Ok(())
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
        let mut desktop_icons_guard = if options.hide_desktop_icons {
            Some(DesktopIconsGuard::hide()?)
        } else {
            None
        };
        // SAFETY: GetDC screen handle is released exactly once after capture.
        let screen = unsafe { GetDC(None) };
        if screen.0.is_null() {
            return Err(PlatformError::Windows(
                "GetDC returned a null screen DC".into(),
            ));
        }
        let cursor_size = options.include_cursor.then(|| {
            // SAFETY: metric lookup uses the selected monitor's effective DPI.
            unsafe {
                (
                    GetSystemMetricsForDpi(SM_CXCURSOR, monitor.dpi.x),
                    GetSystemMetricsForDpi(SM_CYCURSOR, monitor.dpi.x),
                )
            }
        });
        let result = capture_rect_from_hdc(
            screen,
            monitor.bounds.x,
            monitor.bounds.y,
            width,
            height,
            options.include_cursor,
            cursor_size,
        );
        // SAFETY: screen was returned by GetDC(None) above.
        unsafe {
            ReleaseDC(None, screen);
        }
        if let Some(guard) = desktop_icons_guard.as_mut() {
            guard.restore()?;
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
            let result = capture_rect_from_hdc(source, 0, 0, 2, 2, false, None);
            SelectObject(source, previous);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(source);
            ReleaseDC(None, screen);
            result
        }
    }

    #[cfg(test)]
    pub(super) fn cursor_test_bitmap() -> Result<CapturedImage, PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{IDC_ARROW, LoadCursorW};
        // SAFETY: test-only GDI fixture; all handles are restored/deleted below.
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
            let bitmap = CreateCompatibleBitmap(screen, 64, 64);
            if bitmap.0.is_null() {
                let _ = DeleteDC(source);
                ReleaseDC(None, screen);
                return Err(PlatformError::Windows(
                    "test CreateCompatibleBitmap failed".into(),
                ));
            }
            let previous = SelectObject(source, bitmap.into());
            for y in 0..64 {
                for x in 0..64 {
                    windows::Win32::Graphics::Gdi::SetPixel(
                        source,
                        x,
                        y,
                        windows::Win32::Foundation::COLORREF(0x00ffffff),
                    );
                }
            }
            let cursor = LoadCursorW(None, IDC_ARROW)
                .map_err(|error| PlatformError::Windows(format!("LoadCursorW failed: {error}")))?;
            let drawn = draw_cursor_icon(source, cursor, 32, 32, (0, 0), Some((32, 32)));
            let result = if drawn {
                capture_rect_from_hdc(source, 0, 0, 64, 64, false, None)
            } else {
                Err(PlatformError::Windows("DrawIconEx failed".into()))
            };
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
    if !bgra.len().is_multiple_of(4) {
        return Err(PlatformError::Windows(
            "BGRA buffer length is not a multiple of four".into(),
        ));
    }
    for pixel in bgra.as_chunks_mut::<4>().0 {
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

/// Make a window appear and disappear at once. With the default fade, a window
/// that was just hidden can still show up in the next capture.
#[cfg(windows)]
pub fn disable_window_transitions(hwnd: isize) -> Result<(), PlatformError> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
    use windows::core::BOOL;

    let disabled = BOOL::from(true);
    // SAFETY: the pointer and size describe `disabled`, which outlives the call;
    // an invalid handle is reported as an error.
    unsafe {
        DwmSetWindowAttribute(
            HWND(hwnd as *mut std::ffi::c_void),
            DWMWA_TRANSITIONS_FORCEDISABLED,
            std::ptr::from_ref(&disabled).cast(),
            std::mem::size_of::<BOOL>() as u32,
        )
    }
    .map_err(|error| PlatformError::Windows(format!("window transitions: {error}")))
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
    fn cursor_hotspot_scales_and_icon_draws_at_expected_position() {
        assert_eq!(imp::scaled_hotspot(4, 6, (32, 32), Some((48, 48))), (6, 9));
        assert_eq!(imp::scaled_hotspot(4, 6, (32, 32), None), (4, 6));
        let image = imp::cursor_test_bitmap().unwrap();
        assert_eq!((image.width, image.height), (64, 64));
        let changed: Vec<(usize, usize)> = image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, pixel)| pixel[0] < 255 || pixel[1] < 255 || pixel[2] < 255)
            .map(|(index, _)| (index % 64, index / 64))
            .collect();
        assert!(!changed.is_empty(), "DrawIconEx must change fixture pixels");
        assert!(
            changed.iter().any(|(x, y)| *x >= 32 && *y >= 32),
            "system arrow should draw from its 32,32 hotspot toward bottom-right"
        );
        assert!(
            changed.iter().all(|(x, y)| *x >= 32 && *y >= 32),
            "nothing should be drawn above/left of hotspot 0,0"
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "live Explorer shell integration; run explicitly on an unrestricted interactive desktop"]
    fn hides_only_the_icon_list_so_the_wallpaper_stays() {
        assert_eq!(
            imp::desktop_icons_target_class().as_deref(),
            Some("SysListView32")
        );
    }

    #[cfg(windows)]
    #[test]
    fn rejected_show_request_reports_the_windows_error() {
        let message = imp::hide_missing_window().unwrap_err();
        assert!(
            message.starts_with("Windows rejected the request"),
            "unexpected message: {message}"
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "live Explorer shell integration; run explicitly on an unrestricted interactive desktop"]
    fn hides_desktop_icons_for_capture_and_restores_their_previous_visibility() {
        let options = CaptureOptions {
            include_cursor: false,
            hide_desktop_icons: true,
        };
        let initially_visible = imp::desktop_icons_still_visible_after_capture()
            .expect("desktop icon window lookup must work on an interactive desktop");
        if initially_visible {
            let (hidden_while_guard_active, restored_after_drop) =
                imp::desktop_icons_visibility_probe(options)
                    .expect("desktop icon hide/restore probe failed")
                    .expect("visible desktop icon view must be found");
            assert!(
                hidden_while_guard_active,
                "visible desktop icons should be hidden"
            );
            assert!(
                restored_after_drop,
                "desktop icons must be restored after capture"
            );
        } else {
            assert!(
                imp::desktop_icons_visibility_probe(options)
                    .expect("desktop icon probe failed")
                    .is_none(),
                "already-hidden desktop icons must remain hidden"
            );
        }
        // Ensure the full capture with the option succeeds and leaves icons restored.
        let capture = capture_display_with_options(None, options).unwrap();
        assert!(capture.width > 0 && capture.height > 0);
        let finally_visible = imp::desktop_icons_still_visible_after_capture()
            .expect("post-capture desktop icon lookup must succeed");
        assert_eq!(
            finally_visible, initially_visible,
            "capture must restore the original desktop icon visibility"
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
        assert!(
            capture
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        let target = &monitors[0];
        let selected = capture_display(Some(&target.id)).unwrap();
        assert_eq!(selected.width as i32, target.bounds.width);
        assert_eq!(selected.height as i32, target.bounds.height);
        let with_cursor = capture_display_with_options(
            Some(&target.id),
            CaptureOptions {
                include_cursor: true,
                hide_desktop_icons: false,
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
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        assert!(matches!(
            capture_display(Some("win:missing-display")),
            Err(PlatformError::DisplayNotFound(_))
        ));
    }
}
