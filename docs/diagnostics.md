# Crash-safe diagnostics

`owl-core/src/diagnostics.rs` is a local, content-free diagnostics layer.

## Logging and redaction

- `DiagnosticLog::append` writes structured JSONL entries with sequence,
  timestamp, level, event, message and text fields.
- Files rotate by size (`owl.log`, `owl.1.log`, … up to the configured file
  count); every append is synced to disk.
- Text is redacted before persistence: bearer/access/refresh tokens,
  password/secret/API-key assignments, known token prefixes, Windows user
  profile paths and Unix home paths. Sensitive field keys are replaced
  wholesale. Unknown providers should never be passed as values; the redactor
  is defense in depth, not permission to log secrets.
- The API accepts no pixels, audio, file blobs or screenshots by design.

## Panic containment and retry

`guard_operation(&mut session, "encode", Some(&log), || { ... })` runs a
capture/encoder unit inside `catch_unwind`. A panic:

1. is caught at the operation boundary, keeping the tray/overlay process alive;
2. marks the session `failed` and stores a redacted error;
3. appends a `capture.operation_panicked` log entry;
4. returns `CapturedFailure`.

`session.retry()` clears the failure, then the operation can be attempted again
and transition to `completed`.

## Opt-in bundle

`DiagnosticsBundle::capture(log, facts, counters)` builds a local preview with
format version, app version, OS/arch, caller-supplied capability facts (for
example display count, codec availability, permission state), up to 200 recent
entries and reliability counters. `preview_json()` is for the UI preview and
`export_to(path)` writes only after an explicit user action. This module has no
network code and never uploads automatically.

`ReliabilityCounters::crash_free_rate()` returns
`(sessions_started - sessions_failed) / sessions_started`, or `None` before any
session exists, so the metric is explicit and testable.
