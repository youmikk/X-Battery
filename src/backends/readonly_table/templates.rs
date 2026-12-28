//! Versioned passive model data. Pack files can name a decoder, never a HID command.
use super::*;
use serde::Deserialize;

const SOURCE: &str = include_str!("../../../protocols/passive.json");
const RAPOO: u16 = 0x24ae;
const LIMIT: usize = 16 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack<'a> {
    schema: u16,
    revision: u32,
    vid: Option<&'a str>,
    #[serde(borrow)]
    devices: Vec<Model<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Model<'a> {
    vid: Option<&'a str>,
    name: &'a str,
    pid: &'a str,
    protocol: Protocol,
    usages: Vec<&'a str>,
    input_len: Option<u16>,
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Protocol {
    Vt9,
    V700,
    Gm5se,
    K330w,
}

// Only compiled-in decoders can grant access to a passive input collection.
// Neither the pack nor the trial file chooses the page, MI or device family.
struct Profile {
    vid: u16,
    page: u16,
    usages: &'static [&'static str],
    mi: Option<u8>,
    lengths: std::ops::RangeInclusive<u16>,
    family: DeviceFamily,
    kind: ProtoKind,
    decode: fn(&[u8]) -> Option<Parsed>,
}

impl Protocol {
    fn profile(self) -> Profile {
        match self {
            Self::Vt9 => Profile {
                vid: RAPOO,
                page: 0xff00,
                usages: &["0002", "000E"],
                mi: None,
                lengths: 7..=4096,
                family: DeviceFamily::Mouse,
                kind: ProtoKind::RapooVt9Passive,
                decode: parse_rapoo_vt9_passive,
            },
            Self::V700 => Profile {
                vid: RAPOO,
                page: 0xff00,
                usages: &["0002", "000E"],
                mi: None,
                lengths: 9..=4096,
                family: DeviceFamily::Keyboard,
                kind: ProtoKind::RapooV700Passive,
                decode: parse_rapoo_v700_passive,
            },
            Self::Gm5se => Profile {
                vid: 0x248a,
                page: 0xff05,
                usages: &["0001"],
                mi: Some(2),
                lengths: 9..=9,
                family: DeviceFamily::Mouse,
                kind: ProtoKind::LeobogGm5Se,
                decode: parse_leobog_gm5_se,
            },
            Self::K330w => Profile {
                vid: 0x2f68,
                page: 0xffc2,
                usages: &["0002"],
                mi: None,
                lengths: 65..=65,
                family: DeviceFamily::Keyboard,
                kind: ProtoKind::DurgodK330w,
                decode: parse_durgod_k330w,
            },
        }
    }
}

impl Profile {
    fn entry<'a>(&self, name: &'a str, pid: u16, usage: u16) -> ProtoEntry<'a> {
        ProtoEntry {
            name,
            vid: self.vid,
            pid,
            usage_page: self.page,
            usage,
            mi: self.mi,
            family: self.family,
            proto: self.kind,
        }
    }
}

fn hex(s: &str) -> Result<u16, String> {
    if s.len() != 4 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("需要四位十六进制标识".into());
    }
    u16::from_str_radix(s, 16).map_err(|e| e.to_string())
}

fn parse(source: &str) -> Result<Pack<'_>, String> {
    if source.len() > LIMIT {
        return Err("模板过长".into());
    }
    let pack: Pack =
        serde_json::from_str(source.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    // The signed r1 baseline and legacy trial files have one top-level VID.
    match (pack.schema, pack.vid) {
        (1, Some(vid)) if hex(vid)? == RAPOO => (),
        (2, None) if !pack.devices.is_empty() => (),
        _ => return Err("模板版本与厂商字段不匹配".into()),
    }
    if pack.revision == 0
        || pack.devices.len() > 64
        || (pack.devices.is_empty() && pack.revision != 1)
    {
        return Err("不支持的模板版本、厂商或条目数量".into());
    }
    let mut seen = std::collections::HashSet::new();
    for row in &pack.devices {
        let profile = row.protocol.profile();
        let vid = match (pack.vid, row.vid) {
            (Some(v), None) | (None, Some(v)) => hex(v)?,
            _ => return Err("每个型号必须指定唯一厂商".into()),
        };
        if vid != profile.vid {
            return Err("协议不适用于此厂商".into());
        }
        let pid = hex(row.pid)?;
        if pid == 0
            || pid == 0xffff
            || !seen.insert((vid, pid))
            || row.name.trim().is_empty()
            || row.name.len() > 96
            || row.name.chars().any(|c| c.is_control() || c == '|')
        {
            return Err("无效的型号或重复 VID/PID".into());
        }
        if !(1..=2).contains(&row.usages.len())
            || !row.usages.iter().all(|u| profile.usages.contains(u))
            || (row.usages.len() == 2 && row.usages[0] == row.usages[1])
            || row.input_len.is_some_and(|n| !profile.lengths.contains(&n))
        {
            return Err("不支持的 Usage 或 Input 长度".into());
        }
    }
    Ok(pack)
}

