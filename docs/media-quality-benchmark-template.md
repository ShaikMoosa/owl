# Owl media QA benchmark template

Run a deterministic budget check on captured encoder metrics:

```powershell
cargo run -p owl-core --bin media-quality-report -- path/to/fixture.json
```

The fixture contains a budget and samples:

```json
{
  "budget": {
    "max_av_drift_ms": 40,
    "max_dropped_frame_ratio_ppm": 500,
    "max_export_ms_1080p30": 10000,
    "max_export_ms_4k30": 30000
  },
  "samples": [{
    "label": "1080p30-reference",
    "width": 1920, "height": 1080, "fps": 30,
    "expected_frames": 1800, "received_frames": 1800,
    "av_drift_ms": 12, "export_ms": 5000
  }]
}
```

The command emits a Markdown PASS/FAIL table with dropped-frame ppm and exact
failed metrics, and exits nonzero when any sample exceeds budget. fps > 30
scales the 1080p30/4K30 export budget proportionally. An empty sample list fails.
Attach the report, fixture, encoder logs and golden frames to the release-candidate
review. This is the on-demand validation tool; the 50+ clip capture/encode runner
and nightly CI job are still required to automate collection of those fixtures.
