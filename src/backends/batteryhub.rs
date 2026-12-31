//! Additional battery protocols from the user's BatteryHub 3.1.0.1 library.
//! Native X-Battery matches take precedence; no settings writes are exposed.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(super) struct Compatibility;

fn connections() -> &'static Mutex<BTreeMap<String, String>> {
    static CONNECTIONS: OnceLock<Mutex<BTreeMap<String, String>>> = OnceLock::new();
    CONNECTIONS.get_or_init(Default::default)
}
pub(crate) fn connection_name(key: &str) -> Option<String> {
    connections().lock().unwrap_or_else(|e|e.into_inner()).get(key).cloned()
}
impl DeviceBackend for Compatibility {
    fn discover(&self, _: &HidApi, _: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(Vec::new())
    }
    fn read(&self, _: &HidApi, _: &Target, _: bool) -> Result<Snapshot, String> {
        Err("BatteryHub 电量由兼容读取线程提供".into())
    }
}

fn claims(pass: &HidDiscoveryPass) -> Result<BTreeSet<(u16, u16)>, String> {
    let mut ids = BTreeSet::new();
    for backend in ADDITIONAL_BACKENDS.into_iter().chain([BackendId::Rog]) {
        if matches!(
            backend,
            BackendId::BatteryHub
                | BackendId::Bluetooth
                | BackendId::XInput
                | BackendId::StandardHid
        ) {
            continue;
        }
        // An incomplete native discovery must not cause another protocol to
        // query a receiver while the original reader may still own it.
        for target in pass.discover(backend)?.targets {
            if let Ok(i) = target.hid() {
                ids.insert((i.vendor_id, i.product_id));
            }
        }
    }
    Ok(ids)
}

pub fn poll() -> Result<Poll, String> {
    static POLL_LOCK: Mutex<()> = Mutex::new(());
    let _guard = POLL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let pass = HidDiscoveryPass::scan()?;
    let blocked = claims(&pass)?;
    let blocked: Vec<_> = blocked.into_iter().collect();
    let statuses = ::batteryhub::device::poll_external(&blocked);
    let bluetooth = ::batteryhub::drivers::bt_link::external_identities();
    let now = Instant::now();
    let wall = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let snapshots: Vec<_> = statuses
        .into_iter()
        .filter_map(|s| {
            let paths = ::batteryhub::device::external_paths(&s);
            let raw_key = s.key.clone();
            let mut snapshot = convert(s, now, wall)?;
            if let Some(interface) = pass
                .interfaces
                .iter()
                .find(|i| paths.iter().any(|p| p.eq_ignore_ascii_case(&i.path)))
            {
                snapshot.target.endpoint = Endpoint::Hid(interface.clone());
            } else if let Some((_, address)) = bluetooth
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(&raw_key))
            {
                if let Endpoint::Hid(interface) = &mut snapshot.target.endpoint {
                    interface.path = format!("bluetooth:{address:012X}");
                }
            } else if let Some(address) = raw_key
                .rsplit(':')
                .next()
                .filter(|v| v.len() == 12)
                .and_then(|v| u64::from_str_radix(v, 16).ok())
            {
                if let Endpoint::Hid(interface) = &mut snapshot.target.endpoint {
                    interface.path = format!("bluetooth:{address:012X}");
                }
            }
            Some(snapshot)
        })
        .collect();
    let present_channels = Some(snapshots.iter().map(|s| s.target.channel_key()).collect());
    Ok(Poll {
        snapshots,
        present_channels,
        ..Default::default()
    })
}

