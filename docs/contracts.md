# Generating and checking the action contract

`crates/owl-core/src/actions.rs` owns the action registry. The renderer imports
the generated snapshot at build time and calls `list_actions` at runtime when
running inside Tauri.

```powershell
# Refresh after changing ACTIONS
npm run contracts

# Snapshot equality is enforced by the Rust test suite
cargo test -p owl-core
```

Rules:

- ids are lowercase dotted identifiers and unique;
- non-null default accelerators are unique within the registry;
- a change to an id is a breaking contract change;
- bump `ACTION_CONTRACT_VERSION` for incompatible payload shape changes;
- browser preview/tests use the snapshot only as a deterministic fallback.

The Tauri command `describe_action(id)` rejects unknown ids before dispatch.
Later platform commands will extend this to typed parameter validation.
