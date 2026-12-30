//! Registering a Vial keyboard, and following the one that is registered.
//! Everything here runs on the HID thread. `vial` has the protocol, and the
//! two warnings that shape this file.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use crate::hid::{self, Answer, Reply};
use crate::layers::Tracker;
use crate::layout::Layout;
use crate::state::{self, AppState, Files, Link, Stage};
use crate::vial::{self, Board, Found, Lock, Sample, Unlock};
use crate::{files, keymap, tray};

/// How long another program has to be silent before we ask again.
const QUIET: Duration = Duration::from_secs(5);
const IDLE: Duration = Duration::from_millis(200);
/// How long the keys are held when it is up to us and not to Vial.
const HOLD: Duration = Duration::from_secs(2);

/// The settings window's "add a keyboard".
pub fn add(app: &AppHandle, api: &mut HidApi) {
    let state = app.state::<AppState>();
    state.start.store(false, Ordering::SeqCst);
    state.cancel.store(false, Ordering::SeqCst);
    let done = match choose(app, vial::list(api)) {
        Ok(Some(found)) => register(app, api, &found),
        Ok(None) => Ok(()),
        Err(e) => Err(e),
    };
    if let Err(e) = done {
        tray::error(app, &format!("キーボードを追加できませんでした。\n{e}"));
    }
    // A second click while this one was being dealt with.
    state.add.store(false, Ordering::SeqCst);
}

/// The app went away in the middle of an unlock, which left the keyboard
/// typing nothing. Take up where it stopped.
pub fn resume(app: &AppHandle, api: &mut HidApi) {
    if !app.state::<AppState>().settings.lock().unwrap().unlocking {
        return;
    }
    for found in vial::list(api) {
        let stuck = found.open(api).and_then(|dev| vial::lock(&dev)).is_ok_and(|l| l.in_progress);
        if stuck {
            if let Err(e) = register(app, api, &found) {
                tray::error(app, &format!("キーボードを追加できませんでした。\n{e}"));
            }
        }
    }
    set_unlocking(app, false);
}

/// With several plugged in, ask which. Unlocking them all and seeing which one
/// is held would leave the others unable to type until unplugged.
fn choose(app: &AppHandle, mut found: Vec<Found>) -> Result<Option<Found>, String> {
    if found.is_empty() {
        return Err("Vial に対応したキーボードが見つかりません。USB でつないでから、もう一度選んでください。".into());
    }
    if found.len() == 1 {
        return Ok(found.pop());
    }
    let pick = |f: &Found| {
        app.dialog()
            .message(format!("「{}」を追加しますか？", f.product))
            .title("hotaru overlay")
            .buttons(MessageDialogButtons::OkCancelCustom("追加".into(), "ほかのキーボード".into()))
            .blocking_show()
    };
    Ok(found.into_iter().find(pick))
}

/// Ends without an error when the user calls it off.
fn register(app: &AppHandle, api: &HidApi, found: &Found) -> Result<(), String> {
    let dev = found.open(api)?;
    // Read everything that can fail before the keyboard stops typing.
    let mut board = vial::board(&dev, found)?;
    let lock = vial::lock(&dev)?;
    let keymap = if lock.in_progress { None } else { Some(board.read_keymap(&dev)?) };
    if lock.unlocked {
        // Vial's app has had the keys held already.
    } else if !lock.in_progress && has_overlay(&dev, &board.layout()?) {
        if !hold(app, &dev, &board, keymap.as_deref(), &lock)? {
            return Ok(());
        }
    } else {
        if !lock.in_progress && !confirm(app, &dev, &board, keymap.as_deref(), &lock)? {
            return Ok(());
        }
        if !unlock(app, &dev, &board, keymap.as_deref(), &lock)? {
            return Ok(());
        }
        // Unlocked, any program can read the keys and rewrite the keymap. A
        // firmware with 0xA3 tells us the keys either way, so close it again.
        if has_overlay(&dev, &board.layout()?) {
            vial::lock_again(&dev)?;
        }
    }
    let keymap = board.read_keymap(&dev)?;
    let (layout_file, _) = files::save_board(app, &board, &keymap)?;
    files::use_board(app, layout_file);
    Ok(())
}

fn set_unlocking(app: &AppHandle, on: bool) {
    app.state::<AppState>().settings.lock().unwrap().unlocking = on;
    state::persist(app);
}

