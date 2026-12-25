# Native platform, settings, shortcuts and blob storage

This document tracks the second foundation slice (Hoopoe `SMO-346`, `SMO-348`,
`SMO-350`, `SMO-372`).

## Tray, single instance and autostart — PLT-02

- `src-tauri/src/lib.rs` builds a tray menu from the Rust-owned action registry.
  Capture, recording and preferences labels come directly from `owl-core`; the
  default accelerator is displayed beside each label.
- Menu/tray events are routed through `handle_menu` to the same action ids as
  IPC. `tray.show` focuses/restores the main window; `tray.hide` hides it;
  `app.quit` exits; registry actions emit `owl://action` for the renderer.
- `tauri-plugin-single-instance` is registered first. A second launch focuses
  and shows the existing main window.
- `tauri-plugin-autostart` is registered with `--hidden`; setup hides the main
  window when that flag is present. `set_autostart_enabled` is the toggle
  command for Settings. `skipTaskbar` keeps the capture agent unobtrusive.

Manual acceptance: open the tray icon, choose a capture action (emits an action
event), launch a second instance (focuses the first), toggle autostart from the
command bridge, then quit from the tray. Native capture execution is a later
engine ticket.

## Global shortcuts — PLT-04

- `owl-core/src/shortcuts.rs` parses/normalizes accelerators, derives default
  bindings from `ACTIONS`, rejects duplicates before touching the OS, and
  provides an all-or-nothing `ShortcutManager` with rollback/suspend.
- The Tauri adapter registers the canonical defaults through
  `tauri-plugin-global-shortcut`, maps Pressed events back to action ids, and
  exposes `shortcut_defaults`, `active_shortcuts`, `shortcut_conflicts`, and
  `apply_shortcuts`.
- Defaults follow the Figma design. System-wide: All-In-One `Ctrl+Shift+1`,
  window `Ctrl+Shift+2`, fullscreen `Ctrl+Shift+3`, area `Ctrl+Shift+4`, record
  `Ctrl+Shift+5`, capture text `Ctrl+Shift+T`. Only actions that work in this
  build are claimed (currently area and fullscreen). Previous area, scrolling,
  timer, GIF, Studio and History have no default.
- Overlay and preferences accelerators (`Ctrl+C`, `Ctrl+S`, `Ctrl+E`, `Ctrl+P`,
  `Ctrl+U`, `Ctrl+Shift+H`, `Ctrl+,`) are not registered system-wide. No window
  handles them yet.
- At startup each claimed default that the OS accepts is registered; refused
  ones are logged and listed by `shortcut_conflicts` (action id, accelerator,
  reason).
- `apply_shortcuts` stays all-or-nothing: a refusal returns a human-readable
  error and restores the previous set and conflict list.
- Rendering/shortcut recording UI is tracked by PRF-03; the backend contract is
  ready for it.

Tests cover normalization, duplicates, disabled actions, rebind/reset/suspend,
partial startup registration and backend conflict rollback.

## Settings — PLT-06

- `owl-core/src/settings.rs` defines typed v1 sections for general, screenshots,
  Quick Access, history and advanced/OCR preferences. Validation rejects
  unusable timers, retention and directories.
- JSON v0 migration is implemented; future schema versions fail loudly. Save is
  atomic (temp + sync + rename). `load_or_recover` returns defaults plus a
  diagnostic for corrupt files, so a bad settings file cannot brick the app.
- `CredentialStore` is the boundary for secrets; settings/export never carry
  tokens. `KeyringCredentialStore` is backed by the OS vault (Windows Credential
  Manager on Windows, Keychain on macOS, Secret Service on Linux). A Windows
  vault round-trip was run locally with a temporary entry and cleaned up.
- `import_json`, `export_json` and `reset` are atomic and ignore credential
  material by construction. Tauri commands `load_settings`, `save_settings`,
  `import_settings`, `export_settings` and `reset_settings` emit
  `owl://settings-changed` after writes. Settings currently persist under the
  app config directory as `settings.json`.
- The Settings window controls/visual import-export section and typed TS bridge
  remain UI follow-up; backend behavior is covered by core tests.

## Content-addressed blobs — DAT-02

- `owl-core/src/blob_store.rs` streams bytes into a temp file while hashing
  BLAKE3, enforces a size ceiling, syncs and atomically publishes by digest.
  Interrupted or oversized streams clean up and never publish a blob.
- Reads verify the digest. `verify_all` reports corrupt blobs.
  `record_lineage`/`lineage` store derivative parent/operation metadata.
- `garbage_collect(referenced, grace, now)` protects referenced and recent
  blobs, removes only expired unreferenced blobs and reports reclaimed bytes.
- `backup_to` copies verified blobs + lineage; `restore_from` verifies the
  source backup before returning a usable store.
- SQLite repository wiring and project/pin reference collection remain in
  DAT-01/DAT-03.

Tests cover dedupe/roundtrip, corruption, path traversal hash rejection, size
limits, interrupted streams, GC protection/grace, lineage, backup and restore.
