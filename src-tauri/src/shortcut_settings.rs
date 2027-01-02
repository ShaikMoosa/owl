//! The Shortcuts settings page: what each action's keys are, and changing them.

use crate::{Shortcuts, build_menu, in_this_build};
use owl_core::actions::{ActionCategory, ActionDescriptor, registry};
use owl_core::settings::{Settings, SettingsStore};
use owl_core::shortcuts::{
    HotkeyBackend, ShortcutBinding, ShortcutConflict, ShortcutError, ShortcutManager,
    check_shortcut, default_bindings, effective_bindings,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

const TAKEN_BY_ANOTHER_APP: &str =
    "Another app already uses this shortcut. Pick another combination.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutRow {
    action_id: &'static str,
    label: &'static str,
    group: &'static str,
    /// The keys, whether or not the shortcut is switched on.
    shortcut: Option<String>,
    enabled: bool,
    /// Differs from what Owl ships with.
    changed: bool,
    conflict: Option<String>,
}

/// Actions that can have a system-wide shortcut here. Quit is left to the tray.
fn listed() -> impl Iterator<Item = &'static ActionDescriptor> {
    registry()
        .iter()
        .filter(|action| in_this_build(action.id) && action.id != "app.quit")
}

/// The bindings Owl asks the system for, given what the user saved.
pub(crate) fn registered(saved: &[ShortcutBinding]) -> Vec<ShortcutBinding> {
    effective_bindings(saved)
        .into_iter()
        .filter(|binding| in_this_build(&binding.action_id))
        .collect()
}

fn binding<'a>(bindings: &'a [ShortcutBinding], id: &str) -> Option<&'a ShortcutBinding> {
    bindings.iter().find(|binding| binding.action_id == id)
}

fn rows(saved: &[ShortcutBinding], refused: &[ShortcutConflict]) -> Vec<ShortcutRow> {
    let in_use = effective_bindings(saved);
    let defaults = default_bindings();
    listed()
        .map(|action| {
            let now = binding(&in_use, action.id);
            let shortcut = now.and_then(|b| b.accelerator.clone());
            ShortcutRow {
                action_id: action.id,
                label: action.label,
                group: match action.category {
                    ActionCategory::Capture => "Screenshots",
                    _ => "General",
                },
                enabled: now.is_some_and(|b| b.enabled),
                changed: binding(saved, action.id).is_some_and(|own| {
                    let shipped = binding(&defaults, action.id);
                    Some(own) != shipped
                }),
                conflict: refused
                    .iter()
                    .any(|conflict| conflict.action_id == action.id)
                    .then(|| TAKEN_BY_ANOTHER_APP.to_string()),
                shortcut,
            }
        })
        .collect()
}

/// `saved` after the user gives an action these keys, or switches them off.
fn changed(
    saved: &[ShortcutBinding],
    action_id: &str,
    keys: Option<&str>,
    enabled: bool,
) -> Result<Vec<ShortcutBinding>, String> {
    if !listed().any(|action| action.id == action_id) {
        return Err(format!("{action_id} has no shortcut in this build"));
    }
    let keys = match keys {
        Some(keys) if enabled => {
            let others = registered(saved);
            Some(check_shortcut(action_id, keys, &others)?.to_string())
        }
        // Switched off: the keys are remembered but claim nothing.
        keys => keys.map(str::to_string),
    };
    if enabled && keys.is_none() {
        return Err("Record a shortcut first.".into());
    }
    let mut next = saved.to_vec();
    next.retain(|binding| binding.action_id != action_id);
    next.push(ShortcutBinding {
        action_id: action_id.into(),
        accelerator: keys,
        enabled,
    });
    Ok(next)
}

/// `saved` after putting one action, or every action, back to its default.
fn restored(
    saved: &[ShortcutBinding],
    action_id: Option<&str>,
) -> Result<Vec<ShortcutBinding>, String> {
    let Some(action_id) = action_id else {
        return Ok(Vec::new());
    };
    let mut next = saved.to_vec();
    next.retain(|binding| binding.action_id != action_id);
    let defaults = default_bindings();
    if let Some(keys) = binding(&defaults, action_id).and_then(|b| b.accelerator.as_deref()) {
        check_shortcut(action_id, keys, &registered(&next))?;
    }
    Ok(next)
}

