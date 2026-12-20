//! Deterministic self-timer state for delayed captures.
//!
//! Time enters only through `advance(Duration)`, so tests and the UI can use a
//! fake monotonic clock and never depend on wall-clock sleeps.

use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use thiserror::Error;

pub const MIN_DELAY_SECONDS: i64 = 1;
pub const MAX_DELAY_SECONDS: i64 = 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerState {
    Running,
    Paused,
    Cancelled,
    Fired,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TimerError {
    #[error("timer delay must be between {MIN_DELAY_SECONDS} and {MAX_DELAY_SECONDS} seconds")]
    InvalidDelay,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfTimer {
    remaining: Duration,
    state: TimerState,
}

impl SelfTimer {
    pub fn start(delay_seconds: i64) -> Result<Self, TimerError> {
        if !(MIN_DELAY_SECONDS..=MAX_DELAY_SECONDS).contains(&delay_seconds) {
            return Err(TimerError::InvalidDelay);
        }
        Ok(Self {
            remaining: Duration::from_secs(delay_seconds as u64),
            state: TimerState::Running,
        })
    }

    /// Build from the already validated typed settings section.
    pub fn from_settings(settings: &Settings) -> Result<Self, TimerError> {
        Self::start(i64::from(settings.screenshots.self_timer_seconds))
    }

    pub fn state(&self) -> TimerState {
        self.state
    }

    pub fn remaining_ms(&self) -> u64 {
        self.remaining.as_millis().min(u128::from(u64::MAX)) as u64
    }

    /// Advance a monotonic fake/real clock while running. Returns `true` on the
    /// single transition to Fired; paused/cancelled/fired timers never fire.
    pub fn advance(&mut self, delta: Duration) -> bool {
        if self.state != TimerState::Running {
            return false;
        }
        if delta >= self.remaining {
            self.remaining = Duration::ZERO;
            self.state = TimerState::Fired;
            true
        } else {
            self.remaining -= delta;
            false
        }
    }

    pub fn pause(&mut self) -> bool {
        if self.state == TimerState::Running {
            self.state = TimerState::Paused;
            true
        } else {
            false
        }
    }

    pub fn resume(&mut self) -> bool {
        if self.state == TimerState::Paused {
            self.state = TimerState::Running;
            true
        } else {
            false
        }
    }

    pub fn cancel(&mut self) -> bool {
        if matches!(self.state, TimerState::Running | TimerState::Paused) {
            self.state = TimerState::Cancelled;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use std::time::Duration;

    #[test]
    fn rejects_non_positive_and_excessive_delay() {
        assert!(SelfTimer::start(0).is_err());
        assert!(SelfTimer::start(-1).is_err());
        assert!(SelfTimer::start(3601).is_err());
        assert_eq!(SelfTimer::start(1).unwrap().remaining_ms(), 1_000);
        assert_eq!(SelfTimer::start(3600).unwrap().remaining_ms(), 3_600_000);
    }

    #[test]
    fn fires_exactly_once_after_full_delay() {
        let mut timer = SelfTimer::start(3).unwrap();
        assert!(!timer.advance(Duration::from_millis(2_999)));
        assert_eq!(timer.remaining_ms(), 1);
        assert_eq!(timer.state(), TimerState::Running);
        assert!(timer.advance(Duration::from_millis(1)));
        assert_eq!(timer.remaining_ms(), 0);
        assert_eq!(timer.state(), TimerState::Fired);
        assert!(!timer.advance(Duration::from_secs(10)));
    }

    #[test]
    fn advance_beyond_deadline_overshoot_is_clamped() {
        let mut timer = SelfTimer::start(2).unwrap();
        assert!(timer.advance(Duration::from_millis(2_500)));
        assert_eq!(timer.remaining_ms(), 0);
        assert_eq!(timer.state(), TimerState::Fired);
        assert!(!timer.advance(Duration::from_millis(1)));
    }

    #[test]
    fn pause_keeps_remaining_and_resume_continues() {
        let mut timer = SelfTimer::start(5).unwrap();
        assert!(!timer.advance(Duration::from_millis(1_500)));
        assert!(timer.pause());
        assert_eq!(timer.remaining_ms(), 3_500);
        assert_eq!(timer.state(), TimerState::Paused);
        assert!(!timer.advance(Duration::from_secs(50)));
        assert_eq!(timer.remaining_ms(), 3_500);
        assert!(!timer.pause());
        assert!(timer.resume());
        assert_eq!(timer.state(), TimerState::Running);
        assert!(!timer.advance(Duration::from_millis(3_499)));
        assert!(timer.advance(Duration::from_millis(1)));
        assert_eq!(timer.state(), TimerState::Fired);
    }

    #[test]
    fn cancel_is_terminal() {
        let mut timer = SelfTimer::start(5).unwrap();
        timer.advance(Duration::from_millis(1_000));
        assert!(timer.cancel());
        assert_eq!(timer.state(), TimerState::Cancelled);
        assert!(!timer.advance(Duration::from_secs(100)));
        assert!(!timer.resume());
        assert!(!timer.pause());
        assert!(!timer.cancel());
        assert!(!timer.advance(Duration::ZERO));
    }

    #[test]
    fn uses_saved_settings_delay() {
        let settings = Settings::default();
        let timer = SelfTimer::from_settings(&settings).unwrap();
        assert_eq!(timer.remaining_ms(), 5_000);
        assert_eq!(timer.state(), TimerState::Running);
        let mut custom = Settings::default();
        custom.screenshots.self_timer_seconds = 10;
        assert_eq!(
            SelfTimer::from_settings(&custom).unwrap().remaining_ms(),
            10_000
        );
        custom.screenshots.self_timer_seconds = 0;
        assert!(SelfTimer::from_settings(&custom).is_err());
    }

    #[test]
    fn accumulates_sub_millisecond_time_without_loss() {
        let mut timer = SelfTimer::start(5).unwrap();
        for _ in 0..5_000 {
            assert!(!timer.advance(Duration::from_micros(999)));
        }
        assert_eq!(timer.remaining_ms(), 5);
        assert_eq!(timer.state(), TimerState::Running);
        assert!(timer.advance(Duration::from_millis(5)));
        assert_eq!(timer.state(), TimerState::Fired);
    }

    #[test]
    fn sixty_hz_ticks_fire_at_the_correct_elapsed_time() {
        let mut timer = SelfTimer::start(5).unwrap();
        let tick = Duration::from_nanos(1_000_000_000 / 60);
        let mut false_ticks = 0;
        while !timer.advance(tick) {
            false_ticks += 1;
            assert!(false_ticks < 400, "60Hz timer never fired");
        }
        assert_eq!(false_ticks, 300);
        assert_eq!(timer.state(), TimerState::Fired);
        assert!(!timer.advance(tick));
    }
}
