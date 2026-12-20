//! Physical/logical display geometry shared by capture, overlays and history.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointI {
    pub x: i32,
    pub y: i32,
}

impl PointI {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl RectI {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(self) -> i32 {
        self.x.saturating_add(self.width)
    }

    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.height)
    }

    pub const fn is_empty(self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    pub fn contains(self, point: PointI) -> bool {
        !self.is_empty()
            && point.x >= self.x
            && point.x < self.right()
            && point.y >= self.y
            && point.y < self.bottom()
    }

    pub fn intersects(self, other: &Self) -> bool {
        self.intersection(other).is_some()
    }

    pub fn intersection(self, other: &Self) -> Option<Self> {
        if self.is_empty() || other.is_empty() {
            return None;
        }
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right <= left || bottom <= top {
            None
        } else {
            Some(Self::new(left, top, right - left, bottom - top))
        }
    }

    pub fn union(self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return self;
        }
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Self::new(left, top, right - left, bottom - top)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dpi {
    pub x: u32,
    pub y: u32,
}

impl Dpi {
    pub const fn new(x: u32, y: u32) -> Self {
        Self { x, y }
    }

    pub fn scale_x(self) -> f64 {
        self.x.max(1) as f64 / 96.0
    }

    pub fn scale_y(self) -> f64 {
        self.y.max(1) as f64 / 96.0
    }
}

impl Default for Dpi {
    fn default() -> Self {
        Self { x: 96, y: 96 }
    }
}

fn round_div(numerator: i64, denominator: i64) -> i64 {
    debug_assert!(denominator > 0);
    if numerator >= 0 {
        (numerator + denominator / 2) / denominator
    } else {
        -((-numerator + denominator / 2) / denominator)
    }
}

fn scale_edge(value: i32, dpi: u32) -> i32 {
    round_div(i64::from(value) * i64::from(dpi.max(1)), 96) as i32
}

fn unscale_edge(value: i32, dpi: u32) -> i32 {
    round_div(i64::from(value) * 96, i64::from(dpi.max(1))) as i32
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorGeometry {
    /// Stable id derived from the OS display device name, not enumeration order.
    pub id: String,
    pub device_name: String,
    /// Physical virtual-desktop bounds.
    pub bounds: RectI,
    /// Physical work area excluding taskbar/reserved app bars.
    pub work_area: RectI,
    pub dpi: Dpi,
    pub refresh_hz: Option<u32>,
    pub primary: bool,
}

impl MonitorGeometry {
    /// Convert a rectangle expressed in DIPs local to this monitor (origin 0,0)
    /// into virtual-desktop physical pixels. Each edge is rounded separately.
    pub fn logical_to_physical(&self, logical: RectI) -> RectI {
        let left = scale_edge(logical.x, self.dpi.x);
        let top = scale_edge(logical.y, self.dpi.y);
        let right = scale_edge(logical.right(), self.dpi.x);
        let bottom = scale_edge(logical.bottom(), self.dpi.y);
        RectI::new(
            self.bounds.x.saturating_add(left),
            self.bounds.y.saturating_add(top),
            right.saturating_sub(left),
            bottom.saturating_sub(top),
        )
    }

    /// Convert a virtual-desktop physical rectangle back to monitor-local DIPs.
    pub fn physical_to_logical(&self, physical: RectI) -> RectI {
        let left = unscale_edge(physical.x.saturating_sub(self.bounds.x), self.dpi.x);
        let top = unscale_edge(physical.y.saturating_sub(self.bounds.y), self.dpi.y);
        let right = unscale_edge(physical.right().saturating_sub(self.bounds.x), self.dpi.x);
        let bottom = unscale_edge(physical.bottom().saturating_sub(self.bounds.y), self.dpi.y);
        RectI::new(
            left,
            top,
            right.saturating_sub(left),
            bottom.saturating_sub(top),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorLayout {
    pub monitors: Vec<MonitorGeometry>,
}

impl MonitorLayout {
    pub fn virtual_bounds(&self) -> Option<RectI> {
        self.monitors
            .iter()
            .map(|monitor| monitor.bounds)
            .reduce(|acc, rect| acc.union(&rect))
    }

    pub fn primary(&self) -> Option<&MonitorGeometry> {
        self.monitors
            .iter()
            .find(|monitor| monitor.primary)
            .or_else(|| self.monitors.first())
    }

    pub fn monitor_at(&self, point: PointI) -> Option<&MonitorGeometry> {
        self.monitors
            .iter()
            .find(|monitor| monitor.bounds.contains(point))
    }

    /// Recover a restored window into a currently connected work area. A window
    /// already partly visible stays on its current display; completely offscreen
    /// or oversized windows are placed on the primary work area.
    pub fn clamp_to_work_area(&self, rect: RectI) -> RectI {
        let width = rect.width.max(1);
        let height = rect.height.max(1);
        let normalized = RectI::new(rect.x, rect.y, width, height);
        let Some(_) = self.monitors.first() else {
            return normalized;
        };
        let chosen = self
            .monitors
            .iter()
            .filter_map(|monitor| {
                monitor.work_area.intersection(&normalized).map(|visible| {
                    (
                        i64::from(visible.width) * i64::from(visible.height),
                        monitor,
                    )
                })
            })
            .max_by_key(|(area, _)| *area)
            .map(|(_, monitor)| monitor)
            .or_else(|| self.primary())
            .expect("non-empty monitors checked above");
        let work = chosen.work_area;
        let width = width.min(work.width).max(1);
        let height = height.min(work.height).max(1);
        let max_x = work.right().saturating_sub(width);
        let max_y = work.bottom().saturating_sub(height);
        RectI::new(
            rect.x.clamp(work.x, max_x),
            rect.y.clamp(work.y, max_y),
            width,
            height,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(
        id: &str,
        bounds: RectI,
        work_area: RectI,
        dpi: Dpi,
        primary: bool,
    ) -> MonitorGeometry {
        MonitorGeometry {
            id: id.into(),
            device_name: format!("\\\\.\\{id}"),
            bounds,
            work_area,
            dpi,
            refresh_hz: Some(60),
            primary,
        }
    }

    fn mixed_layout() -> MonitorLayout {
        MonitorLayout {
            monitors: vec![
                monitor(
                    "display-left",
                    RectI::new(-1920, 0, 1920, 1080),
                    RectI::new(-1920, 0, 1920, 1040),
                    Dpi { x: 144, y: 144 },
                    false,
                ),
                monitor(
                    "display-right",
                    RectI::new(0, 0, 2560, 1440),
                    RectI::new(0, 0, 2560, 1400),
                    Dpi { x: 192, y: 192 },
                    true,
                ),
            ],
        }
    }

    #[test]
    fn negative_origin_mixed_dpi_roundtrips_contiguously() {
        let layout = mixed_layout();
        let left = &layout.monitors[0];
        let right = &layout.monitors[1];
        let first = RectI::new(0, 0, 640, 360);
        let second = RectI::new(640, 0, 640, 360);
        let p1 = left.logical_to_physical(first);
        let p2 = left.logical_to_physical(second);
        assert_eq!(p1, RectI::new(-1920, 0, 960, 540));
        assert_eq!(p2, RectI::new(-960, 0, 960, 540));
        assert_eq!(p1.right(), p2.x);
        assert_eq!(left.physical_to_logical(p1), first);
        assert_eq!(left.physical_to_logical(p2), second);
        let p3 = right.logical_to_physical(RectI::new(0, 0, 1280, 720));
        assert_eq!(p3, RectI::new(0, 0, 2560, 1440));
        assert_eq!(right.physical_to_logical(p3), RectI::new(0, 0, 1280, 720));
    }

    #[test]
    fn dpi_rounding_uses_edges_not_origin_plus_size() {
        let monitor = monitor(
            "display-125",
            RectI::new(0, 0, 1920, 1080),
            RectI::new(0, 0, 1920, 1040),
            Dpi { x: 120, y: 120 },
            true,
        );
        let physical = monitor.logical_to_physical(RectI::new(1, 1, 1, 1));
        assert_eq!(physical.x, 1);
        assert_eq!(physical.right(), 3);
        assert_eq!(physical.width, 2);
        assert_eq!(physical.y, 1);
        assert_eq!(physical.bottom(), 3);
    }

    #[test]
    fn layout_finds_monitor_and_virtual_bounds() {
        let layout = mixed_layout();
        assert_eq!(
            layout.virtual_bounds(),
            Some(RectI::new(-1920, 0, 4480, 1440))
        );
        assert_eq!(
            layout.monitor_at(PointI::new(-100, 100)).unwrap().id,
            "display-left"
        );
        assert_eq!(
            layout.monitor_at(PointI::new(10, 10)).unwrap().id,
            "display-right"
        );
        assert!(layout.monitor_at(PointI::new(9000, 100)).is_none());
        assert_eq!(layout.primary().unwrap().id, "display-right");
        assert_eq!(layout.monitors[0].id, mixed_layout().monitors[0].id);
    }

    #[test]
    fn clamp_recovers_offscreen_window() {
        let layout = mixed_layout();
        let recovered = layout.clamp_to_work_area(RectI::new(6000, 5000, 800, 600));
        assert_eq!(recovered, RectI::new(1760, 800, 800, 600));
        let oversized = layout.clamp_to_work_area(RectI::new(-8000, -8000, 5000, 3000));
        assert_eq!(oversized, RectI::new(0, 0, 2560, 1400));
        let on_left = layout.clamp_to_work_area(RectI::new(-1500, 20, 500, 300));
        assert_eq!(on_left, RectI::new(-1500, 20, 500, 300));
    }

    #[test]
    fn intersection_union_and_contains() {
        let a = RectI::new(0, 0, 100, 100);
        let b = RectI::new(50, 50, 100, 100);
        assert_eq!(a.intersection(&b), Some(RectI::new(50, 50, 50, 50)));
        assert!(a.intersects(&b));
        assert_eq!(a.union(&b), RectI::new(0, 0, 150, 150));
        assert!(a.contains(PointI::new(0, 0)));
        assert!(a.contains(PointI::new(99, 99)));
        assert!(!a.contains(PointI::new(100, 99)));
        assert!(!a.intersects(&RectI::new(100, 0, 10, 10)));
        assert!(RectI::new(0, 0, 0, 10).is_empty());
    }

    #[test]
    fn negative_top_and_100_percent_monitor_roundtrips_at_seams() {
        let top = monitor(
            "display-top",
            RectI::new(0, -1080, 1920, 1080),
            RectI::new(0, -1080, 1920, 1040),
            Dpi::new(96, 96),
            false,
        );
        let layout = MonitorLayout {
            monitors: vec![
                top.clone(),
                mixed_layout().monitors[0].clone(),
                mixed_layout().monitors[1].clone(),
            ],
        };
        assert_eq!(
            top.logical_to_physical(RectI::new(0, 0, 1920, 1080)),
            top.bounds
        );
        assert_eq!(
            top.physical_to_logical(top.bounds),
            RectI::new(0, 0, 1920, 1080)
        );
        let left = &layout.monitors[1];
        let primary = &layout.monitors[2];
        assert_eq!(
            left.logical_to_physical(RectI::new(0, 0, 1280, 720))
                .right(),
            primary.bounds.x
        );
        assert_eq!(
            top.logical_to_physical(RectI::new(0, 0, 1920, 1080))
                .bottom(),
            primary.bounds.y
        );
        assert_eq!(
            layout.virtual_bounds(),
            Some(RectI::new(-1920, -1080, 4480, 2520))
        );
        let spanning = RectI::new(-960, 0, 1920, 540);
        let left_part = spanning.intersection(&left.bounds).unwrap();
        let right_part = spanning.intersection(&primary.bounds).unwrap();
        assert_eq!(
            left.physical_to_logical(left_part),
            RectI::new(640, 0, 640, 360)
        );
        assert_eq!(
            primary.physical_to_logical(right_part),
            RectI::new(0, 0, 480, 270)
        );
        assert_eq!(left_part.right(), right_part.x);
    }

    #[test]
    fn adjacent_logical_edges_stay_contiguous_across_supported_dpis() {
        for dpi in [96u32, 120, 144, 168, 192] {
            let monitor = monitor(
                "display-rounding",
                RectI::new(-2400, -900, 1920, 1080),
                RectI::new(-2400, -860, 1920, 1040),
                Dpi::new(dpi, dpi),
                false,
            );
            for logical_x in [0, 1, 7, 333, 1279] {
                let first = monitor.logical_to_physical(RectI::new(logical_x, 0, 1, 1));
                let second = monitor.logical_to_physical(RectI::new(logical_x + 1, 0, 1, 1));
                assert_eq!(first.right(), second.x, "dpi={dpi} logical_x={logical_x}");
                assert!(first.width > 0 && second.width > 0);
            }
        }
    }

    #[test]
    fn clamp_keeps_a_window_straddling_the_mixed_dpi_seam_visible() {
        let layout = mixed_layout();
        let mostly_right = layout.clamp_to_work_area(RectI::new(-100, 20, 500, 300));
        assert_eq!(mostly_right, RectI::new(0, 20, 500, 300));
        assert_eq!(
            layout
                .monitor_at(PointI::new(mostly_right.x, mostly_right.y))
                .unwrap()
                .id,
            "display-right"
        );
        let mostly_left = layout.clamp_to_work_area(RectI::new(-800, 20, 1000, 300));
        assert_eq!(mostly_left, RectI::new(-1000, 20, 1000, 300));
        assert_eq!(
            layout
                .monitor_at(PointI::new(mostly_left.x, mostly_left.y))
                .unwrap()
                .id,
            "display-left"
        );
        let left_only = layout.clamp_to_work_area(RectI::new(-1800, 20, 1000, 300));
        assert_eq!(left_only, RectI::new(-1800, 20, 1000, 300));
        assert_eq!(
            layout.monitor_at(PointI::new(-1300, 100)).unwrap().id,
            "display-left"
        );
    }
}
