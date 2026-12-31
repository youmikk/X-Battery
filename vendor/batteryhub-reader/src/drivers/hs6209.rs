//! Mice on an HS6209 2.4G receiver, e.g. the "2.4G Wireless Receiver" 32C2:0018. The vendor
//! collection FFB5:0001 takes 8-byte output reports and answers on an 8-byte input report:
//!
//!   request  B5 01 00 00 00 00 00 00
//!   reply    B5 01 01 LL .. .. .. ..      LL = battery percentage (bits 0..6)
//!
//! The protocol has no charging flag; the tested mouse uses a replaceable battery. The receiver
//! only reports the generic product string "2.4G Wireless Receiver", so the device is named
//! "HS6209 mouse"; users can rename it. Protocol from battery-hub/battery-hub's hs6209 driver
//! (MIT, src/main/hid/drivers/hs6209.js); checked on this PC with a mouse on 32C2:0018, which
//! answered B5 01 01 38 42 01 18 58 (56 %) to the request above. Only this read is sent.
use std::time::{Duration, Instant};

use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::{HidColl, HidDev};
use crate::util::{Deadline, hex4};

const VID: u16 = 0x32C2;
const PID: u16 = 0x0018;
const REPORT: u8 = 0xB5;
const STATUS: [u8; 8] = [REPORT, 0x01, 0, 0, 0, 0, 0, 0];
const WAIT_MS: u64 = 1500;
const REPOKE: Duration = Duration::from_millis(500);

/// The battery percentage in a reply to `STATUS`, or None for another frame.
pub fn decode(r: &[u8]) -> Option<i32> {
    if r.len() < 4 || r[0] != REPORT || r[1] != 0x01 {
        return None;
    }
    let level = i32::from(r[3] & 0x7F);
    (1..=100).contains(&level).then_some(level)
}

fn read(c: &HidColl) -> Option<i32> {
    let d = HidDev::open(c)?;
    d.flush();
    let end = Deadline::in_ms(WAIT_MS);
    let mut next_poke = Instant::now();
    while !end.passed() {
        let now = Instant::now();
        if now >= next_poke {
            if !d.write(&STATUS) {
                return None;
            }
            next_poke = now + REPOKE;
        }
        if let Some(r) = d.read(end.left_ms().min(100) as u32)
            && let Some(level) = decode(&r)
        {
            return Some(level);
        }
    }
    None
}

pub fn poll(ctx: &mut PollContext) {
    if ctx.is_claimed(VID, PID) {
        return;
    }
    let colls = ctx.find(VID, PID, |c| c.page() == 0xFFB5 && c.usage() == 0x0001 && c.in_len() == 8 && c.out_len() == 8);
    let Some(percent) = colls.iter().find_map(read) else { return };
    ctx.add(
        DeviceStatus {
            key: format!("hs6209:{}:{}", hex4(VID), hex4(PID)),
            name: "HS6209 mouse".into(),
            kind: DeviceKind::Mouse,
            via: "2.4 GHz receiver".into(),
            hw: Some((VID, PID)),
            grace_sec: 1800,
            percent,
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
    fn captured_reply() {
        // Captured from the 32C2:0018 receiver on this PC: 56 %.
        assert_eq!(decode(&[0xB5, 0x01, 0x01, 0x38, 0x42, 0x01, 0x18, 0x58]), Some(56));
        // The high bit is not part of the level (the protocol masks it, as battery-hub does).
        assert_eq!(decode(&[0xB5, 0x01, 0x01, 0x80 | 56, 0, 0, 0, 0]), Some(56));
    }

    #[test]
    fn empty_and_other_frames() {
        assert_eq!(decode(&[0xB5, 0x01, 0x01, 0, 0, 0, 0, 0]), None);
        assert_eq!(decode(&[0xB5, 0x01, 0x01, 101, 0, 0, 0, 0]), None);
        assert_eq!(decode(&[0xB5, 0x67, 0x8E, 56, 0x89, 0xFF, 0x09, 0x40]), None);
        assert_eq!(decode(&[0xB5, 0x01, 0x01]), None);
        assert_eq!(decode(&[0xB4, 0x01, 0x01, 56, 0, 0, 0, 0]), None);
    }
}
