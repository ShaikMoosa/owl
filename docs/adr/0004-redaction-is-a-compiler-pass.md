# ADR 0004 — Redaction is a hardened export compiler pass

- **Status:** Accepted
- **Decision:** Blur/pixelate/solid redaction never relies on hiding editable
  annotations over an untouched raster. Export builds a redacted raster from
  verified masks and removes original pixels from protected regions. Blur is
  not accepted as a security guarantee.
- **Consequences:** Security tests using OCR/visual recovery are release-
  blocking. Raw source stays locally available for user editing but is never
  embedded in a redacted export.
