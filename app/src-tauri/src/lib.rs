//! The desktop app's Rust side: a window, and the commands the page may call.
//!
//! Keep logic out of this crate. A command passes a call to `tsom-core` and returns the answer.

/// Returns the engine's version to the page.
#[tauri::command]
fn engine_version() -> &'static str {
    tsom_core::version()
}

/// Opens the window and runs until it closes.
///
/// # Panics
///
/// Panics when the system cannot start the app.
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![engine_version])
        .run(tauri::generate_context!())
        .expect("the app starts");
}
