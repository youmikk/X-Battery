//! BatteryHub Rust 3.1 known-receiver reader. Device selection, ownership,
//! handle lifetime and publication stay in X-Battery. No second scan or cache.
mod codec;
use super::{
    exact_battery, feature, Duration, HidDevice, HidInterface, Instant, Parsed, UNAVAILABLE,
};
use codec::*;
use std::sync::atomic::{AtomicU16, Ordering};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Family {
    Compx,
    Bitmouse,
    BitmouseCable,
    Holtek,
    DriverCore,
    DriverCoreNear,
    Launcher,
    Icarus,
    Raigor,
    Telink,
    Sinowealth,
    NearLink,
    Yjx,
    EvisionMouse,
    HecateMouse,
    Crociris,
    Scyrox,
    DeluxM800,
    Semico,
    Evision,
    EvisionAtk,
    HecateCable,
    Hecate,
    Blk,
    Xiberia,
}

impl Family {
    pub(super) fn lengths(self) -> (u16, u16, u16) {
        use Family::*;
        match self {
            Compx => (17, 17, 0),
            Holtek => (65, 65, 9),
            DriverCore | DriverCoreNear => (0, 0, 65),
            Launcher | Crociris | Semico | Yjx => (65, 65, 0),
            Raigor => (8, 8, 0),
            Sinowealth => (0, 0, 8),
            Telink => (33, 33, 1001),
            DeluxM800 => (0, 0, 33),
            _ => (64, 64, 0),
        }
    }

    pub(super) fn matches(self, i: &HidInterface) -> bool {
        // Unlike the legacy table, FFFF:0000 is literal for DriverCore.
        if self == Self::DriverCore && (i.usage_page, i.usage) != (0xffff, 0) {
            return false;
        }
        let shape = (i.input_len, i.output_len, i.feature_len);
        shape == self.lengths() || (self == Self::NearLink && shape == (64, 256, 0))
    }
}

fn value(level: i32, charging: Option<bool>) -> Option<Parsed> {
    // The shared receiver table treats zero/unknown as no live sample.
    (1..=100)
        .contains(&level)
        .then(|| exact_battery(level as u8, charging, None))
}
fn pair((level, charging): (i32, bool)) -> Option<Parsed> {
    value(level, Some(charging))
}
fn payload(r: &[u8]) -> &[u8] {
    r.strip_prefix(&[0]).unwrap_or(r)
}

fn ask<T>(dev: &mut HidDevice, packet: &[u8], parse: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
    let mut result = None;
    dev.transact(packet, 650, |raw| {
        let r = payload(raw);
        if r.starts_with(payload(packet)) && r[payload(packet).len()..].iter().all(|&b| b == 0) {
            return false;
        }
        result = parse(r);
        result.is_some()
    })?;
    result
}

fn interrupt(dev: &mut HidDevice, family: Family) -> Option<Parsed> {
    use Family::*;
    match family {
        Compx => {
            let status = compx::request_with_selector(compx::CMD_STATUS, 0);
            if ask(dev, &status, compx::parse_status) == Some(false) {
                return Some(Parsed::Offline);
            }
            let power = compx::request_with_selector(compx::CMD_POWER, 0);
            let (level, charging, mv) = ask(dev, &power, compx::parse_power)?;
            (1..=100).contains(&level).then(|| {
                exact_battery(
                    level as u8,
                    Some(charging),
                    u16::try_from(mv).ok().filter(|&v| v > 0),
                )
            })
        }
        Bitmouse | BitmouseCable => {
            let target = u8::from(family == Bitmouse);
            let mut query =
                |cmd| ask(dev, &atk::request(cmd, target), |r| atk::parse(r, cmd)).flatten();
            let level = query(atk::CMD_LEVEL).filter(|v| (1..=100).contains(v))?;
            let charging = query(atk::CMD_CHARGING).filter(|v| *v <= 1).map(|v| v == 1);
            value(level.into(), charging)
        }
        Launcher => {
            let op = darmoshark_m3pro::OP_RECEIVER;
            ask(dev, &darmoshark_m3pro::request(op), |r| {
                darmoshark_m3pro::level(r, op)
            })
            .and_then(pair)
        }
        Icarus => {
            let r = dev.transact_control_output_armed(&pressplay::REQUEST, 500, |r| {
                pressplay::parse(payload(r)).is_some()
            })?;
            pressplay::parse(payload(&r)).and_then(pair)
        }
        Raigor => {
            let (level, connected) = ask(dev, &raigor::REQUEST, raigor::decode)?;
            if !connected {
                Some(Parsed::Offline)
            } else {
                value(level, None)
            }
        }
        NearLink => value(ask(dev, &[0xa0, 2], ml903_nearlink::parse)?, None),
        Yjx => ask(dev, &mchose_g3::request(), mchose_g3::decode).and_then(pair),
        Evision | EvisionMouse | EvisionAtk | HecateMouse => {
            static SEQ: AtomicU16 = AtomicU16::new(1);
            let seq = if family == HecateMouse {
                evision::G3M_SUM
            } else {
                SEQ.fetch_add(1, Ordering::Relaxed).max(1)
            };
            let mut request = evision::request(seq, matches!(family, EvisionAtk | HecateMouse));
            if family == EvisionMouse {
                request[4] = 2;
            }
            ask(dev, &request, |r| {
                let reading = evision::parse(r, seq)??;
                Some(if family == HecateMouse {
                    evision::g3m_state(reading.0, *r.get(9)?, false)
                } else {
                    reading
                })
            })
            .and_then(pair)
        }
        Crociris => {
            let (level, charging, _) = ask(dev, &[0, 0xaa, 0x12, 0, 0], crociris::parse)?;
            pair((level, charging))
        }
        Scyrox => ask(dev, &scyrox::request(), scyrox::parse_battery).and_then(pair),
        Semico => match ask(dev, &semico::request(), semico::parse)? {
            Some(level) => value(level, None),
            None => Some(Parsed::Offline),
        },
        Hecate | HecateCable => {
            let report = if family == HecateCable { 0xe0 } else { 0xd0 };
            ask(dev, &[report, 0x35, 0xbb, 1], |r| hecate::parse(r, report)).and_then(pair)
        }
        Blk | Xiberia => {
            if family == Xiberia {
                let level = ask(dev, &[0x55, 0x65, 0], xiberia::parse_actions)
                    .or_else(|| ask(dev, &[0x55, 0x10, 1], xiberia::parse_status));
                if let Some(level) = level {
                    return value(level, None);
                }
            }
            let (level, charging, _) = ask(dev, &headsets_55::REQUEST, headsets_55::stated_parse)?;
            pair((level, charging))
        }
        _ => None,
    }
}

