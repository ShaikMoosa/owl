# Export naming and atomic save (QAH-03 core)

`owl-core::export_save` covers `SMO-366`'s local save/naming core:

- Templates `{name}`, `{ext}`, `{date}`, `{time}`, `{counter}`; unknown/unclosed
  placeholders and invalid extensions fail. Path separators/control characters
  in user text are sanitized; extensions normalize lowercase.
- `OverwritePolicy::{Error,Replace,Unique}`: Error preserves existing bytes,
  Replace atomically updates, Unique requires `{counter}` and writes
  `name.png`, `name 1.png`, `name 2.png` without touching prior files.
- `ExportService::save` writes a same-directory temporary file, fsyncs it, then
  renames into place; failures clean temp files.
- Tests cover deterministic/Unicode names, traversal/sanitization, bad template,
  explicit overwrite preservation, unique counters and temp cleanup.

Native clipboard formats (PNG/DIB/file-drop), export naming settings UI and
platform watchers remain follow-up for `SMO-366`; this is the save foundation.
