//! Tauri host boundary for Owl.
//!
//! The renderer never receives filesystem or shell access by default. Commands
//! are validated against the shared `owl-core` vocabulary before dispatch.

use owl_core::actions::{ActionDescriptor, DispatchError, registry, validate_action};

#[tauri::command]
fn list_actions() -> Vec<ActionDescriptor> {
    registry().to_vec()
}

#[tauri::command]
fn describe_action(id: String) -> Result<ActionDescriptor, String> {
    validate_action(&id)
        .cloned()
        .map_err(|error: DispatchError| error.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![list_actions, describe_action])
        .run(tauri::generate_context!())
        .expect("error while running Owl");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_contract_exposes_registry() {
        assert_eq!(list_actions(), registry());
    }

    #[test]
    fn ipc_rejects_unknown_actions() {
        assert!(describe_action("capture.area".into()).is_ok());
        assert_eq!(
            describe_action("shell.exec".into()).unwrap_err(),
            "unknown action: shell.exec"
        );
    }
}
