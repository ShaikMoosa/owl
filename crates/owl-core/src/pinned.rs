//! PIN-01/02 pinned-window controller: geometry, opacity, restart and lock state.

use crate::geometry::{MonitorLayout, PointI, RectI};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PinError {
    #[error("window {0} is not pinned")]
    UnknownWindow(String),
    #[error("pin requires a non-empty source asset id and rectangle")]
    InvalidPin,
    #[error("opacity must be between 10 and 100 percent")]
    InvalidOpacity,
    #[error("cannot disable click-through while lock mode is active; unlock first")]
    Locked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedWindow {
    pub id: String,
    pub asset_id: String,
    pub rect: RectI,
    pub opacity_percent: u8,
    pub aspect_locked: bool,
    aspect_width: u32,
    aspect_height: u32,
    pub monitor_id: String,
    pub locked: bool,
    pub click_through: bool,
}

impl PinnedWindow {
    pub fn lock_indicator_visible(&self) -> bool {
        self.locked
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub restored: Vec<String>,
    pub removed_missing_source: Vec<String>,
    pub clamped: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PinnedManager {
    windows: BTreeMap<String, PinnedWindow>,
    next_id: u64,
}

impl PinnedManager {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn windows(&self) -> impl Iterator<Item = &PinnedWindow> {
        self.windows.values()
    }
    pub fn get(&self, id: &str) -> Option<&PinnedWindow> {
        self.windows.get(id)
    }
    pub fn len(&self) -> usize {
        self.windows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    pub fn pin(
        &mut self,
        asset_id: &str,
        rect: RectI,
        layout: &MonitorLayout,
    ) -> Result<String, PinError> {
        if asset_id.trim().is_empty() || rect.is_empty() {
            return Err(PinError::InvalidPin);
        }
        self.next_id = self.next_id.saturating_add(1);
        let id = format!("pin-{}", self.next_id);
        let clamped = layout.clamp_to_work_area(rect);
        let monitor_id = layout
            .monitor_at(center(clamped))
            .or_else(|| layout.primary())
            .map(|m| m.id.clone())
            .unwrap_or_default();
        self.windows.insert(
            id.clone(),
            PinnedWindow {
                id: id.clone(),
                asset_id: asset_id.into(),
                rect: clamped,
                opacity_percent: 100,
                aspect_locked: false,
                aspect_width: clamped.width.max(1) as u32,
                aspect_height: clamped.height.max(1) as u32,
                monitor_id,
                locked: false,
                click_through: false,
            },
        );
        Ok(id)
    }

    pub fn move_by(
        &mut self,
        id: &str,
        dx: i32,
        dy: i32,
        layout: &MonitorLayout,
    ) -> Result<RectI, PinError> {
        let window = self
            .windows
            .get_mut(id)
            .ok_or_else(|| PinError::UnknownWindow(id.into()))?;
        let moved = RectI::new(
            window.rect.x.saturating_add(dx),
            window.rect.y.saturating_add(dy),
            window.rect.width,
            window.rect.height,
        );
        window.rect = layout.clamp_to_work_area(moved);
        if let Some(monitor) = layout
            .monitor_at(center(window.rect))
            .or_else(|| layout.primary())
        {
            window.monitor_id = monitor.id.clone();
        }
        Ok(window.rect)
    }

    pub fn resize(
        &mut self,
        id: &str,
        width: i32,
        height: i32,
        layout: &MonitorLayout,
    ) -> Result<RectI, PinError> {
        if width <= 0 || height <= 0 {
            return Err(PinError::InvalidPin);
        }
        let window = self
            .windows
            .get_mut(id)
            .ok_or_else(|| PinError::UnknownWindow(id.into()))?;
        let mut w = width;
        let mut h = if window.aspect_locked {
            (((width as i64) * i64::from(window.aspect_height) / i64::from(window.aspect_width))
                .max(1)) as i32
        } else {
            height
        };
        let mut next = layout.clamp_to_work_area(RectI::new(window.rect.x, window.rect.y, w, h));
        if window.aspect_locked && next.width != w {
            w = next.width;
            h = (((w as i64) * i64::from(window.aspect_height) / i64::from(window.aspect_width))
                .max(1)) as i32;
            next = layout.clamp_to_work_area(RectI::new(next.x, next.y, w, h));
        }
        window.rect = next;
        Ok(next)
    }

    pub fn set_aspect_locked(&mut self, id: &str, locked: bool) -> Result<(), PinError> {
        let window = self.window_mut(id)?;
        window.aspect_locked = locked;
        Ok(())
    }

    pub fn set_opacity(&mut self, id: &str, percent: u8) -> Result<(), PinError> {
        if !(10..=100).contains(&percent) {
            return Err(PinError::InvalidOpacity);
        }
        self.window_mut(id)?.opacity_percent = percent;
        Ok(())
    }

    pub fn lock(&mut self, id: &str) -> Result<(), PinError> {
        let window = self.window_mut(id)?;
        window.locked = true;
        window.click_through = true;
        Ok(())
    }

    pub fn unlock(&mut self, id: &str) -> Result<(), PinError> {
        let window = self.window_mut(id)?;
        window.locked = false;
        window.click_through = false;
        Ok(())
    }

    pub fn set_click_through(&mut self, id: &str, enabled: bool) -> Result<(), PinError> {
        let window = self.window_mut(id)?;
        if window.locked && !enabled {
            return Err(PinError::Locked);
        }
        window.click_through = enabled;
        Ok(())
    }

    /// Unpin closes the controller window only; source assets are untouched.
    pub fn close(&mut self, id: &str) -> bool {
        self.windows.remove(id).is_some()
    }

    /// Restart flow: drop pins whose source no longer exists, clamp geometry
    /// against current displays and preserve opacity/aspect/lock preferences.
    pub fn restore(
        &mut self,
        layout: &MonitorLayout,
        available_assets: &BTreeSet<String>,
    ) -> RestoreReport {
        let mut report = RestoreReport::default();
        let ids: Vec<String> = self.windows.keys().cloned().collect();
        for id in ids {
            let missing = self
                .windows
                .get(&id)
                .map(|w| !available_assets.contains(&w.asset_id))
                .unwrap_or(false);
            if missing {
                self.windows.remove(&id);
                report.removed_missing_source.push(id);
                continue;
            }
            let (old, adjusted, monitor_id) = {
                let window = self.windows.get(&id).expect("checked above");
                let adjusted = layout.clamp_to_work_area(window.rect);
                let monitor_id = layout
                    .monitor_at(center(adjusted))
                    .or_else(|| layout.primary())
                    .map(|m| m.id.clone())
                    .unwrap_or_default();
                (window.rect, adjusted, monitor_id)
            };
            if adjusted != old {
                report.clamped.push(id.clone());
            }
            let window = self.windows.get_mut(&id).expect("checked above");
            window.rect = adjusted;
            window.monitor_id = monitor_id;
            report.restored.push(id);
        }
        report
    }

    fn window_mut(&mut self, id: &str) -> Result<&mut PinnedWindow, PinError> {
        self.windows
            .get_mut(id)
            .ok_or_else(|| PinError::UnknownWindow(id.into()))
    }
}

fn center(rect: RectI) -> PointI {
    PointI::new(
        rect.x.saturating_add(rect.width / 2),
        rect.y.saturating_add(rect.height / 2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Dpi, MonitorGeometry};
    fn monitor(id: &str, x: i32, w: i32, primary: bool) -> MonitorGeometry {
        MonitorGeometry {
            id: id.into(),
            device_name: id.into(),
            bounds: RectI::new(x, 0, w, 1080),
            work_area: RectI::new(x, 0, w, 1040),
            dpi: Dpi::new(96, 96),
            refresh_hz: Some(60),
            primary,
        }
    }
    fn layout() -> MonitorLayout {
        MonitorLayout {
            monitors: vec![
                monitor("left", -1920, 1920, false),
                monitor("right", 0, 2560, true),
            ],
        }
    }
    #[test]
    fn pin_clamps_geometry_and_move_stays_on_connected_work_area() {
        let mut m = PinnedManager::new();
        let layout = layout();
        let id = m
            .pin("asset-1", RectI::new(2300, 900, 400, 200), &layout)
            .unwrap();
        assert_eq!(m.get(&id).unwrap().rect, RectI::new(2160, 840, 400, 200));
        let moved = m.move_by(&id, -3000, -800, &layout).unwrap();
        assert_eq!(moved, RectI::new(-840, 40, 400, 200));
        assert_eq!(m.get(&id).unwrap().monitor_id, "left");
        assert!(m.pin("", RectI::new(0, 0, 1, 1), &layout).is_err());
        assert!(matches!(
            m.move_by("missing", 1, 1, &layout),
            Err(PinError::UnknownWindow(_))
        ));
    }
    #[test]
    fn aspect_resize_opacity_and_serialization() {
        let mut m = PinnedManager::new();
        let layout = layout();
        let id = m
            .pin("asset-1", RectI::new(100, 100, 400, 200), &layout)
            .unwrap();
        m.set_aspect_locked(&id, true).unwrap();
        assert_eq!(
            m.resize(&id, 500, 999, &layout).unwrap(),
            RectI::new(100, 100, 500, 250)
        );
        m.set_aspect_locked(&id, false).unwrap();
        assert_eq!(m.resize(&id, 300, 350, &layout).unwrap().height, 350);
        assert_eq!(m.set_opacity(&id, 9), Err(PinError::InvalidOpacity));
        m.set_opacity(&id, 55).unwrap();
        let restored: PinnedManager =
            serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(restored, m);
        assert_eq!(restored.get(&id).unwrap().opacity_percent, 55);
    }
    #[test]
    fn lock_enables_click_through_recovery_and_close_only_unpins() {
        let mut m = PinnedManager::new();
        let layout = layout();
        let id = m
            .pin("asset-1", RectI::new(100, 100, 400, 200), &layout)
            .unwrap();
        m.lock(&id).unwrap();
        let window = m.get(&id).unwrap();
        assert!(window.click_through && window.lock_indicator_visible());
        assert_eq!(m.set_click_through(&id, false), Err(PinError::Locked));
        m.unlock(&id).unwrap();
        assert!(!m.get(&id).unwrap().click_through);
        m.set_click_through(&id, true).unwrap();
        assert!(m.close(&id));
        assert!(m.is_empty());
        assert!(!m.close(&id));
    }
    #[test]
    fn restore_drops_missing_sources_and_clamps_changed_displays() {
        let mut m = PinnedManager::new();
        let old = layout();
        let a = m
            .pin("keep", RectI::new(-900, 100, 300, 200), &old)
            .unwrap();
        let b = m.pin("gone", RectI::new(100, 100, 100, 100), &old).unwrap();
        let mut new = old.clone();
        new.monitors[0].bounds = RectI::new(-800, 0, 800, 1080);
        new.monitors[0].work_area = RectI::new(-800, 0, 800, 1040);
        let report = m.restore(&new, &["keep".to_string()].into_iter().collect());
        assert_eq!(report.removed_missing_source, vec![b.clone()]);
        assert!(report.clamped.contains(&a));
        assert_eq!(report.restored, vec![a.clone()]);
        assert_eq!(m.get(&a).unwrap().rect.x, -800);
        assert!(m.get(&b).is_none());
    }
}
