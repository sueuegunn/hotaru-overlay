//! The notification-area (macOS: menu bar) presence: show or hide, the
//! settings window, quit. The overlay window is transparent, click-through and
//! never focused, so this is the only way in.

use std::sync::Mutex;

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::state::{self, Link};
use crate::{actions, settings};

const ICON_ON: &[u8] = include_bytes!("../icons/tray-on.png");
const ICON_OFF: &[u8] = include_bytes!("../icons/tray-off.png");
const ICON_TEMPLATE: &[u8] = include_bytes!("../icons/tray-template.png");

pub struct Tray {
    icon: TrayIcon<Wry>,
    enabled: CheckMenuItem<Wry>,
    /// What the tooltip last said, so key presses do not rewrite it.
    shown: Mutex<Option<(u8, Link, bool)>>,
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let enabled = CheckMenuItem::with_id(app, "enabled", "表示", true, false, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "設定", true, None::<&str>)?;
    let quit = PredefinedMenuItem::quit(app, Some("終了"))?;
    let menu = Menu::with_items(app, &[&enabled, &settings, &quit])?;

    let builder = TrayIconBuilder::with_id("hotaru-overlay")
        .menu(&menu)
        .on_menu_event(on_menu_event);

    // macOS wants one flat black shape it can invert for the menu bar theme.
    // Windows wants a finished white icon, and carries the on/off state that
    // way because it has no menu bar title to put it in.
    let builder = if cfg!(target_os = "macos") {
        builder
            .icon(Image::from_bytes(ICON_TEMPLATE)?)
            .icon_as_template(true)
    } else {
        builder.icon(Image::from_bytes(ICON_ON)?)
    };

    let icon = builder.build(app)?;
    app.manage(Tray { icon, enabled, shown: Mutex::new(None) });
    Ok(())
}

/// Bring the menu and the icon in line with the current state.
///
/// Every menu call is carried out on the main thread anyway. Going there first
/// means no other thread waits for it while holding a lock it wants.
pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || refresh_now(&handle));
}

fn refresh_now(app: &AppHandle) {
    let Some(tray) = app.try_state::<Tray>() else {
        return; // publish() also runs during setup, before the tray exists
    };
    let s = state::snapshot(app);

    // An unlock is shown even while the overlay is off; the menu says off.
    let _ = tray.enabled.set_checked(app.state::<state::AppState>().settings.lock().unwrap().enabled);

    *tray.shown.lock().unwrap() = Some((s.layer, s.link, s.enabled));
    let link = match s.link {
        Link::Up => "",
        Link::Down => " / キーボード未接続",
        Link::Locked => " / 長押しするまでキーは光らない",
        Link::TooLarge => " / マトリクスが大きすぎてキーボードに聞けない",
    };
    let name = app.state::<state::AppState>().files.lock().unwrap().layout.as_ref().map(|l| l.name.clone());
    let name = name.filter(|n| !n.is_empty()).map(|n| format!(" [{n}]")).unwrap_or_default();
    let _ = tray.icon.set_tooltip(Some(if s.enabled {
        format!("hotaru overlay{name} - 表示中 (Layer {}){link}", s.layer)
    } else {
        format!("hotaru overlay{name} - 非表示{link}")
    }));

    // macOS only; documented as a no-op on Windows.
    let _ = tray.icon.set_title(Some(if s.enabled {
        format!("L{}", s.layer)
    } else {
        String::new()
    }));

    if !cfg!(target_os = "macos") {
        if let Ok(image) = Image::from_bytes(if s.enabled { ICON_ON } else { ICON_OFF }) {
            let _ = tray.icon.set_icon(Some(image));
        }
    }
}

/// `refresh`, but only when what the tray shows has moved. The HID thread
/// calls this on every change, and most changes are only keys going down.
pub fn refresh_if_layer_moved(app: &AppHandle) {
    let Some(tray) = app.try_state::<Tray>() else { return };
    let s = state::snapshot(app);
    if *tray.shown.lock().unwrap() != Some((s.layer, s.link, s.enabled)) {
        refresh(app);
    }
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        // Ends in a refresh, which also puts right the check mark the OS
        // flips on click by itself.
        "enabled" => {
            let enabled = app.state::<state::AppState>().settings.lock().unwrap().enabled;
            actions::set_enabled(app.clone(), !enabled);
        }
        "settings" => settings::open(app),
        _ => {}
    }
}

/// A message in a dialog of its own, since the settings window may not be open.
pub fn error(app: &AppHandle, message: &str) {
    app.dialog()
        .message(message)
        .kind(MessageDialogKind::Error)
        .title("hotaru overlay")
        .show(|_| {});
}
