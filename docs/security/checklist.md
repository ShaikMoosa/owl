# Security checklist (SMO-449)

Reviewed 2027-01-01 against [the threat model](threat-model.md). Rerun the named
tests to check a row.

| Threat | Control | Checked by |
|---|---|---|
| A page calls a command it has no business with | Commands are declared in `src-tauri/build.rs`; each window is granted only its own | `src/lib/capabilities.test.ts`; built-app check `editorRefused` |
| Injected script | CSP: own scripts only, no plugins, frames, form posts or base change; no `innerHTML` | `src/lib/capabilities.test.ts`; built-app check `cspViolations` |
| Text read from a picture is treated as markup | React renders it as text | `src/components/TextCard.test.tsx`, `Updates.test.tsx` |
| A crafted capture id reads another file | Blob ids must be lowercase hex | `blob_store::detects_corruption_and_rejects_bad_hashes`, `reading_rejects_path_like_hashes` |
| A crafted file name writes outside Pictures\Owl | Names are cleaned, extensions checked | `export_save::renders_deterministic_template_and_sanitizes_user_text` |
| Oversized or malformed input | Limits on deep links, imported files, pixels and settings | `deep_link::oversized_or_control_character_input_is_rejected`, `validation_rejects_unusable_values`, codec and transform tests |
| A changed or forged update | Updates are signed; installed only if the signature matches | Installer job: `tamperedRefused` |
| Redacted pixels come back | The export compiler removes them | `src-tauri/src/editor/recovery_tests.rs`, run before every release |
| A vulnerable dependency | `npm audit` and `cargo audit` | CI job **Dependencies** |
| A secret in the repository | Signing keys live only in GitHub secrets; GitHub secret scanning | [Releasing](../releasing.md) |

## Accepted or open

- The installer has no code-signing certificate (decided 2027-01-01).
- Captures and History are stored unencrypted under the Windows user.
- Cloud tokens and their encryption: there is no cloud yet.
