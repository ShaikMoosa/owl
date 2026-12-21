# Quick Access controller design

`SMO-364` QAH-01: a pure, presentation-independent controller for Owl Quick Access.
- `QuickAccessCard { event_id, asset_id, kind: Image|Video|Gif, preview_hash, thumbnail_hash, filename }`.
- `QuickAccessState::{Closed, Ready, Uploading, Uploaded, Copied, Error{operation,message}}`.
- `show(card) -> ShowOutcome::{Opened(state), DuplicateIgnored}`: unique event id opens Ready; duplicate id ignored. New event replaces card and clears prior error/upload/copy state.
- `begin_upload`, `upload_succeeded`, `copy_succeeded`, `fail`, `retry`, `close` enforce legal transitions and leave state unchanged on errors.
- Controller derives Serialize/Deserialize; snapshots survive restart including dedupe history. Closed clears active card but remembers consumed event ids (bounded 256).
- Tests cover full transition table, duplicates after close, new asset clearing stale state, failure/retry, close/reopen, invalid transitions and snapshot roundtrip.
