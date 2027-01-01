//! Capture Text: read an area or a saved capture and copy what it says
//! (SMO-377). Nothing read here is written to disk or added to History.

use crate::area::{AreaSession, Selection};
use crate::capture_ipc::{blob_root, read_png_blocking};
use owl_core::codec::{OutputFormat, RawImage, decode_still};
use owl_core::ocr::{Recognition, TextLine, assemble, find_links, read_text};
use owl_core::settings::{AdvancedSettings, SettingsStore};
use owl_platform_windows::{MAX_CAPTURE_PIXELS, WindowsOcr, clipboard};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Manager, State, WebviewWindow};

const REPLACED: &str = "Not copied: something newer was copied.";

/// Which request for the clipboard is the newest, so that a slower, older read
/// cannot write over it.
#[derive(Default, Clone)]
pub struct CopyOrder(Arc<Mutex<u64>>);

impl CopyOrder {
    fn newest(&self) -> MutexGuard<'_, u64> {
        // A count cannot be left half changed.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn claim(&self) -> u64 {
        let mut newest = self.newest();
        *newest += 1;
        *newest
    }

    /// Run `copy` unless something newer has asked for the clipboard since
    /// `ticket`, and say why nothing was copied, if nothing was. The count is
    /// held meanwhile, so a newer copy cannot slip in between.
    fn copy_if_newest(
        &self,
        ticket: u64,
        copy: impl FnOnce() -> Result<(), String>,
    ) -> Option<String> {
        let newest = self.newest();
        if *newest != ticket {
            return Some(REPLACED.into());
        }
        copy().err()
    }

    /// Ask for the clipboard now, for a copy that is made later.
    pub(crate) fn request(&self) -> CopyRequest {
        CopyRequest {
            order: self.clone(),
            ticket: self.claim(),
        }
    }
}

/// A copy that has been asked for but not yet made.
pub(crate) struct CopyRequest {
    order: CopyOrder,
    ticket: u64,
}

impl CopyRequest {
    /// Run `copy` unless something newer has been asked for since.
    pub(crate) fn copy(self, copy: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        self.order
            .copy_if_newest(self.ticket, copy)
            .map_or(Ok(()), Err)
    }
}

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

/// How text is read, for the Settings page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextOptions {
    /// "auto", or one of `languages`.
    language: String,
    /// The languages Windows can read here.
    languages: Vec<String>,
    keep_line_breaks: bool,
    detect_links: bool,
}

/// The settings the user changed; the rest stay as they are.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct TextOptionsChange {
    language: Option<String>,
    keep_line_breaks: Option<bool>,
    detect_links: Option<bool>,
}

fn options(settings: &AdvancedSettings, languages: Vec<String>) -> TextOptions {
    TextOptions {
        language: settings
            .ocr_languages
            .first()
            .cloned()
            .unwrap_or_else(|| "auto".into()),
        languages,
        keep_line_breaks: settings.keep_line_breaks,
        detect_links: settings.detect_links,
    }
}

fn change_options(
    store: &SettingsStore,
    change: TextOptionsChange,
    installed: &[String],
) -> Result<AdvancedSettings, String> {
    let mut settings = store.load_or_recover().settings;
    if let Some(language) = change.language {
        if language != "auto" && !installed.contains(&language) {
            return Err(format!("Windows cannot read {language} here"));
        }
        settings.advanced.ocr_languages = vec![language];
    }
    if let Some(keep) = change.keep_line_breaks {
        settings.advanced.keep_line_breaks = keep;
    }
    if let Some(detect) = change.detect_links {
        settings.advanced.detect_links = detect;
    }
    store.save(&settings).map_err(|error| error.to_string())?;
    Ok(settings.advanced)
}

// Not async: on the main thread, like the shortcut commands, so two changes to
// the settings file cannot overlap.
#[tauri::command]
pub fn text_settings(store: State<'_, SettingsStore>) -> TextOptions {
    options(&advanced(&store), WindowsOcr::installed_languages())
}

