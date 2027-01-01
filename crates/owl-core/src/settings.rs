//! Versioned, validated and atomically persisted preferences.
//!
//! Secrets are intentionally not fields in this file. They belong behind the
//! `CredentialStore` boundary backed by the OS credential vault.

use crate::shortcuts::ShortcutBinding;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;
static SETTINGS_TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("settings I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("settings JSON is invalid: {0}")]
    InvalidJson(String),
    #[error(
        "settings schema version {0} is newer than supported version {SETTINGS_SCHEMA_VERSION}"
    )]
    FutureVersion(u32),
    #[error("settings validation failed: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub schema_version: u32,
    pub general: GeneralSettings,
    pub screenshots: ScreenshotSettings,
    pub quick_access: QuickAccessSettings,
    pub history: HistorySettings,
    pub advanced: AdvancedSettings,
    /// Shortcuts the user changed, laid over the defaults.
    pub shortcuts: Vec<ShortcutBinding>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            general: GeneralSettings::default(),
            screenshots: ScreenshotSettings::default(),
            quick_access: QuickAccessSettings::default(),
            history: HistorySettings::default(),
            advanced: AdvancedSettings::default(),
            shortcuts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub launch_at_login: bool,
    pub show_menu_bar_icon: bool,
    pub hide_desktop_icons_while_capturing: bool,
    pub export_directory: String,
    /// Look for a newer version when Owl starts.
    pub check_for_updates: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            launch_at_login: false,
            show_menu_bar_icon: true,
            hide_desktop_icons_while_capturing: true,
            export_directory: "Pictures/Owl".into(),
            check_for_updates: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenshotSettings {
    pub format: ImageFormat,
    pub include_cursor: bool,
    pub self_timer_seconds: u32,
    pub freeze_screen: bool,
}

