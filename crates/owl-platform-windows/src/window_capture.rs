//! One window's own pixels, and its icon (SMO-355).
//!
//! The window is asked to draw itself, so one that is covered by another is
//! still captured whole.
use crate::{CapturedImage, PlatformError};
use owl_core::geometry::RectI;

/// `window`'s picture cut down to `frame`, the part of it that can be seen.
/// Windows keeps an invisible resize border around most windows.
fn crop_to_frame(image: CapturedImage, window: RectI, frame: RectI) -> CapturedImage {
    let left = (frame.x - window.x).clamp(0, image.width as i32);
    let top = (frame.y - window.y).clamp(0, image.height as i32);
    let right = frame
        .x
        .saturating_add(frame.width)
        .saturating_sub(window.x)
        .clamp(left, image.width as i32);
    let bottom = frame
        .y
        .saturating_add(frame.height)
        .saturating_sub(window.y)
        .clamp(top, image.height as i32);
    let (width, height) = ((right - left) as u32, (bottom - top) as u32);
    if width == 0 || height == 0 || (width, height) == (image.width, image.height) {
        return image;
    }
    let stride = image.width as usize * 4;
    let rgba = image
        .rgba
        .chunks_exact(stride)
        .skip(top as usize)
        .take(height as usize)
        .flat_map(|row| &row[left as usize * 4..right as usize * 4])
        .copied()
        .collect();
    CapturedImage {
        width,
        height,
        rgba,
    }
}

/// Windows draws the thin frame of some windows itself, so it comes out black
/// in the window's own picture. An edge that is mostly black no deeper than
/// that `line` takes the colour beside it. Anything black that runs deeper is
/// part of the picture.
fn fill_undrawn_edges(image: &mut CapturedImage, line: usize) {
    let (width, height) = (image.width as usize, image.height as usize);
    if line == 0 || width <= line || height <= line {
        return;
    }
    let black = |rgba: &[u8], at: usize| rgba[at..at + 3] == [0, 0, 0];
    // The byte offset of the pixel `along` a side and `depth` in from it.
    type Side = fn(usize, usize, usize, usize) -> (usize, usize);
    let sides: [(usize, Side); 4] = [
        (height, |depth, along, _, _| (depth, along)),
        (height, |depth, along, width, _| (width - 1 - depth, along)),
        (width, |depth, along, _, _| (along, depth)),
        (width, |depth, along, _, height| (along, height - 1 - depth)),
    ];
    for (length, side) in sides {
        let offset = |depth, along| {
            let (x, y) = side(depth, along, width, height);
            (y * width + x) * 4
        };
        let mostly_black = |rgba: &[u8], depth| {
            (0..length)
                .filter(|&along| black(rgba, offset(depth, along)))
                .count()
                * 2
                > length
        };
        let Some(drawn) = (0..=line).find(|&depth| !mostly_black(&image.rgba, depth)) else {
            continue;
        };
        for depth in 0..drawn {
            for along in 0..length {
                let (edge, beside) = (offset(depth, along), offset(drawn, along));
                if black(&image.rgba, edge) {
                    image.rgba.copy_within(beside..beside + 4, edge);
                }
            }
        }
    }
}

/// How thick a line Windows draws round a window with this `style`. Windows
/// reports a thickness even for windows it draws no line round: those without a
/// title bar or resize border, and maximised ones.
fn frame_line(style: u32, maximized: bool, reported: Option<u32>) -> usize {
    // Windows 10 has no way to say how thick its line is: it is one pixel.
    let reported = reported.unwrap_or(1);
    // WS_CAPTION (both its bits) and WS_THICKFRAME.
    const CAPTION: u32 = 0x00C0_0000;
    const RESIZABLE: u32 = 0x0004_0000;
    let framed = style & CAPTION == CAPTION || style & RESIZABLE != 0;
    if framed && !maximized {
        reported as usize
    } else {
        0
    }
}

