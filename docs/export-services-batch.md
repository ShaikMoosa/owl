# Export services batch

## `owl-core::export_settings` — EXP-02 (`SMO-414`)

Serializable `VideoExportSettings` defaults (1080p/30fps/quality80/audio/H264 MP4),
frame-rate 1..120 and quality 1..100 validation, Source/1080p/4K dimensions,
warnings for upscaling and >4K source, deterministic planning bitrate estimate
that increases with quality/fps/duration. UI dialog/encoder file matching remain follow-up.

## `owl-core::export_jobs` — EXP-04 (`SMO-416`)

Pure queue state machine: submit (one active job per asset), start next FIFO,
monotonic progress/phase, cancel queued or running with encoder acknowledgement,
complete/fail/retry, pause/resume, crash reconciliation requeues unfinished
jobs, and notifications for completed/failed/cancelled. Fake encoder tests.
Actual encoder threads, temp cleanup, OS notifications and UI remain follow-up.