/// Show the keyboard with the keys to hold.
fn prompt(app: &AppHandle, board: &Board, keymap: Option<&str>, lock: &Lock, stage: Stage) -> Result<(), String> {
    let layout = board.layout()?;
    let keymap = keymap
        .and_then(|k| keymap::parse(k, &layout).ok())
        .unwrap_or(keymap::Keymap { layers: vec![Vec::new()], encoders: Vec::new() });
    let files = Files { layout: Some(layout), keymap: Some(keymap), problem: None, hold: lock.keys.clone() };
    state::set_prompt(app, Some((files, stage)));
    Ok(())
}

fn all_down(rows: &[u32], keys: &[(usize, usize)]) -> bool {
    keys.iter().all(|&(r, c)| rows.get(r).is_some_and(|bits| bits >> c & 1 == 1))
}

/// Watch for the keys through 0xA3, which needs no unlock: the keyboard goes on
/// typing, and this can stop at any time. False when called off or unplugged.
fn hold(app: &AppHandle, dev: &HidDevice, board: &Board, keymap: Option<&str>, lock: &Lock) -> Result<bool, String> {
    let rows = board.layout()?.rows;
    prompt(app, board, keymap, lock, Stage::Hold)?;
    let mut since: Option<Instant> = None;
    let done = loop {
        if app.state::<AppState>().cancel.load(Ordering::SeqCst) {
            break false;
        }
        match hid::ask(dev, rows) {
            Ok(Some(Answer::Reply(r))) => {
                let was = since.is_some();
                since = all_down(&r.rows, &lock.keys).then(|| since.unwrap_or_else(Instant::now));
                let held = since.map_or(0.0, |t| t.elapsed().as_secs_f64() / HOLD.as_secs_f64());
                if was || since.is_some() {
                    state::set_progress(app, held.min(1.0));
                }
                if held >= 1.0 {
                    break true;
                }
            }
            Ok(_) => {}
            Err(_) => break false,
        }
        std::thread::sleep(Duration::from_millis(16));
    };
    state::set_prompt(app, None);
    Ok(done)
}

/// Ask before `unlock`, the last chance to call it off. False when called off
/// or unplugged.
fn confirm(app: &AppHandle, dev: &HidDevice, board: &Board, keymap: Option<&str>, lock: &Lock) -> Result<bool, String> {
    prompt(app, board, keymap, lock, Stage::Confirm)?;
    let state = app.state::<AppState>();
    let on = |flag: &AtomicBool| flag.load(Ordering::SeqCst);
    while !on(&state.start) && !on(&state.cancel) && vial::overheard(dev).is_ok() {
        std::thread::sleep(IDLE / 4);
    }
    let go = on(&state.start) && !on(&state.cancel);
    if !go {
        state::set_prompt(app, None);
    }
    Ok(go)
}

/// Vial's own unlock. Ends only with the keyboard unlocked or unplugged
/// (false): there is no other way back to typing.
fn unlock(app: &AppHandle, dev: &HidDevice, board: &Board, keymap: Option<&str>, lock: &Lock) -> Result<bool, String> {
    prompt(app, board, keymap, lock, Stage::Unlock)?;
    set_unlocking(app, true);
    let result = loop {
        match vial::unlock_poll(dev) {
            Ok(Unlock::Done) => break Ok(true),
            Ok(Unlock::Holding(p)) => state::set_progress(app, p),
            Ok(Unlock::Idle) => {
                if let Err(e) = vial::unlock_start(dev) {
                    break Err(e);
                }
            }
            Ok(Unlock::Nothing) => {}
            Err(_) => break Ok(false),
        }
        std::thread::sleep(vial::UNLOCK_PERIOD);
    };
    state::set_prompt(app, None);
    set_unlocking(app, false);
    result
}

enum Mode {
    /// The firmware has firmware/overlay.c's 0xA3, which tells the layer too.
    Overlay,
    Matrix,
    Locked,
    TooLarge,
    /// Another program is in the middle of something.
    Busy,
}

/// Whether the firmware answers 0xA3 (firmware/overlay.c). Asked a few times:
/// an answer lost to another program's traffic must not pass for a no.
fn has_overlay(dev: &HidDevice, l: &Layout) -> bool {
    l.rows <= hid::MAX_ROWS
        && l.cols <= hid::MAX_COLS
        && (0..3).any(|_| matches!(hid::ask(dev, l.rows), Ok(Some(Answer::Reply(_)))))
}

