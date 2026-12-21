//! PLT-05 shared Tauri window recipe descriptors for every Owl surface.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowRole {
    AllInOne,
    AreaOverlay,
    WindowPicker,
    QuickAccess,
    PinnedWindow,
    Editor,
    Studio,
    Settings,
    Cloud,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowRecipe {
    pub label: &'static str,
    pub title: &'static str,
    pub transparent: bool,
    pub decorations: bool,
    pub always_on_top: bool,
    pub skip_taskbar: bool,
    pub resizable: bool,
    pub width: u32,
    pub height: u32,
    pub min_width: Option<u32>,
    pub min_height: Option<u32>,
    pub click_through_default: bool,
    pub timeout_ms: Option<u64>,
}
pub fn recipe(role: WindowRole) -> WindowRecipe {
    match role {
        WindowRole::AreaOverlay => WindowRecipe {
            label: "area-overlay",
            title: "Owl Selection",
            transparent: true,
            decorations: false,
            always_on_top: true,
            skip_taskbar: true,
            resizable: false,
            width: 0,
            height: 0,
            min_width: None,
            min_height: None,
            click_through_default: false,
            timeout_ms: None,
        },
        WindowRole::WindowPicker => WindowRecipe {
            label: "window-picker",
            title: "Choose a Window",
            transparent: true,
            decorations: false,
            always_on_top: true,
            skip_taskbar: true,
            resizable: false,
            width: 0,
            height: 0,
            min_width: None,
            min_height: None,
            click_through_default: false,
            timeout_ms: None,
        },
        WindowRole::QuickAccess => WindowRecipe {
            label: "quick-access",
            title: "Owl Quick Access",
            transparent: true,
            decorations: false,
            always_on_top: true,
            skip_taskbar: true,
            resizable: false,
            width: 440,
            height: 300,
            min_width: None,
            min_height: None,
            click_through_default: false,
            timeout_ms: None,
        },
        WindowRole::PinnedWindow => WindowRecipe {
            label: "pinned",
            title: "Owl Pin",
            transparent: true,
            decorations: false,
            always_on_top: true,
            skip_taskbar: true,
            resizable: true,
            width: 400,
            height: 300,
            min_width: Some(80),
            min_height: Some(80),
            click_through_default: false,
            timeout_ms: None,
        },
        WindowRole::AllInOne => WindowRecipe {
            label: "all-in-one",
            title: "Owl Capture",
            transparent: true,
            decorations: false,
            always_on_top: true,
            skip_taskbar: true,
            resizable: false,
            width: 760,
            height: 48,
            min_width: None,
            min_height: None,
            click_through_default: false,
            timeout_ms: None,
        },
        WindowRole::Editor => WindowRecipe {
            label: "editor",
            title: "Owl Annotate",
            transparent: false,
            decorations: true,
            always_on_top: false,
            skip_taskbar: false,
            resizable: true,
            width: 1280,
            height: 820,
            min_width: Some(960),
            min_height: Some(640),
            click_through_default: false,
            timeout_ms: None,
        },
        WindowRole::Studio => WindowRecipe {
            label: "studio",
            title: "Owl Studio",
            transparent: false,
            decorations: true,
            always_on_top: false,
            skip_taskbar: false,
            resizable: true,
            width: 1440,
            height: 900,
            min_width: Some(1120),
            min_height: Some(720),
            click_through_default: false,
            timeout_ms: None,
        },
        WindowRole::Settings => WindowRecipe {
            label: "settings",
            title: "Owl Settings",
            transparent: false,
            decorations: true,
            always_on_top: false,
            skip_taskbar: false,
            resizable: true,
            width: 1120,
            height: 760,
            min_width: Some(880),
            min_height: Some(600),
            click_through_default: false,
            timeout_ms: None,
        },
        WindowRole::Cloud => WindowRecipe {
            label: "cloud",
            title: "Owl Cloud",
            transparent: false,
            decorations: true,
            always_on_top: false,
            skip_taskbar: false,
            resizable: true,
            width: 1120,
            height: 760,
            min_width: Some(880),
            min_height: Some(600),
            click_through_default: false,
            timeout_ms: None,
        },
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlay_recipes_are_borderless_topmost_and_separate_labels() {
        let roles = [
            WindowRole::AllInOne,
            WindowRole::AreaOverlay,
            WindowRole::WindowPicker,
            WindowRole::QuickAccess,
            WindowRole::PinnedWindow,
            WindowRole::Editor,
            WindowRole::Studio,
            WindowRole::Settings,
            WindowRole::Cloud,
        ];
        let mut labels = std::collections::BTreeSet::new();
        for role in roles {
            let r = recipe(role);
            assert!(labels.insert(r.label), "duplicate label");
        }
        for role in [
            WindowRole::AllInOne,
            WindowRole::AreaOverlay,
            WindowRole::WindowPicker,
            WindowRole::QuickAccess,
            WindowRole::PinnedWindow,
        ] {
            let r = recipe(role);
            assert!(r.transparent && !r.decorations && r.always_on_top && r.skip_taskbar);
        }
        assert!(!recipe(WindowRole::PinnedWindow).click_through_default);
        assert_eq!(recipe(WindowRole::Settings).min_width, Some(880));
    }
}
