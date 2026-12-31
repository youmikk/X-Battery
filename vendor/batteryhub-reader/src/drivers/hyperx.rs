//! HyperX Cloud III S Wireless headset over its 2.4 GHz dongle (VID 03F0, PID 06BE or 02CC); the Cloud
//! Stinger 3 Wireless (03C6) answers the same way.
//!
//! Protocol as documented by HyperX-Battery-Tray by GuacamoleGH (MIT,
//! github.com/GuacamoleGH/HyperX-Battery-Tray), hyperx-battery-logger by OZX-OG (MIT,
//! github.com/OZX-OG/hyperx-battery-logger) and HyperHeadset by Lennard Kittner (MIT,
//! github.com/LennardKittner/HyperHeadset); implemented here from those facts. The dongle's vendor
//! collection (usage page 01C0, usage 0001, 64-byte input / output report 0C) answers a battery
//! query written as an output report:
//!
//!   request  0C 02 03 01 00 06 | 00 ... (64 bytes)
//!   reply    0C 02 03 01 00 06 NN VV VV ...
//!            NN  battery level 0..100 % (above 100, e.g. FF: headset off)
//!            VV  battery voltage in mV, big-endian
//!
//! The dongle also pushes events `0D 02 03 00 EE VV` (EE 0A = charging cable, VV 01 plugged /
//! 00 unplugged; EE 0C = headset, 01 on / 00 off); one seen while waiting for the reply is used.
//! Charging cannot be queried. No reply means the headset is off (the dongle stays enumerated).
//!
//! The cable's event comes once, whenever it is put in or out, so a small thread keeps a second,
//! read-only handle open and records it (#1316). A cable put in before BatteryHub started is not known.
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};
use crate::util::{Deadline, hex4};

const VID: u16 = 0x03F0;
/// Not confirmed: its owner's listen log shows the same collection and `0D 02 03 00` events (#791).
const CLOUD_MIX_2: u16 = 0x0FAE;
const HEADER: [u8; 5] = [0x0C, 0x02, 0x03, 0x01, 0x00];
const CMD_BATTERY: u8 = 0x06;
const EVENT: [u8; 4] = [0x0D, 0x02, 0x03, 0x00];
const EV_CHARGER: u8 = 0x0A;
const EV_HEADSET: u8 = 0x0C;
const WAIT_MS: u64 = 1500;

fn model(pid: u16) -> Option<&'static str> {
    match pid {
        0x06BE | 0x02CC => Some("HyperX Cloud III S Wireless"),
        // Same exchange, confirmed on the headset by adskiykrik (issue #313).
        0x03C6 => Some("HyperX Cloud Stinger 3 Wireless"),
        CLOUD_MIX_2 => Some("HyperX Cloud MIX 2"),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    /// Battery reply: level (None = headset off) and voltage in mV (0 if not given).
    Battery(Option<i32>, i32),
    Charger(bool),
    Headset(bool),
}

/// Decodes one input report (report ID included).
pub fn decode(r: &[u8]) -> Option<Frame> {
    if r.len() >= 7 && r[..5] == HEADER && r[5] == CMD_BATTERY {
        let level = (r[6] <= 100).then_some(r[6] as i32);
        let mv = if r.len() >= 9 && level.is_some() { ((r[7] as i32) << 8) | r[8] as i32 } else { 0 };
        return Some(Frame::Battery(level, mv));
    }
    if r.len() >= 6 && r[..4] == EVENT && r[5] <= 1 {
        return match r[4] {
            EV_CHARGER => Some(Frame::Charger(r[5] == 1)),
            EV_HEADSET => Some(Frame::Headset(r[5] == 1)),
            _ => None,
        };
    }
    None
}

/// The receiver's listener: which one it is, when the driver last asked for it, and what it heard.
struct Heard {
    generation: u32,
    seen: Instant,
    charging: bool,
}

static HEARD: Mutex<Option<HashMap<String, Heard>>> = Mutex::new(None);
/// The thread ends when no read of the devices has seen the dongle for this long: longer than the
/// slowest refresh, and than a pause while nobody is there.
const STALE: Duration = Duration::from_secs(4 * 3600);

fn heard() -> MutexGuard<'static, Option<HashMap<String, Heard>>> {
    HEARD.lock().unwrap_or_else(|e| e.into_inner())
}

/// What an event says about charging: a headset that goes off is no longer known to charge.
fn charging_said(f: &Frame) -> Option<bool> {
    match f {
        Frame::Charger(on) => Some(*on),
        Frame::Headset(false) => Some(false),
        _ => None,
    }
}

fn listen(c: HidColl, generation: u32) {
    const READ_MS: u32 = 30_000;
    let mine = |all: &mut Option<HashMap<String, Heard>>, said: Option<bool>| {
        let h = all.as_mut()?.get_mut(&c.path).filter(|h| h.generation == generation && h.seen.elapsed() < STALE)?;
        h.charging = said.unwrap_or(h.charging);
        Some(())
    };
    if let Some(d) = HidDev::open_read_only(&c) {
        let mut fails = 0;
        while fails < 10 {
            let started = Instant::now();
            let report = d.read(READ_MS);
            // A timeout takes the whole READ_MS; a read that fails at once means a dead handle.
            if report.is_none() && started.elapsed() < Duration::from_millis(u64::from(READ_MS) / 2) {
                fails += 1;
                std::thread::sleep(Duration::from_millis(500));
            } else {
                fails = 0;
            }
            if mine(&mut heard(), report.and_then(|r| decode(&r)).and_then(|f| charging_said(&f))).is_none() {
                return;
            }
        }
    }
    let mut all = heard();
    if mine(&mut all, None).is_some()
        && let Some(all) = all.as_mut()
    {
        all.remove(&c.path);
    }
}

