//! Keycodes as Vial hands them over - raw 16-bit numbers - turned into the
//! strings VIA's save files hold, which is what the page and `layers` read.
//!
//! The numbers moved between QMK's older numbering (Vial protocol up to 5) and
//! today's (6). Whatever has no name here comes out as hex, as Vial shows it.

/// 0x00-0xA4, the USB HID usages, by number. Empty means no name.
const HID: [&str; 0xA5] = [
    "KC_NO", "KC_TRNS", "", "", "KC_A", "KC_B", "KC_C", "KC_D", "KC_E", "KC_F", "KC_G", "KC_H", "KC_I", "KC_J",
    "KC_K", "KC_L", // 0x0F
    "KC_M", "KC_N", "KC_O", "KC_P", "KC_Q", "KC_R", "KC_S", "KC_T", "KC_U", "KC_V", "KC_W", "KC_X", "KC_Y", "KC_Z",
    "KC_1", "KC_2", // 0x1F
    "KC_3", "KC_4", "KC_5", "KC_6", "KC_7", "KC_8", "KC_9", "KC_0", "KC_ENT", "KC_ESC", "KC_BSPC", "KC_TAB",
    "KC_SPC", "KC_MINS", "KC_EQL", "KC_LBRC", // 0x2F
    "KC_RBRC", "KC_BSLS", "KC_NUHS", "KC_SCLN", "KC_QUOT", "KC_GRV", "KC_COMM", "KC_DOT", "KC_SLSH", "KC_CAPS",
    "KC_F1", "KC_F2", "KC_F3", "KC_F4", "KC_F5", "KC_F6", // 0x3F
    "KC_F7", "KC_F8", "KC_F9", "KC_F10", "KC_F11", "KC_F12", "KC_PSCR", "KC_SCRL", "KC_PAUS", "KC_INS", "KC_HOME",
    "KC_PGUP", "KC_DEL", "KC_END", "KC_PGDN", "KC_RGHT", // 0x4F
    "KC_LEFT", "KC_DOWN", "KC_UP", "KC_NUM", "KC_PSLS", "KC_PAST", "KC_PMNS", "KC_PPLS", "KC_PENT", "KC_P1", "KC_P2",
    "KC_P3", "KC_P4", "KC_P5", "KC_P6", "KC_P7", // 0x5F
    "KC_P8", "KC_P9", "KC_P0", "KC_PDOT", "KC_NUBS", "KC_APP", "KC_PWR", "KC_PEQL", "KC_F13", "KC_F14", "KC_F15",
    "KC_F16", "KC_F17", "KC_F18", "KC_F19", "KC_F20", // 0x6F
    "KC_F21", "KC_F22", "KC_F23", "KC_F24", "KC_EXEC", "KC_HELP", "KC_MENU", "KC_SLCT", "KC_STOP", "KC_AGIN",
    "KC_UNDO", "KC_CUT", "KC_COPY", "KC_PSTE", "KC_FIND", "KC_MUTE", // 0x7F
    "KC_VOLU", "KC_VOLD", "KC_LCAP", "KC_LNUM", "KC_LSCR", "KC_PCMM", "", "KC_INT1", "KC_INT2", "KC_INT3", "KC_INT4",
    "KC_INT5", "", "", "", "", // 0x8F
    "KC_LNG1", "KC_LNG2", "", "", "", "", "", "", "", "", "", "", "", "", "", "", // 0x9F
    "", "", "", "", "",
];

/// 0xA5-0xBE in both numberings.
const MEDIA: [&str; 26] = [
    "KC_PWR", "KC_SLEP", "KC_WAKE", "KC_MUTE", "KC_VOLU", "KC_VOLD", "KC_MNXT", "KC_MPRV", "KC_MSTP", "KC_MPLY",
    "KC_MSEL", "KC_EJCT", "KC_MAIL", "KC_CALC", "KC_MYCM", "KC_WSCH", "KC_WHOM", "KC_WBAK", "KC_WFWD", "KC_WSTP",
    "KC_WREF", "KC_WFAV", "KC_MFFD", "KC_MRWD", "KC_BRIU", "KC_BRID",
];

const MOUSE_BUTTONS: [&str; 9] =
    ["KC_MS_U", "KC_MS_D", "KC_MS_L", "KC_MS_R", "KC_BTN1", "KC_BTN2", "KC_BTN3", "KC_BTN4", "KC_BTN5"];
