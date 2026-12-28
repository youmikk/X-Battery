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

#[derive(Clone, Copy, Deserialize)]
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
        || !(1..=64).contains(&pack.devices.len())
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

fn compile(source: &'static str) -> Result<Vec<ProtoEntry>, String> {
    let mut entries = Vec::new();
    for row in parse(source)?.devices {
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

pub(super) fn entries(vid: u16) -> &'static [ProtoEntry] {
    static CACHE: OnceLock<Vec<ProtoEntry>> = OnceLock::new();
    if vid != VID {
        return &[];
    }
    CACHE.get_or_init(|| compile(SOURCE).unwrap_or_default())
}

#[cfg(any(test, feature = "adaptation"))]
mod trial;
#[cfg(feature = "adaptation")]
pub(crate) use trial::{run, table, TrialMode};
