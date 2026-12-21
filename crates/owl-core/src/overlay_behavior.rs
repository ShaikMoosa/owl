//! QAH-06 presentation-independent overlay placement and behavior.

use crate::geometry::{MonitorLayout, PointI, RectI};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayAnchor {
    Left,
    Right,
    CursorDisplay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlaySize {
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OverlayBehavior {
    pub anchor: OverlayAnchor,
    pub margin: i32,
    pub gap: i32,
    pub max_stack: usize,
    pub auto_close_ms: Option<u64>,
}

impl Default for OverlayBehavior {
    fn default() -> Self {
        Self {
            anchor: OverlayAnchor::Right,
            margin: 16,
            gap: 10,
            max_stack: 5,
            auto_close_ms: None,
        }
    }
}

impl OverlayBehavior {
    pub fn place(
        &self,
        layout: &MonitorLayout,
        size: OverlaySize,
        cursor: PointI,
    ) -> Option<RectI> {
        let monitor = layout.monitor_at(cursor).or_else(|| layout.primary())?;
        let work = monitor.work_area;
        if work.is_empty() {
            return None;
        }
        let width = size.width.max(1).min(work.width);
        let height = size.height.max(1).min(work.height);
        let anchor = match self.anchor {
            OverlayAnchor::CursorDisplay => {
                if cursor.x - work.x < work.width / 2 {
                    OverlayAnchor::Left
                } else {
                    OverlayAnchor::Right
                }
            }
            other => other,
        };
        let margin = self.margin.max(0);
        let desired_x = match anchor {
            OverlayAnchor::Left => work.x.saturating_add(margin),
            _ => work.right().saturating_sub(margin).saturating_sub(width),
        };
        let x = desired_x.clamp(work.x, work.right().saturating_sub(width));
        let y = work
            .y
            .saturating_add(margin)
            .clamp(work.y, work.bottom().saturating_sub(height));
        Some(RectI::new(x, y, width, height))
    }

    pub fn stack(
        &self,
        layout: &MonitorLayout,
        size: OverlaySize,
        cursor: PointI,
        count: usize,
    ) -> Vec<RectI> {
        let Some(first) = self.place(layout, size, cursor) else {
            return Vec::new();
        };
        let monitor = layout.monitor_at(cursor).or_else(|| layout.primary());
        let Some(monitor) = monitor else {
            return Vec::new();
        };
        let bottom = monitor
            .work_area
            .bottom()
            .saturating_sub(self.margin.max(0));
        let limit = count.min(self.max_stack.max(1));
        let mut result = Vec::new();
        for index in 0..limit {
            let offset = i32::try_from(index)
                .unwrap_or(i32::MAX)
                .saturating_mul(first.height.saturating_add(self.gap.max(0)));
            let y = first.y.saturating_add(offset);
            if index > 0 && y.saturating_add(first.height) > bottom {
                break;
            }
            result.push(RectI::new(first.x, y, first.width, first.height));
        }
        result
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayController {
    behavior: OverlayBehavior,
    stack: VecDeque<String>,
    hidden: bool,
    hovered: bool,
    remaining_ms: Option<u64>,
}

impl OverlayController {
    pub fn new(behavior: OverlayBehavior) -> Self {
        Self {
            behavior,
            stack: VecDeque::new(),
            hidden: false,
            hovered: false,
            remaining_ms: None,
        }
    }
    pub fn behavior(&self) -> &OverlayBehavior {
        &self.behavior
    }
    pub fn stack(&self) -> &VecDeque<String> {
        &self.stack
    }
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }
    pub fn remaining_ms(&self) -> Option<u64> {
        self.remaining_ms
    }
    pub fn is_visible(&self) -> bool {
        !self.hidden && !self.stack.is_empty()
    }

    pub fn update_behavior(&mut self, behavior: OverlayBehavior) {
        self.behavior = behavior;
        while self.stack.len() > self.behavior.max_stack.max(1) {
            self.stack.pop_front();
        }
        self.remaining_ms = if self.stack.is_empty() {
            None
        } else {
            self.behavior.auto_close_ms
        };
    }

    /// A rapid capture stacks newest on top, evicting the oldest beyond max_stack.
    pub fn open(&mut self, card_id: impl Into<String>) {
        let id = card_id.into();
        if let Some(position) = self.stack.iter().position(|item| item == &id) {
            self.stack.remove(position);
        }
        self.stack.push_back(id);
        while self.stack.len() > self.behavior.max_stack.max(1) {
            self.stack.pop_front();
        }
        self.remaining_ms = self.behavior.auto_close_ms;
    }

    pub fn close(&mut self, card_id: &str) -> bool {
        let Some(position) = self.stack.iter().position(|item| item == card_id) else {
            return false;
        };
        self.stack.remove(position);
        if self.stack.is_empty() {
            self.remaining_ms = None;
        }
        true
    }

    pub fn temporarily_hide(&mut self) -> bool {
        if self.hidden || self.stack.is_empty() {
            return false;
        }
        self.hidden = true;
        true
    }

    pub fn restore(&mut self) -> bool {
        if !self.hidden {
            return false;
        }
        self.hidden = false;
        true
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    pub fn keyboard_activity(&mut self) {
        if !self.stack.is_empty() {
            self.remaining_ms = self.behavior.auto_close_ms;
        }
    }

    /// Advance the injected clock. Hidden or hovered overlays pause. Returns
    /// card ids closed by timeout (oldest first; whole stack when empty-timer hits).
    pub fn advance(&mut self, delta_ms: u64) -> Vec<String> {
        if self.hidden || self.hovered || self.stack.is_empty() {
            return Vec::new();
        }
        let Some(remaining) = self.remaining_ms.as_mut() else {
            return Vec::new();
        };
        *remaining = remaining.saturating_sub(delta_ms);
        if *remaining > 0 {
            return Vec::new();
        }
        self.remaining_ms = None;
        self.stack.drain(..).collect()
    }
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
    fn size() -> OverlaySize {
        OverlaySize {
            width: 420,
            height: 260,
        }
    }

    #[test]
    fn placement_uses_cursor_monitor_work_area_and_never_offscreen() {
        let b = OverlayBehavior {
            anchor: OverlayAnchor::Right,
            margin: 16,
            ..Default::default()
        };
        let right = b.place(&layout(), size(), PointI::new(500, 100)).unwrap();
        assert_eq!(right, RectI::new(2560 - 16 - 420, 16, 420, 260));
        let left = b.place(&layout(), size(), PointI::new(-500, 100)).unwrap();
        assert_eq!(left, RectI::new(-16 - 420, 16, 420, 260));
        let oversized = b
            .place(
                &layout(),
                OverlaySize {
                    width: 9000,
                    height: 9000,
                },
                PointI::new(60, 10),
            )
            .unwrap();
        assert_eq!((oversized.width, oversized.height), (2560, 1040));
    }

    #[test]
    fn cursor_anchor_picks_screen_half_and_stacks_within_work_area() {
        let b = OverlayBehavior {
            anchor: OverlayAnchor::CursorDisplay,
            margin: 10,
            gap: 10,
            max_stack: 4,
            auto_close_ms: None,
        };
        assert_eq!(
            b.place(&layout(), size(), PointI::new(50, 100)).unwrap().x,
            10
        );
        assert_eq!(
            b.place(&layout(), size(), PointI::new(1500, 100))
                .unwrap()
                .x,
            2560 - 10 - 420
        );
        let stack = b.stack(&layout(), size(), PointI::new(1500, 100), 10);
        assert_eq!(stack.len(), 3); // 3*(260+10) fits in 1040 height with margins; fourth would exceed
        assert!(stack.windows(2).all(|p| p[0].bottom() + 10 == p[1].y));
    }

    #[test]
    fn rapid_captures_stack_dedupe_evict_and_autoclose_pauses_on_hover() {
        let b = OverlayBehavior {
            max_stack: 3,
            auto_close_ms: Some(5000),
            ..Default::default()
        };
        let mut c = OverlayController::new(b);
        for id in ["e1", "e2", "e2", "e3", "e4"] {
            c.open(id);
        }
        assert_eq!(
            c.stack().iter().map(String::as_str).collect::<Vec<_>>(),
            vec!["e2", "e3", "e4"]
        );
        assert!(c.is_visible());
        assert!(c.advance(4999).is_empty());
        c.set_hovered(true);
        assert!(c.advance(50_000).is_empty());
        assert_eq!(c.remaining_ms(), Some(1));
        c.set_hovered(false);
        assert_eq!(c.advance(1), vec!["e2", "e3", "e4"]);
        assert!(!c.is_visible());
        assert_eq!(c.remaining_ms(), None);
    }

    #[test]
    fn hide_remembers_session_and_pauses_timer_keyboard_resets_and_prefs_live_update() {
        let mut c = OverlayController::new(OverlayBehavior {
            auto_close_ms: Some(5000),
            ..Default::default()
        });
        c.open("a1");
        c.open("a2");
        assert!(c.advance(1000).is_empty());
        assert!(c.temporarily_hide());
        assert!(!c.is_visible());
        assert!(c.advance(10_000).is_empty());
        assert!(c.restore());
        assert_eq!(c.stack().len(), 2);
        assert_eq!(c.remaining_ms(), Some(4000));
        c.keyboard_activity();
        assert_eq!(c.remaining_ms(), Some(5000));
        c.update_behavior(OverlayBehavior {
            auto_close_ms: None,
            ..c.behavior().clone()
        });
        assert!(c.advance(50_000).is_empty());
        let restored: OverlayController =
            serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(restored, c);
        assert!(!c.close("missing") && c.close("a1"));
        assert_eq!(c.stack().len(), 1);
    }
}
