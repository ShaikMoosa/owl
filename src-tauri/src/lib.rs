//! Tauri host boundary for Owl.
//!
//! The renderer never receives filesystem or shell access by default. Commands
//! are validated against the shared `owl-core` vocabulary before dispatch.

use owl_core::actions::{
    ActionCategory, ActionDescriptor, DispatchError, find, registry, validate_action,
};
use owl_core::deep_link::{DeepLinkPolicy, DeepLinkRequest, parse_deep_link};
use owl_core::settings::{LoadOutcome, Settings, SettingsStore};
use owl_core::shortcuts::{Accelerator, ShortcutBinding, default_bindings, validate_bindings};
use std::collections::BTreeMap;
use std::sync::Mutex;
use tauri::menu::{MenuBuilder, MenuItem, MenuItemBuilder, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

mod capture_ipc;
mod capture_service;
mod media_ipc;

#[derive(Default)]
struct ShortcutRuntimeState {
    active: Mutex<BTreeMap<String, String>>,
    routes: Mutex<Vec<(Shortcut, String)>>,
}

#[tauri::command]
fn list_actions() -> Vec<ActionDescriptor> {
    registry().to_vec()
}

#[tauri::command]
fn describe_action(id: String) -> Result<ActionDescriptor, String> {
    validate_action(&id)
        .cloned()
        .map_err(|error: DispatchError| error.to_string())
}

#[tauri::command]
async fn list_monitors() -> Result<Vec<owl_core::geometry::MonitorGeometry>, String> {
    tauri::async_runtime::spawn_blocking(owl_platform_windows::list_monitors)
        .await
        .map_err(|error| format!("monitor enumeration task failed: {error}"))?
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn list_windows() -> Result<Vec<owl_platform_windows::WindowGeometry>, String> {
    tauri::async_runtime::spawn_blocking(owl_platform_windows::list_windows)
        .await
        .map_err(|error| format!("window enumeration task failed: {error}"))?
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn shortcut_defaults() -> Vec<ShortcutBinding> {
    default_bindings()
}

#[tauri::command]
fn active_shortcuts(state: tauri::State<'_, ShortcutRuntimeState>) -> BTreeMap<String, String> {
    state
        .active
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default()
}

/// Replace all registered shortcuts. Conflicts are human-readable and roll
/// back to the previous working set.
#[tauri::command]
fn apply_shortcuts(
    app: AppHandle,
    state: tauri::State<'_, ShortcutRuntimeState>,
    bindings: Vec<ShortcutBinding>,
) -> Result<(), String> {
    install_shortcuts(&app, &state, &bindings).map_err(|error| error.to_string())
}

#[tauri::command]
fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|error| format!("Could not change launch-at-login: {error}"))?;
    manager
        .is_enabled()
        .map_err(|error| format!("Could not read launch-at-login state: {error}"))
}

#[tauri::command]
fn load_settings(store: tauri::State<'_, SettingsStore>) -> LoadOutcome {
    store.load_or_recover()
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    store: tauri::State<'_, SettingsStore>,
    settings: Settings,
) -> Result<LoadOutcome, String> {
    store.save(&settings).map_err(|error| error.to_string())?;
    let _ = app.emit("owl://settings-changed", &settings);
    Ok(store.load_or_recover())
}

#[tauri::command]
fn import_settings(
    app: AppHandle,
    store: tauri::State<'_, SettingsStore>,
    json: String,
) -> Result<LoadOutcome, String> {
    let settings = store
        .import_json(json.as_bytes())
        .map_err(|error| error.to_string())?;
    let _ = app.emit("owl://settings-changed", &settings);
    Ok(store.load_or_recover())
}

#[tauri::command]
fn export_settings(store: tauri::State<'_, SettingsStore>) -> Result<String, String> {
    let settings = store.load_or_recover().settings;
    let bytes = SettingsStore::export_json(&settings).map_err(|error| error.to_string())?;
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

#[tauri::command]
fn reset_settings(
    app: AppHandle,
    store: tauri::State<'_, SettingsStore>,
) -> Result<LoadOutcome, String> {
    let settings = store.reset().map_err(|error| error.to_string())?;
    let _ = app.emit("owl://settings-changed", &settings);
    Ok(store.load_or_recover())
}

#[tauri::command]
fn resolve_deep_link(uri: String) -> Result<DeepLinkRequest, String> {
    parse_deep_link(&uri).map_err(|error| error.to_string())
}

fn handle_deep_link<R: Runtime>(app: &AppHandle<R>, raw: &str) {
    match parse_deep_link(raw) {
        Ok(request) => {
            if request.policy == DeepLinkPolicy::RequiresConfirmation {
                show_main(app);
            }
            let _ = app.emit("owl://deep-link", request);
        }
        Err(error) => eprintln!("OWL_DEEPLINK_REJECTED {error}"),
    }
}

fn install_shortcuts<R: Runtime>(
    app: &AppHandle<R>,
    state: &ShortcutRuntimeState,
    bindings: &[ShortcutBinding],
) -> Result<(), String> {
    // Validate everything before touching OS registrations.
    let normalized = validate_bindings(bindings).map_err(|error| error.to_string())?;
    let mut parsed: Vec<(Shortcut, String, Accelerator)> = Vec::with_capacity(normalized.len());
    for (action_id, accelerator) in normalized {
        let shortcut = accelerator.to_string().parse::<Shortcut>().map_err(|_| {
            format!("Shortcut {accelerator} for {action_id} is not supported by this OS")
        })?;
        parsed.push((shortcut, action_id, accelerator));
    }
    let gs = app.global_shortcut();
    let previous_routes = state
        .routes
        .lock()
        .map_err(|_| "shortcut state unavailable")?
        .clone();
    let _ = gs.unregister_all();
    let mut routes = Vec::with_capacity(parsed.len());
    let mut active = BTreeMap::new();
    for (shortcut, action_id, accelerator) in parsed {
        if let Err(error) = gs.register(shortcut) {
            let _ = gs.unregister_all();
            for (old_shortcut, _) in &previous_routes {
                let _ = gs.register(*old_shortcut);
            }
            return Err(format!(
                "Cannot register {accelerator} for {action_id}: it may be in use by another application ({error})"
            ));
        }
        active.insert(action_id.clone(), accelerator.to_string());
        routes.push((shortcut, action_id));
    }
    *state
        .active
        .lock()
        .map_err(|_| "shortcut state unavailable")? = active;
    *state
        .routes
        .lock()
        .map_err(|_| "shortcut state unavailable")? = routes;
    Ok(())
}

fn on_shortcut<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let Some(state) = app.try_state::<ShortcutRuntimeState>() else {
        return;
    };
    let Ok(routes) = state.routes.lock() else {
        return;
    };
    if let Some((_, action_id)) = routes.iter().find(|(candidate, _)| candidate == shortcut) {
        let _ = app.emit("owl://action", action_id.clone());
    }
}

fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn hide_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

fn handle_menu<R: Runtime>(app: &AppHandle<R>, id: &str) {
    match id {
        "tray.show" => show_main(app),
        "tray.hide" | "overlay.hide" => hide_main(app),
        "app.quit" => app.exit(0),
        action_id if find(action_id).is_some() => {
            let _ = app.emit("owl://action", action_id.to_string());
        }
        _ => {}
    }
}

fn menu_item<R: Runtime>(app: &AppHandle<R>, id: &str) -> tauri::Result<MenuItem<R>> {
    let text = match find(id) {
        Some(action) => match action.default_accelerator {
            Some(accelerator) => format!("{}\t{}", action.label, accelerator),
            None => action.label.to_string(),
        },
        None => id.to_string(),
    };
    MenuItemBuilder::with_id(id, text).build(app)
}

fn build_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let menu_builder = MenuBuilder::new(app)
        .item(&MenuItemBuilder::with_id("tray.show", "Open Owl").build(app)?)
        .item(&MenuItemBuilder::with_id("tray.hide", "Hide Owl").build(app)?)
        .separator();
    let mut menu_builder = menu_builder;
    for action in registry().iter().filter(|action| {
        matches!(
            action.category,
            ActionCategory::Capture | ActionCategory::Recording | ActionCategory::Preferences
        )
    }) {
        let item = menu_item(app, action.id)?;
        menu_builder = menu_builder.item(&item);
    }
    let history = menu_item(app, "history.open")?;
    let hide_overlays = menu_item(app, "overlay.hide")?;
    let quit = menu_item(app, "app.quit")?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = menu_builder
        .item(&history)
        .item(&hide_overlays)
        .item(&separator)
        .item(&quit)
        .build()?;
    let mut tray = TrayIconBuilder::with_id("owl-main-tray")
        .menu(&menu)
        .tooltip("Owl — Desktop Capture OS")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_menu(app, event.id().as_ref()));
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin so a second instance delegates to the first.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app)
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--hidden")
                .build(),
        )
        .plugin(tauri_plugin_deep_link::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(on_shortcut)
                .build(),
        )
        .manage(ShortcutRuntimeState::default())
        .invoke_handler(tauri::generate_handler![
            list_actions,
            describe_action,
            list_monitors,
            list_windows,
            capture_ipc::capture_asset,
            capture_ipc::read_capture_png,
            shortcut_defaults,
            active_shortcuts,
            apply_shortcuts,
            set_autostart_enabled,
            load_settings,
            save_settings,
            import_settings,
            export_settings,
            reset_settings,
            resolve_deep_link,
            media_ipc::transform_png,
            media_ipc::compose_background_png,
            media_ipc::compose_collage_png
        ])
        .setup(|app| {
            let handle = app.handle();
            if std::env::args().any(|argument| argument == "--hidden") {
                hide_main(handle);
            }
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            app.manage(SettingsStore::new(settings_path));
            #[cfg(all(debug_assertions, any(windows, target_os = "linux")))]
            if let Err(error) = app.deep_link().register_all() {
                eprintln!("OWL_DEEPLINK_WARNING could not register development scheme: {error}");
            }
            let deep_link_handle = handle.clone();
            app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    handle_deep_link(&deep_link_handle, url.as_str());
                }
            });
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                for url in urls {
                    handle_deep_link(handle, url.as_str());
                }
            }
            let state = app.state::<ShortcutRuntimeState>();
            if let Err(error) = install_shortcuts(handle, &state, &default_bindings()) {
                // A shortcut conflict must never prevent Owl from starting.
                eprintln!("OWL_SHORTCUT_WARNING {error}");
            }
            build_tray(handle)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Owl");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_contract_exposes_registry() {
        assert_eq!(list_actions(), registry());
    }

    #[test]
    fn ipc_rejects_unknown_actions() {
        assert!(describe_action("capture.area".into()).is_ok());
        assert_eq!(
            describe_action("shell.exec".into()).unwrap_err(),
            "unknown action: shell.exec"
        );
    }

    #[test]
    fn shortcut_defaults_match_rust_registry() {
        let defaults = shortcut_defaults();
        let parsed = validate_bindings(&defaults).unwrap();
        assert!(parsed.iter().any(|(id, _)| id == "capture.all_in_one"));
        assert!(
            parsed
                .iter()
                .all(|(id, _)| registry().iter().any(|action| action.id == id))
        );
    }

    #[test]
    fn deep_link_preview_uses_registry_and_rejects_unknown_actions() {
        let request =
            resolve_deep_link("owl://v1/capture.all_in_one?display=active&delay=2".into()).unwrap();
        assert_eq!(request.action_id, "capture.all_in_one");
        assert_eq!(request.policy, DeepLinkPolicy::Allowed);
        assert!(resolve_deep_link("owl://v1/shell.exec".into()).is_err());
        assert_eq!(
            resolve_deep_link("owl://v1/overlay.upload?asset=shot_01".into())
                .unwrap()
                .policy,
            DeepLinkPolicy::RequiresConfirmation
        );
    }

    #[cfg(windows)]
    #[test]
    fn platform_commands_return_real_snapshots() {
        let monitors = tauri::async_runtime::block_on(list_monitors()).unwrap();
        let windows = tauri::async_runtime::block_on(list_windows()).unwrap();
        assert!(!monitors.is_empty());
        assert!(windows.iter().all(|window| !window.bounds.is_empty()));
    }
}
