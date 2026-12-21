# Owl Initial Release — Core Screenshot Flow Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship Owl v0.1 Core Flow on Windows: capture → immutable PNG asset → Quick Access → native Copy/Save → persisted History.

**Architecture:** Add a real Windows capture adapter returning `owl-core::codec::RawImage`, then connect it to the existing capture state/codec/blob/automation controllers through Tauri commands and typed React window surfaces. Build one running vertical slice at a time; leave unsupported release non-goals visibly unavailable.

**Tech Stack:** Rust 2024, `owl-core`, `owl-platform-windows`, Tauri v2 commands/windows, React 19 + Vite + TypeScript, SQLite (`rusqlite` when implemented), Windows GDI/DIB clipboard APIs.

**Spec:** `docs/superpowers/specs/2026-12-21-initial-release-core-flow.md`

## Global Constraints

- Windows 10/11 x64 first; core domain remains portable behind platform traits.
- Raw captures are immutable, content-addressed and never overwritten by edits.
- Encoding and filesystem work stays off the UI thread; image work is bounded.
- Never claim success for unavailable/failed actions; no half-written exports.
- Use the shared Rust action registry for capture/menu/shortcut routes.
- A ticket is Done only when acceptance works through the real app and CI is green.
- v0.1 non-goals from the spec must not appear as enabled product controls.

## Review Focus

- Mixed-DPI/negative-origin display selection must not shift pixels.
- Capture failure, cancel and display disconnect must return to a usable state.
- Clipboard alpha and multi-monitor images must survive paste into other apps.
- Permission-denied/disk-full save must preserve the asset and be retryable.
- Restart must not duplicate History rows or lose a committed capture.

---

### Task 1 (M1): Real fullscreen capture command — SMO-356

**Files:**
- Create: `crates/owl-platform-windows/src/capture.rs`
- Modify: `crates/owl-platform-windows/src/lib.rs`
- Create: `src-tauri/src/capture_ipc.rs`
- Modify: `src-tauri/src/lib.rs` (module + handler registration)
- Add tests in `capture.rs` and `capture_ipc.rs`

**Interfaces:**
- Produces: `owl_platform_windows::capture::capture_display(display_id: Option<&str>) -> Result<CapturedImage, CaptureError>` where `CapturedImage { width: u32, height: u32, rgba: Vec<u8> }`.
- Produces: async Tauri command `capture_display_png(display_id: Option<String>) -> Result<Vec<u8>, String>`.

- [ ] Write a fixture test that captures a known GDI memory DC and asserts width/height, BGRA→RGBA conversion, and opaque alpha.
- [ ] Add negative tests for invalid display id and a missing/invalid DC; no panic.
- [ ] Implement GDI `GetDC(NULL)`/compatible DC/bitmap/`BitBlt`/`GetDIBits`; select the cursor display from existing monitor geometry; convert BGRA to RGBA.
- [ ] Expose async Tauri command using `spawn_blocking`, encode through `owl_core::codec::encode_still` PNG; cap output with the existing pixel budget.
- [ ] Run `cargo test -p owl-platform-windows`, `cargo test -p owl-desktop capture`, `cargo clippy -p owl-core -p owl-desktop --all-targets -- -D warnings`.
- [ ] Manual smoke: `npm run tauri dev`, invoke command against the real desktop, open returned PNG and visually compare edges/colors at 100% and 150% scaling.
- [ ] Commit: `feat: capture real display pixels on Windows`.

### Task 2 (M2): Durable capture publication — SMO-362, SMO-363

**Files:** `owl-core::capture_state`, `owl-core::blob_store`, new `src-tauri/src/capture_service.rs`, `src-tauri/src/lib.rs`

**Interfaces:** consumes Task 1 output; produces `CaptureService::capture_and_publish(trigger)` returning `CaptureAsset { asset_id, raw_hash, png_bytes, width, height }`.

- [ ] Add failing integration test: real fixture bytes → BlobStore raw object → PNG derivative → immutable CaptureAsset, retry does not duplicate asset.
- [ ] Implement service with injected codec/clock/blob root; encode on worker thread; store raw first, publish metadata only after both writes succeed.
- [ ] Wire existing `CaptureMachine` transitions and latency timings; cancel/failure leaves no Ready asset.
- [ ] Add Tauri command returning asset descriptor + PNG bytes; no base64 persistence in SQLite.
- [ ] Run Rust/desktop tests + manual fullscreen capture smoke. Commit.

### Task 3 (M1/M2): Area selection overlay — SMO-354

**Files:** new `src/components/AreaOverlay.tsx`, `src/styles/overlay.css`, `src/components/AreaOverlay.test.tsx`, Tauri geometry/overlay command module.

