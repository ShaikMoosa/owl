use crate::PlatformError;
use owl_core::geometry::{Dpi, MonitorGeometry};

#[cfg(windows)]
mod imp {
    use super::*;
    use owl_core::geometry::RectI;
    use std::mem::size_of;
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW,
        GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
    use windows::core::{BOOL, PCWSTR};

    struct MonitorSink {
        monitors: Vec<MonitorGeometry>,
    }

    unsafe extern "system" fn enumerate_monitor(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _clip: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        // SAFETY: lparam points to the stack-owned MonitorSink in list_monitors.
        let sink = unsafe { &mut *(lparam.0 as *mut MonitorSink) };
        if let Some(geometry) = monitor_geometry(hmonitor) {
            sink.monitors.push(geometry);
        }
        BOOL(1)
    }

    fn monitor_geometry(hmonitor: HMONITOR) -> Option<MonitorGeometry> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: info is properly sized and writable for MONITORINFOEXW.
        if !unsafe {
            GetMonitorInfoW(
                hmonitor,
                (&mut info as *mut MONITORINFOEXW)
                    .cast::<windows::Win32::Graphics::Gdi::MONITORINFO>(),
            )
        }
        .as_bool()
        {
            return None;
        }
        let device_len = info
            .szDevice
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(info.szDevice.len());
        let device_name = String::from_utf16_lossy(&info.szDevice[..device_len]);
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        // SAFETY: dpi pointers are valid; failure falls back to 96 DPI.
        if unsafe { GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_err()
            || dpi_x == 0
            || dpi_y == 0
        {
            dpi_x = 96;
            dpi_y = 96;
        }
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: szDevice is null-terminated per GetMonitorInfoW and mode is sized.
        let refresh_hz = if unsafe {
            EnumDisplaySettingsW(
                PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
        }
        .as_bool()
            && mode.dmDisplayFrequency > 1
        {
            Some(mode.dmDisplayFrequency)
        } else {
            None
        };
        let r = info.monitorInfo.rcMonitor;
        let w = info.monitorInfo.rcWork;
        Some(MonitorGeometry {
            id: format!("win:{device_name}"),
            device_name,
            bounds: RectI::new(r.left, r.top, r.right - r.left, r.bottom - r.top),
            work_area: RectI::new(w.left, w.top, w.right - w.left, w.bottom - w.top),
            dpi: Dpi::new(dpi_x, dpi_y),
            refresh_hz,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        })
    }

    pub(super) fn list_monitors() -> Result<Vec<MonitorGeometry>, PlatformError> {
        let mut sink = MonitorSink {
            monitors: Vec::new(),
        };
        // SAFETY: callback receives the sink pointer and only mutates it synchronously.
        let ok = unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(enumerate_monitor),
                LPARAM((&mut sink as *mut MonitorSink) as isize),
            )
        };
        if !ok.as_bool() {
            return Err(PlatformError::Windows(
                "EnumDisplayMonitors returned failure".into(),
            ));
        }
        if sink.monitors.is_empty() {
            return Err(PlatformError::NoMonitors);
        }
        Ok(sink.monitors)
    }
}

#[cfg(windows)]
pub fn list_monitors() -> Result<Vec<MonitorGeometry>, PlatformError> {
    imp::list_monitors()
}

#[cfg(not(windows))]
pub fn list_monitors() -> Result<Vec<MonitorGeometry>, PlatformError> {
    Err(PlatformError::Unsupported("monitor enumeration"))
}