/// Whether the cable was heard going in; starts the listener when there is none.
fn charging_heard(c: &HidColl) -> bool {
    let mut all = heard();
    let all = all.get_or_insert_with(HashMap::new);
    if let Some(h) = all.get_mut(&c.path).filter(|h| h.seen.elapsed() < STALE) {
        h.seen = Instant::now();
        return h.charging;
    }
    let generation = all.get(&c.path).map_or(0, |h| h.generation.wrapping_add(1));
    let own = c.clone();
    if std::thread::Builder::new().name("hyperx listener".into()).stack_size(64 * 1024).spawn(move || listen(own, generation)).is_ok() {
        all.insert(c.path.clone(), Heard { generation, seen: Instant::now(), charging: false });
    }
    false
}

struct Reading {
    level: Option<i32>,
    mv: i32,
    charging: bool,
}

fn query(c: &HidColl) -> Option<Reading> {
    let d = HidDev::open(c)?;
    d.flush();
    let mut req = [0u8; 64];
    req[..5].copy_from_slice(&HEADER);
    req[5] = CMD_BATTERY;
    if !d.write(&req) {
        return None;
    }
    let end = Deadline::in_ms(WAIT_MS);
    let mut charging = false;
    while !end.passed() {
        let Some(f) = d.read(end.left_ms()).and_then(|r| decode(&r)) else { continue };
        match f {
            Frame::Battery(level, mv) => return Some(Reading { level, mv, charging }),
            Frame::Charger(on) => charging = on,
            Frame::Headset(false) => return Some(Reading { level: None, mv: 0, charging: false }),
            Frame::Headset(true) => {}
        }
    }
    None
}

pub fn poll(ctx: &mut PollContext) {
    for (vid, pid) in ctx.products(VID) {
        let Some(name) = model(pid) else { continue };
        let colls = ctx.find(vid, pid, |c| c.page() == 0x01C0 && c.usage() == 0x0001 && c.out_len() >= 64 && c.in_len() >= 7);
        if colls.is_empty() {
            continue;
        }
        let heard = colls.iter().any(charging_heard);
        let found = colls.iter().find_map(query);
        if pid == CLOUD_MIX_2 && !found.as_ref().is_some_and(|r| r.level.is_some()) {
            continue;
        }
        let base = DeviceStatus {
            key: format!("hyperx:{}", hex4(pid)),
            name: name.into(),
            kind: DeviceKind::Headset,
            via: "2.4 GHz dongle".into(),
            hw: Some((vid, pid)),
            grace_sec: 60,
            ..Default::default()
        };
        let s = match found {
            Some(Reading { level: Some(level), mv, charging }) => DeviceStatus { percent: level, millivolts: mv, charging: charging || heard, ..base },
            _ => DeviceStatus { connected: false, ..base },
        };
        ctx.add(s, vid, pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(head: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[..head.len()].copy_from_slice(head);
        r
    }

    #[test]
    fn battery_reply() {
        // HyperX-Battery-Tray's test frame: 71 %, 3904 mV.
        assert_eq!(decode(&report(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06, 0x47, 0x0F, 0x40])), Some(Frame::Battery(Some(71), 3904)));
        // hyperx-battery-logger's example: 90 %, 4172 mV.
        assert_eq!(decode(&report(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06, 0x5A, 0x10, 0x4C])), Some(Frame::Battery(Some(90), 4172)));
    }

    #[test]
    fn headset_off_reply() {
        assert_eq!(decode(&report(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06, 0xFF])), Some(Frame::Battery(None, 0)));
    }

    #[test]
    fn events() {
        assert_eq!(decode(&report(&[0x0D, 0x02, 0x03, 0x00, 0x0A, 0x01])), Some(Frame::Charger(true)));
        assert_eq!(decode(&report(&[0x0D, 0x02, 0x03, 0x00, 0x0C, 0x00])), Some(Frame::Headset(false)));
        assert_eq!(decode(&report(&[0x0D, 0x02, 0x03, 0x00, 0x03, 0x01])), None); // mic mute
    }

    #[test]
    fn what_is_heard_of_the_cable() {
        assert_eq!(charging_said(&Frame::Charger(true)), Some(true));
        assert_eq!(charging_said(&Frame::Charger(false)), Some(false));
        assert_eq!(charging_said(&Frame::Headset(false)), Some(false));
        assert_eq!(charging_said(&Frame::Battery(Some(50), 0)), None);
    }

    #[test]
    fn not_battery() {
        // Connection-status reply, mic reply, other report IDs, too short.
        assert_eq!(decode(&report(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x02, 0x02])), None);
        assert_eq!(decode(&report(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x04, 0x01])), None);
        assert_eq!(decode(&report(&[0x05, 0x02])), None);
        assert_eq!(decode(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06]), None);
    }
}
