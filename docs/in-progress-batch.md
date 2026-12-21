# In-progress batch (backend/core)

## SMO-386 ANN-06 transforms
Added non-destructive pixel ops over RawImage: pixel-exact crop, Lanczos resize with aspect option, quarter turns, horizontal/vertical flip, arbitrary-angle rotation with transparent output bounds. Source bytes remain untouched; crop/resize bounds validated. UI controls/history wiring + EXIF orientation remain follow-up.

## SMO-366 QAH-03 clipboard payload
`clipboard_payload::ClipboardPayload` builds PNG bytes passthrough, CF_DIBV5 (124-byte BITMAPV5HEADER, BI_BITFIELDS, sRGB, top-down 32-bit BGRA with alpha) and NUL-terminated UTF-16 CF_HDROP path list. Validation for RGBA length/zero dims/NUL path. OS clipboard set/get/watchers and UI remain follow-up.

## SMO-349 PLT-05 window recipes
`window_recipes::recipe(WindowRole)` provides shared Tauri recipe descriptors for AreaOverlay, WindowPicker, QuickAccess, PinnedWindow, AllInOne, Editor, Studio, Settings, Cloud: label/title, transparent/decorations, always-on-top, skip-taskbar, size/min-size and timeout. Tests ensure unique labels and borderless topmost overlay configs. Actual Tauri WebviewWindow creation, click-through hit-testing, focus/z-order runtime remain follow-up.

## SMO-340 DSN-02
No window-surface React implementation in this batch; remains In Progress.
