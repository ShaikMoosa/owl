//! Windows platform snapshots for monitors and top-level windows.
//!
//! Coordinate math lives in `owl-core::geometry`; this crate only queries the
//! OS and returns plain serializable values.

pub mod capture;
pub mod clipboard;
mod monitors;
pub mod ocr;
mod window_capture;
mod windows;

#[cfg(windows)]
pub use capture::disable_window_transitions;
pub use capture::{
    CaptureOptions, CapturedImage, MAX_CAPTURE_PIXELS, capture_display,
    capture_display_with_options, convert_bgra_top_down,
};
pub use monitors::list_monitors;
pub use ocr::WindowsOcr;
use thiserror::Error;
pub use window_capture::{capture_window, window_icon};
pub use windows::{
    WindowCandidate, WindowGeometry, capturable_windows, is_capturable_window, list_windows,
};

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("this platform operation is only available on Windows: {0}")]
    Unsupported(&'static str),
    #[error("no active monitors were reported by the operating system")]
    NoMonitors,
    #[error("Windows platform error: {0}")]
    Windows(String),
    #[error("display was not found: {0}")]
    DisplayNotFound(String),
    #[error("display capture {width}x{height} exceeds the pixel budget")]
    CaptureTooLarge { width: u32, height: u32 },
    #[error("could not allocate display capture buffer: {0}")]
    CaptureAllocation(String),
    #[error("That window has closed")]
    WindowClosed,
    #[error("That window is minimised")]
    WindowMinimized,
    #[error("That window is not responding")]
    WindowNotResponding,
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::geometry::{PointI, RectI};

    fn fixture(title: &str, z_order: u32) -> WindowCandidate {
        WindowCandidate {
            geometry: WindowGeometry {
                hwnd: 100 + z_order as isize,
                title: title.into(),
                class_name: "Chrome_WidgetWin_1".into(),
                owner_hwnd: None,
                bounds: RectI::new(z_order as i32 * 10, 0, 800, 600),
                z_order,
                visible: true,
                minimized: false,
                process_id: 500 + z_order,
                icon_handle: Some(7),
            },
            cloaked: false,
            own_process: false,
            tool_window: false,
        }
    }

    #[test]
    fn filters_invisible_minimized_self_and_cloaked() {
        assert!(is_capturable_window(&fixture("Editor", 0)));
        let mut candidate = fixture("Editor", 0);
        candidate.geometry.visible = false;
        assert!(!is_capturable_window(&candidate));
        candidate.geometry.visible = true;
        candidate.geometry.minimized = true;
        assert!(!is_capturable_window(&candidate));
        candidate.geometry.minimized = false;
        candidate.own_process = true;
        assert!(!is_capturable_window(&candidate));
        candidate.own_process = false;
        candidate.cloaked = true;
        assert!(!is_capturable_window(&candidate));
        candidate.cloaked = false;
        candidate.tool_window = true;
        assert!(!is_capturable_window(&candidate));
        candidate.tool_window = false;
        candidate.geometry.bounds.width = 0;
        assert!(!is_capturable_window(&candidate));
    }

    #[test]
    fn keeps_visible_occluded_windows_in_z_order() {
        let first = fixture("First", 0);
        let occluded = fixture("Occluded", 1);
        let hidden = {
            let mut value = fixture("Hidden", 2);
            value.geometry.visible = false;
            value
        };
        let windows = capturable_windows(vec![occluded.clone(), hidden, first]);
        assert_eq!(
            windows.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(),
            vec!["First", "Occluded"]
        );
        assert_eq!(
            windows.iter().map(|w| w.z_order).collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert!(
            windows
                .iter()
                .all(|w| w.bounds.contains(PointI::new(w.bounds.x, w.bounds.y)))
        );
    }

    #[test]
    fn cheap_filters_reject_windows_before_metadata_queries() {
        let bounds = RectI::new(0, 0, 800, 600);
        assert!(crate::windows::passes_cheap_filters(
            true, false, false, false, false, bounds
        ));
        assert!(!crate::windows::passes_cheap_filters(
            false, false, false, false, false, bounds
        ));
        assert!(!crate::windows::passes_cheap_filters(
            true, true, false, false, false, bounds
        ));
        assert!(!crate::windows::passes_cheap_filters(
            true, false, true, false, false, bounds
        ));
        assert!(!crate::windows::passes_cheap_filters(
            true, false, false, true, false, bounds
        ));
        assert!(!crate::windows::passes_cheap_filters(
            true, false, false, false, true, bounds
        ));
        assert!(!crate::windows::passes_cheap_filters(
            true,
            false,
            false,
            false,
            false,
            RectI::new(0, 0, 0, 1)
        ));
    }

    #[test]
    fn a_see_through_overlay_that_passes_clicks_on_is_not_a_window_to_pick() {
        use crate::windows::is_click_through;
        const TRANSPARENT: u32 = 0x20;
        const LAYERED: u32 = 0x0008_0000;
        assert!(is_click_through(TRANSPARENT | LAYERED));
        assert!(!is_click_through(LAYERED));
        assert!(!is_click_through(TRANSPARENT));
        assert!(!is_click_through(0));
    }

    #[cfg(windows)]
    #[test]
    fn enumerates_at_least_one_monitor() {
        let monitors = list_monitors().unwrap();
        assert!(!monitors.is_empty());
        assert!(
            monitors
                .iter()
                .all(|m| !m.bounds.is_empty() && m.dpi.x >= 96)
        );
        assert!(monitors.iter().any(|m| m.primary));
    }

    #[cfg(windows)]
    #[test]
    fn window_rectangles_are_nonempty() {
        for window in list_windows().unwrap() {
            assert!(!window.bounds.is_empty());
            assert!(window.visible && !window.minimized);
            assert!(window.process_id != std::process::id());
        }
    }
}