- [ ] Test selection clamping, minimum size, 8-handle drag, arrow-key nudge/resize, ratio lock, Esc cancel, Enter commit.
- [ ] Test physical-pixel mapping at 100/125/150/200% fixtures using `owl-core::geometry`.
- [ ] Create transparent fullscreen overlay spanning virtual screen; freeze captured desktop as backdrop; render dim mask, crosshair, magnifier/RGB and dimension fields.
- [ ] Consume Task 2 capture service; cancel emits no asset; Enter returns exact physical rect to service.
- [ ] Manual test on single and mixed-DPI dual monitors; confirm underlying apps receive no input while selecting.
- [ ] Commit only when a real area selection produces a pixel-exact PNG.

### Task 4 (M3): Quick Access native window — SMO-365, SMO-369, SMO-349, SMO-340

**Files:** `src/components/QuickAccessCard.tsx`, `src/windows/QuickAccessWindow.tsx`, `src-tauri/src/window_manager.rs`, tests.

- [ ] Test per-window mount/routing for `quick-access`, loading/empty/error/ready, keyboard focus and labelled actions.
- [ ] Implement borderless always-on-top Quick Access window using `window_recipes`; clamp to work area; show actual thumbnail metadata.
- [ ] Wire controller events once per asset; auto-close pause/restore remains deterministic.
- [ ] Manual test: capture appears on cursor display; moves correctly with negative-origin monitor; close leaves asset in History.

### Task 5 (M3): Native Copy and Save — SMO-366

**Files:** `owl-platform-windows/src/clipboard.rs`, `src-tauri/src/qah_actions.rs`, `src/components/QuickAccessCard.tsx`, tests.

- [ ] Test DIBV5 header/masks/alpha and UTF-16 file-drop list from clipboard payload; Windows clipboard roundtrip test.
- [ ] Implement `OpenClipboard`/`SetClipboardData(CF_DIBV5, CF_UNICODETEXT optional)` with RAII close and retryable failures.
- [ ] Implement Save from PNG bytes through existing naming/atomic save service; errors return structured recoverable state.
- [ ] Wire enabled Copy/Save buttons with success/error status; auto-close only after confirmed success.
- [ ] Manual: paste into Paint/text editor/browser; save twice with overwrite policy; deny folder permission and verify retry.

### Task 6 (M4): Persisted History — SMO-371, SMO-374, SMO-417

**Files:** new `owl-core::database` or SQLite repository module, `src-tauri/src/history_commands.rs`, `src/components/HistoryView.tsx`, tests.

- [ ] SQLite migration 001: assets, derivatives, history_entries with foreign keys/WAL; no pixel blobs inside DB.
- [ ] Test transaction rollback, corrupt DB recoverable error, delete cascade, restart persistence, duplicate-event dedupe.
- [ ] Persist exact capture metadata once; list/search/filter/group through existing history query core; lazy thumbnails from derivative cache.
- [ ] Implement History window/gallery with keyboard selection, open, reveal, pin, delete; empty/error/loading states.
- [ ] Manual: capture → copy/save → close app → reopen → image still present; bad DB recovery path shown.

### Task 7 (M4): Working app integration and visible honest shell

- [ ] Wire tray menu + global shortcut to the real capture command instead of preview-only feedback.
- [ ] Replace "foundation preview" wording with v0.1 scope and disabled/not-in-release labels for non-goals.
- [ ] Add a smoke command/doc: launch, shortcut, capture, paste, save, history. Record result in `docs/release/v0.1-smoke.md`.
- [ ] Run all prior manual smoke cases with the installed/dev app, not mocks.

### Task 8 (M5): Release candidate gates — SMO-451, SMO-453, SMO-454, SMO-456, SMO-457, SMO-458

- [ ] Run mixed-DPI/multi-display capture conformance and record residual risk.
- [ ] Measure cold start, shortcut→overlay and capture→ready budgets; add regression thresholds.
- [ ] Keyboard-only and screen-reader audit for capture, QAH, History; fix release blockers.
- [ ] Build NSIS installer, sign, verify install/run/uninstall/upgrade on clean Windows VM; publish version/checksum.
- [ ] Implement signed auto-update/rollback and test update old→new with settings/history preserved.
- [ ] Complete go/no-go checklist with known limitations and rollback procedure; only then tag v0.1.0.

## Execution order

M1 Task 1 → Task 2 → Task 3 → M3 Task 4 → Task 5 → M4 Task 6 → integration Task 7 → release gates Task 8.
Do not start a later task while the previous milestone lacks its real-app smoke evidence.