const MOUSE_WHEEL: [&str; 7] = ["KC_WH_U", "KC_WH_D", "KC_WH_L", "KC_WH_R", "KC_ACL0", "KC_ACL1", "KC_ACL2"];
const MODIFIERS: [&str; 8] =
    ["KC_LCTL", "KC_LSFT", "KC_LALT", "KC_LGUI", "KC_RCTL", "KC_RSFT", "KC_RALT", "KC_RGUI"];

/// Vial's numbering from this protocol version on is today's QMK's.
const CURRENT: u32 = 6;

fn basic(code: u16, current: bool) -> Option<&'static str> {
    let c = code as usize;
    let (buttons, wheel) = if current { (0xCD, 0xD9) } else { (0xF0, 0xF9) };
    let name = match c {
        _ if c < HID.len() => HID[c],
        0xE0..=0xE7 => MODIFIERS[c - 0xE0],
        _ if (0xA5..0xA5 + MEDIA.len()).contains(&c) => MEDIA[c - 0xA5],
        _ if (buttons..buttons + 9).contains(&c) => MOUSE_BUTTONS[c - buttons],
        _ if (wheel..wheel + 7).contains(&c) => MOUSE_WHEEL[c - wheel],
        _ => "",
    };
    (!name.is_empty()).then_some(name)
}

/// The five mod bits: 1 Ctrl, 2 Shift, 4 Alt, 8 GUI, and 16 for the right hand.
fn mods(bits: u16) -> Vec<String> {
    let side = if bits & 0x10 != 0 { 'R' } else { 'L' };
    [(1, "CTL"), (2, "SFT"), (4, "ALT"), (8, "GUI")]
        .iter()
        .filter(|(b, _)| bits & b != 0)
        .map(|(_, n)| format!("{side}{n}"))
        .collect()
}

fn mod_mask(bits: u16) -> String {
    let names: Vec<_> = mods(bits).iter().map(|m| format!("MOD_{m}")).collect();
    names.join("|")
}

/// `custom` is the definition's own names for the keyboard's own keycodes.
pub fn name(code: u16, protocol: u32, custom: &[String]) -> String {
    let current = protocol >= CURRENT;
    known(code, current, custom).unwrap_or_else(|| format!("0x{code:04X}"))
}

