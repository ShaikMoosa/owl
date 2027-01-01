# Phase 2, v0.3.0: finished editor

> **For agentic workers:** use `executing-plans` task by task, test first.

**Goal:** SMO-381, 382, 383, 384, 385, 386, 391 and 450 meet their acceptance
lines, with autosave (SMO-373) wired up.
**Release when:** a project survives a crash and reopens, and no hidden pixel
can be recovered from any export.
**Spec:** the issues in Hoopoe and Figma `MGdITAngeRUqqAdBOlNHG4`, page 03.

## Where each issue stands (checked 2027-01-01 against code and the installed 0.2.0)

| Issue | Already met | Missing |
|---|---|---|
| SMO-381 scene graph | Undo and redo; the capture is never written to | No saved model (nothing to serialise losslessly); no 100-shape test of the editor; export is not compared across zoom levels. `owl-core/src/annotation.rs` is a second model that nothing uses |
| SMO-382 shell | Select, move, resize, rotate by mouse and keys; guides; order, duplicate, delete; focus rings and Escape | No screenshot tests; no empty or source-missing screen; six disabled controls ("no dead control"); drop, paste, JPEG and WebP opening untried in the built app |
| SMO-383 shapes | Golden images, creation by mouse and keys, Owl icons, matches Figma | Check sharpness at 150 % display scaling |
| SMO-384 marks | Pencil is deterministic; highlight multiplies; any script in text; counters renumber; spotlight | No counter reset (design: a "1, 2, 3" menu); no screenshot tests |
| SMO-385 colour | Picker, hex and RGB, palette, recents, width presets | Eyedropper never tried on the desktop; no test that picked colour equals exported pixel or that the palette survives a restart. Object style presets (wished for, not in acceptance) are not built |
| SMO-386 crop | Pixel-exact crop, undo, free turn, EXIF turn, tests for all | Design has corner-bracket handles and "px" on the size fields; at 100 % zoom the crop bar may cover a handle |
| SMO-391 projects | Exports hold only flattened pixels; closing with changes asks | Everything else: `.owl` save, open, schema version, missing-original recovery, recent projects, dirty mark |
| SMO-450 redaction suite | OCR finds nothing in PNG/JPEG across 11 framings; pictures differing only under a redaction export identical bytes; release runs these | Small corpus (one layout, one font); no edge, scale or metadata tests; no signed report; `.owl` and autosave files do not exist yet to test |
| SMO-373 autosave | Crash-safe journal in `owl-core` with torn-write tests | Nothing calls it; no recovery window (Figma 20:4437) |

## Design decisions

**`.owl` file** (JSON): `format: "owl-project"`, `schema: 1`, a keyed hash of the
original, its size, shapes, frame, zoom, and a flattened preview.

- It points at the capture in Owl's store, as frame 16:5196 shows, and never
  holds the original, so no pixel under a redaction can travel in it.
- The hash is keyed with a random key kept on this PC. A plain hash would let
  someone confirm a guessed short secret against the file.
- Deleting the capture from History still deletes it. The project then shows
  "original image is missing": **Locate image…** accepts only the identical
  picture, **Open preview only** shows the flattened preview.
- A newer `schema` is refused with a message; a damaged file is never rewritten.

**Autosave:** the editor sends its state 500 ms after a change to a journal in
Owl's data folder. Saving, reverting or closing cleanly removes it. A journal
found at start-up opens the recovery window: **Reopen** the ticked ones,
**Skip** keeps them for next time. "Send diagnostics…" waits for Phase 5.

**Not in the design, so my choice:** recent projects as a short list under the
empty-state card; a dot on **Save as…** when there are unsaved changes; the
empty editor opens from a tray item.

## Tasks, in order

### 1. One scene model (SMO-381)
- Create `crates/owl-core/src/scene.rs` (`Scene { shapes, frame }`, the Rust
  twin of `Shape` and `Frame`) and `contracts/scene.golden.json`, read by both
  Rust and `src/lib/annotate.test.ts`. Delete `annotation.rs`.
- Tests: `a_scene_round_trips_without_loss`, `a_hundred_shapes_export_quickly`,
  `the_export_request_is_the_same_at_every_zoom`.

### 2. Project files (SMO-391)
- Create `crates/owl-core/src/owl_project.rs`: `write_project(path, &Project)`
  (atomic), `read_project(path) -> Result<Project, ProjectError>` with size,
  shape-count and hash checks. Create `src-tauri/src/projects.rs`.
