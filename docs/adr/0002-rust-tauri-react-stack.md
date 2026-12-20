# ADR 0002 — Rust + Tauri v2 with React/Vite/TypeScript

- **Status:** Accepted for foundation
- **Context:** We need native Windows capture, audio and encoder access with a
  rich, testable desktop UI.
- **Decision:** Tauri v2 is the shell; Rust owns platform services and the
  domain. React + Vite + TypeScript renders UI. `owl-core` stays independent of
  Tauri. Cilo public shadcn Base UI blocks may be used after adaptation.
- **Consequences:** Renderer gets only an allowlisted IPC surface. Platform
  adapters live behind explicit Rust traits. Native engines ship incrementally
  and are never faked in the UI.
