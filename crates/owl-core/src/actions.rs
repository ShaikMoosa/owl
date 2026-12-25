use serde::Serialize;
use std::fmt;

/// The one public contract version for command discovery and dispatch.
pub const ACTION_CONTRACT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionCategory {
    Capture,
    Overlay,
    Library,
    Editor,
    Recording,
    Preferences,
    App,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActionDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub category: ActionCategory,
    pub default_accelerator: Option<&'static str>,
    /// True when the command may create, modify or delete user data.
    pub mutates_data: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionContract<'a> {
    pub schema_version: u32,
    pub actions: &'a [ActionDescriptor],
}

/// Canonical vocabulary. Ordering is stable and snapshotted for the renderer.
pub const ACTIONS: &[ActionDescriptor] = &[
    ActionDescriptor {
        id: "capture.all_in_one",
        label: "Open All-In-One capture",
        description: "Open the capture bar and choose a capture mode.",
        category: ActionCategory::Capture,
        default_accelerator: Some("Ctrl+Shift+1"),
        mutates_data: false,
    },
    ActionDescriptor {
        id: "capture.area",
        label: "Capture area",
        description: "Select a region of the desktop to capture.",
        category: ActionCategory::Capture,
        default_accelerator: Some("Ctrl+Shift+4"),
        mutates_data: true,
    },
    ActionDescriptor {
        id: "capture.previous_area",
        label: "Capture previous area",
        description: "Repeat the last area capture on the same display.",
        category: ActionCategory::Capture,
        default_accelerator: None,
        mutates_data: true,
    },
    ActionDescriptor {
        id: "capture.fullscreen",
        label: "Capture fullscreen",
        description: "Capture the display under the pointer.",
        category: ActionCategory::Capture,
        default_accelerator: Some("Ctrl+Shift+3"),
        mutates_data: true,
    },
    ActionDescriptor {
        id: "capture.window",
        label: "Capture window",
        description: "Select a window, including occluded content.",
        category: ActionCategory::Capture,
        default_accelerator: Some("Ctrl+Shift+2"),
        mutates_data: true,
    },
    ActionDescriptor {
        id: "capture.scrolling",
        label: "Scrolling capture",
        description: "Capture content beyond the visible fold and stitch it.",
        category: ActionCategory::Capture,
        default_accelerator: None,
        mutates_data: true,
    },
    ActionDescriptor {
        id: "capture.timer",
        label: "Timed capture",
        description: "Start a configurable countdown before capturing.",
        category: ActionCategory::Capture,
        default_accelerator: None,
        mutates_data: true,
    },
    ActionDescriptor {
        id: "capture.text",
        label: "Capture text",
        description: "Recognise on-device text from a screen region.",
        category: ActionCategory::Capture,
        default_accelerator: Some("Ctrl+Shift+T"),
        mutates_data: false,
    },
    ActionDescriptor {
        id: "record.video",
        label: "Record video",
        description: "Record a region, window or display to MP4/GIF or Studio.",
        category: ActionCategory::Recording,
        default_accelerator: Some("Ctrl+Shift+5"),
        mutates_data: true,
    },
    ActionDescriptor {
        id: "record.gif",
        label: "Record GIF",
        description: "Record a short clip directly to an optimised GIF.",
        category: ActionCategory::Recording,
        default_accelerator: None,
        mutates_data: true,
    },
    ActionDescriptor {
        id: "record.studio",
        label: "Record in Studio Mode",
        description: "Start a signal-recording session editable after capture.",
        category: ActionCategory::Recording,
        default_accelerator: None,
        mutates_data: true,
    },
    ActionDescriptor {
        id: "overlay.copy",
        label: "Copy capture",
        description: "Copy the latest capture to the clipboard.",
        category: ActionCategory::Overlay,
        default_accelerator: Some("Ctrl+C"),
        mutates_data: false,
    },
    ActionDescriptor {
        id: "overlay.save",
        label: "Save capture",
        description: "Save the latest capture to the configured export folder.",
        category: ActionCategory::Overlay,
        default_accelerator: Some("Ctrl+S"),
        mutates_data: true,
    },
    ActionDescriptor {
        id: "overlay.annotate",
        label: "Annotate capture",
        description: "Open the latest still capture in the image editor.",
        category: ActionCategory::Overlay,
        default_accelerator: Some("Ctrl+E"),
        mutates_data: true,
    },
    ActionDescriptor {
        id: "overlay.pin",
        label: "Pin to screen",
        description: "Create an always-on-top pinned window from the capture.",
        category: ActionCategory::Overlay,
        default_accelerator: Some("Ctrl+P"),
        mutates_data: true,
    },
    ActionDescriptor {
        id: "overlay.upload",
        label: "Upload to Owl Cloud",
        description: "Explicitly queue the capture for cloud upload.",
        category: ActionCategory::Overlay,
        default_accelerator: Some("Ctrl+U"),
        mutates_data: true,
    },
    ActionDescriptor {
        id: "history.open",
        label: "Open capture history",
        description: "Open searchable local capture history.",
        category: ActionCategory::Library,
        default_accelerator: None,
        mutates_data: false,
    },
    ActionDescriptor {
        id: "overlay.hide",
        label: "Hide overlays",
        description: "Temporarily hide Quick Access and other Owl overlays.",
        category: ActionCategory::Overlay,
        default_accelerator: Some("Ctrl+Shift+H"),
        mutates_data: false,
    },
    ActionDescriptor {
        id: "editor.annotate",
        label: "Open Annotate",
        description: "Open the image annotation workspace.",
        category: ActionCategory::Editor,
        default_accelerator: None,
        mutates_data: false,
    },
    ActionDescriptor {
        id: "editor.studio",
        label: "Open Studio editor",
        description: "Open the video editing workspace.",
        category: ActionCategory::Editor,
        default_accelerator: None,
        mutates_data: false,
    },
    ActionDescriptor {
        id: "settings.open",
        label: "Open Owl settings",
        description: "Open preferences, optionally on a specific section.",
        category: ActionCategory::Preferences,
        default_accelerator: Some("Ctrl+,"),
        mutates_data: false,
    },
    ActionDescriptor {
        id: "app.quit",
        label: "Quit Owl",
        description: "Exit the tray agent after finishing active work.",
        category: ActionCategory::App,
        default_accelerator: None,
        mutates_data: false,
    },
];

