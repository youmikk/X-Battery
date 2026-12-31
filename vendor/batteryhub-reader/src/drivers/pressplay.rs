//! Press Play ICARUS V2 Nearlink mouse (7768:6434), as the original C++ BatteryHub reads it
//! (GPL-3.0, src/drivers/pressplay_icarus.cpp). FFB2:0001, 64-byte report 06, sent as a HID output
//! report:
//!
//!   request  06 05 00 ...
//!   reply    06 05 26 .. [13] level %
//!
//! AJAZZ's NearLink receivers have the same collections: the AJ179's 642E answers the same request
//! with 24 in byte 2 (90 %, #1347); the others are not confirmed. They also push their state:
//!
//!   push     06 FA 03 .. .. 03 [6] level % [7] 1 = charging
//!
//! The original replays the vendor app's setup commands first; that is left out here.
use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};

const VID: u16 = 0x7768;
const PRODUCTS: [(u16, &str, &str); 8] = [
    (0x6434, "pressplay:icarus-v2", "Press Play ICARUS V2"),
    (0x642E, "ajazz:nearlink-642e", "AJAZZ AJ179 NearLink"),
    (0x6425, "ajazz:nearlink-6425", "AJAZZ NearLink mouse"),
    (0x6426, "ajazz:nearlink-6426", "AJAZZ NearLink mouse"),
    (0x642D, "ajazz:nearlink-642d", "AJAZZ AJ179 NearLink"),
    (0x6D25, "ajazz:nearlink-6d25", "AJAZZ AJ159 NearLink"),
    (0x6D26, "ajazz:nearlink-6d26", "AJAZZ AJ159 NearLink"),
    (0x6438, "ajazz:nearlink-6438", "AJAZZ NearLink mouse"),
];
const REQUEST: [u8; 2] = [0x06, 0x05];

pub fn parse(r: &[u8]) -> Option<(i32, bool)> {
    if let &[0x06, 0xFA, 0x03, _, _, 0x03, level @ 0..=100, charging @ 0..=1, ..] = r {
        return Some((i32::from(level), charging == 1));
    }
    (r.len() > 13 && r[..2] == REQUEST && matches!(r[2], 0x24 | 0x26) && r[13] <= 100).then(|| (i32::from(r[13]), false))
}

pub(crate) fn read(c: &HidColl) -> Option<(i32, bool)> {
    HidDev::open(c)?.set_output_and_read(&REQUEST, 500).and_then(|r| parse(&r))
}

pub fn poll(ctx: &mut PollContext) {
    for (pid, key, name) in PRODUCTS {
        if ctx.is_claimed(VID, pid) {
            continue;
        }
        let colls = ctx.find(VID, pid, |c| c.page() == 0xFFB2 && c.usage() == 0x0001 && c.in_len() == 64 && c.out_len() == 64);
        let found = colls.iter().find_map(read);
        let Some((percent, charging)) = found else { continue };
        let s = DeviceStatus {
            key: key.into(),
            name: name.into(),
            kind: DeviceKind::Mouse,
            via: "2.4 GHz receiver".into(),
            hw: Some((VID, pid)),
            grace_sec: 1800,
            percent,
            charging,
            ..Default::default()
        };
        ctx.add(s, VID, pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies() {
        let mut r = [0u8; 64];
        r[..3].copy_from_slice(&[0x06, 0x05, 0x26]);
        r[13] = 58;
        assert_eq!(parse(&r), Some((58, false)));
        // An AJ179 NearLink at 90 % (#1347).
        r[..14].copy_from_slice(&[0x06, 0x05, 0x24, 0, 0, 0x01, 0, 0x2E, 0x6D, 0x0F, 0x10, 0x01, 0x01, 0x5A]);
        assert_eq!(parse(&r), Some((90, false)));
        r[2] = 0;
        assert_eq!(parse(&r), None);
        assert_eq!(parse(&REQUEST), None);
        assert_eq!(parse(&[0x06, 0xFA, 0x03, 0, 0, 0x03, 77, 1, 0]), Some((77, true)));
        assert_eq!(parse(&[0x06, 0xFA, 0x03, 0, 0, 0x03, 101, 1, 0]), None);
    }
}
