//! SCYROX V12M Ultra on its 2.4 GHz receiver 395A:000A. The maker's web driver (S-Center)
//! polls a 64-byte frame: report id 8, type, index, length, payload, and a last byte that is the
//! sum of the others. Type 0x2E asks for the device card; the battery comes back in a 0x0E frame
//! (percent in byte 4, charging in byte 5) or in the 0x2E card itself, with the same bytes and byte 6 =
//! 1 while the mouse is linked. The receiver pushes nothing by itself, and while the
//! mouse sleeps it only answers 0x2A with byte 4 = 0 (link lost), which gives no reading.
//! Protocol captured from the web driver and checked on hardware by the reporter (#1045).

use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};

const VID: u16 = 0x395A;
const PID: u16 = 0x000A;
const REPORT_LEN: u16 = 64;

fn request() -> [u8; REPORT_LEN as usize] {
    let mut r = [0u8; REPORT_LEN as usize];
    r[0] = 8;
    r[1] = 0x2E;
    r[63] = r[..63].iter().fold(0u8, |a, &b| a.wrapping_add(b));
    r
}

fn parse_battery(report: &[u8]) -> Option<(i32, bool)> {
    let &[8, kind, _, _, level, charging, linked, ..] = report else { return None };
    // The request itself is an unlinked card, so one read back is no reading.
    (matches!((kind, linked), (0x0E, _) | (0x2E, 1)) && level <= 100).then_some((i32::from(level), charging == 1))
}

pub(crate) fn read(c: &HidColl) -> Option<(i32, bool)> {
    HidDev::open(c)?.ask(&request(), 600, parse_battery)
}

pub fn poll(ctx: &mut PollContext) {
    if ctx.is_claimed(VID, PID) {
        return;
    }
    let receivers = ctx.find(VID, PID, |c| c.page() == 0xFF00 && c.usage() == 0x0002 && c.in_len() == REPORT_LEN && c.out_len() == REPORT_LEN);
    let Some((percent, charging)) = receivers.iter().find_map(read) else { return };
    ctx.add(
        DeviceStatus {
            key: "scyrox:395a:000a".into(),
            name: "SCYROX V12M Ultra".into(),
            kind: DeviceKind::Mouse,
            via: "2.4 GHz receiver".into(),
            hw: Some((VID, PID)),
            percent,
            charging,
            ..Default::default()
        },
        VID,
        PID,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_has_the_checksum_the_web_driver_sends() {
        let r = request();
        assert_eq!(&r[..4], &[8, 0x2E, 0, 0]);
        assert_eq!(r[63], 0x36);
    }

    #[test]
    fn reads_the_battery_frame_and_skips_the_others() {
        assert_eq!(parse_battery(&[8, 0x0E, 0, 1, 0x28, 0, 0]), Some((40, false)));
        assert_eq!(parse_battery(&[8, 0x0E, 0, 1, 90, 1, 0]), Some((90, true)));
        assert_eq!(parse_battery(&[8, 0x2A, 0, 1, 1, 0, 1]), None);
        assert_eq!(parse_battery(&[8, 0x0E, 0, 1, 101, 0, 0]), None);
        assert_eq!(parse_battery(&[8, 0x2E, 0, 0, 0x64, 0, 1, 0x18]), Some((100, false))); // the reporter's card
        assert_eq!(parse_battery(&[8, 0x2E, 0, 0, 0x64, 0, 0, 0x18]), None);
        assert_eq!(parse_battery(&request()), None);
    }
}
