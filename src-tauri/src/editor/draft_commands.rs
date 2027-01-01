//! Autosaving what editors draw, and offering it back after a crash (SMO-373).
use super::{Editors, Session, show_editor, window_label};
use crate::autosave::{Draft, Drafts, new_id};
use crate::capture_ipc::{blob_root, read_png_blocking};
use owl_core::scene::Scene;
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const RECOVERY_LABEL: &str = "recovery";

/// One row of the recovery window.
#[derive(Debug, Serialize)]
pub struct Recoverable {
    id: String,
    title: String,
    project: bool,
    changes: u32,
    /// Why it cannot be reopened.
    problem: Option<String>,
}

fn drafts(app: &AppHandle) -> Result<Drafts, String> {
    app.path()
        .app_data_dir()
        .map(|root| Drafts::under(&root))
        .map_err(|error| format!("could not locate the app data directory: {error}"))
}

async fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("the task failed: {error}"))?
}

/// Keep what this window has drawn and not saved. The page sends one of these
/// or a discard at a time, so they arrive in order.
#[tauri::command]
pub async fn save_draft(
    app: AppHandle,
    window: WebviewWindow,
    scene: Scene,
    zoom: Option<f32>,
    changes: u32,
) -> Result<(), String> {
    let editors = app.state::<Editors>();
    let session = editors.session(window.label());
    let output_hash = session.output_hash.ok_or("there is no capture")?;
    let id = match session.draft {
        Some(id) => id,
        None => {
            let id = new_id()?;
            editors.change(window.label(), |session| session.draft = Some(id.clone()));
            id
        }
    };
    scene.validate().map_err(String::from)?;
    let mut draft = Draft::new(output_hash, scene, zoom, changes);
    draft.name = session.name;
    draft.path = session.path;
    let store = drafts(&app)?;
    background(move || store.write(&id, &draft)).await
}

/// The drawing is saved, or the user gave it up.
#[tauri::command]
pub async fn discard_draft(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let Some(id) = app.state::<Editors>().session(window.label()).draft else {
        return Ok(());
    };
    let store = drafts(&app)?;
    background(move || store.discard(&id)).await
}

/// What was left unsaved by a run that ended without closing its editors.
/// What cannot be reopened is listed once, then set aside.
fn left_over(app: &AppHandle) -> Result<Vec<Recoverable>, String> {
    let store = drafts(app)?;
    let captures = blob_root(app)?;
    let open: Vec<String> = app
        .state::<Editors>()
        .sessions()
        .values()
        .filter_map(|session| session.draft.clone())
        .collect();
    let mut rows = Vec::new();
    for (id, read) in store.list() {
        if open.contains(&id) {
            continue;
        }
        let row = match read {
            Ok(draft) => {
                let gone = read_png_blocking(captures.clone(), draft.output_hash.clone()).is_err();
                Recoverable {
                    title: draft
                        .name
                        .as_ref()
                        .map(|name| format!("{name}.owl"))
                        .unwrap_or_else(|| "Unsaved capture".into()),
                    project: draft.name.is_some(),
                    changes: draft.changes,
                    problem: gone.then(|| "Its capture was deleted.".into()),
                    id: id.clone(),
                }
            }
            Err(why) => Recoverable {
                title: "Unreadable autosave".into(),
                project: false,
                changes: 0,
                problem: Some(format!("It was kept on this PC: {why}")),
                id: id.clone(),
            },
        };
        rows.push(row);
    }
    Ok(rows)
}

#[tauri::command]
pub async fn recovery_list(app: AppHandle) -> Result<Vec<Recoverable>, String> {
    background(move || {
        let rows = left_over(&app)?;
        let store = drafts(&app)?;
        for row in rows.iter().filter(|row| row.problem.is_some()) {
            if let Err(error) = store.set_aside(&row.id) {
                eprintln!("OWL_AUTOSAVE_WARNING {error}");
            }
        }
        Ok(rows)
    })
    .await
}

/// What a window that reopens `draft` starts with. One window writes to a
/// project file: while another holds it, Save here asks for a new name.
fn recovered(editors: &Editors, draft: Draft, png: Vec<u8>, id: String) -> Session {
    Session {
        capture: Some(png.into()),
        output_hash: Some(draft.output_hash),
        name: draft.name,
        // Only ever a project file is written to.
        path: draft
            .path
            .filter(|path| path.extension().is_some_and(|ext| ext == "owl"))
            .filter(|path| editors.holding(path).is_none()),
        scene: Some(draft.scene),
        zoom: draft.zoom,
        unsaved: true,
        draft: Some(id),
        ..Session::default()
    }
}

/// Open an editor on each of the drafts named, then close the recovery window.
#[tauri::command]
pub async fn recovery_reopen(
    app: AppHandle,
    window: WebviewWindow,
    ids: Vec<String>,
) -> Result<(), String> {
    background(move || reopen(&app, ids)).await?;
    let _ = window.destroy();
    Ok(())
}

/// Read each draft and its capture, and open an editor on it.
fn reopen(app: &AppHandle, ids: Vec<String>) -> Result<(), String> {
    let store = drafts(app)?;
    for id in ids {
        let Some(draft) = store.read(&id)? else {
            continue;
        };
        let png = read_png_blocking(blob_root(app)?, draft.output_hash.clone())?;
        let label = format!("{}-r{}", window_label(&draft.output_hash)?, &id[..16]);
        if app.get_webview_window(&label).is_none() {
            let shows = draft.output_hash.clone();
            let session = recovered(&app.state::<Editors>(), draft, png, id);
            show_editor(app, &label, &shows, session)?;
        }
    }
    Ok(())
}

/// At start-up, ask what to reopen if anything was left unsaved.
pub fn offer_recovery(app: &AppHandle) -> Result<(), String> {
    let rows = left_over(app)?.len();
    if rows == 0 {
        return Ok(());
    }
    // 460 × 300 holds the design's two rows.
    let height = 168.0 + 66.0 * rows.min(4) as f64;
    WebviewWindowBuilder::new(
        app,
        RECOVERY_LABEL,
        WebviewUrl::App("index.html#recovery".into()),
    )
    .title("Owl")
    .inner_size(460.0, height)
    .resizable(false)
    .decorations(false)
    .center()
    .build()
    .map(|_| ())
    .map_err(|error| format!("could not open the recovery window: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Two windows saving to one file would lose whichever saved first.
    #[test]
    fn a_project_already_open_is_recovered_without_its_file() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        let folder = tempfile::tempdir_in(base).unwrap();
        let path = folder.path().join("Notes.owl");
        std::fs::write(&path, b"{}").unwrap();
        let draft = || {
            let scene = serde_json::from_value(json!({ "shapes": [], "frame": { "angle": 0 } }));
            let mut draft = Draft::new("ab".repeat(32), scene.unwrap(), None, 1);
            draft.name = Some("Notes".into());
            draft.path = Some(path.clone());
            draft
        };
        let editors = Editors::default();
        let recover = || recovered(&editors, draft(), vec![1], "d".into());
        assert_eq!(recover().path.as_deref(), Some(path.as_path()));

        // Windows does not tell names apart by their case.
        let session = Session {
            path: Some(folder.path().join("NOTES.OWL")),
            ..Session::default()
        };
        editors.start("editor-a", session);
        assert_eq!(editors.holding(&path).as_deref(), Some("editor-a"));
        let copy = recover();
        assert_eq!(copy.path, None);
        assert_eq!(copy.name.as_deref(), Some("Notes"));
    }
}
