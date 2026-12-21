# Owl — Desktop Capture OS

Owl is an original, local-first desktop capture workspace: fast screenshots,
intentional annotation, privacy-first redaction, Studio recording, and optional
Cloud review. This repository is the implementation source of truth; product
requirements and delivery tickets live in Hoopoe project **OWL**.

> **Current slice: native platform foundation.** The React shell and Owl design
> tokens are wired to a Rust action registry, tray menu, launch-at-login,
> single-instance activation, global shortcut registration and an `owl://v1`
> automation surface with confirmation policy. The Rust core now includes
> versioned settings backed by the OS credential vault, redacted rotating
> diagnostics with panic containment, a content-addressed blob store with
> integrity/GC/lineage and shortcut conflict planning. The capture foundation
> now exposes DPI-safe monitor geometry, live Windows monitor/top-level-window
> snapshots and a deterministic self-timer. Native screen-pixel capture,
> editors, recording, full UI wiring and Cloud remain planned in Hoopoe and are
> not claimed yet.

![Owl foundation preview](foundation-preview.png)

## Stack

- **Desktop:** Tauri v2 (Rust host, minimal capability allowlist)
- **Renderer:** React 19 + Vite 8 + strict TypeScript
- **Core contracts:** Rust workspace crate `owl-core`, independent of Tauri
- **Native integrations:** system tray/menu, single-instance, autostart and global shortcuts
- **Capture foundations:** `owl-core` geometry/timer + `owl-platform-windows` Win32 snapshots
- **Local core:** atomic settings store + BLAKE3 blob store with lineage and GC
- **Automation and support:** versioned `owl://` links, redacted local diagnostics and opt-in bundles
- **Design system:** Inter, Midnight/Cobalt/Paper tokens from Owl Design Studio,
  Tabler outline icon subset (MIT)
- **Tests:** Vitest + Testing Library (renderer), Cargo tests (Rust contract)

## Quick start

Requires Node 24, npm 11+, Rust stable with MSVC build tools on Windows.

```powershell
npm install
npm run dev             # renderer preview on http://127.0.0.1:1420
npm run test            # renderer tests
npm run build           # typecheck + production bundle
npm run tauri dev       # native desktop shell (needs WebView2 + Tauri toolchain)
```

## Foundation commands

```powershell
npm run typecheck
npm run lint
npm run check           # typecheck, lint, tests, production build
npm run contracts       # refresh Rust-owned action snapshot
cargo fmt --all -- --check
cargo test -p owl-core
cargo check -p owl-desktop
```

## Repository map

| Path | Purpose |
|---|---|
| `src/` | React foundation shell, accessible primitives, typed bridge |
| `src/styles/` | Owl tokens and shared layout/theme |
| `contracts/actions.golden.json` | Versioned action vocabulary snapshot exported from Rust |
| `crates/owl-core/` | Platform-neutral domain: action registry and validation |
| `crates/owl-platform-windows/` | Windows monitor/window enumeration snapshots |
| `src-tauri/` | Tauri app config, capabilities and IPC commands |
| `docs/` | Architecture, ADRs, threat model, native platform notes, contract workflow |
| `.github/workflows/ci.yml` | Frontend, core and Windows desktop checks |

## Documentation

- [Engineering handbook](docs/README.md)
- [Architecture](docs/architecture.md)
- [Threat model](docs/security/threat-model.md)
- [Native platform, settings, shortcuts and blob store](docs/native-platform.md)
- [Deep links](docs/deep-links.md)
- [Diagnostics](docs/diagnostics.md)
- [Capture geometry and self-timer](docs/capture-geometry.md)
- [Still-image codec and capture state machine](docs/capture-codec-state.md)
- [Previous-area recapture policy](docs/previous-area-recapture.md)
- [Quick Access controller](docs/quick-access-controller.md)
- [After-capture automation](docs/after-capture-automation.md)
- [Overlay positioning and behavior](docs/overlay-behavior.md)
- [Export naming and atomic save](docs/export-save-service.md)
- [Persistence batch: retention and journal recovery](docs/persistence-batch.md)
- [Pinned-window controller](docs/pinned-window-controller.md)
- [Annotation core batch](docs/annotation-core-batch.md)
- [In-progress batch](docs/in-progress-batch.md)
- [Export services batch](docs/export-services-batch.md)
- [Recording core batch](docs/recording-core-batch.md)
- [ADR decisions](docs/adr/README.md)
- [Contributing](CONTRIBUTING.md)

## Product principles

1. Raw captures are immutable; edits and redaction are reproducible derivatives.
2. Redacted exports never contain recoverable original pixels.
3. Local-first: Cloud is explicit and never blocks copy/save/edit.
4. Standard vs Studio capability is disclosed before recording.
5. One Rust-owned command vocabulary drives every surface.
6. The interface is keyboard-accessible, restrained and original Owl work.

License and commercial terms are a product decision tracked in Hoopoe `GTM-02`;
no third-party brand assets are included.
