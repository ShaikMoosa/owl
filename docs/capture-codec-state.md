# Still-image codec and capture state machine

Implements Hoopoe `SMO-362` (CAP-10) and `SMO-363` (CAP-11) core logic.
Neither module acquires screen pixels; callers supply RGBA or capture results.

## Codec — `owl-core::codec`

- `RawImage::new(width, height, rgba)` validates non-zero dimensions, overflow
  and exact `width*height*4` buffer length.
- `encode_still(&RawImage, &EncodeOptions)` encodes with `image` 0.25.10:
  lossless PNG, JPEG with explicit quality (1–100, default 90), or lossless
  WebP. Same input/options produce byte-identical output.
- PNG/WebP preserve alpha. JPEG rejects any non-opaque pixel with
  `CodecError::TransparentJpeg` rather than dropping alpha silently.
- Output includes MIME, dimensions, declared `srgb: true`, BLAKE3 raw and
  derivative hashes, raw length and optional separately encoded thumbnail hash.
  Thumbnails preserve aspect ratio and never upscale.
- `max_pixels` bounds both encode and decode. `decode_still(bytes, format,
  max_pixels)` returns RGBA plus alpha detection; corrupt/wrong-format bytes
  return errors.
- ICC profile embedding beyond declared sRGB and sRGB→other color-space
  conversion are not implemented yet; callers should not treat these outputs
  as arbitrary-profile fidelity. Origins/blobs remain immutable separate bytes.

## Lifecycle — `owl-core::capture_state`

`CaptureStage`: `Idle → Selecting → Capturing → Processing → Ready →
Delivering → Archived`.

- `CaptureMachine::new(now_ms)` takes an injected monotonic clock. Transition
  methods take `now_ms` and record milliseconds per stage; `total_ms(now)` is
  elapsed from construction. `timing_snapshot(now)` includes live current-stage
  time while active, freezes at Archived, and guarantees stage sum == total.
- `begin_selection`, `confirm_selection`, `capture_succeeded`,
  `processing_succeeded`, `begin_delivery`, `finish_delivery` implement the
  forward path. `capture_failed`/`retry_capture` and
  `processing_failed`/`retry_processing` keep failures explicit; processing
  retry retains the original `RawCapture` and requires an asset referencing its
  raw hash.
- `cancel` is allowed only in Selecting/Capturing: returns Idle with no asset
  and emits overlay-close/focus-restore effects. Once raw is retained, cancel
  is rejected so work is not lost.
- `finish_delivery` transitions to Archived and returns one `DeliveryEffects`
  with exactly one `AssetPublished`, one `HistoryAppended`, plus overlay/focus
  signals. Repeating it fails, so archive effects cannot duplicate.
- Illegal transitions return `TransitionError` without mutating state.

No overlay window or real capture controller is wired yet; those consume this
machine in later CAP/PLT tickets. Codec/state tests run in `owl-core` without
wall-clock sleeps or network access.
