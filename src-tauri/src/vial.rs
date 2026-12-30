//! Talking to a keyboard with Vial firmware.
//!
//! Vial keeps the definition - VIA's format, xz-compressed - in the keyboard,
//! and hands out the keymap over VIA's own commands, so nothing has to be
//! registered by hand. Which keys are down it tells only once unlocked, by
//! holding the keys its maker chose for about six seconds; it stays unlocked
//! until unplugged.
//!
//! Two things to know before touching this:
//! - From `unlock_start` until the unlock succeeds or the plug is pulled, the
//!   keyboard types nothing at all, and there is no command to call it off. So
//!   it is started on one keyboard at a time, and never abandoned.
//! - Replies carry no id, and every program with the keyboard open receives
//!   every reply. Vial's own app takes whatever comes next for its answer, so
//!   asking has to stop while it is in use (see `Sample::Foreign`).

use std::time::Duration;

use hidapi::{HidApi, HidDevice};
use serde_json::{json, Value};

use crate::hid::{CMD, REPORT, USAGE, USAGE_PAGE};
use crate::keycode;
use crate::layout::{self, Layout};

/// In the USB serial number of every Vial keyboard.
const SERIAL_MAGIC: &str = "vial:f64c2b3c";

const VIA_GET_VALUE: u8 = 0x02;
const VALUE_LAYOUT_OPTIONS: u8 = 0x02;
const VALUE_MATRIX: u8 = 0x03;
const VIA_LAYER_COUNT: u8 = 0x11;
const VIA_KEYMAP: u8 = 0x12;
const VIAL: u8 = 0xFE;
const GET_ID: u8 = 0x00;
const GET_SIZE: u8 = 0x01;
const GET_DEFINITION: u8 = 0x02;
const GET_ENCODER: u8 = 0x03;
const GET_UNLOCK: u8 = 0x05;
const UNLOCK_START: u8 = 0x06;
const UNLOCK_POLL: u8 = 0x07;
const LOCK: u8 = 0x08;

/// Keymap bytes in one reply.
const CHUNK: usize = 28;
/// Far above any real definition; a size beyond it is a garbled reply.
const MAX_DEFINITION: usize = 256 * 1024;
/// How often the firmware wants to see the keys held, counting down from
/// UNLOCK_COUNT. Asked again within 100ms it starts the count over.
pub const UNLOCK_PERIOD: Duration = Duration::from_millis(130);
const UNLOCK_COUNT: u8 = 50;

type Reply = [u8; REPORT];

/// A Vial keyboard that is plugged in.
#[derive(Clone)]
pub struct Found {
    path: std::ffi::CString,
    vid: u16,
    pid: u16,
    pub product: String,
}

pub fn list(api: &mut HidApi) -> Vec<Found> {
    let _ = api.refresh_devices();
    api.device_list()
        .filter(|d| d.usage_page() == USAGE_PAGE && d.usage() == USAGE)
        .filter(|d| d.serial_number().is_some_and(|s| s.to_ascii_lowercase().contains(SERIAL_MAGIC)))
        .map(|d| Found {
            path: d.path().to_owned(),
            vid: d.vendor_id(),
            pid: d.product_id(),
            product: d.product_string().unwrap_or("Vial").trim().to_owned(),
        })
        .collect()
}

impl Found {
    pub fn open(&self, api: &HidApi) -> Result<HidDevice, String> {
        api.open_path(&self.path).map_err(|e| e.to_string())
    }

    pub fn is(&self, l: &Layout) -> bool {
        (self.vid, self.pid) == (l.vid, l.pid)
    }
}

fn send(dev: &HidDevice, msg: &[u8]) -> Result<(), String> {
    let mut out = [0u8; REPORT + 1]; // the report id, then the message
    out[1..=msg.len()].copy_from_slice(msg);
    dev.write(&out).map(|_| ()).map_err(|e| e.to_string())
}

