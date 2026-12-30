//! Rapoo 24AE:1851, 185A and 1230 battery queries over Output BA and GET_REPORT(Input).
//! Only the 185A and 1230 siblings also support two read-only DPI block requests.
mod vt9;
#[cfg(test)]
pub(crate) use vt9::tests::{replay_dpi, replay_vt1};
use super::*;
use crate::win32::*;
use std::time::{Duration, Instant};
use winapi::shared::hidclass::IOCTL_HID_GET_INPUT_REPORT;

pub struct RapooLegacy;
const REPORT: u8 = 0xba;
const LENGTH: u16 = 32;
const UNAVAILABLE: &str = "设备暂未响应，请唤醒或检查连接后重试";

pub(super) fn supports_vt9_query(product_id: u16) -> bool {
    matches!(product_id, 0x185a | 0x1230)
}

fn management(i: &HidInterface) -> bool {
    i.vendor_id == 0x24ae && i.product_id == 0x1851
        && i.usage_page == 0xff00 && i.usage == 0x0e
}

fn control(i: &HidInterface) -> bool {
    if !management(i) || i.input_len != LENGTH || i.output_len != LENGTH || i.feature_len != 0 {
        return false;
    }
    // The community capture identifies col04 as this receiver's command channel.
    // Its col05 status stream and other 33/513-byte interfaces are unrelated.
    let path = i.path.to_ascii_lowercase();
    path.split('#').nth(1).is_some_and(|part| part.split('&').any(|field| field == "col04"))
}

fn candidates(interfaces: &[HidInterface]) -> Vec<&HidInterface> {
    interfaces.iter().filter(|i| control(i) && interfaces.iter().filter(|other|
        management(other) && channel::collection_group(i) == channel::collection_group(other)
    ).count() == 1).collect()
}

fn proven(api: &HidApi, i: &HidInterface) -> bool {
    control(i) && descriptor::Descriptor::open(api, i)
        .is_some_and(|d| d.only_input_output_report(i, REPORT, LENGTH))
}

fn target(i: &HidInterface) -> Target {
    let mut t = Target::new(BackendId::RapooLegacy, i, 0);
    // Neither the shared USB name nor 1851 identifies the paired retail model.
    t.name = "Rapoo VT 2.4G".into();
    t.family = DeviceFamily::Mouse;
    t
}

fn request() -> [u8; LENGTH as usize] {
    let mut p = [0; LENGTH as usize];
    p[..4].copy_from_slice(&[REPORT, 0xa5, 0xaa, 0]);
    p
}

fn battery(r: &[u8]) -> Option<Battery> {
    // Windows may replace the report-ID slot with the status byte. The other
    // documented layout retains BA before the 31-byte response body.
    let data = match (r.len(), r.first()) {
        (32, Some(&REPORT)) => &r[1..],
        (31 | 32, Some(&1)) => r,
        _ => return None,
    };
    if data[0] != 1 || !matches!(data[1], 1 | 2) || data[2] > 100 { return None; }
    // Marker 0 is an EEPROM block response, not a zero-percent battery.
    Some(Battery { percent: Some(data[2]), charging: Some(data[1] == 2),
        estimated_percent: None, voltage_mv: None, approximate: false, level: None })
}

fn vt9_battery(r: &[u8], short_replies: bool) -> Option<Battery> {
    if let Some(b) = battery(r) {
        return Some(b);
    }
    if !short_replies { return None; }
    let data = match r {
        [REPORT, rest @ ..] if rest.len() == 3 => rest,
        _ if r.len() == 3 => r,
        _ => return None,
    };
    if data[0] != 1 || !matches!(data[1], 1 | 2) || data[2] > 100 { return None; }
    Some(Battery {
        percent: Some(data[2]),
        charging: Some(data[1] == 2),
        estimated_percent: None,
        voltage_mv: None,
        approximate: false,
        level: None,
    })
}

