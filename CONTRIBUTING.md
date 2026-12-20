# Contributing to Owl

## Prerequisites

- Node.js 24 and npm 11+
- Rust 1.85+ (current toolchain is 1.100) with MSVC build tools on Windows
- Tauri CLI is installed through the local npm dev dependency

## Setup

```powershell
npm install
npm run dev          # browser preview at http://127.0.0.1:1420
npm run tauri dev    # native desktop window (requires Tauri system prerequisites)
```

## Checks before a PR

```powershell
npm run typecheck
npm run lint
npm run test
npm run build
cargo fmt --all -- --check
cargo test -p owl-core
cargo check -p owl-desktop
```

`npm run contracts` refreshes `contracts/actions.golden.json` after a deliberate
change to the Rust action registry. Commit the snapshot with the code change.

## Working agreements

- Keep changes scoped to linked Hoopoe issues (project `OWL`); include the keys
  in the PR. Never mark a broad epic done from a partial slice.
- Native features must be real or visibly labelled preview/not-wired-yet.
- Never commit API keys, tokens, captured pixels or user data.
- Keep the renderer free of direct shell/filesystem access.
- Deterministic checks are mandatory. AI review from Open Code Review is
  advisory until the rollout criteria in E17 are met.
- Update docs/ADRs when a product or security decision changes.
