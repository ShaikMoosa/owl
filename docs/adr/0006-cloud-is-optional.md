# ADR 0006 — Cloud is optional, explicit and never blocks local delivery

- **Status:** Accepted
- **Decision:** Owl Cloud is a separate service and explicit upload action.
  Local capture, save, copy, edit and export succeed offline. Uploads are
  queued with idempotency, retry and cancel; links use signed server-enforced
  access policies.
- **Consequences:** No silent telemetry/pixel upload. Deletion/retention and
  workspace isolation are server concerns, tested independently.
