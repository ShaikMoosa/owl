# Quick Access controller (QAH-01)

`owl-core::quick_access` is the presentation-independent `SMO-364` controller.
UI rendering is QAH-02 and is not claimed here.

- `QuickAccessCard` carries event id, asset id, image/video/GIF kind, preview
  hash, thumbnail hash and filename. It contains references, never pixels.
- `show(card)` opens exactly once per unique event id, emits `Opened` or
  `DuplicateIgnored`, replaces any prior card and clears stale upload/copy/error
  state to `Ready`. The last 256 event ids are kept, including across close and
  serialized snapshots.
- States: `Closed`, `Ready`, `Uploading`, `Uploaded`, `Copied`,
  `Error { operation, message }`.
- `begin_upload` is valid from Ready; `upload_succeeded` completes Uploading;
  `copy_succeeded` is valid from Ready/Uploaded/Copied; `fail` records a
  recoverable error on any open card; `retry` returns Error→Ready keeping the
  card; `close` clears the active card and dedupe history remains.
- Illegal transitions return `QuickAccessError` without mutation.
- `QuickAccessController` is serde-serializable for restart snapshots; a
  restored Ready/Copied card and event dedupe history continue to work.

Tests cover the transition table, duplicate events after close/restart, new
asset clearing stale state, recoverable failures/retry, illegal transitions and
snapshot roundtrip. Native overlay windows/history/pinned integration and React
presentation remain later QAH tickets.
