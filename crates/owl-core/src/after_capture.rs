//! QAH-07 pure after-capture automation matrix and ordered pipeline.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureTrigger {
    Screenshot,
    Recording,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterCaptureAction {
    ShowOverlay,
    CopyFile,
    Save,
    UploadAndLink,
    Annotate,
    Pin,
    OpenEditor,
}

const ACTION_ORDER: [AfterCaptureAction; 7] = [
    AfterCaptureAction::ShowOverlay,
    AfterCaptureAction::CopyFile,
    AfterCaptureAction::Save,
    AfterCaptureAction::UploadAndLink,
    AfterCaptureAction::Annotate,
    AfterCaptureAction::Pin,
    AfterCaptureAction::OpenEditor,
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerSet {
    pub screenshot: bool,
    pub recording: bool,
}

impl TriggerSet {
    fn enabled(self, trigger: CaptureTrigger) -> bool {
        match trigger {
            CaptureTrigger::Screenshot => self.screenshot,
            CaptureTrigger::Recording => self.recording,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationMatrix {
    pub rules: BTreeMap<AfterCaptureAction, TriggerSet>,
}

impl Default for AutomationMatrix {
    fn default() -> Self {
        Self::new()
    }
}

impl AutomationMatrix {
    pub fn new() -> Self {
        let mut rules = BTreeMap::new();
        rules.insert(
            AfterCaptureAction::ShowOverlay,
            TriggerSet {
                screenshot: true,
                recording: true,
            },
        );
        Self { rules }
    }
    pub fn set(&mut self, action: AfterCaptureAction, trigger: CaptureTrigger, enabled: bool) {
        let rule = self.rules.entry(action).or_default();
        match trigger {
            CaptureTrigger::Screenshot => rule.screenshot = enabled,
            CaptureTrigger::Recording => rule.recording = enabled,
        }
    }
    pub fn is_enabled(&self, action: AfterCaptureAction, trigger: CaptureTrigger) -> bool {
        self.rules
            .get(&action)
            .copied()
            .unwrap_or_default()
            .enabled(trigger)
    }
    pub fn plan(&self, trigger: CaptureTrigger, overlay_available: bool) -> PipelinePlan {
        let actions = ACTION_ORDER
            .into_iter()
            .filter(|action| {
                self.is_enabled(*action, trigger)
                    && !(*action == AfterCaptureAction::ShowOverlay && !overlay_available)
            })
            .collect::<Vec<_>>();
        let alternate_confirmation = !actions.contains(&AfterCaptureAction::ShowOverlay);
        PipelinePlan {
            trigger,
            actions,
            alternate_confirmation,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelinePlan {
    trigger: CaptureTrigger,
    actions: Vec<AfterCaptureAction>,
    alternate_confirmation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunStatus {
    Completed(String),
    Failed(String),
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReport {
    pub trigger: CaptureTrigger,
    pub results: BTreeMap<AfterCaptureAction, RunStatus>,
}

impl RunReport {
    pub fn outcome(&self, action: AfterCaptureAction) -> Option<&RunStatus> {
        self.results.get(&action)
    }
    pub fn failed_actions(&self) -> Vec<AfterCaptureAction> {
        self.results
            .iter()
            .filter_map(|(a, s)| matches!(s, RunStatus::Failed(_)).then_some(*a))
            .collect()
    }
}

fn drive<E: FnMut(AfterCaptureAction) -> RunStatus>(
    plan: &PipelinePlan,
    seed: &BTreeMap<AfterCaptureAction, RunStatus>,
    executor: &mut E,
) -> RunReport {
    let mut results: BTreeMap<AfterCaptureAction, RunStatus> = seed
        .iter()
        .filter(|(_, status)| matches!(status, RunStatus::Completed(_)))
        .map(|(action, status)| (*action, status.clone()))
        .collect();
    let mut cancelled = false;
    for action in &plan.actions {
        if results.contains_key(action) {
            continue;
        }
        if cancelled {
            results.insert(*action, RunStatus::Cancelled);
            continue;
        }
        let status = executor(*action);
        if matches!(status, RunStatus::Cancelled) {
            cancelled = true;
        }
        results.insert(*action, status);
    }
    RunReport {
        trigger: plan.trigger,
        results,
    }
}

pub fn execute_plan<E: FnMut(AfterCaptureAction) -> RunStatus>(
    plan: &PipelinePlan,
    executor: &mut E,
) -> RunReport {
    drive(plan, &BTreeMap::new(), executor)
}

pub fn resume_plan<E: FnMut(AfterCaptureAction) -> RunStatus>(
    plan: &PipelinePlan,
    previous: &RunReport,
    executor: &mut E,
) -> Result<RunReport, ResumeError> {
    if previous.trigger != plan.trigger {
        return Err(ResumeError);
    }
    Ok(drive(plan, &previous.results, executor))
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
#[error("previous report trigger does not match this pipeline plan")]
pub struct ResumeError;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_plan_is_ordered_per_trigger_and_roundtrips_json() {
        let mut m = AutomationMatrix::new();
        m.set(AfterCaptureAction::Save, CaptureTrigger::Screenshot, true);
        m.set(
            AfterCaptureAction::CopyFile,
            CaptureTrigger::Screenshot,
            true,
        );
        m.set(
            AfterCaptureAction::OpenEditor,
            CaptureTrigger::Recording,
            true,
        );
        let plan = m.plan(CaptureTrigger::Screenshot, true);
        assert_eq!(
            plan.actions,
            vec![
                AfterCaptureAction::ShowOverlay,
                AfterCaptureAction::CopyFile,
                AfterCaptureAction::Save
            ]
        );
        assert!(!plan.alternate_confirmation);
        let recording = m.plan(CaptureTrigger::Recording, true);
        assert_eq!(
            recording.actions,
            vec![
                AfterCaptureAction::ShowOverlay,
                AfterCaptureAction::OpenEditor
            ]
        );
        let restored: AutomationMatrix =
            serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(restored, m);
    }

    #[test]
    fn disabled_or_unavailable_overlay_requires_alternate_confirmation() {
        let mut m = AutomationMatrix::new();
        m.set(
            AfterCaptureAction::ShowOverlay,
            CaptureTrigger::Screenshot,
            false,
        );
        m.set(AfterCaptureAction::Save, CaptureTrigger::Screenshot, true);
        let plan = m.plan(CaptureTrigger::Screenshot, true);
        assert!(!plan.actions.contains(&AfterCaptureAction::ShowOverlay));
        assert!(plan.alternate_confirmation);
        let mut available = AutomationMatrix::new();
        available.set(AfterCaptureAction::Save, CaptureTrigger::Screenshot, true);
        let plan = available.plan(CaptureTrigger::Screenshot, false);
        assert_eq!(plan.actions, vec![AfterCaptureAction::Save]);
        assert!(plan.alternate_confirmation);
    }

    #[test]
    fn executes_each_action_once_in_order_and_continues_independent_failure() {
        let mut m = AutomationMatrix::new();
        for action in [
            AfterCaptureAction::Save,
            AfterCaptureAction::CopyFile,
            AfterCaptureAction::Pin,
        ] {
            m.set(action, CaptureTrigger::Screenshot, true);
        }
        let plan = m.plan(CaptureTrigger::Screenshot, true);
        let mut calls = Vec::new();
        let report = execute_plan(&plan, &mut |action| {
            calls.push(action);
            if action == AfterCaptureAction::CopyFile {
                RunStatus::Failed("clipboard busy".into())
            } else {
                RunStatus::Completed(format!("out:{action:?}"))
            }
        });
        assert_eq!(calls, plan.actions);
        assert_eq!(calls.len(), 4);
        assert!(matches!(
            report.outcome(AfterCaptureAction::CopyFile),
            Some(RunStatus::Failed(_))
        ));
        assert!(matches!(
            report.outcome(AfterCaptureAction::Save),
            Some(RunStatus::Completed(_))
        ));
        assert!(matches!(
            report.outcome(AfterCaptureAction::Pin),
            Some(RunStatus::Completed(_))
        ));
    }

    #[test]
    fn cancellation_stops_new_actions_and_marks_remaining_cancelled() {
        let mut m = AutomationMatrix::new();
        m.set(AfterCaptureAction::Save, CaptureTrigger::Screenshot, true);
        m.set(
            AfterCaptureAction::CopyFile,
            CaptureTrigger::Screenshot,
            true,
        );
        let plan = m.plan(CaptureTrigger::Screenshot, true);
        let mut calls = 0;
        let report = execute_plan(&plan, &mut |action| {
            calls += 1;
            if action == AfterCaptureAction::ShowOverlay {
                RunStatus::Cancelled
            } else {
                RunStatus::Completed("unexpected".into())
            }
        });
        assert_eq!(calls, 1);
        assert!(matches!(
            report.outcome(AfterCaptureAction::CopyFile),
            Some(RunStatus::Cancelled)
        ));
        assert!(matches!(
            report.outcome(AfterCaptureAction::Save),
            Some(RunStatus::Cancelled)
        ));
    }

    #[test]
    fn resume_skips_completed_actions_and_retries_failed_without_duplicate_output() {
        let mut m = AutomationMatrix::new();
        m.set(AfterCaptureAction::Save, CaptureTrigger::Screenshot, true);
        m.set(
            AfterCaptureAction::CopyFile,
            CaptureTrigger::Screenshot,
            true,
        );
        m.set(AfterCaptureAction::Pin, CaptureTrigger::Screenshot, true);
        let plan = m.plan(CaptureTrigger::Screenshot, true);
        let first = execute_plan(&plan, &mut |action| {
            if action == AfterCaptureAction::CopyFile {
                RunStatus::Failed("clipboard busy".into())
            } else {
                RunStatus::Completed(format!("first:{action:?}"))
            }
        });
        let mut retried = Vec::new();
        let second = resume_plan(&plan, &first, &mut |action| {
            retried.push(action);
            RunStatus::Completed(format!("retry:{action:?}"))
        })
        .unwrap();
        assert!(!retried.contains(&AfterCaptureAction::Save));
        assert!(!retried.contains(&AfterCaptureAction::Pin));
        assert!(retried.contains(&AfterCaptureAction::CopyFile));
        let first_save = first.outcome(AfterCaptureAction::Save).unwrap().clone();
        assert_eq!(
            second.outcome(AfterCaptureAction::Save).unwrap(),
            &first_save
        );
        assert!(matches!(
            second.outcome(AfterCaptureAction::CopyFile),
            Some(RunStatus::Completed(_))
        ));
    }

    #[test]
    fn resume_cancellation_preserves_later_completed_outputs_and_trigger_isolates() {
        let mut m = AutomationMatrix::new();
        m.set(AfterCaptureAction::Save, CaptureTrigger::Screenshot, true);
        m.set(
            AfterCaptureAction::CopyFile,
            CaptureTrigger::Screenshot,
            true,
        );
        m.set(AfterCaptureAction::Pin, CaptureTrigger::Screenshot, true);
        let plan = m.plan(CaptureTrigger::Screenshot, true);
        let mut first_calls = 0;
        let first = execute_plan(&plan, &mut |action| {
            first_calls += 1;
            if action == AfterCaptureAction::Save {
                RunStatus::Failed("disk full".into())
            } else {
                RunStatus::Completed(format!("done:{action:?}"))
            }
        });
        assert_eq!(first_calls, 4);
        let second = resume_plan(&plan, &first, &mut |action| {
            assert_eq!(action, AfterCaptureAction::Save);
            RunStatus::Cancelled
        })
        .unwrap();
        assert!(matches!(
            second.outcome(AfterCaptureAction::CopyFile),
            Some(RunStatus::Completed(_))
        ));
        assert!(matches!(
            second.outcome(AfterCaptureAction::Pin),
            Some(RunStatus::Completed(_))
        ));
        assert!(matches!(
            second.outcome(AfterCaptureAction::Save),
            Some(RunStatus::Cancelled)
        ));
        let other = AutomationMatrix::new().plan(CaptureTrigger::Recording, true);
        assert!(resume_plan(&other, &second, &mut |_| RunStatus::Completed("bad".into())).is_err());
    }
}
