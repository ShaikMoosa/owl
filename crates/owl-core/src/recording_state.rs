//! REC-02 deterministic recording control state machine.
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RecordingState {
    Idle,
    Preflight,
    Countdown {
        remaining_ms: u64,
    },
    Recording {
        elapsed_ms: u64,
    },
    Paused {
        elapsed_ms: u64,
    },
    Finalizing {
        elapsed_ms: u64,
    },
    Editing {
        elapsed_ms: u64,
    },
    Ready {
        elapsed_ms: u64,
    },
    Error {
        stage: String,
        message: String,
        elapsed_ms: u64,
    },
}
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RecordingError {
    #[error("cannot {operation} while recording is {stage:?}")]
    Invalid {
        stage: &'static str,
        operation: &'static str,
    },
    #[error("countdown must be positive")]
    InvalidCountdown,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingMachine {
    state: RecordingState,
    audit: Vec<String>,
}
impl RecordingMachine {
    pub fn new() -> Self {
        Self {
            state: RecordingState::Idle,
            audit: Vec::new(),
        }
    }
    pub fn state(&self) -> &RecordingState {
        &self.state
    }
    pub fn audit(&self) -> &[String] {
        &self.audit
    }
    fn stage(&self) -> &'static str {
        match self.state {
            RecordingState::Idle => "idle",
            RecordingState::Preflight => "preflight",
            RecordingState::Countdown { .. } => "countdown",
            RecordingState::Recording { .. } => "recording",
            RecordingState::Paused { .. } => "paused",
            RecordingState::Finalizing { .. } => "finalizing",
            RecordingState::Editing { .. } => "editing",
            RecordingState::Ready { .. } => "ready",
            RecordingState::Error { .. } => "error",
        }
    }
    fn require(&self, ok: bool, operation: &'static str) -> Result<(), RecordingError> {
        if ok {
            Ok(())
        } else {
            Err(RecordingError::Invalid {
                stage: self.stage(),
                operation,
            })
        }
    }
    fn transition(&mut self, state: RecordingState, audit: impl Into<String>) {
        self.state = state;
        self.audit.push(audit.into());
    }
    pub fn begin_preflight(&mut self) -> Result<(), RecordingError> {
        self.require(self.stage() == "idle", "begin preflight")?;
        self.transition(RecordingState::Preflight, "preflight");
        Ok(())
    }
    pub fn preflight_ready(&mut self, countdown_ms: u64) -> Result<(), RecordingError> {
        self.require(self.stage() == "preflight", "start countdown")?;
        if countdown_ms == 0 {
            return Err(RecordingError::InvalidCountdown);
        }
        self.transition(
            RecordingState::Countdown {
                remaining_ms: countdown_ms,
            },
            "countdown",
        );
        Ok(())
    }
    pub fn advance(&mut self, delta_ms: u64) {
        match &mut self.state {
            RecordingState::Countdown { remaining_ms } => {
                *remaining_ms = remaining_ms.saturating_sub(delta_ms);
                if *remaining_ms == 0 {
                    self.state = RecordingState::Recording { elapsed_ms: 0 };
                    self.audit.push("recording".into());
                }
            }
            RecordingState::Recording { elapsed_ms } => {
                *elapsed_ms = elapsed_ms.saturating_add(delta_ms)
            }
            _ => {}
        }
    }
    pub fn pause(&mut self) -> Result<(), RecordingError> {
        self.require(self.stage() == "recording", "pause")?;
        if let RecordingState::Recording { elapsed_ms } = self.state {
            self.transition(RecordingState::Paused { elapsed_ms }, "paused");
        }
        Ok(())
    }
    pub fn resume(&mut self) -> Result<(), RecordingError> {
        self.require(self.stage() == "paused", "resume")?;
        if let RecordingState::Paused { elapsed_ms } = self.state {
            self.transition(RecordingState::Recording { elapsed_ms }, "resumed");
        }
        Ok(())
    }
    pub fn stop(&mut self) -> Result<(), RecordingError> {
        self.require(
            matches!(
                self.state,
                RecordingState::Recording { .. } | RecordingState::Paused { .. }
            ),
            "stop",
        )?;
        let elapsed_ms = match self.state {
            RecordingState::Recording { elapsed_ms } | RecordingState::Paused { elapsed_ms } => {
                elapsed_ms
            }
            _ => 0,
        };
        self.transition(RecordingState::Finalizing { elapsed_ms }, "finalizing");
        Ok(())
    }
    pub fn finalize(&mut self, open_editor: bool) -> Result<(), RecordingError> {
        self.require(self.stage() == "finalizing", "finalize")?;
        if let RecordingState::Finalizing { elapsed_ms } = self.state {
            self.transition(
                if open_editor {
                    RecordingState::Editing { elapsed_ms }
                } else {
                    RecordingState::Ready { elapsed_ms }
                },
                if open_editor { "editing" } else { "ready" },
            );
        }
        Ok(())
    }
    pub fn fail(
        &mut self,
        stage: &'static str,
        message: impl Into<String>,
    ) -> Result<(), RecordingError> {
        self.require(!matches!(self.state, RecordingState::Idle), "fail")?;
        let elapsed_ms = match self.state {
            RecordingState::Recording { elapsed_ms }
            | RecordingState::Paused { elapsed_ms }
            | RecordingState::Finalizing { elapsed_ms }
            | RecordingState::Editing { elapsed_ms }
            | RecordingState::Ready { elapsed_ms } => elapsed_ms,
            _ => 0,
        };
        self.transition(
            RecordingState::Error {
                stage: stage.into(),
                message: message.into(),
                elapsed_ms,
            },
            "error",
        );
        Ok(())
    }
    pub fn cancel(&mut self) -> Result<(), RecordingError> {
        self.require(
            matches!(
                self.stage(),
                "preflight" | "countdown" | "recording" | "paused" | "error"
            ),
            "cancel",
        )?;
        self.transition(RecordingState::Idle, "cancelled");
        Ok(())
    }
}
impl Default for RecordingMachine {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn recording() -> RecordingMachine {
        let mut m = RecordingMachine::new();
        m.begin_preflight().unwrap();
        m.preflight_ready(3000).unwrap();
        m.advance(3000);
        m
    }
    #[test]
    fn countdown_pause_resume_tracks_elapsed_and_stop_finalizes_once() {
        let mut m = recording();
        assert_eq!(m.state(), &RecordingState::Recording { elapsed_ms: 0 });
        m.advance(1500);
        m.pause().unwrap();
        m.advance(5000);
        assert_eq!(m.state(), &RecordingState::Paused { elapsed_ms: 1500 });
        assert!(m.pause().is_err());
        m.resume().unwrap();
        m.advance(500);
        m.stop().unwrap();
        assert_eq!(m.state(), &RecordingState::Finalizing { elapsed_ms: 2000 });
        assert!(m.stop().is_err());
        m.finalize(false).unwrap();
        assert_eq!(m.state(), &RecordingState::Ready { elapsed_ms: 2000 });
        assert!(m.finalize(false).is_err());
    }
    #[test]
    fn countdown_does_not_count_as_recorded_time_and_cancel_is_safe() {
        let mut m = RecordingMachine::new();
        m.begin_preflight().unwrap();
        m.preflight_ready(1000).unwrap();
        m.advance(500);
        assert_eq!(m.state(), &RecordingState::Countdown { remaining_ms: 500 });
        m.advance(500);
        assert_eq!(m.state(), &RecordingState::Recording { elapsed_ms: 0 });
        m.cancel().unwrap();
        assert_eq!(m.state(), &RecordingState::Idle);
        let mut countdown = RecordingMachine::new();
        countdown.begin_preflight().unwrap();
        assert!(countdown.preflight_ready(0).is_err());
        assert!(matches!(countdown.preflight_ready(1000).unwrap(), ()));
        countdown.cancel().unwrap();
        assert_eq!(countdown.state(), &RecordingState::Idle);
    }
    #[test]
    fn invalid_transitions_do_not_mutate_and_studio_finalize_opens_editor() {
        let mut m = RecordingMachine::new();
        let before = m.clone();
        assert!(m.pause().is_err());
        assert!(m.stop().is_err());
        assert!(m.finalize(true).is_err());
        assert_eq!(m, before);
        let mut m = recording();
        m.advance(100);
        m.stop().unwrap();
        m.finalize(true).unwrap();
        assert_eq!(m.state(), &RecordingState::Editing { elapsed_ms: 100 });
        assert!(m.audit().contains(&"editing".to_string()));
        assert!(m.cancel().is_err());
    }
    #[test]
    fn fail_preserves_elapsed_and_cancel_recovers() {
        let mut m = recording();
        m.advance(750);
        m.fail("encoder", "device lost").unwrap();
        assert!(matches!(
            m.state(),
            RecordingState::Error { stage, elapsed_ms: 750, .. } if stage == "encoder"
        ));
        m.cancel().unwrap();
        assert_eq!(m.state(), &RecordingState::Idle);
    }
}
