# Overlay Behavior Plan
> Use executing-plans. Steps use `- [ ]`.
**Goal:** QAH-06 pure placement/stack/timer/hide controller.
**Spec:** `docs/superpowers/specs/2026-12-21-overlay-behavior-design.md`
## Constraints
Defer native windows/UI; deterministic timing; work-area bounds incl negative origins.
## Review Focus
Stack overflow, hover/hidden timer pause, max_stack eviction, restore/hide state.
### Task 1
Create `owl-core/src/overlay_behavior.rs` + tests + lib mod, docs, full checks, fresh review, PR `SMO-369` In Review.
