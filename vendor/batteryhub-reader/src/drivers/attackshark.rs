//! Attack Shark mice (X1, X11 and others) on the Xenta 2.4 GHz receiver (VID 1D57, PID FA60), and
//! Delux M900 Pro / Inphic IN10 mice on its "KP 8K" sibling (PID FA65, see below).
//!
//! Protocol from Attack Shark Battery KDE by Gabriel Marques Ferrarezi (MIT,
//! gitlab.com/gabriel17166/Attack-Shark-Battery-KDE) and its Windows port
//! attackshark-battery-windows by daeoxide (MIT, github.com/daeoxide/attackshark-battery-windows).
//! The receiver's interface 2 (on Windows the collection with usage page 000A, 5-byte input)
//! pushes a frame about every 2 s on its own; nothing has to be sent:
//!
//!   03 MM 40 ST NN
//!   03     report ID
//!   MM     model marker, differs per mouse (E5, 55 on the X11, ...): not checked
//!   40     battery frame
//!   ST     01 on battery, 02 on power (not charging), 03 charging
//!   NN     battery level 0..100 % (frozen and approximate while on power)
//!
//! Link-blink frames (`03 MM 01 00 00`) are not battery frames. Right after the link comes up the
//! mouse may send one `03 MM 40 01 64` (100 %) that is wrong, so a frame counts only once the same
//! state and level were seen twice in a row. No frame within the timeout means the mouse is off
//! (the receiver stays enumerated). With the cable plugged in, the receiver goes silent.
//!
//! The same receiver family's 1D57:FA65 ("KP 8K") carries the Delux M900 Pro and Inphic IN10 mice
//! with the same frames. Delux M900 Pro: event 40 (model 3D / 30) as documented by
//! omarchy-delux-m900 (MIT, github.com/AeonArcHQ/omarchy-delux-m900, docs/re/findings.md, read off
//! DELUX.exe and real frames), event 41 (model 50) captured from hardware by the original C++
//! BatteryHub (GPL-3.0, src/drivers/misc_mice.cpp); Inphic model 73 / 74 from the original's
//! docs/inphic.md (Inphic HUB's model table). On FA65 state 02 means fully charged (100 %), 03
//! charging with the last measured level frozen. Event 41 is also sent by the Attack Shark V6.
//!
//! Model bytes on FA60, from the original's model table (misc_mice.cpp): 55 X11, 4E X3 Max, E5 V3
//! Pro, 24 V6, 0E G3 Pro, and 10 for the X6 / R1, which reports its level in tens (0..10:
//! `03 10 40 01 09` is 90 %, issue #8). 47 is the IO Nova SE on its dongle (`03 47 40 01 64`, USB
//! capture in #172). The DELL MS420DS (USB product string "MS420DS") also uses 1D57:FA60 with
//! model byte 00 and reports its level in tens (0..10: `03 00 40 01 0A` is 100 %).
//!
//! On its USB cable the IO Nova SE is 1D57:2015 and sends the same frames itself, on interface 2
//! (the same 000A:0000 collection, report 03) every 2 s: `03 47 40 03 64` while charging (USB
//! capture with the dongle unplugged, #172).
//!
//! The Attack Shark G3 Pro uses `1D57:FA60` with model byte `0E` (direct 0..100 % level, ~4 s
//! cadence) and `1D57:212C` on its USB cable (`03 0E 40 03 NN` every ~2 s). Its level byte stays
//! frozen while charging on the cable, so no percentage is shown until unplugged.
// GM3323D shares this receiver; its exact status collection is decoded on this
// same read-only handle. An explicit DELL product string takes precedence.
use super::gm3323d;
use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};
use crate::util::hex4;

const VID: u16 = 0x1D57;
const RECEIVER: u16 = 0xFA60;
/// Delux / Inphic "KP 8K" receiver.
const RECEIVER_8K: u16 = 0xFA65;
/// IO Nova SE on its USB cable.
const CABLE_NOVA: u16 = 0x2015;
/// Attack Shark G3 Pro on its USB cable.
const CABLE_G3_PRO: u16 = 0x212C;

