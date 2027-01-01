//! The desktop app's Rust side: a window, and the commands the page may call.
//!
//! Keep logic out of this crate. A command passes a call to `tsom-core` and returns the answer. It does so on a thread of
//! its own, so the window never waits for it.

use std::path::PathBuf;

use tauri::async_runtime::spawn_blocking;
use tauri_plugin_dialog::DialogExt;
use tsom_core::{CheckReport, Document, Error, Evidence, Project};

/// Asks the writer for a folder. `None` when they choose none.
#[tauri::command]
async fn choose_folder(app: tauri::AppHandle) -> Result<Option<PathBuf>, String> {
    let chosen = spawn_blocking(move || app.dialog().file().blocking_pick_folder())
        .await
        .map_err(|error| error.to_string())?;
    chosen
        .map(|folder| folder.into_path().map_err(|error| error.to_string()))
        .transpose()
}

#[tauri::command]
async fn open_project(folder: PathBuf) -> Result<Project, String> {
    ask(move || tsom_core::open_project(&folder)).await
}

#[tauri::command]
async fn read_document(root: PathBuf, file: String) -> Result<Document, String> {
    ask(move || tsom_core::read_document(&root, &file)).await
}

#[tauri::command]
async fn check(root: PathBuf) -> Result<CheckReport, String> {
    ask(move || tsom_core::check(&root)).await
}

#[tauri::command]
async fn evidence(root: PathBuf, node: String, span: String) -> Result<Evidence, String> {
    ask(move || tsom_core::evidence(&root, &node, &span)).await
}

/// Asks the engine, and gives the page its answer or its reason.
async fn ask<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, String> {
    spawn_blocking(call)
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

/// Opens the window and runs until it closes.
///
/// # Panics
///
/// Panics when the system cannot start the app.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            choose_folder,
            open_project,
            read_document,
            check,
            evidence
        ])
        .run(tauri::generate_context!())
        .expect("the app starts");
}
