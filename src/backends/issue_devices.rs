//! Exact read-only paths for ATK A87 Pro, SpeedNova and HJS S1-V2.
//! Protocol evidence and hardware verification limits are in docs/PROTOCOLS.md.
use super::*;
use crate::hid::HidDevice;
use std::{collections::BTreeMap, sync::{Mutex, OnceLock}, time::{Duration, Instant}};

pub struct AtkHfd;
pub struct RogSpeedNova;
pub struct HjsS1V2;
const UNAVAILABLE: &str = "设备未返回有效电量，请唤醒设备或稍后重试";

fn length(backend: BackendId) -> u16 {
    if backend == BackendId::AtkHfd { 33 } else { 64 }
}

fn report(backend: BackendId) -> u8 {
    match backend { BackendId::AtkHfd => 0, BackendId::HjsS1V2 => 0xf0, _ => 3 }
}

fn management(i: &HidInterface, backend: BackendId) -> bool {
    match backend {
        BackendId::AtkHfd => i.vendor_id == 0x373b && i.product_id == 0x111f
            && (i.usage_page, i.usage) == (0xff60, 0x61),
        BackendId::RogSpeedNova => i.vendor_id == 0x0b05 && i.product_id == 0x1ad0
            && (i.usage_page, i.usage) == (0xff01, 1),
        BackendId::HjsS1V2 => i.vendor_id == 0xa8a5 && i.product_id == 0x2255
            && (i.usage_page, i.usage) == (0xff01, 0x10),
        _ => false,
    }
}

fn control(i: &HidInterface, backend: BackendId) -> bool {
    management(i, backend) && i.input_len == length(backend)
        && i.output_len == length(backend) && i.feature_len == 0
        && (backend != BackendId::RogSpeedNova || i.path.to_ascii_lowercase().split('#').nth(1)
            .is_some_and(|part| {
                let fields: Vec<_> = part.split('&').collect();
                fields.contains(&"mi_02") && fields.contains(&"col03")
            }))
}

fn candidates(interfaces: &[HidInterface], backend: BackendId) -> Vec<&HidInterface> {
    interfaces.iter().filter(|i| control(i, backend) && interfaces.iter().filter(|other|
        management(other, backend) && channel::collection_group(i) == channel::collection_group(other)
    ).count() == 1).collect()
}

fn input_report(api: &HidApi, i: &HidInterface, backend: BackendId) -> Option<u8> {
    if !control(i, backend) { return None; }
    let d = descriptor::Descriptor::open(api, i)?;
    if backend == BackendId::HjsS1V2 {
        let (input, output) = d.single_input_output_report_ids(i, length(backend), length(backend))?;
        (output == 0xf0).then_some(input)
    } else {
        d.only_input_output_report(i, report(backend), length(backend)).then_some(report(backend))
    }
}

fn target(i: &HidInterface, backend: BackendId) -> Target {
    let mut target = Target::new(backend, i, 0);
    target.name = match backend { BackendId::AtkHfd => "ATK A87 Pro",
        BackendId::HjsS1V2 => "HJS S1-V2", _ => "ROG Harpe II Ace" }.into();
    target.family = if backend == BackendId::AtkHfd { DeviceFamily::Keyboard } else { DeviceFamily::Mouse };
    target
}

fn request(backend: BackendId) -> Vec<u8> {
    let mut packet = vec![0; usize::from(length(backend))];
    match backend {
        BackendId::AtkHfd => packet[..4].copy_from_slice(&[0, 2, 0x96, 0x24]),
        BackendId::HjsS1V2 => packet[..5].copy_from_slice(&[0xf0, 0x30, 1, 0, 0x2e]),
        _ => packet[..3].copy_from_slice(&[3, 0x12, 7]),
    }
    packet
}

// Payloads have the descriptor-proven Windows report byte removed by transport.
fn battery(payload: &[u8], backend: BackendId) -> Option<Battery> {
    if payload.len() != usize::from(length(backend)) - 1 { return None; }
    let (percent, charging) = match backend {
        BackendId::AtkHfd if payload.starts_with(&[2, 0x96, 0x24])
            && (1..=100).contains(&payload[3]) => (payload[3], Some(payload[4] != 0)),
        BackendId::RogSpeedNova if payload.starts_with(&[0x12, 7]) && payload[4] <= 100
            && (payload[4] != 0 || payload[9] != 0) => (payload[4], Some(payload[9] != 0)),
        // The official listener reads byte 7 as level. Its charge_flag is
        // forwarded without a documented interpretation, so leave it unknown.
        BackendId::HjsS1V2 if payload[0] == 0x30
            && (1..=100).contains(&payload[7]) => (payload[7], None),
        _ => return None,
    };
    Some(Battery { percent: Some(percent), charging, estimated_percent: None,
        voltage_mv: None, approximate: false, level: None })
}

