# Owl engineering handbook

Owl is an original desktop capture product inspired by the category defined by
CleanShot X. We build capability parity under our own brand, code, visual
language and assets. We do not ship CleanShot trademarks, artwork, copy or the
`cleanshot://` URL namespace.

## Start here

- [Architecture](architecture.md) — crate boundaries and request flow.
- [Threat model](security/threat-model.md) — protected assets and release-blocking controls.
- [ADR index](adr/README.md) — decisions that shape the implementation.
- [Contract workflow](contracts.md) — how Rust owns the command vocabulary.
- [Deep links](deep-links.md) — Owl URI grammar, policy and examples.
- [Diagnostics](diagnostics.md) — redacted logs, panic containment and bundles.
- [Contributing](../CONTRIBUTING.md) — setup, tests and review expectations.

## Product context

The working Hoopoe project is **OWL — Owl Desktop Capture OS**. The research
dossier and screen prototypes remain in the parent Owl workspace for product
reference; this repository is the implementation source of truth.