type Stamp = (Option<u64>, Option<u8>, Instant);
fn convert(s: ::batteryhub::DeviceStatus, now: Instant, wall: Duration) -> Option<Snapshot> {
    use ::batteryhub::DeviceKind as Kind;
    let family = match s.kind {
        Kind::Mouse => DeviceFamily::Mouse,
        Kind::Keyboard => DeviceFamily::Keyboard,
        Kind::Headset | Kind::Earbuds | Kind::Speaker => DeviceFamily::Headset,
        Kind::Gamepad => DeviceFamily::Gamepad,
        Kind::Reading => return None,
        _ => DeviceFamily::Unknown,
    };
    let percent = u8::try_from(s.percent).ok().filter(|p| *p <= 100);
    let key = crate::device::stable_key(&format!("batteryhub:{}", s.key));
    {
        let mut names=connections().lock().unwrap_or_else(|e|e.into_inner());
        if names.len()>=1024 && !names.contains_key(&key) {names.clear();}
        names.insert(key.clone(),s.via.clone());
    }
    static STAMPS: OnceLock<Mutex<BTreeMap<String, Stamp>>> = OnceLock::new();
    let mut stamps = STAMPS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if stamps.len() >= 1024 && !stamps.contains_key(&key) {
        let oldest = stamps
            .iter()
            .min_by_key(|(_, value)| value.2)
            .map(|(key, _)| key.clone());
        if let Some(oldest) = oldest {
            stamps.remove(&oldest);
        }
    }
    let timestamp = s.measured_at.map(|unix| {
        now.checked_sub(wall.saturating_sub(Duration::from_secs(unix)))
            .unwrap_or(now)
    });
    let measured =
        stamps
            .entry(key.clone())
            .or_insert((s.measured_at, percent, timestamp.unwrap_or(now)));
    if measured.0 != s.measured_at
        || (s.measured_at.is_none() && !s.awaiting_report && !s.asleep && s.connected)
    {
        *measured = (s.measured_at, percent, timestamp.unwrap_or(now));
    }
    let fresh = now.saturating_duration_since(measured.2)
        < Duration::from_secs(u64::from(s.grace_sec).max(120));
    let battery_at = percent.map(|_| measured.2);
    drop(stamps);
    let (vid, pid) = s.hw.unwrap_or((0, 0));
    let interface = HidInterface {
        path: format!("batteryhub:{}", s.key),
        vendor_id: vid,
        product_id: pid,
        product: s.name.clone(),
        serial: String::new(),
        usage_page: 0,
        usage: 0,
        input_len: 0,
        output_len: 0,
        feature_len: 0,
    };
    let target = Target {
        key,
        name: s.name,
        family,
        backend: BackendId::BatteryHub,
        endpoint: Endpoint::Hid(interface),
        address: 0,
        verified_identity: true,
        battery_source: BatterySource::BatteryHub {
            grace_secs: s.grace_sec,
        },
    };
    Some(Snapshot {
        target,
        connected: s.connected,
        battery: if fresh {
            percent.map(|percent| Battery {
                percent: if s.levels > 0 { None } else { Some(percent) },
                estimated_percent: if s.levels > 0 { Some(percent) } else { None },
                approximate: s.levels > 0,
                level: None,
                charging: (s.charging || s.full).then_some(true),
                voltage_mv: u16::try_from(s.millivolts).ok().filter(|v| *v > 0),
            })
        } else {
            None
        },
        battery_at,
        battery_unavailable: false,
        dpi: Default::default(),
        polling_rate: Default::default(),
        sensor_mode: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imported_batteries_keep_unknown_charging_identity_and_original_sample_time() {
        let now = Instant::now();
        let wall = Duration::from_secs(10_000);
        let source = ::batteryhub::DeviceStatus {
            key: "test:receiver-a".into(),
            name: "Keyboard".into(),
            kind: ::batteryhub::DeviceKind::Keyboard,
            connected: true,
            percent: 70,
            via: "2.4 GHz".into(),
            measured_at: Some(9_980),
            hw: Some((1, 2)),
            ..Default::default()
        };
        let first = convert(source.clone(), now, wall).unwrap();
        assert_eq!(connection_name(&first.target.key).as_deref(),Some("2.4 GHz"));
        let second = convert(
            source.clone(),
            now + Duration::from_secs(10),
            wall + Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(first.battery_at, second.battery_at);
        assert_eq!(first.battery.unwrap().charging, None);
        assert!(!second.dpi.writable && !second.polling_rate.writable);
        let mut other = source.clone();
        other.key = "test:receiver-b".into();
        assert_ne!(
            first.target.key,
            convert(other, now, wall).unwrap().target.key
        );
        let mut coarse = source;
        coarse.levels = 4;
        let coarse = convert(coarse, now, wall).unwrap().battery.unwrap();
        assert_eq!(coarse.percent, None);
        assert_eq!(coarse.estimated_percent, Some(70));
        assert!(coarse.approximate);
    }
}
