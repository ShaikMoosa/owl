# ADR 0005 — Studio records signals and separate tracks

- **Status:** Accepted
- **Decision:** Studio Mode records pointer samples, click/key events, mic and
  system audio, camera, and source video with a shared monotonic clock. Cursor,
  zooms, keystrokes and camera are rendered from editable project state.
- **Consequences:** Standard recordings explicitly lack unavailable signals;
  the editor disables unsupported inspectors. Preview and export share one
  deterministic evaluator so what is reviewed is what is rendered.
