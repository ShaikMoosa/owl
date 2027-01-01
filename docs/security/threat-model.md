# Threat model — foundation

## Highest-value assets

| Asset | Where it lives | Primary risks |
|---|---|---|
| Captured screen pixels / recording | Local blob store | Unauthorized access, accidental upload, leakage after redaction |
| OCR text, keystrokes, audio, camera | Memory/local project | Over-collection, retention, exposure in exports/logs |
| Cloud session/license secrets | OS credential store | Theft via XSS, logs, IPC or committed config |
| Local asset/project metadata | SQLite + blobs | Corruption, deletion, cross-workspace leakage |
| Update/CI pipeline | Signed artifacts/secrets | Supply-chain tampering, secret exfiltration |

## Trust boundaries

1. **Webview renderer → Tauri IPC.** Treat all renderer input as untrusted.
   Only allowlisted commands with schema validation are accepted; no arbitrary
   shell/filesystem capability is exposed by default.
2. **Native core → local disk.** Blob paths are content-addressed and
   checksum-verified. Atomic write + journal prevents partial acknowledged data.
3. **Desktop → Cloud.** Upload is explicit and queued. Server validates auth,
   workspace ownership, MIME/size, share policies and signed asset URLs.
4. **CI/dev → model provider.** Diffs/code leave the machine when OCR is run.
   Secrets come only from env/CI secret store; telemetry is off by default.

## Abuse cases and controls

- **Malicious deep link/IPC id** → registry lookup rejects unknown commands
  (`crates/owl-core/src/actions.rs`); dangerous commands require explicit policy.
- **Secret leak in redacted export** → hardened compiler pass + adversarial
  OCR/visual recovery tests are release-blocking (ADR 0004).
- **XSS from OCR/transcript/comment text** → render escaped text only; CSP is
  restrictive; no `innerHTML` with untrusted content.
- **Path traversal in filenames/imports** → sanitize and confine to allowed
  directories; never concatenate raw user filenames into paths.
- **Token theft** → OS credential store, never plaintext settings/logs;
  expiring/revocable sessions.
- **Project file leaking what it redacts** → a `.owl` holds the drawing and a
  flattened preview, never the original. It names its capture by a hash keyed to
  a random key on this PC, so the name cannot confirm a guess at the picture.
- **Hostile `.owl` file** → size, schema, shape ranges and preview are checked
  before use; unknown fields are refused and it carries no paths.
- **Autosaved drawings** → kept under the app data directory as the drawing and
  the capture's name, never pixels; removed once saved or given up.
- **Update tampering** → signed manifests/artifacts verified before install.
- **Supply chain** → lockfiles, pinned GitHub Actions, dependency/CVE review.

## Privacy defaults

No image/audio/OCR content or keystrokes are uploaded implicitly. Telemetry is
opt-in and content-free. Cloud is optional. Users can export diagnostics with
secrets/PII redacted and can delete local history/workspaces.

## Release-blocking gates

Zero recoverable secret pixels from redaction corpus; IPC rejects unregistered
actions; no high/critical unresolved dependency advisory; CSP/capability diff
review; credential scan clean; crash-recovery drill preserves acknowledged work.