impl Default for ScreenshotSettings {
    fn default() -> Self {
        Self {
            format: ImageFormat::Png,
            include_cursor: false,
            self_timer_seconds: 5,
            freeze_screen: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayPosition {
    Left,
    Right,
    ActiveScreen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QuickAccessSettings {
    pub show_after_capture: bool,
    pub position: OverlayPosition,
    pub auto_close_seconds: Option<u32>,
    pub close_after_drag: bool,
}

impl Default for QuickAccessSettings {
    fn default() -> Self {
        Self {
            show_after_capture: true,
            position: OverlayPosition::Left,
            auto_close_seconds: None,
            close_after_drag: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HistorySettings {
    pub retention_days: u32,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self { retention_days: 30 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AdvancedSettings {
    pub ocr_languages: Vec<String>,
    pub keep_line_breaks: bool,
    pub detect_links: bool,
    pub allow_local_url_commands: bool,
}

impl Default for AdvancedSettings {
    fn default() -> Self {
        Self {
            ocr_languages: vec!["auto".into()],
            keep_line_breaks: true,
            detect_links: true,
            allow_local_url_commands: false,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.schema_version != SETTINGS_SCHEMA_VERSION {
            return Err(SettingsError::Validation(format!(
                "expected schema version {SETTINGS_SCHEMA_VERSION}, got {}",
                self.schema_version
            )));
        }
        if self.general.export_directory.trim().is_empty() {
            return Err(SettingsError::Validation(
                "export directory cannot be empty".into(),
            ));
        }
        if !(1..=60).contains(&self.screenshots.self_timer_seconds) {
            return Err(SettingsError::Validation(
                "self timer must be between 1 and 60 seconds".into(),
            ));
        }
        if self.history.retention_days > 3650 {
            return Err(SettingsError::Validation(
                "retention must be at most 3650 days".into(),
            ));
        }
        if let Some(seconds) = self.quick_access.auto_close_seconds {
            if seconds == 0 || seconds > 3600 {
                return Err(SettingsError::Validation(
                    "auto-close must be between 1 and 3600 seconds".into(),
                ));
            }
        }
        if self.advanced.ocr_languages.is_empty()
            || self
                .advanced
                .ocr_languages
                .iter()
                .any(|language| language.trim().is_empty())
        {
            return Err(SettingsError::Validation(
                "at least one OCR language is required".into(),
            ));
        }
        Ok(())
    }

    /// Migrate older JSON shapes to the current schema.
    ///
    /// Version 0 was the early UI-only shape: {schemaVersion:0, launchAtLogin,
    /// showQuickAccess, includeCursor}. Unknown future versions fail closed.
    pub fn from_versioned_json(bytes: &[u8]) -> Result<Self, SettingsError> {
        let value: Value = serde_json::from_slice(bytes)
            .map_err(|error| SettingsError::InvalidJson(error.to_string()))?;
        let version = value
            .get("schemaVersion")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32;
        match version {
            0 => {
                let mut settings = Settings::default();
                if let Some(v) = value.get("launchAtLogin").and_then(Value::as_bool) {
                    settings.general.launch_at_login = v;
                }
                if let Some(v) = value.get("showQuickAccess").and_then(Value::as_bool) {
                    settings.quick_access.show_after_capture = v;
                }
                if let Some(v) = value.get("includeCursor").and_then(Value::as_bool) {
                    settings.screenshots.include_cursor = v;
                }
                settings.validate()?;
                Ok(settings)
            }
            SETTINGS_SCHEMA_VERSION => {
                let settings: Settings = serde_json::from_value(value)
                    .map_err(|error| SettingsError::InvalidJson(error.to_string()))?;
                settings.validate()?;
                Ok(settings)
            }
            future => Err(SettingsError::FutureVersion(future)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadOutcome {
    pub settings: Settings,
    /// Non-empty when the original file was corrupt and defaults were used.
    pub diagnostic: Option<String>,
}

pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<Settings, SettingsError> {
        let bytes = fs::read(&self.path)?;
        Settings::from_versioned_json(&bytes)
    }

    /// User-facing load: missing file starts with defaults; a corrupt file also
    /// returns safe defaults plus a diagnostic so the app remains usable.
    pub fn load_or_recover(&self) -> LoadOutcome {
        match self.load() {
            Ok(settings) => LoadOutcome {
                settings,
                diagnostic: None,
            },
            Err(SettingsError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                LoadOutcome {
                    settings: Settings::default(),
                    diagnostic: None,
                }
            }
            Err(error) => LoadOutcome {
                settings: Settings::default(),
                diagnostic: Some(format!(
                    "Settings could not be loaded; defaults used: {error}"
                )),
            },
        }
    }

    pub fn save(&self, settings: &Settings) -> Result<(), SettingsError> {
        settings.validate()?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(settings)
            .map_err(|error| SettingsError::InvalidJson(error.to_string()))?;
        let seq = SETTINGS_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = self
            .path
            .with_extension(format!("json.{}.{}.tmp", std::process::id(), seq));
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&json)?;
        file.sync_all()?;
        drop(file);
        if let Err(error) = fs::rename(&tmp, &self.path) {
            let _ = fs::remove_file(&tmp);
            return Err(error.into());
        }
        Ok(())
    }

    /// Public settings export deliberately contains no credential material.
    pub fn export_value(settings: &Settings) -> Result<Value, SettingsError> {
        settings.validate()?;
        serde_json::to_value(settings)
            .map_err(|error| SettingsError::InvalidJson(error.to_string()))
    }

    pub fn export_json(settings: &Settings) -> Result<Vec<u8>, SettingsError> {
        settings.validate()?;
        serde_json::to_vec_pretty(settings)
            .map_err(|error| SettingsError::InvalidJson(error.to_string()))
    }

    /// Import validated JSON and persist it atomically. Older v0 input is
    /// migrated; future versions and invalid values are rejected before save.
    pub fn import_json(&self, bytes: &[u8]) -> Result<Settings, SettingsError> {
        let settings = Settings::from_versioned_json(bytes)?;
        self.save(&settings)?;
        Ok(settings)
    }

    pub fn reset(&self) -> Result<Settings, SettingsError> {
        let settings = Settings::default();
        self.save(&settings)?;
        Ok(settings)
    }
}

/// Boundary for secrets (cloud tokens/license keys). Implementations must use
/// the OS credential vault; settings JSON/export must never hold these values.
pub trait CredentialStore {
    type Error: std::error::Error;
    fn set(&self, key: &str, secret: &str) -> Result<(), Self::Error>;
    fn get(&self, key: &str) -> Result<Option<String>, Self::Error>;
    fn delete(&self, key: &str) -> Result<(), Self::Error>;
}

/// In-memory fake for tests only. Not a production credential vault.
pub struct MemoryCredentialStore(std::cell::RefCell<BTreeMap<String, String>>);

impl MemoryCredentialStore {
    pub fn new() -> Self {
        Self(std::cell::RefCell::new(BTreeMap::new()))
    }
}

impl Default for MemoryCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CredentialStore for MemoryCredentialStore {
    type Error = io::Error;
    fn set(&self, key: &str, secret: &str) -> Result<(), io::Error> {
        self.0
            .borrow_mut()
            .insert(key.to_string(), secret.to_string());
        Ok(())
    }
    fn get(&self, key: &str) -> Result<Option<String>, io::Error> {
        Ok(self.0.borrow().get(key).cloned())
    }
    fn delete(&self, key: &str) -> Result<(), io::Error> {
        self.0.borrow_mut().remove(key);
        Ok(())
    }
}

/// Production credential boundary backed by the OS vault
/// (Windows Credential Manager, macOS Keychain, Secret Service on Linux).
pub struct KeyringCredentialStore {
    service: String,
}

impl KeyringCredentialStore {
    pub const DEFAULT_SERVICE: &'static str = "sh.owl.desktop";

    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    pub fn default_service() -> Self {
        Self::new(Self::DEFAULT_SERVICE)
    }

    fn entry(&self, key: &str) -> Result<keyring::Entry, keyring::Error> {
        keyring::Entry::new(&self.service, key)
    }
}

impl CredentialStore for KeyringCredentialStore {
    type Error = keyring::Error;

    fn set(&self, key: &str, secret: &str) -> Result<(), keyring::Error> {
        self.entry(key)?.set_password(secret)
    }

    fn get(&self, key: &str) -> Result<Option<String>, keyring::Error> {
        match self.entry(key)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn delete(&self, key: &str) -> Result<(), keyring::Error> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_tempdir() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-tmp");
        fs::create_dir_all(&base).unwrap();
        tempfile::tempdir_in(base).unwrap()
    }

    #[test]
    fn defaults_and_roundtrip_are_stable() {
        let dir = test_tempdir();
        let store = SettingsStore::new(dir.path().join("settings.json"));
        let default_outcome = store.load_or_recover();
        assert!(default_outcome.diagnostic.is_none());
        assert_eq!(default_outcome.settings, Settings::default());
        let mut settings = Settings::default();
        settings.screenshots.format = ImageFormat::Webp;
        settings.quick_access.auto_close_seconds = Some(20);
        store.save(&settings).unwrap();
        assert_eq!(store.load().unwrap(), settings);
        assert_eq!(store.load_or_recover().settings, settings);
    }

    #[test]
    fn corrupt_settings_fall_back_with_diagnostic() {
        let dir = test_tempdir();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{not-json").unwrap();
        let outcome = SettingsStore::new(path).load_or_recover();
        assert_eq!(outcome.settings, Settings::default());
        assert!(outcome.diagnostic.unwrap().contains("defaults used"));
    }

    #[test]
    fn future_schema_fails_loudly() {
        let result = Settings::from_versioned_json(br#"{"schemaVersion":99}"#);
        assert!(matches!(result, Err(SettingsError::FutureVersion(99))));
    }

    #[test]
    fn migrates_early_v0_preferences() {
        let settings = Settings::from_versioned_json(
            br#"{"schemaVersion":0,"launchAtLogin":true,"showQuickAccess":false,"includeCursor":true}"#,
        ).unwrap();
        assert_eq!(settings.schema_version, 1);
        assert!(settings.general.launch_at_login);
        assert!(!settings.quick_access.show_after_capture);
        assert!(settings.screenshots.include_cursor);
    }

    #[test]
    fn validation_rejects_unusable_values() {
        let mut settings = Settings::default();
        settings.screenshots.self_timer_seconds = 0;
        assert!(matches!(
            settings.validate(),
            Err(SettingsError::Validation(_))
        ));
        settings.screenshots.self_timer_seconds = 5;
        settings.general.export_directory = "   ".into();
        assert!(matches!(
            settings.validate(),
            Err(SettingsError::Validation(_))
        ));
    }

    #[test]
    fn import_export_reset_never_include_credentials() {
        let dir = test_tempdir();
        let store = SettingsStore::new(dir.path().join("settings.json"));
        let mut settings = Settings::default();
        settings.general.launch_at_login = true;
        let exported = SettingsStore::export_json(&settings).unwrap();
        assert!(!String::from_utf8_lossy(&exported).contains("token"));
        let restored = store.import_json(&exported).unwrap();
        assert_eq!(restored, settings);
        assert_eq!(store.reset().unwrap(), Settings::default());
        assert!(store.import_json(br#"{"schemaVersion":99}"#).is_err());
        let memory = MemoryCredentialStore::new();
        memory.set("cloud.token", "not-in-settings").unwrap();
        assert_eq!(
            memory.get("cloud.token").unwrap().as_deref(),
            Some("not-in-settings")
        );
        memory.delete("cloud.token").unwrap();
        assert_eq!(memory.get("cloud.token").unwrap(), None);
    }

    #[test]
    #[ignore = "writes a temporary entry to the OS credential vault"]
    fn os_credential_vault_roundtrip() {
        let store =
            KeyringCredentialStore::new(format!("sh.owl.desktop.test.{}", std::process::id()));
        let key = "credential-roundtrip";
        let _ = store.delete(key);
        assert_eq!(store.get(key).unwrap(), None);
        store.set(key, "local-vault-smoke-secret").unwrap();
        assert_eq!(
            store.get(key).unwrap().as_deref(),
            Some("local-vault-smoke-secret")
        );
        store.delete(key).unwrap();
        assert_eq!(store.get(key).unwrap(), None);
    }
}