fn compile(source: &'static str) -> Result<Vec<ProtoEntry<'static>>, String> {
    let mut entries = Vec::new();
    let pack = parse(source)?;
    if pack.devices.is_empty() {
        return Err("内置设备库不能为空".into());
    }
    for row in pack.devices {
        if row.input_len.is_some() {
            return Err("内置条目由协议限定长度".into());
        }
        let profile = row.protocol.profile();
        let pid = hex(row.pid)?;
        for usage in row.usages {
            entries.push(profile.entry(row.name, pid, hex(usage)?));
        }
    }
    Ok(entries)
}

pub(super) fn entries(vid: u16) -> &'static [ProtoEntry<'static>] {
    static CACHE: OnceLock<Vec<ProtoEntry>> = OnceLock::new();
    if !matches!(vid, RAPOO | 0x248a | 0x2f68) {
        return &[];
    }
    CACHE.get_or_init(|| compile(SOURCE).unwrap_or_default())
}

fn reserved(vid: u16, pid: u16) -> bool {
    TABLE
        .iter()
        .chain(entries(vid))
        .any(|e| e.vid == vid && e.pid == pid)
        || match vid {
            RAPOO => {
                crate::backends::rapoo::model(pid).is_some()
                    || matches!(
                        pid,
                        0x1851 | 0x185a | 0x1244 | 0x1205 | 0x187b | 0x1872 | 0x1870 | 0x407b
                    )
            }
            0x248a => pid == 0x5b2f, // INPHIC IN9, dedicated backend
            0x2f68 => false,
            _ => true,
        }
}

#[derive(Debug, PartialEq, Eq)]
struct Rule {
    name: String,
    pid: u16,
    usage: u16,
    len: u16,
    protocol: Protocol,
}

#[derive(Default, Debug)]
pub(crate) struct Rules(Vec<Rule>);

impl Rules {
    pub(crate) fn load(source: &str, revision: u32) -> Result<Self, String> {
        let pack = parse(source)?;
        if pack.revision != revision {
            return Err("设备库版本不一致".into());
        }
        Self::from_pack(pack)
    }

    fn from_pack(pack: Pack<'_>) -> Result<Self, String> {
        let mut out = Vec::new();
        for row in pack.devices {
            let pid = hex(row.pid)?;
            if reserved(row.protocol.profile().vid, pid) {
                return Err("VID/PID 已有内置适配，禁止覆盖".into());
            }
            let [usage] = row.usages.as_slice() else {
                return Err("必须指定唯一 Usage".into());
            };
            out.push(Rule {
                name: row.name.into(),
                pid,
                usage: hex(usage)?,
                len: row.input_len.ok_or("缺少 Input 长度")?,
                protocol: row.protocol,
            });
        }
        Ok(Self(out))
    }

    pub(crate) fn extends(&self, old: &Self) -> bool {
        old.0.iter().all(|r| self.0.contains(r))
    }

    pub(crate) fn count(&self) -> usize {
        self.0.len()
    }

    fn find(&self, i: &HidInterface) -> Option<&Rule> {
        self.0.iter().find(|r| r.matches(i))
    }

    pub(super) fn lookup(&self, i: &HidInterface) -> Option<ProtoEntry<'_>> {
        let rule = self.find(i)?;
        Some(
            rule.protocol
                .profile()
                .entry(&rule.name, rule.pid, rule.usage),
        )
    }

    pub(super) fn listen(&self, i: &HidInterface) -> Result<Parsed, String> {
        let rule = self.find(i).ok_or(UNAVAILABLE)?;
        read_passive(i, |frame| rule.decode(frame))
    }
}

impl Rule {
    fn matches(&self, i: &HidInterface) -> bool {
        let profile = self.protocol.profile();
        (
            i.vendor_id,
            i.product_id,
            i.usage_page,
            i.usage,
            i.input_len,
        ) == (profile.vid, self.pid, profile.page, self.usage, self.len)
            && profile.mi.is_none_or(|mi| path_has_mi(&i.path, mi))
            && capacities_match(profile.kind, i)
    }

    fn decode(&self, frame: &[u8]) -> Option<Parsed> {
        if frame.len() != usize::from(self.len) {
            return None;
        }
        (self.protocol.profile().decode)(frame)
    }
}

#[cfg(any(test, feature = "adaptation"))]
mod trial;
#[cfg(feature = "adaptation")]
pub(crate) use trial::{run, table, TrialMode};
