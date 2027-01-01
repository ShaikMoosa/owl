# Testing Owl (SMO-448)

## Run each layer

| Layer | Command |
|---|---|
| Screens (with coverage) | `npm run test:coverage` |
| Core logic | `cargo test -p owl-core` |
| Windows adapters | `cargo test -p owl-platform-windows` |
| Desktop commands, redaction recovery | `cargo test -p owl-desktop` |
| Built app | CI only: it takes captures and presses shortcuts |
| Installer and updates | CI only: it installs and removes Owl |

## Critical paths

| Path | Tests |
|---|---|
| Capture and selection | `AreaOverlay.test.tsx`, `area.rs`, built-app check |
| Redaction leaves nothing behind | `src-tauri/src/editor/recovery_tests.rs` |
| Export, copy and save | `editor.rs`, `delivery.rs`, built-app check |
| Text recognition | `owl-platform-windows/tests/ocr.rs`, `text.rs` |
| Shortcuts | `shortcuts.rs`, `shortcut_settings.rs`, built-app check |
| Install and update | Installer job |

## Rules

- No test depends on the internet. The updater is tested against a server on the
  runner; the built-app check's copy of Owl asks GitHub for updates when it
  starts, as any copy does, and ignores the answer.
- Pictures used by tests are drawn for the purpose, with no real screen content.
- A flaky test is a bug: fix or remove it the same day. Do not retry it until it
  passes.
- A release runs every CI job first (`release.yml`).
