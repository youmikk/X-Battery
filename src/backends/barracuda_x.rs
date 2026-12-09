//! Macronix Barracuda X receiver: documented Airoha battery reads only.
use super::*;
use crate::hid::HidDevice;
use std::{collections::BTreeMap, sync::{Arc, Mutex, OnceLock, atomic::{AtomicU8, Ordering}},
    time::{Duration, Instant}};

pub struct BarracudaX;
const LENGTH: usize = 64;
const REPORT: u8 = 1;
const UNAVAILABLE: &str = "设备暂未响应，请唤醒或检查连接后重试";

fn control(i: &HidInterface) -> bool {
    i.vendor_id == 0x1532 && i.product_id == 0x0552 && i.usage_page == 0xff00 && i.usage == 0
        && i.input_len == LENGTH as u16 && i.output_len == LENGTH as u16 && i.feature_len == 0
}

fn proven(api: &HidApi, i: &HidInterface) -> bool {
    control(i) && descriptor::Descriptor::open(api, i)
        .is_some_and(|d| d.initialized_input_output_report(i, REPORT, LENGTH as u16))
}

fn target(i: &HidInterface) -> Target {
    let mut t = Target::new(BackendId::BarracudaX, i, 0);
    t.name = "Razer Barracuda X".into(); t.family = DeviceFamily::Headset; t
}

fn discover_with(interfaces: &[HidInterface], prove: impl Fn(&HidInterface) -> bool) -> Vec<Target> {
    interfaces.iter().filter(|i| control(i) && interfaces.iter().filter(|other|
        control(other) && channel::collection_group(i) == channel::collection_group(other)).count() == 1)
        .filter(|i| prove(i)).map(target).collect()
}

fn valid_target(t: &Target) -> bool {
    t.backend == BackendId::BarracudaX && t.address == 0
        && t.hid().is_ok_and(|i| control(i) && t.key == target(i).key)
}

fn command(group: u8, seq: u8, body: &[u8]) -> [u8; LENGTH] {
    let mut p = [0; LENGTH]; p[..7].copy_from_slice(&[REPORT, 0x80, (4 + body.len()) as u8,
        0x50, 0x41, group, seq]);
    p[7..7 + body.len()].copy_from_slice(body); p
}

#[derive(Default)]
struct Frames { bytes: Vec<u8> }
impl Frames {
    fn feed(&mut self, report: &[u8]) -> Vec<Vec<u8>> {
        if report.len() != LENGTH || report[..2] != [REPORT, 0x80]
            || usize::from(report[2]) > LENGTH - 3 { return vec![]; }
        let size = usize::from(report[2]);
        if self.bytes.len() + size > 256 { self.bytes.clear(); return vec![]; }
        self.bytes.extend_from_slice(&report[3..3 + size]);
        let mut frames = Vec::new();
        loop {
            let Some(start) = self.bytes.windows(2).position(|w| w == [0x50, 0x49]) else {
                let prefix = self.bytes.last() == Some(&0x50);
                self.bytes.clear(); if prefix { self.bytes.push(0x50); } break;
            };
            self.bytes.drain(..start);
            if self.bytes.len() < 10 { break; }
            let size = usize::from(u16::from_le_bytes([self.bytes[8], self.bytes[9]]));
            if size > 64 { self.bytes.drain(..2); continue; }
            if self.bytes.len() < 10 + size { break; }
            frames.push(self.bytes.drain(..10 + size).collect());
        }
        frames
    }
}

fn remote_ack(frame: &[u8], seq: u8) -> bool {
    frame.len() == 13 && frame[..3] == [0x50, 0x49, 1]
        && frame[8..10] == [3, 0] && frame[10..] == [0x0e, 0x80 | seq, 0]
}

fn value(frame: &[u8], cmd: u8) -> Option<u8> {
    if frame.len() != 14 || frame[..3] != [0x50, 0x49, 8] || frame[8..10] != [4, 0]
        || frame[10..13] != [cmd, 1, 1] { return None; }
    match (cmd, frame[13]) {
        (0x21, percent @ 0..=100) => Some(percent),
        (0x2a, cable @ 0..=1) => Some(cable), _ => None,
    }
}

