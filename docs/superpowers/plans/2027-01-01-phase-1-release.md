# Phase 1, v0.2.0: release what is built

Milestone "v0.2.0 · Release what is already built": SMO-376, 377, 390, 422,
448, 449, 456, 457. Each part is written test first.

## 1. Updates (SMO-457)

- `tauri-plugin-updater`, driven from Rust, so no updater permission reaches the
  webview. One stable channel: `latest.json` on the latest GitHub release.
- `updates.rs`: check, install, and the "check when Owl starts" setting. Install
  is refused while an Annotate window is open, because installing ends Owl.
- Settings gets an **Updates** section (no Figma screen exists). The sidebar
  offers the update when the quiet start-up check finds one. Offline is silent.
- The public key ships empty until the owner makes a key pair. Such a build
  says it cannot update itself, and the release workflow refuses to run.
- Not in this phase: a beta channel and staged rollout.

## 2. Packaging and release (SMO-456)

- NSIS, per user, version 0.2.0, unsigned (decided 2027-01-01).
- `release.yml`, on a `v*` tag: all CI checks, then the installer, its
  signature, checksum and `latest.json` as a **draft** release.
- `installer.yml`, on Windows CI with a throwaway key: install, update from the
  build to the next version, refuse a tampered manifest, keep settings,
  uninstall.

## 3. Security (SMO-449)

- App commands declared in `build.rs`; each window is granted only what it calls.
- Tighter CSP, a dependency audit job, `docs/security/checklist.md`.

## 4. CI gates (SMO-448, 390)

- Coverage reports, `docs/testing.md`, and the redaction tests run before any
  release. Branch protection is a repository setting: the owner decides.

## 5. Untried paths (SMO-376, 377, 422)

- Built-app check: Ctrl+Shift+T, Text from the bar, switching a shortcut off,
  resetting one, a conflicting one.
- A Japanese OCR fixture, read on CI.
