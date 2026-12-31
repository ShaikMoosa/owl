//! CAP-05 policy for replaying the last physical selection per display.

use crate::geometry::{MonitorLayout, RectI};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PreviousAreaError {
    #[error("display {0} is not in the current layout")]
    UnknownMonitor(String),
    #[error("selection rectangle is empty")]
    EmptySelection,
    #[error("selection rectangle is outside the selected display")]
    OutsideMonitor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FallbackReason {
    DisplayDisconnected,
    BoundsChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PreviousAreaResolution {
    None,
    Recapture {
        monitor_id: String,
        physical_rect: RectI,
        logical_rect: RectI,
    },
    FallbackToArea {
        reason: FallbackReason,
        message: String,
    },
}

/// The last area, as kept between runs: a display and a rectangle in
/// virtual-desktop physical pixels. No pixels, names or paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedArea {
    pub monitor_id: String,
    pub physical: RectI,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RememberedArea {
    physical: RectI,
    monitor_id: String,
    used_seq: u64,
}

#[derive(Debug, Default)]
pub struct PreviousAreaStore {
    areas: BTreeMap<String, RememberedArea>,
    last_monitor_id: Option<String>,
    next_seq: u64,
}

impl PreviousAreaStore {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn len(&self) -> usize {
        self.areas.len()
    }
    pub fn is_empty(&self) -> bool {
        self.areas.is_empty()
    }
    pub fn last_monitor_id(&self) -> Option<&str> {
        self.last_monitor_id.as_deref()
    }

    /// Take back an area saved earlier. It is not checked here: `resolve` says
    /// whether the displays of today can still show it.
    pub fn restore(&mut self, saved: SavedArea) {
        if saved.physical.is_empty() {
            return;
        }
        self.next_seq = self.next_seq.saturating_add(1);
        self.last_monitor_id = Some(saved.monitor_id.clone());
        self.areas.insert(
            saved.monitor_id.clone(),
            RememberedArea {
                physical: saved.physical,
                monitor_id: saved.monitor_id,
                used_seq: self.next_seq,
            },
        );
    }

    /// Validate and remember an exact virtual-desktop physical rectangle.
    pub fn remember(
        &mut self,
        monitor_id: &str,
        selection: RectI,
        layout: &MonitorLayout,
    ) -> Result<(), PreviousAreaError> {
        let monitor = layout
            .monitors
            .iter()
            .find(|m| m.id == monitor_id)
            .ok_or_else(|| PreviousAreaError::UnknownMonitor(monitor_id.to_string()))?;
        if selection.is_empty() {
            return Err(PreviousAreaError::EmptySelection);
        }
        if monitor.bounds.intersection(&selection) != Some(selection) {
            return Err(PreviousAreaError::OutsideMonitor);
        }
        self.next_seq = self.next_seq.saturating_add(1);
        self.areas.insert(
            monitor_id.to_string(),
            RememberedArea {
                physical: selection,
                monitor_id: monitor_id.to_string(),
                used_seq: self.next_seq,
            },
        );
        self.last_monitor_id = Some(monitor_id.to_string());
        Ok(())
    }

    pub fn resolve(&self, layout: &MonitorLayout) -> PreviousAreaResolution {
        let Some(id) = self.last_monitor_id.as_deref() else {
            return PreviousAreaResolution::None;
        };
        let Some(area) = self.areas.get(id) else {
            return PreviousAreaResolution::None;
        };
        let Some(monitor) = layout.monitors.iter().find(|m| m.id == area.monitor_id) else {
            return PreviousAreaResolution::FallbackToArea {
                reason: FallbackReason::DisplayDisconnected,
                message: format!(
                    "Previous area on {} is unavailable because the display was disconnected. Choose a new area.",
                    area.monitor_id
                ),
            };
        };
        if monitor.bounds.intersection(&area.physical) != Some(area.physical) {
            return PreviousAreaResolution::FallbackToArea {
                reason: FallbackReason::BoundsChanged,
                message: format!(
                    "Previous area on {} is outside the current bounds; the display layout changed. Choose a new area.",
                    area.monitor_id
                ),
            };
        }
        PreviousAreaResolution::Recapture {
            monitor_id: area.monitor_id.clone(),
            physical_rect: area.physical,
            logical_rect: monitor.physical_to_logical(area.physical),
        }
    }

    pub fn forget(&mut self, monitor_id: &str) -> bool {
        let removed = self.areas.remove(monitor_id).is_some();
        if self.last_monitor_id.as_deref() == Some(monitor_id) {
            self.last_monitor_id = self
                .areas
                .values()
                .max_by_key(|area| area.used_seq)
                .map(|area| area.monitor_id.clone());
        }
        removed
    }

    pub fn clear(&mut self) {
        self.areas.clear();
        self.last_monitor_id = None;
        self.next_seq = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Dpi, MonitorGeometry, RectI};

    fn monitor(id: &str, x: i32, w: i32, dpi: u32, primary: bool) -> MonitorGeometry {
        MonitorGeometry {
            id: id.into(),
            device_name: format!("\\\\.\\{id}"),
            bounds: RectI::new(x, 0, w, 1080),
            work_area: RectI::new(x, 0, w, 1040),
            dpi: Dpi::new(dpi, dpi),
            refresh_hz: Some(60),
            primary,
        }
    }

    fn layout() -> MonitorLayout {
        MonitorLayout {
            monitors: vec![
                monitor("display-left", -1920, 1920, 144, false),
                monitor("display-right", 0, 2560, 192, true),
            ],
        }
    }

    #[test]
    fn remembers_and_replays_exact_physical_selection() {
        let layout = layout();
        let mut store = PreviousAreaStore::new();
        let selection = RectI::new(-1500, 100, 640, 360);
        store.remember("display-left", selection, &layout).unwrap();
        assert_eq!(store.len(), 1);
        assert_eq!(store.last_monitor_id(), Some("display-left"));
        match store.resolve(&layout) {
            PreviousAreaResolution::Recapture {
                monitor_id,
                physical_rect,
                logical_rect,
            } => {
                assert_eq!(monitor_id, "display-left");
                assert_eq!(physical_rect, selection);
                assert_eq!(
                    logical_rect,
                    layout.monitors[0].physical_to_logical(selection)
                );
            }
            other => panic!("expected recapture, got {other:?}"),
        }
    }

    #[test]
    fn unchanged_physical_rect_survives_dpi_change_with_new_logical_mapping() {
        let original = layout();
        let mut store = PreviousAreaStore::new();
        let selection = RectI::new(-1500, 100, 640, 360);
        store
            .remember("display-left", selection, &original)
            .unwrap();
        let mut changed = original.clone();
        changed.monitors[0].dpi = Dpi::new(120, 120);
        let (_, physical, logical) = store.resolve(&changed).unwrap_recapture();
        assert_eq!(physical, selection);
        assert_eq!(logical, changed.monitors[0].physical_to_logical(selection));
    }

    #[test]
    fn disconnected_display_returns_clear_area_fallback() {
        let mut store = PreviousAreaStore::new();
        store
            .remember("display-left", RectI::new(-1500, 100, 640, 360), &layout())
            .unwrap();
        let only_right = MonitorLayout {
            monitors: vec![layout().monitors[1].clone()],
        };
        match store.resolve(&only_right) {
            PreviousAreaResolution::FallbackToArea { reason, message } => {
                assert_eq!(reason, FallbackReason::DisplayDisconnected);
                assert!(message.contains("display-left"));
                assert!(message.contains("Choose a new area"));
            }
            other => panic!("expected fallback, got {other:?}"),
        }
    }

    #[test]
    fn changed_bounds_return_fallback_not_stale_capture() {
        let mut store = PreviousAreaStore::new();
        let selection = RectI::new(-1500, 100, 640, 360);
        store
            .remember("display-left", selection, &layout())
            .unwrap();
        let mut changed = layout();
        changed.monitors[0].bounds = RectI::new(-1000, 0, 1000, 1080);
        match store.resolve(&changed) {
            PreviousAreaResolution::FallbackToArea { reason, message } => {
                assert_eq!(reason, FallbackReason::BoundsChanged);
                assert!(message.contains("display layout changed"));
            }
            other => panic!("expected fallback, got {other:?}"),
        }
    }

    #[test]
    fn invalid_selection_or_unknown_display_is_rejected_atomically() {
        let layout = layout();
        let mut store = PreviousAreaStore::new();
        assert_eq!(store.resolve(&layout), PreviousAreaResolution::None);
        assert_eq!(
            store
                .remember("missing", RectI::new(0, 0, 10, 10), &layout)
                .unwrap_err(),
            PreviousAreaError::UnknownMonitor("missing".into())
        );
        assert_eq!(
            store
                .remember("display-left", RectI::new(0, 0, 0, 10), &layout)
                .unwrap_err(),
            PreviousAreaError::EmptySelection
        );
        assert_eq!(
            store
                .remember("display-left", RectI::new(-100, 0, 200, 100), &layout)
                .unwrap_err(),
            PreviousAreaError::OutsideMonitor
        );
        assert_eq!(store.len(), 0);
        assert_eq!(store.last_monitor_id(), None);
    }

    #[test]
    fn most_recent_monitor_wins_and_forget_or_clear_removes_memory() {
        let layout = layout();
        let mut store = PreviousAreaStore::new();
        store
            .remember("display-left", RectI::new(-1500, 100, 640, 360), &layout)
            .unwrap();
        store
            .remember("display-right", RectI::new(100, 100, 500, 300), &layout)
            .unwrap();
        assert_eq!(store.last_monitor_id(), Some("display-right"));
        assert_eq!(store.resolve(&layout).unwrap_recapture().0, "display-right");
        store.forget("display-right");
        assert_eq!(store.last_monitor_id(), Some("display-left"));
        assert_eq!(store.resolve(&layout).unwrap_recapture().0, "display-left");
        store.clear();
        assert_eq!(store.len(), 0);
        assert_eq!(store.resolve(&layout), PreviousAreaResolution::None);
    }

    #[test]
    fn forget_falls_back_to_true_recency_not_monitor_id_sorting() {
        let mut layout = layout();
        layout
            .monitors
            .push(monitor("display-aaa", -3840, 1920, 96, false));
        let mut store = PreviousAreaStore::new();
        store
            .remember("display-left", RectI::new(-1500, 100, 640, 360), &layout)
            .unwrap();
        store
            .remember("display-aaa", RectI::new(-3500, 100, 500, 300), &layout)
            .unwrap();
        store
            .remember("display-right", RectI::new(100, 100, 500, 300), &layout)
            .unwrap();
        store.forget("display-right");
        assert_eq!(store.last_monitor_id(), Some("display-aaa"));
        store.forget("display-aaa");
        assert_eq!(store.last_monitor_id(), Some("display-left"));
    }

    impl PreviousAreaResolution {
        fn unwrap_recapture(&self) -> (&str, RectI, RectI) {
            match self {
                PreviousAreaResolution::Recapture {
                    monitor_id,
                    physical_rect,
                    logical_rect,
                } => (monitor_id, *physical_rect, *logical_rect),
                other => panic!("expected recapture, got {other:?}"),
            }
        }
    }
}
