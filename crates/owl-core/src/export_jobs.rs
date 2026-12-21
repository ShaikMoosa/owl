//! EXP-04 background export job queue state machine (IO/encoder injected).
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ExportState {
    Queued,
    Running { percent: u8, phase: String },
    Paused { percent: u8, phase: String },
    Cancelling,
    Cancelled,
    Failed { message: String, attempts: u32 },
    Completed { output_path: String },
}
impl ExportState {
    fn active(&self) -> bool {
        !matches!(self, Self::Cancelled | Self::Completed { .. })
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportJob {
    pub id: u64,
    pub asset_id: String,
    pub state: ExportState,
    pub temp_path: Option<String>,
}
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ExportJobError {
    #[error("asset already has an active export job: {0}")]
    DuplicateActive(u64),
    #[error("export job {0} does not exist")]
    NotFound(u64),
    #[error("invalid export job transition: {0}")]
    Invalid(&'static str),
    #[error("progress must be monotonic and at most 100")]
    Progress,
}
#[derive(Debug, Default)]
pub struct ExportQueue {
    jobs: BTreeMap<u64, ExportJob>,
    queue: VecDeque<u64>,
    next_id: u64,
    notifications: Vec<String>,
}
impl ExportQueue {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get(&self, id: u64) -> Option<&ExportJob> {
        self.jobs.get(&id)
    }
    pub fn jobs(&self) -> impl Iterator<Item = &ExportJob> {
        self.jobs.values()
    }
    pub fn submit(
        &mut self,
        asset_id: impl Into<String>,
        temp_path: Option<String>,
    ) -> Result<u64, ExportJobError> {
        let asset_id = asset_id.into();
        if let Some(existing) = self
            .jobs
            .values()
            .find(|j| j.asset_id == asset_id && j.state.active())
        {
            return Err(ExportJobError::DuplicateActive(existing.id));
        }
        self.next_id = self.next_id.saturating_add(1);
        let id = self.next_id;
        self.jobs.insert(
            id,
            ExportJob {
                id,
                asset_id,
                state: ExportState::Queued,
                temp_path,
            },
        );
        self.queue.push_back(id);
        Ok(id)
    }
    pub fn start_next(&mut self) -> Option<u64> {
        let id = self.queue.pop_front()?;
        let job = self.jobs.get_mut(&id)?;
        job.state = ExportState::Running {
            percent: 0,
            phase: "starting".into(),
        };
        Some(id)
    }
    pub fn progress(
        &mut self,
        id: u64,
        percent: u8,
        phase: impl Into<String>,
    ) -> Result<(), ExportJobError> {
        if percent > 100 {
            return Err(ExportJobError::Progress);
        }
        let job = self.jobs.get_mut(&id).ok_or(ExportJobError::NotFound(id))?;
        match &mut job.state {
            ExportState::Running {
                percent: current,
                phase: current_phase,
            } => {
                if percent < *current {
                    return Err(ExportJobError::Progress);
                }
                *current = percent;
                *current_phase = phase.into();
                Ok(())
            }
            _ => Err(ExportJobError::Invalid("progress requires running state")),
        }
    }
    pub fn cancel(&mut self, id: u64) -> Result<(), ExportJobError> {
        let job = self.jobs.get_mut(&id).ok_or(ExportJobError::NotFound(id))?;
        match job.state {
            ExportState::Queued | ExportState::Paused { .. } => {
                job.state = ExportState::Cancelled;
                self.notifications.push(format!("cancelled:{id}"));
                Ok(())
            }
            ExportState::Running { .. } => {
                job.state = ExportState::Cancelling;
                Ok(())
            }
            _ => Err(ExportJobError::Invalid("job is not cancellable")),
        }
    }
    /// Encoder acknowledges cancellation; temp cleanup is the injected worker's responsibility.
    pub fn finish_cancel(&mut self, id: u64) -> Result<(), ExportJobError> {
        let job = self.jobs.get_mut(&id).ok_or(ExportJobError::NotFound(id))?;
        if job.state != ExportState::Cancelling {
            return Err(ExportJobError::Invalid("expected cancelling state"));
        }
        job.state = ExportState::Cancelled;
        self.notifications.push(format!("cancelled:{id}"));
        Ok(())
    }
    pub fn complete(
        &mut self,
        id: u64,
        output_path: impl Into<String>,
    ) -> Result<(), ExportJobError> {
        let job = self.jobs.get_mut(&id).ok_or(ExportJobError::NotFound(id))?;
        if matches!(job.state, ExportState::Running { .. }) {
            job.state = ExportState::Completed {
                output_path: output_path.into(),
            };
            self.notifications.push(format!("completed:{id}"));
            Ok(())
        } else {
            Err(ExportJobError::Invalid("only running jobs may complete"))
        }
    }
    pub fn fail(&mut self, id: u64, message: impl Into<String>) -> Result<(), ExportJobError> {
        let job = self.jobs.get_mut(&id).ok_or(ExportJobError::NotFound(id))?;
        if matches!(job.state, ExportState::Running { .. }) {
            job.state = ExportState::Failed {
                message: message.into(),
                attempts: 1,
            };
            self.notifications.push(format!("failed:{id}"));
            Ok(())
        } else {
            Err(ExportJobError::Invalid("only running jobs may fail"))
        }
    }
    pub fn retry(&mut self, id: u64) -> Result<(), ExportJobError> {
        let job = self.jobs.get_mut(&id).ok_or(ExportJobError::NotFound(id))?;
        if let ExportState::Failed { message, attempts } = &job.state {
            job.state = ExportState::Failed {
                message: message.clone(),
                attempts: attempts.saturating_add(1),
            };
            job.state = ExportState::Queued;
            self.queue.push_back(id);
            Ok(())
        } else {
            Err(ExportJobError::Invalid("only failed jobs may retry"))
        }
    }
    pub fn pause(&mut self, id: u64) -> Result<(), ExportJobError> {
        let job = self.jobs.get_mut(&id).ok_or(ExportJobError::NotFound(id))?;
        if let ExportState::Running { percent, phase } = &job.state {
            job.state = ExportState::Paused {
                percent: *percent,
                phase: phase.clone(),
            };
            Ok(())
        } else {
            Err(ExportJobError::Invalid("only running jobs may pause"))
        }
    }
    pub fn resume(&mut self, id: u64) -> Result<(), ExportJobError> {
        let job = self.jobs.get_mut(&id).ok_or(ExportJobError::NotFound(id))?;
        if let ExportState::Paused { percent, phase } = &job.state {
            job.state = ExportState::Running {
                percent: *percent,
                phase: phase.clone(),
            };
            Ok(())
        } else {
            Err(ExportJobError::Invalid("only paused jobs may resume"))
        }
    }
    /// After crash/restart: unfinished jobs become queued again, failed/cancelled
    /// remain terminal and completed notifications are preserved in jobs.
    pub fn reconcile_after_crash(&mut self) -> usize {
        let mut count = 0;
        let mut restart = Vec::new();
        for job in self.jobs.values_mut() {
            if matches!(
                job.state,
                ExportState::Running { .. } | ExportState::Paused { .. } | ExportState::Cancelling
            ) {
                job.state = ExportState::Queued;
                restart.push(job.id);
                count += 1;
            }
        }
        for id in restart {
            if !self.queue.contains(&id) {
                self.queue.push_back(id);
            }
        }
        count
    }
    pub fn drain_notifications(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notifications)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_conflicting_job_per_asset_and_retry_cancel_lifecycle() {
        let mut q = ExportQueue::new();
        let a = q.submit("asset", Some("tmp.part".into())).unwrap();
        assert!(
            matches!(q.submit("asset", None), Err(ExportJobError::DuplicateActive(id)) if id == a)
        );
        let b = q.submit("asset2", None).unwrap();
        assert_ne!(a, b);
        assert_eq!(q.start_next(), Some(a));
        q.progress(a, 25, "encode").unwrap();
        assert_eq!(q.progress(a, 24, "encode"), Err(ExportJobError::Progress));
        q.fail(a, "disk full").unwrap();
        assert!(q.retry(a).is_ok());
        assert_eq!(q.start_next(), Some(b));
        q.cancel(b).unwrap();
        q.finish_cancel(b).unwrap();
        assert!(matches!(q.get(b).unwrap().state, ExportState::Cancelled));
        assert_eq!(q.start_next(), Some(a));
        q.cancel(a).unwrap();
        assert_eq!(
            q.complete(a, "out.mp4"),
            Err(ExportJobError::Invalid("only running jobs may complete"))
        );
        q.finish_cancel(a).unwrap();
        assert!(
            q.drain_notifications()
                .iter()
                .any(|n| n.starts_with("cancelled"))
        );
    }
    #[test]
    fn fake_encoder_progress_pause_resume_complete_and_crash_reconcile() {
        let mut q = ExportQueue::new();
        let id = q.submit("asset", None).unwrap();
        q.start_next().unwrap();
        q.progress(id, 40, "encode").unwrap();
        assert_eq!(q.progress(id, 101, "done"), Err(ExportJobError::Progress));
        q.pause(id).unwrap();
        assert!(q.progress(id, 50, "encode").is_err());
        q.resume(id).unwrap();
        q.progress(id, 80, "mux").unwrap();
        assert_eq!(q.reconcile_after_crash(), 1);
        assert_eq!(q.get(id).unwrap().state, ExportState::Queued);
        assert_eq!(q.start_next(), Some(id));
        q.progress(id, 99, "mux").unwrap();
        q.complete(id, "owl.mp4").unwrap();
        assert!(matches!(
            q.get(id).unwrap().state,
            ExportState::Completed { .. }
        ));
        assert_eq!(q.drain_notifications(), vec!["completed:1"]);
    }
}