fn query_vt9_battery(io: &mut impl Transport, short_replies: bool) -> Option<Battery> {
    io.send(&request(), 250).ok()?;
    if !short_replies {
        io.wait(50);
        let reply = io.receive(REPORT, 500).ok()?;
        return vt9_battery(&reply, false)
            .filter(|b| b.percent != Some(0) || b.charging == Some(true));
    }
    // 24AE:1230 returns 2-byte [0x02, 0x00] while busy (~50-100ms), then 3-byte [0x01, state, pct].
    // Never resend the query; only poll GET_INPUT_REPORT up to a bounded deadline.
    let deadline = Instant::now() + Duration::from_millis(400);
    for attempt in 0..16 {
        io.wait(if attempt == 0 { 25 } else { 20 });
        let left = deadline.checked_duration_since(Instant::now())?;
        let reply = io.receive(REPORT, left.as_millis().max(1) as u32).ok()?;
        let data = match reply.as_slice() {
            [REPORT, rest @ ..] if reply.len() == 32 || rest.len() == 3 => rest,
            _ => &reply,
        };
        let &status = data.first()?;
        // A delayed config block (marker 0) can also arrive after a busy reply.
        // It is never a battery sample. Keep polling without resending the query.
        if status != 1 || data.get(1) == Some(&0) {
            continue;
        }
        return vt9_battery(&reply, true)
            .filter(|b| b.percent != Some(0) || b.charging == Some(true));
    }
    None
}

trait Transport {
    fn send(&mut self, packet: &[u8], timeout_ms: u32) -> Result<(), String>;
    fn receive(&mut self, report_id: u8, timeout_ms: u32) -> Result<Vec<u8>, String>;
    fn pause(&self) {}
    fn wait(&self, _ms: u64) {}
}

struct NativeTransport {
    handle: Handle,
    capture_path: String,
    reply_bytes: Option<usize>,
    vt9: bool,
    short_replies: bool,
}

impl NativeTransport {
    fn open(i: &HidInterface) -> Result<Self, String> {
        let handle = unsafe { CreateFileW(to_wide(&i.path).as_ptr(), GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE, core::ptr::null_mut(), OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED, core::ptr::null_mut()) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return Err(crate::tr!("暂时无法连接设备，请确认未被其他软件占用").into());
        }
        let vt9 = supports_vt9_query(i.product_id)
            && (i.vendor_id, i.usage_page, i.usage, i.input_len, i.output_len, i.feature_len)
                == (0x24ae, 0xff00, 0xe, LENGTH, LENGTH, 0);
        Ok(Self {
            handle,
            capture_path: i.path.clone(),
            reply_bytes: None,
            vt9,
            short_replies: vt9 && i.product_id == 0x1230,
        })
    }

    fn transfer(&mut self, timeout_ms: u32,
        operation: impl FnOnce(Handle, &mut Overlapped, &mut u32) -> i32) -> Result<usize, String> {
        let event = unsafe { CreateEventW(core::ptr::null_mut(), 1, 0, core::ptr::null()) };
        if event.is_null() || event == INVALID_HANDLE_VALUE {
            return Err(crate::tr!("暂时无法建立设备通信，请重试").into());
        }
        let mut ov = Overlapped { h_event: event, ..Default::default() };
        let mut count = 0;
        let result = (|| {
            if operation(self.handle, &mut ov, &mut count) == 0 {
                if last_error() != ERROR_IO_PENDING {
                    return Err(crate::tr!("与设备通信失败，请检查连接后重试").into());
                }
                if unsafe { WaitForSingleObject(event, timeout_ms) } != WAIT_OBJECT_0 {
                    // The kernel must finish cancellation before the caller's
                    // buffer, this OVERLAPPED or its event is released.
                    unsafe {
                        CancelIoEx(self.handle, &mut ov);
                        GetOverlappedResult(self.handle, &mut ov, &mut count, 1);
                    }
                    return Err(crate::tr!("等待设备响应超时，请轻动设备唤醒后再试").into());
                }
                if unsafe { GetOverlappedResult(self.handle, &mut ov, &mut count, 0) } == 0 {
                    return Err(crate::tr!("与设备通信失败，请检查连接后重试").into());
                }
            }
            Ok(count as usize)
        })();
        unsafe { CloseHandle(event); }
        result
    }

