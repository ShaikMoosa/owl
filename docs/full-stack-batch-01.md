# Large batch 01 — recording, media, history and annotation domain streams

This branch accumulates ten OWL ticket streams in one review/CI cycle.

- REC-07 `SMO-398`: privacy-filtered signals/time map.
- REC-08 `SMO-399`: Standard/GIF/Studio manifests and atomic finalize/reopen.
- EXP-05 `SMO-417`: derivative cache keying/invalidation/quota/orphan cleanup.
- EXP-06 `SMO-418`: deterministic QA budget metric validation.
- HIS-01 `SMO-374`: history search/filter/date grouping/pagination core.
- ANN-03 `SMO-383`: vector shape drag geometry, styles, resize/rotate/hit-test.
- ANN-07 `SMO-387`: background paint/style configuration and exact centered layout.
- ANN-08 `SMO-388`: brand/aspect presets with versioning, undo/redo and reset.
- ANN-09 `SMO-389`: bounded two/three-up collage grid and reorder policy.
- REC-05 `SMO-396`: 48kHz normalization, mute/peak/clipping, drift and aligned mixing.

All are pure Rust domain/service models covered by unit tests. Native capture/UI
orchestration remains the next integration step for this batch.