pub fn registry() -> &'static [ActionDescriptor] {
    ACTIONS
}

pub fn contract() -> ActionContract<'static> {
    ActionContract {
        schema_version: ACTION_CONTRACT_VERSION,
        actions: ACTIONS,
    }
}

pub fn find(id: &str) -> Option<&'static ActionDescriptor> {
    ACTIONS.iter().find(|action| action.id == id)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DispatchError {
    #[error("unknown action: {0}")]
    UnknownAction(String),
}

/// Validate a renderer-originated action id against the registry.
///
/// Platform execution is intentionally separate: this is the boundary every
/// menu, shortcut, IPC caller and `owl://` request must pass through first.
pub fn validate_action(id: &str) -> Result<&'static ActionDescriptor, DispatchError> {
    find(id).ok_or_else(|| DispatchError::UnknownAction(id.to_string()))
}

impl fmt::Display for ActionDescriptor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::HashSet;

    #[test]
    fn contract_snapshot_is_current() {
        let actual = serde_json::to_value(contract()).expect("contract serializes");
        let expected: Value =
            serde_json::from_str(include_str!("../../../contracts/actions.golden.json"))
                .expect("snapshot is valid JSON");
        assert_eq!(
            actual, expected,
            "run `npm run contracts` to refresh snapshot"
        );
    }

    #[test]
    fn ids_and_default_accelerators_are_unique() {
        let mut ids = HashSet::new();
        let mut accelerators = HashSet::new();
        for action in ACTIONS {
            assert!(ids.insert(action.id), "duplicate id: {}", action.id);
            assert!(
                action
                    .id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '.' || c == '_'),
                "invalid action id: {}",
                action.id
            );
            if let Some(accelerator) = action.default_accelerator {
                assert!(
                    accelerators.insert(accelerator),
                    "duplicate accelerator: {accelerator}"
                );
            }
            assert!(!action.label.trim().is_empty());
        }
    }

    /// The defaults shown in the Figma design (Settings > Shortcuts and the
    /// menus). An action the design leaves unassigned has no default.
    #[test]
    fn default_accelerators_match_the_design() {
        let defaults: Vec<_> = ACTIONS
            .iter()
            .filter_map(|action| action.default_accelerator.map(|keys| (action.id, keys)))
            .collect();
        assert_eq!(
            defaults,
            [
                ("capture.all_in_one", "Ctrl+Shift+1"),
                ("capture.area", "Ctrl+Shift+4"),
                ("capture.fullscreen", "Ctrl+Shift+3"),
                ("capture.window", "Ctrl+Shift+2"),
                ("capture.text", "Ctrl+Shift+T"),
                ("record.video", "Ctrl+Shift+5"),
                ("overlay.copy", "Ctrl+C"),
                ("overlay.save", "Ctrl+S"),
                ("overlay.annotate", "Ctrl+E"),
                ("overlay.pin", "Ctrl+P"),
                ("overlay.upload", "Ctrl+U"),
                ("overlay.hide", "Ctrl+Shift+H"),
                ("settings.open", "Ctrl+,"),
            ]
        );
    }

    #[test]
    fn all_in_one_exposes_the_seven_researched_capture_modes() {
        let tools = [
            "capture.area",
            "capture.fullscreen",
            "capture.window",
            "capture.scrolling",
            "capture.timer",
            "capture.text",
            "record.video",
        ];
        for id in tools {
            assert!(find(id).is_some(), "missing All-In-One tool: {id}");
        }
    }

    #[test]
    fn validation_accepts_known_and_rejects_unknown() {
        assert_eq!(validate_action("capture.area").unwrap().id, "capture.area");
        assert_eq!(
            validate_action("shell.run").unwrap_err(),
            DispatchError::UnknownAction("shell.run".into())
        );
    }
}
