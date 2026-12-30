//! Which layer is on, worked out from the keys that are down.
//!
//! Vial's protocol tells which cells are down but not the layer, so this
//! replays what QMK does with the layer keys. It sees only the cells: a layer
//! switched by a tap dance, a combo, an encoder or the keyboard's own code goes
//! unnoticed, and one toggled on while nobody was watching starts out as off.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// QMK's default TAPPING_TERM: how long LT() is held before it is its layer.
const TAPPING_TERM: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    /// On while held: MO, LM, TT.
    Hold(u8),
    /// On while held for longer than a tap.
    HoldTap(u8),
    Toggle(u8),
    To(u8),
    Default(u8),
    OneShot(u8),
    /// FN_MO13 / FN_MO23: this layer, and layer 3 while both are held.
    Tri(u8),
}

fn action(code: &str) -> Option<Action> {
    match code {
        "FN_MO13" => return Some(Action::Tri(1)),
        "FN_MO23" => return Some(Action::Tri(2)),
        _ => {}
    }
    let (f, args) = code.strip_suffix(')')?.split_once('(')?;
    let n = args.split(',').next()?.trim().parse::<u8>().ok().filter(|n| *n < 32)?;
    Some(match f {
        "MO" | "LM" | "TT" => Action::Hold(n),
        "LT" => Action::HoldTap(n),
        "TG" => Action::Toggle(n),
        "TO" => Action::To(n),
        "DF" | "PDF" => Action::Default(n),
        "OSL" => Action::OneShot(n),
        _ => return None,
    })
}

fn transparent(code: &str) -> bool {
    matches!(code, "KC_TRNS" | "KC_TRANSPARENT" | "_______" | "")
}

#[derive(Default)]
pub struct Tracker {
    layers: u32,
    default: u8,
    /// Every cell that is down, with what it did when it went down and when.
    down: HashMap<usize, (Option<Action>, Instant)>,
    /// A one-shot layer waiting for the next key; true once that key is down.
    one_shot: Option<(u8, bool)>,
}

impl Tracker {
    pub fn state(&self) -> u32 {
        self.layers
    }

    pub fn default_state(&self) -> u32 {
        1 << self.default
    }

