# Capture Geometry and Timer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add tested physical/logical geometry and Windows monitor/window discovery plus a deterministic self-timer, exposing snapshots through Tauri.

**Architecture:** `owl-core::geometry` owns serializable pure geometry and DPI edge conversions; `owl-core::timer` owns an injected-clock countdown state machine; new `owl-platform-windows` wraps Win32 enumeration; `src-tauri` forwards snapshots.

**Tech Stack:** Rust 1.85+ (current toolchain), serde/serde_json/thiserror, windows 0.62 (Win32), Tauri v2 commands, Vitest/React unchanged.

**Spec:** `docs/superpowers/specs/2026-12-20-capture-geometry-timer-design.md`

## Global Constraints

- Windows-first, Rust-owned commands; renderer never receives shell/filesystem privileges.
- No capture pixels, OCR, annotation, overlay window implementation or fake screenshots.
- Integer DPI conversion must be edge-consistent for negative origins and mixed 100–200% scales.
- Timer is pure and deterministic: explicit `Duration` clock, no sleeps or wall-clock flakes.
- Every production behavior starts with a failing test; no skipped verification.
- Follow `AGENTS.md`/`CONTRIBUTING.md`: Context7 docs checked, fmt/clippy/tests/build, links to Hoopoe `SMO-353`/`SMO-358`.

## Review Focus

- Negative-origin left/top monitor edges and adjacent rectangles at 150%/200% must remain contiguous.
- Mixed-DPI layout lookup/off-screen clamp must never return negative width or throw away a window.
- Windows enumeration must filter invisible/minimized/own-process/cloaked windows and handle DWM bounds failure by falling back to `GetWindowRect`.
- Timer must fire exactly once when advanced beyond zero, and paused/cancelled timers must never fire.
- Invalid saved timer/config values must be rejected, not coerced silently.

---

### Task 1: Pure geometry model

**Files:** create `crates/owl-core/src/geometry.rs`; modify `crates/owl-core/src/lib.rs`.

**Interfaces:** `RectI { x:i32,y:i32,width:i32,height:i32 }` with `right/bottom/is_empty/intersection/contains/union/intersects`; `Dpi { x:u32,y:u32 }` with `scale_x/y`, `MonitorGeometry { id:String,device_name:String,bounds:RectI,work_area:RectI,dpi:Dpi,refresh_hz:Option<u32>,primary:bool }`, `MonitorLayout { monitors:Vec<MonitorGeometry> }` with `virtual_bounds`, `primary`, `monitor_at(PointI)`, `clamp_to_work_area(RectI) -> RectI`. Edge scaling uses integer `round_half_away(n/d)` separately on each edge.

- [ ] **Step 1: Write failing tests** in `geometry.rs` `#[cfg(test)]`: `negative_origin_mixed_dpi_roundtrips_contiguously` (left `-1920..0` at 150%, right `0..2560` at 200%; adjacent logical edges map equal), `dpi_rounding_uses_edges_not_origin_plus_size`, `layout_finds_monitor_and_virtual_bounds`, `clamp_recovers_offscreen_window`, `intersection_union_and_contains`.
- [ ] **Step 2: Run** `cargo test -p owl-core geometry`; expect missing module/types fail.
- [ ] **Step 3: Implement** the signatures and minimal integer math; derive `Debug,Clone,PartialEq,Eq,Serialize,Deserialize` with camelCase fields.
- [ ] **Step 4: Run** `cargo test -p owl-core geometry`; expect all geometry tests PASS.
- [ ] **Step 5: Commit** `git add crates/owl-core/src/geometry.rs crates/owl-core/src/lib.rs && git commit -m "feat: add DPI-safe monitor geometry model"`.

### Task 2: Deterministic self-timer

**Files:** create `crates/owl-core/src/timer.rs`; modify `crates/owl-core/src/lib.rs`.

