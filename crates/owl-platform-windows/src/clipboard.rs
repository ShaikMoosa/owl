//! Put a captured image on the Windows clipboard (SMO-366).
use crate::PlatformError;

#[cfg(windows)]
mod imp {
    use super::PlatformError;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::core::w;

    const CF_DIBV5: u32 = 17;

    fn windows_error(error: windows::core::Error) -> PlatformError {
        PlatformError::Windows(format!("clipboard: {error}"))
    }

    struct OpenedClipboard;
    impl Drop for OpenedClipboard {
        fn drop(&mut self) {
            // SAFETY: this value exists only after OpenClipboard succeeded.
            let _ = unsafe { CloseClipboard() };
        }
    }

    fn set(format: u32, bytes: &[u8]) -> Result<(), PlatformError> {
        // SAFETY: the allocation is locked before the copy of exactly
        // `bytes.len()` bytes, and unlocked before ownership is handed over.
        // It is freed here only if the clipboard did not take it.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(windows_error)?;
            let target = GlobalLock(memory) as *mut u8;
            if target.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(PlatformError::Windows(
                    "clipboard: could not lock memory".into(),
                ));
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
            let _ = GlobalUnlock(memory);
            if let Err(error) = SetClipboardData(format, Some(HANDLE(memory.0))) {
                let _ = GlobalFree(Some(memory));
                return Err(windows_error(error));
            }
        }
        Ok(())
    }

    /// Replace the clipboard with the image as CF_DIBV5 and as PNG.
    /// `owner` is a window handle: Windows rejects data without an owner.
    pub fn copy_image(owner: isize, dib_v5: &[u8], png: &[u8]) -> Result<(), PlatformError> {
        // SAFETY: a stale or zero handle makes OpenClipboard fail or leaves the
        // clipboard ownerless, both reported as errors by the calls below.
        unsafe { OpenClipboard(Some(HWND(owner as *mut c_void))) }.map_err(windows_error)?;
        let _open = OpenedClipboard;
        // SAFETY: the clipboard is open on this thread.
        unsafe { EmptyClipboard() }.map_err(windows_error)?;
        set(CF_DIBV5, dib_v5)?;
        // SAFETY: the name is a static nul-terminated string.
        let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        if png_format != 0 {
            set(png_format, png)?;
        }
        Ok(())
    }
}

#[cfg(windows)]
pub use imp::copy_image;

#[cfg(not(windows))]
pub fn copy_image(_owner: isize, _dib_v5: &[u8], _png: &[u8]) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported("clipboard"))
}
