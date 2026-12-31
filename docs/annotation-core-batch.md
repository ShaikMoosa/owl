# Annotation core batch

Bundles ANN-01 (`SMO-381`), ANN-05 (`SMO-385`) and crop/resize/quarter-turn math for ANN-06 (`SMO-386`).

## `owl-core::annotation`

Serializable ImageProject: immutable source asset id/canvas, stable layer IDs,
all requested layer kinds, transforms (position/size/rotation/opacity),
visibility/lock/properties, selection and revision. AnnotationDocument snapshot
undo/redo with same-layer move coalescing, content-based dirty tracking,
mark_saved, locked source protection, failed-command no-mutation and
render_plan filtering hidden layers. 100-layer test. Original source blob is
only referenced by id and never edited. UI/canvas gestures/rendering remain follow-up.

The Annotate editor window (`SMO-382`, `SMO-383`) draws boxes, ellipses, lines
and arrows with `image_compose::rasterize_vector`. It keeps its shapes and undo
history in the window; moving them into `AnnotationDocument` belongs with saved
projects (ANN-11).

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
