//! The desktop app's Rust side: a window, and the commands the page may call.
//!
//! Keep logic out of this crate. A command passes a call to `tsom-core` and returns the answer. It does so on a thread of
//! its own, so the window never waits for it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::async_runtime::spawn_blocking;
use tauri::{Manager, State, Window, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tsom_core::{
    Change, CheckReport, Checked, Cited, Document, Error, Evidence, NodeText, Project, Search,
    Setup, Suggester, Suggestions,
};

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

#[tauri::command]
async fn search(root: PathBuf, query: String) -> Result<Search, String> {
    ask(move || tsom_core::search(&root, &query)).await
}

#[tauri::command]
async fn read_node(root: PathBuf, node: String) -> Result<NodeText, String> {
    ask(move || tsom_core::read_node(&root, &node)).await
}

#[tauri::command]
async fn save(
    root: PathBuf,
    file: String,
    version: String,
    changes: Vec<Change>,
) -> Result<Document, String> {
    ask(move || tsom_core::save(&root, &file, &version, &changes)).await
}

#[tauri::command]
async fn suggestions(
    root: PathBuf,
    file: Option<String>,
    suggester: State<'_, Arc<Suggester>>,
) -> Result<Setup, String> {
    let suggester = suggester.inner().clone();
    ask(move || suggester.setup(&root, file.as_deref())).await
}

#[tauri::command]
async fn agree(
    root: PathBuf,
    is_agreed: bool,
    suggester: State<'_, Arc<Suggester>>,
) -> Result<(), String> {
    let suggester = suggester.inner().clone();
    ask(move || suggester.agree(&root, is_agreed)).await
}

/// Takes the key from the page. No command gives it back.
#[tauri::command]
async fn keep_key(key: String, suggester: State<'_, Arc<Suggester>>) -> Result<(), String> {
    let suggester = suggester.inner().clone();
    ask(move || suggester.keep_key(&key)).await
}

#[tauri::command]
async fn take_key_away(suggester: State<'_, Arc<Suggester>>) -> Result<(), String> {
    let suggester = suggester.inner().clone();
    ask(move || suggester.take_key_away()).await
}

#[tauri::command]
async fn test_key(suggester: State<'_, Arc<Suggester>>) -> Result<(), String> {
    let suggester = suggester.inner().clone();
    ask(move || suggester.test_key()).await
}

/// Asks the model. The engine first looks at the project, the writer's consent and the key.
#[tauri::command]
async fn suggest(
    root: PathBuf,
    file: String,
    sentence: String,
    suggester: State<'_, Arc<Suggester>>,
) -> Result<Suggestions, String> {
    let suggester = suggester.inner().clone();
    ask(move || suggester.suggest(&root, &file, &sentence)).await
}

/// Asks the model, as `suggest` does. When the nodes are long, the engine first asks for a yes to the cost.
#[tauri::command]
async fn check_wording(
    root: PathBuf,
    file: String,
    sentence: String,
    cited: Vec<Cited>,
    cents: Option<usize>,
    suggester: State<'_, Arc<Suggester>>,
) -> Result<Checked, String> {
    let suggester = suggester.inner().clone();
    ask(move || suggester.check_wording(&root, &file, &sentence, &cited, cents)).await
}

/// Opens a page that the notice links to, in the writer's own browser. The page names it by its place in the notice, so
/// it can open no other address.
#[tauri::command]
fn open_link(at: usize) -> Result<(), String> {
    let address = tsom_core::address_of(at).map_err(|error| error.to_string())?;
    tauri_plugin_opener::open_url(address, None::<&str>).map_err(|error| error.to_string())
}

/// Whether the page holds words that no file has.
#[derive(Default)]
struct Held(AtomicBool);

#[tauri::command]
fn hold_window(is_held: bool, held: State<'_, Held>) {
    held.0.store(is_held, Ordering::Relaxed);
}

/// Asks before a window closes over words that no file has. It asks here and not on the page, so that a page that no
/// longer answers cannot keep its window open.
fn ask_before_closing(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    if !window.state::<Held>().0.load(Ordering::Relaxed) {
        return;
    }
    api.prevent_close();
    let closing = window.clone();
    window
        .dialog()
        .message("If you close tsom now, they are lost.")
        .title("Your changes are not saved")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Close without saving".to_owned(),
            "Keep writing".to_owned(),
        ))
        .parent(window)
        .show(move |is_closing| {
            if is_closing {
                // The app then ends, so nothing is left to tell.
                closing.destroy().ok();
            }
        });
}

/// The app's menu. The system's own Quit ends an app at once, so this one closes the windows, and each can ask first.
#[cfg(target_os = "macos")]
fn menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};
    let menu = Menu::default(app)?;
    if let Some(first) = menu.items()?.first().and_then(|item| item.as_submenu()) {
        let last = first.items()?.len() - 1;
        first.remove_at(last)?;
        first.append(&MenuItem::with_id(
            app,
            "quit",
            "Quit tsom",
            true,
            Some("Cmd+Q"),
        )?)?;
    }
    Ok(menu)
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
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu).on_menu_event(|app, event| {
        if event.id() == "quit" {
            for window in app.webview_windows().values() {
                window.close().ok();
            }
        }
    });
    builder
        .manage(Held::default())
        .on_window_event(ask_before_closing)
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let settings = app.path().app_config_dir()?;
            app.manage(Arc::new(Suggester::new(settings)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            choose_folder,
            open_project,
            read_document,
            check,
            evidence,
            search,
            read_node,
            save,
            suggestions,
            agree,
            keep_key,
            take_key_away,
            test_key,
            suggest,
            check_wording,
            open_link,
            hold_window
        ])
        .run(tauri::generate_context!())
        .expect("the app starts");
}