    fn send_with(&mut self, packet: &[u8], timeout_ms: u32,
        transfer: impl FnOnce(&mut Self, &[u8], u32) -> Result<usize, String>) -> Result<(), String> {
        if packet != request() && !(self.vt9 && vt9::allowed(packet)) { return Err(UNAVAILABLE.into()); }
        let result = transfer(self, packet, timeout_ms);
        let success = result.as_ref().is_ok_and(|sent| *sent == packet.len());
        crate::capture::record(&self.capture_path, "write", packet, success);
        result?;
        if !success { return Err(crate::tr!("与设备通信失败，请检查连接后重试").into()); }
        Ok(())
    }

    fn receive_with(&mut self, report_id: u8, timeout_ms: u32,
        transfer: impl FnOnce(&mut Self, &mut [u8], u32) -> Result<usize, String>) -> Result<Vec<u8>, String> {
        if report_id != REPORT { return Err(UNAVAILABLE.into()); }
        self.reply_bytes = None;
        let mut packet = vec![0; usize::from(LENGTH)];
        packet[0] = report_id;
        let result = transfer(self, &mut packet, timeout_ms);
        crate::hid::capture_control_result(&self.capture_path, "get-input", &packet,
            result.as_ref().ok().copied(), false);
        let received = result?;
        self.reply_bytes = Some(received);
        let valid_len = if self.short_replies {
            (2..=usize::from(LENGTH)).contains(&received)
        } else {
            matches!(received, 31 | 32)
        };
        if !valid_len { return Err(UNAVAILABLE.into()); }
        packet.truncate(received);
        Ok(packet)
    }
}

impl Drop for NativeTransport {
    fn drop(&mut self) { unsafe { CloseHandle(self.handle); } }
}

impl Transport for NativeTransport {
    fn send(&mut self, packet: &[u8], timeout_ms: u32) -> Result<(), String> {
        // This transport exposes no general register/write command path.
        self.send_with(packet, timeout_ms, |transport, packet, timeout| {
            transport.transfer(timeout, |handle, overlapped, count| unsafe {
                WriteFile(handle, packet.as_ptr().cast(), packet.len() as u32, count, overlapped)
            })
        })
    }

    fn receive(&mut self, report_id: u8, timeout_ms: u32) -> Result<Vec<u8>, String> {
        self.receive_with(report_id, timeout_ms, |transport, packet, timeout| {
            transport.transfer(timeout, |handle, overlapped, count| unsafe {
                DeviceIoControl(handle, IOCTL_HID_GET_INPUT_REPORT,
                    packet.as_mut_ptr().cast(), packet.len() as u32,
                    packet.as_mut_ptr().cast(), packet.len() as u32, count, overlapped)
            })
        })
    }

    fn pause(&self) { std::thread::sleep(Duration::from_millis(250)); }
    fn wait(&self, ms: u64) { std::thread::sleep(Duration::from_millis(ms)); }
}

fn read_with(t: &Target, transport: &mut impl Transport) -> Result<Snapshot, String> {
    let i = t.hid()?;
    if t.backend != BackendId::RapooLegacy || !control(i) { return Err(UNAVAILABLE.into()); }
    // No retry: this family does not echo a transaction or the battery command.
    transport.send(&request(), 250)?;
    transport.pause();
    let response = transport.receive(REPORT, 500)?;
    let battery = battery(&response).ok_or(UNAVAILABLE)?;
    let mut target = target(i);
    target.verified_identity = true;
    Ok(Snapshot { target, battery: Some(battery), battery_at: Some(Instant::now()),
        battery_unavailable: false, connected: true, dpi: Dpi::default(),
        polling_rate: Default::default() ,
        sensor_mode: Default::default(),})
}

