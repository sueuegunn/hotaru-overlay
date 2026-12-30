//! The settings window: an ordinary window, made when asked for and gone when
//! closed. The page (settings.html) reads everything from `get_settings`,
//! again on every `settings-changed`, and changes things through `actions`.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::ManagerExt;

use crate::files;
use crate::state::{AppState, HostLayout, Position, Stage};

const LABEL: &str = "settings";

#[derive(Serialize)]
pub struct Keyboard {
    file: PathBuf,
    name: String,
    current: bool,
}

#[derive(Serialize)]
pub struct Adding {
    name: String,
    stage: Stage,
}

#[derive(Serialize)]
pub struct View {
    enabled: bool,
    opacity: f64,
    position: Position,
    host_layout: HostLayout,
    debug_layer: Option<u8>,
    /// How many layers the shown keyboard has.
    layers: usize,
    keyboards: Vec<Keyboard>,
    adding: Option<Adding>,
    autostart: bool,
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> View {
    let state = app.state::<AppState>();
    let s = state.settings.lock().unwrap().clone();
    let keyboards = files::boards(&app)
        .into_iter()
        .map(|(file, name)| Keyboard { current: s.layout_file.as_ref() == Some(&file), file, name })
        .collect();
    let debug_layer = *state.debug_layer.lock().unwrap();
    let layers = state.files.lock().unwrap().keymap.as_ref().map_or(0, |k| k.layers.len());
    let adding = state.prompt.lock().unwrap().as_ref().map(|p| Adding {
        name: p.files.layout.as_ref().map_or(String::new(), |l| l.name.clone()),
        stage: p.stage,
    });
    View {
        enabled: s.enabled,
        opacity: s.opacity,
        position: s.position,
        host_layout: s.host_layout,
        debug_layer,
        layers,
        keyboards,
        adding,
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
    }
}

/// Bring the window up, or make it. On its own thread: making a window from
/// inside an event handler hangs on Windows.
pub fn open(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(win) = app.get_webview_window(LABEL) {
            let _ = win.unminimize();
            let _ = win.set_focus();
            return;
        }
        // Windows puts a title at the left and cannot be told otherwise, so
        // there the page draws the title bar. macOS centres it by itself.
        let own_bar = cfg!(windows);
        let made = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("settings.html".into()))
            .title(format!("hotaru-overlayの設定 (v{})", app.package_info().version))
            .decorations(!own_bar)
            .inner_size(460.0, if own_bar { 602.0 } else { 570.0 })
            .min_inner_size(380.0, 320.0)
            .maximizable(false)
            .center()
            .focused(true)
            .build();
        match made {
            // The button to call off adding a keyboard goes with the window.
            Ok(win) => win.on_window_event(move |e| {
                if matches!(e, WindowEvent::Destroyed) {
                    app.state::<AppState>().cancel.store(true, Ordering::SeqCst);
                }
            }),
            Err(e) => crate::tray::error(&app, &format!("設定画面を開けませんでした: {e}")),
        }
    });
}
