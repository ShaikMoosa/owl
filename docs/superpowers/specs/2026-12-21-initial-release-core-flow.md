# Owl v0.1 — Core Screenshot Flow

## Release objective

Ship the first **testable, local-only Windows x64 release**: a user can trigger a
screenshot, see it in Quick Access, copy it or save it, and find it again in
History. This is a deliberately narrow first release, not CleanShot parity.

## User path (release-blocking)

1. Launch Owl on Windows; it stays resident in the tray and the configured
   global shortcut reaches the app while unfocused.
2. Press the capture shortcut. Fullscreen capture of the display under the
   cursor and area selection both return the exact physical pixels selected.
3. The raw capture becomes immutable content-addressed data; an encoded PNG
   derivative is produced off the UI thread. Editing never changes raw bytes.
4. Quick Access appears on the correct work area with the real thumbnail,
   filename, dimensions and size.
5. Copy places a valid image on the Windows clipboard (alpha preserved). Save
   uses the naming template and atomic publication; errors are recoverable.
6. A History entry is committed exactly once and survives restart. Opening it
   restores the image; delete/pin behave predictably.
7. Cancel, failure, display change and missing optional audio/device paths
   never leave a half-written file, orphan overlay or stuck capture state.

## Deliberate v0.1 non-goals

Window picker, scrolling capture, timers, OCR, advanced annotation tools,
redaction, recording, Studio, video export, Cloud, drag-out and licensing are
not in the first release gate. They remain tracked in Hoopoe and must never be
advertised as working in the v0.1 UI. A later public 1.0 still follows the
project-wide P0/P1 delivery definition.

## Ticket map

| Milestone | Hoopoe tickets |
|---|---|
| M0 Baseline | SMO-336, SMO-345, SMO-353, SMO-348, SMO-364, SMO-370 (Done foundations) |
| M1 Real pixels | SMO-356 fullscreen capture, SMO-354 area overlay, SMO-349 window recipes |
| M2 Publication | SMO-362 codec pipeline, SMO-363 capture state machine integration, blob store |
| M3 Quick Access | SMO-340 surfaces, SMO-365 QAH UI, SMO-366 native Copy/Save, SMO-369 overlay positioning/lifecycle |
| M4 History | SMO-371 SQLite repositories, SMO-374 gallery, SMO-417 thumbnails/cache |
| M5 Release gates | SMO-451 mixed-DPI conformance, SMO-453 performance budgets, SMO-454 accessibility, SMO-456 signed installer, SMO-457 updater/rollback, SMO-458 go/no-go |

## Evidence and status rules

- A ticket is Done only after its complete acceptance path is demonstrated on
  Windows and the PR is merged with green CI.
- Every milestone has automated tests plus a manual smoke checklist result.
- Unknown or unavailable capability is shown as unavailable; no fake success.
- No ticket may be marked Done for a pure model when UI/native wiring is part
  of its acceptance.

## First vertical slice

`SMO-356` — real fullscreen capture on the cursor display. Deliver a Windows
GDI capture function returning `RawImage`, expose it through an async Tauri
command, and save/view the real pixels in the app. Area overlay and Quick
Access follow only after this command produces truthful pixels on the running
desktop.
