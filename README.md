# Owl — Desktop Capture OS

Owl is an original, local-first desktop capture workspace: fast screenshots,
intentional annotation, privacy-first redaction, Studio recording, and optional
Cloud review. This repository is the implementation source of truth; product
requirements and delivery tickets live in Hoopoe project **OWL**.

> **Current slice: foundation preview.** The React shell, Owl design tokens,
> command dock preview and Rust action registry are wired and tested. Native
> screen capture, editors, recording, persistence and Cloud are planned in
> Hoopoe and are not claimed by this scaffold.

![Owl foundation preview](foundation-preview.png)

## Stack

- **Desktop:** Tauri v2 (Rust host, minimal capability allowlist)
- **Renderer:** React 19 + Vite 8 + strict TypeScript
- **Core contracts:** Rust workspace crate `owl-core`, independent of Tauri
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
| `src-tauri/` | Tauri app config, capabilities and IPC commands |
| `docs/` | Architecture, ADRs, threat model, contract workflow |
| `.github/workflows/ci.yml` | Frontend, core and Windows desktop checks |

## Documentation

- [Engineering handbook](docs/README.md)
- [Architecture](docs/architecture.md)
- [Threat model](docs/security/threat-model.md)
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
