# Architecture

Owl is a Windows-first Tauri v2 desktop application with a Rust domain core and
a React/Vite/TypeScript renderer. The Rust core stays independent of Tauri so
it can be tested natively and reused for a later macOS port.

```text
React renderer ── typed IPC invoke ── Tauri adapter (src-tauri)
                                          │
                      ┌───────────────────┴───────────────────┐
                      ▼                                       ▼
          owl-platform-windows (Win32)                 owl-core (Rust)
          monitor/window snapshots              contracts · geometry · timer · storage

Later engines live behind traits:
  capture · input telemetry · audio · OCR · encoding · storage
```

## Boundaries

| Area | Owner | Responsibility |
|---|---|---|
| Renderer | `src/` | Accessible UI, local view state, calls typed bridge functions |
| Native adapter | `src-tauri/` | Tauri configuration, capability allowlist, IPC commands |
| Windows platform | `crates/owl-platform-windows/` | Win32 monitor/window snapshots and filtering |
| Domain | `crates/owl-core/` | Platform-neutral contracts, validation, domain state machines |
| Generated contract | `contracts/` | Reproducible renderer-friendly snapshot of Rust-owned vocabulary |
| Product docs | `docs/` | Decisions, threat model and process |

## Rules

1. The renderer is not trusted. Validate action ids and parameters in Rust.
2. Raw captures are immutable. Edits and redaction compile to derivative files.
3. No captured pixels, OCR text, audio or secrets leave the machine implicitly.
4. Capture/encoder work runs off the renderer/UI thread.
5. Tauri capabilities stay minimal; shell/filesystem access is never exposed
   to the frontend by default.
6. One registry drives menus, shortcuts, IPC and `owl://` automation.

## Current slice

The first foundation PR provides the runnable shell, Owl tokens and accessible
primitives, a Rust-owned action registry with snapshot tests, the Tauri
boundary, docs and CI.

The native-platform follow-up adds a tray/menu-bar agent, single-instance
activation, launch-at-login setting, global shortcut registration with rollback
on conflict, a versioned settings service with corrupt-file recovery, and an
immutable BLAKE3 blob store with atomic writes, integrity checks, lineage,
backup and GC. Capture engines, full project repositories, recording and
Cloud are intentionally not claimed yet; their Hoopoe tickets remain open.

The automation/support follow-up adds `owl://v1` parsing/encoding with policy
confirmation, Tauri cold/warm deep-link delivery, OS-vault credentials with
settings import/export/reset commands, and redacted rotating diagnostics with
panic containment and opt-in export bundles.

The capture-foundation follow-up adds integer DPI geometry, off-screen window
recovery, Windows monitor/top-level-window enumeration and a deterministic
self-timer. It does not capture pixels yet; capture modes will consume these
snapshots in later Hoopoe tickets.
