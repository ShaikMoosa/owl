# ADR 0003 — Local-first immutable artifacts and typed contracts

- **Status:** Accepted
- **Decision:** Captures are immutable content-addressed assets. Edits are
  project documents whose exports create derivative artifacts with lineage.
  SQLite holds metadata; blobs hold pixels/audio. Rust owns the command
  vocabulary and renderer bindings derive from a checked-in snapshot.
- **Consequences:** Offline capture/history/annotation/recording must work
  without an account. Persistence needs migrations, checksums and crash-safe
  writes before feature teams depend on it.