type CacheKey = (BackendId, String, String);
#[derive(Default)]
struct RetryCache { entries: BTreeMap<CacheKey, Instant> }

fn key(i: &HidInterface, backend: BackendId) -> CacheKey {
    (backend, i.path.to_ascii_lowercase(), i.serial.clone())
}

impl RetryCache {
    fn ready(&self, key: &CacheKey, now: Instant) -> bool {
        self.entries.get(key).is_none_or(|next| now >= *next)
    }
    fn finish(&mut self, key: CacheKey, success: bool, now: Instant) {
        self.entries.insert(key, now + Duration::from_secs(if success { 60 } else { 300 }));
    }
    fn prune(&mut self, interfaces: &[HidInterface], backend: BackendId) {
        self.entries.retain(|k, _| k.0 != backend || interfaces.iter()
            .any(|i| control(i, backend) && key(i, backend) == *k));
    }
}

fn cache() -> &'static Mutex<RetryCache> {
    static CACHE: OnceLock<Mutex<RetryCache>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn read_with(t: &Target, backend: BackendId,
    mut exchange: impl FnMut(&[u8]) -> Option<Vec<u8>>) -> Result<Snapshot, String> {
    let i = t.hid()?;
    if t.backend != backend || t.address != 0 || !control(i, backend)
        || t.key != target(i, backend).key { return Err(UNAVAILABLE.into()); }
    let packet = request(backend);
    let battery = exchange(&packet).as_deref().and_then(|r| battery(r, backend)).ok_or(UNAVAILABLE)?;
    let mut target = target(i, backend);
    target.verified_identity = true;
    Ok(Snapshot { target, battery: Some(battery), battery_at: Some(Instant::now()),
        battery_unavailable: false, connected: true, dpi: Dpi::default(),
        polling_rate: Default::default(), sensor_mode: Default::default() })
}

fn discover(api: &HidApi, interfaces: &[HidInterface], backend: BackendId) -> Vec<Target> {
    cache().lock().unwrap_or_else(|p| p.into_inner()).prune(interfaces, backend);
    candidates(interfaces, backend).into_iter().filter(|i| input_report(api, i, backend).is_some())
        .map(|i| target(i, backend)).collect()
}

fn read(api: &HidApi, t: &Target, backend: BackendId) -> Result<Snapshot, String> {
    let i = t.hid()?;
    if t.backend != backend || t.address != 0 || !control(i, backend)
        || t.key != target(i, backend).key { return Err(UNAVAILABLE.into()); }
    let lock = channel::lock(&channel::collection_group(i));
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let interfaces = enumeration::scan(api)?.interfaces;
    let current = candidates(&interfaces, backend).into_iter().find(|current|
        current.path.eq_ignore_ascii_case(&i.path) && current.serial == i.serial
            && current.product == i.product && input_report(api, current, backend).is_some()).ok_or(UNAVAILABLE)?;
    let input_report = input_report(api, current, backend).ok_or(UNAVAILABLE)?;
    let key = key(current, backend);
    if !cache().lock().unwrap_or_else(|p| p.into_inner()).ready(&key, Instant::now()) {
        return Err(UNAVAILABLE.into());
    }
    let result = (|| {
        let mut device = HidDevice::open(current)?;
        read_with(t, backend, |packet| {
            let started = Instant::now();
            let reply = device.transact_with_input_report(packet, input_report, 600,
                |r| battery(r, backend).is_some());
            trace::record(current, backend, "query-battery", u16::from(report(backend)),
                packet[1], packet.len(), reply.as_ref().map_or(0, Vec::len), started,
                if reply.is_some() { trace::Outcome::Ok } else { trace::Outcome::NoReply });
            reply
        })
    })();
    cache().lock().unwrap_or_else(|p| p.into_inner()).finish(key, result.is_ok(), Instant::now());
    result
}

