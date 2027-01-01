# Mode bar, Copy text in the editor, text settings (SMO-354, SMO-377)

Each part is written test first.

## 1. Copy text in the editor

An opened, dropped or pasted image goes straight to the editor, so **Copy text**
sits there, beside **Copy**. It reads the picture as the editor would export it,
so words under a blur, pixelation or box cannot be read back.

- `editor.rs`: `read_annotated_text(output_hash, shapes, frame)`, sharing the
  render with `copy_annotated` and the reading with `text.rs`.
- `AnnotateWindow`: button, `TextCard` over the canvas. With the card open,
  Ctrl+C copies the text, not the image. A change to the picture closes it.
- Not in the design: Figma has no screen for reading an opened image.

## 2. Text recognition settings (design: Settings · Advanced, node 19:4732)

Language, Keep line breaks, Detect links.

- `text.rs`: `text_settings` and `set_text_settings(change)`, which changes only
  the fields given, so shortcuts and other settings are left alone.
- `owl-platform-windows`: `installed_ocr_languages()`.
- `TextSettings.tsx` on the Settings page. The app has no Settings sidebar yet,
  so the section sits under Shortcuts.

## 3. All-In-One mode bar (design: 02 All-In-One, node 14:279)

`capture.all_in_one` (Ctrl+Shift+1 and the tray) freezes the display and opens
the overlay with the bar: Area, Fullscreen, Window, Scrolling, Timer, Text,
Record.

- Area, Fullscreen and Text work. The other four show as unavailable.
- Fullscreen captures the frozen display and leaves the previous area as it was.
- Ctrl+Shift+4 opens the overlay without the bar, as before.
- Text read from the bar keeps a hidden Owl hidden, as Capture Text does.
- Icons come from lucide, the project's icon set.

## 4. Built-app check

Ctrl+Shift+1 pressed system-wide: the bar appears, Fullscreen captures. Copy
text in the editor finds the words; a box over them hides them. Turning off
Detect links is saved.
