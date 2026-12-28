//! Versioned passive model data. Pack files can name a decoder, never a HID command.
use super::*;
use serde::Deserialize;

const SOURCE: &str = include_str!("../../../protocols/rapoo-passive.json");
const VID: u16 = 0x24ae;
const LIMIT: usize = 16 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack<'a> {
    schema: u16,
    revision: u32,
    vid: &'a str,
    #[serde(borrow)]
    devices: Vec<Model<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Model<'a> {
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
}

impl Protocol {
    fn kind(self) -> (ProtoKind, DeviceFamily) {
        match self {
            Self::Vt9 => (ProtoKind::RapooVt9Passive, DeviceFamily::Mouse),
            Self::V700 => (ProtoKind::RapooV700Passive, DeviceFamily::Keyboard),
        }
    }
    fn min_len(self) -> u16 {
        match self {
            Self::Vt9 => 7,
            Self::V700 => 9,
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
    if pack.schema != 1
        || pack.revision == 0
        || hex(pack.vid)? != VID
        || pack.devices.len() > 64
        || (pack.devices.is_empty() && pack.revision != 1)
    {
        return Err("不支持的模板版本、厂商或条目数量".into());
    }
    let mut seen = std::collections::HashSet::new();
    for row in &pack.devices {
        let pid = hex(row.pid)?;
        if pid == 0
            || pid == 0xffff
            || !seen.insert(pid)
            || row.name.trim().is_empty()
            || row.name.len() > 96
            || row.name.chars().any(|c| c.is_control() || c == '|')
        {
            return Err("无效的型号或重复 PID".into());
        }
        if !(1..=2).contains(&row.usages.len())
            || !row.usages.iter().all(|u| matches!(*u, "0002" | "000E"))
            || (row.usages.len() == 2 && row.usages[0] == row.usages[1])
            || row
                .input_len
                .is_some_and(|n| !(row.protocol.min_len()..=4096).contains(&n))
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
        let (proto, family) = row.protocol.kind();
        let pid = hex(row.pid)?;
        for usage in row.usages {
            entries.push(ProtoEntry {
                name: row.name,
                vid: VID,
                pid,
                usage_page: 0xff00,
                usage: hex(usage)?,
                mi: None,
                family,
                proto,
            });
        }
    }
    Ok(entries)
}

pub(super) fn entries(vid: u16) -> &'static [ProtoEntry<'static>] {
    static CACHE: OnceLock<Vec<ProtoEntry>> = OnceLock::new();
    if vid != VID {
        return &[];
    }
    CACHE.get_or_init(|| compile(SOURCE).unwrap_or_default())
}

fn reserved(pid: u16) -> bool {
    TABLE
        .iter()
        .chain(entries(VID))
        .any(|e| e.vid == VID && e.pid == pid)
        || crate::backends::rapoo::model(pid).is_some()
        || matches!(
            pid,
            0x1851 | 0x185a | 0x1244 | 0x1205 | 0x187b | 0x1872 | 0x1870 | 0x407b
        )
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
            if reserved(pid) {
                return Err("PID 已有内置适配，禁止覆盖".into());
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
        if i.vendor_id != VID || i.usage_page != 0xff00 {
            return None;
        }
        self.0
            .iter()
            .find(|r| (r.pid, r.usage, r.len) == (i.product_id, i.usage, i.input_len))
    }

    pub(super) fn lookup(&self, i: &HidInterface) -> Option<ProtoEntry<'_>> {
        let rule = self.find(i)?;
        let (proto, family) = rule.protocol.kind();
        Some(ProtoEntry {
            name: &rule.name,
            vid: VID,
            pid: rule.pid,
            usage_page: 0xff00,
            usage: rule.usage,
            mi: None,
            family,
            proto,
        })
    }

    pub(super) fn listen(&self, i: &HidInterface) -> Result<Parsed, String> {
        let rule = self.find(i).ok_or(UNAVAILABLE)?;
        read_passive(i, |frame| rule.decode(frame))
    }
}

impl Rule {
    fn decode(&self, frame: &[u8]) -> Option<Parsed> {
        if frame.len() != usize::from(self.len) {
            return None;
        }
        match self.protocol {
            Protocol::Vt9 => parse_rapoo_vt9_passive(frame),
            Protocol::V700 => parse_rapoo_v700_passive(frame),
        }
    }
}

#[cfg(any(test, feature = "adaptation"))]
mod trial;
#[cfg(feature = "adaptation")]
pub(crate) use trial::{run, table, TrialMode};