**Interfaces:** `TimerState { Running,Paused,Cancelled,Fired }`; `TimerError` with invalid delay/max; `SelfTimer::start(delay_seconds:i64)->Result<Self,TimerError>`, `advance(Duration)->bool`, `pause()->bool`, `resume()->bool`, `cancel()->bool`, `remaining_ms()->u64`, `state()->TimerState`, `from_settings(&Settings)->Result<Self,TimerError>`.

- [ ] **Step 1: Write failing tests** `rejects_non_positive_and_excessive_delay`, `fires_exactly_once_after_full_delay`, `advance_beyond_deadline_overshoot_is_clamped`, `pause_keeps_remaining_and_resume_continues`, `cancel_is_terminal`, `uses_saved_settings_delay`.
- [ ] **Step 2: Run** `cargo test -p owl-core timer`; expect missing module/types fail.
- [ ] **Step 3: Implement** pure state transitions, delay bound `1..=3600`, `remaining_ms` checked subtraction, `from_settings` uses `settings.screenshots.self_timer_seconds`.
- [ ] **Step 4: Run** `cargo test -p owl-core timer`; expect PASS.
- [ ] **Step 5: Commit** `git add crates/owl-core/src/timer.rs crates/owl-core/src/lib.rs && git commit -m "feat: add deterministic capture self-timer"`.

### Task 3: Windows monitor and window enumeration

**Files:** create `crates/owl-platform-windows/Cargo.toml`, `src/lib.rs`, `src/monitors.rs`, `src/windows.rs`; modify root `Cargo.toml` members, `src-tauri/Cargo.toml` (target cfg windows dependency), `src-tauri/src/lib.rs`.

**Interfaces:** `PlatformError`; `list_monitors()->Result<Vec<MonitorGeometry>,PlatformError>`; `list_windows()->Result<Vec<WindowGeometry>,PlatformError>`; `WindowGeometry { hwnd:isize,title:String,class_name:String,owner_hwnd:Option<isize>,bounds:RectI,z_order:u32,visible:bool,minimized:bool,process_id:u32,icon_handle:Option<isize> }`; `is_capturable_window(fixture) -> bool` pure filter; Tauri commands `list_monitors`, `list_windows` returning snapshots.

- [ ] **Step 1: Write failing pure filter tests** `filters_invisible_minimized_self_and_cloaked`, `keeps_visible_occluded_windows_in_z_order`; Windows-only smoke test `enumerates_at_least_one_monitor` and `window_rectangles_are_nonempty`.
- [ ] **Step 2: Run** `cargo test -p owl-platform-windows`; expect crate not found / missing functions.
- [ ] **Step 3: Implement** `#[cfg(windows)]` Win32 calls per design, `#[cfg(not(windows))]` typed unsupported errors; use DWM extended bounds fallback; filter with current pid; monitor IDs from device name; refresh via `EnumDisplaySettingsW`; register workspace crate and Tauri commands.
- [ ] **Step 4: Run** `cargo test -p owl-platform-windows` (Windows smoke) and `cargo check -p owl-desktop` (temporary muda workaround only, lockfile restored); expect PASS / compile.
- [ ] **Step 5: Commit** `git add Cargo.toml Cargo.lock crates/owl-platform-windows src-tauri && git commit -m "feat: enumerate Windows monitors and top-level windows"`.

### Task 4: Docs and full verification

**Files:** modify `README.md`, `docs/architecture.md`; create `docs/capture-geometry.md`; plan checkboxes.

- [ ] Document geometry rules, platform snapshot fields, timer semantics and Tauri commands.
- [ ] Run `cargo fmt --all -- --check`, `cargo clippy -p owl-core --all-targets -- -D warnings`, `cargo test -p owl-core --all-targets`, `cargo test -p owl-platform-windows`, `npm run check`.
- [ ] Run Open Code Review delegation preview on committed diff; inspect changed files and report manual smoke caveats.
- [ ] Push branch and open PR against `main` with issue keys, evidence and limitations; update Hoopoe `SMO-353`/`SMO-358` to In Review and `SMO-349` partial only if placement helper is actually added.
