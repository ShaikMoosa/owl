//! REC-07 privacy-filtered recording signal samples with deterministic clocks.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaClock {
    anchor_mono_ns: u64,
    anchor_media_ns: u64,
    paused_at: Option<u64>,
    pauses: Vec<(u64, u64)>,
    #[serde(default)]
    jumps: Vec<(u64, u64)>,
}
impl MediaClock {
    pub fn new(anchor_mono_ns: u64) -> Self {
        Self {
            anchor_mono_ns,
            anchor_media_ns: 0,
            paused_at: None,
            pauses: Vec::new(),
            jumps: Vec::new(),
        }
    }
    pub fn to_media_ns(&self, mono_ns: u64) -> Option<u64> {
        if mono_ns < self.anchor_mono_ns || self.paused_at.is_some_and(|p| mono_ns >= p) {
            return None;
        }
        let mut paused = 0u64;
        for (start, end) in &self.pauses {
            if mono_ns <= *start {
                break;
            }
            if mono_ns < *end {
                return None;
            }
            paused = paused.saturating_add(end.saturating_sub(*start));
        }
        let jumped = self
            .jumps
            .iter()
            .filter(|(at, _)| mono_ns >= *at)
            .fold(0u64, |total, (_, delta)| total.saturating_add(*delta));
        Some(
            self.anchor_media_ns
                .saturating_add(mono_ns - self.anchor_mono_ns)
                .saturating_sub(paused)
                .saturating_add(jumped),
        )
    }
    pub fn pause(&mut self, mono_ns: u64) {
        if self.paused_at.is_none() {
            self.paused_at = Some(mono_ns);
        }
    }
    pub fn resume(&mut self, mono_ns: u64) {
        if let Some(start) = self.paused_at.take() {
            self.pauses.push((start, mono_ns.max(start)));
        }
    }
    pub fn advance_media(&mut self, mono_ns: u64, delta_ns: u64) {
        self.jumps.push((mono_ns, delta_ns));
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerSample {
    pub media_ns: u64,
    pub x: i32,
    pub y: i32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalEvent {
    Click {
        media_ns: u64,
        button: MouseButton,
        down: bool,
        x: i32,
        y: i32,
    },
    Key {
        media_ns: u64,
        key: String,
    },
    Focus {
        media_ns: u64,
        app: String,
    },
}
impl SignalEvent {
    pub fn media_ns(&self) -> u64 {
        match self {
            Self::Click { media_ns, .. }
            | Self::Key { media_ns, .. }
            | Self::Focus { media_ns, .. } => *media_ns,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyContext {
    Normal,
    Password,
    ShortcutOnly,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecorderPrivacy {
    pub allow_text_keystrokes: bool,
    pub record_command_keys: bool,
}
impl Default for RecorderPrivacy {
    fn default() -> Self {
        Self {
            allow_text_keystrokes: true,
            record_command_keys: true,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingSignals {
    pub clock: MediaClock,
    pub pointer: Vec<PointerSample>,
    pub events: Vec<SignalEvent>,
    pub suppressed_keys: u64,
}

pub struct SignalRecorder {
    clock: MediaClock,
    privacy: RecorderPrivacy,
    pub signals: RecordingSignals,
}
impl SignalRecorder {
    pub fn new(anchor_mono_ns: u64, privacy: RecorderPrivacy) -> Self {
        let clock = MediaClock::new(anchor_mono_ns);
        Self {
            clock: clock.clone(),
            privacy,
            signals: RecordingSignals {
                clock,
                pointer: Vec::new(),
                events: Vec::new(),
                suppressed_keys: 0,
            },
        }
    }
    fn sync(&mut self) {
        self.signals.clock = self.clock.clone();
    }
    pub fn pause(&mut self, mono_ns: u64) {
        self.clock.pause(mono_ns);
        self.sync();
    }
    pub fn resume(&mut self, mono_ns: u64) {
        self.clock.resume(mono_ns);
        self.sync();
    }
    pub fn time_jump(&mut self, mono_ns: u64, delta_ns: u64) {
        self.clock.advance_media(mono_ns, delta_ns);
        self.sync();
    }
    pub fn pointer(&mut self, mono_ns: u64, x: i32, y: i32) -> bool {
        let Some(media_ns) = self.clock.to_media_ns(mono_ns) else {
            return false;
        };
        self.signals.pointer.push(PointerSample { media_ns, x, y });
        self.sync();
        true
    }
    pub fn click(&mut self, mono_ns: u64, button: MouseButton, down: bool, x: i32, y: i32) -> bool {
        let Some(media_ns) = self.clock.to_media_ns(mono_ns) else {
            return false;
        };
        self.signals.events.push(SignalEvent::Click {
            media_ns,
            button,
            down,
            x,
            y,
        });
        self.sync();
        true
    }
    pub fn key(&mut self, mono_ns: u64, key: &str, context: KeyContext) -> bool {
        let allowed = match context {
            KeyContext::Password => false,
            KeyContext::ShortcutOnly => self.privacy.record_command_keys,
            KeyContext::Normal => self.privacy.allow_text_keystrokes,
        };
        let Some(media_ns) = self.clock.to_media_ns(mono_ns) else {
            return false;
        };
        if !allowed {
            self.signals.suppressed_keys = self.signals.suppressed_keys.saturating_add(1);
            self.sync();
            return false;
        }
        self.signals.events.push(SignalEvent::Key {
            media_ns,
            key: key.into(),
        });
        self.sync();
        true
    }
    pub fn focus(&mut self, mono_ns: u64, app: &str) -> bool {
        let Some(media_ns) = self.clock.to_media_ns(mono_ns) else {
            return false;
        };
        self.signals.events.push(SignalEvent::Focus {
            media_ns,
            app: app.into(),
        });
        self.sync();
        true
    }
    pub fn replay_snapshot(&self) -> RecordingSignals {
        let mut result = self.signals.clone();
        result.pointer.sort_by_key(|p| p.media_ns);
        result.events.sort_by_key(SignalEvent::media_ns);
        result
    }
    pub fn frame_buckets(&self, frame_ns: u64) -> BTreeMap<u64, Vec<SignalEvent>> {
        let mut buckets = BTreeMap::new();
        if frame_ns == 0 {
            return buckets;
        }
        for event in &self.replay_snapshot().events {
            buckets
                .entry(event.media_ns() / frame_ns)
                .or_insert_with(Vec::new)
                .push(event.clone());
        }
        buckets
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn recorder() -> SignalRecorder {
        SignalRecorder::new(1_000, RecorderPrivacy::default())
    }
    #[test]
    fn clock_maps_monotonic_to_media_and_excludes_pauses() {
        let mut c = MediaClock::new(1000);
        assert_eq!(c.to_media_ns(1000), Some(0));
        assert_eq!(c.to_media_ns(1500), Some(500));
        c.pause(2000);
        assert_eq!(c.to_media_ns(2500), None);
        c.resume(3500);
        assert_eq!(c.to_media_ns(4000), Some(1500));
        assert_eq!(c.to_media_ns(999), None);
        c.advance_media(4000, 500);
        assert_eq!(c.to_media_ns(4000), Some(2000));
        assert_eq!(c.to_media_ns(3500), Some(1000));
    }
    #[test]
    fn password_and_command_only_keys_never_leak_but_clicks_and_pointer_record() {
        let mut r = recorder();
        assert!(r.pointer(1100, 5, 6));
        assert!(r.click(1200, MouseButton::Left, true, 5, 6));
        assert!(!r.key(1300, "secret", KeyContext::Password));
        assert!(r.key(1400, "A", KeyContext::Normal));
        assert!(r.key(1500, "Ctrl+C", KeyContext::ShortcutOnly));
        let mut no_text = SignalRecorder::new(
            1000,
            RecorderPrivacy {
                allow_text_keystrokes: false,
                record_command_keys: true,
            },
        );
        assert!(!no_text.key(1100, "a", KeyContext::Normal));
        assert!(no_text.key(1200, "Ctrl+V", KeyContext::ShortcutOnly));
        let snap = r.replay_snapshot();
        assert_eq!(snap.suppressed_keys, 1);
        assert!(!serde_json::to_string(&snap).unwrap().contains("secret"));
        assert_eq!(snap.pointer.len(), 1);
    }
    #[test]
    fn pause_drops_samples_and_replay_is_sorted_deterministic() {
        let mut r = recorder();
        r.focus(1500, "Editor");
        r.pointer(1400, 9, 8);
        r.pause(1600);
        assert!(!r.pointer(2000, 1, 1));
        r.resume(3000);
        assert_eq!(r.clock.to_media_ns(2500), None);
        assert_eq!(r.clock.to_media_ns(3200), Some(800));
        r.click(3100, MouseButton::Left, false, 9, 8);
        let a = r.replay_snapshot();
        let b = r.replay_snapshot();
        assert_eq!(a, b);
        assert!(a.pointer.windows(2).all(|w| w[0].media_ns <= w[1].media_ns));
        assert_eq!(
            a.events.first().unwrap(),
            &SignalEvent::Focus {
                media_ns: 500,
                app: "Editor".into()
            }
        );
        assert_eq!(r.frame_buckets(1000)[&0].len(), 2);
    }
    #[test]
    fn recording_signal_serde_roundtrips_without_hidden_key_context() {
        let mut r = recorder();
        r.pointer(1100, 1, 2);
        r.click(1200, MouseButton::Right, true, 1, 2);
        r.key(1300, "Ctrl+S", KeyContext::ShortcutOnly);
        let json = serde_json::to_string(&r.signals).unwrap();
        let restored: RecordingSignals = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, r.signals);
        assert!(!json.contains("Password"));
        assert!(json.contains("Ctrl+S"));
    }
}
