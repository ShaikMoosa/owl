# Six Issues Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: executing-plans. Test first, watch it fail, then implement.

**Goal:** Deliver testable slices of SMO-390, SMO-384, SMO-386, SMO-385, SMO-374 and SMO-357.

**Architecture:** The Annotate editor keeps shapes in capture pixels and sends them to Rust, which draws them in a fixed order onto a copy of the capture; the stored original is never changed. A document-level `frame` (crop, flip, turn, size) is applied last. History filtering is frontend-only; previous-area reuses `owl-core::previous_area`.

**Tech Stack:** React 19, TypeScript, Vitest, Rust (`owl-core`, Tauri 2). No new dependencies.

**Spec:** Hoopoe issues above and Figma pages 01, 03 and 06 (file `MGdITAngeRUqqAdBOlNHG4`).

## Global Constraints

- Original capture blobs are never modified.
- Controls that do nothing are disabled and say "not in this build yet".
- The renderer gets no filesystem or shell access.
- A change to a shape's wire form updates `contracts/annotate_shapes.golden.json`, pinned from both sides.
- At most 500 shapes per export.

## Decisions

- **Draw order (export and preview):** redactions, highlights, spotlight dim, then every other shape in layer order.
- **Redaction never reads the covered pixels.** Pixelate and blur are neutral grey noise computed from cell position only; solid is black. Opacity, shadow and turn do not apply.
- **Highlighter** multiplies its colour into what is under it (default `#FFD84D`), so dark text stays dark.
- **Text** is rasterised by the webview's canvas (so emoji and every script work) and sent as a PNG bitmap, which Rust composites. The preview shows the same bitmap.
- **Counter** numbers come from creation order, so deleting one renumbers the rest. Digits are stroke paths defined identically in TypeScript and Rust.
- **Pencil** points are smoothed (one Chaikin pass) and simplified (Ramer-Douglas-Peucker, 1 px) on release.
- **History search** matches what a record holds: date, time, size and format. Captures have no names.
- **Previous area** is remembered across restarts in a small JSON file holding the display id and rectangle only.

## Review Focus

1. A redaction beside or over another redaction: neither output may depend on covered pixels.
2. A crop or turn after drawing: shapes stay on the same picture content, and pointer input still lands where clicked.
3. Text with emoji, right-to-left script, a very long word, or nothing at all.
4. Previous area after the display was unplugged or made smaller.
5. History search or filter that hides the selected capture.

---

### Task 1: SMO-390 redaction

**Files:** `src/lib/annotate.ts`, `src/components/editor/{Stage,Toolbar,Popovers,AnnotateWindow,LayersPanel}.tsx`, `crates/owl-core/src/{vector_shapes,vector_raster}.rs`, `src-tauri/src/editor.rs`, tests beside each.

**Produces:** `ShapeKind` `"redact"` with `mode: "pixelate"|"blur"|"solid"`, `strength: 10..100`; wire kind `{ Redaction: { mode, strength } }`; `redactionCells(shape)` in TS and `redaction_cells` in Rust giving the same greys; `draw_annotations(canvas, shapes)` in Rust applying the draw order.

- [ ] Rust test: two images differing only inside the region export byte-identical for all three modes.
- [ ] Rust test: whole first and last pixels covered; opacity 10 and shadow change nothing.
- [ ] Rust test: a redaction is applied before an arrow drawn earlier in the list.
- [ ] Shared golden: both sides produce the same cell greys.
- [ ] Editor tests: draw with Pixelate tool, choose mode and strength, protected-region count shows.

### Task 2: SMO-384 pencil, highlighter, spotlight, counter, text

**Files:** as Task 1, plus `src/lib/strokes.ts`, `src/lib/textBitmap.ts`, `src/components/editor/TextEntry.tsx`.

**Consumes:** `draw_annotations`. **Produces:** kinds `"pencil"` (`points`), `"highlighter"`, `"spotlight"` (`dim: 20..90`), `"counter"`, `"text"` (`text`, `fontSize`, `align`, `font`); `smooth(points)`, `simplify(points, tolerance)`, `counterNumbers(shapes)`, `EditorHost.drawText(shape) -> TextBitmap | null`.

- [ ] Pure tests: smoothing and simplification are deterministic and keep both ends; numbering renumbers after delete.
- [ ] Rust tests: highlight keeps black black and tints white; dim darkens outside the union of spotlights only, once where they overlap; counter draws its digits; pencil follows its points; a bitmap composites with alpha at its place; oversize or damaged bitmaps are refused.
- [ ] Editor tests: each tool makes its shape; empty text leaves no shape; double-click edits text.

### Task 3: SMO-386 crop, resize, rotate, flip

**Files:** `src/lib/frame.ts`, `src/components/editor/{CropBar,FramePopover,Stage,AnnotateWindow}.tsx`, `src-tauri/src/editor.rs`.

**Produces:** `Frame = { crop?: Rect; flipH?: boolean; flipV?: boolean; angle: number; size?: Size }`; `toSource(dx, dy, frame, capture)`; `frameSize(frame, capture)`; commands take `frame: Option<Frame>`; `Timeline` holds `shapes` and `frame` so undo restores both.

- [ ] Pure tests: `toSource` inverts flips and turns; aspect presets; locked resize.
- [ ] Rust tests: crop is pixel-exact; 90° swaps sides; free turn has transparent corners; a too-large size is refused.
- [ ] Editor tests: crop applies and undo restores; drawing after a turn lands where clicked.

### Task 4: SMO-385 colour and style gaps

**Files:** `src/components/editor/{Popovers,Toolbar,AnnotateWindow}.tsx`.

- [ ] Editor tests: R, G, B fields apply and reject out-of-range input; recently used colours appear (at most 8); a saved colour can be removed with Delete; controls that a tool ignores are disabled.

### Task 5: SMO-374 history search and filters

**Files:** `src/lib/historyFilter.ts`, `src/components/HistoryView.tsx`, `src/App.tsx`.

**Produces:** `matchesSearch(entry, query): boolean`; `HistoryApi.onCaptured`.

- [ ] Tests: search by date, time and size; result count and Clear search; All/Screenshots/Videos/GIFs; a hidden selection closes details; a new capture appears while History is open; filters survive leaving the view.

### Task 6: SMO-357 capture previous area

**Files:** `src-tauri/src/{area,lib}.rs`, `src/components/{AreaOverlay,LiveCapture}.tsx`, `src/lib/bridge.ts`.

**Produces:** commands `capture_previous_area`, `area_notice`; action `capture.previous_area` enabled in the tray.

- [ ] Rust tests: a saved area round-trips; unplugged and shrunk displays give the overlay with a reason; the crop is relative to the display origin.
- [ ] Frontend tests: the overlay shows the notice; the action calls the command.

## Not in this slice

OCR verification of redactions, screenshot tests in CI, `.owl` project files, eyedropper outside the webview API, History restore/reveal/virtualisation, settings screens, and marking any issue Done.
