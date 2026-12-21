//! HIS-02 pure retention/purge policy with an injected clock.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const DAY_MS: u64 = 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetentionPolicy {
    pub retention_days: u32,
    pub grace_days: u32,
}
impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            retention_days: 30,
            grace_days: 7,
        }
    }
}
impl RetentionPolicy {
    pub fn cutoff_ms(self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(
            u64::from(self.retention_days.saturating_add(self.grace_days)).saturating_mul(DAY_MS),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryAsset {
    pub id: String,
    pub created_at_ms: u64,
    pub size_bytes: u64,
    pub pinned: bool,
    pub project_referenced: bool,
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PurgePlan {
    pub expired_ids: Vec<String>,
    pub retained_ids: Vec<String>,
    pub protected_pinned: usize,
    pub protected_project: usize,
    pub protected_external: usize,
    pub reclaimable_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteDecision {
    DeleteLocalAsset,
    KeepExternalOriginal,
    BlockedProtected,
}

/// A boundary (age == retention+grace) is retained; only strictly older
/// unpinned, unreferenced, non-external assets are purge candidates.
pub fn plan_purge(assets: &[HistoryAsset], policy: RetentionPolicy, now_ms: u64) -> PurgePlan {
    let cutoff = policy.cutoff_ms(now_ms);
    let mut plan = PurgePlan::default();
    for asset in assets {
        if asset.pinned {
            plan.protected_pinned += 1;
            plan.retained_ids.push(asset.id.clone());
            continue;
        }
        if asset.project_referenced {
            plan.protected_project += 1;
            plan.retained_ids.push(asset.id.clone());
            continue;
        }
        if asset.external {
            plan.protected_external += 1;
            plan.retained_ids.push(asset.id.clone());
            continue;
        }
        if asset.created_at_ms < cutoff {
            plan.expired_ids.push(asset.id.clone());
            plan.reclaimable_bytes = plan.reclaimable_bytes.saturating_add(asset.size_bytes);
        } else {
            plan.retained_ids.push(asset.id.clone());
        }
    }
    plan.expired_ids.sort();
    plan
}

pub fn delete_decision(asset: &HistoryAsset) -> DeleteDecision {
    if asset.external {
        DeleteDecision::KeepExternalOriginal
    } else if asset.pinned || asset.project_referenced {
        DeleteDecision::BlockedProtected
    } else {
        DeleteDecision::DeleteLocalAsset
    }
}

/// Selective purge allows a user to delete local assets regardless of age while
/// never touching protected or externally owned files.
pub fn eligible_ids_for_delete(
    assets: &[HistoryAsset],
    requested: &BTreeSet<String>,
) -> Vec<String> {
    assets
        .iter()
        .filter(|asset| {
            requested.contains(&asset.id)
                && delete_decision(asset) == DeleteDecision::DeleteLocalAsset
        })
        .map(|asset| asset.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(id: &str, age_days: u64) -> HistoryAsset {
        let now = 200u64 * DAY_MS;
        HistoryAsset {
            id: id.into(),
            created_at_ms: now.saturating_sub(age_days * DAY_MS),
            size_bytes: 100,
            pinned: false,
            project_referenced: false,
            external: false,
        }
    }
    #[test]
    fn purge_boundaries_and_grace_are_exact() {
        let now = 200 * DAY_MS;
        let mut assets = vec![asset("boundary", 37), asset("expired", 38)];
        assets[0].created_at_ms = now - 37 * DAY_MS;
        assets[1].created_at_ms = now - 37 * DAY_MS - 1;
        let plan = plan_purge(&assets, RetentionPolicy::default(), now);
        assert_eq!(plan.expired_ids, vec!["expired"]);
        assert_eq!(plan.retained_ids, vec!["boundary"]);
        assert_eq!(plan.reclaimable_bytes, 100);
    }
    #[test]
    fn pinned_project_and_external_are_never_auto_purged() {
        let now = 500 * DAY_MS;
        let mut a = asset("pinned", 400);
        a.pinned = true;
        let mut b = asset("project", 400);
        b.project_referenced = true;
        let mut c = asset("external", 400);
        c.external = true;
        let plan = plan_purge(&[a, b, c], RetentionPolicy::default(), now);
        assert!(plan.expired_ids.is_empty());
        assert_eq!(plan.protected_pinned, 1);
        assert_eq!(plan.protected_project, 1);
        assert_eq!(plan.protected_external, 1);
    }
    #[test]
    fn manual_delete_never_removes_protected_or_original_external() {
        let now = 200 * DAY_MS;
        let mut pinned = asset("pinned", 1);
        pinned.pinned = true;
        let mut external = asset("external", 1);
        external.external = true;
        let local = asset("local", 1);
        assert_eq!(delete_decision(&pinned), DeleteDecision::BlockedProtected);
        assert_eq!(
            delete_decision(&external),
            DeleteDecision::KeepExternalOriginal
        );
        assert_eq!(delete_decision(&local), DeleteDecision::DeleteLocalAsset);
        let requested: BTreeSet<_> = ["pinned", "external", "local"].map(String::from).into();
        assert_eq!(
            eligible_ids_for_delete(&[pinned, external, local], &requested),
            vec!["local"]
        );
        assert_eq!(now, 200 * DAY_MS);
    }
    #[test]
    fn future_and_leap_span_assets_retain_safely_with_fake_clock() {
        let now = 1_709_164_800_000; // 2024-02-29 UTC, after leap day
        let old = HistoryAsset {
            id: "old".into(),
            created_at_ms: now - 400 * DAY_MS,
            size_bytes: 7,
            pinned: false,
            project_referenced: false,
            external: false,
        };
        let future = HistoryAsset {
            id: "future".into(),
            created_at_ms: now + DAY_MS,
            size_bytes: 7,
            pinned: false,
            project_referenced: false,
            external: false,
        };
        let plan = plan_purge(&[old, future], RetentionPolicy::default(), now);
        assert_eq!(plan.expired_ids, vec!["old"]);
        assert_eq!(plan.retained_ids, vec!["future"]);
    }
}