// #146 / #180: VT9 Pro 1K and VT1 PRO have a separate 32-byte command collection. Keep the
// passive device identity and never route them through the 1851 discovery.
fn vt9_command<'a>(listener: &HidInterface, interfaces: &'a [HidInterface]) -> Option<&'a HidInterface> {
    if !supports_vt9_query(listener.product_id)
        || (listener.vendor_id, listener.usage_page, listener.usage,
            listener.input_len, listener.output_len, listener.feature_len)
            != (0x24ae, 0xff00, 2, 7, 7, 0) { return None; }
    let group = channel::collection_group(listener);
    let mut matches = interfaces.iter().filter(|i| {
        (i.vendor_id, i.product_id, i.usage_page, i.usage, i.input_len, i.output_len, i.feature_len)
            == (0x24ae, listener.product_id, 0xff00, 0xe, LENGTH, LENGTH, 0)
            && i.serial == listener.serial && channel::collection_group(i) == group
            && !i.path.eq_ignore_ascii_case(&listener.path)
    });
    let command = matches.next()?;
    matches.next().is_none().then_some(command)
}

pub(super) fn vt9_status(api: &HidApi, listener: &HidInterface) -> Option<(Option<Battery>, Dpi)> {
    if !supports_vt9_query(listener.product_id) { return None; }
    let lock = channel::lock(&channel::collection_group(listener));
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let scan = enumeration::scan(api).ok()?;
    scan.interfaces.iter().find(|s| s.path.eq_ignore_ascii_case(&listener.path)
        && s.serial == listener.serial && s.product == listener.product
        && (s.vendor_id,s.product_id,s.usage_page,s.usage,s.input_len,s.output_len,s.feature_len)
            == (0x24ae,listener.product_id,0xff00,2,7,7,0))?;
    let i = vt9_command(listener, &scan.interfaces)?;
    let d = descriptor::Descriptor::open(api, i)?;
    if !d.initialized_input_output_report(i, REPORT, LENGTH)
        && !d.only_input_output_report(i, REPORT, LENGTH) { return None; }
    let mut io = NativeTransport::open(i).ok()?;
    let short_replies = io.short_replies;
    let started = Instant::now();
    let result = query_vt9_battery(&mut io, short_replies);
    trace::record(i, BackendId::RapooVt3Pro, "query-vt9", 0xaa, REPORT, LENGTH.into(),
        io.reply_bytes.unwrap_or(0), started, if result.is_some() { trace::Outcome::Ok }
        else if io.reply_bytes.is_some() { trace::Outcome::InvalidData } else { trace::Outcome::NoReply });
    let started = Instant::now();
    io.reply_bytes = None;
    let dpi = vt9::read(&mut io, short_replies);
    trace::record(i, BackendId::RapooVt3Pro, "query-config", 0xa4, REPORT, LENGTH.into(),
        io.reply_bytes.unwrap_or(0), started, if dpi.is_some() { trace::Outcome::Ok }
        else if io.reply_bytes.is_some() { trace::Outcome::InvalidData } else { trace::Outcome::NoReply });
    Some((result, dpi.unwrap_or_default()))
}

impl DeviceBackend for RapooLegacy {
    fn discover(&self, api: &HidApi, interfaces: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(candidates(interfaces).into_iter().filter(|i| proven(api, i)).map(target).collect())
    }