impl DeviceBackend for AtkHfd {
    fn discover(&self, api: &HidApi, interfaces: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(discover(api, interfaces, BackendId::AtkHfd))
    }
    fn read(&self, api: &HidApi, target: &Target, _: bool) -> Result<Snapshot, String> {
        read(api, target, BackendId::AtkHfd)
    }
}
impl DeviceBackend for RogSpeedNova {
    fn discover(&self, api: &HidApi, interfaces: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(discover(api, interfaces, BackendId::RogSpeedNova))
    }
    fn read(&self, api: &HidApi, target: &Target, _: bool) -> Result<Snapshot, String> {
        read(api, target, BackendId::RogSpeedNova)
    }
}
impl DeviceBackend for HjsS1V2 {
    fn discover(&self, api: &HidApi, interfaces: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(discover(api, interfaces, BackendId::HjsS1V2))
    }
    fn read(&self, api: &HidApi, target: &Target, _: bool) -> Result<Snapshot, String> {
        read(api, target, BackendId::HjsS1V2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn interface(backend: BackendId, instance: &str) -> HidInterface {
        let (vid, pid, page, usage) = match backend {
            BackendId::AtkHfd => (0x373b, 0x111f, 0xff60, 0x61),
            BackendId::HjsS1V2 => (0xa8a5, 0x2255, 0xff01, 0x10),
            _ => (0x0b05, 0x1ad0, 0xff01, 1),
        };
        HidInterface { path: format!(r"\\?\hid#vid_{vid:04x}&pid_{pid:04x}&mi_02&col03#8&{instance}&0&0000#{{hid}}"),
            vendor_id: vid, product_id: pid, usage_page: page, usage, input_len: length(backend),
            output_len: length(backend), feature_len: 0, product: "Receiver".into(), serial: String::new() }
    }
    #[test]
    fn exact_interfaces_and_unique_management_collections_preserve_device_isolation() {
        for backend in [BackendId::AtkHfd, BackendId::RogSpeedNova, BackendId::HjsS1V2] {
            let first = interface(backend, "one"); let second = interface(backend, "two");
            assert_eq!(candidates(&[first.clone(), second.clone()], backend).len(), 2);
            assert_ne!(target(&first, backend).key, target(&second, backend).key);
            let mut duplicate = first.clone(); duplicate.path = duplicate.path.replace("col03", "col04");
            assert!(candidates(&[first.clone(), duplicate], backend).is_empty());
            for change in [|i: &mut HidInterface| i.product_id ^= 1,
                |i: &mut HidInterface| i.usage_page = 1, |i: &mut HidInterface| i.input_len -= 1,
                |i: &mut HidInterface| i.output_len -= 1, |i: &mut HidInterface| i.feature_len = 1] {
                let mut wrong = first.clone(); change(&mut wrong);
                assert!(read_with(&target(&wrong, backend), backend, |_| panic!("wrong interface")).is_err());
            }
        }
        for field in ["mi_02", "col03"] {
            let mut wrong = interface(BackendId::RogSpeedNova, "one");
            wrong.path = wrong.path.replace(field, "other");
            assert!(!control(&wrong, BackendId::RogSpeedNova));
        }
    }
    #[test]
    fn read_only_queries_reject_echo_short_invalid_and_unpaired_reports() {
        for backend in [BackendId::AtkHfd, BackendId::RogSpeedNova, BackendId::HjsS1V2] {
            let t = target(&interface(backend, "one"), backend);
            let mut payload = request(backend)[1..].to_vec();
            let offset = match backend { BackendId::AtkHfd => 3, BackendId::HjsS1V2 => 7, _ => 4 };
            assert!(battery(&payload, backend).is_none());
            payload[offset] = 76;
            for n in 0..payload.len() { assert!(battery(&payload[..n], backend).is_none()); }
            let sample = read_with(&t, backend, |packet| {
                assert_eq!(packet, request(backend)); Some(payload.clone())
            }).unwrap();
            assert_eq!(sample.battery.unwrap().percent, Some(76));
            assert!(!sample.dpi.writable && !sample.polling_rate.writable);
            payload[offset] = 101; assert!(battery(&payload, backend).is_none());
            payload[offset] = 76; payload[0] ^= 1; assert!(battery(&payload, backend).is_none());
        }
    }
    #[test]
    fn hjs_uses_official_report_f0_without_inventing_charge_flag_meaning() {
        let packet = request(BackendId::HjsS1V2);
        assert_eq!(&packet[..5], &[0xf0, 0x30, 1, 0, 0x2e]);
        assert!(packet[5..].iter().all(|byte| *byte == 0));
        for flag in [0, 1, 2, 255] {
            let mut payload = vec![0; 63]; payload[0] = 0x30; payload[7] = 83; payload[8] = flag;
            let b = battery(&payload, BackendId::HjsS1V2).unwrap();
            assert_eq!((b.percent, b.charging), (Some(83), None));
        }
    }
    #[test]
    fn query_backoff_does_not_refresh_cached_levels_and_unplug_resets_it() {
        let mut cache = RetryCache::default(); let now = Instant::now();
        let a = interface(BackendId::AtkHfd, "one"); let b = interface(BackendId::AtkHfd, "two");
        cache.finish(key(&a, BackendId::AtkHfd), false, now);
        assert!(!cache.ready(&key(&a, BackendId::AtkHfd), now + Duration::from_secs(299)));
        assert!(cache.ready(&key(&b, BackendId::AtkHfd), now));
        cache.finish(key(&b, BackendId::AtkHfd), true, now);
        assert!(!cache.ready(&key(&b, BackendId::AtkHfd), now + Duration::from_secs(59)));
        cache.prune(&[b], BackendId::AtkHfd);
        assert!(cache.ready(&key(&a, BackendId::AtkHfd), now));
    }
}