fn known(code: u16, current: bool, custom: &[String]) -> Option<String> {
    let low = code & 0xFF;
    let inner = || basic(low, current).map(str::to_owned);
    let layer = |f: &str, n: u16| Some(format!("{f}({n})"));
    let own = |n: u16| Some(custom.get(n as usize).cloned().unwrap_or(format!("USER{n:02}")));
    match code {
        0..=0xFF => return inner(),
        // Nested one mod inside the other, Shift innermost, so that a legend
        // can still turn LSFT(KC_1) into "!".
        0x0100..=0x1FFF => {
            let mut names = mods(code >> 8);
            names.sort_by_key(|m| !m.ends_with("SFT"));
            return Some(names.iter().fold(inner()?, |kc, m| format!("{m}({kc})")));
        }
        0x4000..=0x4FFF => return Some(format!("LT({},{})", code >> 8 & 0xF, inner()?)),
        0x5700..=0x57FF => return layer("TD", low),
        _ => {}
    }
    if current {
        match code {
            0x2000..=0x3FFF => Some(format!("MT({},{})", mod_mask(code >> 8 & 0x1F), inner()?)),
            0x5000..=0x51FF => Some(format!("LM({},{})", code >> 5 & 0xF, mod_mask(code & 0x1F))),
            0x5200..=0x521F => layer("TO", code & 0x1F),
            0x5220..=0x523F => layer("MO", code & 0x1F),
            0x5240..=0x525F => layer("DF", code & 0x1F),
            0x5260..=0x527F => layer("TG", code & 0x1F),
            0x5280..=0x529F => layer("OSL", code & 0x1F),
            0x52A0..=0x52BF => Some(format!("OSM({})", mod_mask(code & 0x1F))),
            0x52C0..=0x52DF => layer("TT", code & 0x1F),
            0x52E0..=0x52FF => layer("PDF", code & 0x1F),
            0x7700..=0x77FF => Some(format!("M{low}")),
            0x7C00 => Some("QK_BOOT".into()),
            0x7C01 => Some("QK_REBOOT".into()),
            0x7C03 => Some("QK_CLEAR_EEPROM".into()),
            0x7C16 => Some("KC_GESC".into()),
            0x7C73 => Some("CW_TOGG".into()),
            0x7C77 => Some("FN_MO13".into()),
            0x7C78 => Some("FN_MO23".into()),
            0x7E00..=0x7E3F => own(code & 0x3F),
            _ => None,
        }
    } else {
        match code {
            0x6000..=0x7FFF => Some(format!("MT({},{})", mod_mask(code >> 8 & 0x1F), inner()?)),
            // The 0x10 is QMK's ON_PRESS, always set.
            0x5010..=0x501F => layer("TO", code & 0xF),
            0x5100..=0x511F => layer("MO", code & 0x1F),
            0x5200..=0x521F => layer("DF", code & 0x1F),
            0x5300..=0x531F => layer("TG", code & 0x1F),
            0x5400..=0x541F => layer("OSL", code & 0x1F),
            0x5500..=0x551F => Some(format!("OSM({})", mod_mask(code & 0x1F))),
            0x5800..=0x581F => layer("TT", code & 0x1F),
            0x5900..=0x59FF => Some(format!("LM({},{})", code >> 4 & 0xF, mod_mask(code & 0xF))),
            0x5C00 => Some("QK_BOOT".into()),
            0x5C16 => Some("KC_GESC".into()),
            0x5CDF => Some("QK_CLEAR_EEPROM".into()),
            0x5F10 => Some("FN_MO13".into()),
            0x5F11 => Some("FN_MO23".into()),
            0x5F12..=0x5F7F => Some(format!("M{}", code - 0x5F12)),
            0x5F80..=0x5FBF => own(code & 0x3F),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hid_usages_sit_at_their_numbers() {
        for (code, want) in [
            (0x04, "KC_A"),
            (0x1E, "KC_1"),
            (0x28, "KC_ENT"),
            (0x33, "KC_SCLN"),
            (0x3A, "KC_F1"),
            (0x4F, "KC_RGHT"),
            (0x58, "KC_PENT"),
            (0x64, "KC_NUBS"),
            (0x73, "KC_F24"),
            (0x87, "KC_INT1"),
            (0x8B, "KC_INT5"),
            (0x91, "KC_LNG2"),
            (0xA8, "KC_MUTE"),
            (0xAE, "KC_MPLY"),
            (0xBE, "KC_BRID"),
            (0xE7, "KC_RGUI"),
        ] {
            assert_eq!(name(code, 6, &[]), want);
            assert_eq!(name(code, 5, &[]), want);
        }
    }

    #[test]
    fn the_two_numberings() {
        for (old, new, want) in [
            (0x5101, 0x5221, "MO(1)"),
            (0x5012, 0x5202, "TO(2)"),
            (0x5303, 0x5263, "TG(3)"),
            (0x5801, 0x52C1, "TT(1)"),
            (0x6104, 0x2104, "MT(MOD_LCTL,KC_A)"),
            (0x5912, 0x5022, "LM(1,MOD_LSFT)"),
            (0x5512, 0x52B2, "OSM(MOD_RSFT)"),
            (0x5F14, 0x7702, "M2"),
            (0x5F10, 0x7C77, "FN_MO13"),
            (0xF4, 0xD1, "KC_BTN1"),
            (0x412C, 0x412C, "LT(1,KC_SPC)"),
            (0x5701, 0x5701, "TD(1)"),
        ] {
            assert_eq!(name(old, 5, &[]), want);
            assert_eq!(name(new, 6, &[]), want);
        }
    }

    #[test]
    fn mods_nest_with_shift_inside() {
        assert_eq!(name(0x021E, 6, &[]), "LSFT(KC_1)");
        assert_eq!(name(0x1204, 6, &[]), "RSFT(KC_A)");
        assert_eq!(name(0x031E, 6, &[]), "LCTL(LSFT(KC_1))");
    }

    #[test]
    fn the_keyboards_own_and_the_unknown() {
        assert_eq!(name(0x7E01, 6, &["a".into(), "Scroll".into()]), "Scroll");
        assert_eq!(name(0x7E02, 6, &[]), "USER02");
        assert_eq!(name(0x7FFF, 6, &[]), "0x7FFF");
    }
}
