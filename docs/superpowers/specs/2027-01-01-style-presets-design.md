# Ready-made style presets (SMO-385)

**Why:** SMO-385 asks for object style presets. The Figma frames show none.

**Approaches considered**

1. Presets you save yourself, like the Saved palette. Flexible, more to manage.
2. Three ready-made looks. Nothing to store or manage; no custom ones.
3. Both. The most useful, and the most crowded panel.

**Chosen:** 2, by the project owner.

**Design:** the Style panel gains a Presets row.

| Preset | Width | Opacity | Shadow |
|---|---|---|---|
| Thin | 2 px | 100% | off |
| Bold | 8 px | 100% | on |
| Soft | 6 px | 50% | off |

A preset keeps the colour and arrow style in hand. It restyles the selected
shape as one undo step, or sets the style of the next ones. The preset that
matches the current style shows as pressed.

**Not in scope:** saving custom presets; presets for text, redaction,
highlighter or spotlight, which have their own panels or settings.

Stroke width presets already exist in the Width menu.