fn is_cable(pid: u16) -> bool {
    matches!(pid, CABLE_NOVA | CABLE_G3_PRO)
}
const ON_BATTERY: u8 = 0x01;
const ON_POWER: u8 = 0x02;
const CHARGING: u8 = 0x03;
/// Attack Shark X6 / R1: the level byte counts in tens (0..10).
const TENS_MODEL: u8 = 0x10;
/// ARDOR GAMING Fury V2: its frames carry model byte 00.
const FURY_MODEL: u8 = 0x00;
/// The Fury V2 itself on its USB cable: it sends nothing there and its receiver falls silent (the
/// owner's capture, #1302), so being there is what says it charges. The second id is what #1302 gave.
const FURY_CABLES: [(u16, u16); 2] = [(VID, 0xFA61), FURY_CABLE];
const FURY_CABLE: (u16, u16) = (0x1EA7, 0xFA17);
/// The Fury V2's last level over its receiver.
static FURY_LEVEL: std::sync::Mutex<Option<i32>> = std::sync::Mutex::new(None);
/// No frame heard, so no model byte.
const NO_MODEL: u8 = 0xFF;
/// Frames come about every 2 s; two matching ones are needed.
const WAIT_MS: u64 = 5500;

/// Decodes one input report (report ID included): Some((level, state)).
pub fn decode(r: &[u8]) -> Option<(i32, u8)> {
    // ARDOR GAMING Fury V2: `03 00 40 T3 NN`, T = quarter tier 1 / 3 / 7 / F, NN not the level
    // (captures in github.com/fuyue521/Wireless-Device-Battery-Monitor-CN, docs/ardor_fury_v2.md).
    // Another unit sends F7 at 100 % (Discord report, 03 00 40 F7 0A), so the low half may be 7.
    // The low half is not part of the tier and may differ after charging (#792), so any is taken; a
    // state byte (01..03) never reaches 10.
    if let &[0x03, FURY_MODEL, 0x40, tier @ 0x10..=0xFF, _, ..] = r {
        let percent = match tier >> 4 {
            0x1 => 25,
            0x3 => 50,
            0x7 => 75,
            0xF => 100,
            _ => return None,
        };
        return Some((percent, ON_BATTERY));
    }
    if r.len() < 5 || r[0] != 0x03 || (r[2] != 0x40 && r[2] != 0x41) || r[4] > 100 {
        return None;
    }
    Some((r[4] as i32, r[3]))
}

/// Name for a receiver and the model byte (byte 1) of its frames.
pub fn model_name(pid: u16, model: u8) -> &'static str {
    match (pid, model) {
        (RECEIVER_8K, 0x30 | 0x3D | 0x50) => "Delux M900 Pro",
        (RECEIVER_8K, 0x73) => "Inphic IN10R MAX",
        (RECEIVER_8K, 0x74) => "Inphic IN10 MAX",
        (RECEIVER_8K, _) => "Wireless mouse",
        (_, 0x55) => "Attack Shark X11",
        // BatteryTray's Xenta table, as the original C++ BatteryHub 1.1.3 lists them.
        (_, 0x07) => "Attack Shark X11 SE",
        (_, 0xBE) => "Attack Shark X11 Pro",
        (_, 0x02) => "Attack Shark X8 SE",
        (_, 0x06) => "Attack Shark X8 Plus",
        (_, 0x08) => "Attack Shark X8 Pro",
        (_, 0x0E) => "Attack Shark G3 Pro",
        (_, 0x4E) => "Attack Shark X3 Max",
        (_, 0xE5) => "Attack Shark V3 Pro",
        (_, 0x24) => "Attack Shark V6",
        (_, TENS_MODEL) => "Attack Shark X6 / R1",
        (_, 0x47) => "IO Nova SE",
        (_, FURY_MODEL) => "ARDOR GAMING Fury V2",
        (CABLE_G3_PRO, _) => "Attack Shark G3 Pro",
        _ => "Attack Shark mouse",
    }
}

/// Whether the receiver's USB product string identifies the DELL MS420DS mouse.
fn is_ms420ds(product: &str) -> bool {
    product.trim().eq_ignore_ascii_case("MS420DS")
}

/// Display name for a receiver, frame model byte, and USB product string.
pub fn display_name(pid: u16, model: u8, product: &str) -> &'static str {
    if pid == RECEIVER && is_ms420ds(product) { "DELL MS420DS" } else { model_name(pid, model) }
}

/// The level in percent for a frame's level byte: the X6 / R1 and DELL MS420DS on FA60 count in tens.
pub fn percent(pid: u16, model: u8, level: i32) -> i32 {
    percent_for(pid, model, "", level)
}

pub fn percent_for(pid: u16, model: u8, product: &str, level: i32) -> i32 {
    let tens = pid == RECEIVER && (model == TENS_MODEL || is_ms420ds(product));
    if tens && level <= 10 { level * 10 } else { level }
}

