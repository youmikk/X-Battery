//! Apple AirPods / Beats 被动 BLE 邻近配对电量解析（0x004C / type 0x07）。
//! 仅被动监听已连接 Apple 音频设备的 BLE 广播，不发送任何数据、不安装内核驱动。
//! 协议依据见 docs/PROTOCOLS.md。
use crate::device::Battery;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Apple Accessory Protocol (AAP) 经典蓝牙服务 UUID。
pub(super) const AAP_SERVICE: u128 = 0x74ec2172_0bad_4d01_8f77_997b2be0722a;
/// Apple BLE 广播电量有效期；超时后不再续期，回退 Windows 电量或未知状态。
pub const SAMPLE_LIFETIME: Duration = Duration::from_secs(300);

const APPLE_COMPANY_ID: u16 = 0x004c;
const SIDE_KEEP_SECS: u64 = 60;
const CACHE_KEEP_SECS: u64 = 600;
const MAX_ADDRESSES: usize = 64;
const MIN_RSSI_DBM: i32 = -90;
const RSSI_SPREAD_DBM: i32 = 15;

pub(super) fn matches_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("airpods") || lower.contains("beats")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Request {
    pub address: u64,
    /// 从 PnP 节点 `VID&0001004C_PID&20xx` 提取的 Apple 音频型号；未知时为 `None`。
    pub pid: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Level {
    percent: u8,
    charging: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Advert {
    model: u16,
    single: bool,
    left: Option<Level>,
    right: Option<Level>,
    case: Option<Level>,
    rssi: i32,
    at: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Reading {
    model: u16,
    single: bool,
    left: Option<Level>,
    right: Option<Level>,
    case: Option<Level>,
}

impl Reading {
    fn main(&self) -> Option<Level> {
        if self.single {
            return self.left;
        }
        match (self.left, self.right) {
            (Some(l), Some(r)) => Some(if l.percent <= r.percent { l } else { r }),
            (Some(l), None) | (None, Some(l)) => Some(l),
            (None, None) => None,
        }
    }

    fn battery(&self) -> Option<Battery> {
        let main = self.main()?;
        Some(Battery {
            percent: Some(main.percent),
            charging: Some(main.charging),
            estimated_percent: None,
            voltage_mv: None,
            // Apple BLE 邻近配对广播以 10% 为步进上报电量。
            approximate: true,
            level: None,
        })
    }
}

#[derive(Clone)]
pub(super) struct Sample {
    reading: Reading,
    pub parts: Option<crate::device::HeadsetParts>,
    pub measured_at: Instant,
}

impl Sample {
    pub fn battery(&self) -> Option<Battery> {
        self.reading.battery()
    }
}

#[derive(Clone, Default)]
pub(super) struct Outcome {
    pub sample: Option<Sample>,
    pub status: &'static str,
}

impl Outcome {
    pub fn detail(&self) -> String {
        let Some(sample) = &self.sample else {
            return format!("status={}", self.status);
        };
        let fmt = |v: Option<Level>| {
            v.map_or_else(
                || "unknown".into(),
                |l| format!("{};charging={}", l.percent, l.charging),
            )
        };
        if sample.reading.single {
            format!(
                "status={}; model={:04x}; main={}",
                self.status,
                sample.reading.model,
                fmt(sample.reading.left)
            )
        } else {
            format!(
                "status={}; model={:04x}; left={}; right={}; case={}",
                self.status,
                sample.reading.model,
                fmt(sample.reading.left),
                fmt(sample.reading.right),
                fmt(sample.reading.case)
            )
        }
    }
}

fn nibble_percent(nibble: u8) -> Option<u8> {
    (nibble <= 10).then(|| nibble * 10)
}

/// 单电池型号（头戴式 AirPods Max 及 Beats 头戴/颈挂耳机）。
fn is_single_battery_model(model: u16) -> bool {
    matches!(
        model,
        0x200a | 0x201f | 0x202d | 0x2003 | 0x2005 | 0x2006 | 0x2009 | 0x200c | 0x200d | 0x2010
            | 0x2017 | 0x2025
    )
}

/// 解析 Apple Continuity 0x07 邻近配对载荷（`[0]=07, [1]=19, [2]=01`）。
fn parse_proximity(data: &[u8], rssi: i32, now: Instant) -> Option<Advert> {
    if data.len() < 27 || data[0] != 0x07 || data[1] != 0x19 || data[2] != 0x01 {
        return None;
    }
    let model = u16::from_le_bytes([data[3], data[4]]);
    if model & 0xff00 != 0x2000 {
        return None;
    }
    let single = is_single_battery_model(model);
    let left_broadcasts = data[5] & 0x20 != 0;
    let cur = data[6] & 0x0f;
    let other = data[6] >> 4;
    let chg = data[7] >> 4;
    if single {
        let (pct, charging) = if cur == 0 && (1..=10).contains(&other) {
            (nibble_percent(other)?, chg & 0x02 != 0)
        } else {
            (nibble_percent(cur)?, chg & 0x01 != 0)
        };
        return Some(Advert {
            model,
            single: true,
            left: Some(Level { percent: pct, charging }),
            right: None,
            case: None,
            rssi,
            at: now,
        });
    }
    let left_raw = if left_broadcasts { cur } else { other };
    let right_raw = if left_broadcasts { other } else { cur };
    let left_chg = chg & (if left_broadcasts { 0x01 } else { 0x02 }) != 0;
    let right_chg = chg & (if left_broadcasts { 0x02 } else { 0x01 }) != 0;
    let left = nibble_percent(left_raw).map(|percent| Level { percent, charging: left_chg });
    let right = nibble_percent(right_raw).map(|percent| Level { percent, charging: right_chg });
    let case = nibble_percent(data[7] & 0x0f).map(|percent| Level { percent, charging: chg & 0x04 != 0 });
    (left.is_some() || right.is_some() || case.is_some()).then_some(Advert {
        model,
        single: false,
        left,
        right,
        case,
        rssi,
        at: now,
    })
}

/// 按 Continuity TLV 序列遍历 Apple 厂商数据，定位 0x07 邻近配对消息。
fn parse_manufacturer_data(buf: &[u8], rssi: i32, now: Instant) -> Option<Advert> {
    let mut i = 0;
    while i + 1 < buf.len() {
        let ty = buf[i];
        let len = usize::from(buf[i + 1]);
        let end = i.checked_add(2)?.checked_add(len)?;
        if end > buf.len() {
            break;
        }
        if ty == 0x07 {
            if let Some(advert) = parse_proximity(&buf[i..end], rssi, now) {
                return Some(advert);
            }
        }
        i = end;
    }
    None
}

fn insert_bounded(map: &mut HashMap<u64, Advert>, addr: u64, advert: Advert, now: Instant) {
    map.insert(addr, advert);
    map.retain(|_, v| now.saturating_duration_since(v.at).as_secs() < CACHE_KEEP_SECS);
    while map.len() > MAX_ADDRESSES {
        let Some(oldest) = map.iter().min_by_key(|(_, v)| v.at).map(|(k, _)| *k) else {
            break;
        };
        map.remove(&oldest);
    }
}

/// 合并同一副耳机近期各侧（左耳/右耳/充电盒）广播，并用 RSSI 过滤较远的其它耳机。
fn combine(adverts: &[Advert], now: Instant) -> Option<Sample> {
    let valid: Vec<&Advert> = adverts
        .iter()
        .filter(|a| {
            now.saturating_duration_since(a.at) < SAMPLE_LIFETIME && a.rssi >= MIN_RSSI_DBM
        })
        .collect();
    if valid.is_empty() {
        return None;
    }
    let recent: Vec<&Advert> = valid
        .iter()
        .copied()
        .filter(|a| now.saturating_duration_since(a.at).as_secs() <= SIDE_KEEP_SECS)
        .collect();
    let pool = if recent.is_empty() {
        let newest = *valid.iter().max_by_key(|a| a.at)?;
        vec![newest]
    } else {
        let strongest = recent.iter().map(|a| a.rssi).max()?;
        recent
            .into_iter()
            .filter(|a| a.rssi >= strongest - RSSI_SPREAD_DBM)
            .collect()
    };
    let best = *pool.iter().max_by_key(|a| a.at)?;
    if best.single {
        let reading = Reading {
            model: best.model,
            single: true,
            left: best.left,
            right: None,
            case: None,
        };
        return reading.battery().is_some().then_some(Sample {
            reading,
            parts: None,
            measured_at: best.at,
        });
    }
    let newest_where = |pred: fn(&Advert) -> bool| {
        pool.iter()
            .copied()
            .filter(|a| !a.single && a.model == best.model && pred(a))
            .max_by_key(|a| a.at)
    };
    let left_adv = newest_where(|a| a.left.is_some());
    let right_adv = newest_where(|a| a.right.is_some());
    let case_adv = newest_where(|a| a.case.is_some());
    let reading = Reading {
        model: best.model,
        single: false,
        left: left_adv.and_then(|a| a.left),
        right: right_adv.and_then(|a| a.right),
        case: case_adv.and_then(|a| a.case),
    };
    reading.battery()?;
    // 主电量取较弱一侧的真实观测时间，不因另一侧或充电盒续期旧电量。
    let measured_at = [
        left_adv.and_then(|a| a.left.map(|l| (l.percent, a.at))),
        right_adv.and_then(|a| a.right.map(|r| (r.percent, a.at))),
    ]
    .into_iter()
    .flatten()
    .min_by_key(|&(percent, _)| percent)
    .map(|(_, at)| at)?;
    let part = |level: Option<Level>, advert: Option<&Advert>| {
        let value = level?;
        Some(crate::device::PartLevel {
            percent: value.percent, charging: Some(value.charging), measured_at: advert?.at,
        })
    };
    let parts = crate::device::HeadsetParts {
        left: part(reading.left, left_adv),
        right: part(reading.right, right_adv),
        case: part(reading.case, case_adv),
    };
    Some(Sample { reading, measured_at, parts: Some(parts) })
}

/// 当本机同时连接两台同 PID（或含未知 PID）的 Apple 音频设备时，无法将轮换 MAC 的广播安全归属到具体设备。
fn is_ambiguous(req: &Request, all: &[Request]) -> bool {
    match req.pid {
        Some(pid) => all.iter().filter(|other| other.pid == Some(pid)).count() > 1,
        None => all.len() > 1,
    }
}

fn evaluate(requests: &[Request], adverts: &HashMap<u64, Advert>, now: Instant) -> HashMap<u64, Outcome> {
    let mut out = HashMap::new();
    for req in requests {
        if is_ambiguous(req, requests) {
            out.insert(
                req.address,
                Outcome {
                    sample: None,
                    status: "ambiguous_pair",
                },
            );
            continue;
        }
        let matched: Vec<Advert> = adverts
            .values()
            .filter(|a| req.pid.is_none_or(|pid| a.model == pid))
            .copied()
            .collect();
        let outcome = match combine(&matched, now) {
            Some(sample) => Outcome {
                sample: Some(sample),
                status: "sample",
            },
            None => Outcome {
                sample: None,
                status: "listening",
            },
        };
        out.insert(req.address, outcome);
    }
    out
}

fn adverts_cache() -> &'static Mutex<HashMap<u64, Advert>> {
    static CACHE: OnceLock<Mutex<HashMap<u64, Advert>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn on_advert(addr: u64, rssi: i32, data: &[u8]) {
    let now = Instant::now();
    let Some(advert) = parse_manufacturer_data(data, rssi, now) else {
        return;
    };
    if let Ok(mut cache) = adverts_cache().lock() {
        insert_bounded(&mut cache, addr, advert, now);
    }
}

mod watcher {
    use super::{on_advert, APPLE_COMPANY_ID};
    use std::sync::{Mutex, OnceLock};
    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementWatcherStatus, BluetoothLEScanningMode,
    };
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::{DataReader, IBuffer};

    fn slot() -> &'static Mutex<Option<BluetoothLEAdvertisementWatcher>> {
        static SLOT: OnceLock<Mutex<Option<BluetoothLEAdvertisementWatcher>>> = OnceLock::new();
        SLOT.get_or_init(|| Mutex::new(None))
    }

    fn buffer_bytes(buf: &IBuffer) -> Option<Vec<u8>> {
        let len = buf.Length().ok()? as usize;
        if len == 0 || len > 256 {
            return None;
        }
        let reader = DataReader::FromBuffer(buf).ok()?;
        let mut bytes = vec![0u8; len];
        reader.ReadBytes(&mut bytes).ok()?;
        Some(bytes)
    }

    fn handle_received(args: &BluetoothLEAdvertisementReceivedEventArgs) -> windows::core::Result<()> {
        let adv = args.Advertisement()?;
        let addr = args.BluetoothAddress()?;
        let rssi = i32::from(args.RawSignalStrengthInDBm()?);
        let list = adv.GetManufacturerDataByCompanyId(APPLE_COMPANY_ID)?;
        for idx in 0..list.Size()? {
            if let Ok(item) = list.GetAt(idx) {
                if let Ok(data) = item.Data() {
                    if let Some(bytes) = buffer_bytes(&data) {
                        on_advert(addr, rssi, &bytes);
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn ensure_started() -> bool {
        let Ok(mut guard) = slot().lock() else {
            return false;
        };
        if let Some(watcher) = guard.as_ref() {
            let status = watcher
                .Status()
                .unwrap_or(BluetoothLEAdvertisementWatcherStatus::Aborted);
            if matches!(
                status,
                BluetoothLEAdvertisementWatcherStatus::Started
                    | BluetoothLEAdvertisementWatcherStatus::Stopping
            ) {
                return status == BluetoothLEAdvertisementWatcherStatus::Started;
            }
            if matches!(
                status,
                BluetoothLEAdvertisementWatcherStatus::Stopped
                    | BluetoothLEAdvertisementWatcherStatus::Aborted
                    | BluetoothLEAdvertisementWatcherStatus::Created
            ) && watcher.Start().is_ok()
            {
                return true;
            }
            *guard = None;
        }
        let created = (|| -> windows::core::Result<BluetoothLEAdvertisementWatcher> {
            let watcher = BluetoothLEAdvertisementWatcher::new()?;
            watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;
            watcher.Received(&TypedEventHandler::new(
                |_, args: windows::core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
                    if let Some(args) = args.as_ref() {
                        let _ = handle_received(args);
                    }
                    Ok(())
                },
            ))?;
            watcher.Start()?;
            Ok(watcher)
        })();
        match created {
            Ok(watcher) => {
                *guard = Some(watcher);
                true
            }
            Err(_) => false,
        }
    }

    pub(super) fn stop() {
        let Ok(mut guard) = slot().lock() else {
            return;
        };
        if let Some(watcher) = guard.take() {
            let _ = watcher.Stop();
        }
    }
}

pub(super) fn poll(requests: &[Request]) -> HashMap<u64, Outcome> {
    if requests.is_empty() {
        watcher::stop();
        if let Ok(mut cache) = adverts_cache().lock() {
            cache.clear();
        }
        return HashMap::new();
    }
    if !watcher::ensure_started() {
        return requests
            .iter()
            .map(|r| {
                (
                    r.address,
                    Outcome {
                        sample: None,
                        status: "watcher_unavailable",
                    },
                )
            })
            .collect();
    }
    let now = Instant::now();
    let Ok(mut cache) = adverts_cache().lock() else {
        return HashMap::new();
    };
    cache.retain(|_, v| now.saturating_duration_since(v.at).as_secs() < CACHE_KEEP_SECS);
    evaluate(requests, &cache, now)
}

#[cfg(test)]
pub(super) fn sample_for_test(measured_at: Instant) -> Sample {
    let part = |percent, charging| Some(crate::device::PartLevel {
        percent, charging: Some(charging), measured_at,
    });
    Sample {
        parts: Some(crate::device::HeadsetParts {
            left: part(80, false), right: part(70, true), case: part(90, false),
        }),
        reading: Reading {
            model: 0x2014,
            single: false,
            left: Some(Level { percent: 80, charging: false }),
            right: Some(Level { percent: 70, charging: true }),
            case: Some(Level { percent: 90, charging: false }),
        },
        measured_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proximity(model: u16, flags: u8, buds: u8, case_chg: u8) -> Vec<u8> {
        let mut buf = vec![0u8; 27];
        buf[0] = 0x07;
        buf[1] = 0x19;
        buf[2] = 0x01;
        buf[3..5].copy_from_slice(&model.to_le_bytes());
        buf[5] = flags;
        buf[6] = buds;
        buf[7] = case_chg;
        buf
    }

    #[test]
    fn parses_dual_bud_proximity_with_swapped_side_and_preceding_tlv() {
        let now = Instant::now();
        // 前置一个 2 字节其它 Continuity TLV，随后跟 AirPods Pro 2 (0x2014) 邻近配对包。
        // flags=0x20 表示左耳广播：cur(低4位)=7(70%) 为左耳，other(高4位)=9(90%) 为右耳；
        // chg=0x05(bit0=左耳充电, bit2=充电盒充电)，case=0x08(80%)。
        let mut payload = vec![0x10, 0x02, 0xaa, 0xbb];
        payload.extend(proximity(0x2014, 0x20, 0x97, 0x58));
        let adv = parse_manufacturer_data(&payload, -55, now).unwrap();
        assert_eq!(adv.model, 0x2014);
        assert!(!adv.single);
        assert_eq!(adv.left, Some(Level { percent: 70, charging: true }));
        assert_eq!(adv.right, Some(Level { percent: 90, charging: false }));
        assert_eq!(adv.case, Some(Level { percent: 80, charging: true }));

        // 右耳广播（flags=0x00）：cur=7 为右耳，other=9 为左耳，bit0 属于右耳。
        let adv_right = parse_manufacturer_data(&proximity(0x2014, 0x00, 0x97, 0x18), -55, now).unwrap();
        assert_eq!(adv_right.left, Some(Level { percent: 90, charging: false }));
        assert_eq!(adv_right.right, Some(Level { percent: 70, charging: true }));
        assert_eq!(adv_right.case, Some(Level { percent: 80, charging: false }));
    }

    #[test]
    fn parses_single_battery_models_and_rejects_invalid_frames() {
        let now = Instant::now();
        // AirPods Max (0x200A)：单电池，cur=8(80%)，charging bit0=1。
        let max = parse_manufacturer_data(&proximity(0x200a, 0x00, 0x08, 0x10), -50, now).unwrap();
        assert!(max.single);
        assert_eq!(max.left, Some(Level { percent: 80, charging: true }));
        assert_eq!(max.right, None);
        assert_eq!(max.case, None);

        // cur=0 且 other=6(60%) 时兼容读取 other 侧。
        let alt = parse_manufacturer_data(&proximity(0x200a, 0x00, 0x60, 0x20), -50, now).unwrap();
        assert_eq!(alt.left, Some(Level { percent: 60, charging: true }));

        // 非 Apple 音频型号（如非 0x20xx）、短帧或全未知 nibble 必须拒绝。
        assert!(parse_manufacturer_data(&proximity(0x0265, 0x20, 0x88, 0x08), -50, now).is_none());
        assert!(parse_manufacturer_data(&proximity(0x2014, 0x20, 0xff, 0x0f), -50, now).is_none());
        assert!(parse_manufacturer_data(&[0x07, 0x19, 0x01, 0x14, 0x20], -50, now).is_none());
    }

    #[test]
    fn combine_merges_sides_filters_distant_pairs_and_keeps_weaker_bud_timestamp() {
        let now = Instant::now();
        let older = now - Duration::from_secs(20);
        let newer = now - Duration::from_secs(5);
        // 左耳 60% 较早，右耳 80% 较新，旁边另一副同型号弱信号(-85 dBm)应被 RSSI 差值排除。
        let left_only = parse_manufacturer_data(&proximity(0x2014, 0x20, 0xf6, 0x0f), -50, older).unwrap();
        let right_case = parse_manufacturer_data(&proximity(0x2014, 0x00, 0xf8, 0x49), -52, newer).unwrap();
        let neighbor = parse_manufacturer_data(&proximity(0x2014, 0x20, 0x11, 0x01), -85, now).unwrap();

        let sample = combine(&[left_only, right_case, neighbor], now).unwrap();
        let parts = sample.parts.unwrap();
        assert_eq!(parts.left.unwrap().measured_at, older);
        assert_eq!(parts.case.unwrap().measured_at, newer);
        let later = parts.fresh(older + SAMPLE_LIFETIME, SAMPLE_LIFETIME).unwrap();
        assert!(later.left.is_none());
        assert_eq!(later.right.unwrap().percent, 80);
        assert!(parts.fresh(newer + SAMPLE_LIFETIME, SAMPLE_LIFETIME).is_none());
        assert_eq!(sample.measured_at, older);
        let bat = sample.battery().unwrap();
        assert_eq!((bat.percent, bat.charging, bat.approximate), (Some(60), Some(false), true));
        assert_eq!(sample.reading.right, Some(Level { percent: 80, charging: false }));
        assert_eq!(sample.reading.case, Some(Level { percent: 90, charging: true }));

        // 过期广播不发布。
        let expired = parse_manufacturer_data(&proximity(0x2014, 0x20, 0x88, 0x08), -50,
            now - SAMPLE_LIFETIME - Duration::from_secs(1)).unwrap();
        assert!(combine(&[expired], now).is_none());
    }

    #[test]
    fn evaluate_isolates_distinct_pids_and_refuses_ambiguous_same_pid_pairs() {
        let now = Instant::now();
        let mut cache = HashMap::new();
        insert_bounded(&mut cache, 1, parse_manufacturer_data(&proximity(0x2014, 0x20, 0x86, 0x09), -50, now).unwrap(), now);
        insert_bounded(&mut cache, 2, parse_manufacturer_data(&proximity(0x200a, 0x00, 0x09, 0x00), -52, now).unwrap(), now);

        // 两台不同 PID 设备互不干扰。
        let reqs = vec![
            Request { address: 0xaa, pid: Some(0x2014) },
            Request { address: 0xbb, pid: Some(0x200a) },
        ];
        let res = evaluate(&reqs, &cache, now);
        assert_eq!(res[&0xaa].sample.as_ref().unwrap().battery().unwrap().percent, Some(60));
        assert_eq!(res[&0xbb].sample.as_ref().unwrap().battery().unwrap().percent, Some(90));

        // 两台相同 PID 设备同时在线时拒绝猜测归属。
        let dup = vec![
            Request { address: 0xaa, pid: Some(0x2014) },
            Request { address: 0xcc, pid: Some(0x2014) },
        ];
        let res_dup = evaluate(&dup, &cache, now);
        assert!(res_dup[&0xaa].sample.is_none() && res_dup[&0xaa].status == "ambiguous_pair");
        assert!(res_dup[&0xcc].sample.is_none() && res_dup[&0xcc].status == "ambiguous_pair");
    }
}