/// Put `next` into effect and keep it with `save`. `previous` stays in effect
/// if the system refuses the keys of `action_id`, or if they cannot be saved.
fn change_and_save<B: HotkeyBackend>(
    manager: &mut ShortcutManager<B>,
    action_id: &str,
    previous: &[ShortcutBinding],
    next: &[ShortcutBinding],
    save: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    manager
        .change(action_id, previous, next)
        .map_err(|error| match error {
            ShortcutError::Backend { .. } => TAKEN_BY_ANOTHER_APP.to_string(),
            other => other.to_string(),
        })?;
    save().inspect_err(|_| {
        if let Err(error) = manager.apply_available(previous) {
            eprintln!("OWL_SHORTCUT_WARNING could not restore the shortcuts: {error}");
        }
    })
}

/// Change the shortcuts in use, the settings file, the tray and the page.
fn commit(
    app: &AppHandle,
    action_id: Option<&str>,
    mut settings: Settings,
    next: Vec<ShortcutBinding>,
) -> Result<Vec<ShortcutRow>, String> {
    let state = app.state::<Shortcuts>();
    let mut manager = state.lock().map_err(|_| "shortcut state unavailable")?;
    let previous = registered(&settings.shortcuts);
    let in_effect = registered(&next);
    settings.shortcuts = next;
    let store = app.state::<SettingsStore>();
    change_and_save(
        &mut manager,
        action_id.unwrap_or(""),
        &previous,
        &in_effect,
        || store.save(&settings).map_err(|error| error.to_string()),
    )?;
    refresh_tray(app, manager.active());
    Ok(rows(&settings.shortcuts, manager.conflicts()))
}

/// The tray shows the shortcuts, so it is rebuilt when they change.
fn refresh_tray(
    app: &AppHandle,
    active: &std::collections::BTreeMap<String, owl_core::shortcuts::Accelerator>,
) {
    let Some(tray) = app.tray_by_id(crate::TRAY_ID) else {
        return;
    };
    let result = build_menu(app, active).and_then(|menu| tray.set_menu(Some(menu)));
    if let Err(error) = result {
        eprintln!("OWL_SHORTCUT_WARNING could not update the tray: {error}");
    }
}

/// Register what the settings file now says, after it was replaced.
pub(crate) fn reapply(app: &AppHandle) -> Result<(), String> {
    let saved = app
        .state::<SettingsStore>()
        .load_or_recover()
        .settings
        .shortcuts;
    let state = app.state::<Shortcuts>();
    let mut manager = state.lock().map_err(|_| "shortcut state unavailable")?;
    manager
        .apply_available(&registered(&saved))
        .map_err(|error| error.to_string())?;
    refresh_tray(app, manager.active());
    Ok(())
}

#[tauri::command]
pub fn shortcut_list(
    store: State<'_, SettingsStore>,
    state: State<'_, Shortcuts>,
) -> Result<Vec<ShortcutRow>, String> {
    let saved = store.load_or_recover().settings.shortcuts;
    let manager = state.lock().map_err(|_| "shortcut state unavailable")?;
    Ok(rows(&saved, manager.conflicts()))
}

#[tauri::command]
pub fn set_shortcut(
    app: AppHandle,
    action_id: String,
    accelerator: Option<String>,
    enabled: bool,
) -> Result<Vec<ShortcutRow>, String> {
    let settings = app.state::<SettingsStore>().load_or_recover().settings;
    let next = changed(
        &settings.shortcuts,
        &action_id,
        accelerator.as_deref(),
        enabled,
    )?;
    commit(&app, Some(&action_id), settings, next)
}

/// One action back to its default, or all of them when none is named.
#[tauri::command]
pub fn reset_shortcuts(
    app: AppHandle,
    action_id: Option<String>,
) -> Result<Vec<ShortcutRow>, String> {
    let settings = app.state::<SettingsStore>().load_or_recover().settings;
    let next = restored(&settings.shortcuts, action_id.as_deref())?;
    commit(&app, action_id.as_deref(), settings, next)
}

