//! X23: passive 04F3 receiver and product-gated A8A5 status queries.
use super::*;
use crate::{hid::HidDevice, win32::*};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use winapi::um::cfgmgr32::{CM_Get_Device_IDW, CM_Get_Parent, CM_Locate_DevNodeW};

pub struct EweadnX23;

const VENDOR: u16 = 0x04f3;
const PRODUCT: u16 = 0x026f;
const NAME: &str = "X23 Pro Receiver";
const WINDOWS_REPORT_BYTES: u16 = 32;
const FIRST_WAIT_MS: u32 = 1_200;
const UNAVAILABLE: &str = "X23 Pro 暂无新的接收器状态帧";

fn management(i: &HidInterface) -> bool {
    i.vendor_id == VENDOR && i.product_id == PRODUCT && i.product == NAME
        && i.usage_page == 0x000a && i.usage == 0 && i.input_len == WINDOWS_REPORT_BYTES
        && i.path.to_ascii_lowercase().contains("&mi_01&col04#")
}

fn device_instance(i: &HidInterface) -> Option<String> {
    if !management(i) { return None; }
    let path = i.path.to_ascii_lowercase();
    let parts: Vec<_> = path.split('#').collect();
    if parts.len() != 4 || parts[0] != r"\\?\hid" || parts[2].is_empty()
        || parts[3].is_empty() || path.contains('\0')
        || parts[1].contains('\\') || parts[2].contains('\\') { return None; }
    let fields: Vec<_> = parts[1].split('&').collect();
    for required in ["vid_04f3", "pid_026f", "mi_01", "col04"] {
        if fields.iter().filter(|field| **field == required).count() != 1 { return None; }
    }
    if fields.iter().filter(|field| field.starts_with("vid_")).count() != 1
        || fields.iter().filter(|field| field.starts_with("pid_")).count() != 1
        || fields.iter().filter(|field| field.starts_with("mi_")).count() != 1
        || fields.iter().filter(|field| field.starts_with("col")).count() != 1 { return None; }
    Some(format!("hid\\{}\\{}", parts[1], parts[2]))
}

fn physical_parent(name: &str) -> bool {
    let parts: Vec<_> = name.split('\\').collect();
    if parts.len() != 3 || parts[0] != "usb" || parts[2].is_empty() { return false; }
    let fields: Vec<_> = parts[1].split('&').collect();
    fields.len() == 2 && fields.contains(&"vid_04f3") && fields.contains(&"pid_026f")
}

