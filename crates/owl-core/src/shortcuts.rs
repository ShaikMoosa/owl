//! Global shortcut planning, conflict detection and backend registration.
//!
//! `ShortcutManager` is deliberately independent of Tauri/Win32. Platform
//! adapters implement `HotkeyBackend`; tests use a deterministic fake.

use crate::actions::{ACTIONS, ActionCategory, find};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Modifiers {
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Accelerator {
    modifiers: Modifiers,
    key: String,
}

impl fmt::Display for Accelerator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if self.modifiers.ctrl {
            parts.push("Ctrl");
        }
        if self.modifiers.alt {
            parts.push("Alt");
        }
        if self.modifiers.shift {
            parts.push("Shift");
        }
        if self.modifiers.meta {
            parts.push("Win");
        }
        parts.push(&self.key);
        write!(f, "{}", parts.join("+"))
    }
}

impl FromStr for Accelerator {
    type Err = ShortcutError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let tokens: Vec<&str> = input
            .split('+')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.len() < 2 {
            return Err(ShortcutError::InvalidAccelerator(format!(
                "{input:?}: use at least one modifier and one key"
            )));
        }
        let mut modifiers = Modifiers::default();
        for token in &tokens[..tokens.len() - 1] {
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers.ctrl = true,
                "alt" | "option" => modifiers.alt = true,
                "shift" => modifiers.shift = true,
                "win" | "super" | "meta" => modifiers.meta = true,
                _ => {
                    return Err(ShortcutError::InvalidAccelerator(format!(
                        "{input:?}: unknown modifier {token:?}"
                    )));
                }
            }
        }
        let raw_key = tokens[tokens.len() - 1];
        let key = canonical_key(raw_key).ok_or_else(|| {
            ShortcutError::InvalidAccelerator(format!("{input:?}: unsupported key {raw_key:?}"))
        })?;
        Ok(Self { modifiers, key })
    }
}