trait Channel {
    fn send(&mut self, packet: &[u8], timeout: u32) -> bool;
    fn receive(&mut self, timeout: u32) -> Option<Vec<u8>>;
}
impl Channel for HidDevice {
    fn send(&mut self, packet: &[u8], timeout: u32) -> bool { self.write_output(packet, timeout) }
    fn receive(&mut self, timeout: u32) -> Option<Vec<u8>> { self.read_report(timeout) }
}

struct Reading { sample: Option<(Battery, Instant)>, needs_restore: bool }
struct Session<C> { channel: C, frames: Frames }
impl<C: Channel> Session<C> {
    fn exchange(&mut self, group: u8, body: &[u8], timeout: u32,
        matches: impl Fn(&[u8], u8) -> bool) -> Option<Vec<u8>> {
        static SEQ: AtomicU8 = AtomicU8::new(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed) % 127 + 1;
        self.frames = Frames::default();
        let deadline = Instant::now() + Duration::from_millis(u64::from(timeout));
        if !self.channel.send(&command(group, seq, body), 150) { return None; }
        for _ in 0..32 {
            let left = deadline.checked_duration_since(Instant::now())?;
            let report = self.channel.receive(left.as_millis().max(1) as u32)?;
            if let Some(frame) = self.frames.feed(&report).into_iter().find(|f| matches(f, seq)) {
                return Some(frame);
            }
        }
        None
    }

    fn handshake(&mut self) -> bool {
        let mut p = [0; LENGTH]; p[..2].copy_from_slice(&[REPORT, 0x40]);
        let deadline = Instant::now() + Duration::from_millis(500);
        if !self.channel.send(&p, 150) { return false; }
        for _ in 0..32 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else { break; };
            let Some(r) = self.channel.receive(left.as_millis().max(1) as u32) else { break; };
            if r.len() == LENGTH && r[..4] == [REPORT, 0x40, 1, 1] { return true; }
        }
        false
    }

    fn remote(&mut self, on: bool) -> bool {
        self.exchange(0x0e, &[2, 0xe1, u8::from(on)], 800, remote_ack).is_some()
    }

    fn restore(&mut self) -> bool {
        // Exiting is idempotent; retry it once, never replay entering or a GET.
        self.remote(false) || self.remote(false)
    }

    fn get(&mut self, cmd: u8) -> Option<u8> {
        self.exchange(8, &[3, cmd, 0, 0], 1500, |f, _| value(f, cmd).is_some())
            .and_then(|f| value(&f, cmd))
    }

    fn read(&mut self, restore_first: bool) -> Reading {
        let ready = self.handshake();
        if restore_first && !self.restore() {
            return Reading { sample: None, needs_restore: true };
        }
        if !ready { return Reading { sample: None, needs_restore: false }; }
        let sample = (|| {
            if !self.remote(true) { return None; }
            let percent = self.get(0x21)?;
            let measured = Instant::now();
            let charging = self.get(0x2a).map(|c| c == 1);
            Some((Battery { percent: Some(percent), estimated_percent: None, charging,
                voltage_mv: None, approximate: false, level: None }, measured))
        })();
        // A timed-out write may still have reached the receiver. Always exit
        // forwarding, and never publish success when the exit is unconfirmed.
        let restored = self.restore();
        Reading { sample: if restored { sample } else { None }, needs_restore: !restored }
    }
}

#[derive(Default)]
struct Gate { sample: Option<Snapshot>, next: Option<Instant>, failures: u8, needs_restore: bool }
impl Gate {
    fn read_with(&mut self, t: &Target, now: Instant, read: impl FnOnce(bool) -> Reading) -> Result<Snapshot, String> {
        if !valid_target(t) { return Err(UNAVAILABLE.into()); }
        if self.next.is_some_and(|next| now < next) {
            return self.sample.clone().ok_or_else(|| UNAVAILABLE.into());
        }
        let reading = read(self.needs_restore);
        self.needs_restore = reading.needs_restore;
        if let Some((battery, measured)) = reading.sample.filter(|_| !reading.needs_restore) {
            let mut verified = target(t.hid()?); verified.verified_identity = true;
            self.sample = Some(Snapshot { target: verified, battery: Some(battery), battery_at: Some(measured),
                connected: true, battery_unavailable: false, dpi: Dpi::default(),
                polling_rate: Default::default(), sensor_mode: Default::default() });
            self.failures = 0;
        } else { self.failures = self.failures.saturating_add(1); }
        let seconds = if self.needs_restore { 60 } else { 60u64.saturating_mul(1 << self.failures.saturating_sub(1).min(4)).min(600) };
        self.next = Some(now + Duration::from_secs(seconds));
        self.sample.clone().ok_or_else(|| UNAVAILABLE.into())
    }
}