- Tests: round trip; newer schema; truncated file; a hash that is a path; an
  oversized preview; two pictures differing only under redaction give projects
  that differ only in the keyed hash.

### 3. Save, open, recover the original (SMO-391, 382)
- Modify `Dialogs.tsx` (enable "Owl project"), `AnnotateWindow.tsx` (move file
  actions into `useProject.ts`; Ctrl+S saves the open project).
- Open from: Open image, drop, the empty editor (16:5070), and double-click in
  Explorer (`bundle.fileAssociations` plus single-instance arguments).
- Create the source-missing screen (16:5196) and the recent list.
- Tests: reopened project exports the same bytes; Locate refuses another
  picture; revert keeps the file until confirmed.

### 4. Autosave and recovery (SMO-373)
- Create `src-tauri/src/autosave.rs` over `ProjectJournal`, and
  `src/components/RecoveryWindow.tsx`.
- Tests: kill after each journal step and recover the last acknowledged state;
  a corrupt journal is reported, not deleted; a clean close leaves nothing.
- Built-app check: force-end Owl mid-edit, restart, Reopen, compare exports.

### 5. Finish the tools (SMO-384, 385, 386)
- Counter menu "1, 2, 3": next counter starts at 1, or this one restarts.
- Corner-bracket crop handles, "px" fields, the covered handle.
- Tests: numbering after a restart and a delete; black text stays black under
  a highlight; picked colour equals the exported pixel.

### 6. Redaction suite and report (SMO-450)
- Add paired fixtures (a script draws them): several fonts, sizes 10 to 48 px,
  light and dark, turned text, tight boxes, 100 to 200 % scale.
- Tests: paired pictures export identical bytes in PNG, JPEG, WebP and the
  `.owl` preview; OCR finds no secret; exports carry no text or EXIF metadata;
  the journal holds no image data.
- Release writes a report and signs it with the update key (decision 3).

### 7. Prove it in the built app (all)
- Create `.github/scripts/smoke-editor.mjs`: screenshots of the toolbar,
  selection, marks and dialogs compared with committed images; drop, paste,
  JPEG and WebP opening; 150 % scaling; palette after restart.
- Try the eyedropper on this PC. Compare every changed screen with Figma.

### 8. Ship
- README, `docs/release-notes/v0.3.0.md`, version 0.3.0, OpenCodeReview
  delegate review, pull request, draft release. Merging, publishing and Hoopoe
  updates each wait for your OK.

## Review Focus

- A `.owl` from someone else: huge, truncated, or naming a path. It is refused
  with a message and nothing is written.
- The disk is full during autosave: editing continues and Owl says autosave
  stopped.
- Two editors or two projects on one capture: neither overwrites the other's
  recovery data.
- Windows shuts down with unsaved work: it is offered at next start.
- A redaction touching the picture's edge, or a pixel-wide one: still opaque
  in every framing.

## Decisions for the owner

1. **What a `.owl` holds.** Recommended: points at the capture (above). The
   other way, embedding the original, opens on any PC but carries everything
   under the redactions to whoever gets the file.
2. **Combine and Background.** SMO-387, 388 and 389 are marked Done, but the
   editor's buttons are disabled; those tools exist only in the old panel on
   the main window, and frames 16:2928, 3220 and 3530 are not built. The
   release plan missed this. Recommended: a release of their own after v0.3.0.
   Until then they stay disabled, as do Share, Pin, Upload and Drag Me, and
   SMO-382 stays open on "no dead control".
3. **Signed report.** Recommended: add a step to `release.yml` that attaches
   it to the draft. No approval or check rule changes. Otherwise that line
   stays open on SMO-450.

## Open Phase 1 issues: suggested milestones (none moved)

| Issue | Left to do | Suggested |
|---|---|---|
| SMO-376 OCR engine | Confidence, language detection, preprocessing | v0.6.0 History and preferences |
| SMO-377 Capture Text | Send to note, tray results | v0.6.0 |
| SMO-422 Shortcuts | Recording and Share groups | v1.1 Recording |
| SMO-448 Tests and CI | Recording fixtures, local built-app check | v1.0.0 Release |
| SMO-449 Security | Your sign-off, malformed-update test | v1.0.0 |
| SMO-456 Installer | SmartScreen plan, licence, start with Windows | v1.0.0 |
| SMO-457 Updates | Beta channel, staged rollout, rollback | v1.0.0 |

## Not here

Drag out (SMO-367) and Pin (Phase 4), Share and Upload (Cloud is parked),
diagnostics (Phase 5), Combine and Background (decision 2).