/// Bring the saved definition and keymap up to date, and find out how the
/// keyboard can be asked.
fn check(app: &AppHandle, dev: &HidDevice, found: &Found, l: &Layout) -> Result<Mode, String> {
    let mut board = vial::board(dev, found)?;
    let mut lock = vial::lock(dev)?;
    if lock.in_progress {
        std::thread::sleep(IDLE * 3);
        if vial::overheard(dev).map_err(|e| e.to_string())? {
            return Ok(Mode::Busy);
        }
        if !unlock(app, dev, &board, None, &lock)? {
            return Err("unplugged".into());
        }
        lock = vial::lock(dev)?;
    }
    let keymap = board.read_keymap(dev)?;
    if files::save_board(app, &board, &keymap)?.1 {
        files::reload(app);
    }
    if has_overlay(dev, l) {
        return Ok(Mode::Overlay);
    }
    Ok(match lock.unlocked {
        _ if !vial::matrix_fits(l) => Mode::TooLarge,
        true => Mode::Matrix,
        false => Mode::Locked,
    })
}

/// Follow the registered keyboard until it goes away or `stale` says another
/// job is waiting.
pub fn follow(app: &AppHandle, api: &mut HidApi, l: &Layout, stale: impl Fn() -> bool) {
    let found = vial::list(api).into_iter().find(|f| f.is(l));
    if let Some((found, dev)) = found.and_then(|f| f.open(api).ok().map(|d| (f, d))) {
        // An error only ever means it is gone, or not making sense: start over.
        let _ = run(app, &dev, &found, l, stale);
    }
    state::set_board(app, Link::Down, None);
}

fn run(app: &AppHandle, dev: &HidDevice, found: &Found, l: &Layout, stale: impl Fn() -> bool) -> Result<(), String> {
    let gone = |e: hidapi::HidError| e.to_string();
    let state = app.state::<AppState>();
    let mut mode = None;
    let mut tracker = Tracker::default();
    let mut keys = Vec::new();
    let mut quiet_until: Option<Instant> = None;
    while !stale() {
        // Hidden is also how the user makes room for Vial's own app, so ask
        // nothing at all, and look at everything afresh afterwards.
        if !state.settings.lock().unwrap().enabled {
            mode = None;
            quiet_until = None;
            vial::overheard(dev).map_err(gone)?;
            std::thread::sleep(IDLE);
            continue;
        }
        if let Some(t) = quiet_until {
            if vial::overheard(dev).map_err(gone)? {
                quiet_until = Some(Instant::now() + QUIET);
            } else if Instant::now() >= t {
                quiet_until = None;
                mode = None;
            }
            std::thread::sleep(IDLE);
            continue;
        }
        let mut foreign = false;
        match &mode {
            None => {
                mode = Some(check(app, dev, found, l)?);
                tracker = Tracker::default();
                keys = state.files.lock().unwrap().keymap.as_ref().map(|k| k.layers.clone()).unwrap_or_default();
                continue;
            }
            Some(Mode::Overlay) if vial::overheard(dev).map_err(gone)? => foreign = true,
            Some(Mode::Overlay) => match hid::ask(dev, l.rows).map_err(gone)? {
                Some(Answer::Reply(r)) => state::set_board(app, Link::Up, Some(r)),
                Some(Answer::Old(_)) => mode = None,
                _ => {}
            },
            Some(Mode::Matrix) => match vial::matrix(dev, l).map_err(gone)? {
                Sample::Rows(rows) => {
                    tracker.update(&rows, l.cols, &keys, Instant::now());
                    let reply = Reply {
                        layer_state: tracker.state(),
                        default_layer_state: tracker.default_state(),
                        rows,
                        knob: 0,
                    };
                    state::set_board(app, Link::Up, Some(reply));
                }
                Sample::Foreign => foreign = true,
                Sample::Nothing => {}
            },
            Some(Mode::Busy) => foreign = true,
            Some(m @ (Mode::Locked | Mode::TooLarge)) => {
                let link = if matches!(m, Mode::Locked) { Link::Locked } else { Link::TooLarge };
                state::set_board(app, link, None);
                foreign = vial::overheard(dev).map_err(gone)?;
                std::thread::sleep(IDLE);
            }
        }
        if foreign {
            quiet_until = Some(Instant::now() + QUIET);
            state::set_board(app, Link::Up, None);
        }
        std::thread::sleep(hid::PERIOD);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_to_be_down() {
        let keys = [(0, 0), (5, 5)];
        assert!(all_down(&[1, 0, 0, 0, 0, 1 << 5 | 1], &keys));
        assert!(!all_down(&[1, 0, 0, 0, 0, 1], &keys));
        assert!(!all_down(&[1], &keys));
    }
}
