use crate::PlatformError;
use owl_core::geometry::RectI;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowGeometry {
    pub hwnd: isize,
    pub title: String,
    pub class_name: String,
    pub owner_hwnd: Option<isize>,
    pub bounds: RectI,
    pub z_order: u32,
    pub visible: bool,
    pub minimized: bool,
    pub process_id: u32,
    pub icon_handle: Option<isize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCandidate {
    pub geometry: WindowGeometry,
    pub cloaked: bool,
    pub own_process: bool,
    pub tool_window: bool,
}

/// Cheap predicates use only local metadata and must run before title/class/icon
/// queries, which can block on another process's message loop.
pub(crate) fn passes_cheap_filters(
    visible: bool,
    minimized: bool,
    cloaked: bool,
    own_process: bool,
    tool_window: bool,
    bounds: RectI,
) -> bool {
    visible && !minimized && !cloaked && !own_process && !tool_window && !bounds.is_empty()
}

/// Overlays that draw over the screen and let every click through.
pub(crate) fn is_click_through(ex_style: u32) -> bool {
    // WS_EX_TRANSPARENT and WS_EX_LAYERED, which together pass clicks on.
    const BOTH: u32 = 0x0000_0020 | 0x0008_0000;
    ex_style & BOTH == BOTH
}

pub fn is_capturable_window(candidate: &WindowCandidate) -> bool {
    let window = &candidate.geometry;
    passes_cheap_filters(
        window.visible,
        window.minimized,
        candidate.cloaked,
        candidate.own_process,
        candidate.tool_window,
        window.bounds,
    )
}

/// Keep capturable windows in top-to-bottom z-order and assign dense z indices.
pub fn capturable_windows(mut candidates: Vec<WindowCandidate>) -> Vec<WindowGeometry> {
    candidates.sort_by_key(|candidate| candidate.geometry.z_order);
    candidates
        .into_iter()
        .filter(is_capturable_window)
        .enumerate()
        .map(|(z_order, candidate)| {
            let mut geometry = candidate.geometry;
            geometry.z_order = z_order as u32;
            geometry
        })
        .collect()
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Dwm::{
        DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GCLP_HICON, GW_OWNER, GWL_EXSTYLE, GetClassLongPtrW, GetClassNameW, GetWindow,
        GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, ICON_BIG, IsIconic, IsWindowVisible, SMTO_ABORTIFHUNG,
        SendMessageTimeoutW, WM_GETICON, WS_EX_TOOLWINDOW,
    };
    use windows::core::BOOL;

    unsafe extern "system" fn enumerate_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the pointer to the Vec<HWND> created in list_windows.
        let sink = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        sink.push(hwnd);
        BOOL(1)
    }

    fn window_text(hwnd: HWND) -> String {
        // SAFETY: querying the title length is valid for an enumerated HWND.
        let length = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
        if length == 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; length + 1];
        // SAFETY: buffer is writable and large enough for length+1 UTF-16 units.
        let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) }.max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied.min(buffer.len())])
    }

    fn class_name(hwnd: HWND) -> String {
        let mut buffer = [0u16; 256];
        // SAFETY: buffer is valid for writes up to its length.
        let copied = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied.min(buffer.len())])
    }

    fn is_cloaked(hwnd: HWND) -> bool {
        let mut cloaked = 0u32;
        // SAFETY: cloaked is a valid u32 output buffer of the supplied size.
        unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        }
        .is_ok()
            && cloaked != 0
    }

    fn bounds(hwnd: HWND) -> Option<RectI> {
        let mut rect = RECT::default();
        // SAFETY: rect is a valid RECT output buffer.
        let dwm_ok = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut rect as *mut RECT).cast::<c_void>(),
                std::mem::size_of::<RECT>() as u32,
            )
        }
        .is_ok();
        if !dwm_ok {
            // SAFETY: rect is a valid output buffer; fallback handles DWM failure.
            unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
        }
        Some(RectI::new(
            rect.left,
            rect.top,
            rect.right.saturating_sub(rect.left),
            rect.bottom.saturating_sub(rect.top),
        ))
    }

    fn icon_handle(hwnd: HWND) -> Option<isize> {
        let mut result = 0usize;
        // SAFETY: hwnd is valid from enumeration; result is a valid output pointer.
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                windows::Win32::Foundation::WPARAM(ICON_BIG as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut result),
            )
        };
        if sent.0 != 0 && result != 0 {
            return Some(result as isize);
        }
        // SAFETY: thread-safe class metadata query for this hwnd.
        let handle = unsafe { GetClassLongPtrW(hwnd, GCLP_HICON) };
        (handle != 0).then_some(handle as isize)
    }

    pub(super) fn list_windows() -> Result<Vec<WindowGeometry>, PlatformError> {
        let mut handles: Vec<HWND> = Vec::new();
        // SAFETY: callback only appends to the Vec whose pointer is passed in lparam.
        unsafe {
            EnumWindows(
                Some(enumerate_window),
                LPARAM((&mut handles as *mut Vec<HWND>) as isize),
            )
        }
        .map_err(|error| PlatformError::Windows(error.to_string()))?;
        let current_process = std::process::id();
        let mut candidates = Vec::with_capacity(handles.len());
        for (index, hwnd) in handles.into_iter().enumerate() {
            let mut process_id = 0u32;
            // SAFETY: process_id is a valid output pointer.
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process_id)) };
            let own_process = process_id == current_process;
            if own_process {
                continue;
            }
            // SAFETY: hwnd came from EnumWindows.
            let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
            // SAFETY: hwnd came from EnumWindows.
            let minimized = unsafe { IsIconic(hwnd) }.as_bool();
            let cloaked = is_cloaked(hwnd);
            let Some(bounds) = bounds(hwnd) else {
                continue;
            };
            // SAFETY: reading window style bits is valid for an enumerated HWND.
            let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
            let tool_window = style & WS_EX_TOOLWINDOW.0 != 0;
            if is_click_through(style)
                || !passes_cheap_filters(
                    visible,
                    minimized,
                    cloaked,
                    own_process,
                    tool_window,
                    bounds,
                )
            {
                continue;
            }
            // SAFETY: GetWindow returns Err/no owner when there is no owner.
            let owner_hwnd = unsafe { GetWindow(hwnd, GW_OWNER) }
                .ok()
                .map(|owner| owner.0 as isize)
                .filter(|value| *value != 0);
            let candidate = WindowCandidate {
                geometry: WindowGeometry {
                    hwnd: hwnd.0 as isize,
                    title: window_text(hwnd),
                    class_name: class_name(hwnd),
                    owner_hwnd,
                    bounds,
                    z_order: index as u32,
                    visible,
                    minimized,
                    process_id,
                    icon_handle: icon_handle(hwnd),
                },
                cloaked,
                own_process,
                tool_window,
            };
            if is_capturable_window(&candidate) {
                candidates.push(candidate);
            }
        }
        Ok(capturable_windows(candidates))
    }
}

#[cfg(windows)]
pub fn list_windows() -> Result<Vec<WindowGeometry>, PlatformError> {
    imp::list_windows()
}

#[cfg(not(windows))]
pub fn list_windows() -> Result<Vec<WindowGeometry>, PlatformError> {
    Err(PlatformError::Unsupported("window enumeration"))
}