    fn resolve<'a>(&self, keymap: &'a [Vec<String>], cell: usize) -> &'a str {
        let on = self.layers | self.default_state() | 1;
        (0..keymap.len().min(32))
            .rev()
            .filter(|l| on & 1 << l != 0)
            .filter_map(|l| keymap[l].get(cell))
            .map(String::as_str)
            .find(|c| !transparent(c))
            .unwrap_or("KC_NO")
    }

    fn tri(&mut self) {
        let held = |n| self.down.values().any(|(a, _)| *a == Some(Action::Tri(n)));
        if held(1) && held(2) {
            self.layers |= 1 << 3;
        } else {
            self.layers &= !(1 << 3);
        }
    }

    /// Fold in the cells that are down now.
    pub fn update(&mut self, rows: &[u32], cols: usize, keymap: &[Vec<String>], now: Instant) {
        let is_down = |cell: usize| rows.get(cell / cols).is_some_and(|r| r >> (cell % cols) & 1 == 1);

        let released: Vec<usize> = self.down.keys().copied().filter(|c| !is_down(*c)).collect();
        for cell in released {
            let Some((act, _)) = self.down.remove(&cell) else { continue };
            match act {
                Some(Action::Hold(n) | Action::HoldTap(n)) => self.layers &= !(1 << n),
                Some(Action::Tri(n)) => {
                    self.layers &= !(1 << n);
                    self.tri();
                }
                // Held while another key was used, it was a plain MO().
                Some(Action::OneShot(n)) if self.one_shot != Some((n, false)) => self.layers &= !(1 << n),
                _ => {}
            }
            // The key the one-shot layer was for is up again.
            if let Some((n, true)) = self.one_shot {
                let held = self.down.values().any(|(a, _)| *a == Some(Action::OneShot(n)));
                if !held && !matches!(act, Some(Action::OneShot(_))) {
                    self.layers &= !(1 << n);
                    self.one_shot = None;
                }
            }
        }

        for (act, since) in self.down.values() {
            if let Some(Action::HoldTap(n)) = act {
                if now.duration_since(*since) >= TAPPING_TERM {
                    self.layers |= 1 << n;
                }
            }
        }

        for cell in 0..rows.len() * cols {
            if !is_down(cell) || self.down.contains_key(&cell) {
                continue;
            }
            let act = action(self.resolve(keymap, cell));
            self.down.insert(cell, (act, now));
            match act {
                Some(Action::Hold(n)) => self.layers |= 1 << n,
                Some(Action::Toggle(n)) => self.layers ^= 1 << n,
                Some(Action::To(n)) => self.layers = 1 << n,
                Some(Action::Default(n)) => self.default = n,
                Some(Action::OneShot(n)) => {
                    self.layers |= 1 << n;
                    self.one_shot = Some((n, false));
                }
                Some(Action::Tri(n)) => {
                    self.layers |= 1 << n;
                    self.tri();
                }
                Some(Action::HoldTap(_)) | None => {
                    if let Some((_, used)) = &mut self.one_shot {
                        *used = true;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One row of four cells; layer 0 is `keys`, the rest are transparent.
    struct Board {
        t: Tracker,
        keymap: Vec<Vec<String>>,
        start: Instant,
    }

    impl Board {
        fn new(keys: [&str; 4]) -> Self {
            let mut keymap = vec![vec!["KC_TRNS".to_string(); 4]; 4];
            keymap[0] = keys.map(String::from).to_vec();
            Board { t: Tracker::default(), keymap, start: Instant::now() }
        }

        fn at(&mut self, ms: u64, down: u32) -> u32 {
            self.t.update(&[down], 4, &self.keymap, self.start + Duration::from_millis(ms));
            self.t.state()
        }
    }

    #[test]
    fn mo_is_on_while_held() {
        let mut b = Board::new(["MO(1)", "KC_A", "KC_B", "KC_C"]);
        assert_eq!(b.at(0, 0b0001), 0b10);
        assert_eq!(b.at(10, 0b0011), 0b10);
        assert_eq!(b.at(20, 0b0010), 0);
    }

    #[test]
    fn a_key_keeps_what_it_was_when_pressed() {
        // MO(2) sits on layer 1 only; letting MO(1) go first must not lose its release.
        let mut b = Board::new(["MO(1)", "KC_A", "KC_B", "KC_C"]);
        b.keymap[1][1] = "MO(2)".into();
        b.at(0, 0b0001);
        assert_eq!(b.at(10, 0b0011), 0b110);
        assert_eq!(b.at(20, 0b0010), 0b100);
        assert_eq!(b.at(30, 0), 0);
    }

    #[test]
    fn lt_needs_holding() {
        let mut b = Board::new(["LT(1,KC_SPC)", "KC_A", "KC_B", "KC_C"]);
        assert_eq!(b.at(0, 1), 0);
        assert_eq!(b.at(100, 0), 0);
        assert_eq!(b.at(200, 1), 0);
        assert_eq!(b.at(401, 1), 0b10);
        assert_eq!(b.at(500, 0), 0);
    }

    #[test]
    fn toggles_to_and_default() {
        let mut b = Board::new(["TG(1)", "TO(2)", "DF(3)", "KC_C"]);
        b.at(0, 0b0001);
        assert_eq!(b.at(10, 0), 0b10);
        assert_eq!(b.at(20, 0b0010), 0b100);
        assert_eq!(b.at(30, 0), 0b100);
        b.at(40, 0b0100);
        assert_eq!(b.t.default_state(), 0b1000);
    }

    #[test]
    fn a_one_shot_layer_ends_with_the_next_key() {
        let mut b = Board::new(["OSL(1)", "KC_A", "KC_B", "KC_C"]);
        b.at(0, 0b0001);
        assert_eq!(b.at(10, 0), 0b10);
        assert_eq!(b.at(20, 0b0010), 0b10);
        assert_eq!(b.at(30, 0), 0);
        // Held through the next key it is MO().
        b.at(40, 0b0001);
        b.at(50, 0b0011);
        assert_eq!(b.at(60, 0b0001), 0b10);
        assert_eq!(b.at(70, 0), 0);
    }

    #[test]
    fn both_fn_keys_make_layer_3() {
        let mut b = Board::new(["FN_MO13", "FN_MO23", "KC_B", "KC_C"]);
        assert_eq!(b.at(0, 0b01), 0b0010);
        assert_eq!(b.at(10, 0b11), 0b1110);
        assert_eq!(b.at(20, 0b10), 0b0100);
        assert_eq!(b.at(30, 0), 0);
    }
}
