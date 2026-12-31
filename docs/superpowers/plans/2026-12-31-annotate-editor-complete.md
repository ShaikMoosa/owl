# Annotate editor, the rest of SMO-382 and SMO-383

**Design source:** Figma `MGdITAngeRUqqAdBOlNHG4`, frames 16:1525 (selection), 16:4126 (style),
16:4357 (layers). Rotation handle and alignment guides have no frame; they use the accent line.

## Scope

| Item | How |
|---|---|
| Rotation | Handle above the selection; Shift snaps to 15°. `R` / `Shift+R`. Lines and arrows turn their ends. Rust draws rotated boxes and ellipses. |
| Snapping | Move, resize and draw snap to other shapes and the capture's edges and centre, with guides. `Alt` turns it off. |
| Layer order | Layers panel (drag the grip, `Alt+Up/Down`) and `Ctrl+[` `Ctrl+]` (`Shift`: to back or front). Eye hides a shape; hidden shapes are not exported. |
| Duplicate | `Ctrl+D`. |
| Keyboard | `Enter` draws with the current tool, arrows move (`Shift`: 10 px), `Ctrl+arrows` resize, `Escape` backs out one step. Reload keys are blocked so a drawing is not lost. |
| Arrow styles | Straight, curved (middle handle), tapered, double. |
| Shadow | "Draw shadow" in the style popover, previewed and exported. |
| Golden outputs | One PNG per shape and style in `crates/owl-core/tests/golden`. |

## Not here

Saved `.owl` projects, moving undo history into `AnnotationDocument`, the empty and
source-missing screens (SMO-391); text and freehand tools (SMO-384); blur (SMO-390); drag-out
(SMO-367); pin, share and upload. Their controls stay disabled and labelled.

## Tasks (each test-first)

1. `owl-core`: move the vector rasterizer to its own module; rotation, curved, tapered,
   double, shadow; golden images.
2. `annotate.ts`: shape fields, geometry, hit-testing, handles, the contract golden file.
3. Editor: rotation and arrow styles; snapping; order, duplicate, layers panel; keyboard.
4. Built-app smoke test, `CONTRIBUTING.md` checks, OpenCodeReview delegate review, pull
   request. No release; no merge without approval.