fn gate(path: &str) -> Arc<Mutex<Gate>> {
    static GATES: OnceLock<Mutex<BTreeMap<String, Arc<Mutex<Gate>>>>> = OnceLock::new();
    let mut gates = GATES.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
    gates.entry(path.to_ascii_lowercase()).or_default().clone()
}

impl DeviceBackend for BarracudaX {
    fn discover(&self, api: &HidApi, interfaces: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(discover_with(interfaces, |i| proven(api, i)))
    }

    fn read(&self, api: &HidApi, t: &Target, _: bool) -> Result<Snapshot, String> {
        if !valid_target(t) || !proven(api, t.hid()?) { return Err(UNAVAILABLE.into()); }
        let i = t.hid()?;
        let lock = channel::lock(&channel::collection_group(i));
        let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
        let gate = gate(&i.path);
        let mut gate = gate.lock().unwrap_or_else(|p| p.into_inner());
        let started = Instant::now();
        let queried = !gate.next.is_some_and(|next| started < next);
        let result = gate.read_with(t, started, |restore| {
            let Ok(device) = HidDevice::open(i) else { return Reading { sample: None, needs_restore: restore }; };
            Session { channel: device, frames: Frames::default() }.read(restore)
        });
        if queried {
            let measured = result.as_ref().ok().and_then(|s| s.battery_at);
            let fresh = measured.is_some_and(|at| at >= started);
            trace::record_sample(i, BackendId::BarracudaX,
                if gate.needs_restore { "restore-unconfirmed" } else { "query-battery" }, 1, 0x21,
                LENGTH, if fresh { LENGTH } else { 0 }, started,
                if fresh { trace::Outcome::Ok } else { trace::Outcome::NoReply }, measured);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn interface(path: &str) -> HidInterface {
        HidInterface { path: path.into(), vendor_id: 0x1532, product_id: 0x0552,
            usage_page: 0xff00, usage: 0, input_len: 64, output_len: 64, feature_len: 0,
            product: "Razer Barracuda X 2.4".into(), serial: "shared".into() }
    }
    fn report(data: &[u8]) -> Vec<u8> {
        let mut r = vec![0; LENGTH]; r[..3].copy_from_slice(&[REPORT, 0x80, data.len() as u8]);
        r[3..3 + data.len()].copy_from_slice(data); r
    }
    fn frame(group: u8, body: &[u8]) -> Vec<u8> {
        let mut f = vec![0x50, 0x49, group, 0xfa, 0xb8, 0xce, 0x17, 1, body.len() as u8, 0];
        f.extend_from_slice(body); f
    }
    struct Link {
        writes: Vec<Vec<u8>>, replies: VecDeque<Vec<u8>>, percent: u8, cable: Option<u8>,
        on_status: u8, lose_on: bool, lose_off: bool, ready: bool, stale_ack: bool,
    }
    impl Default for Link {
        fn default() -> Self {
            Self { writes: vec![], replies: VecDeque::new(), percent: 38, cable: Some(0),
                on_status: 0, lose_on: false, lose_off: false, ready: true, stale_ack: true }
        }
    }
    impl Channel for Link {
        fn send(&mut self, p: &[u8], timeout: u32) -> bool {
            assert_eq!(timeout, 150); assert_eq!(p.len(), LENGTH);
            self.writes.push(p.to_vec());
            match p[1] {
                0x40 => {
                    if self.ready { let mut r = vec![0; LENGTH]; r[..4].copy_from_slice(&[1, 0x40, 1, 1]); self.replies.push_back(r); }
                }
                0x80 if p[5] == 0x0e => {
                    assert_eq!(&p[7..9], &[2, 0xe1]); assert!(p[9] <= 1);
                    let on = p[9] == 1;
                    if (on && self.lose_on) || (!on && self.lose_off) { return false; }
                    if self.stale_ack { self.replies.push_back(report(&frame(1, &[0x0e, 0x80 | (p[6] % 127 + 1), 0]))); }
                    self.replies.push_back(report(&frame(1, &[0x0e, 0x80 | p[6], if on { self.on_status } else { 0 }])));
                }
                0x80 if p[5] == 8 => {
                    assert_eq!(p[7], 3); assert_eq!(&p[9..11], &[0, 0]);
                    let v = match p[8] { 0x21 => Some(self.percent), 0x2a => self.cable, _ => panic!("settings command") };
                    if let Some(v) = v { self.replies.push_back(report(&frame(8, &[p[8], 1, 1, v]))); }
                }
                _ => panic!("unapproved packet"),
            }
            true
        }
        fn receive(&mut self, _: u32) -> Option<Vec<u8>> { self.replies.pop_front() }
    }
    fn session(link: Link) -> Session<Link> { Session { channel: link, frames: Frames::default() } }
    fn restored(s: &Session<Link>) {
        assert_eq!(&s.channel.writes.last().unwrap()[7..10], &[2, 0xe1, 0]);
    }

    #[test]
    fn battery_reads_are_bounded_to_handshake_remote_and_two_readonly_commands() {
        for percent in [0, 38, 100] {
            for cable in [Some(0), Some(1), Some(2), None] {
                let mut s = session(Link { percent, cable, ..Default::default() });
                let reading = s.read(false);
                let (battery, _) = reading.sample.unwrap();
                assert_eq!(battery.percent, Some(percent));
                assert_eq!(battery.charging, cable.filter(|c| *c <= 1).map(|c| c == 1));
                assert!(!reading.needs_restore); assert_eq!(s.channel.writes.len(), 5); restored(&s);
                assert_eq!(&s.channel.writes[2][..11], &[1, 0x80, 8, 0x50, 0x41, 8, s.channel.writes[2][6], 3, 0x21, 0, 0]);
                assert_eq!(s.channel.writes[3][8], 0x2a);
            }
        }
    }

    #[test]
    fn failed_enter_and_invalid_battery_always_attempt_exit_without_publishing() {
        for link in [Link { lose_on: true, ..Default::default() },
            Link { on_status: 1, ..Default::default() },
            Link { percent: 101, ..Default::default() }, Link { percent: 255, ..Default::default() }] {
            let mut s = session(link); let reading = s.read(false);
            assert!(reading.sample.is_none()); assert!(!reading.needs_restore); restored(&s);
            assert_eq!(s.channel.writes.iter().filter(|p| p[5] == 8 && p[8] == 0x2a).count(), 0);
        }
        let mut s = session(Link { ready: false, ..Default::default() });
        assert!(s.read(false).sample.is_none()); assert_eq!(s.channel.writes.len(), 1);
    }

    #[test]
    fn lost_exit_retains_recovery_requirement_and_blocks_another_enter_until_restored() {
        let mut s = session(Link { lose_off: true, ..Default::default() });
        let reading = s.read(false);
        assert!(reading.sample.is_none() && reading.needs_restore); restored(&s);
        s.channel.writes.clear();
        assert!(s.read(true).needs_restore);
        assert_eq!(s.channel.writes.len(), 3); restored(&s);
        s.channel.lose_off = false; s.channel.writes.clear();
        let reading = s.read(true);
        assert!(reading.sample.is_some() && !reading.needs_restore);
        assert_eq!(s.channel.writes.len(), 6);
        assert_eq!(&s.channel.writes[1][7..10], &[2, 0xe1, 0]); restored(&s);
    }

    #[test]
    fn published_battery_reply_reassembles_and_bad_headers_lengths_and_events_fail() {
        let captured = [0x50, 0x49, 8, 0xfa, 0xb8, 0xce, 0x17, 1, 4, 0, 0x21, 1, 1, 0x26];
        let mut frames = Frames::default();
        assert!(frames.feed(&report(&captured[..6])).is_empty());
        let f = frames.feed(&report(&captured[6..]));
        assert_eq!(f, vec![captured.to_vec()]); assert_eq!(value(&f[0], 0x21), Some(38));
        for len in 0..64 { assert!(Frames::default().feed(&report(&captured)[..len]).is_empty()); }
        for offset in [0, 1, 2, 8, 9, 10, 11, 12] {
            let mut bad = captured; bad[offset] ^= 1; assert!(value(&bad, 0x21).is_none());
        }
        let mut event = captured; event[11] = 2;
        assert!(value(&event, 0x21).is_none());
        let mut short = report(&captured); short[2] = 62;
        assert!(Frames::default().feed(&short).is_empty());
        let mut noise = vec![0x50, 0x49, 8, 0, 0, 0, 0, 0, 0xff, 0xff]; noise.extend(captured);
        assert_eq!(Frames::default().feed(&report(&noise)), vec![captured.to_vec()]);
    }

    #[test]
    fn exact_macronix_collection_excludes_other_bridges_and_duplicate_instances() {
        let i = interface("a"); assert!(control(&i));
        for field in 0..7 {
            let mut bad = i.clone();
            match field { 0 => bad.vendor_id = 0x0b05, 1 => bad.product_id = 0x0550,
                2 => bad.usage_page = 0xc, 3 => bad.usage = 1, 4 => bad.input_len = 65,
                5 => bad.output_len = 65, _ => bad.feature_len = 64 }
            assert!(!control(&bad));
        }
        assert!(discover_with(std::slice::from_ref(&i), |_| false).is_empty());
        assert!(discover_with(&[i.clone(), i.clone()], |_| panic!("duplicate")).is_empty());
        let t = discover_with(&[i, interface("b")], |_| true);
        assert_eq!(t.len(), 2); assert_ne!(t[0].key, t[1].key);
        let mut stale = t[0].clone(); stale.key = t[1].key.clone();
        assert!(Gate::default().read_with(&stale, Instant::now(), |_| panic!("wrong instance")).is_err());
    }

    #[test]
    fn gates_keep_original_sample_time_limit_queries_and_isolate_receivers() {
        let t = target(&interface("a")); let now = Instant::now();
        let sample = |percent, at| Reading { sample: Some((Battery { percent: Some(percent),
            estimated_percent: None, charging: None, voltage_mv: None, approximate: false, level: None }, at)), needs_restore: false };
        let mut a = Gate::default(); let mut b = Gate::default();
        let first = a.read_with(&t, now, |_| sample(38, now)).unwrap();
        let other = b.read_with(&target(&interface("b")), now, |_| sample(100, now)).unwrap();
        assert_ne!(first.target.key, other.target.key);
        assert!(!first.dpi.writable && !first.polling_rate.writable);
        let cached = a.read_with(&t, now + Duration::from_secs(59), |_| panic!("rate limit")).unwrap();
        assert_eq!(cached.battery_at, Some(now));
        let failed = a.read_with(&t, now + Duration::from_secs(60), |_| Reading { sample: None, needs_restore: false }).unwrap();
        assert_eq!(failed.battery_at, Some(now)); assert_eq!(failed.battery.unwrap().percent, Some(38));
        a.read_with(&t, now + Duration::from_secs(119), |_| panic!("failure cooldown")).unwrap();
        a.read_with(&t, now + Duration::from_secs(120), |_| Reading { sample: None, needs_restore: false }).unwrap();
        a.read_with(&t, now + Duration::from_secs(239), |_| panic!("exponential backoff")).unwrap();
        let at = now + Duration::from_secs(240);
        let recovered = a.read_with(&t, at, |_| sample(50, at)).unwrap();
        assert_eq!(recovered.battery_at, Some(at));
        assert_eq!(b.sample.unwrap().battery.unwrap().percent, Some(100));
    }

    #[test]
    fn unconfirmed_exit_waits_then_retries_cleanup_before_any_new_query() {
        let t = target(&interface("restore")); let now = Instant::now(); let mut gate = Gate::default();
        assert!(gate.read_with(&t, now, |restore| { assert!(!restore); Reading { sample: None, needs_restore: true } }).is_err());
        assert!(gate.read_with(&t, now + Duration::from_secs(59), |_| panic!("cooldown")).is_err());
        assert!(gate.read_with(&t, now + Duration::from_secs(60), |restore| { assert!(restore); Reading { sample: None, needs_restore: false } }).is_err());
        assert!(!gate.needs_restore);
    }
}
