# Owl deep links

Owl registers its own `owl` URL scheme. It deliberately does not implement the
`cleanshot://` namespace or copy any third-party scheme.

## Grammar

```text
owl://v1/<canonical-action-id>[?parameter=value&...]
```

- scheme: exactly `owl`
- host: exactly the API version `v1`
- path: exactly one action id from the Rust registry (for example
  `capture.area`, `capture.all_in_one`, `overlay.upload`, `settings.open`)
- query: optional allowlisted parameters; duplicate/unknown/oversized values
  fail closed
- user-info, ports and fragments are rejected; URI length is capped at 2048

Actions and labels map through `owl-core::actions::find` — the same registry
used by menus, shortcuts and IPC. Unknown actions emit nothing.

## Parameters

| Parameter | Applies to | Validation |
|---|---|---|
| `asset` | overlay/history/editor/recording | 1–128 ASCII letters, digits, `_` or `-` |
| `display` | capture/recording | `active`, `all`, or an index 0–32 |
| `delay` | capture/recording | integer seconds 0–60 |
| `format` | capture/recording | `png`, `jpeg`, `webp` |
| `label` | capture/recording | 1–120 Unicode characters, no control characters |

`encode_deep_link(action_id, params)` is the canonical encoder and round-trips
through the same parser. Query values are percent-decoded by the URL parser;
the tests include spaces, `&`, em dash, CJK text and a NUL rejection.

## Examples

```text
owl://v1/capture.all_in_one?display=2&delay=3&format=png&label=Release%20notes
owl://v1/overlay.upload?asset=shot_01JABC
owl://v1/settings.open
owl://v1/app.quit
```

## Policy

`DeepLinkRequest.policy` is:

- `allowed` — safe to surface/route immediately
- `requires_confirmation` — action has `mutatesData` in the registry, or is
  `app.quit`; the app shows the main window and the renderer must require
  explicit confirmation before executing

## Tauri lifecycle

`tauri-plugin-deep-link` is configured with `plugins.deep-link.desktop.schemes =
["owl"]`. Setup handles:

1. **cold start** — `app.deep_link().get_current()`
2. **warm start** — `app.deep_link().on_open_url(...)`

Valid requests are emitted as `owl://deep-link` with
`{ apiVersion, actionId, parameters, policy }`. Development Windows/Linux builds
register the configured scheme at runtime; production installers own the OS
association. Invalid URIs are logged as `OWL_DEEPLINK_REJECTED` and never
dispatched. `resolve_deep_link` is the pure preview/validation command for the
renderer.
