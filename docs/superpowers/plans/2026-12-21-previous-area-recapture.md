# Previous-Area Recapture Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add tested per-display previous-area memory and stale-display fallback policy.

**Architecture:** Pure `owl-core::previous_area` module consumes `owl_core::geometry` snapshots; no OS calls/pixels.

**Tech Stack:** Rust, serde, thiserror, existing `geometry.rs`.

**Spec:** `docs/superpowers/specs/2026-12-21-previous-area-recapture-design.md`

## Global Constraints

- Physical selection is exact; logical conversion is for overlay reuse only.
- Unknown monitor or stale bounds never recaptures; returns actionable fallback.
- No capture/overlay UI claim; controller wiring follows.
- TDD, fmt/clippy/tests, fresh review, PR with `SMO-357`.

## Review Focus

- Stale rectangle after disconnect/resolution change; multiple display choice.
- Mixed-DPI unchanged physical rect survives DPI change if still in bounds.
- Invalid/zero-area/out-of-bounds selections rejected atomically.

### Task 1: Previous-area store

**Files:** create `crates/owl-core/src/previous_area.rs`; modify `lib.rs`.

**Interfaces:** `FallbackReason { DisplayDisconnected, BoundsChanged }`; `PreviousAreaResolution::{None, Recapture { monitor_id, physical_rect, logical_rect }, FallbackToArea { reason, message }}`; `PreviousAreaStore::{new, remember, resolve, forget, clear, last_monitor_id, len}`; `PreviousAreaError`.

- [ ] Write failing tests named in spec plus validation cases.
- [ ] Run `cargo test -p owl-core previous_area`; expect missing module.
- [ ] Implement validated store and pure resolution.
- [ ] Run full core tests, fmt, clippy; expect PASS.
- [ ] Commit `feat: add previous-area recapture policy`; docs commit.

### Task 2: Docs, review, PR

- [ ] Add `docs/previous-area-recapture.md` and README index.
- [ ] Full checks, review package, fresh reviewer, fix findings with TDD.
- [ ] Push branch, open PR, update Hoopoe `SMO-357` In Review with evidence.