/// Picks the reading from the frames seen during one poll: the first one confirmed by an equal
/// frame right after it, else the last one (unless it is the lone 100 % reconnect frame).
pub fn pick(frames: &[(i32, u8)]) -> Option<(i32, u8)> {
    if let Some(w) = frames.windows(2).find(|w| w[0] == w[1]) {
        return Some(w[0]);
    }
    match frames.last() {
        Some(&(100, ON_BATTERY)) if frames.len() == 1 => None,
        other => other.copied(),
    }
}

fn base(pid: u16, model: Option<u8>, product: &str) -> DeviceStatus {
    DeviceStatus {
        key: format!("attackshark:{}", hex4(pid)),
        name: display_name(pid, model.unwrap_or(NO_MODEL), product).into(),
        kind: DeviceKind::Mouse,
        via: if is_cable(pid) { "USB cable" } else { "2.4 GHz receiver" }.into(),
        hw: Some((VID, pid)),
        grace_sec: 60,
        ..Default::default()
    }
}

fn read_frames(d: &HidDev, product: &str) -> Option<DeviceStatus> {
    read_reports(d.coll(), product, |left| d.read(left))
}

fn read_reports(coll: &HidColl, product: &str, mut read: impl FnMut(u32) -> Option<Vec<u8>>) -> Option<DeviceStatus> {
    let pid = coll.pid;
    let end = crate::util::Deadline::in_ms(WAIT_MS);
    let mut frames = Vec::new();
    let mut model = 0;
    loop {
        let left = end.left_ms();
        if left == 0 {
            return pick(&frames).and_then(|f| status_for(pid, product, Some((f, model))));
        }
        let Some(r) = read(left) else { continue };
        if !is_ms420ds(product)
            && let Some(status) = gm3323d::decode_for(coll, product, &r)
        {
            return Some(status); // One valid GM heartbeat, including 0% / 100%.
        }
        if let Some(f) = decode(&r) {
            model = r[1];
            if frames.last() == Some(&f) {
                return status_for(pid, product, Some((f, model))); // confirmed
            }
            frames.push(f);
        }
    }
}

fn status_for(pid: u16, product: &str, found: Option<((i32, u8), u8)>) -> Option<DeviceStatus> {
    match found {
        // KP 8K receiver: state 02 is "fully charged", shown as 100 %.
        Some(((_, ON_POWER), model)) if pid == RECEIVER_8K => {
            Some(DeviceStatus { percent: 100, full: true, charging: true, detail: "fully charged".into(), ..base(pid, Some(model), product) })
        }
        // G3 Pro's wired cable freezes its level byte while charging, so omit the percentage.
        Some(((_, CHARGING), model)) if pid == CABLE_G3_PRO => {
            Some(DeviceStatus { percent: -1, level_text: "Charging".into(), charging: true, detail: "charging".into(), ..base(pid, Some(model), product) })
        }
        Some(((level, state), model)) => Some(DeviceStatus {
            percent: percent_for(pid, model, product, level),
            charging: state == CHARGING,
            detail: match state {
                ON_BATTERY => String::new(),
                ON_POWER => "on power".into(),
                CHARGING => "charging".into(),
                other => format!("state {other:02X}"),
            },
            ..base(pid, Some(model), product)
        }),
        // A cable with no frames is not a mouse that is off: leave it out.
        None if is_cable(pid) => None,
        None => Some(DeviceStatus { connected: false, ..base(pid, None, product) }),
    }
}

/// The Fury V2 charging on `cable`, with its last level. FA61 is other mice's too: only once a Fury was heard.
fn fury_on_cable(cable: (u16, u16), last: Option<i32>) -> Option<DeviceStatus> {
    (last.is_some() || cable == FURY_CABLE).then(|| DeviceStatus {
        percent: last.unwrap_or(-1),
        level_text: if last.is_none() { "Charging".into() } else { String::new() },
        charging: true,
        detail: "charging".into(),
        via: "USB cable".into(),
        ..base(RECEIVER, Some(FURY_MODEL), "")
    })
}

/// Only a freshly identified Fury may seed its cable reading. GM3323D and
/// MS420DS share model byte 00 but must never make an unrelated FA61 charge.
fn fury_level(pid: u16, status: &DeviceStatus) -> Option<i32> {
    (pid == RECEIVER && status.name == "ARDOR GAMING Fury V2" && !status.awaiting_report).then_some(status.percent)
}