/// Opacity from the same drawing made over black and over white: the more the
/// background shows through, the further apart the two are.
fn alpha_from_backgrounds(on_black: &[u8], on_white: &[u8]) -> Vec<u8> {
    on_black
        .as_chunks::<4>()
        .0
        .iter()
        .zip(on_white.as_chunks::<4>().0)
        .flat_map(|(black, white)| {
            let alpha = 255 - white[1].saturating_sub(black[1]);
            // Over black the colour is already scaled by its opacity.
            let colour = |value: u8| {
                (u32::from(value) * 255)
                    .checked_div(u32::from(alpha))
                    .map_or(0, |full| full.min(255) as u8)
            };
            [colour(black[0]), colour(black[1]), colour(black[2]), alpha]
        })
        .collect()
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::capture::imp::{DpiAwarenessGuard, render_bitmap};
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{
        DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_VISIBLE_FRAME_BORDER_THICKNESS, DwmGetWindowAttribute,
    };
    use windows::Win32::Graphics::Gdi::{
        BLACKNESS, GetDC, HDC, PatBlt, ROP_CODE, ReleaseDC, WHITENESS,
    };
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::UI::WindowsAndMessaging::{
        DI_NORMAL, DrawIconEx, GWL_STYLE, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, HICON, IsHungAppWindow, IsIconic, IsWindow, IsZoomed,
        PW_RENDERFULLCONTENT,
    };

    const ICON_SIDE: i32 = 32;

    struct ScreenDc(HDC);
    impl ScreenDc {
        fn get() -> Result<Self, PlatformError> {
            // SAFETY: the screen DC is released once, on drop.
            let dc = unsafe { GetDC(None) };
            (!dc.0.is_null())
                .then_some(Self(dc))
                .ok_or_else(|| PlatformError::Windows("GetDC returned a null screen DC".into()))
        }
    }
    impl Drop for ScreenDc {
        fn drop(&mut self) {
            // SAFETY: returned by GetDC(None).
            unsafe {
                ReleaseDC(None, self.0);
            }
        }
    }

    fn rect(value: RECT) -> RectI {
        RectI::new(
            value.left,
            value.top,
            value.right.saturating_sub(value.left),
            value.bottom.saturating_sub(value.top),
        )
    }

    /// The line Windows draws round this window.
    fn line_round(hwnd: HWND) -> usize {
        let mut reported = 0u32;
        // SAFETY: `reported` is a writable u32 of the size passed.
        let asked = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_VISIBLE_FRAME_BORDER_THICKNESS,
                (&mut reported as *mut u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        // SAFETY: these queries only read the state of the window.
        let (style, maximized) =
            unsafe { (GetWindowLongPtrW(hwnd, GWL_STYLE), IsZoomed(hwnd).as_bool()) };
        frame_line(style as u32, maximized, asked.is_ok().then_some(reported))
    }

    pub(super) fn capture_window(
        hwnd: isize,
        process_id: u32,
    ) -> Result<CapturedImage, PlatformError> {
        let _dpi_guard = DpiAwarenessGuard::per_monitor_v2();
        let hwnd = HWND(hwnd as *mut c_void);
        let mut owner = 0u32;
        // SAFETY: these queries accept any value and report a handle that names
        // no window.
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() {
                return Err(PlatformError::WindowClosed);
            }
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            if owner != process_id {
                return Err(PlatformError::WindowClosed);
            }
            if IsIconic(hwnd).as_bool() {
                return Err(PlatformError::WindowMinimized);
            }
            // Asking a hung window to draw itself would hang Owl with it.
            if IsHungAppWindow(hwnd).as_bool() {
                return Err(PlatformError::WindowNotResponding);
            }
        }
        let mut whole = RECT::default();
        // SAFETY: `whole` is a writable RECT.
        unsafe { GetWindowRect(hwnd, &mut whole) }.map_err(|_| PlatformError::WindowClosed)?;
        let whole = rect(whole);
        let mut seen = RECT::default();
        // SAFETY: `seen` is a writable RECT of the size passed.
        let frame = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut seen as *mut RECT).cast::<c_void>(),
                std::mem::size_of::<RECT>() as u32,
            )
        }
        .map_or(whole, |()| rect(seen));
        let screen = ScreenDc::get()?;
        let picture = render_bitmap(screen.0, whole.width, whole.height, |memory| {
            // SAFETY: the window was checked above and `memory` is valid.
            let drawn =
                unsafe { PrintWindow(hwnd, memory, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) };
            drawn
                .as_bool()
                .then_some(())
                .ok_or_else(|| PlatformError::Windows("Windows could not draw that window".into()))
        })?;
        let mut picture = crop_to_frame(picture, whole, frame);
        fill_undrawn_edges(&mut picture, line_round(hwnd));
        Ok(picture)
    }

    pub(super) fn window_icon(icon_handle: isize) -> Option<CapturedImage> {
        let icon = HICON(icon_handle as *mut c_void);
        let screen = ScreenDc::get().ok()?;
        let over = |background: ROP_CODE| {
            render_bitmap(screen.0, ICON_SIDE, ICON_SIDE, |memory| {
                // SAFETY: `memory` is valid; DrawIconEx rejects a bad handle.
                unsafe {
                    let _ = PatBlt(memory, 0, 0, ICON_SIDE, ICON_SIDE, background);
                    DrawIconEx(memory, 0, 0, icon, ICON_SIDE, ICON_SIDE, 0, None, DI_NORMAL)
                }
                .map_err(|error| PlatformError::Windows(format!("DrawIconEx failed: {error}")))
            })
            .ok()
        };
        let black = over(BLACKNESS)?;
        let white = over(WHITENESS)?;
        Some(CapturedImage {
            rgba: alpha_from_backgrounds(&black.rgba, &white.rgba),
            ..black
        })
    }
}

