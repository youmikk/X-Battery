//! Listen for BB status. VT9 Pro 1K and VT1 PRO (24AE:1230) also use the verified BA query.
use super::*;
use crate::hid::HidDevice;
use std::time::{Duration, Instant};

pub struct RapooVt3Pro;
const REPORT: u8 = 0xbb;
const LENGTH: u16 = 7;
const UNAVAILABLE: &str = "设备暂未响应，请唤醒或检查连接后重试";

pub(super) fn supports_receiver(pid: u16) -> bool {
    matches!(pid, 0x1244 | 0x1205 | 0x187b) || super::rapoo_legacy::supports_vt9_query(pid)
}

fn control(i: &HidInterface) -> bool {
    if (i.vendor_id, i.product_id) == (0x24ae, 0x187b) {
        return (i.usage_page, i.usage, i.input_len, i.output_len, i.feature_len)
            == (0xff00, 0x0e, 32, 32, 0);
    }
    i.vendor_id == 0x24ae && supports_receiver(i.product_id) && i.usage_page == 0xff00
        && i.usage == 2 && i.input_len == LENGTH && i.output_len == LENGTH && i.feature_len == 0
}

fn proven(api: &HidApi, i: &HidInterface) -> bool {
    control(i) && descriptor::Descriptor::open(api, i)
        .is_some_and(|d| if i.product_id == 0x187b {
            d.has_input_report(i, REPORT, 32)
        } else { d.input_report_ids(i, LENGTH, &[REPORT]) })
}

fn discover_with(interfaces: &[HidInterface], proof: impl Fn(&HidInterface) -> bool) -> Vec<Target> {
    interfaces.iter().filter(|i| control(i) && interfaces.iter().filter(|other|
        control(other) && channel::collection_group(i) == channel::collection_group(other)).count() == 1)
        .filter(|i| proof(i)).map(|i| {
            let mut target = Target::new(BackendId::RapooVt3Pro, i, 0);
            target.name = match i.product_id {
                0x185a => "Rapoo VT9Pro",
                0x187b => "Rapoo M350",
                0x1205 => "Rapoo VT9 Pro 4K",
                0x1230 => "Rapoo VT1 PRO",
                _ => "Rapoo VT3 PRO MAX",
            }.into();
            target.family = DeviceFamily::Mouse;
            target
        }).collect()
}

fn battery(frame: &[u8]) -> Option<Battery> {
    if frame.len() != usize::from(LENGTH) || frame[..2] != [REPORT, 0xb0]
        || !matches!(frame[5], 1 | 2) || frame[6] > 100 { return None; }
    Some(Battery { percent: Some(frame[6]), charging: Some(frame[5] == 2), estimated_percent: None,
        voltage_mv: None, approximate: false, level: None })
}

fn read_with(target: &Target, mut receive: impl FnMut(u32) -> Option<Vec<u8>>) -> Result<Snapshot, String> {
    if target.backend != BackendId::RapooVt3Pro || target.address != 0 || !control(target.hid()?) {
        return Err(UNAVAILABLE.into());
    }
    let m350 = target.hid()?.product_id == 0x187b;
    let deadline = Instant::now() + Duration::from_millis(if m350 { 10_500 } else { 3500 });
    for _ in 0..32 {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else { break; };
        let Some(frame) = receive(left.as_millis().max(1) as u32) else { break; };
        let status = if m350 {
            // A short BB input may be padded to the collection's 32-byte capacity.
            if !matches!(frame.len(), 7 | 32) || frame[6] == 0 { continue; }
            &frame[..7]
        } else { &frame[..] };
        if let Some(battery) = battery(status) {
            return Ok(Snapshot { target: target.clone(), battery: Some(battery), battery_at: Some(Instant::now()),
                connected: true, battery_unavailable: false, dpi: Dpi::default(),
                polling_rate: Default::default(), sensor_mode: Default::default() });
        }
    }
    Err(UNAVAILABLE.into())
}

impl DeviceBackend for RapooVt3Pro {
    fn discover(&self, api: &HidApi, interfaces: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(discover_with(interfaces, |i| proven(api, i)))
    }

