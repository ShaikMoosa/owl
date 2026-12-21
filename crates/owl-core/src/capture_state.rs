//! Pure CAP-11 capture lifecycle with explicit failure, retry and timing.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureStage {
    Idle,
    Selecting,
    Capturing,
    Processing,
    Ready,
    Delivering,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawCapture {
    pub raw_hash: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureAsset {
    pub asset_id: String,
    pub raw_hash: String,
    pub output_hash: String,
    pub width: u32,
    pub height: u32,
    pub format: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureEffect {
    OverlayClosed,
    FocusRestored,
    AssetPublished(CaptureAsset),
    HistoryAppended(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryEffects {
    pub asset: CaptureAsset,
    pub effects: Vec<CaptureEffect>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimingSnapshot {
    pub stages: BTreeMap<CaptureStage, u64>,
    pub total_ms: u64,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TransitionError {
    #[error("cannot {operation} while capture is {stage:?}")]
    Illegal {
        stage: CaptureStage,
        operation: &'static str,
    },
    #[error("processing result does not reference the preserved raw capture")]
    RawMismatch,
    #[error("no failure is pending for retry")]
    NothingToRetry,
}

#[derive(Debug, Clone)]
pub struct CaptureMachine {
    stage: CaptureStage,
    raw: Option<RawCapture>,
    asset: Option<CaptureAsset>,
    last_failure: Option<String>,
    started_at: u64,
    stage_started_at: u64,
    timings: BTreeMap<CaptureStage, u64>,
}

impl CaptureMachine {
    pub fn new(now_ms: u64) -> Self {
        Self {
            stage: CaptureStage::Idle,
            raw: None,
            asset: None,
            last_failure: None,
            started_at: now_ms,
            stage_started_at: now_ms,
            timings: BTreeMap::new(),
        }
    }

    pub fn stage(&self) -> CaptureStage {
        self.stage
    }
    pub fn raw(&self) -> Option<&RawCapture> {
        self.raw.as_ref()
    }
    pub fn asset(&self) -> Option<&CaptureAsset> {
        self.asset.as_ref()
    }
    pub fn last_failure(&self) -> Option<&str> {
        self.last_failure.as_deref()
    }
    pub fn timings(&self) -> &BTreeMap<CaptureStage, u64> {
        &self.timings
    }
    pub fn total_ms(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.started_at)
    }

    /// Includes live current-stage elapsed while active; freezes once Archived.
    pub fn timing_snapshot(&self, now_ms: u64) -> TimingSnapshot {
        let mut stages = self.timings.clone();
        if self.stage == CaptureStage::Archived {
            return TimingSnapshot {
                stages,
                total_ms: self.stage_started_at.saturating_sub(self.started_at),
            };
        }
        *stages.entry(self.stage).or_default() += now_ms.saturating_sub(self.stage_started_at);
        TimingSnapshot {
            stages,
            total_ms: now_ms.saturating_sub(self.started_at),
        }
    }

    fn enter(&mut self, next: CaptureStage, now_ms: u64) {
        let elapsed = now_ms.saturating_sub(self.stage_started_at);
        *self.timings.entry(self.stage).or_default() += elapsed;
        self.stage = next;
        self.stage_started_at = now_ms;
    }

    fn require(
        &self,
        expected: CaptureStage,
        operation: &'static str,
    ) -> Result<(), TransitionError> {
        if self.stage == expected {
            Ok(())
        } else {
            Err(TransitionError::Illegal {
                stage: self.stage,
                operation,
            })
        }
    }

    pub fn begin_selection(&mut self, now_ms: u64) -> Result<(), TransitionError> {
        self.require(CaptureStage::Idle, "begin selection")?;
        self.raw = None;
        self.asset = None;
        self.last_failure = None;
        self.enter(CaptureStage::Selecting, now_ms);
        Ok(())
    }

    pub fn confirm_selection(&mut self, now_ms: u64) -> Result<(), TransitionError> {
        self.require(CaptureStage::Selecting, "confirm selection")?;
        self.enter(CaptureStage::Capturing, now_ms);
        Ok(())
    }

    pub fn capture_succeeded(
        &mut self,
        raw: RawCapture,
        now_ms: u64,
    ) -> Result<(), TransitionError> {
        self.require(CaptureStage::Capturing, "accept capture")?;
        self.raw = Some(raw);
        self.last_failure = None;
        self.enter(CaptureStage::Processing, now_ms);
        Ok(())
    }

    pub fn capture_failed(&mut self, message: String, _now_ms: u64) -> Result<(), TransitionError> {
        self.require(CaptureStage::Capturing, "record capture failure")?;
        self.last_failure = Some(message);
        Ok(())
    }

    pub fn retry_capture(&mut self, _now_ms: u64) -> Result<(), TransitionError> {
        self.require(CaptureStage::Capturing, "retry capture")?;
        if self.last_failure.is_none() {
            return Err(TransitionError::NothingToRetry);
        }
        self.last_failure = None;
        Ok(())
    }

    pub fn processing_succeeded(
        &mut self,
        asset: CaptureAsset,
        now_ms: u64,
    ) -> Result<(), TransitionError> {
        self.require(CaptureStage::Processing, "accept processing result")?;
        let raw = self.raw.as_ref().ok_or(TransitionError::RawMismatch)?;
        if raw.raw_hash != asset.raw_hash {
            return Err(TransitionError::RawMismatch);
        }
        self.asset = Some(asset);
        self.last_failure = None;
        self.enter(CaptureStage::Ready, now_ms);
        Ok(())
    }

    pub fn processing_failed(
        &mut self,
        message: String,
        _now_ms: u64,
    ) -> Result<(), TransitionError> {
        self.require(CaptureStage::Processing, "record processing failure")?;
        self.last_failure = Some(message);
        Ok(())
    }

    pub fn retry_processing(&mut self, _now_ms: u64) -> Result<(), TransitionError> {
        self.require(CaptureStage::Processing, "retry processing")?;
        if self.last_failure.is_none() {
            return Err(TransitionError::NothingToRetry);
        }
        self.last_failure = None;
        Ok(())
    }

    pub fn begin_delivery(&mut self, now_ms: u64) -> Result<(), TransitionError> {
        self.require(CaptureStage::Ready, "begin delivery")?;
        self.enter(CaptureStage::Delivering, now_ms);
        Ok(())
    }

    pub fn finish_delivery(&mut self, now_ms: u64) -> Result<DeliveryEffects, TransitionError> {
        self.require(CaptureStage::Delivering, "finish delivery")?;
        let asset = self.asset.clone().ok_or(TransitionError::RawMismatch)?;
        self.enter(CaptureStage::Archived, now_ms);
        let effects = vec![
            CaptureEffect::OverlayClosed,
            CaptureEffect::FocusRestored,
            CaptureEffect::AssetPublished(asset.clone()),
            CaptureEffect::HistoryAppended(asset.asset_id.clone()),
        ];
        Ok(DeliveryEffects { asset, effects })
    }

    pub fn cancel(&mut self, now_ms: u64) -> Result<Vec<CaptureEffect>, TransitionError> {
        if !matches!(
            self.stage,
            CaptureStage::Selecting | CaptureStage::Capturing
        ) {
            return Err(TransitionError::Illegal {
                stage: self.stage,
                operation: "cancel",
            });
        }
        self.raw = None;
        self.asset = None;
        self.last_failure = None;
        self.enter(CaptureStage::Idle, now_ms);
        Ok(vec![
            CaptureEffect::OverlayClosed,
            CaptureEffect::FocusRestored,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw() -> RawCapture {
        RawCapture {
            raw_hash: "raw-hash".into(),
            width: 1920,
            height: 1080,
        }
    }

    fn asset() -> CaptureAsset {
        CaptureAsset {
            asset_id: "asset-1".into(),
            raw_hash: "raw-hash".into(),
            output_hash: "out-hash".into(),
            width: 1920,
            height: 1080,
            format: "png".into(),
        }
    }

    fn to_processing(m: &mut CaptureMachine) {
        m.begin_selection(0).unwrap();
        m.confirm_selection(10).unwrap();
        m.capture_succeeded(raw(), 110).unwrap();
    }

    #[test]
    fn happy_path_archives_one_asset_and_history_effect() {
        let mut m = CaptureMachine::new(0);
        m.begin_selection(5).unwrap();
        m.confirm_selection(15).unwrap();
        m.capture_succeeded(raw(), 115).unwrap();
        assert_eq!(m.stage(), CaptureStage::Processing);
        m.processing_succeeded(asset(), 215).unwrap();
        assert_eq!(m.stage(), CaptureStage::Ready);
        assert_eq!(m.asset(), Some(&asset()));
        m.begin_delivery(225).unwrap();
        let mid = m.timing_snapshot(250);
        assert_eq!(mid.total_ms, 250);
        assert_eq!(mid.stages.values().sum::<u64>(), 250);
        let delivered = m.finish_delivery(325).unwrap();
        assert_eq!(m.stage(), CaptureStage::Archived);
        assert_eq!(delivered.asset, asset());
        assert_eq!(
            delivered
                .effects
                .iter()
                .filter(|e| matches!(e, CaptureEffect::AssetPublished(_)))
                .count(),
            1
        );
        assert_eq!(
            delivered
                .effects
                .iter()
                .filter(|e| matches!(e, CaptureEffect::HistoryAppended(_)))
                .count(),
            1
        );
        assert!(delivered.effects.contains(&CaptureEffect::OverlayClosed));
        assert!(delivered.effects.contains(&CaptureEffect::FocusRestored));
        assert!(m.finish_delivery(400).is_err());
        assert_eq!(m.total_ms(400), 400);
        let timings = m.timings();
        assert_eq!(timings[&CaptureStage::Idle], 5);
        assert_eq!(timings[&CaptureStage::Selecting], 10);
        assert_eq!(timings[&CaptureStage::Capturing], 100);
        assert_eq!(timings[&CaptureStage::Processing], 100);
        assert_eq!(timings[&CaptureStage::Ready], 10);
        assert_eq!(timings[&CaptureStage::Delivering], 100);
        assert_eq!(timings.values().sum::<u64>(), 325);
        let snapshot = m.timing_snapshot(999);
        assert_eq!(snapshot.total_ms, 325);
        assert_eq!(snapshot.stages, *m.timings());
        assert_eq!(snapshot.stages.values().sum::<u64>(), snapshot.total_ms);
    }

    #[test]
    fn illegal_transitions_do_not_mutate_state() {
        let mut m = CaptureMachine::new(0);
        assert!(m.confirm_selection(1).is_err());
        assert_eq!(m.stage(), CaptureStage::Idle);
        m.begin_selection(2).unwrap();
        assert!(m.capture_succeeded(raw(), 3).is_err());
        assert_eq!(m.stage(), CaptureStage::Selecting);
        assert!(m.raw().is_none());
        assert!(m.processing_succeeded(asset(), 4).is_err());
        assert_eq!(m.stage(), CaptureStage::Selecting);
    }

    #[test]
    fn cancel_is_safe_in_selection_and_capture_but_not_after_raw() {
        let mut select = CaptureMachine::new(0);
        select.begin_selection(1).unwrap();
        let effects = select.cancel(2).unwrap();
        assert_eq!(select.stage(), CaptureStage::Idle);
        assert!(select.asset().is_none());
        assert!(effects.contains(&CaptureEffect::OverlayClosed));
        let mut capture = CaptureMachine::new(0);
        capture.begin_selection(1).unwrap();
        capture.confirm_selection(2).unwrap();
        capture.cancel(3).unwrap();
        assert_eq!(capture.stage(), CaptureStage::Idle);
        assert!(capture.raw().is_none());
        let mut processing = CaptureMachine::new(0);
        to_processing(&mut processing);
        assert!(processing.cancel(200).is_err());
        assert_eq!(processing.stage(), CaptureStage::Processing);
        assert_eq!(processing.raw(), Some(&raw()));
    }

    #[test]
    fn capture_failure_records_error_and_retry_clears_it() {
        let mut m = CaptureMachine::new(0);
        m.begin_selection(0).unwrap();
        m.confirm_selection(1).unwrap();
        m.capture_failed("window disappeared".into(), 2).unwrap();
        assert_eq!(m.stage(), CaptureStage::Capturing);
        assert_eq!(m.last_failure(), Some("window disappeared"));
        assert!(m.raw().is_none());
        m.retry_capture(3).unwrap();
        assert_eq!(m.last_failure(), None);
        m.capture_succeeded(raw(), 4).unwrap();
        assert_eq!(m.stage(), CaptureStage::Processing);
    }

    #[test]
    fn processing_failure_keeps_raw_and_retry_reuses_it() {
        let mut m = CaptureMachine::new(0);
        to_processing(&mut m);
        m.processing_failed("encoder crashed".into(), 150).unwrap();
        assert_eq!(m.stage(), CaptureStage::Processing);
        assert_eq!(m.last_failure(), Some("encoder crashed"));
        assert_eq!(m.raw(), Some(&raw()));
        assert!(m.asset().is_none());
        m.retry_processing(160).unwrap();
        assert_eq!(m.last_failure(), None);
        assert_eq!(m.raw(), Some(&raw()));
        m.processing_succeeded(asset(), 210).unwrap();
        assert_eq!(m.stage(), CaptureStage::Ready);
        assert_eq!(m.asset().unwrap().raw_hash, raw().raw_hash);
    }

    #[test]
    fn processing_result_must_reference_preserved_raw() {
        let mut m = CaptureMachine::new(0);
        to_processing(&mut m);
        let mut wrong = asset();
        wrong.raw_hash = "other-raw".into();
        assert!(m.processing_succeeded(wrong, 120).is_err());
        assert_eq!(m.stage(), CaptureStage::Processing);
        assert!(m.asset().is_none());
    }
}
