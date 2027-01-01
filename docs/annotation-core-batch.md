# Annotation core batch

Bundles ANN-01 (`SMO-381`), ANN-05 (`SMO-385`) and crop/resize/quarter-turn math for ANN-06 (`SMO-386`).

## `owl-core::scene`

The editor's scene (`SMO-381`): every shape with a stable id, in the capture's
own pixels, and how the picture is framed. `src/lib/annotate.ts` holds the same
model; `contracts/scene.golden.json` is read by both sides' tests, so neither can
drift. Undo, redo and selection live in the editor. Project files and autosave
store the scene, and a scene read from disk is checked before it is used. The
capture is only referred to, never edited.

The Annotate editor window (`SMO-382`, `SMO-383`) draws boxes, ellipses, lines
and arrows with `vector_raster::rasterize_vector`: rotated boxes and ellipses,
curved, tapered and double arrows, and drop shadows. The images in
`crates/owl-core/tests/golden` pin what each draws; `OWL_BLESS=1` records them
again after an intended change. Hidden shapes are not copied or exported.

Redaction, highlighter, spotlight, pencil, counter and text (`SMO-390`,
`SMO-384`) are drawn by `vector_raster::draw_annotations` in this order:
redactions, highlights, the spotlight dimming, then everything else in layer
order. A redaction never reads the pixels under it: pixelate and blur paint greys
chosen by position, and solid paints black (ADR 0004). Text is drawn by the
webview and sent to Rust as a PNG, so the preview and the export show the same
letters. Counters are numbered in the order they were made.

The recovery tests ADR 0004 asks for are in
`src-tauri/src/editor/recovery_tests.rs` and run in the Windows desktop job. They
export two pictures of made-up secrets through the editor's export function, in
every mode and framing. Windows' own OCR reads each PNG and JPEG export, after
its resize, turn and flips are undone, and must find no secret; without a
redaction the same steps must find them all. The two pictures, which differ only
under the redaction, must also export the same PNG, JPEG and WebP bytes. That
second check is the stronger one: OCR misses some weak mosaics that would still
depend on what they cover.

Save as writes PNG, JPEG or WebP, chosen in the dialog; Copy is always PNG.
Quality applies to JPEG only, because Owl's WebP is lossless. JPEG has no
transparency, so the clear corners of a free turn are saved white.

Cropping, flipping, turning and resizing (`SMO-386`) are kept apart from the
shapes, as a frame that `image_transform::apply_frame` applies to the drawn
image: crop, flip, turn clockwise, resize. Flipping therefore mirrors the text
and numbers too. Undo covers the frame as well as the shapes.

| Keys | What they do |
|---|---|
| `Enter` on the canvas | Draw with the current tool |
| Arrows, `Shift`+arrows | Move 1 or 10 px |
| `Ctrl`+arrows | Resize |
| `R`, `Shift+R` | Turn 15° |
| `Ctrl+]`, `Ctrl+[` (with `Shift`) | Forward, backward (to the front, to the back) |
| `Alt`+up/down in Layers | Move that layer |
| `Ctrl+D`, `Delete` | Duplicate, delete |
| `Alt` while dragging | No snapping |
| `Shift` while dragging | Lines at 45° steps; turning at 15° steps |

An open editor holds the capture's bytes in memory, so Copy and Save as still work
after the capture is deleted from History. The stored file is still removed.
Quit, or closing Owl's window, waits for open editors: one with unsaved shapes asks first.

## `owl-core::color_style`

RgbaColor parses/validates #RRGGBB and #RRGGBBAA, roundtrips lowercase hex.
AnnotationStyle validates opacity 0..100 and stroke width 1..100. ColorPalette
keeps MRU deduped recent colors (max 8) and saved palette with add/remove and
serde persistence. Eyedropper and controls remain UI follow-up.

## `owl-core::image_transform`

Pure crop validation (non-empty physical rect fully inside bounds), aspect/free
resize, clockwise quarter-turn dimension and point mapping. Flip/arbitrary-angle
and pixel resampling are not implemented here; this is planning math only.
