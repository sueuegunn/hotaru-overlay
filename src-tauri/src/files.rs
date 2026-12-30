//! What was read out of each registered keyboard, kept on disk so it can be
//! drawn before the keyboard answers.
//!
//! Nothing about any keyboard is built in; until one is registered the overlay
//! says how to instead of drawing.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use tauri::{AppHandle, Emitter, Manager};

use crate::state::{self, AppState, Files};
use crate::vial::Board;
use crate::{keymap, layout};

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

/// The keymap file that goes with a layout file.
fn keymap_file(layout_file: &Path) -> PathBuf {
    layout_file.with_extension("layout.json")
}

/// Both files of a keyboard, or why not.
fn read_all(layout_file: Option<&Path>) -> Files {
    let Some(lp) = layout_file else {
        return Files {
            problem: Some(
                "キーボードが未登録です。\nVial 対応のキーボードを USB でつなぎ、トレイのメニュー「設定」でキーボードを追加してください。".into(),
            ),
            ..Files::default()
        };
    };
    let both = || -> Result<_, String> {
        let layout = layout::parse(&read(lp)?)?;
        let keymap = keymap::parse(&read(&keymap_file(lp))?, &layout)?;
        Ok((layout, keymap))
    };
    match both() {
        Ok((l, k)) => Files { layout: Some(l), keymap: Some(k), ..Files::default() },
        Err(e) => Files {
            problem: Some(format!(
                "登録したキーボードを読めません。トレイのメニュー「設定」でキーボードを追加し直してください。\n{}\n{e}",
                lp.display()
            )),
            ..Files::default()
        },
    }
}

/// Read the shown keyboard again and tell the pages, the tray and the HID thread.
pub fn reload(app: &AppHandle) {
    let state = app.state::<AppState>();
    let layout_file = state.settings.lock().unwrap().layout_file.clone();
    let files = read_all(layout_file.as_deref());
    let moved = state.files.lock().unwrap().layout != files.layout;
    // A pinned layer the new keymap does not have would draw nothing.
    let count = files.keymap.as_ref().map_or(0, |k| k.layers.len());
    state.debug_layer.lock().unwrap().take_if(|n| usize::from(*n) >= count);
    *state.files.lock().unwrap() = files;
    if moved {
        state.generation.fetch_add(1, Ordering::SeqCst);
    }
    let _ = app.emit("files-changed", state::shown_files(app));
    state::publish(app);
}

/// Where the files are kept, two per keyboard: `<uid>.json` and
/// `<uid>.layout.json`.
fn boards_dir(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("keyboards"))
}

pub fn is_board(app: &AppHandle, path: &Path) -> bool {
    boards_dir(app).is_some_and(|d| path.starts_with(d))
}

/// Write a file only when its content moved. Renamed into place, so going
/// away in the middle never leaves half of it.
fn update(path: &Path, text: &str) -> std::io::Result<bool> {
    if std::fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(false);
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(true)
}

/// Save what a keyboard said: its layout file, and whether anything changed.
pub fn save_board(app: &AppHandle, board: &Board, keymap: &str) -> Result<(PathBuf, bool), String> {
    let dir = boards_dir(app).ok_or("設定の置き場所がわかりません")?;
    let lp = dir.join(format!("{:016x}.json", board.uid));
    let write = || {
        std::fs::create_dir_all(&dir)?;
        Ok(update(&lp, &board.definition.to_string())? | update(&keymap_file(&lp), keymap)?)
    };
    let moved = write().map_err(|e: std::io::Error| format!("{}: {e}", dir.display()))?;
    Ok((lp, moved))
}

/// The registered keyboards: layout file and name.
pub fn boards(app: &AppHandle) -> Vec<(PathBuf, String)> {
    let Some(entries) = boards_dir(app).and_then(|d| std::fs::read_dir(d).ok()) else { return Vec::new() };
    let mut found: Vec<_> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.to_str().is_some_and(|p| p.ends_with(".json") && !p.ends_with(".layout.json")))
        .filter_map(|p| Some((layout::parse(&read(&p).ok()?).ok()?.name, p)))
        .map(|(name, p)| (p, name))
        .collect();
    found.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
    found
}

/// Draw a registered keyboard from now on, by its layout file.
pub fn use_board(app: &AppHandle, layout_file: PathBuf) {
    app.state::<AppState>().settings.lock().unwrap().layout_file = Some(layout_file);
    state::persist(app);
    reload(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_registered_says_what_to_do() {
        let f = read_all(None);
        assert!(f.layout.is_none() && f.problem.unwrap().contains("キーボードを追加"));
    }

    #[test]
    fn a_missing_file_is_named() {
        let f = read_all(Some(Path::new("no-such-keyboard.json")));
        assert!(f.problem.unwrap().contains("no-such-keyboard.json"));
    }

    #[test]
    fn the_two_files_go_together() {
        assert_eq!(keymap_file(Path::new("k/4a0d.json")), Path::new("k/4a0d.layout.json"));
    }
}
