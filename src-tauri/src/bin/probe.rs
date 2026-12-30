//! `cargo run --bin probe`: what each Vial keyboard says about itself, printed,
//! no window. Only reads; it never starts an unlock.
//!
//! `cargo run --bin probe -- watch`: the first one's answer to 0xA3, for
//! checking a freshly flashed firmware before blaming the overlay: press a key
//! and its cell shows as `#`, hold MO(1) and `layers` gains bit 1, turn the
//! knob and `knob` flashes 1 (CCW) or 2 (CW). Ctrl+C to stop.

use hidapi::HidApi;
use hotaru_overlay_lib::{hid, vial};

fn dump() -> Result<(), String> {
    let mut api = HidApi::new().map_err(|e| e.to_string())?;
    let found = vial::list(&mut api);
    println!("{} Vial keyboard(s)", found.len());
    for f in found {
        let dev = f.open(&api)?;
        let mut board = vial::board(&dev, &f)?;
        println!("== {} uid {:016x}\n{:?}", f.product, board.uid, vial::lock(&dev)?);
        let keymap = board.read_keymap(&dev)?;
        let l = board.layout()?;
        println!("{}\n{keymap}", board.definition);
        println!("{} keys, {} encoders, {}x{}, {:?}", l.keys.len(), l.encoders.len(), l.rows, l.cols, l.bounds);
        println!("matrix fits: {}, now: {:?}", vial::matrix_fits(&l), vial::matrix(&dev, &l).map_err(|e| e.to_string())?);
    }
    Ok(())
}

fn watch() -> Result<(), String> {
    let mut api = HidApi::new().map_err(|e| e.to_string())?;
    let found = vial::list(&mut api).into_iter().next().ok_or("no Vial keyboard")?;
    let dev = found.open(&api)?;
    let l = vial::board(&dev, &found)?.layout()?;
    if l.rows > hid::MAX_ROWS || l.cols > hid::MAX_COLS {
        return Err(format!("{}x{} does not fit the 0xA3 reply", l.rows, l.cols));
    }
    println!("{}; asking every {:?}", found.product, hid::PERIOD);

    let mut last = None;
    loop {
        match hid::ask(&dev, l.rows).map_err(|e| format!("lost the keyboard: {e}"))? {
            Some(hid::Answer::Reply(r)) if last.as_ref() != Some(&r) => {
                let cells: Vec<String> = r
                    .rows
                    .iter()
                    .map(|row| (0..l.cols).map(|c| if row >> c & 1 == 1 { '#' } else { '.' }).collect())
                    .collect();
                println!(
                    "layers {:05b}  default {:05b}  knob {}  {}",
                    r.layer_state,
                    r.default_layer_state,
                    r.knob,
                    cells.join(" ")
                );
                last = Some(r);
            }
            Some(hid::Answer::Old(v)) => {
                return Err(format!("the firmware does not answer 0xA3 version {} (got {v})", hid::VER));
            }
            _ => {}
        }
        std::thread::sleep(hid::PERIOD);
    }
}

fn main() {
    let done = match std::env::args().nth(1).as_deref() {
        None => dump(),
        Some("watch") => watch(),
        Some(_) => Err("usage: probe [watch]".into()),
    };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
