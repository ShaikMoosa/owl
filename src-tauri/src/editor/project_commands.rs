//! Saving and opening `.owl` projects, and the editors that have no capture
//! yet (SMO-391).
use super::{Editors, Session, is_editor, show_editor, window_label};
use crate::capture_ipc::{blob_root, imported_image, read_png_blocking};
use crate::delivery;
use crate::history_commands::Library;
use crate::projects::{Projects, is_project};
use owl_core::owl_project::{MAX_PROJECT_BYTES, Project, keyed_id, read_project, write_project};
use owl_core::scene::Scene;
use owl_core::vector_shapes::VectorShape;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, Runtime, State, WebviewWindow};

const EMPTY_LABEL: &str = "editor-empty";

/// What an editor window is told when it loads.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    output_hash: Option<String>,
    name: Option<String>,
    scene: Option<Scene>,
    zoom: Option<f32>,
    unsaved: bool,
    /// Save can write to a project file without asking for a name.
    has_file: bool,
    missing: bool,
    /// Why there is nothing to show.
    error: Option<String>,
    /// Names of recent projects, for the empty editor.
    recent: Vec<String>,
}

fn projects(app: &AppHandle) -> Result<Projects, String> {
    app.path()
        .app_data_dir()
        .map(|root| Projects::under(&root))
        .map_err(|error| format!("could not locate the app data directory: {error}"))
}

fn name_of(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Project".into())
}

async fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("the task failed: {error}"))?
}

#[tauri::command]
pub async fn editor_session(app: AppHandle, window: WebviewWindow) -> Result<SessionInfo, String> {
    let session = app.state::<Editors>().session(window.label());
    let recent = if window.label() == EMPTY_LABEL {
        projects(&app)?
            .recent()
            .iter()
            .map(|p| name_of(p))
            .collect()
    } else {
        Vec::new()
    };
    Ok(SessionInfo {
        output_hash: session.output_hash,
        name: session.name,
        scene: session.scene,
        zoom: session.zoom,
        unsaved: session.unsaved,
        has_file: session.path.is_some(),
        missing: session.missing.is_some(),
        error: session.error,
        recent,
    })
}

/// Save the editor's scene as a project: to a new file called `name` in
/// Pictures/Owl, or without a name to the file it already has.
#[tauri::command]
pub async fn save_project(
    app: AppHandle,
    window: WebviewWindow,
    scene: Scene,
    zoom: Option<f32>,
    drawn: Vec<VectorShape>,
    name: Option<String>,
) -> Result<String, String> {
    let editors = app.state::<Editors>();
    let session = editors.session(window.label());
    let output_hash = session.output_hash.ok_or("there is no capture to save")?;
    let directory = app
        .path()
        .picture_dir()
        .map_err(|error| format!("could not locate the Pictures folder: {error}"))?
        .join("Owl");
    let root = blob_root(&app)?;
    let store = projects(&app)?;
    let held = session.capture;
    let existing = session.path;
    scene.validate().map_err(String::from)?;
    let path = background(move || {
        let png = super::capture_png(held, root, output_hash.clone())?;
        let project = store.build(&output_hash, &png, scene, zoom, &drawn)?;
        let path = match (name, existing) {
            (Some(name), _) => {
                delivery::save_named_as(&directory, name, "owl", &to_bytes(&project)?)?
            }
            (None, Some(path)) => {
                write_project(&path, &project).map_err(|error| error.to_string())?;
                path
            }
            (None, None) => return Err("choose a name for the project".into()),
        };
        // The project is saved; losing it from the list costs little.
        if let Err(error) = store.remember(&path) {
            eprintln!("OWL_PROJECT_WARNING {error}");
        }
        Ok(path)
    })
    .await?;
    editors.change(window.label(), |session| {
        session.name = Some(name_of(&path));
        session.path = Some(path.clone());
        session.unsaved = false;
    });
    Ok(path.display().to_string())
}