fn usb_parent(i: &HidInterface) -> Option<String> {
    let mut instance = to_wide(&device_instance(i)?);
    let mut node = 0;
    if unsafe { CM_Locate_DevNodeW(&mut node, instance.as_mut_ptr(), 0) } != 0 { return None; }
    for _ in 0..8 {
        let mut parent = 0;
        if unsafe { CM_Get_Parent(&mut parent, node, 0) } != 0 { return None; }
        let mut buffer = [0u16; 512];
        if unsafe { CM_Get_Device_IDW(parent, buffer.as_mut_ptr(), buffer.len() as u32, 0) } != 0 {
            return None;
        }
        let length = buffer.iter().position(|c| *c == 0)?;
        let name = String::from_utf16(&buffer[..length]).ok()?.to_ascii_lowercase();
        if physical_parent(&name) { return Some(name); }
        node = parent;
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    report_id: u8,
    windows_bytes: u16,
}

fn prove_input(api: &HidApi, i: &HidInterface) -> Option<Layout> {
    if !management(i) || device_instance(i).is_none() { return None; }
    let report_id = descriptor::Descriptor::open(api, i)?
        .single_input_byte_report_id(i, WINDOWS_REPORT_BYTES)?;
    [0, 4].contains(&report_id).then_some(Layout {
        report_id,
        windows_bytes: WINDOWS_REPORT_BYTES,
    })
}

fn select_with(
    interfaces: &[HidInterface],
    mut parent: impl FnMut(&HidInterface) -> Option<String>,
    mut proof: impl FnMut(&HidInterface) -> Option<Layout>,
) -> Vec<(&HidInterface, String, Layout)> {
    let mut groups: BTreeMap<String, Vec<&HidInterface>> = BTreeMap::new();
    for i in interfaces.iter().filter(|i| management(i)) {
        let Some(key) = parent(i).filter(|key| physical_parent(key)) else {
            return Vec::new();
        };
        groups.entry(key).or_default().push(i);
    }
    let mut out = Vec::new();
    for (parent, members) in groups {
        let [i] = members.as_slice() else { continue; };
        if let Some(layout) = proof(i) { out.push((*i, parent, layout)); }
    }
    out
}

fn target(i: &HidInterface, parent: &str) -> Target {
    let mut target = Target::new(BackendId::EweadnX23, i, 0);
    target.key = crate::device::stable_key(&format!("eweadn-x23:{parent}"));
    target.name = "EWEADN X23 Pro".into();
    target.family = DeviceFamily::Mouse;
    target.verified_identity = true;
    target
}

fn percent(frame: &[u8], layout: Layout) -> Option<u8> {
    if frame.len() != usize::from(layout.windows_bytes) || frame[0] != layout.report_id
        || frame.iter().all(|byte| *byte == 0) || frame[4] > 100 { return None; }
    Some(frame[4])
}

fn snapshot(target: &Target, level: u8, measured_at: Instant) -> Snapshot {
    Snapshot {
        target: target.clone(),
        battery: Some(Battery {
            percent: Some(level),
            estimated_percent: None,
            charging: None,
            voltage_mv: None,
            approximate: false,
            level: None,
        }),
        dpi: Dpi::default(),
        polling_rate: Default::default(),
        sensor_mode: Default::default(),
        connected: true,
        battery_at: Some(measured_at),
        battery_unavailable: false,
    }
}

fn current(
    api: &HidApi,
    original: &Target,
) -> Result<(HidInterface, String, Layout), String> {
    let interfaces = crate::hid::enumerate_all_report(api)?.interfaces;
    let candidates = select_with(&interfaces, usb_parent, |i| prove_input(api, i));
    candidates
        .into_iter()
        .find(|(i, _, _)| original.hid().is_ok_and(|target|
            i.path.eq_ignore_ascii_case(&target.path)))
        .map(|(i, parent, layout)| (i.clone(), parent, layout))
        .ok_or_else(|| UNAVAILABLE.into())
}

// The A8A5 PID also belongs to unrelated mice, including HJS S1-V2 and MX301.
// Only use the X23 layouts reported in #123 and #129, never the keyboard probes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum X23Receiver { Pro, Max }

fn receiver(i: &HidInterface) -> Option<X23Receiver> {
    if (i.vendor_id, i.product_id, i.usage_page, i.usage, i.feature_len)
        != (0xa8a5, 0x2255, 0xff01, 0x10, 0) { return None; }
    match (i.product.trim().to_ascii_lowercase().as_str(), i.input_len, i.output_len) {
        ("eweadn x23pro" | "eweadn x23 pro", 64, 64) => Some(X23Receiver::Pro),
        ("eweadn x23max" | "eweadn x23 max", 65, 65) => Some(X23Receiver::Max),
        _ => None,
    }
}

fn receiver_target(api: &HidApi, i: &HidInterface, interfaces: &[HidInterface]) -> Option<Target> {
    let model = receiver(i)?;
    let group = channel::collection_group(i);
    if interfaces.iter().filter(|s| receiver(s).is_some() && channel::collection_group(s) == group)
        .count() != 1 { return None; }
    let id = if model == X23Receiver::Pro { 0xf0 } else { 0 };
    if !descriptor::Descriptor::open(api, i)?.only_input_output_report(i, id, i.input_len) {
        return None;
    }
    let mut t = Target::new(BackendId::EweadnX23, i, 0);
    t.family = DeviceFamily::Mouse;
    t.name = i.product.trim().to_owned();
    Some(t)
}

fn receiver_query(model: X23Receiver) -> Vec<u8> {
    let mut p = match model {
        X23Receiver::Pro => vec![0xf0, 0x30, 0xa5, 0x0b, 0x2e, 1, 1, 1],
        X23Receiver::Max => vec![0, 0x55, 0x30, 1, 0x0b, 0x2e, 1, 1, 1],
    };
    p.resize(if model == X23Receiver::Pro { 64 } else { 65 }, 0);
    p
}

fn receiver_level(model: X23Receiver, frame: &[u8]) -> Option<(u8, bool)> {
    let data = match model {
        X23Receiver::Pro if frame.len() == 64 && frame.starts_with(&[0xf0, 0x30]) => frame,
        X23Receiver::Max if frame.len() == 65 && matches!(frame, [0, 0xaa | 0x55 | 0xf0, 0x30, ..]) => &frame[1..],
        _ => return None,
    };
    // #129: this exact fixed 100% sentinel also occurs with the mouse off.
    // Ignore it even when a transport adds nonzero trailing padding.
    if data.starts_with(&[0xf0, 0x30, 0xa5, 0x95, 0x2e, 1, 1, 1, 100, 0])
        || !(1..=100).contains(&data[8]) || data[9] > 2 { return None; }
    Some((data[8], data[9] != 0))
}

// The five-second schedule belongs to the passive 04F3 listener. Avoid
// repeatedly waking active receivers on that schedule or during UI activity.
fn query_due(next: &mut BTreeMap<String, Instant>, key: &str, now: Instant) -> bool {
    next.retain(|_, until| *until > now);
    if next.contains_key(key) { return false; }
    next.insert(key.to_owned(), now + Duration::from_secs(30));
    true
}

fn read_receiver(api: &HidApi, original: &Target, model: X23Receiver) -> Result<Snapshot, String> {
    static NEXT: std::sync::Mutex<BTreeMap<String, Instant>> = std::sync::Mutex::new(BTreeMap::new());
    let i = original.hid()?;
    let lock = channel::lock(&channel::collection_group(i));
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if !query_due(&mut NEXT.lock().unwrap_or_else(|e| e.into_inner()), &original.key, Instant::now()) {
        return Err(UNAVAILABLE.into());
    }
    let scan = enumeration::scan(api)?;
    let current = scan.interfaces.iter().find(|s| s.path.eq_ignore_ascii_case(&i.path)
        && s.serial == i.serial && receiver(s) == Some(model)).ok_or(UNAVAILABLE)?;
    let mut t = receiver_target(api, current, &scan.interfaces)
        .filter(|t| t.key == original.key && original.address == 0).ok_or(UNAVAILABLE)?;
    let packet = receiver_query(model);
    let mut device = HidDevice::open(current)?;
    let started = Instant::now();
    let reply = device.transact(&packet, 600, |r| receiver_level(model, r).is_some());
    trace::record(current, BackendId::EweadnX23, "query-x23", packet[0].into(), 0x30,
        packet.len(), reply.as_ref().map_or(0, Vec::len), started,
        if reply.is_some() { trace::Outcome::Ok } else { trace::Outcome::NoReply });
    let (level, charging) = reply.as_deref().and_then(|r| receiver_level(model, r)).ok_or(UNAVAILABLE)?;
    t.verified_identity = true;
    let mut result = snapshot(&t, level, Instant::now());
    if let Some(b) = &mut result.battery { b.charging = Some(charging); }
    Ok(result)
}

impl DeviceBackend for EweadnX23 {
    fn discover(&self, api: &HidApi, interfaces: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(select_with(interfaces, usb_parent, |i| prove_input(api, i))
            .into_iter()
            .map(|(i, parent, _)| target(i, &parent))
            .chain(interfaces.iter().filter_map(|i| receiver_target(api, i, interfaces)))
            .collect())
    }

    fn read(&self, api: &HidApi, original: &Target, _: bool) -> Result<Snapshot, String> {
        if original.backend != BackendId::EweadnX23 { return Err(UNAVAILABLE.into()); }
        if let Some(model) = receiver(original.hid()?) {
            return read_receiver(api, original, model);
        }
        let (interface, parent, layout) = current(api, original)?;
        let current_target = target(&interface, &parent);
        if current_target.key != original.key { return Err(UNAVAILABLE.into()); }
        let mut input = HidDevice::open_read_only(&interface)
            .map_err(|_| "X23 Pro 接收器不可读取".to_string())?;
        let deadline = Instant::now() + Duration::from_millis(u64::from(FIRST_WAIT_MS));
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let Some(frame) = input.read_report(left.as_millis().max(1) as u32) else {
                break;
            };
            if let Some(level) = percent(&frame, layout) {
                return Ok(snapshot(&current_target, level, Instant::now()));
            }
        }
        Err(UNAVAILABLE.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface() -> HidInterface {
        HidInterface {
            path: r"\\?\hid#vid_04f3&pid_026f&mi_01&col04#7&fixture&0&0000#{hid}".into(),
            serial: String::new(),
            product: NAME.into(),
            vendor_id: VENDOR,
            product_id: PRODUCT,
            usage_page: 0x000a,
            usage: 0,
            input_len: WINDOWS_REPORT_BYTES,
            output_len: WINDOWS_REPORT_BYTES,
            feature_len: 0,
        }
    }
    fn parent() -> String { r"usb\vid_04f3&pid_026f\fixture".into() }
    fn frame(report_id: u8, level: u8) -> Vec<u8> {
        let mut frame = vec![0; usize::from(WINDOWS_REPORT_BYTES)];
        frame[0] = report_id;
        frame[1..=3].copy_from_slice(&[1, 2, 3]);
        frame[4] = level;
        frame
    }

    #[test]
    fn active_receivers_skip_fast_ticks_independently() {
        let now = Instant::now();
        let mut next = BTreeMap::new();
        assert!(query_due(&mut next, "first", now));
        assert!(!query_due(&mut next, "first", now + Duration::from_secs(5)));
        assert!(query_due(&mut next, "second", now + Duration::from_secs(10)));
        assert!(query_due(&mut next, "first", now + Duration::from_secs(30)));
        assert!(query_due(&mut next, "first", now + Duration::from_secs(60)));
        assert_eq!(next.len(), 1);
    }

    #[test]
    fn freq_variants_reject_shared_pid_echo_short_frames_and_offline_full() {
        for (model, name, len) in [(X23Receiver::Pro, "EWEADN X23Pro", 64),
            (X23Receiver::Max, "EWEADN X23Max", 65)] {
            let mut i = interface();
            i.vendor_id = 0xa8a5;
            i.product_id = 0x2255;
            i.usage_page = 0xff01;
            i.usage = 0x10;
            i.input_len = len;
            i.output_len = len;
            i.feature_len = 0;
            i.product = name.into();
            assert_eq!(receiver(&i), Some(model));
            for unrelated in ["HJS S1-V2", "MX301 PRO_2.4G", "EWEADN X23SE", ""] {
                i.product = unrelated.into();
                assert!(receiver(&i).is_none());
            }
            let mut frame = receiver_query(model);
            assert!(receiver_level(model, &frame).is_none());
            let offset = usize::from(model == X23Receiver::Max);
            if offset == 1 { frame[1] = 0xaa; }
            frame[offset + 3] = 0x95;
            frame[offset + 8] = 58;
            frame[offset + 9] = 1;
            assert_eq!(receiver_level(model, &frame), Some((58, true)));
            for n in 0..frame.len() { assert!(receiver_level(model, &frame[..n]).is_none()); }
            frame[offset + 8] = 101;
            assert!(receiver_level(model, &frame).is_none());
            if offset == 0 {
                frame[8] = 100;
                frame[9] = 0;
                assert!(receiver_level(model, &frame).is_none());
            }
        }
    }

    #[test]
    fn only_the_exact_x23_receiver_collection_is_selected() {
        let exact = interface();
        assert!(management(&exact));
        for mutate in [
            |i: &mut HidInterface| i.product = "X23 Receiver".into(),
            |i: &mut HidInterface| i.usage_page = 1,
            |i: &mut HidInterface| i.path = i.path.replace("col04", "col03"),
            |i: &mut HidInterface| i.path = i.path.replace("mi_01", "mi_02"),
            |i: &mut HidInterface| i.input_len = 31,
        ] {
            let mut wrong = exact.clone();
            mutate(&mut wrong);
            assert!(!management(&wrong));
        }
    }

    #[test]
    fn numbered_and_unnumbered_windows_reports_use_the_same_battery_offset() {
        for id in [0, 4] {
            let layout = Layout { report_id: id, windows_bytes: WINDOWS_REPORT_BYTES };
            for level in [0, 1, 50, 100] {
                let mut raw = frame(id, level);
                if level == 0 { raw[1] = 1; }
                assert_eq!(percent(&raw, layout), Some(level));
            }
            let mut wrong_id = frame(id, 50);
            wrong_id[0] = if id == 0 { 4 } else { 0 };
            assert!(percent(&wrong_id, layout).is_none());
            assert!(percent(&frame(id, 101), layout).is_none());
            assert!(percent(&vec![0; usize::from(WINDOWS_REPORT_BYTES)], layout).is_none());
            assert!(percent(&frame(id, 50)[..31], layout).is_none());
        }
    }

    #[test]
    fn duplicate_or_parentless_candidates_never_open_an_input_stream() {
        let first = interface();
        let mut second = first.clone();
        second.path = second.path.replace("fixture", "other");
        let layout = Layout { report_id: 4, windows_bytes: WINDOWS_REPORT_BYTES };
        assert_eq!(
            select_with(std::slice::from_ref(&first), |_| Some(parent()), |_| Some(layout)).len(),
            1
        );
        assert!(select_with(std::slice::from_ref(&first), |_| None, |_| Some(layout)).is_empty());
        assert!(select_with(
            &[first.clone(), second],
            |_| Some(parent()),
            |_| Some(layout)
        )
        .is_empty());
    }
}