/// While a shortcut is being typed Owl lets go of its own, or pressing one
/// would run it instead of reaching the page.
#[tauri::command]
pub fn record_shortcut(app: AppHandle, recording: bool) -> Result<(), String> {
    if !recording {
        return reapply(&app);
    }
    let state = app.state::<Shortcuts>();
    let mut manager = state.lock().map_err(|_| "shortcut state unavailable")?;
    manager.suspend().map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use owl_core::shortcuts::Accelerator;

    fn row(rows: &[ShortcutRow], id: &str) -> ShortcutRow {
        rows.iter().find(|row| row.action_id == id).unwrap().clone()
    }

    #[test]
    fn only_actions_that_work_are_listed_under_their_group() {
        let rows = rows(&[], &[]);
        let listed: Vec<_> = rows.iter().map(|r| (r.group, r.action_id)).collect();
        assert_eq!(
            listed,
            [
                ("Screenshots", "capture.all_in_one"),
                ("Screenshots", "capture.area"),
                ("Screenshots", "capture.previous_area"),
                ("Screenshots", "capture.fullscreen"),
                ("Screenshots", "capture.window"),
                ("Screenshots", "capture.text"),
                ("General", "history.open"),
                ("General", "overlay.hide"),
            ]
        );
        assert_eq!(row(&rows, "capture.area").label, "Capture area");
        assert_eq!(
            row(&rows, "capture.area").shortcut.as_deref(),
            Some("Ctrl+Shift+4")
        );
        assert_eq!(row(&rows, "history.open").shortcut, None);
        assert!(rows.iter().all(|r| !r.changed && r.conflict.is_none()));
    }

    #[test]
    fn a_recorded_shortcut_is_kept_and_can_be_switched_off_and_back() {
        let saved = changed(&[], "history.open", Some("shift+ctrl+h"), true).unwrap();
        let shown = row(&rows(&saved, &[]), "history.open");
        assert_eq!(shown.shortcut.as_deref(), Some("Ctrl+Shift+H"));
        assert!(shown.enabled && shown.changed);

        let saved = changed(&saved, "history.open", Some("Ctrl+Shift+H"), false).unwrap();
        let shown = row(&rows(&saved, &[]), "history.open");
        assert_eq!(shown.shortcut.as_deref(), Some("Ctrl+Shift+H"));
        assert!(!shown.enabled);

        let cleared = changed(&saved, "capture.area", None, false).unwrap();
        let shown = row(&rows(&cleared, &[]), "capture.area");
        assert_eq!(
            (shown.shortcut, shown.enabled, shown.changed),
            (None, false, true)
        );
    }

    #[test]
    fn keys_in_use_and_unlisted_actions_are_refused() {
        assert_eq!(
            changed(&[], "history.open", Some("Ctrl+Shift+4"), true).unwrap_err(),
            "Already used by Capture area. Pick another combination."
        );
        assert!(changed(&[], "capture.scrolling", Some("Ctrl+Alt+W"), true).is_err());
        assert!(changed(&[], "history.open", None, true).is_err());
        // Recording is not in this build, so its default is free to use.
        assert!(changed(&[], "history.open", Some("Ctrl+Shift+5"), true).is_ok());
    }

    #[test]
    fn restoring_puts_the_default_back_unless_another_action_holds_it() {
        let saved = changed(&[], "capture.area", Some("Ctrl+Alt+A"), true).unwrap();
        assert!(restored(&saved, Some("capture.area")).unwrap().is_empty());
        let saved = changed(&saved, "history.open", Some("Ctrl+Shift+4"), true).unwrap();
        assert_eq!(
            restored(&saved, Some("capture.area")).unwrap_err(),
            "Already used by Open capture history. Pick another combination."
        );
        assert!(restored(&saved, None).unwrap().is_empty());
    }

    struct AnyKeys;

    impl HotkeyBackend for AnyKeys {
        fn register(&mut self, _: &Accelerator) -> Result<(), String> {
            Ok(())
        }

        fn unregister(&mut self, _: &Accelerator) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn a_shortcut_that_cannot_be_saved_is_not_left_in_effect() {
        let mut manager = ShortcutManager::new(AnyKeys);
        let previous = registered(&[]);
        manager.apply_available(&previous).unwrap();
        let next = registered(&changed(&[], "capture.area", Some("Ctrl+Alt+A"), true).unwrap());
        let failed = change_and_save(&mut manager, "capture.area", &previous, &next, || {
            Err("the disk is full".into())
        });
        assert_eq!(failed.unwrap_err(), "the disk is full");
        assert_eq!(manager.active()["capture.area"].to_string(), "Ctrl+Shift+4");

        change_and_save(&mut manager, "capture.area", &previous, &next, || Ok(())).unwrap();
        assert_eq!(manager.active()["capture.area"].to_string(), "Ctrl+Alt+A");
    }

    #[test]
    fn a_shortcut_another_app_holds_says_so() {
        let refused = [ShortcutConflict {
            action_id: "capture.area".into(),
            accelerator: "Ctrl+Shift+4".into(),
            reason: "HotKey already registered".into(),
        }];
        assert_eq!(
            row(&rows(&[], &refused), "capture.area")
                .conflict
                .as_deref(),
            Some(TAKEN_BY_ANOTHER_APP)
        );
    }
}
