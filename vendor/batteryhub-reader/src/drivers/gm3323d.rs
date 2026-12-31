//! AOC GM3323D on receiver 1D57:FA60, passive five-byte status collection 000A:0000.
//!
//! Wire facts from the user's manufacturer-driver capture and verified local hardware:
//! `03 mode 40 state level`, with level 0..10 representing 0..100% in steps of ten.
//! Mode 00 is the original capture; mode 01 was captured while plugged in. The
//! latter is accepted only with the receiver's explicit GM3323D product string.
//! Heartbeats arrive about every 2.8 seconds; no request, feature or output is sent.
//! State 1 is on battery, 2 full, 3 charging. Only the on-battery state has been
//! checked on this machine; charging/full still need a physical charging test.
//!
//! The receiver and model byte are shared with ARDOR Fury V2. Its high-nibble tier
//! states (13/33/73/F3/F7...) must stay in attackshark's decoder. This decoder only
//! accepts the exact GM collection, ordinary states 1..3 and ten-step levels.
use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::device::{DeviceKind, DeviceStatus};
use crate::hid::HidColl;

pub(super) const NAME: &str = "AOC GM3323D";
const KEY: &str = "attackshark:FA60"; // retain this receiver's existing settings/history
const PRODUCT: (u16, u16) = (0x1D57, 0xFA60);

fn collection(c: &HidColl) -> bool {
    (c.vid, c.pid) == PRODUCT && c.page() == 0x000A && c.usage() == 0 && c.in_len() == 5 && c.out_len() == 0 && c.feat_len() == 0
}

#[cfg(test)]
fn decode(c: &HidColl, r: &[u8]) -> Option<DeviceStatus> {
    decode_for(c, "", r)
}

pub(super) fn is_product(product: &str) -> bool {
    product.trim().eq_ignore_ascii_case("GM3323D") || product.trim().eq_ignore_ascii_case("AOC GM3323D")
}

pub(super) fn decode_for(c: &HidColl, product: &str, r: &[u8]) -> Option<DeviceStatus> {
    if !collection(c) {
        return None;
    }
    let &[0x03, mode @ 0..=1, 0x40, state @ 1..=3, level @ 0..=10] = r else { return None };
    if mode == 1 && !is_product(product) {
        return None;
    }
    Some(DeviceStatus {
        key: KEY.into(),
        name: NAME.into(),
        kind: DeviceKind::Mouse,
        via: "2.4 GHz receiver".into(),
        hw: Some(PRODUCT),
        percent: i32::from(level) * 10,
        charging: state == 3,
        full: state == 2,
        // The receiver remains present between heartbeats. A missed heartbeat
        // must keep the previous value without inventing a new measurement.
        retry_on_silent_read: true,
        grace_sec: 3600,
        ..Default::default()
    })
}

#[derive(Default)]
struct Cache(BTreeMap<String, DeviceStatus>);

impl Cache {
    fn remember(&mut self, c: &HidColl, status: &DeviceStatus) {
        if collection(c) && status.name == NAME {
            let mut status = status.clone();
            status.stamp_measurement();
            self.0.insert(c.path.clone(), status);
        } else {
            // A different mouse was heard on this collection: never return
            // the previous GM3323D's level if that mouse subsequently sleeps.
            self.0.remove(&c.path);
        }
    }

    fn pending(&self, colls: &[HidColl]) -> Option<DeviceStatus> {
        colls.iter().filter(|c| collection(c)).find_map(|c| {
            let mut status = self.0.get(&c.path)?.clone();
            status.awaiting_report = true;
            Some(status)
        })
    }

    fn retain_present(&mut self, colls: &[HidColl]) {
        self.0.retain(|path, _| colls.iter().any(|c| collection(c) && &c.path == path));
    }
}

static CACHE: Mutex<Cache> = Mutex::new(Cache(BTreeMap::new()));

pub(super) fn remember(c: &HidColl, status: &DeviceStatus) {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).remember(c, status);
}

pub(super) fn pending(colls: &[HidColl]) -> Option<DeviceStatus> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).pending(colls)
}