    fn read(&self, api: &HidApi, target: &Target, _: bool) -> Result<Snapshot, String> {
        let i = target.hid()?;
        if target.backend != BackendId::RapooVt3Pro || target.address != 0 || !proven(api, i) {
            return Err(UNAVAILABLE.into());
        }
        let mut dpi = Dpi::default();
        if super::rapoo_legacy::supports_vt9_query(i.product_id) {
            let (battery, live) = super::rapoo_legacy::vt9_status(api, i).unwrap_or_default();
            dpi = live;
            if let Some(battery) = battery {
                return Ok(Snapshot { target: target.clone(), battery: Some(battery),
                    battery_at: Some(Instant::now()), connected: true, battery_unavailable: false,
                    dpi, polling_rate: Default::default(), sensor_mode: Default::default() });
            }
        }
        let mut device = HidDevice::open_read_only(i)?;
        let started = Instant::now();
        let mut received = 0;
        let result = read_with(target, |timeout| {
            let frame = device.read_report(timeout)?;
            received = frame.len();
            Some(frame)
        });
        trace::record(i, target.backend, "receive-status", 0, REPORT, 0,
            received, started,
            if result.is_ok() { trace::Outcome::Ok } else { trace::Outcome::NoReply });
        if result.is_err() && dpi.current.is_some() {
            return Ok(Snapshot { target: target.clone(), battery: None, battery_at: None,
                connected: true, battery_unavailable: false, dpi,
                polling_rate: Default::default(), sensor_mode: Default::default() });
        }
        let mut snapshot = result?;
        snapshot.dpi = dpi;
        Ok(snapshot)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn replay(m350: bool) -> serde_json::Value {
        let mut i = interface("receiver");
        i.product_id = if m350 { 0x187b } else { 0x185a };
        if m350 {
            i.usage = 0xe;
            i.input_len = 32;
            i.output_len = 32;
        }
        let mut wrong = i.clone();
        wrong.usage_page = 0xffef;
        let targets = discover_with(&[i, wrong], |_| true);
        let mut frame = vec![0xbb, 0xb0, 0, 0, 0, if m350 { 2 } else { 1 }, 67];
        if m350 { frame.resize(32, 0); }
        let mut frames = [vec![0xbb; 6], frame].into_iter();
        let mut sample = targets.first().and_then(|t| read_with(t, |_| frames.next()).ok());
        let mut trace = serde_json::json!({"matches": targets.len(), "remaining": frames.len()});
        if !m350 {
            let (dpi, requests, stale) = crate::backends::rapoo_legacy::replay_dpi();
            trace["requests"] = serde_json::json!(requests);
            trace["accepted_late_reply"] = stale.into();
            if let Some(s) = &mut sample { s.dpi = dpi; }
        }
        trace["result"] = crate::compatibility::reading(sample);
        trace
    }

    fn interface(path: &str) -> HidInterface {
        HidInterface { path: path.into(), vendor_id: 0x24ae, product_id: 0x1244,
            usage_page: 0xff00, usage: 2, input_len: 7, output_len: 7, feature_len: 0,
            product: "Rapoo Gaming Device".into(), serial: "shared".into() }
    }

    #[test]
    fn full_status_validates_flags_lengths_and_percentage_without_accepting_transition_packets() {
        for percent in 0..=100 {
            for state in [1, 2] {
                let frame = [REPORT, 0xb0, 0x81, 0x20, 3, state, percent];
                let sample = battery(&frame).unwrap();
                assert_eq!((sample.percent, sample.charging), (Some(percent), Some(state == 2)));
                for len in 0..7 { assert!(battery(&frame[..len]).is_none()); }
            }
        }
        for frame in [vec![REPORT, 0xb0, 0, 0, 0, 0, 50], vec![REPORT, 0xb0, 0, 0, 0, 1, 101],
            vec![0xbc, 0xb0, 0, 0, 0, 1, 50], vec![0x07; 19], vec![REPORT; 8]] {
            assert!(battery(&frame).is_none());
        }
    }

    #[test]
    fn only_the_seven_byte_collection_is_read_and_receivers_remain_independent() {
        let first = interface("receiver-a");
        let second = interface("receiver-b");
        let mut transition = first.clone(); transition.input_len = 10; transition.output_len = 10;
        let mut firmware = first.clone(); firmware.usage_page = 0xff0b; firmware.input_len = 61;
        let targets = discover_with(&[first.clone(), second, transition, firmware], |_| true);
        assert_eq!(targets.len(), 2);
        assert_ne!(targets[0].key, targets[1].key);
        assert!(discover_with(&[first.clone(), first], |_| panic!("duplicate endpoint")).is_empty());
        let mut frames = vec![vec![REPORT, 0xb0, 0x81, 0x20, 3, 2, 56], vec![0xbc; 10]];
        let sample = read_with(&targets[0], |_| frames.pop()).unwrap();
        assert_eq!(sample.battery.unwrap().percent, Some(56));
        assert!(!sample.dpi.writable && !sample.polling_rate.writable);
        assert!(read_with(&targets[1], |_| None).is_err());
        let mut wrong = targets[0].clone(); wrong.address = 1;
        assert!(read_with(&wrong, |_| panic!("wrong target")).is_err());
    }

    #[test]
    fn m350_only_listens_on_the_32_byte_control_collection() {
        let mut i = interface("m350");
        i.product_id = 0x187b;
        assert!(!control(&i));
        i.usage = 0xe;
        i.input_len = 32;
        i.output_len = 32;
        let t = discover_with(std::slice::from_ref(&i), |_| true).pop().unwrap();
        assert_eq!(t.name, "Rapoo M350");
        i.usage_page = 0xffef;
        assert!(!control(&i));
        let mut valid = vec![REPORT, 0xb0, 0, 0, 0, 2, 67];
        valid.resize(32, 0);
        let mut frames = vec![valid, vec![REPORT,0xb0,0,0,0,1,0], vec![0xba;32],vec![REPORT;6]];
        let s = read_with(&t, |_| frames.pop()).unwrap();
        let b = s.battery.unwrap();
        assert_eq!((b.percent,b.charging), (Some(67),Some(true)));
        assert!(!s.dpi.writable);
    }

    #[test]
    fn vt9pro_uses_only_its_proven_passive_status_collection() {
        let mut vt9 = interface("vt9pro");
        vt9.product_id = 0x185a;
        let mut vt9_4k = interface("vt9pro-4k");
        vt9_4k.product_id = 0x1205;
        let mut vt9_4k_other = vt9_4k.clone();
        vt9_4k_other.input_len = 10;
        vt9_4k_other.output_len = 10;
        let mut unsupported = vt9.clone(); unsupported.product_id = 0x1206;
        let targets = discover_with(&[vt9.clone(), vt9_4k.clone(), vt9_4k_other, unsupported], |_| true);
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].name, "Rapoo VT9Pro");
        assert_eq!(targets[1].name, "Rapoo VT9 Pro 4K");
        assert!(discover_with(&[vt9, vt9_4k], |_| false).is_empty());
        for target in &targets {
            let snapshot = read_with(target, |_| Some(vec![0xbb, 0xb0, 0, 0, 0, 1, 76])).unwrap();
            assert_eq!(snapshot.battery.unwrap().percent, Some(76));
            assert!(!snapshot.dpi.writable && !snapshot.polling_rate.writable);
        }
    }

    #[test]
    fn vt1pro_uses_only_the_seven_byte_collection_and_decodes_captured_status() {
        let mut vt1 = interface("vt1pro");
        vt1.product_id = 0x1230;
        let mut transition = vt1.clone();
        transition.input_len = 10;
        transition.output_len = 10;
        let mut command = vt1.clone();
        command.usage = 0x0e;
        command.input_len = 32;
        command.output_len = 32;
        let mut firmware = vt1.clone();
        firmware.usage_page = 0xff0b;
        firmware.usage = 0x0104;
        firmware.input_len = 61;
        firmware.output_len = 61;
        firmware.feature_len = 61;
        let targets = discover_with(&[vt1.clone(), transition, command, firmware], |_| true);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].name, "Rapoo VT1 PRO");
        assert_eq!(targets[0].family, DeviceFamily::Mouse);
        assert!(discover_with(&[vt1.clone(), vt1.clone()], |_| panic!("duplicate endpoint")).is_empty());
        assert!(discover_with(&[vt1], |_| false).is_empty());
        // Live passive capture on 24AE:1230 (FF00:0002, 7/7/0): 91% discharging.
        let snapshot = read_with(&targets[0], |_| Some(vec![0xbb, 0xb0, 0x51, 0xd6, 0x06, 0x01, 0x5b])).unwrap();
        let battery = snapshot.battery.unwrap();
        assert_eq!((battery.percent, battery.charging), (Some(91), Some(false)));
        assert!(!snapshot.dpi.writable && !snapshot.polling_rate.writable);
    }
}
