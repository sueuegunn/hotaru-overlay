//! Everything the user can change, called from the settings window and the
//! tray.
//!
//! Every one of these ends at `state::publish`, which also refreshes the tray
//! and the settings window, so both always describe the real state.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::state::{self, AppState, HostLayout, Position};
use crate::{files, overlay, tray};

#[tauri::command]
pub fn set_enabled(app: AppHandle, enabled: bool) {
    app.state::<AppState>().settings.lock().unwrap().enabled = enabled;
    state::persist(&app);
    state::publish(&app);
}

#[tauri::command]
pub fn set_opacity(app: AppHandle, opacity: f64) {
    app.state::<AppState>().settings.lock().unwrap().opacity = opacity.clamp(0.1, 1.0);
    state::persist(&app);
    state::publish(&app);
}

#[tauri::command]
pub fn set_position(app: AppHandle, position: Position) {
    app.state::<AppState>().settings.lock().unwrap().position = position;
    state::persist(&app);
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = overlay::place(&win, position);
    }
    state::publish(&app);
}

#[tauri::command]
pub fn set_host_layout(app: AppHandle, host_layout: HostLayout) {
    app.state::<AppState>().settings.lock().unwrap().host_layout = host_layout;
    state::persist(&app);
    state::publish(&app);
}

/// Pin a layer, for checking legends; `None` follows the keyboard.
#[tauri::command]
pub fn set_debug_layer(app: AppHandle, layer: Option<u8>) {
    *app.state::<AppState>().debug_layer.lock().unwrap() = layer;
    state::publish(&app);
}

/// Done by the HID thread, which owns the keyboards.
#[tauri::command]
pub fn add_keyboard(app: AppHandle) {
    app.state::<AppState>().add.store(true, Ordering::SeqCst);
}

/// Go on with an unlock the user has been asked about.
#[tauri::command]
pub fn start_unlock(app: AppHandle) {
    app.state::<AppState>().start.store(true, Ordering::SeqCst);
}

/// No effect once an unlock is under way.
#[tauri::command]
pub fn cancel_add(app: AppHandle) {
    app.state::<AppState>().cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn use_keyboard(app: AppHandle, file: PathBuf) {
    files::use_board(&app, file);
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, on: bool) {
    let manager = app.autolaunch();
    if let Err(e) = if on { manager.enable() } else { manager.disable() } {
        tray::error(&app, &format!("自動起動を設定できませんでした: {e}"));
    }
    state::publish(&app);
}