pub(super) fn read(i: &HidInterface, family: Family) -> Result<Parsed, String> {
    use Family::*;
    if !family.matches(i) {
        return Err(UNAVAILABLE.into());
    }
    let delay = |ms| std::thread::sleep(Duration::from_millis(ms));
    let result = match family {
        Holtek => {
            let mut d = HidDevice::open_read_only(i)?;
            let mut ch = feature::FeatureChannel::open(i)?;
            ch.send(&[0, 0x82], 300)?;
            let end = Instant::now() + Duration::from_millis(700);
            loop {
                let Some(left) = end.checked_duration_since(Instant::now()) else {
                    break None;
                };
                let Some(raw) = d.read_report(left.as_millis().max(1) as u32) else {
                    break None;
                };
                if let Some(r) = mad_g::parse(payload(&raw)) {
                    break r.map_or(Some(Parsed::Offline), pair);
                }
            }
        }
        DriverCore | DriverCoreNear => {
            let mut ch = feature::FeatureChannel::open(i)?;
            ch.send(&drivercore::QUERY, 300)?;
            let mut hit = None;
            for _ in 0..16 {
                delay(50);
                if let Some(r) = drivercore::decode(&ch.receive_raw(0, 200)?) {
                    hit = match r {
                        drivercore::Reply::Offline => Some(Parsed::Offline),
                        drivercore::Reply::Battery { percent, charging } => {
                            pair((percent, charging))
                        }
                    };
                    break;
                }
            }
            hit
        }
        Sinowealth => {
            let mut ch = feature::FeatureChannel::open(i)?;
            let mut get = |cmd| {
                ch.send(&[sinowealth::REPORT, cmd], 300)?;
                delay(100);
                ch.receive(sinowealth::REPORT, 300)
            };
            match sinowealth::parse_link(&get(sinowealth::CMD_LINK)?) {
                Some(false) => Some(Parsed::Offline),
                Some(true) => sinowealth::parse_battery(&get(sinowealth::CMD_BATTERY)?)
                    .and_then(|v| value(v.into(), None)),
                None => None,
            }
        }
        Telink => {
            let mut ch = feature::FeatureChannel::open(i)?;
            ch.send(&[0x51, 6], 300)?;
            (0..5).find_map(|_| {
                delay(40);
                telink(&ch.receive(0x51, 200).ok()?)
            })
        }
        DeluxM800 => {
            static SEQ: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);
            let mut ch = feature::FeatureChannel::open(i)?;
            ch.send(&[12, 1, 32, 0, SEQ.fetch_add(1, Ordering::Relaxed)], 300)?;
            delay(20);
            delux(&ch.receive(12, 300)?)
        }
        _ => interrupt(&mut HidDevice::open(i)?, family),
    };
    result.ok_or_else(|| UNAVAILABLE.into())
}

