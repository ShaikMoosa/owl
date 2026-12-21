# After-Capture Automation Plan

> **For agentic workers:** Use executing-plans. Steps use `- [ ]`.
**Goal:** Pure QAH-07 matrix/plan/execution/resume engine.
**Tech Stack:** Rust serde/thiserror.
**Spec:** `docs/superpowers/specs/2026-12-21-after-capture-automation-design.md`
## Constraints
Each action once/order; failure independent; cancellation; no IO in engine.
## Review Focus
Trigger matrix correctness, overlay-disabled fallback, failure continuation, cancellation and resume idempotency.
### Task 1
Create `owl-core/src/after_capture.rs`, tests, lib mod. TDD; then docs, clippy/full tests, fresh review, PR/`SMO-370` In Review.
