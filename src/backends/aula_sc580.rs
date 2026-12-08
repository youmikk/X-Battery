//! AULA SC580 read-only device-info query. Protocol sources: docs/PROTOCOLS.md.
use super::*;
use crate::hid::HidDevice;
use std::time::Instant;

pub struct AulaSc580;
const LENGTH: u16 = 33;
const UNAVAILABLE: &str = "设备暂未响应，请唤醒或检查连接后重试";

fn management(i: &HidInterface) -> bool {
    matches!((i.vendor_id, i.product_id), (0x089d, 0x062f) | (0x088d, 0x062e))
        && i.usage_page == 0xff02 && i.usage == 0
}

fn control(i: &HidInterface) -> bool {
    management(i) && i.input_len == LENGTH && i.output_len == LENGTH && i.feature_len == 0
}

fn candidates(interfaces: &[HidInterface]) -> Vec<&HidInterface> {
    interfaces.iter().filter(|i| control(i) && interfaces.iter().filter(|other|
        management(other) && channel::collection_group(i) == channel::collection_group(other)
    ).count() == 1).collect()
}

fn proven(api: &HidApi, i: &HidInterface) -> bool {
    control(i) && descriptor::Descriptor::open(api, i)
        .and_then(|d| d.single_input_output_report_ids(i, LENGTH, LENGTH)) == Some((0, 0))
}

fn target(i: &HidInterface) -> Target {
    let mut t = Target::new(BackendId::AulaSc580, i, 0);
    // The USB IDs are shared with other mice; only an M137 response proves SC580.
    t.name = "Wireless Mouse".into();
    t.family = DeviceFamily::Mouse;
    t
}

fn request() -> [u8; LENGTH as usize] {
    let mut r = [0; LENGTH as usize];
    r[1..4].copy_from_slice(&[0x30, 0, 1]);
    r
}

fn battery(r: &[u8]) -> Option<Battery> {
    if r.len() != 32 || r[..4] != [0x30, 0, 1, 11] || &r[4..8] != b"M137"
        || r[12] > 2 || r[13] > 100 || r[14] != 1
        || r[4..31].iter().fold(0u8, |sum, b| sum.wrapping_add(*b)) != r[31] {
        return None;
    }
    Some(Battery { percent: Some(r[13]), charging: Some(r[12] == 1),
        estimated_percent: None, voltage_mv: None, approximate: false, level: None })
}

fn read_with(t: &Target, exchange: impl FnOnce(&[u8]) -> Option<Vec<u8>>) -> Result<Snapshot, String> {
    let i = t.hid()?;
    if t.backend != BackendId::AulaSc580 || t.address != 0 || !control(i) || t.key != target(i).key {
        return Err(UNAVAILABLE.into());
    }
    let reply = exchange(&request()).ok_or(UNAVAILABLE)?;
    let battery = battery(&reply).ok_or(UNAVAILABLE)?;
    let mut target = target(i);
    target.name = "AULA SC580".into();
    target.verified_identity = true;
    Ok(Snapshot { target, battery: Some(battery), battery_at: Some(Instant::now()),
        connected: true, battery_unavailable: false, dpi: Dpi::default(),
        polling_rate: Default::default(), sensor_mode: Default::default() })
}

impl DeviceBackend for AulaSc580 {
    fn discover(&self, api: &HidApi, interfaces: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(candidates(interfaces).into_iter().filter(|i| proven(api, i)).map(target).collect())
    }

