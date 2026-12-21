# Quick Access Controller Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans. Steps use `- [ ]`.

**Goal:** Implement QAH-01 controller.
**Architecture:** pure `owl-core::quick_access` module; no React/native calls.
**Tech Stack:** Rust serde/thiserror.
**Spec:** `docs/superpowers/specs/2026-12-21-quick-access-controller-design.md`

## Global Constraints
No presentation/UI claim. Caller triggers capture/export events; controller dedupes and owns state. Illegal transitions must not mutate.
## Review Focus
Dedupe history after close/restart; new event clearing stale errors; exactly one open per unique event; closed state has no active card.
### Task 1
**Files:** create `crates/owl-core/src/quick_access.rs`, modify `lib.rs`.
**Interfaces:** `QuickAccessCard`, `QuickAccessKind`, `QuickAccessState`, `QuickAccessError`, `ShowOutcome`, `QuickAccessController`.
- [ ] Write failing transition/dedupe/restart tests.
- [ ] Run `cargo test -p owl-core quick_access` (missing module).
- [ ] Implement minimal state machine; run full tests/clippy; commit.
### Task 2
- [ ] Docs/index, fresh review, fix findings, push PR and mark `SMO-364` In Review.