pub fn poll(ctx: &mut PollContext) {
    // Quick reads can contain only an unrelated receiver.
    if ctx.colls.iter().any(|c| (c.vid, c.pid) == (VID, RECEIVER)) {
        gm3323d::retain_present(&ctx.colls);
    }
    let level = *FURY_LEVEL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((cable, mut s)) = FURY_CABLES.into_iter().filter(|c| ctx.products(c.0).contains(c)).find_map(|c| fury_on_cable(c, level).map(|s| (c, s))) {
        s.hw = Some(cable);
        ctx.add(s, cable.0, cable.1);
        ctx.claim(VID, RECEIVER);
    }
    for (vid, pid) in ctx.products(VID) {
        if ctx.is_claimed(vid, pid) {
            continue;
        }
        if pid != RECEIVER && pid != RECEIVER_8K && !is_cable(pid) && pid != 0xFA61 {
            continue;
        }
        // The battery collection: page 000A (or a vendor page) with a 5-byte input report.
        let mut colls = ctx.find(vid, pid, |c| (c.page() == 0x000A || c.page() >= 0xFF00) && c.in_len() >= 5);
        if colls.is_empty() {
            continue;
        }
        colls.sort_by_key(|c| c.page() != 0x000A); // the status collection first
        let mut product = crate::hid::product_string(&colls[0]);
        let mut found = None;
        for c in &colls {
            let Some(d) = HidDev::open_read_only(c) else { continue };
            product = crate::hid::product_string(c);
            if is_ms420ds(&product) {
                gm3323d::remember(c, &base(pid, None, &product));
            }
            found = read_frames(&d, &product);
            if let Some(status) = &found {
                gm3323d::remember(c, status);
                break;
            }
        }
        if let Some(level) = found.as_ref().and_then(|s| fury_level(pid, s)) {
            *FURY_LEVEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(level);
        }
        let Some(s) = found.or_else(|| gm3323d::pending(&colls)).or_else(|| status_for(pid, &product, None)) else { continue };
        ctx.add(s, vid, pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gm3323d_heartbeat_preserves_upstream_models_and_cable_rules() {
        let coll = HidColl { vid: VID, pid: RECEIVER, usage_page: 0x000A, input_len: 5, ..Default::default() };
        for (level, percent) in [(0, 0), (7, 70), (10, 100)] {
            let mut reports = [vec![3, 0, 1, 0, 0], vec![3, 0, 0x40, 1, level]].into_iter();
            let status = read_reports(&coll, "", |_| Some(reports.next().expect("one valid GM heartbeat"))).unwrap();
            assert_eq!((status.name.as_str(), status.percent), (gm3323d::NAME, percent));
            assert_eq!(status.key, base(RECEIVER, None, "").key);
            assert_eq!(fury_level(RECEIVER, &status), None);
        }
        for (product, frame, name, percent, fury) in [
            ("GM3323D", [3, 1, 0x40, 1, 10], gm3323d::NAME, 100, None),
            ("GM3323D", [3, 1, 0x40, 3, 9], gm3323d::NAME, 90, None),
            ("GM3323D", [3, 0, 0x40, 1, 9], gm3323d::NAME, 90, None),
            ("MS420DS", [3, 0, 0x40, 1, 7], "DELL MS420DS", 70, None),
            (" ms420ds ", [3, 0, 0x40, 1, 10], "DELL MS420DS", 100, None),
            ("", [3, 0, 0x40, 0x73, 8], "ARDOR GAMING Fury V2", 75, Some(75)),
            ("", [3, 0x10, 0x40, 1, 9], "Attack Shark X6 / R1", 90, None),
            ("", [3, 0x55, 0x40, 1, 73], "Attack Shark X11", 73, None),
            ("", [3, 0x0E, 0x40, 1, 79], "Attack Shark G3 Pro", 79, None),
        ] {
            let mut reports = [frame.to_vec(), frame.to_vec()].into_iter();
            let status = read_reports(&coll, product, |_| Some(reports.next().expect("two matching reports"))).unwrap();
            assert_eq!((status.name.as_str(), status.percent), (name, percent));
            assert_eq!(fury_level(RECEIVER, &status), fury);
        }
        let coll_8k = HidColl { pid: RECEIVER_8K, ..coll.clone() };
        let status = read_reports(&coll_8k, "", |_| Some(vec![3, 0x3D, 0x40, 2, 70])).unwrap();
        assert_eq!((status.name.as_str(), status.percent, status.full), ("Delux M900 Pro", 100, true));
        let cable = HidColl { pid: CABLE_G3_PRO, ..coll };
        let status = read_reports(&cable, "", |_| Some(vec![3, 0x0E, 0x40, 3, 81])).unwrap();
        assert_eq!((status.name.as_str(), status.percent, status.charging), ("Attack Shark G3 Pro", -1, true));
        assert_eq!(status.level_text, "Charging");
    }

    #[test]
    fn any_model_marker() {
        assert_eq!(decode(&[0x03, 0xE5, 0x40, 0x01, 0x4B]), Some((75, ON_BATTERY)));
        assert_eq!(decode(&[0x03, 0x55, 0x40, 0x03, 0x32]), Some((50, CHARGING)));
        assert_eq!(decode(&[0x03, 0x00, 0x40, 0x02, 0x50]), Some((80, ON_POWER)));
    }

    #[test]
    fn delux_and_inphic_frames() {
        // omarchy-delux-m900 findings.md: with the cable / without it.
        assert_eq!(decode(&[0x03, 0x3D, 0x40, 0x03, 0x46]), Some((70, CHARGING)));
        assert_eq!(decode(&[0x03, 0x3D, 0x40, 0x01, 0x4D]), Some((77, ON_BATTERY)));
        // Event 41 (M900 Pro model 50, Inphic, Attack Shark V6).
        assert_eq!(decode(&[0x03, 0x73, 0x41, 0x01, 0x64]), Some((100, ON_BATTERY)));
        assert_eq!(decode(&[0x03, 0x50, 0x41, 0x01, 0x3C]), Some((60, ON_BATTERY)));
        assert_eq!(decode(&[0x03, 0x3D, 0x50, 0x00, 0x06]), None); // command ACK, not power
        assert_eq!(model_name(RECEIVER_8K, 0x3D), "Delux M900 Pro");
        assert_eq!(model_name(RECEIVER_8K, 0x50), "Delux M900 Pro");
        assert_eq!(model_name(RECEIVER_8K, 0x73), "Inphic IN10R MAX");
        assert_eq!(model_name(RECEIVER_8K, 0x99), "Wireless mouse");
        assert_eq!(model_name(RECEIVER, 0x3D), "Attack Shark mouse");
    }

    #[test]
    fn a_fury_v2_on_its_cable_charges() {
        let s = fury_on_cable((VID, 0xFA61), Some(75)).unwrap();
        assert_eq!((s.percent, s.charging, s.key.as_str()), (75, true, "attackshark:FA60"));
        // Another mouse may have this id: nothing is said until a Fury was heard.
        assert!(fury_on_cable((VID, 0xFA61), None).is_none());
        assert_eq!(fury_on_cable(FURY_CABLE, None).map(|s| s.percent), Some(-1));
    }

    #[test]
    fn fury_v2_tiers() {
        assert_eq!(decode(&[0x03, 0x00, 0x40, 0x33, 0x07]), Some((50, ON_BATTERY)));
        assert_eq!(decode(&[0x03, 0x00, 0x40, 0x73, 0x08]), Some((75, ON_BATTERY)));
        assert_eq!(decode(&[0x03, 0x00, 0x40, 0x13, 0x01]).map(|f| f.0), Some(25));
        assert_eq!(decode(&[0x03, 0x00, 0x40, 0xF3, 0x0A]).map(|f| f.0), Some(100));
        assert_eq!(decode(&[0x03, 0x00, 0x40, 0xF7, 0x0A]), Some((100, ON_BATTERY)));
        // Another low half is still a tier, never NN as the level; an unknown tier is no reading.
        assert_eq!(decode(&[0x03, 0x00, 0x40, 0xF1, 0x0A]), Some((100, ON_BATTERY)));
        assert_eq!(decode(&[0x03, 0x00, 0x40, 0x53, 0x0A]), None);
        // Another model, or an ordinary charging frame, is read as before.
        assert_eq!(decode(&[0x03, 0x55, 0x40, 0x33, 0x07]), Some((7, 0x33)));
        assert_eq!(decode(&[0x03, 0x00, 0x40, 0x03, 0x32]), Some((50, CHARGING)));
        assert_eq!(model_name(RECEIVER, FURY_MODEL), "ARDOR GAMING Fury V2");
        assert_eq!(base(RECEIVER, None, "").name, "Attack Shark mouse");
    }

    #[test]
    fn dell_ms420ds_counts_in_tens() {
        let (level, state) = decode(&[0x03, 0x00, 0x40, 0x01, 0x0A]).unwrap();
        assert_eq!(state, ON_BATTERY);
        assert_eq!(percent_for(RECEIVER, 0x00, "MS420DS", level), 100);
        assert_eq!(percent_for(RECEIVER, 0x00, "MS420DS", 9), 90);
        assert_eq!(percent_for(RECEIVER, 0x00, "MS420DS", 1), 10);
        assert_eq!(percent_for(RECEIVER, 0x00, "", level), 10);
        assert_eq!(display_name(RECEIVER, 0x00, "MS420DS"), "DELL MS420DS");
        assert_eq!(base(RECEIVER, None, "MS420DS").name, "DELL MS420DS");
        assert_eq!(display_name(RECEIVER, 0x00, ""), "ARDOR GAMING Fury V2");
    }

    #[test]
    fn x6_counts_in_tens() {
        // Issue #8: an X6 at 100 % sends 03 10 40 01 09 (the top tier).
        let (level, _) = decode(&[0x03, 0x10, 0x40, 0x01, 0x09]).unwrap();
        assert_eq!(percent(RECEIVER, 0x10, level), 90);
        assert_eq!(percent(RECEIVER, 0x10, 10), 100);
        assert_eq!(percent(RECEIVER, 0x47, 100), 100);
        assert_eq!(percent(RECEIVER_8K, 0x10, 9), 9);
        assert_eq!(model_name(RECEIVER, 0x10), "Attack Shark X6 / R1");
        assert_eq!(model_name(RECEIVER, 0x47), "IO Nova SE");
    }

    #[test]
    fn nova_se_on_its_cable() {
        // #172, 1D57:2015 with the dongle unplugged.
        assert_eq!(decode(&[0x03, 0x47, 0x40, 0x03, 0x64]), Some((100, CHARGING)));
        assert_eq!(model_name(CABLE_NOVA, 0x47), "IO Nova SE");
        assert_eq!(percent(CABLE_NOVA, 0x47, 100), 100);
        assert_eq!(base(CABLE_NOVA, Some(0x47), "").via, "USB cable");
    }

    #[test]
    fn g3_pro_receiver_and_cable() {
        assert_eq!(decode(&[0x03, 0x0E, 0x40, 0x01, 0x4F]), Some((79, ON_BATTERY)));
        assert_eq!(decode(&[0x03, 0x0E, 0x40, 0x03, 0x51]), Some((81, CHARGING)));
        assert_eq!(model_name(RECEIVER, 0x0E), "Attack Shark G3 Pro");
        assert_eq!(model_name(CABLE_G3_PRO, 0x0E), "Attack Shark G3 Pro");
        assert_eq!(percent(RECEIVER, 0x0E, 79), 79);

        let rx = status_for(RECEIVER, "", Some(((79, ON_BATTERY), 0x0E))).unwrap();
        assert_eq!(rx.name, "Attack Shark G3 Pro");
        assert_eq!(rx.via, "2.4 GHz receiver");
        assert_eq!(rx.percent, 79);
        assert!(!rx.charging);

        let wired = status_for(CABLE_G3_PRO, "", Some(((81, CHARGING), 0x0E))).unwrap();
        assert_eq!(wired.name, "Attack Shark G3 Pro");
        assert_eq!(wired.via, "USB cable");
        assert_eq!(wired.percent, -1);
        assert_eq!(wired.level_text, "Charging");
        assert!(wired.charging);
        assert_eq!(wired.detail, "charging");

        assert!(status_for(CABLE_G3_PRO, "", None).is_none());
    }

    #[test]
    fn not_battery_frames() {
        assert_eq!(decode(&[0x03, 0xE5, 0x01, 0x00, 0x00]), None);
        assert_eq!(decode(&[0x03, 0xE5, 0x40, 0x01, 0xC8]), None);
        assert_eq!(decode(&[0x03, 0xE5, 0x40]), None);
        assert_eq!(decode(&[0x02, 0xE5, 0x40, 0x01, 0x32]), None);
    }

    #[test]
    fn confirmation() {
        // Reconnect frame alone is not trusted; the real level confirmed twice wins.
        assert_eq!(pick(&[(100, ON_BATTERY)]), None);
        assert_eq!(pick(&[(100, ON_BATTERY), (62, ON_BATTERY), (62, ON_BATTERY)]), Some((62, ON_BATTERY)));
        assert_eq!(pick(&[(62, ON_BATTERY)]), Some((62, ON_BATTERY)));
        assert_eq!(pick(&[]), None);
    }
}
