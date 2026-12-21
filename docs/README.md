# Owl engineering handbook

Owl is an original desktop capture product inspired by the category defined by
CleanShot X. We build capability parity under our own brand, code, visual
language and assets. We do not ship CleanShot trademarks, artwork, copy or the
`cleanshot://` URL namespace.

## Start here

- [Architecture](architecture.md) — crate boundaries and request flow.
- [Threat model](security/threat-model.md) — protected assets and release-blocking controls.
- [ADR index](adr/README.md) — decisions that shape the implementation.
- [Contract workflow](contracts.md) — how Rust owns the command vocabulary.
- [Deep links](deep-links.md) — Owl URI grammar, policy and examples.
- [Diagnostics](diagnostics.md) — redacted logs, panic containment and bundles.
- [Capture geometry and self-timer](capture-geometry.md) — DPI-safe rectangles, Windows snapshots and deterministic countdown.
- [Still-image codec and capture state](capture-codec-state.md) — deterministic PNG/JPEG/WebP output, thumbnails and lifecycle timing.
- [Previous-area recapture](previous-area-recapture.md) — per-display physical memory and stale-layout fallback.
- [Quick Access controller](quick-access-controller.md) — deduped ready/upload/copy/error state machine.
- [After-capture automation](after-capture-automation.md) — per-trigger ordered action pipeline and idempotent resume.
- [Overlay behavior](overlay-behavior.md) — work-area placement, stacking, timeout and hide/restore.
- [Export naming and atomic save](export-save-service.md) — deterministic templates, overwrite policies, collision-safe writes.
- [Persistence batch](persistence-batch.md) — retention/purge policy and crash-safe project journal.
- [Pinned-window controller](pinned-window-controller.md) — PIN-01/02 geometry, lock/click-through and restart state.
- [Annotation core batch](annotation-core-batch.md) — scene graph/undo, colors/palette and transform math.
- [In-progress batch](in-progress-batch.md) — complete pixel transforms, clipboard payload formats, window recipe descriptors.
- [Export services batch](export-services-batch.md) — EXP-02 settings/planner and EXP-04 job queue manager.
- [Recording core batch](recording-core-batch.md) — REC-01 preflight/remediation and REC-02 recording state machine.
- [Contributing](../CONTRIBUTING.md) — setup, tests and review expectations.

## Product context

The working Hoopoe project is **OWL — Owl Desktop Capture OS**. The research
dossier and screen prototypes remain in the parent Owl workspace for product
reference; this repository is the implementation source of truth.