#[tauri::command]
pub fn set_text_settings(
    store: State<'_, SettingsStore>,
    change: TextOptionsChange,
) -> Result<TextOptions, String> {
    let installed = WindowsOcr::installed_languages();
    let saved = change_options(&store, change, &installed)?;
    Ok(options(&saved, installed))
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
    order: CopyOrder,
    settings: AdvancedSettings,
    image: impl FnOnce() -> Result<RawImage, String> + Send + 'static,
) -> Result<TextResult, String> {
    // Claimed when asked, not when the reading is done.
    let ticket = order.claim();
    tauri::async_runtime::spawn_blocking(move || {
        let read = read_text(&WindowsOcr, &image()?, &settings.ocr_languages)
            .map_err(|error| error.to_string())?;
        let mut found = describe(read, &settings);
        // Nothing read means the clipboard keeps what it had.
        if !found.text.is_empty() {
            found.copy_error = order.copy_if_newest(ticket, || {
                clipboard::copy_text(owner, &found.text).map_err(|error| error.to_string())
            });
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
    order: State<'_, CopyOrder>,
    selection: Selection,
) -> Result<TextResult, String> {
    let cut = session.cut(selection)?;
    session.reading_text();
    let order = order.inner().clone();
    read_and_copy(handle(&window)?, order, advanced(&store), move || {
        RawImage::new(cut.width, cut.height, cut.rgba).map_err(|error| error.to_string())
    })
    .await
}

/// Read the picture `png` gives, off the main thread, and copy what it says.
pub(crate) async fn read_png_and_copy(
    window: &WebviewWindow,
    app: &AppHandle,
    png: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
) -> Result<TextResult, String> {
    let settings = advanced(&app.state::<SettingsStore>());
    let order = app.state::<CopyOrder>().inner().clone();
    read_and_copy(handle(window)?, order, settings, move || {
        let still = decode_still(&png()?, OutputFormat::Png, MAX_CAPTURE_PIXELS)
            .map_err(|error| error.to_string())?;
        RawImage::new(still.width, still.height, still.rgba).map_err(|error| error.to_string())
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
    read_png_and_copy(&window, &app, move || read_png_blocking(root, output_hash)).await
}

/// Put text the user has read, or edited, on the clipboard.
#[tauri::command]
pub async fn copy_text(
    window: WebviewWindow,
    order: State<'_, CopyOrder>,
    text: String,
) -> Result<(), String> {
    let owner = handle(&window)?;
    // A read still running must not replace what was just asked for.
    let request = order.request();
    tauri::async_runtime::spawn_blocking(move || {
        request.copy(|| clipboard::copy_text(owner, &text).map_err(|error| error.to_string()))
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

    fn store() -> (tempfile::TempDir, SettingsStore) {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-text");
        std::fs::create_dir_all(&base).unwrap();
        let folder = tempfile::tempdir_in(base).unwrap();
        let store = SettingsStore::new(folder.path().join("settings.json"));
        (folder, store)
    }

    fn installed() -> Vec<String> {
        vec!["en-GB".into(), "de-DE".into()]
    }

    #[test]
    fn changing_a_text_setting_leaves_the_others_alone() {
        let (_folder, store) = store();
        let mut before = store.load_or_recover().settings;
        before.history.retention_days = 7;
        store.save(&before).unwrap();
        let change = TextOptionsChange {
            detect_links: Some(false),
            ..TextOptionsChange::default()
        };
        let saved = change_options(&store, change, &installed()).unwrap();
        let mut expected = before;
        expected.advanced.detect_links = false;
        assert_eq!(store.load_or_recover().settings, expected);
        let shown = options(&saved, installed());
        assert_eq!(shown.language, "auto");
        assert!(shown.keep_line_breaks && !shown.detect_links);
    }

    #[test]
    fn only_a_language_windows_has_can_be_chosen() {
        let (_folder, store) = store();
        let choose = |tag: &str| TextOptionsChange {
            language: Some(tag.into()),
            ..TextOptionsChange::default()
        };
        assert!(change_options(&store, choose("zu-ZA"), &installed()).is_err());
        let kept = store.load_or_recover().settings.advanced.ocr_languages;
        assert_eq!(kept, ["auto"]);
        let saved = change_options(&store, choose("de-DE"), &installed()).unwrap();
        assert_eq!(saved.ocr_languages, ["de-DE"]);
        assert!(change_options(&store, choose("auto"), &[]).is_ok());
    }

    #[test]
    fn an_older_read_cannot_write_over_a_newer_one() {
        let order = CopyOrder::default();
        let mut clipboard = Vec::new();
        let slow = order.claim();
        let quick = order.claim();
        let copied = order.copy_if_newest(quick, || {
            clipboard.push("new");
            Ok(())
        });
        assert_eq!(copied, None);
        let refused = order.copy_if_newest(slow, || {
            clipboard.push("old");
            Ok(())
        });
        assert_eq!(refused.as_deref(), Some(REPLACED));
        assert_eq!(clipboard, ["new"]);
    }

    #[test]
    fn copying_an_image_counts_as_the_newer_copy() {
        let order = CopyOrder::default();
        let mut clipboard = Vec::new();
        let read = order.claim();
        let image = order.request();
        image
            .copy(|| {
                clipboard.push("image");
                Ok(())
            })
            .unwrap();
        let refused = order.copy_if_newest(read, || {
            clipboard.push("text");
            Ok(())
        });
        assert_eq!(refused.as_deref(), Some(REPLACED));
        // Nor does a slow image copy replace something asked for after it.
        let slow = order.request();
        order.request();
        let refused = slow.copy(|| {
            clipboard.push("old image");
            Ok(())
        });
        assert_eq!(refused, Err(REPLACED.into()));
        assert_eq!(clipboard, ["image"]);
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
