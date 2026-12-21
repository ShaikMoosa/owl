//! Presentation-independent QAH-01 Quick Access controller.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use thiserror::Error;

const MAX_SEEN_EVENTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuickAccessKind {
    Image,
    Video,
    Gif,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickAccessCard {
    pub event_id: String,
    pub asset_id: String,
    pub kind: QuickAccessKind,
    pub preview_hash: String,
    pub thumbnail_hash: String,
    pub filename: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum QuickAccessState {
    Closed,
    Ready,
    Uploading,
    Uploaded,
    Copied,
    Error { operation: String, message: String },
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum QuickAccessError {
    #[error("cannot {operation} while Quick Access is {state:?}")]
    Illegal {
        operation: &'static str,
        state: QuickAccessState,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowOutcome {
    Opened,
    DuplicateIgnored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuickAccessController {
    state: QuickAccessState,
    card: Option<QuickAccessCard>,
    seen_event_ids: VecDeque<String>,
}

impl<'de> Deserialize<'de> for QuickAccessController {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            state: QuickAccessState,
            card: Option<QuickAccessCard>,
            seen_event_ids: VecDeque<String>,
        }
        let mut raw = Raw::deserialize(deserializer)?;
        let closed = raw.state == QuickAccessState::Closed;
        if closed != raw.card.is_none() {
            return Err(serde::de::Error::custom("Quick Access state/card mismatch"));
        }
        while raw.seen_event_ids.len() > MAX_SEEN_EVENTS {
            raw.seen_event_ids.pop_front();
        }
        Ok(Self {
            state: raw.state,
            card: raw.card,
            seen_event_ids: raw.seen_event_ids,
        })
    }
}

impl Default for QuickAccessController {
    fn default() -> Self {
        Self::new()
    }
}

impl QuickAccessController {
    pub fn new() -> Self {
        Self {
            state: QuickAccessState::Closed,
            card: None,
            seen_event_ids: VecDeque::new(),
        }
    }

    pub fn state(&self) -> &QuickAccessState {
        &self.state
    }
    pub fn card(&self) -> Option<&QuickAccessCard> {
        self.card.as_ref()
    }
    pub fn seen_event_count(&self) -> usize {
        self.seen_event_ids.len()
    }

    fn require(&self, allowed: bool, operation: &'static str) -> Result<(), QuickAccessError> {
        if allowed {
            Ok(())
        } else {
            Err(QuickAccessError::Illegal {
                operation,
                state: self.state.clone(),
            })
        }
    }

    /// Each unique capture/export event opens Quick Access exactly once.
    pub fn show(&mut self, card: QuickAccessCard) -> ShowOutcome {
        if self.seen_event_ids.iter().any(|id| id == &card.event_id) {
            return ShowOutcome::DuplicateIgnored;
        }
        while self.seen_event_ids.len() >= MAX_SEEN_EVENTS {
            self.seen_event_ids.pop_front();
        }
        self.seen_event_ids.push_back(card.event_id.clone());
        self.card = Some(card);
        self.state = QuickAccessState::Ready;
        ShowOutcome::Opened
    }

    pub fn begin_upload(&mut self) -> Result<(), QuickAccessError> {
        self.require(self.state == QuickAccessState::Ready, "begin upload")?;
        self.state = QuickAccessState::Uploading;
        Ok(())
    }

    pub fn upload_succeeded(&mut self) -> Result<(), QuickAccessError> {
        self.require(self.state == QuickAccessState::Uploading, "complete upload")?;
        self.state = QuickAccessState::Uploaded;
        Ok(())
    }

    pub fn copy_succeeded(&mut self) -> Result<(), QuickAccessError> {
        self.require(
            matches!(
                self.state,
                QuickAccessState::Ready | QuickAccessState::Uploaded | QuickAccessState::Copied
            ),
            "complete copy",
        )?;
        self.state = QuickAccessState::Copied;
        Ok(())
    }

    pub fn fail(
        &mut self,
        operation: impl Into<String>,
        message: impl Into<String>,
    ) -> Result<(), QuickAccessError> {
        self.require(self.state != QuickAccessState::Closed, "record failure")?;
        self.state = QuickAccessState::Error {
            operation: operation.into(),
            message: message.into(),
        };
        Ok(())
    }

    pub fn retry(&mut self) -> Result<(), QuickAccessError> {
        self.require(
            matches!(self.state, QuickAccessState::Error { .. }),
            "retry",
        )?;
        self.state = QuickAccessState::Ready;
        Ok(())
    }

    pub fn close(&mut self) -> Result<(), QuickAccessError> {
        self.require(self.state != QuickAccessState::Closed, "close")?;
        self.state = QuickAccessState::Closed;
        self.card = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(event: &str, asset: &str) -> QuickAccessCard {
        QuickAccessCard {
            event_id: event.into(),
            asset_id: asset.into(),
            kind: QuickAccessKind::Image,
            preview_hash: format!("preview-{asset}"),
            thumbnail_hash: format!("thumb-{asset}"),
            filename: "capture.png".into(),
        }
    }

    #[test]
    fn full_action_transitions_follow_state_table() {
        let mut c = QuickAccessController::new();
        assert_eq!(c.state(), &QuickAccessState::Closed);
        assert_eq!(c.show(card("e1", "a1")), ShowOutcome::Opened);
        assert_eq!(c.state(), &QuickAccessState::Ready);
        c.begin_upload().unwrap();
        assert_eq!(c.state(), &QuickAccessState::Uploading);
        c.upload_succeeded().unwrap();
        assert_eq!(c.state(), &QuickAccessState::Uploaded);
        c.copy_succeeded().unwrap();
        assert_eq!(c.state(), &QuickAccessState::Copied);
        c.close().unwrap();
        assert_eq!(c.state(), &QuickAccessState::Closed);
        assert!(c.card().is_none());
    }

    #[test]
    fn duplicate_event_is_ignored_even_after_close_and_restart() {
        let mut c = QuickAccessController::new();
        assert_eq!(c.show(card("e1", "a1")), ShowOutcome::Opened);
        assert_eq!(c.show(card("e1", "a1")), ShowOutcome::DuplicateIgnored);
        c.close().unwrap();
        assert_eq!(c.show(card("e1", "a1")), ShowOutcome::DuplicateIgnored);
        assert_eq!(c.state(), &QuickAccessState::Closed);
        let json = serde_json::to_string(&c).unwrap();
        let mut restored: QuickAccessController = serde_json::from_str(&json).unwrap();
        assert_eq!(
            restored.show(card("e1", "a1")),
            ShowOutcome::DuplicateIgnored
        );
        assert_eq!(restored.show(card("e2", "a2")), ShowOutcome::Opened);
        assert_eq!(restored.card().unwrap().asset_id, "a2");
    }

    #[test]
    fn new_event_clears_stale_error_upload_or_copy_state() {
        let mut c = QuickAccessController::new();
        c.show(card("e1", "a1"));
        c.fail("upload", "network down").unwrap();
        assert!(matches!(c.state(), QuickAccessState::Error { .. }));
        assert_eq!(c.card().unwrap().asset_id, "a1");
        assert_eq!(c.show(card("e2", "a2")), ShowOutcome::Opened);
        assert_eq!(c.state(), &QuickAccessState::Ready);
        assert_eq!(c.card().unwrap().asset_id, "a2");
        c.copy_succeeded().unwrap();
        c.show(card("e3", "a3"));
        assert_eq!(c.state(), &QuickAccessState::Ready);
    }

    #[test]
    fn recoverable_error_can_retry_without_losing_card() {
        let mut c = QuickAccessController::new();
        c.show(card("e1", "a1"));
        c.begin_upload().unwrap();
        c.fail("upload", "connection reset").unwrap();
        assert_eq!(
            c.state(),
            &QuickAccessState::Error {
                operation: "upload".into(),
                message: "connection reset".into()
            }
        );
        assert_eq!(c.card().unwrap().asset_id, "a1");
        assert!(c.begin_upload().is_err());
        c.retry().unwrap();
        assert_eq!(c.state(), &QuickAccessState::Ready);
        assert_eq!(c.card().unwrap().asset_id, "a1");
        c.copy_succeeded().unwrap();
        assert_eq!(c.state(), &QuickAccessState::Copied);
    }

    #[test]
    fn illegal_transitions_are_rejected_without_mutation() {
        let mut c = QuickAccessController::new();
        assert!(c.begin_upload().is_err());
        assert!(c.upload_succeeded().is_err());
        assert!(c.copy_succeeded().is_err());
        assert!(c.retry().is_err());
        assert!(c.close().is_err());
        c.show(card("e1", "a1"));
        assert!(c.upload_succeeded().is_err());
        assert!(c.retry().is_err());
        assert_eq!(c.state(), &QuickAccessState::Ready);
        c.begin_upload().unwrap();
        assert!(c.begin_upload().is_err());
        assert_eq!(c.state(), &QuickAccessState::Uploading);
    }

    #[test]
    fn ready_snapshot_roundtrips_after_restart() {
        let mut c = QuickAccessController::new();
        c.show(card("e1", "a1"));
        let mut restored: QuickAccessController =
            serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(restored.state(), &QuickAccessState::Ready);
        assert_eq!(restored.card(), Some(&card("e1", "a1")));
        restored.copy_succeeded().unwrap();
        assert_eq!(restored.state(), &QuickAccessState::Copied);
    }

    #[test]
    fn remaining_transition_table_and_whole_state_immutability() {
        let mut c = QuickAccessController::new();
        assert!(c.fail("copy", "no clipboard").is_err());
        assert_eq!(c.state(), &QuickAccessState::Closed);
        assert!(c.card().is_none());
        c.show(card("e1", "a1"));
        c.copy_succeeded().unwrap();
        c.copy_succeeded().unwrap();
        c.fail("copy", "clipboard busy").unwrap();
        c.fail("copy", "still busy").unwrap();
        c.close().unwrap();
        assert_eq!(c.show(card("e2", "a2")), ShowOutcome::Opened);
        c.begin_upload().unwrap();
        assert_eq!(c.show(card("e3", "a3")), ShowOutcome::Opened);
        assert_eq!(c.state(), &QuickAccessState::Ready);
        c.begin_upload().unwrap();
        c.upload_succeeded().unwrap();
        assert_eq!(c.show(card("e4", "a4")), ShowOutcome::Opened);
        c.show(card("e5", "a5"));
        c.begin_upload().unwrap();
        c.close().unwrap();
        assert_eq!(c.state(), &QuickAccessState::Closed);
        assert!(c.card().is_none());
    }

    #[test]
    fn dedupe_history_is_bounded_and_restore_rejects_inconsistent_state() {
        let mut c = QuickAccessController::new();
        for index in 0..257 {
            assert_eq!(c.show(card(&format!("e{index}"), "a")), ShowOutcome::Opened);
        }
        assert_eq!(c.seen_event_count(), 256);
        assert_eq!(c.show(card("e0", "old")), ShowOutcome::Opened);
        assert_eq!(c.seen_event_count(), 256);
        let mut oversized = QuickAccessController {
            state: QuickAccessState::Ready,
            card: Some(card("current", "a")),
            seen_event_ids: (0..300).map(|i| format!("old{i}")).collect(),
        };
        oversized = serde_json::from_str(&serde_json::to_string(&oversized).unwrap()).unwrap();
        assert_eq!(oversized.seen_event_count(), 256);
        let inconsistent = QuickAccessController {
            state: QuickAccessState::Closed,
            card: Some(card("bad", "a")),
            seen_event_ids: VecDeque::new(),
        };
        assert!(
            serde_json::from_str::<QuickAccessController>(
                &serde_json::to_string(&inconsistent).unwrap()
            )
            .is_err()
        );
    }
}
