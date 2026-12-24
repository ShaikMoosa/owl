# Persistence batch: retention and project journal

## HIS-02 retention (`SMO-375`) — `owl-core::history_retention`

- `RetentionPolicy { retention_days, grace_days }`, default 30+7 days.
- `plan_purge(assets, policy, now_ms)` treats age exactly at retention+grace as
  retained; only strictly older local unpinned/unreferenced assets expire.
- Pinned, project-referenced and external assets are always protected and
  counted separately; future timestamps stay retained; fake-clock tests span a
  leap day.
- `delete_decision` / `eligible_ids_for_delete` never auto-delete protected
  assets or original external files. Scheduled OS purge job and UI preview/
  confirmation remain follow-up.

## DAT-03 project journal (`SMO-373`) — `owl-core::project_journal`

- `ProjectJournal::start_session` writes initial snapshot revision 0 and a
  dirty marker when needed; existing state is recovered instead of overwritten.
- `append(state)` writes newline-terminated JSON record with revision, state and
  BLAKE3 checksum, syncs data, returns next revision. Only Ok is acknowledged.
- `recover()` verifies snapshot checksum and contiguous journal revisions,
  ignores an incomplete/corrupt tail, reports state/revision, unclean marker
  and discarded tail.
- `checkpoint(state)` atomically writes fsynced temp snapshot via rename then
  truncates journal; `mark_clean()` removes dirty marker on clean close.
- Test truncates the journal at every byte offset and proves recovery always
  yields a valid prior acknowledged state without corruption.
- Editor integration/autosave debounce and restore prompt UI remain follow-up.

## History index (SMO-371, SMO-374)

`owl_core::history_store` keeps `history.db` (SQLite, WAL, `user_version` 1) in
the app data directory with three tables: `assets`, `derivatives`,
`history_entries`. Pixels stay in the blob store; thumbnails live in the
derivative cache. Deleting an entry removes blobs no other entry refers to.
A damaged database is reported in the History screen and, on request, renamed
to `history.damaged-<time>.db` before a new one is created. Captures made before
this index existed are not listed. The other entities in SMO-371 (projects,
presets, uploads, pinned windows, preferences) have no tables yet.