/// The visible part of a window, as the window itself draws it. `process_id`
/// is the one the window had when it was listed, as Windows reuses handles.
#[cfg(windows)]
pub fn capture_window(hwnd: isize, process_id: u32) -> Result<CapturedImage, PlatformError> {
    imp::capture_window(hwnd, process_id)
}

#[cfg(not(windows))]
pub fn capture_window(_hwnd: isize, _process_id: u32) -> Result<CapturedImage, PlatformError> {
    Err(PlatformError::Unsupported("window capture"))
}

/// An icon's picture with its transparency, `None` if it cannot be drawn.
#[cfg(windows)]
pub fn window_icon(icon_handle: isize) -> Option<CapturedImage> {
    imp::window_icon(icon_handle)
}

#[cfg(not(windows))]
pub fn window_icon(_icon_handle: isize) -> Option<CapturedImage> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image whose red channel is the pixel index.
    fn numbered(width: u32, height: u32) -> CapturedImage {
        CapturedImage {
            width,
            height,
            rgba: (0..width * height)
                .flat_map(|index| [index as u8, 0, 0, 255])
                .collect(),
        }
    }

    fn reds(image: &CapturedImage) -> Vec<u8> {
        image.rgba.iter().step_by(4).copied().collect()
    }

    #[test]
    fn the_invisible_border_of_a_window_is_cut_off() {
        let window = RectI::new(100, 200, 4, 3);
        let cut = crop_to_frame(numbered(4, 3), window, RectI::new(101, 200, 2, 2));
        assert_eq!((cut.width, cut.height), (2, 2));
        assert_eq!(reds(&cut), [1, 2, 5, 6]);
    }

    #[test]
    fn a_frame_outside_the_window_is_clipped_to_it() {
        let window = RectI::new(0, 0, 2, 2);
        let cut = crop_to_frame(numbered(2, 2), window, RectI::new(-5, 1, 20, 20));
        assert_eq!((cut.width, cut.height), (2, 1));
        assert_eq!(reds(&cut), [2, 3]);
        // A frame that misses the picture altogether leaves it whole.
        let kept = crop_to_frame(numbered(2, 2), window, RectI::new(50, 50, 2, 2));
        assert_eq!((kept.width, kept.height), (2, 2));
    }

    /// A picture from rows of letters: Black, Grey and Red.
    fn drawn(rows: &[&str]) -> CapturedImage {
        CapturedImage {
            width: rows[0].len() as u32,
            height: rows.len() as u32,
            rgba: rows
                .iter()
                .flat_map(|row| row.bytes())
                .flat_map(|letter| match letter {
                    b'B' => [0, 0, 0, 255],
                    b'G' => [243, 243, 243, 255],
                    _ => [220, 30, 30, 255],
                })
                .collect(),
        }
    }

    fn filled(rows: &[&str], line: usize) -> CapturedImage {
        let mut image = drawn(rows);
        fill_undrawn_edges(&mut image, line);
        image
    }

    #[test]
    fn the_frame_line_windows_draws_itself_takes_the_colour_beside_it() {
        // A title bar, then the sides and bottom that came out black.
        let window = ["GGGGGG", "BRRRRB", "BRRRRB", "BRRRRB", "BRRRRB", "BBBBBB"];
        let whole = ["GGGGGG", "RRRRRR", "RRRRRR", "RRRRRR", "RRRRRR", "RRRRRR"];
        assert_eq!(filled(&window, 1), drawn(&whole));
    }

    #[test]
    fn black_that_is_part_of_the_picture_is_left_alone() {
        let dark = ["BBBB", "BBBB", "BBBB", "BBBB"];
        assert_eq!(filled(&dark, 2), drawn(&dark));
        // A black sidebar three pixels wide, and letters that touch an edge.
        let sidebar = ["BBBRRR", "BBBRRR", "BBBRRB", "BBBRRR", "BBBRRR", "BBBRRR"];
        assert_eq!(filled(&sidebar, 2), drawn(&sidebar));
    }

    #[test]
    fn a_line_an_app_draws_along_its_own_edge_is_kept() {
        let underlined = ["RRRR", "RRRR", "RRRR", "BBBB"];
        // A window Windows draws no frame round.
        assert_eq!(filled(&underlined, 0), drawn(&underlined));
        // A line thicker than the frame is the app's own.
        let two_thick = ["RRRR", "RRRR", "BBBB", "BBBB"];
        assert_eq!(filled(&two_thick, 1), drawn(&two_thick));
    }

    #[test]
    fn only_a_window_with_a_frame_that_shows_has_a_line_to_fill() {
        const CAPTION: u32 = 0x00C0_0000;
        const RESIZABLE: u32 = 0x0004_0000;
        const THIN_BORDER: u32 = 0x0080_0000;
        assert_eq!(frame_line(CAPTION, false, Some(1)), 1);
        assert_eq!(frame_line(RESIZABLE, false, Some(2)), 2);
        // Windows reports a thickness for these too, but draws nothing.
        assert_eq!(frame_line(0, false, Some(1)), 0);
        assert_eq!(frame_line(THIN_BORDER, false, Some(1)), 0);
        assert_eq!(frame_line(CAPTION | RESIZABLE, true, Some(1)), 0);
        // Windows 10 cannot say how thick its line is; it is one pixel.
        assert_eq!(frame_line(CAPTION, false, None), 1);
        assert_eq!(frame_line(0, false, None), 0);
    }

    #[test]
    fn transparency_is_read_from_black_and_white_backgrounds() {
        // Opaque red, fully clear, and white at about half strength.
        let on_black = [200, 0, 0, 255, 0, 0, 0, 255, 128, 128, 128, 255];
        let on_white = [200, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255];
        assert_eq!(
            alpha_from_backgrounds(&on_black, &on_white),
            [200, 0, 0, 255, 0, 0, 0, 0, 255, 255, 255, 128]
        );
    }

    #[cfg(windows)]
    mod on_windows {
        use super::*;
        use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::Graphics::Dwm::DwmFlush;
        use windows::Win32::Graphics::Gdi::CreateSolidBrush;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE,
            PeekMessageW, RegisterClassW, SW_SHOWNOACTIVATE, ShowWindow, WNDCLASSW,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        };
        use windows::core::{PCWSTR, w};

        unsafe extern "system" fn plain(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: forwards the arguments Windows passed in.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }

        /// A borderless window filled with one colour.
        fn solid(class: PCWSTR, color: u32, side: i32) -> HWND {
            // SAFETY: the class and window use static strings and `plain`.
            unsafe {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(plain),
                    lpszClassName: class,
                    hbrBackground: CreateSolidBrush(COLORREF(color)),
                    ..Default::default()
                });
                let hwnd = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                    class,
                    w!("Owl test"),
                    WS_POPUP,
                    40,
                    40,
                    side,
                    side,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap();
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                hwnd
            }
        }

        fn settle() {
            for _ in 0..20 {
                let mut message = MSG::default();
                // SAFETY: drains this thread's own message queue.
                unsafe {
                    while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&message);
                    }
                    let _ = DwmFlush();
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }

        #[test]
        fn a_covered_window_is_captured_as_it_draws_itself() {
            let red = solid(w!("OwlTestRed"), 0x0000_00ff, 200);
            let blue = solid(w!("OwlTestBlue"), 0x00ff_0000, 240);
            settle();
            let captured = capture_window(red.0 as isize, std::process::id());
            // SAFETY: both windows were made above on this thread.
            unsafe {
                let _ = DestroyWindow(blue);
                let _ = DestroyWindow(red);
            }
            let captured = captured.unwrap();
            let scale = captured.width as f32 / 200.0;
            assert!((1.0..=3.0).contains(&scale), "{}", captured.width);
            let middle = ((captured.height / 2 * captured.width + captured.width / 2) * 4) as usize;
            assert_eq!(&captured.rgba[middle..middle + 4], [255, 0, 0, 255]);
        }

        #[test]
        fn a_closed_window_is_said_to_have_closed() {
            let gone = solid(w!("OwlTestGone"), 0, 50);
            // SAFETY: the window was made above on this thread.
            unsafe { DestroyWindow(gone).unwrap() };
            let result = capture_window(gone.0 as isize, std::process::id());
            assert!(
                matches!(result, Err(PlatformError::WindowClosed)),
                "{result:?}"
            );
        }

        #[test]
        fn a_handle_reused_by_another_program_is_not_captured() {
            let window = solid(w!("OwlTestOther"), 0, 50);
            let result = capture_window(window.0 as isize, std::process::id() + 1);
            // SAFETY: the window was made above on this thread.
            unsafe { DestroyWindow(window).unwrap() };
            assert!(
                matches!(result, Err(PlatformError::WindowClosed)),
                "{result:?}"
            );
        }

        #[test]
        fn a_system_icon_has_solid_and_clear_pixels() {
            use windows::Win32::UI::WindowsAndMessaging::{IDI_APPLICATION, LoadIconW};
            // SAFETY: loads a built-in icon, which is never freed.
            let icon = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap();
            let picture = window_icon(icon.0 as isize).unwrap();
            assert_eq!((picture.width, picture.height), (32, 32));
            let alphas: Vec<u8> = picture.rgba.iter().skip(3).step_by(4).copied().collect();
            assert!(alphas.contains(&255), "nothing is drawn");
            assert!(alphas.contains(&0), "the background is not clear");
        }
    }
}
