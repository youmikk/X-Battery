//! ZhuAudio ZG4 / DaiLing G3 headsets on their 2.4 GHz receiver 3654:5055.
//!
//! From an owner's USB capture of the maker's app (#516), as the original C++ BatteryHub reads it
//! (GPL-3.0, src/drivers/zhuaudio.cpp). Interface 4, 64 bytes, output report CD, input report CE, sent
//! through the control pipe:
//!
//!   hello      CD 07 AA 5A CC CL CH 01 0k           k = 2..7, C = CRC-16/ARC of 01 0k
//!   subscribe  CD EE 80 00 13 00 FF 07 0F FE <items> AA     and the same with FF 08
//!   level      CE EE 80 00 08 00 FF 07 04 07 LL 00 00 AA    LL = level % (20 % checked twice there)
//!
//! No charging flag is known. Not confirmed on hardware here: listed only once a level arrives.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};

const VID: u16 = 0x3654;
const PID: u16 = 0x5055;
const LEN: u16 = 64;
/// The whole exchange is eight reports, so it runs rarely.
const EVERY: Duration = Duration::from_secs(5 * 60);

fn crc16_arc(data: &[u8]) -> u16 {
    data.iter().fold(0, |crc, &b| (0..8).fold(crc ^ u16::from(b), |c, _| if c & 1 != 0 { (c >> 1) ^ 0xA001 } else { c >> 1 }))
}

fn hello(step: u8) -> [u8; 9] {
    let [lo, hi] = crc16_arc(&[0x01, step]).to_le_bytes();
    [0xCD, 0x07, 0xAA, 0x5A, 0xCC, lo, hi, 0x01, step]
}

fn subscribe(side: u8) -> [u8; 25] {
    let mut r = [0xCD, 0xEE, 0x80, 0, 0x13, 0, 0xFF, 0, 0x0F, 0xFE, 0x05, 0x07, 0x04, 0x06, 0x24, 0x1B, 0x22, 0x2C, 0x1C, 0x2D, 0x26, 0x27, 0x1F, 0x2E, 0xAA];
    r[7] = side;
    r
}

fn parse(r: &[u8]) -> Option<i32> {
    let ok = r.len() >= 14 && r[..7] == [0xCE, 0xEE, 0x80, 0, 8, 0, 0xFF] && matches!(r[7], 7 | 8) && r[8..10] == [0x04, 0x07] && r[13] == 0xAA;
    (ok && (1..=100).contains(&r[10])).then(|| i32::from(r[10]))
}

fn read(c: &HidColl) -> Option<i32> {
    let d = HidDev::open(c)?;
    d.flush();
    let send = |frame: &[u8]| d.set_output_and_read(frame, 60).and_then(|r| parse(&r));
    (2..=7).find_map(|step| send(&hello(step))).or_else(|| [7, 8].into_iter().find_map(|side| send(&subscribe(side)))).or_else(|| d.listen(1200, parse))
}

pub fn poll(ctx: &mut PollContext) {
    /// When the receiver was last asked, and its answer.
    static LAST: Mutex<Option<(Instant, Option<i32>)>> = Mutex::new(None);
    if ctx.is_claimed(VID, PID) {
        return;
    }
    let colls = ctx.find(VID, PID, |c| {
        c.iface == 4 && c.in_len() == LEN && c.out_len() == LEN && matches!((c.page(), c.usage()), (0xFF05, 0x0001) | (0xFF02, 0x0002))
    });
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if colls.is_empty() {
        *last = None; // unplugged: asked at once when it is back
        return;
    }
    let level = match *last {
        Some((at, level)) if at.elapsed() < EVERY => level,
        _ => {
            let level = colls.iter().find_map(read);
            *last = Some((Instant::now(), level));
            level
        }
    };
    let Some(percent) = level else { return };
    let s = DeviceStatus {
        key: "zhuaudio:5055".into(),
        name: "ZhuAudio ZG4 / DaiLing G3".into(),
        kind: DeviceKind::Headset,
        via: "2.4 GHz receiver".into(),
        hw: Some((VID, PID)),
        grace_sec: 1800,
        percent,
        ..Default::default()
    };
    ctx.add(s, VID, PID);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames() {
        assert_eq!(crc16_arc(b"123456789"), 0xBB3D); // the CRC's published check value
        assert_eq!(hello(2)[..5], [0xCD, 0x07, 0xAA, 0x5A, 0xCC]);
        let mut r = [0u8; 64];
        r[..14].copy_from_slice(&[0xCE, 0xEE, 0x80, 0, 8, 0, 0xFF, 7, 4, 7, 20, 0, 0, 0xAA]);
        assert_eq!(parse(&r), Some(20));
        r[8] = 5;
        assert_eq!(parse(&r), None);
        assert_eq!(parse(&subscribe(7)), None);
    }
}
