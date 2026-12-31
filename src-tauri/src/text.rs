//! Capture Text: read an area or a saved capture and copy what it says
//! (SMO-377). Nothing read here is written to disk or added to History.

use crate::area::{AreaSession, Selection};
use crate::capture_ipc::{blob_root, read_png_blocking};
use owl_core::codec::{OutputFormat, RawImage, decode_still};
use owl_core::ocr::{Recognition, TextLine, assemble, find_links, read_text};
use owl_core::settings::{AdvancedSettings, SettingsStore};
use owl_platform_windows::{MAX_CAPTURE_PIXELS, WindowsOcr, clipboard};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextResult {
    text: String,
    /// Where each line is, in the pixels that were read.
    lines: Vec<TextLine>,
    language: String,
    links: Vec<String>,
    /// Set when the text was read but could not be put on the clipboard.
    copy_error: Option<String>,
}

fn describe(read: Recognition, settings: &AdvancedSettings) -> TextResult {
    let text = assemble(&read.lines, settings.keep_line_breaks, &read.language);
    let links = if settings.detect_links {
        find_links(&text)
    } else {
        Vec::new()
    };
    TextResult {
        text,
        links,
        lines: read.lines,
        language: read.language,
        copy_error: None,
    }
}

/// The window that asked, which Windows needs to own the clipboard.
fn handle(window: &WebviewWindow) -> Result<isize, String> {
    #[cfg(windows)]
    return Ok(window.hwnd().map_err(|error| error.to_string())?.0 as isize);
    #[cfg(not(windows))]
    {
        let _ = window;
        Ok(0)
    }
}

/// Read `image` off the main thread and copy what it says.
async fn read_and_copy(
    owner: isize,
    settings: AdvancedSettings,
    image: impl FnOnce() -> Result<RawImage, String> + Send + 'static,
) -> Result<TextResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let read = read_text(&WindowsOcr, &image()?, &settings.ocr_languages)
            .map_err(|error| error.to_string())?;
        let mut found = describe(read, &settings);
        // Nothing read means the clipboard keeps what it had.
        if !found.text.is_empty() {
            found.copy_error = clipboard::copy_text(owner, &found.text)
                .err()
                .map(|error| error.to_string());
        }
        Ok(found)
    })
    .await
    .map_err(|error| format!("text recognition task failed: {error}"))?
}

fn advanced(store: &SettingsStore) -> AdvancedSettings {
    store.load_or_recover().settings.advanced
}

/// Read part of the frozen display, leaving the overlay open for another try.
#[tauri::command]
pub async fn read_area_text(
    window: WebviewWindow,
    session: State<'_, AreaSession>,
    store: State<'_, SettingsStore>,
    selection: Selection,
) -> Result<TextResult, String> {
    let cut = session.cut(selection)?;
    read_and_copy(handle(&window)?, advanced(&store), move || {
        RawImage::new(cut.width, cut.height, cut.rgba).map_err(|error| error.to_string())
    })
    .await
}

/// Read a capture that is already saved.
#[tauri::command]
pub async fn read_capture_text(
    window: WebviewWindow,
    app: AppHandle,
    output_hash: String,
) -> Result<TextResult, String> {
    let root = blob_root(&app)?;
    let settings = advanced(&app.state::<SettingsStore>());
    read_and_copy(handle(&window)?, settings, move || {
        let png = read_png_blocking(root, output_hash)?;
        let still = decode_still(&png, OutputFormat::Png, MAX_CAPTURE_PIXELS)
            .map_err(|error| error.to_string())?;
        RawImage::new(still.width, still.height, still.rgba).map_err(|error| error.to_string())
    })
    .await
}

/// Put text the user has read, or edited, on the clipboard.
#[tauri::command]
pub async fn copy_text(window: WebviewWindow, text: String) -> Result<(), String> {
    let owner = handle(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        clipboard::copy_text(owner, &text).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("copy task failed: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::ocr::TextBox;

    fn read() -> Recognition {
        let line = |text: &str| TextLine {
            text: text.into(),
            bounds: TextBox::default(),
            confidence: None,
        };
        Recognition {
            lines: vec![line("Docs at"), line("https://owl.example")],
            language: "en-GB".into(),
        }
    }

    #[test]
    fn the_saved_settings_decide_line_breaks_and_links() {
        let mut settings = AdvancedSettings::default();
        let found = describe(read(), &settings);
        assert_eq!(found.text, "Docs at\nhttps://owl.example");
        assert_eq!(found.links, ["https://owl.example"]);
        settings.keep_line_breaks = false;
        settings.detect_links = false;
        let found = describe(read(), &settings);
        assert_eq!(found.text, "Docs at https://owl.example");
        assert!(found.links.is_empty());
        assert_eq!(found.lines.len(), 2);
    }
}