/// One question and its answer. `ours` tells the answer from a stray packet,
/// as far as the reply allows.
fn talk(dev: &HidDevice, msg: &[u8], ours: impl Fn(&Reply) -> bool) -> Result<Reply, String> {
    let mut buf = [0u8; REPORT];
    for _ in 0..5 {
        while dev.read_timeout(&mut buf, 0).map_err(|e| e.to_string())? > 0 {}
        send(dev, msg)?;
        for _ in 0..4 {
            match dev.read_timeout(&mut buf, 300).map_err(|e| e.to_string())? {
                0 => break,
                REPORT if ours(&buf) => return Ok(buf),
                _ => {}
            }
        }
    }
    Err("キーボードが答えません".into())
}

fn echoed(msg: &[u8]) -> impl Fn(&Reply) -> bool + '_ {
    move |r| r.starts_with(msg)
}

/// What the keyboard says about itself, apart from its keymap. Readable even
/// while an unlock is under way.
pub struct Board {
    pub uid: u64,
    protocol: u32,
    /// VIA's format, with the ids and the name it lacks filled in.
    pub definition: Value,
}

pub fn board(dev: &HidDevice, found: &Found) -> Result<Board, String> {
    let id = talk(dev, &[VIAL, GET_ID], |r| r[1..4] == [0; 3])?;
    let protocol = u32::from_le_bytes(id[0..4].try_into().unwrap());
    let uid = u64::from_le_bytes(id[4..12].try_into().unwrap());
    if protocol > 6 {
        return Err(format!("Vial のプロトコル {protocol} には対応していません"));
    }
    let size = talk(dev, &[VIAL, GET_SIZE], |_| true)?;
    let size = u32::from_le_bytes(size[0..4].try_into().unwrap()) as usize;
    if size == 0 || size > MAX_DEFINITION {
        return Err(format!("配置の大きさがおかしい: {size}"));
    }
    let mut xz = Vec::with_capacity(size + REPORT);
    for page in 0..size.div_ceil(REPORT) as u16 {
        let [lo, hi] = page.to_le_bytes();
        xz.extend(talk(dev, &[VIAL, GET_DEFINITION, lo, hi], |_| true)?);
    }
    xz.truncate(size);
    let mut definition = unpack(&xz)?;
    let o = definition.as_object_mut().ok_or("配置が JSON のオブジェクトではありません")?;
    o.insert("vendorId".into(), json!(format!("0x{:04X}", found.vid)));
    o.insert("productId".into(), json!(format!("0x{:04X}", found.pid)));
    if !o.get("name").is_some_and(|n| n.as_str().is_some_and(|s| !s.is_empty())) {
        o.insert("name".into(), json!(found.product));
    }
    o.insert(layout::OURS.into(), json!({ "uid": format!("{uid:016x}"), "layoutOptions": 0 }));
    Ok(Board { uid, protocol, definition })
}

fn unpack(xz: &[u8]) -> Result<Value, String> {
    let mut text = Vec::new();
    lzma_rs::xz_decompress(&mut &xz[..], &mut text).map_err(|e| format!("配置を展開できません: {e:?}"))?;
    serde_json::from_slice(&text).map_err(|e| format!("配置を読めません: {e}"))
}

impl Board {
    pub fn layout(&self) -> Result<Layout, String> {
        layout::parse(&self.definition.to_string())
    }

