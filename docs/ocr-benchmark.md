# Text recognition benchmark (SMO-376)

Engine: the one built into Windows (`Windows.Media.Ocr`), reading `en-GB`. It
runs on the computer and Owl makes no network call for it.

Corpus: four synthetic pictures in
`crates/owl-platform-windows/tests/fixtures/ocr`, drawn with ClearType. Accuracy
is character accuracy, ignoring spacing. Time is one release-build run on an
Intel i7-11600H, measured on 2026-12-31; treat it as a size, not a promise.

| Picture | Size | Accuracy | Time | Without enlarging |
| --- | --- | --- | --- | --- |
| small-ui: 12 px interface text | 420 × 130 | 100% | 27 ms | 98.8% |
| paragraph: 24 px text on light grey | 900 × 200 | 100% | 46 ms | 100% |
| dark-code: 18 px code on dark | 760 × 170 | 94.1% | 26 ms | 79.4% |
| links: a web and a mail address | 760 × 130 | 100% | 24 ms | 100% |

Run it again with:

```powershell
cargo test --release -p owl-platform-windows --test ocr -- --nocapture
```

## What Owl does to a picture first

- Puts clear pixels on white paper.
- Doubles pictures up to 1.5 million pixels, which is what reads small text and
  code better above.
- Shrinks anything longer than the engine's limit, so a large capture stays
  within a bounded amount of memory.

## Limits of this engine

- No confidence score. `TextLine.confidence` is always empty.
- Only languages installed in Windows. `auto` means the languages of the user's
  Windows profile; it does not identify the language of the picture.
- Code is the weakest case: punctuation and lone braces can be misread or lost.
- The corpus is English. Other scripts have not been measured, because no other
  Windows OCR language is installed on the machine that ran it.