pub(super) fn retain_present(colls: &[HidColl]) {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).retain_present(colls);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receiver(path: &str) -> HidColl {
        HidColl { path: path.into(), vid: PRODUCT.0, pid: PRODUCT.1, usage_page: 0x000A, input_len: 5, ..Default::default() }
    }

    #[test]
    fn real_heartbeat_and_all_ten_step_levels() {
        let c = receiver("receiver-a");
        // Locally captured heartbeat: raw 07 means 70%, not 7% or Fury's 75% tier.
        let live = decode(&c, &[3, 0, 0x40, 1, 7]).unwrap();
        assert_eq!((live.name.as_str(), live.percent, live.charging, live.full), (NAME, 70, false, false));
        assert_eq!(live.kind, DeviceKind::Mouse);
        assert_eq!(live.key, KEY);
        for level in 0..=10 {
            assert_eq!(decode(&c, &[3, 0, 0x40, 1, level]).unwrap().percent, i32::from(level) * 10);
        }
        let full = decode(&c, &[3, 0, 0x40, 2, 10]).unwrap();
        assert!(full.full);
        assert_eq!(full.percent, 100);
        let charging = decode(&c, &[3, 0, 0x40, 3, 6]).unwrap();
        assert!(charging.charging);
        assert!(!charging.full);
    }

    #[test]
    fn plugged_in_reports_need_the_explicit_gm_identity_and_still_count_in_tens() {
        let c = receiver("receiver-wired");
        // Actual capture while plugged in: 03 01 40 01 0A, previously shown as 10%.
        for product in ["GM3323D", " gm3323d ", "AOC GM3323D"] {
            for level in 0..=10 {
                let s = decode_for(&c, product, &[3, 1, 0x40, 1, level]).unwrap();
                assert_eq!(s.percent, i32::from(level) * 10);
                assert_eq!((s.name.as_str(), s.key.as_str()), (NAME, KEY));
            }
        }
        for product in ["", "MS420DS", "other mouse"] {
            assert!(decode_for(&c, product, &[3, 1, 0x40, 1, 10]).is_none());
        }
        for bad in [[3, 1, 0x40, 1, 11], [3, 2, 0x40, 1, 10], [3, 1, 0x40, 0x73, 8]] {
            assert!(decode_for(&c, "GM3323D", &bad).is_none());
        }
        let mut cache = Cache::default();
        let original = decode_for(&c, "GM3323D", &[3, 0, 0x40, 1, 9]).unwrap();
        cache.remember(&c, &original);
        let plugged = decode_for(&c, "GM3323D", &[3, 1, 0x40, 1, 10]).unwrap();
        cache.remember(&c, &plugged);
        assert_eq!(cache.pending(&[c.clone()]).unwrap().percent, 100);
        let unplugged = decode_for(&c, "GM3323D", &[3, 0, 0x40, 1, 10]).unwrap();
        cache.remember(&c, &unplugged);
        assert_eq!(cache.pending(&[c]).unwrap().percent, 100);
    }

    #[test]
    fn rejects_other_collections_models_events_tiers_and_invalid_reports() {
        let c = receiver("receiver-a");
        for frame in [
            vec![],
            vec![3, 0, 0x40, 1],
            vec![3, 0, 0x40, 1, 7, 0],
            vec![2, 0, 0x40, 1, 7],
            vec![3, 0x55, 0x40, 1, 7],
            vec![3, 0, 0x41, 1, 7],
            vec![3, 0, 0x40, 0, 7],
            vec![3, 0, 0x40, 1, 11],
            vec![3, 0, 0x40, 1, 255],
            vec![3, 0, 0x40, 0x33, 7],
            vec![3, 0, 0x40, 0x73, 8],
            vec![3, 0, 0x40, 0xF7, 10],
        ] {
            assert!(decode(&c, &frame).is_none(), "{frame:02X?}");
        }
        let wrong = [
            HidColl { vid: 0x1234, ..c.clone() },
            HidColl { pid: 0xFA65, ..c.clone() },
            HidColl { usage_page: 1, ..c.clone() },
            HidColl { usage_page: 0xFF00, ..c.clone() },
            HidColl { usage_id: 1, ..c.clone() },
            HidColl { input_len: 6, ..c.clone() },
            HidColl { output_len: 5, ..c.clone() },
            HidColl { feature_len: 5, ..c.clone() },
        ];
        for c in wrong {
            assert!(decode(&c, &[3, 0, 0x40, 1, 7]).is_none());
        }
    }

    #[test]
    fn silence_preserves_the_actual_time_and_value_without_crossing_receivers() {
        let a = receiver("receiver-a");
        let b = receiver("receiver-b");
        let mut cache = Cache::default();
        assert!(cache.pending(&[a.clone()]).is_none());
        let live = DeviceStatus { measured_at: Some(100), ..decode(&a, &[3, 0, 0x40, 1, 7]).unwrap() };
        cache.remember(&a, &live);
        assert!(cache.pending(&[b]).is_none());
        let mut pending = cache.pending(&[a.clone()]).unwrap();
        pending.stamp_measurement();
        assert_eq!((pending.percent, pending.measured_at), (70, Some(100)));
        assert!(pending.awaiting_report && pending.connected);
        assert!(!pending.has_live_state());
        let fresh = DeviceStatus { measured_at: Some(200), ..decode(&a, &[3, 0, 0x40, 1, 6]).unwrap() };
        cache.remember(&a, &fresh);
        assert_eq!(cache.pending(&[a.clone()]).unwrap().percent, 60);
        cache.remember(&a, &DeviceStatus { name: "ARDOR GAMING Fury V2".into(), ..Default::default() });
        assert!(cache.pending(&[a.clone()]).is_none());
        cache.remember(&a, &live);
        cache.retain_present(&[]);
        assert!(cache.pending(&[a]).is_none());
    }
}