/// The project's bytes, checked to open again.
fn to_bytes(project: &Project) -> Result<Vec<u8>, String> {
    let bytes = project.to_bytes().map_err(|error| error.to_string())?;
    Project::from_bytes(&bytes).map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// Every capture name in History.
fn stored_captures(app: &AppHandle) -> Result<Vec<String>, String> {
    Ok(Library::of(app)?
        .list()
        .map_err(|failure| failure.message)?
        .into_iter()
        .map(|record| record.asset.output_hash)
        .collect())
}

/// Open an editor on a project read from `path`, or from `bytes` alone.
fn open_project(
    app: &AppHandle,
    project: Project,
    path: Option<PathBuf>,
    name: String,
    bytes: &[u8],
) -> Result<(), String> {
    // Already open, perhaps as recovered work: one window writes to a file.
    let editors = app.state::<Editors>();
    let holder = path.as_deref().and_then(|path| editors.holding(path));
    if let Some(window) = holder.and_then(|label| app.get_webview_window(&label)) {
        return bring_forward(&window);
    }
    let store = projects(app)?;
    // One window for each project, so two on one capture stay apart.
    let mark = match &path {
        Some(path) => path.to_string_lossy().into_owned().into_bytes(),
        None => bytes.to_vec(),
    };
    let mark = keyed_id(&store.key()?, &mark);
    let captures = stored_captures(app)?;
    let found = store.capture_among(&project.source, captures.iter());
    let (label, shows, session) =
        editor_for(blob_root(app)?, found, &mark[..16], project, path, name)?;
    focus_or_show(app, &label, &shows, session)
}

/// The editor a project opens in: on its capture, or with only what the file
/// holds. Gives the window's label, what its address shows and its session.
fn editor_for(
    root: PathBuf,
    found: Option<String>,
    mark: &str,
    project: Project,
    path: Option<PathBuf>,
    name: String,
) -> Result<(String, String, Session), String> {
    // A capture that is gone or no longer what was stored is a missing one.
    let held = found.and_then(|hash| match read_png_blocking(root, hash.clone()) {
        Ok(png) => Some((hash, png)),
        Err(error) => {
            eprintln!("OWL_PROJECT_WARNING {error}");
            None
        }
    });
    Ok(match held {
        Some((hash, png)) => {
            let session = Session {
                capture: Some(png.into()),
                output_hash: Some(hash.clone()),
                path,
                name: Some(name),
                scene: Some(project.scene),
                zoom: project.zoom,
                ..Session::default()
            };
            let label = format!("{}-{mark}", window_label(&hash)?);
            (label, hash, session)
        }
        None => {
            let session = Session {
                path,
                name: Some(name),
                missing: Some(Box::new(project)),
                ..Session::default()
            };
            (format!("editor-missing-{mark}"), "missing".into(), session)
        }
    })
}

fn bring_forward<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
    window
        .show()
        .and_then(|()| window.unminimize())
        .and_then(|()| window.set_focus())
        .map_err(|error| error.to_string())
}

fn focus_or_show<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    shows: &str,
    session: Session,
) -> Result<(), String> {
    match app.get_webview_window(label) {
        // Already open: what is being drawn there is not replaced.
        Some(window) => bring_forward(&window),
        None => show_editor(app, label, shows, session),
    }
}

/// Open a `.owl` file the user double-clicked or chose from the recent list.
pub fn open_project_path(app: &AppHandle, path: &Path) -> Result<(), String> {
    let (project, bytes) = read_project(path).map_err(|error| error.to_string())?;
    if let Err(error) = projects(app)?.remember(path) {
        eprintln!("OWL_PROJECT_WARNING {error}");
    }
    open_project(app, project, Some(path.into()), name_of(path), &bytes)
}

/// Say in a window of its own why a project did not open: Owl may have been
/// started by double-clicking it, with no window yet to say it in.
pub fn open_failed<R: Runtime>(app: &AppHandle<R>, message: String) -> Result<(), String> {
    static OPENED: AtomicU32 = AtomicU32::new(0);
    let label = format!("editor-error-{}", OPENED.fetch_add(1, Ordering::Relaxed));
    let session = Session {
        error: Some(message),
        ..Session::default()
    };
    show_editor(app, &label, "error", session)
}

/// The bytes a command was sent, and the file name in its header.
fn sent(request: &Request<'_>) -> Result<(Vec<u8>, String), String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("no file was sent".into());
    };
    if bytes.len() as u64 > MAX_PROJECT_BYTES {
        return Err("That file is larger than Owl can open.".into());
    }
    let name = request
        .headers()
        .get("x-owl-name")
        .and_then(|value| value.to_str().ok())
        .map(|value| {
            percent_encoding::percent_decode_str(value)
                .decode_utf8_lossy()
                .into_owned()
        })
        .unwrap_or_default();
    Ok((bytes.clone(), name))
}

/// The empty editor has done its job once another window is open.
fn close_if_empty(window: &WebviewWindow) {
    if window.label() == EMPTY_LABEL {
        let _ = window.destroy();
    }
}

/// Open a project that came as bytes: chosen, dropped or pasted.
fn open_sent_project(app: &AppHandle, bytes: &[u8], file_name: &str) -> Result<(), String> {
    let project = Project::from_bytes(bytes).map_err(|error| error.to_string())?;
    // Save goes back to the file only if it is known to be the same one.
    let path = projects(app)?
        .recent()
        .into_iter()
        .find(|path| std::fs::read(path).is_ok_and(|held| held == bytes));
    open_project(app, project, path, name_of(Path::new(file_name)), bytes)
}

/// A picture or project the user opened, dropped or pasted.
#[tauri::command]
pub async fn open_file(
    app: AppHandle,
    window: WebviewWindow,
    request: Request<'_>,
) -> Result<(), String> {
    let (bytes, file_name) = sent(&request)?;
    if is_project(&bytes) {
        let handle = app.clone();
        background(move || open_sent_project(&handle, &bytes, &file_name)).await?;
    } else {
        let handle = app.clone();
        let asset = background(move || {
            crate::area::publish_selection(&handle, imported_image(&bytes)?)
                .map_err(|failure| failure.message)
        })
        .await?;
        super::open_editor(app.clone(), asset.output_hash).await?;
    }
    close_if_empty(&window);
    Ok(())
}

