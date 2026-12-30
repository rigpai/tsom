//! Starts the desktop app. The code is in `lib.rs`.

// Keeps a release build on Windows from opening a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tsom_app_lib::run();
}
