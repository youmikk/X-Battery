//! Razer Wolverine V3 Pro in PC mode, over its 2.4 GHz dongle: Razer's 90-byte report (razer.rs) under
//! report id 4 instead of 0. Battery: class 07 id 80 -> args[1] = 0..255.
//! Facts from T13nou/wolverine-v3-pro-battery and DrayBattery (GPL-3.0), both checked on `0A4C`. The
//! dongle `0A59` has the same collection (a report from its owner) and is not confirmed.
//!
//! The controller counts a question as use and would never go to sleep, so it is asked only when its
//! XInput state has changed since the last time. In Xbox mode (`0A3F`) it has no HID channel.
use std::sync::Mutex;

use windows::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};

use super::xinput::slot_product;
use crate::device::{DeviceKind, DeviceStatus, PollContext};
use crate::hid::HidDev;
use crate::util::{clamp100, hex4, sleep_ms};

const VID: u16 = 0x1532;
pub(crate) const IDS: [(u16, u16); 2] = [(VID, 0x0A4C), (VID, 0x0A59)];
const REPORT: u8 = 0x04;
const LEN: usize = 91;

/// (XInput packet number at the last question, what it answered)
static LAST: Mutex<[Option<(u32, DeviceStatus)>; 2]> = Mutex::new([None, None]);

fn request() -> [u8; LEN] {
    let mut r = [0u8; LEN];
    r[0] = REPORT;
    // Transaction 1F, two bytes of data, 07 80; the checksum is the xor of 2..88 of the 90 bytes.
    (r[2], r[6], r[7], r[8]) = (0x1F, 0x02, 0x07, 0x80);
    r[89] = 0x02 ^ 0x07 ^ 0x80;
    r
}

fn parse(r: &[u8]) -> Option<i32> {
    let ok = r.len() >= LEN && r[..3] == [REPORT, 0x02, 0x1F] && r[6..9] == [0x02, 0x07, 0x80] && r[3..89].iter().fold(0, |a, b| a ^ b) == r[89];
    // 0 is what a controller that was not reached leaves there.
    (ok && r[10] != 0).then(|| clamp100((i32::from(r[10]) * 100 + 127) / 255))
}

/// The packet number of the controller's XInput slot: it changes with every button and stick.
fn packet(hw: (u16, u16)) -> Option<u32> {
    (0..4).find_map(|user| {
        let mut state = XINPUT_STATE::default();
        (unsafe { XInputGetState(user, &mut state) } == 0 && slot_product(user) == Some(hw)).then_some(state.dwPacketNumber)
    })
}

pub fn poll(ctx: &mut PollContext) {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    for (hw, last) in IDS.into_iter().zip(last.iter_mut()) {
        let colls = ctx.find(hw.0, hw.1, |c| c.feat_len() as usize == LEN);
        // No slot: the controller is off.
        let Some(now) = colls.first().and_then(|_| packet(hw)) else { continue };
        if last.as_ref().is_none_or(|(asked, _)| *asked != now) {
            let level = colls.iter().find_map(|c| {
                let d = HidDev::open_feature_only(c)?;
                // Once: DrayBattery saw the controller disconnect after questions in quick succession.
                d.set_feature(&request()).then(|| sleep_ms(165))?;
                parse(&d.get_feature(REPORT)?)
            });
            if let Some(percent) = level {
                let mut s = DeviceStatus {
                    key: format!("razer:{}", hex4(hw.1)),
                    name: "Razer Wolverine V3 Pro".into(),
                    kind: DeviceKind::Gamepad,
                    via: "Razer receiver".into(),
                    grace_sec: 120,
                    hw: Some(hw),
                    percent,
                    ..Default::default()
                };
                s.stamp_measurement();
                *last = Some((now, s));
            }
        }
        if let Some((_, s)) = last {
            ctx.add(s.clone(), hw.0, hw.1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_from_the_answer() {
        let mut r = request();
        assert_eq!((r[89], parse(&r)), (0x85, None)); // the question read back
        r[1] = 0x02;
        r[10] = 244; // T13nou's controller: 96 %
        r[89] ^= 244;
        assert_eq!(parse(&r), Some(96));
        r[89] ^= 1;
        assert_eq!(parse(&r), None);
        r[89] ^= 1;
        r[1] = 0x04; // not reached
        assert_eq!(parse(&r), None);
    }
}
