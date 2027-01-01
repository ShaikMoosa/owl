//! Tauri host boundary for Owl.
//!
//! The renderer never receives filesystem or shell access by default. Commands
//! are validated against the shared `owl-core` vocabulary before dispatch.

use owl_core::actions::{
    ActionCategory, ActionDescriptor, DispatchError, find, registry, validate_action,
};
use owl_core::deep_link::{DeepLinkPolicy, DeepLinkRequest, parse_deep_link};
use owl_core::settings::{LoadOutcome, Settings, SettingsStore};
use owl_core::shortcuts::{
    Accelerator, HotkeyBackend, ShortcutBinding, ShortcutConflict, ShortcutManager,
    default_bindings,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::menu::{Menu, MenuBuilder, MenuItem, MenuItemBuilder, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

mod area;
mod autosave;
mod capture_ipc;
mod capture_service;
mod delivery;
mod editor;
mod history_commands;
mod media_ipc;
mod projects;
mod shortcut_settings;
mod text;
mod updates;

struct TauriHotkeys(AppHandle);

impl HotkeyBackend for TauriHotkeys {
    fn register(&mut self, accelerator: &Accelerator) -> Result<(), String> {
        self.0
            .global_shortcut()
            .register(os_shortcut(accelerator)?)
            .map_err(|error| error.to_string())
    }

    fn unregister(&mut self, accelerator: &Accelerator) -> Result<(), String> {
        self.0
            .global_shortcut()
            .unregister(os_shortcut(accelerator)?)
            .map_err(|error| error.to_string())
    }
}

fn os_shortcut(accelerator: &Accelerator) -> Result<Shortcut, String> {
    // The plugin calls the Windows key Super and knows no "Win".
    accelerator
        .to_string()
        .replace("Win+", "Super+")
        .parse()
        .map_err(|_| format!("{accelerator} is not supported by this OS"))
}

type Shortcuts = Mutex<ShortcutManager<TauriHotkeys>>;

const TRAY_ID: &str = "owl-main-tray";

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
fn active_shortcuts(state: tauri::State<'_, Shortcuts>) -> BTreeMap<String, String> {
    state
        .lock()
        .map(|manager| {
            manager
                .active()
                .iter()
                .map(|(action_id, accelerator)| (action_id.clone(), accelerator.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Default shortcuts skipped at startup, until a later apply succeeds.
#[tauri::command]
fn shortcut_conflicts(state: tauri::State<'_, Shortcuts>) -> Vec<ShortcutConflict> {
    state
        .lock()
        .map(|manager| manager.conflicts().to_vec())
        .unwrap_or_default()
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
    shortcut_settings::reapply(&app)?;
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
    shortcut_settings::reapply(&app)?;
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
    shortcut_settings::reapply(&app)?;
    let _ = app.emit("owl://settings-changed", &settings);
    Ok(store.load_or_recover())
}

#[tauri::command]
fn resolve_deep_link(uri: String) -> Result<DeepLinkRequest, String> {
    parse_deep_link(&uri).map_err(|error| error.to_string())
}

/// The project files named on a command line, as double-clicking one does.
fn project_arguments(args: &[String], cwd: &Path) -> Vec<PathBuf> {
    args.iter()
        .skip(1)
        .map(Path::new)
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("owl"))
        })
        .map(|path| cwd.join(path))
        .collect()
}

fn open_projects(app: &AppHandle, args: &[String], cwd: &Path) {
    for path in project_arguments(args, cwd) {
        let app = app.clone();
        // A window cannot be built while the event that asked is being handled,
        // and reading the file must not hold up the commands.
        tauri::async_runtime::spawn_blocking(move || {
            let opened = editor::open_project_path(&app, &path)
                .or_else(|error| editor::open_failed(&app, error));
            if let Err(error) = opened {
                eprintln!("OWL_PROJECT_WARNING {error}");
            }
        });
    }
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

fn on_shortcut<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let Some(state) = app.try_state::<Shortcuts>() else {
        return;
    };
    let Ok(manager) = state.lock() else {
        return;
    };
    let action_id = manager
        .active()
        .iter()
        .find(|(_, accelerator)| os_shortcut(accelerator).as_ref() == Ok(shortcut))
        .map(|(action_id, _)| action_id.clone());
    drop(manager);
    // The same route as the tray, so Hide and Quit work from a shortcut too.
    if let Some(action_id) = action_id {
        handle_menu(app, &action_id);
    }
}

/// Bring Owl forward after a capture that was asked for from outside it.
#[tauri::command]
fn show_window(app: AppHandle) {
    show_main(&app);
}

fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(editors) = app.try_state::<editor::Editors>() {
        editors.reopen();
    }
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
        "app.quit" => editor::quit(app),
        "tray.annotate" => {
            let app = app.clone();
            // A window cannot be built while a menu event is being handled.
            tauri::async_runtime::spawn(async move {
                if let Err(error) = editor::open_empty_editor(&app) {
                    eprintln!("OWL_EDITOR_WARNING {error}");
                }
            });
        }
        action_id if find(action_id).is_some() => {
            let _ = app.emit("owl://action", action_id.to_string());
        }
        _ => {}
    }
}

/// Actions that do something in this build. The tray shows the rest as
/// unavailable.
fn in_this_build(id: &str) -> bool {
    matches!(
        id,
        "capture.all_in_one"
            | "capture.area"
            | "capture.window"
            | "capture.previous_area"
            | "capture.fullscreen"
            | "capture.text"
            | "history.open"
            | "overlay.hide"
            | "app.quit"
    )
}

/// Tray label. The tray works without a focused window, so it only shows
/// shortcuts that are registered system-wide.
fn menu_label(id: &str, shortcut: Option<&Accelerator>) -> String {
    let Some(action) = find(id) else {
        return id.to_string();
    };
    if !in_this_build(id) {
        return format!("{} (not in this build)", action.label);
    }
    match shortcut {
        Some(accelerator) => format!("{}\t{}", action.label, accelerator),
        None => action.label.to_string(),
    }
}

fn menu_item<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    active: &BTreeMap<String, Accelerator>,
) -> tauri::Result<MenuItem<R>> {
    MenuItemBuilder::with_id(id, menu_label(id, active.get(id)))
        .enabled(in_this_build(id))
        .build(app)
}

fn build_menu<R: Runtime>(
    app: &AppHandle<R>,
    active: &BTreeMap<String, Accelerator>,
) -> tauri::Result<Menu<R>> {
    let menu_builder = MenuBuilder::new(app)
        .item(&MenuItemBuilder::with_id("tray.show", "Open Owl").build(app)?)
        .item(&MenuItemBuilder::with_id("tray.hide", "Hide Owl").build(app)?)
        .item(&MenuItemBuilder::with_id("tray.annotate", "Annotate an image…").build(app)?)
        .separator();
    let mut menu_builder = menu_builder;
    for action in registry().iter().filter(|action| {
        matches!(
            action.category,
            ActionCategory::Capture | ActionCategory::Recording | ActionCategory::Preferences
        )
    }) {
        let item = menu_item(app, action.id, active)?;
        menu_builder = menu_builder.item(&item);
    }
    let history = menu_item(app, "history.open", active)?;
    let hide_overlays = menu_item(app, "overlay.hide", active)?;
    let quit = menu_item(app, "app.quit", active)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = menu_builder
        .item(&history)
        .item(&hide_overlays)
        .item(&separator)
        .item(&quit)
        .build()?;
    Ok(menu)
}

fn build_tray<R: Runtime>(
    app: &AppHandle<R>,
    active: &BTreeMap<String, Accelerator>,
) -> tauri::Result<()> {
    let menu = build_menu(app, active)?;
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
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
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            show_main(app);
            open_projects(app, &args, Path::new(&cwd));
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--hidden")
                .build(),
        )
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(on_shortcut)
                .build(),
        )
        .manage(area::AreaSession::default())
        .manage(editor::Editors::default())
        .manage(updates::Pending::default())
        .on_window_event(|window, event| {
            editor::on_window_event(window, event);
            // Closing the overlay any other way must still bring Owl back.
            if window.label() == area::AREA_WINDOW && matches!(event, tauri::WindowEvent::Destroyed)
            {
                area::abandon(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_actions,
            describe_action,
            list_monitors,
            list_windows,
            capture_ipc::capture_asset,
            capture_ipc::read_capture_png,
            capture_ipc::retry_capture,
            capture_ipc::copy_capture,
            capture_ipc::save_capture,
            area::begin_area_capture,
            area::capture_previous_area,
            area::begin_text_capture,
            area::begin_all_in_one,
            text::read_area_text,
            text::read_capture_text,
            text::copy_text,
            text::text_settings,
            text::set_text_settings,
            area::area_notice,
            area::area_backdrop,
            area::finish_area_capture,
            area::window_pick::begin_window_capture,
            area::window_pick::area_windows,
            area::window_pick::capture_area_window,
            show_window,
            history_commands::history_list,
            history_commands::history_pin,
            history_commands::history_delete,
            history_commands::history_thumbnail,
            history_commands::history_reset,
            shortcut_defaults,
            active_shortcuts,
            shortcut_conflicts,
            shortcut_settings::shortcut_list,
            shortcut_settings::set_shortcut,
            shortcut_settings::reset_shortcuts,
            shortcut_settings::record_shortcut,
            set_autostart_enabled,
            load_settings,
            save_settings,
            import_settings,
            export_settings,
            reset_settings,
            resolve_deep_link,
            editor::open_editor,
            editor::copy_annotated,
            editor::read_annotated_text,
            editor::project_commands::editor_session,
            editor::project_commands::save_project,
            editor::project_commands::project_preview,
            editor::project_commands::locate_original,
            editor::project_commands::open_file,
            editor::project_commands::open_recent,
            editor::project_commands::capture_for_editor,
            editor::draft_commands::save_draft,
            editor::draft_commands::discard_draft,
            editor::draft_commands::recovery_list,
            editor::draft_commands::recovery_reopen,
            editor::save_annotated,
            editor::keep_open,
            updates::update_settings,
            updates::set_update_check,
            updates::check_for_update,
            updates::install_update,
            media_ipc::transform_png,
            media_ipc::compose_background_png,
            media_ipc::compose_collage_png
        ])
        .setup(|app| {
            let handle = app.handle();
            if std::env::args().any(|argument| argument == "--hidden") {
                hide_main(handle);
            }
            if let Err(error) = editor::offer_recovery(handle) {
                eprintln!("OWL_AUTOSAVE_WARNING {error}");
            }
            let args: Vec<String> = std::env::args().collect();
            open_projects(handle, &args, &std::env::current_dir().unwrap_or_default());
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let settings = SettingsStore::new(settings_path);
            let saved = settings.load_or_recover().settings.shortcuts;
            app.manage(settings);
            app.manage(text::CopyOrder::default());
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
            // A shortcut conflict must never prevent Owl from starting.
            let mut shortcuts = ShortcutManager::new(TauriHotkeys(handle.clone()));
            if let Err(error) = shortcuts.apply_available(&shortcut_settings::registered(&saved)) {
                eprintln!("OWL_SHORTCUT_WARNING {error}");
            }
            for conflict in shortcuts.conflicts() {
                eprintln!(
                    "OWL_SHORTCUT_WARNING Cannot register {} for {}: {}",
                    conflict.accelerator, conflict.action_id, conflict.reason
                );
            }
            build_tray(handle, shortcuts.active())?;
            app.manage(Mutex::new(shortcuts));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Owl");
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::shortcuts::validate_bindings;

    #[test]
    fn tray_labels_only_advertise_system_wide_shortcuts() {
        assert_eq!(
            menu_label("settings.open", None),
            "Open Owl settings (not in this build)"
        );
        let keys: Accelerator = "Ctrl+Shift+4".parse().unwrap();
        assert!(menu_label("capture.area", Some(&keys)).ends_with("\tCtrl+Shift+4"));
        // History has no default shortcut in the design.
        assert_eq!(menu_label("history.open", None), "Open capture history");
    }

    #[test]
    fn only_working_actions_are_offered_in_the_tray() {
        let working: Vec<_> = registry()
            .iter()
            .filter(|action| in_this_build(action.id))
            .map(|action| action.id)
            .collect();
        assert_eq!(
            working,
            [
                "capture.all_in_one",
                "capture.area",
                "capture.previous_area",
                "capture.fullscreen",
                "capture.window",
                "capture.text",
                "history.open",
                "overlay.hide",
                "app.quit"
            ]
        );
        assert_eq!(
            menu_label("capture.scrolling", None),
            "Scrolling capture (not in this build)"
        );
    }

    #[test]
    fn every_recordable_shortcut_can_be_asked_of_the_system() {
        let named = [
            "Space", "Tab", "Enter", "Delete", "Insert", "Home", "End", "PageUp", "PageDown", "Up",
            "Down", "Left", "Right", "Comma", "Period", "Minus",
        ];
        let single = ('A'..='Z').chain('0'..='9').map(String::from);
        let function = (1..=24).map(|number| format!("F{number}"));
        for key in named
            .map(String::from)
            .into_iter()
            .chain(single)
            .chain(function)
        {
            let keys: Accelerator = format!("Ctrl+Alt+Shift+Win+{key}").parse().unwrap();
            let asked = os_shortcut(&keys).unwrap_or_else(|error| panic!("{error}"));
            let windows_key = tauri_plugin_global_shortcut::Modifiers::SUPER;
            assert!(asked.mods.contains(windows_key), "{keys}");
        }
    }

    #[test]
    fn only_working_actions_claim_system_wide_shortcuts() {
        let claimed: Vec<_> = shortcut_settings::registered(&[])
            .into_iter()
            .map(|binding| binding.action_id)
            .collect();
        assert_eq!(
            claimed,
            [
                "capture.all_in_one",
                "capture.area",
                "capture.fullscreen",
                "capture.window",
                "capture.text"
            ]
        );
    }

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