fn canonical_key(raw: &str) -> Option<String> {
    let lower = raw.to_ascii_lowercase();
    if lower.len() == 1 && lower.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(lower.to_ascii_uppercase());
    }
    let named = [
        "space",
        "tab",
        "enter",
        "escape",
        "backspace",
        "delete",
        "insert",
        "home",
        "end",
        "pageup",
        "pagedown",
        "up",
        "down",
        "left",
        "right",
        "comma",
        "period",
        "minus",
        "plus",
    ];
    if named.contains(&lower.as_str()) {
        return Some(match lower.as_str() {
            "pageup" => "PageUp".into(),
            "pagedown" => "PageDown".into(),
            other => {
                let mut chars = other.chars();
                let mut result = chars.next()?.to_ascii_uppercase().to_string();
                result.push_str(chars.as_str());
                result
            }
        });
    }
    if let Some(number) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        if (1..=24).contains(&number) {
            return Some(format!("F{number}"));
        }
    }
    match raw {
        "," => Some(",".into()),
        "." => Some(".".into()),
        "-" => Some("-".into()),
        _ => None,
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ShortcutError {
    #[error("unknown action: {0}")]
    UnknownAction(String),
    #[error("invalid shortcut {0}")]
    InvalidAccelerator(String),
    #[error("shortcut {accelerator} is assigned to both {first_action} and {second_action}")]
    Duplicate {
        accelerator: String,
        first_action: String,
        second_action: String,
    },
    #[error("could not register {accelerator} for {action_id}: {reason}")]
    Backend {
        action_id: String,
        accelerator: String,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutBinding {
    pub action_id: String,
    pub accelerator: Option<String>,
    pub enabled: bool,
}

impl ShortcutBinding {
    pub fn enabled(action_id: impl Into<String>, accelerator: impl Into<String>) -> Self {
        Self {
            action_id: action_id.into(),
            accelerator: Some(accelerator.into()),
            enabled: true,
        }
    }
}

/// The system-wide defaults, derived from the canonical action registry.
///
/// Overlay and preferences accelerators such as Ctrl+S apply only while an Owl
/// window has focus; registering them globally would take them from every app.
pub fn default_bindings() -> Vec<ShortcutBinding> {
    ACTIONS
        .iter()
        .filter(|action| {
            !matches!(
                action.category,
                ActionCategory::Overlay | ActionCategory::Preferences
            )
        })
        .filter_map(|action| {
            action
                .default_accelerator
                .map(|accelerator| ShortcutBinding::enabled(action.id, accelerator))
        })
        .collect()
}

pub fn validate_bindings(
    bindings: &[ShortcutBinding],
) -> Result<Vec<(String, Accelerator)>, ShortcutError> {
    let mut seen_ids = HashSet::new();
    let mut seen_accelerators: BTreeMap<String, String> = BTreeMap::new();
    let mut result = Vec::new();
    for binding in bindings {
        if !seen_ids.insert(&binding.action_id) {
            return Err(ShortcutError::InvalidAccelerator(format!(
                "duplicate binding for action {}",
                binding.action_id
            )));
        }
        if find(&binding.action_id).is_none() {
            return Err(ShortcutError::UnknownAction(binding.action_id.clone()));
        }
        if !binding.enabled {
            continue;
        }
        let Some(input) = &binding.accelerator else {
            continue;
        };
        let accelerator: Accelerator = input.parse()?;
        let canonical = accelerator.to_string();
        if let Some(first) = seen_accelerators.insert(canonical.clone(), binding.action_id.clone())
        {
            return Err(ShortcutError::Duplicate {
                accelerator: canonical,
                first_action: first,
                second_action: binding.action_id.clone(),
            });
        }
        result.push((binding.action_id.clone(), accelerator));
    }
    Ok(result)
}

/// A requested shortcut that the OS refused to register.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutConflict {
    pub action_id: String,
    pub accelerator: String,
    pub reason: String,
}

pub trait HotkeyBackend {
    fn register(&mut self, accelerator: &Accelerator) -> Result<(), String>;
    fn unregister(&mut self, accelerator: &Accelerator) -> Result<(), String>;
}

pub struct ShortcutManager<B: HotkeyBackend> {
    backend: B,
    active: BTreeMap<String, Accelerator>,
    conflicts: Vec<ShortcutConflict>,
}

impl<B: HotkeyBackend> ShortcutManager<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            active: BTreeMap::new(),
            conflicts: Vec::new(),
        }
    }

    pub fn active(&self) -> &BTreeMap<String, Accelerator> {
        &self.active
    }

    /// Shortcuts that `apply_available` could not register.
    pub fn conflicts(&self) -> &[ShortcutConflict] {
        &self.conflicts
    }

    /// Register every shortcut the OS accepts and record the rest in
    /// `conflicts`. Used at startup, where there is no prior set to keep.
    pub fn apply_available(&mut self, bindings: &[ShortcutBinding]) -> Result<(), ShortcutError> {
        let desired = validate_bindings(bindings)?;
        self.suspend()?;
        self.conflicts.clear();
        for (action_id, accelerator) in desired {
            match self.backend.register(&accelerator) {
                Ok(()) => {
                    self.active.insert(action_id, accelerator);
                }
                Err(reason) => self.conflicts.push(ShortcutConflict {
                    action_id,
                    accelerator: accelerator.to_string(),
                    reason,
                }),
            }
        }
        Ok(())
    }

    /// Apply an all-or-nothing replacement. A conflict from the OS rolls back
    /// previously registered hotkeys and restores the prior working set.
    pub fn apply(&mut self, bindings: &[ShortcutBinding]) -> Result<(), ShortcutError> {
        let desired = validate_bindings(bindings)?;
        let previous = std::mem::take(&mut self.active);
        for accelerator in previous.values() {
            let _ = self.backend.unregister(accelerator);
        }
        let mut registered = BTreeMap::new();
        for (action_id, accelerator) in desired {
            match self.backend.register(&accelerator) {
                Ok(()) => {
                    registered.insert(action_id, accelerator);
                }
                Err(reason) => {
                    for accelerator in registered.values() {
                        let _ = self.backend.unregister(accelerator);
                    }
                    for accelerator in previous.values() {
                        let _ = self.backend.register(accelerator);
                    }
                    self.active = previous;
                    return Err(ShortcutError::Backend {
                        action_id,
                        accelerator: accelerator.to_string(),
                        reason,
                    });
                }
            }
        }
        self.active = registered;
        self.conflicts.clear();
        Ok(())
    }

    pub fn reset_defaults(&mut self) -> Result<(), ShortcutError> {
        self.apply(&default_bindings())
    }

    pub fn suspend(&mut self) -> Result<(), ShortcutError> {
        let old = std::mem::take(&mut self.active);
        for accelerator in old.values() {
            let _ = self.backend.unregister(accelerator);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Default)]
    struct FakeBackend {
        occupied: Rc<RefCell<HashSet<Accelerator>>>,
        calls: Rc<RefCell<Vec<String>>>,
    }
    impl HotkeyBackend for FakeBackend {
        fn register(&mut self, accelerator: &Accelerator) -> Result<(), String> {
            self.calls
                .borrow_mut()
                .push(format!("register {accelerator}"));
            if self.occupied.borrow().contains(accelerator) {
                return Err("shortcut is already in use by another application".into());
            }
            self.occupied.borrow_mut().insert(accelerator.clone());
            Ok(())
        }
        fn unregister(&mut self, accelerator: &Accelerator) -> Result<(), String> {
            self.calls
                .borrow_mut()
                .push(format!("unregister {accelerator}"));
            self.occupied.borrow_mut().remove(accelerator);
            Ok(())
        }
    }

    #[test]
    fn registry_defaults_are_valid_and_unique() {
        let bindings = default_bindings();
        let parsed = validate_bindings(&bindings).unwrap();
        assert_eq!(parsed.len(), 6);
        assert!(parsed.iter().any(|(id, _)| id == "capture.all_in_one"));
    }

    #[test]
    fn defaults_leave_in_window_shortcuts_to_the_focused_window() {
        let bindings = default_bindings();
        for id in [
            "overlay.save",
            "overlay.pin",
            "overlay.hide",
            "settings.open",
        ] {
            assert!(
                !bindings.iter().any(|binding| binding.action_id == id),
                "{id} must not be registered system-wide"
            );
        }
        assert!(bindings.iter().any(|b| b.action_id == "capture.area"));
    }

    #[test]
    fn parses_and_normalizes_modifier_order() {
        let accel: Accelerator = "shift+ctrl+space".parse().unwrap();
        assert_eq!(accel.to_string(), "Ctrl+Shift+Space");
        assert!("Space".parse::<Accelerator>().is_err());
        assert!("Hyper+V".parse::<Accelerator>().is_err());
    }

    #[test]
    fn rejects_duplicate_accelerators_before_touching_backend() {
        let bindings = vec![
            ShortcutBinding::enabled("capture.area", "Ctrl+Shift+K"),
            ShortcutBinding::enabled("capture.window", "Shift+Ctrl+k"),
        ];
        assert!(matches!(
            validate_bindings(&bindings),
            Err(ShortcutError::Duplicate { .. })
        ));
    }

    #[test]
    fn registers_rebinds_disables_resets_and_suspends() {
        let fake = FakeBackend::default();
        let occupied = fake.occupied.clone();
        let mut manager = ShortcutManager::new(fake);
        manager.reset_defaults().unwrap();
        assert_eq!(manager.active().len(), default_bindings().len());
        let bindings = vec![
            ShortcutBinding::enabled("capture.area", "Ctrl+Shift+K"),
            ShortcutBinding {
                action_id: "capture.window".into(),
                accelerator: Some("Ctrl+Shift+2".into()),
                enabled: false,
            },
        ];
        manager.apply(&bindings).unwrap();
        assert_eq!(manager.active().len(), 1);
        assert_eq!(
            manager.active().get("capture.area").unwrap().to_string(),
            "Ctrl+Shift+K"
        );
        assert!(
            !occupied
                .borrow()
                .iter()
                .any(|a| a.to_string() == "Ctrl+Shift+2")
        );
        manager.suspend().unwrap();
        assert!(occupied.borrow().is_empty());
    }

    #[test]
    fn backend_conflict_is_human_readable_and_rolls_back() {
        let fake = FakeBackend::default();
        let occupied = fake.occupied.clone();
        let mut manager = ShortcutManager::new(fake);
        manager
            .apply(&[ShortcutBinding::enabled("capture.area", "Ctrl+Shift+K")])
            .unwrap();
        occupied
            .borrow_mut()
            .insert("Ctrl+Shift+L".parse().unwrap());
        let error = manager
            .apply(&[ShortcutBinding::enabled("capture.area", "Ctrl+Shift+L")])
            .unwrap_err();
        let text = error.to_string();
        assert!(text.contains("already in use"));
        assert_eq!(
            manager.active().get("capture.area").unwrap().to_string(),
            "Ctrl+Shift+K"
        );
        assert!(occupied.borrow().contains(&"Ctrl+Shift+K".parse().unwrap()));
    }

    #[test]
    fn startup_apply_keeps_every_shortcut_that_is_free() {
        let fake = FakeBackend::default();
        let taken: Accelerator = "Ctrl+Shift+1".parse().unwrap();
        fake.occupied.borrow_mut().insert(taken.clone());
        let mut manager = ShortcutManager::new(fake);

        manager.apply_available(&default_bindings()).unwrap();

        assert_eq!(manager.active().len(), default_bindings().len() - 1);
        assert!(!manager.active().contains_key("capture.all_in_one"));
        assert_eq!(manager.conflicts().len(), 1);
        let conflict = &manager.conflicts()[0];
        assert_eq!(conflict.action_id, "capture.all_in_one");
        assert_eq!(conflict.accelerator, "Ctrl+Shift+1");
        assert!(conflict.reason.contains("already in use"));
    }

    #[test]
    fn failed_user_apply_restores_the_partial_set_and_its_conflicts() {
        let fake = FakeBackend::default();
        let occupied = fake.occupied.clone();
        occupied
            .borrow_mut()
            .insert("Ctrl+Shift+L".parse().unwrap());
        let mut manager = ShortcutManager::new(fake);
        manager
            .apply_available(&[
                ShortcutBinding::enabled("capture.area", "Ctrl+Shift+K"),
                ShortcutBinding::enabled("capture.window", "Ctrl+Shift+L"),
            ])
            .unwrap();
        let before = manager.active().clone();
        let conflicts = manager.conflicts().to_vec();

        manager
            .apply(&[
                ShortcutBinding::enabled("capture.area", "Ctrl+Shift+M"),
                ShortcutBinding::enabled("capture.window", "Ctrl+Shift+L"),
            ])
            .unwrap_err();

        assert_eq!(manager.active(), &before);
        assert_eq!(manager.conflicts(), conflicts);
        assert!(occupied.borrow().contains(&"Ctrl+Shift+K".parse().unwrap()));
        assert!(!occupied.borrow().contains(&"Ctrl+Shift+M".parse().unwrap()));

        manager
            .apply(&[ShortcutBinding::enabled("capture.area", "Ctrl+Shift+M")])
            .unwrap();
        assert!(manager.conflicts().is_empty());
    }
}