#[tauri::command]
pub async fn open_recent(
    app: AppHandle,
    window: WebviewWindow,
    index: usize,
) -> Result<(), String> {
    let handle = app.clone();
    background(move || {
        let path = projects(&handle)?
            .recent()
            .into_iter()
            .nth(index)
            .ok_or("that project is no longer there")?;
        open_project_path(&handle, &path)
    })
    .await?;
    close_if_empty(&window);
    Ok(())
}

/// The flattened picture of a project whose original is missing.
#[tauri::command]
pub async fn project_preview(
    window: WebviewWindow,
    editors: State<'_, Editors>,
) -> Result<Response, String> {
    let project = editors
        .session(window.label())
        .missing
        .ok_or("this editor has its picture")?;
    project
        .preview_png()
        .map(Response::new)
        .map_err(|error| error.to_string())
}

/// Give a project its original back from a file: only the identical picture.
#[tauri::command]
pub async fn locate_original(
    app: AppHandle,
    window: WebviewWindow,
    request: Request<'_>,
) -> Result<(), String> {
    let (bytes, _) = sent(&request)?;
    let session = app.state::<Editors>().session(window.label());
    let project = session.missing.ok_or("this editor has its picture")?;
    let store = projects(&app)?;
    let source = project.source.clone();
    let handle = app.clone();
    let root = blob_root(&app)?;
    let (asset, png) = background(move || {
        if !store.is_original(&source, &bytes)? {
            return Err("That is a different picture. Choose the project's original.".into());
        }
        let asset = crate::area::publish_selection(&handle, imported_image(&bytes)?)
            .map_err(|failure| failure.message)?;
        let png = read_png_blocking(root, asset.output_hash.clone())?;
        Ok((asset, png))
    })
    .await?;
    let found = Session {
        capture: Some(png.into()),
        output_hash: Some(asset.output_hash.clone()),
        path: session.path,
        name: session.name,
        scene: Some(project.scene),
        zoom: project.zoom,
        // The file still names the capture that is gone.
        unsaved: true,
        ..Session::default()
    };
    let label = format!("{}-found", window_label(&asset.output_hash)?);
    focus_or_show(&app, &label, &asset.output_hash, found)?;
    let _ = window.destroy();
    Ok(())
}

/// An editor with nothing in it, to drop or paste onto.
pub fn open_empty_editor<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    debug_assert!(is_editor(EMPTY_LABEL));
    focus_or_show(app, EMPTY_LABEL, "empty", Session::default())
}

/// "Capture area" in the empty editor: the capture opens in an editor.
#[tauri::command]
pub async fn capture_for_editor(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    // Hidden, not closed: it comes back if the capture is cancelled, and
    // closing the last editor could end Owl.
    window.hide().map_err(|error| error.to_string())?;
    app.state::<Editors>()
        .await_capture(Some(window.label().into()));
    let started = crate::area::start_area_capture(app.clone(), None, None).await;
    // It failed, or another capture is up: nothing will come back to this editor.
    if !matches!(started, Ok(true)) {
        app.state::<Editors>().await_capture(None);
        let _ = window.show();
    }
    started.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture_ipc::open_store;
    use owl_core::codec::{EncodeOptions, OutputFormat, RawImage, encode_still};

    /// SMO-391: a project whose stored capture was damaged or deleted still
    /// opens, on the screen that offers to locate the original.
    #[test]
    fn a_project_over_a_capture_that_cannot_be_read_opens_as_missing_it() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        let folder = tempfile::tempdir_in(base).unwrap();
        let root = folder.path().join("blobs-root");
        let store = Projects::under(folder.path());
        let image = RawImage::new(4, 4, [255; 64].to_vec()).unwrap();
        let mut options = EncodeOptions::new(OutputFormat::Png);
        options.max_thumbnail_edge = 0;
        let png = encode_still(&image, &options).unwrap().bytes;
        let blobs = open_store(root.clone()).unwrap();
        let hash = blobs.put_bytes(&png).unwrap().hash;
        let project = || {
            store
                .build(&hash, &png, Scene::default(), None, &[])
                .unwrap()
        };
        let open = || {
            let (found, name) = (Some(hash.clone()), "Notes".into());
            editor_for(root.clone(), found, "mark", project(), None, name)
        };

        let (_, shows, session) = open().unwrap();
        assert_eq!(shows, hash);
        assert!(session.missing.is_none());

        let blob = blobs.blob_path(&hash).unwrap();
        std::fs::write(&blob, b"rotted").unwrap();
        for (what, remove) in [("damaged", false), ("deleted", true)] {
            if remove {
                std::fs::remove_file(&blob).unwrap();
            }
            let (label, shows, session) = open().unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!(
                (label.as_str(), shows.as_str()),
                ("editor-missing-mark", "missing")
            );
            assert!(session.missing.is_some(), "{what}");
        }
    }
}
