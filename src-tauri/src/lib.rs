mod actions;
mod files;
mod follow;
pub mod hid;
pub mod keycode;
pub mod keymap;
mod layers;
pub mod layout;
mod overlay;
mod settings;
mod state;
mod tray;
pub mod vial;

use tauri::{AppHandle, Manager, RunEvent};

use state::{AppState, Files, StatePayload};

// The overlay page is a renderer, so these two reads are all it uses. The
// settings page has `settings::get_settings` and everything in `actions`.

#[tauri::command]
fn get_state(app: AppHandle) -> StatePayload {
    state::snapshot(&app)
}

#[tauri::command]
fn get_files(app: AppHandle) -> Files {
    state::shown_files(&app)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_files,
            settings::get_settings,
            actions::set_enabled,
            actions::set_opacity,
            actions::set_position,
            actions::set_host_layout,
            actions::set_debug_layer,
            actions::add_keyboard,
            actions::start_unlock,
            actions::cancel_add,
            actions::use_keyboard,
            actions::set_autostart,
        ])
        .setup(|app| {
            // No Dock icon on macOS - this app lives in the menu bar.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let handle = app.handle().clone();
            app.manage(AppState::new(state::load_settings(&handle)));

            overlay::configure(&handle)?;
            tray::build(&handle)?;
            files::reload(&handle);
            hid::spawn(&handle);
            // Nothing to draw yet: go straight to where a keyboard is added.
            if handle.state::<AppState>().settings.lock().unwrap().layout_file.is_none() {
                settings::open(&handle);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building hotaru overlay")
        .run(|_app, event| {
            // Nothing here closes the overlay window, so this should never
            // fire on its own - but a tray app that quits because a window
            // went away is a classic way to lose the tray icon.
            if let RunEvent::ExitRequested { code: None, api, .. } = event {
                api.prevent_exit();
            }
        });
}
