# Still Codec and Capture State Machine Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add tested still-image encoding/thumbnail output and the instrumented CAP-11 capture lifecycle.

**Architecture:** Both live as pure modules in `owl-core`; image crate handles encoders, BLAKE3 hashes lineage, state transitions use injected millisecond timestamps and immutable payload records.

**Tech Stack:** Rust 2024, serde, thiserror, blake3, image 0.25.10 (png/jpeg/webp features only).

**Spec:** `docs/superpowers/specs/2026-12-21-still-codec-capture-state-design.md`

## Global Constraints

- No screen pixels are acquired here; raw image input is caller supplied.
- Never overwrite originals; derivative bytes/hashes are separate outputs.
- Bounded memory/dimensions; invalid inputs return errors, never panic.
- Lifecycle is deterministic via injected `now_ms`; no sleeps.
- Tests first, then implementation; run fmt/clippy/tests and fresh review before PR.
- Context7 `image` docs were consulted for v0.25.10.

## Review Focus

- Dimension math overflow / wrong RGBA buffer length / pixel budget boundary.
- PNG alpha, JPEG opaque requirement, WebP support, thumbnail never upscales.
- Repeated encode deterministic; raw hash differs from derivative where expected.
- Illegal state transitions leave state/raw untouched; failed transitions emit no effects.
- Cancel/processing retry and exactly-once archive effects; timing spans sum to total.

### Task 1: Codec pipeline

**Files:** create `crates/owl-core/src/codec.rs`; modify `crates/owl-core/src/lib.rs`, `crates/owl-core/Cargo.toml`.

**Interfaces:** `RawImage { width:u32,height:u32,rgba:Vec<u8> }` with `new`; `OutputFormat::{Png,Jpeg,Webp}`; `EncodeOptions { format, jpeg_quality:Option<u8>, max_thumbnail_edge:u32, max_pixels:u64 }` with `new(format)` defaults; `EncodedStill { bytes, thumbnail:Option<Vec<u8>>, mime,&'static str, width,height, raw_hash, raw_len, derivative_hash, srgb:bool }`; `DecodedStill`; `CodecError`; `encode_still(&RawImage,&EncodeOptions)`; `decode_still(bytes, format, max_pixels)`.

- [ ] Write failing tests for validation, PNG/JPEG/WebP roundtrip, alpha, transparency rejection, deterministic encode, thumbnail bounds, corrupt input, pixel limit.
- [ ] Run `cargo test -p owl-core codec`; expect missing symbols.
- [ ] Implement validation + image crate encoders/decoder + BLAKE3 hashes + thumbnail `thumbnail(max,max)`.
- [ ] Run tests; expect PASS, commit `feat: add still-image codec and thumbnail pipeline`.

### Task 2: Capture lifecycle

**Files:** create `crates/owl-core/src/capture_state.rs`; modify `crates/owl-core/src/lib.rs`.

**Interfaces:** `CaptureStage`; `RawCapture`, `CaptureAsset`, `CaptureEffect`, `DeliveryEffects`, `StageTiming`, `TransitionError`, `CaptureMachine` methods listed in spec. `CaptureMachine::new(now_ms)`, `stage()`, `raw()`, `asset()`, `timings()`, `last_failure()`.

- [ ] Write failing tests for happy path, exactly-once effects, illegal transitions immutability, cancel selection/capture, cancel rejected after raw, capture retry, processing retry preserves raw, timing/summary.
- [ ] Run `cargo test -p owl-core capture_state`; expect missing symbols.
- [ ] Implement explicit transition guard, raw/asset retention, effects, stage timing.
- [ ] Run tests; expect PASS, commit `feat: add instrumented capture state machine`.

### Task 3: Docs, full verify, fresh review, PR

- [ ] Document modules and limitations in `docs/capture-codec-state.md`, README index.
- [ ] Run fmt, clippy core/desktop, all core/platform/desktop tests, npm check, OCR preview.
- [ ] Build review package, dispatch fresh reviewer, fix Critical/Important with TDD, verification-before-completion.
- [ ] Push branch, open PR with SMO-362/SMO-363 evidence and limitations, update Hoopoe to In Review.
