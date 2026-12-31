# Annotate editor, first slice (SMO-382, SMO-383)

**Design source:** Figma `MGdITAngeRUqqAdBOlNHG4`, page 03 Annotate (frames 16:1525, 16:3903,
16:4126, 16:4631, 16:4862, 16:5070). The user asked for the design to be followed closely.

## Design

- The editor is its own window, as in Figma: 1240 x 780, no native title bar, light theme.
  It opens from **Annotate** on a capture (Capture screen and History). The sidebar's Annotate
  page is unchanged.
- The whole Figma toolbar and bottom bar are drawn. Tools this slice does not build are
  disabled and say so.
- Working: select, box, filled box, ellipse, line, arrow; colour popover; width and opacity;
  move, resize, delete; undo and redo; zoom; copy; Save as (PNG); unsaved-changes prompt.
- Shapes are previewed as SVG in the capture's pixel space. Rust draws them into the image
  only on copy or save. The stored capture is never modified and nothing new is stored.
- Undo history lives in the editor window, not in `AnnotationDocument`. Moving it there
  belongs with saved `.owl` projects (ANN-11).

Approaches considered: redrawing in Rust on every pointer move (too slow to drag, nothing to
select), and drawing the export on an HTML canvas (SMO-383 asks for the Rust renderer).

## Not in this slice

Rounded and curved shapes, curved, tapered and double arrows, shadow, rotation, snapping,
z-order, duplicate, text and the other toolbar tools, layers, share, pin, cloud, drag-out,
keyboard drawing, formats other than PNG. Neither issue is Done after this.

## Tasks (each test-first)

1. `owl-core`: anti-aliased `rasterize_vector` for box, ellipse, line and arrow.
2. `src-tauri`: `copy_annotated`, `save_annotated`, `open_editor`; window capability.
3. `src/lib/annotate.ts`: draw, hit-test, move, resize, undo and redo, conversion to
   `VectorShape`.
4. `src/components/editor/`: the Figma window.
5. **Annotate** buttons on Capture and History.
6. Checks from `CONTRIBUTING.md`, the built app against Figma, pull request. No merge without
   an OpenCodeReview delegate review.