    /// Read the layout options and the keymap, the latter as the text of a VIA
    /// save file. The keyboard refuses both while an unlock is under way.
    pub fn read_keymap(&mut self, dev: &HidDevice) -> Result<String, String> {
        let msg = [VIA_GET_VALUE, VALUE_LAYOUT_OPTIONS];
        let r = talk(dev, &msg, echoed(&msg))?;
        self.definition[layout::OURS]["layoutOptions"] = json!(u32::from_be_bytes(r[2..6].try_into().unwrap()));
        let l = self.layout()?;

        let custom: Vec<String> = self.definition["customKeycodes"]
            .as_array()
            .map(|a| {
                let name = |(i, k): (usize, &Value)| k["shortName"].as_str().map_or(format!("USER{i:02}"), str::to_owned);
                a.iter().enumerate().map(name).collect()
            })
            .unwrap_or_default();
        let name = |hi: u8, lo: u8| keycode::name(u16::from_be_bytes([hi, lo]), self.protocol, &custom);

        let layers = talk(dev, &[VIA_LAYER_COUNT], echoed(&[VIA_LAYER_COUNT]))?[1] as usize;
        let cells = l.rows * l.cols;
        let size = layers * cells * 2;
        if layers == 0 || layers > 32 || size > 0xFFFF {
            return Err(format!("レイヤーの数がおかしい: {layers}"));
        }
        let mut bytes = Vec::with_capacity(size);
        while bytes.len() < size {
            let [hi, lo] = (bytes.len() as u16).to_be_bytes();
            let n = CHUNK.min(size - bytes.len());
            let msg = [VIA_KEYMAP, hi, lo, n as u8];
            bytes.extend(&talk(dev, &msg, echoed(&msg))?[4..4 + n]);
        }
        let keys: Vec<Vec<String>> =
            bytes.chunks(cells * 2).map(|l| l.chunks(2).map(|k| name(k[0], k[1])).collect()).collect();

        let mut encoders = Vec::new();
        for e in 0..l.encoders.iter().map(|e| e.index + 1).max().unwrap_or(0) {
            let mut each = Vec::new();
            for layer in 0..layers {
                let r = talk(dev, &[VIAL, GET_ENCODER, layer as u8, e as u8], |_| true)?;
                each.push([name(r[0], r[1]), name(r[2], r[3])]);
            }
            encoders.push(each);
        }
        let save = json!({
            "name": l.name,
            "vendorProductId": u32::from(l.vid) << 16 | u32::from(l.pid),
            "layers": keys,
            "encoders": encoders,
        });
        Ok(save.to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lock {
    pub unlocked: bool,
    pub in_progress: bool,
    /// The cells to hold.
    pub keys: Vec<(usize, usize)>,
}

fn parse_lock(r: &Reply) -> Lock {
    Lock {
        unlocked: r[0] == 1,
        in_progress: r[1] == 1,
        keys: r[2..].chunks(2).filter(|k| k[0] != 0xFF && k[1] != 0xFF).map(|k| (k[0].into(), k[1].into())).collect(),
    }
}

pub fn lock(dev: &HidDevice) -> Result<Lock, String> {
    talk(dev, &[VIAL, GET_UNLOCK], |r| r[0] <= 1 && r[1] <= 1).map(|r| parse_lock(&r))
}

/// Undo an unlock.
pub fn lock_again(dev: &HidDevice) -> Result<(), String> {
    talk(dev, &[VIAL, LOCK], echoed(&[VIAL, LOCK])).map(|_| ())
}

/// From here on the keyboard types nothing until `unlock_poll` says unlocked.
pub fn unlock_start(dev: &HidDevice) -> Result<(), String> {
    talk(dev, &[VIAL, UNLOCK_START], |_| true).map(|_| ())
}

#[derive(Debug, PartialEq)]
pub enum Unlock {
    Done,
    /// How far along, 0 to 1.
    Holding(f64),
    /// No unlock is under way: `unlock_start` has not arrived yet.
    Idle,
    Nothing,
}

/// An `Err` means the device went away.
pub fn unlock_poll(dev: &HidDevice) -> Result<Unlock, String> {
    let mut buf = [0u8; REPORT];
    while dev.read_timeout(&mut buf, 0).map_err(|e| e.to_string())? > 0 {}
    send(dev, &[VIAL, UNLOCK_POLL])?;
    let n = dev.read_timeout(&mut buf, 300).map_err(|e| e.to_string())?;
    Ok(match (n, buf) {
        (REPORT, [1, 0, ..]) => Unlock::Done,
        (REPORT, [0, 0, ..]) => Unlock::Idle,
        (REPORT, [0, 1, left, ..]) if left <= UNLOCK_COUNT => {
            Unlock::Holding(1.0 - f64::from(left) / f64::from(UNLOCK_COUNT))
        }
        _ => Unlock::Nothing,
    })
}

fn row_bytes(cols: usize) -> usize {
    cols.div_ceil(8)
}

/// Whether the matrix fits its reply; the firmware's own condition.
pub fn matrix_fits(l: &Layout) -> bool {
    l.cols <= 32 && (l.cols / 8 + 1) * l.rows <= CHUNK
}

#[derive(Debug, PartialEq)]
pub enum Sample {
    /// Bit = column, one per row.
    Rows(Vec<u32>),
    /// Another program is talking to the keyboard.
    Foreign,
    Nothing,
}

fn parse_matrix(r: &Reply, l: &Layout) -> Sample {
    if r[..2] != [VIA_GET_VALUE, VALUE_MATRIX] {
        return Sample::Foreign;
    }
    let rows = r[2..].chunks(row_bytes(l.cols)).take(l.rows);
    Sample::Rows(rows.map(|b| b.iter().fold(0, |v, b| v << 8 | u32::from(*b))).collect())
}

/// Drop what is queued; true if any of it was not an answer to `matrix` or to
/// 0xA3, the two things asked over and over.
pub fn overheard(dev: &HidDevice) -> hidapi::HidResult<bool> {
    let mut buf = [0u8; REPORT];
    let mut foreign = false;
    while dev.read_timeout(&mut buf, 0)? > 0 {
        foreign |= buf[..2] != [VIA_GET_VALUE, VALUE_MATRIX] && buf[0] != CMD;
    }
    Ok(foreign)
}

pub fn matrix(dev: &HidDevice, l: &Layout) -> hidapi::HidResult<Sample> {
    if overheard(dev)? {
        return Ok(Sample::Foreign);
    }
    let mut out = [0u8; REPORT + 1];
    out[1..3].copy_from_slice(&[VIA_GET_VALUE, VALUE_MATRIX]);
    dev.write(&out)?;
    let mut buf = [0u8; REPORT];
    Ok(match dev.read_timeout(&mut buf, 100)? {
        REPORT => parse_matrix(&buf, l),
        _ => Sample::Nothing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(rows: usize, cols: usize) -> Layout {
        layout::parse(&format!(
            r#"{{"vendorId":"0x1","productId":"0x1","matrix":{{"rows":{rows},"cols":{cols}}},"layouts":{{"keymap":[["0,0"]]}}}}"#
        ))
        .unwrap()
    }

    #[test]
    fn a_matrix_reads_high_byte_first() {
        let mut r = [0u8; REPORT];
        r[..6].copy_from_slice(&[2, 3, 0x01, 0x02, 0x00, 0x80]);
        assert_eq!(parse_matrix(&r, &layout(2, 12)), Sample::Rows(vec![0x102, 0x80]));
        assert_eq!(parse_matrix(&r, &layout(3, 6)), Sample::Rows(vec![1, 2, 0]));
        r[0] = VIA_KEYMAP;
        assert_eq!(parse_matrix(&r, &layout(3, 6)), Sample::Foreign);
    }

    #[test]
    fn the_keys_to_hold() {
        let mut r = [0xFFu8; REPORT];
        r[..6].copy_from_slice(&[0, 1, 0, 0, 3, 11]);
        assert_eq!(parse_lock(&r), Lock { unlocked: false, in_progress: true, keys: vec![(0, 0), (3, 11)] });
    }

    #[test]
    fn a_definition_unpacks() {
        let mut xz = Vec::new();
        lzma_rs::xz_compress(&mut &br#"{"name":"t"}"#[..], &mut xz).unwrap();
        assert_eq!(unpack(&xz).unwrap()["name"], "t");
        assert!(unpack(&xz[..10]).is_err());
    }
}