    fn read(&self, api: &HidApi, t: &Target, _: bool) -> Result<Snapshot, String> {
        let i = t.hid()?;
        if t.backend != BackendId::RapooLegacy || !proven(api, i) { return Err(UNAVAILABLE.into()); }
        let lock = channel::lock(&channel::collection_group(i));
        let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
        let started = Instant::now();
        let mut transport = match NativeTransport::open(i) {
            Ok(transport) => transport,
            Err(error) => {
                trace::record(i, BackendId::RapooLegacy, "query-battery", 0xaa, REPORT,
                    0, 0, started, trace::Outcome::NoReply);
                return Err(error);
            }
        };
        let result = read_with(t, &mut transport);
        trace::record(i, BackendId::RapooLegacy, "query-battery", 0xaa, REPORT,
            usize::from(LENGTH), transport.reply_bytes.unwrap_or(0), started,
            if result.is_ok() { trace::Outcome::Ok }
            else if transport.reply_bytes.is_some() { trace::Outcome::InvalidData }
            else { trace::Outcome::NoReply });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vt9_only_queries_its_own_unambiguous_command_collection() {
        for pid in [0x185a, 0x1230] {
            let mut command = interface("vt9");
            command.product_id = pid;
            command.path = format!(r"\\?\hid#vid_24ae&pid_{pid:04x}&mi_01&col04#8&abc&0003#{{hid}}");
            let mut listener = command.clone();
            listener.path = command.path.replace("col04", "col05").replace("0003", "0004");
            listener.usage = 2;
            listener.input_len = 7;
            listener.output_len = 7;
            let mut other = command.clone();
            other.path = other.path.replace("abc", "xyz");
            let mut mismatched = command.clone();
            mismatched.product_id = if pid == 0x185a { 0x1230 } else { 0x185a };
            mismatched.path = mismatched.path.replace(&format!("{pid:04x}"), &format!("{:04x}", mismatched.product_id));
            assert!(vt9_command(&listener, &[other]).is_none());
            assert!(vt9_command(&listener, &[mismatched]).is_none());
            assert!(vt9_command(&listener, std::slice::from_ref(&command)).is_some());
            assert!(vt9_command(&listener, &[command.clone(), command.clone()]).is_none());
            assert!(!control(&command));
        }
        let mut unsupported = interface("unsupported");
        unsupported.product_id = 0x1205;
        unsupported.path = r"\\?\hid#vid_24ae&pid_1205&mi_01&col04#8&abc&0003#{hid}".into();
        let mut unsupported_listener = unsupported.clone();
        unsupported_listener.path = unsupported.path.replace("col04", "col05").replace("0003", "0004");
        unsupported_listener.usage = 2;
        unsupported_listener.input_len = 7;
        unsupported_listener.output_len = 7;
        assert!(vt9_command(&unsupported_listener, &[unsupported]).is_none());
        let mut vt3 = unsupported_listener;
        vt3.product_id = 0x1244;
        assert!(!supports_vt9_query(0x1205) && !supports_vt9_query(0x1244) && !supports_vt9_query(0x1851));
        assert!(vt9_command(&vt3, &[]).is_none());
    }

    fn interface(instance: &str) -> HidInterface {
        HidInterface { path: format!(r"\\?\hid#vid_24ae&pid_1851&mi_01&col04#8&{instance}&0004#{{hid}}"),
            vendor_id: 0x24ae, product_id: 0x1851, usage_page: 0xff00, usage: 0x0e,
            input_len: 32, output_len: 32, feature_len: 0,
            product: "Rapoo Gaming Device".into(), serial: "shared".into() }
    }

    fn frame(percent: u8, state: u8, length: usize) -> Vec<u8> {
        let mut r = vec![0; length];
        r[..3].copy_from_slice(&[1, state, percent]);
        r
    }

    #[test]
    fn native_capture_keeps_replies_before_length_validation_and_records_failures() {
        let interface = interface("native-capture");
        for returned in [Some(0), Some(3), Some(31), Some(32), Some(33), None] {
            let capture = crate::hid::capture_test_support::CaptureGuard::start(&interface);
            let mut transport = std::mem::ManuallyDrop::new(NativeTransport {
                handle: core::ptr::null_mut(), capture_path: interface.path.clone(), reply_bytes: None, vt9: false,
                short_replies: false,
            });
            transport.send_with(&request(), 250, |_, packet, timeout| {
                assert_eq!(packet, request());
                assert_eq!(timeout, 250);
                Ok(packet.len())
            }).unwrap();
            let response = frame(91, 1, 32);
            let result = transport.receive_with(REPORT, 500, |_, packet, timeout| {
                assert_eq!(timeout, 500);
                assert_eq!(packet[0], REPORT);
                packet.copy_from_slice(&response);
                returned.ok_or_else(|| "cancelled".into())
            });
            assert_eq!(result.is_ok(), matches!(returned, Some(31 | 32)));
            if let Ok(report) = result { assert_eq!(battery(&report).unwrap().percent, Some(91)); }
            let records = capture.transfers();
            assert_eq!(records.len(), 2);
            assert_eq!(records[0]["api"], "write");
            assert_eq!(records[0]["hex"], format!("BAA5AA{}", "00".repeat(29)));
            assert_eq!(records[0]["success"], true);
            assert_eq!(records[1]["api"], "get-input");
            let expected = response[..returned.unwrap_or(0).min(response.len())].iter()
                .map(|byte| format!("{byte:02X}")).collect::<String>();
            assert_eq!(records[1]["hex"], expected);
            assert_eq!(records[1]["success"], returned.is_some());
            assert_eq!(transport.reply_bytes, returned);
        }
        for sent in [Ok(0), Ok(31), Err("cancelled".into())] {
            let capture = crate::hid::capture_test_support::CaptureGuard::start(&interface);
            let mut transport = std::mem::ManuallyDrop::new(NativeTransport {
                handle: core::ptr::null_mut(), capture_path: interface.path.clone(), reply_bytes: None, vt9: false,
                short_replies: false,
            });
            assert!(transport.send_with(&[0; 32], 250, |_, _, _| panic!("unsafe command")).is_err());
            let mut dpi = [0;32];
            dpi[..6].copy_from_slice(&[0xba,0xa5,0xa4,16,0x88,8]);
            assert!(transport.send_with(&dpi, 250, |_, _, _| panic!("wrong receiver")).is_err());
            assert!(transport.receive_with(0, 500, |_, _, _| panic!("unsafe report")).is_err());
            assert!(transport.send_with(&request(), 250, |_, _, _| sent).is_err());
            let records = capture.transfers();
            assert_eq!(records.len(), 1);
            assert_eq!(records[0]["api"], "write");
            assert_eq!(records[0]["success"], false);
        }
    }

    struct Fake {
        sent: Vec<Vec<u8>>,
        read: usize,
        result: Result<Vec<u8>, String>,
        fail_send: bool,
    }
    impl Transport for Fake {
        fn send(&mut self, packet: &[u8], timeout: u32) -> Result<(), String> {
            assert_eq!(timeout, 250);
            self.sent.push(packet.to_vec());
            if self.fail_send { Err("write failed".into()) } else { Ok(()) }
        }
        fn receive(&mut self, id: u8, timeout: u32) -> Result<Vec<u8>, String> {
            assert_eq!((id, timeout), (REPORT, 500));
            self.read += 1;
            self.result.clone()
        }
    }

    #[test]
    fn legacy_receiver_control_is_separate_from_nrf54l_status_and_firmware_interfaces() {
        let i = interface("one");
        assert!(control(&i));
        for (vid, pid, page, usage, input, output, feature) in [
            (0x24ae, 0x1415, 0xff00, 2, 19, 19, 0),
            (0x24ae, 0x1851, 0xff00, 2, 7, 0, 0),
            (0x24ae, 0x1851, 0xff00, 0x0f, 0, 0, 33),
            (0x24ae, 0x1851, 0xff00, 0x0e, 33, 33, 0),
            (0x24ae, 0x1851, 0xff00, 0x0e, 513, 513, 0),
            (0x24ae, 0x1851, 1, 2, 32, 32, 0),
            (0x24ae, 0x1205, 0xff00, 0x0e, 32, 32, 0),
            (0x046d, 0x1851, 0xff00, 0x0e, 32, 32, 0),
        ] {
            let mut wrong = i.clone();
            wrong.vendor_id = vid; wrong.product_id = pid; wrong.usage_page = page;
            wrong.usage = usage; wrong.input_len = input; wrong.output_len = output;
            wrong.feature_len = feature;
            assert!(!control(&wrong));
        }
        let mut sibling = i.clone();
        sibling.path = sibling.path.replace("col04", "col06").replace("&0004#", "&0006#");
        assert!(candidates(&[i.clone(), sibling]).is_empty());
        let mut wrong = interface("one");
        wrong.path = "unstructured".into();
        assert!(!control(&wrong));
        let other = interface("two");
        assert_eq!(candidates(&[i.clone(), other.clone()]).len(), 2);
        assert_ne!(target(&i).key, target(&other).key);
    }

    #[test]
    fn published_battery_prefixes_and_report_id_layouts_decode_without_config_confusion() {
        // PR #76 supplies the 01 01 5B and 01 02 64 prefixes; padding is synthetic.
        for length in [31, 32] {
            let discharge = battery(&frame(91, 1, length)).unwrap();
            assert_eq!((discharge.percent, discharge.charging), (Some(91), Some(false)));
            let charged = battery(&frame(100, 2, length)).unwrap();
            assert_eq!((charged.percent, charged.charging), (Some(100), Some(true)));
        }
        let mut with_id = vec![REPORT]; with_id.extend(frame(91, 1, 31));
        assert_eq!(battery(&with_id).unwrap().percent, Some(91));
        for percent in 0..=100 {
            for state in [1, 2] {
                let b = battery(&frame(percent, state, 32)).unwrap();
                assert_eq!((b.percent, b.charging), (Some(percent), Some(state == 2)));
            }
        }
        for percent in 101..=255 { assert!(battery(&frame(percent, 1, 32)).is_none()); }
        for state in [0, 3, 0x7f, 0xff] { assert!(battery(&frame(91, state, 32)).is_none()); }
        let valid = frame(91, 1, 32);
        for length in 0..31 { assert!(battery(&valid[..length]).is_none()); }
        assert!(battery(&frame(91, 1, 33)).is_none());
        assert!(battery(&request()).is_none());
        assert!(battery(&[0; 32]).is_none());
        for status in [0, 2, 3, 0xbb] {
            let mut r = valid.clone(); r[0] = status; assert!(battery(&r).is_none());
        }
    }

    #[test]
    fn failed_busy_and_malformed_reads_never_retry_or_publish_a_new_sample() {
        let t = target(&interface("one"));
        for response in [Err("timeout".into()), Ok(vec![2; 32]), Ok(frame(91, 0, 32)), Ok(vec![1, 1, 91])] {
            let mut fake = Fake { sent: vec![], read: 0, result: response, fail_send: false };
            assert!(read_with(&t, &mut fake).is_err());
            assert_eq!((fake.sent.len(), fake.read), (1, 1));
            assert_eq!(fake.sent[0], request());
            assert!(fake.sent[0][4..].iter().all(|b| *b == 0));
        }
        let mut fake = Fake { sent: vec![], read: 0, result: Ok(frame(91, 1, 32)), fail_send: true };
        assert!(read_with(&t, &mut fake).is_err());
        assert_eq!((fake.sent.len(), fake.read), (1, 0));
        fake.fail_send = false;
        let sample = read_with(&t, &mut fake).unwrap();
        assert!(sample.connected && sample.battery_at.is_some() && !sample.battery_unavailable);
        assert_eq!(sample.battery.unwrap().percent, Some(91));
        assert!(sample.dpi.stages.is_empty() && !sample.dpi.writable && !sample.polling_rate.writable);
        let mut wrong = t; wrong.backend = BackendId::Rapoo;
        let before = fake.sent.len();
        assert!(read_with(&wrong, &mut fake).is_err());
        assert_eq!(before, fake.sent.len());
    }

    #[test]
    fn short_reply_transport_and_vt9_battery_polling_stay_isolated_to_vt1pro() {
        use std::collections::VecDeque;
        let iface = interface("vt1pro-short");
        for (returned, expected_ok) in [
            (Some(0), false), (Some(1), false), (Some(2), true), (Some(3), true),
            (Some(8), true), (Some(20), true), (Some(32), true), (Some(33), false), (None, false),
        ] {
            let mut transport = std::mem::ManuallyDrop::new(NativeTransport {
                handle: core::ptr::null_mut(),
                capture_path: iface.path.clone(),
                reply_bytes: None,
                vt9: true,
                short_replies: true,
            });
            let reply = transport.receive_with(REPORT, 500, |_, packet, _| {
                let bytes = [1u8, 1, 0x5b];
                packet[..bytes.len()].copy_from_slice(&bytes);
                returned.ok_or_else(|| "cancelled".into())
            });
            assert_eq!(reply.is_ok(), expected_ok, "returned={returned:?}");
        }

        struct Scripted {
            sent: usize,
            reads: usize,
            replies: VecDeque<Result<Vec<u8>, String>>,
        }
        impl Transport for Scripted {
            fn send(&mut self, packet: &[u8], timeout_ms: u32) -> Result<(), String> {
                assert_eq!(packet, request());
                assert_eq!(timeout_ms, 250);
                self.sent += 1;
                Ok(())
            }
            fn receive(&mut self, report_id: u8, timeout_ms: u32) -> Result<Vec<u8>, String> {
                assert_eq!(report_id, REPORT);
                assert!((1..=500).contains(&timeout_ms));
                self.reads += 1;
                self.replies.pop_front().unwrap_or_else(|| Err("empty".into()))
            }
        }

        // Skips lingering block reply (marker 0), polls through 2-byte busy, reads 3-byte 91%.
        let mut io = Scripted {
            sent: 0,
            reads: 0,
            replies: VecDeque::from([
                Ok(vec![0x01, 0x00, 0x00, 0x00, 0x02, 0x00, 0x02, 0x01]),
                Ok(vec![0x02, 0x00]),
                Ok(vec![0x01, 0x01, 0x5b]),
            ]),
        };
        let bat = query_vt9_battery(&mut io, true).unwrap();
        assert_eq!((bat.percent, bat.charging), (Some(91), Some(false)));
        assert_eq!((io.sent, io.reads), (1, 3));

        // A previous config read may complete even after the busy signal.
        let mut delayed = Scripted {
            sent: 0,
            reads: 0,
            replies: VecDeque::from([
                Ok(vec![2, 0]), Ok(vec![1, 0, 0, 0, 2, 0, 2, 1]), Ok(vec![1, 1, 91]),
            ]),
        };
        assert_eq!(query_vt9_battery(&mut delayed, true).unwrap().percent, Some(91));
        assert_eq!((delayed.sent, delayed.reads), (1, 3));

        // 0% while discharging is rejected.
        let mut zero = Scripted {
            sent: 0,
            reads: 0,
            replies: VecDeque::from([Ok(vec![0x02, 0x00]), Ok(vec![0x01, 0x01, 0x00])]),
        };
        assert!(query_vt9_battery(&mut zero, true).is_none());
        assert_eq!(zero.sent, 1);

        // Forever busy stops after 16 polls without resending BA A5 AA.
        let mut busy = Scripted {
            sent: 0,
            reads: 0,
            replies: VecDeque::from(vec![Ok(vec![0x02, 0x00]); 20]),
        };
        assert!(query_vt9_battery(&mut busy, true).is_none());
        assert_eq!((busy.sent, busy.reads), (1, 16));

        // Legacy 0x185a mode rejects 3-byte short replies.
        let mut legacy = Scripted {
            sent: 0,
            reads: 0,
            replies: VecDeque::from([Ok(vec![0x01, 0x01, 0x5b])]),
        };
        assert!(query_vt9_battery(&mut legacy, false).is_none());
        assert!(vt9_battery(&[0x01, 0x01, 0x5b], false).is_none());
        assert_eq!(vt9_battery(&[REPORT, 0x01, 0x02, 0x50], true).unwrap().charging, Some(true));
    }
}
