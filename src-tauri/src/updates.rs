//! Finding and installing newer versions of Owl (SMO-457).
//!
//! The webview reaches this only through the commands below: the updater plugin
//! itself is not granted to any window. A download is installed only when it is
//! signed with the key whose public half is built into this app.

use crate::editor;
use owl_core::settings::SettingsStore;
use serde::Serialize;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

const NOT_CONFIGURED: &str = "This build of Owl cannot update itself.";

/// The version the last check found, kept for installing it.
#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

impl Pending {
    fn found(&self) -> MutexGuard<'_, Option<Update>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettings {
    current_version: String,
    configured: bool,
    check_automatically: bool,
}

#[derive(Serialize)]
pub struct AvailableUpdate {
    version: String,
    notes: Option<String>,
}

/// A build without a public key could verify nothing, so it offers no updates.
fn has_public_key(updater: Option<&serde_json::Value>) -> bool {
    updater
        .and_then(|config| config.get("pubkey"))
        .and_then(serde_json::Value::as_str)
        .is_some_and(|key| !key.trim().is_empty())
}

fn configured(app: &AppHandle) -> bool {
    has_public_key(app.config().plugins.0.get("updater"))
}

fn describe(app: &AppHandle, store: &SettingsStore) -> UpdateSettings {
    UpdateSettings {
        current_version: app.package_info().version.to_string(),
        configured: configured(app),
        check_automatically: store.load_or_recover().settings.general.check_for_updates,
    }
}

// Not async: on the main thread, like the other settings commands, so two
// changes to the settings file cannot overlap.
#[tauri::command]
pub fn update_settings(app: AppHandle, store: State<'_, SettingsStore>) -> UpdateSettings {
    describe(&app, &store)
}

#[tauri::command]
pub fn set_update_check(
    app: AppHandle,
    store: State<'_, SettingsStore>,
    automatic: bool,
) -> Result<UpdateSettings, String> {
    let mut settings = store.load_or_recover().settings;
    settings.general.check_for_updates = automatic;
    store.save(&settings).map_err(|error| error.to_string())?;
    Ok(describe(&app, &store))
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<Option<AvailableUpdate>, String> {
    if !configured(&app) {
        return Err(NOT_CONFIGURED.into());
    }
    let failed =
        |error: tauri_plugin_updater::Error| format!("Could not check for updates: {error}");
    let exiting = app.clone();
    let found = app
        .updater_builder()
        // Installing ends the process without the usual shutdown.
        .on_before_exit(move || exiting.cleanup_before_exit())
        .build()
        .map_err(failed)?
        .check()
        .await
        .map_err(failed)?;
    let offered = found.as_ref().map(|update| AvailableUpdate {
        version: update.version.clone(),
        notes: update.body.clone(),
    });
    *app.state::<Pending>().found() = found;
    Ok(offered)
}

/// Installing ends Owl without asking the editors, and unsaved work with it.
fn keep_unsaved_work(app: &AppHandle) -> Result<(), String> {
    if editor::any_open(app) {
        return Err("Close the Annotate windows first, so nothing unsaved is lost.".into());
    }
    Ok(())
}

/// Download the offered version and run its installer. On Windows the installer
/// ends this process and starts the new one.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    keep_unsaved_work(&app)?;
    let update = app
        .state::<Pending>()
        .found()
        .clone()
        .ok_or("Check for updates first.")?;
    let failed =
        |error: tauri_plugin_updater::Error| format!("Could not install the update: {error}");
    let installer = update.download(|_, _| {}, || {}).await.map_err(failed)?;
    // A capture may have been opened in Annotate while it downloaded.
    keep_unsaved_work(&app)?;
    update.install(installer).map_err(failed)?;
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_build_with_a_public_key_offers_updates() {
        assert!(!has_public_key(None));
        assert!(!has_public_key(Some(&json!({}))));
        assert!(!has_public_key(Some(&json!({ "pubkey": "  " }))));
        assert!(has_public_key(Some(&json!({ "pubkey": "dW50cnVzdGVk" }))));
    }
}
