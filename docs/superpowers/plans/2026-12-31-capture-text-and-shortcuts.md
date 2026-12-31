# Capture Text, area overlay and shortcut settings

Issues: SMO-354, SMO-357, SMO-376, SMO-377, SMO-383, SMO-422. Designs: Figma
`MGdITAngeRUqqAdBOlNHG4`, nodes 14:466, 14:279, 14:1378, 14:1515, 19:1989,
19:2257, 19:2526.

Each task is test-first and ends in its own commit.

## 1. Shortcut settings (SMO-422) and previous area (SMO-357)

- `Settings.shortcuts`: saved bindings laid over the defaults.
- Commands to read, set and reset them; the tray labels follow.
- A "Settings" view in the main window with the Shortcuts page: search, groups,
  record, clear (which disables), reset one or all, and warnings for a shortcut
  Owl already uses, Windows reserves, or another app holds.
- Only actions that work in this build are listed.
- Previous area remembers one rectangle per display.

## 2. Area overlay (SMO-354)

- Crosshair, size badge, magnifier with pixel position and colour while choosing.
- After the drag the selection stays: 8 handles, move, width and height fields,
  aspect lock (freeform, 1:1, 4:3, 16:9, 3:2). Enter or double-click captures,
  Esc cancels. Arrows move, Ctrl+arrows resize, Shift makes a step 10.
- The selection is held in image pixels, so it is exact at any scale.
- The All-In-One mode bar is not part of this.

## 3. OCR engine (SMO-376)

- `owl-core::ocr`: result types, the `TextRecognizer` trait, scaling to the
  engine's limit, box mapping, text assembly and link detection.
- `owl-platform-windows`: the trait over `Windows.Media.Ocr`. It gives no
  confidence score and reads only installed languages.
- Accuracy and time on fixtures are recorded in `docs/ocr-benchmark.md`.

## 4. Capture Text (SMO-377)

- The Text mode, tray item and Ctrl+Shift+T open the overlay; releasing the drag
  reads the area, copies the text and shows the result card over it.
- "Copy text" on a finished capture reads an already saved image.
- Nothing is written to disk or History.

## 5. Arrow and shape tools (SMO-383)

- Golden outputs for every shape and style from the Rust renderer.
- Close whatever the acceptance list still lacks.