    fn read(&self, api: &HidApi, t: &Target, _: bool) -> Result<Snapshot, String> {
        let i = t.hid()?;
        if t.backend != BackendId::AulaSc580 || !control(i) { return Err(UNAVAILABLE.into()); }
        let lock = channel::lock(&channel::collection_group(i));
        let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
        let interfaces = enumeration::scan(api)?.interfaces;
        let current = candidates(&interfaces).into_iter().find(|current|
            current.path.eq_ignore_ascii_case(&i.path) && current.serial == i.serial && proven(api, current))
            .ok_or(UNAVAILABLE)?;
        let mut device = HidDevice::open(current)?;
        read_with(t, |packet| {
            let started = Instant::now();
            let mut remaining = 32u8;
            let reply = device.transact_with_input_report(packet, 0, 600, |r| {
                remaining = remaining.saturating_sub(1);
                battery(r).is_some() || remaining == 0
            });
            trace::record(current, BackendId::AulaSc580, "query-battery", 0, 0x30, packet.len(),
                reply.as_ref().map_or(0, Vec::len), started, match reply.as_deref() {
                    Some(r) if battery(r).is_some() => trace::Outcome::Ok,
                    Some(_) => trace::Outcome::InvalidData, None => trace::Outcome::NoReply,
                });
            reply
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface(vid: u16, pid: u16, instance: &str) -> HidInterface {
        HidInterface { path: format!(r"\\?\hid#vid_{vid:04x}&pid_{pid:04x}&mi_02#{instance}#{{hid}}"),
            vendor_id: vid, product_id: pid, usage_page: 0xff02, usage: 0,
            input_len: LENGTH, output_len: LENGTH, feature_len: 0,
            product: "Wireless-Receiver".into(), serial: String::new() }
    }

    // Reconstructed from the documented 72% M137 trace; unspecified padding is zero.
    fn reply(percent: u8, charging: u8) -> Vec<u8> {
        let mut r = vec![0; 32];
        r[..15].copy_from_slice(&[0x30, 0, 1, 11, b'M', b'1', b'3', b'7',
            1, 0x16, 0x11, 0xaa, charging, percent, 1]);
        checksum(&mut r); r
    }
    fn checksum(r: &mut [u8]) { r[31] = r[4..31].iter().fold(0u8, |s, b| s.wrapping_add(*b)); }

    #[test]
    fn m137_percent_and_charge_are_checked_without_inventing_full_battery() {
        for percent in [0, 1, 72, 99, 100] { for state in 0..=2 {
            let b = battery(&reply(percent, state)).unwrap();
            assert_eq!(b.percent, Some(percent)); assert_eq!(b.charging, Some(state == 1));
        } }
        assert_eq!(reply(72, 0)[31], 3);
        assert!(battery(&reply(101, 0)).is_none());
        assert!(battery(&reply(50, 3)).is_none());
    }

    #[test]
    fn truncated_echo_sleep_offline_wrong_model_and_corruption_are_rejected() {
        let valid = reply(72, 0);
        for len in 0..32 { assert!(battery(&valid[..len]).is_none()); }
        let mut long = valid.clone(); long.push(0); assert!(battery(&long).is_none());
        assert!(battery(&request()).is_none()); assert!(battery(&request()[1..]).is_none());
        for (index, value) in [(0, 0x13), (1, 2), (2, 0), (3, 10), (3, 27),
            (4, b'N'), (14, 0), (14, 2)] {
            let mut r = valid.clone(); r[index] = value; checksum(&mut r);
            assert!(battery(&r).is_none());
        }
        let mut s9 = valid.clone(); s9[4..8].copy_from_slice(b"M156"); checksum(&mut s9);
        assert!(battery(&s9).is_none());
        for index in 4..32 {
            let mut r = valid.clone(); r[index] ^= 1; assert!(battery(&r).is_none());
        }
    }

    #[test]
    fn receiver_and_usb_are_isolated_and_other_sc580_variants_are_excluded() {
        let a = interface(0x089d, 0x062f, "unit-a");
        let b = interface(0x089d, 0x062f, "unit-b");
        let cable = interface(0x088d, 0x062e, "unit-c");
        assert_eq!(candidates(&[a.clone(), b.clone(), cable.clone()]).len(), 3);
        assert_ne!(target(&a).key, target(&b).key);
        assert_ne!(target(&a).key, target(&cable).key);
        let mut duplicate = a.clone(); duplicate.input_len = 0;
        assert!(candidates(&[a.clone(), duplicate]).is_empty());
        for change in [|i: &mut HidInterface| i.vendor_id = 0x248d,
            |i: &mut HidInterface| i.product_id = 0x5b5f,
            |i: &mut HidInterface| i.usage_page = 0xff01,
            |i: &mut HidInterface| i.usage = 1,
            |i: &mut HidInterface| i.input_len = 64,
            |i: &mut HidInterface| i.output_len = 32,
            |i: &mut HidInterface| i.feature_len = 33] {
            let mut wrong = a.clone(); change(&mut wrong);
            assert!(candidates(std::slice::from_ref(&wrong)).is_empty());
            assert!(read_with(&target(&wrong), |_| panic!("unexpected query")).is_err());
        }
    }

    #[test]
    fn only_read_query_is_sent_and_failed_reads_never_return_fresh_samples() {
        let t = target(&interface(0x089d, 0x062f, "unit-a"));
        let s = read_with(&t, |r| {
            assert_eq!(&r[..5], &[0, 0x30, 0, 1, 0]);
            assert!(r[5..].iter().all(|b| *b == 0)); Some(reply(72, 0))
        }).unwrap();
        assert_eq!(s.target.name, "AULA SC580"); assert!(s.target.verified_identity);
        assert!(s.battery_at.is_some()); assert!(!s.dpi.writable && !s.polling_rate.writable);
        assert!(read_with(&t, |_| None).is_err());
        assert!(read_with(&t, |_| Some(request().to_vec())).is_err());
        for change in [|t: &mut Target| t.backend = BackendId::EweadnS9,
            |t: &mut Target| t.address = 1, |t: &mut Target| t.key.push('x')] {
            let mut wrong = t.clone(); change(&mut wrong);
            assert!(read_with(&wrong, |_| panic!("forged target")).is_err());
        }
    }
}