fn telink(r: &[u8]) -> Option<Parsed> {
    if r.len() < 13
        || r[..3] != [0x51, 6, 1]
        || !matches!(r[4..6], [0x8a, 0x24] | [0xe1, 0xff])
        || !matches!(r[10] & 15, 0 | 8 | 9)
        || r[12] > 1
    {
        return None;
    }
    value(r[11].into(), Some(r[12] == 1))
}
fn delux(r: &[u8]) -> Option<Parsed> {
    if r.len() < 20 || r[0] != 12 || r[2] != 32 || r[3] != 0 || r[18] > 100 {
        return None;
    }
    match r[19] {
        0 => value(r[18].into(), Some(false)),
        2 if r[6] != 0 || r[18] != 0 => value(100, Some(true)),
        _ => None, // ADC reports charger voltage during charging.
    }
}

#[cfg(test)]
mod tests {
    use super::super::{target, templates, tests::iface, ProtoKind};
    use super::*;
    use crate::backends::{filter_batteryhub, BackendId};

    fn downloaded() -> templates::Rules {
        let source = include_str!(concat!(env!("OUT_DIR"), "/batteryhub-channel.json"));
        let data: serde_json::Value = serde_json::from_str(source).unwrap();
        templates::Rules::load_extension(source,data["revision"].as_u64().unwrap() as u32).unwrap()
    }

    #[test]
    fn upstream_is_sorted_exact_and_never_grants_mcp() {
        let rules = downloaded();
        let entries = rules.hub_entries();
        assert!(!entries.is_empty());
        assert!(entries
            .windows(2)
            .all(|w| (w[0].vid, w[0].pid) < (w[1].vid, w[1].pid)));
        let mut matched = 0;
        for e in entries {
            let ProtoKind::BatteryHub(family) = e.proto else {
                panic!("wrong profile")
            };
            let mut i = iface(
                e.vid,
                e.pid,
                e.usage_page,
                e.usage,
                e.mi.unwrap_or(0),
                family.lengths(),
            );
            assert!(templates::Rules::default().batteryhub_entry(&i).is_none());
            if rules.batteryhub_entry(&i).is_none() {
                assert!(super::super::TABLE
                    .iter()
                    .any(|t| (t.vid, t.pid) == (e.vid, e.pid)));
                continue;
            }
            matched += 1;
            assert!(!templates::allows_mcp_query(&i));
            i.input_len += 1;
            assert!(rules.batteryhub_entry(&i).is_none());
            i.input_len -= 1;
            i.usage ^= 1;
            assert!(rules.batteryhub_entry(&i).is_none());
        }
        assert!(matched > 0);
    }

    #[test]
    fn native_wins_and_identical_receivers_are_independent() {
        let rules = downloaded();
        let e = &rules.hub_entries()[0];
        let ProtoKind::BatteryHub(family) = e.proto else {
            panic!()
        };
        let i = iface(e.vid, e.pid, e.usage_page, e.usage, 1, family.lengths());
        let mut sibling = i.clone();
        sibling.path = i.path.replace("col01", "col02").replace("&0000#", "&0001#");
        let mut second = i.clone();
        second.path = i.path.replace("1234", "7890");
        let native = crate::backends::Target::new(BackendId::Rapoo, &sibling, 0);
        let mut fallback = vec![target(&i, e), target(&sibling, e), target(&second, e)];
        filter_batteryhub(&mut fallback, std::iter::empty());
        assert_eq!(fallback.len(), 2);
        filter_batteryhub(&mut fallback, std::iter::once(&native));
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].hid().unwrap().path, second.path);
    }

    #[test]
    fn short_reports_corruption_and_echo_are_not_batteries() {
        let mut status = compx::request_with_selector(compx::CMD_POWER, 0);
        status[6] = 83;
        status[7] = 1;
        status[16] = compx::checksum(&status);
        for len in 0..17 {
            assert_eq!(compx::parse_power(&status[..len]), None);
        }
        assert_eq!(compx::parse_power(&status), Some((83, true, 0)));
        status[6] ^= 1;
        assert_eq!(compx::parse_power(&status), None);
        let r = [0x51, 6, 1, 0, 0x8a, 0x24, 0, 0, 0, 0, 8, 42, 1];
        for len in 0..13 {
            assert_eq!(telink(&r[..len]), None);
        }
        assert_eq!(telink(&r), Some(exact_battery(42, Some(true), None)));
        assert_eq!(value(0, None), None);
        assert_eq!(value(101, None), None);
        assert_eq!(
            atk::parse(&atk::request(atk::CMD_LEVEL, 1), atk::CMD_LEVEL),
            None
        );
        for len in 0..=65 {
            for b in [0, 1, 0xff, 0x55] {
                let r = &[b; 65][..len];
                let _ = (
                    drivercore::decode(r),
                    evision::parse(r, 1),
                    mad_g::parse(r),
                    scyrox::parse_battery(r),
                    raigor::decode(r),
                    semico::parse(r),
                    mchose_g3::decode(r),
                    crociris::parse(r),
                    hecate::parse(r, b),
                    xiberia::parse_actions(r),
                    headsets_55::stated_parse(r),
                    delux(r),
                );
            }
        }
    }
}
