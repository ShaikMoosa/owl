# Still-image pipeline and capture state machine design

## Intent

Deliver `SMO-362` (CAP-10) and `SMO-363` (CAP-11): a deterministic Rust image
encoding/thumbnail pipeline and a pure, instrumented capture lifecycle that
keeps raw capture safe across processing failures. These consume the existing
geometry/self-timer/blob foundations; they do not capture pixels yet.

## Goals

- Encode in-memory RGBA sRGB pixels to lossless PNG, JPEG and lossless WebP with
  bounded dimensions, deterministic options, alpha preserved for PNG/WebP and a
  clear error for transparent JPEG input.
- Produce a bounded thumbnail derivative plus stable content hashes for raw and
  derivative bytes; never overwrite an original.
- Decode/verify bytes with format and pixel-dimension limits.
- Model IDLE→SELECTING→CAPTURING→PROCESSING→READY→DELIVERING→ARCHIVED with
  cancellable select/capture, explicit failures, processing retry from preserved
  raw capture, exactly-once asset/history effects and deterministic local
  latency spans.

## Approaches

1. Shell out to an external image tool — rejected: fragile packaging and color
   behavior.
2. Hand-write three codecs — rejected: unnecessary risk.
3. **`image` crate 0.25 encoder core with our own typed options/validation and
   deterministic wrapper (selected)** — pure Rust, supports PNG/JPEG/WebP and
   alpha, keeps policy and hashing in `owl-core`.

## Design

### Codec (`owl-core::codec`)

- `RawImage { width, height, rgba: Vec<u8> }` validates non-zero dimensions,
  exact `width*height*4` length and a maximum pixel budget.
- `OutputFormat::{Png,Jpeg,Webp}`, `EncodeOptions { format, jpeg_quality }`.
  JPEG quality is clamped to 1..=100; PNG and WebP are lossless. Transparent
  JPEG input returns `CodecError::TransparentJpeg`.
- `encode_still(&RawImage, &EncodeOptions) -> Result<EncodedStill, CodecError>`
  returns encoded bytes, mime, dimensions, raw/derivative BLAKE3 hashes,
  `srgb: true`, optional thumbnail bytes when `max_thumbnail_edge > 0`.
  Same input/options produce byte-identical output.
- `decode_still(bytes, max_pixels)` returns `DecodedImage`/dimensions and
  rejects oversized/invalid input gracefully.
- sRGB is the declared source color space. PNG/WebP decode preserves alpha;
  ICC/color profile embedding beyond sRGB is explicitly deferred (no silent
  claim of arbitrary profile fidelity).

### Lifecycle (`owl-core::capture_state`)

- `CaptureStage { Idle, Selecting, Capturing, Processing, Ready, Delivering, Archived }`.
- `RawCapture { raw_hash, width, height }` is retained on entry to Processing
  and survives processing failure/retry. `CaptureAsset { asset_id, raw_hash,
  output_hash, width, height, format }` is stored on Ready and immutable.
- `CaptureMachine` methods consume an injected `now_ms` monotonic timestamp:
  `begin_selection`, `confirm_selection`, `capture_succeeded`, `capture_failed`,
  `retry_capture`, `processing_succeeded`, `processing_failed`,
  `retry_processing`, `begin_delivery`, `finish_delivery`, `cancel`.
- Illegal transitions return `TransitionError`; errors never mutate state.
  Cancel is allowed in Selecting/Capturing and returns Idle with no asset;
  cancel in Processing/Ready is rejected (raw/processed work remains safe).
- `finish_delivery` returns one `DeliveryEffects` containing exactly one asset
  publication, one history append, overlay-close and focus-restore signals.
  Repeated finish is rejected, so effects are emitted once.
- `timings` records milliseconds per stage plus total from injected clock; no
  wall-clock or network/log content is involved.

## Tests

Pure Rust tests for valid/invalid raw sizes, PNG alpha/dimension roundtrip,
JPEG/WebP decode, deterministic bytes, hidden transparency rejection, thumbnail
aspect bound, invalid input, full happy path, cancel during selection/capture,
capture failure/retry, processing failure retaining raw and retry, exactly-once
delivery effects, illegal transitions and timing totals.
