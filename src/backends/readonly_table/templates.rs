//! Versioned model data. Pack files can name a Rust profile, never a HID command.
mod queries;
use super::*;
use crate::device_pack::{MODEL_LIMIT, PAYLOAD_LIMIT};
use serde::Deserialize;
use std::collections::BTreeMap;

const SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/passive.json"));
const RAPOO: u16 = 0x24ae;
const TRIAL_LIMIT: usize = 16 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack<'a> {
    schema: u16,
    revision: u32,
    vid: Option<&'a str>,
    #[serde(borrow)]
    devices: Vec<Model<'a>>,
    #[serde(borrow)]
    queries: Option<Vec<queries::Addition<'a>>>,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Model<'a> {
    vid: Option<&'a str>,
    name: &'a str,
    pid: &'a str,
    protocol: Protocol,
    usages: Vec<&'a str>,
    input_len: Option<u16>,
}

#[derive(Clone, Copy, Deserialize, serde::Serialize, Debug, PartialEq, Eq)]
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
    const fn profile(self) -> Profile {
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
    const fn entry<'a>(&self, name: &'a str, pid: u16, usage: u16) -> ProtoEntry<'a> {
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

fn valid_model(name: &str, pid: u16) -> bool {
    !matches!(pid, 0 | 0xffff)
        && !name.trim().is_empty()
        && name.len() <= 96
        && !name.chars().any(|c| c.is_control() || c == '|')
}

fn parse(source: &str) -> Result<Pack<'_>, String> {
    if source.len() > PAYLOAD_LIMIT {
        return Err("模板过长".into());
    }
    let pack: Pack =
        serde_json::from_str(source.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    // The signed r1 baseline and legacy trial files have one top-level VID.
    match (pack.schema, pack.vid, &pack.queries) {
        (1, Some(vid), None) if hex(vid)? == RAPOO => (),
        (2, None, None) if !pack.devices.is_empty() => (),
        (3, None, Some(queries)) if !queries.is_empty() => (),
        _ => return Err("模板版本与厂商字段不匹配".into()),
    }
    let count = pack.devices.len() + pack.queries.as_ref().map_or(0, Vec::len);
    if pack.revision == 0 || count > MODEL_LIMIT || (count == 0 && pack.revision != 1) {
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
        if !valid_model(row.name, pid) || !seen.insert((vid, pid)) {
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

#[cfg(test)]
fn compile(source: &'static str) -> Result<Vec<ProtoEntry<'static>>, String> {
    let mut entries = Vec::new();
    let pack = parse(source)?;
    if pack.devices.is_empty() || pack.queries.is_some() {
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

// Immutable mapped data. Scans never deserialize the catalog or retain a heap copy.
fn builtins() -> &'static [ProtoEntry<'static>] {
    static ENTRIES: &[ProtoEntry<'static>] =
        include!(concat!(env!("OUT_DIR"), "/model-entries.in"));
    ENTRIES
}

pub(super) fn entries(vid: u16, pid: u16) -> &'static [ProtoEntry<'static>] {
    let all = builtins();
    let start = all.partition_point(|e| (e.vid, e.pid) < (vid, pid));
    let rest = &all[start..];
    &rest[..rest.partition_point(|e| (e.vid, e.pid) == (vid, pid))]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionData<'a> {
    schema: u32,
    revision: u32,
    #[serde(borrow)]
    devices: Vec<ExtensionModel<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionModel<'a> {
    id: &'a str,
    profile: &'a str,
    name: String,
}

impl Rules {
    // The signed extension selects a fixed, vendor-scoped reader. It cannot
    // supply raw commands, report lengths, wildcards or configuration writes.
    pub(crate) fn load_extension(source: &str, revision: u32) -> Result<Self, String> {
        if source.len() > PAYLOAD_LIMIT { return Err("Extension is too large".into()); }
        let data: ExtensionData<'_> = serde_json::from_str(source).map_err(|e| e.to_string())?;
        if data.schema != 1 || data.revision != revision || revision <= 1
            || !(1..=MODEL_LIMIT).contains(&data.devices.len()) {
            return Err("Invalid extension metadata".into());
        }
        let mut rules = Rules::default();
        for row in data.devices {
            let (v,p) = row.id.split_once(':').ok_or("Invalid USB identifier")?;
            let (vid,pid) = (hex(v)?,hex(p)?);
            let index = queries::PROFILES.iter().position(|(id,e,_)| *id == row.profile
                && e.vid == vid && matches!(e.proto, ProtoKind::BatteryHub(_)))
                .ok_or("Unsupported BatteryHub profile")?;
            if !valid_model(&row.name,pid) || row.name.trim() != row.name
                || rules.hub.insert((vid,pid),(index,row.name.into_boxed_str())).is_some() {
                return Err("Duplicate or invalid BatteryHub device".into());
            }
        }
        Ok(rules)
    }

    fn hub_entry(&self, key: (u16,u16)) -> Option<ProtoEntry<'_>> {
        let (pos,name) = self.hub.get(&key)?;
        Some(ProtoEntry { name, pid:key.1, ..queries::PROFILES[*pos].1 })
    }

    pub(super) fn batteryhub_entry(&self, i: &HidInterface) -> Option<ProtoEntry<'_>> {
        let key = (i.vendor_id, i.product_id);
        let e = self.hub_entry(key)?;
        if reserved_by_rog(i) || TABLE.iter().any(|r| (r.vid,r.pid) == key)
            || !entries(key.0,key.1).is_empty() {
            return None;
        }
        ((e.usage_page,e.usage)==(i.usage_page,i.usage)
            && e.mi.is_none_or(|mi| path_has_mi(&i.path,mi))
            && capacities_match(e.proto,i)).then_some(e)
    }

    #[cfg(test)]
    pub(super) fn hub_entries(&self) -> Vec<ProtoEntry<'_>> {
        self.hub.keys().filter_map(|&key| self.hub_entry(key)).collect()
    }
}

fn reserved(vid: u16, pid: u16) -> bool {
    TABLE
        .iter()
        .chain(entries(vid, pid))
        .any(|e| e.vid == vid && e.pid == pid)
        || match vid {
            RAPOO => {
                crate::backends::rapoo::model(pid).is_some()
                    || crate::backends::rapoo_vt3pro::supports_receiver(pid)
                    || matches!(pid, 0x1851 | 0x1872 | 0x1870 | 0x407b)
            }
            0x248a => pid == 0x5b2f, // INPHIC IN9, dedicated backend
            0x2f68 => false,
            _ => true,
        }
}

// Only the exact built-in 17-byte CompX battery exchange is exposed to MCP.
// A wildcard, a signed addition or a trial must never grant this capability.
pub(crate) fn allows_mcp_query(i: &HidInterface) -> bool {
    match_entry(i).is_some_and(|entry| {
        matches!(entry.proto, ProtoKind::CompX17Output)
            && entry.pid != 0
            && entries(i.vendor_id, i.product_id)
                .iter()
                .any(|model| std::ptr::eq(model, entry))
    })
}

pub(crate) fn mcp_battery(i: &HidInterface) -> Result<Battery, &'static str> {
    if !allows_mcp_query(i) { return Err("Unsupported target"); }
    let api = HidApi::load().map_err(|_| "HID unavailable")?;
    let lock = channel::lock(&channel::collection_group(i));
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let entry = match_entry(i).ok_or("Unsupported target")?;
    match query_entry(&api, i, entry) {
        Ok(Parsed::Battery(b)) => Ok(b),
        _ => Err("Battery reading unavailable"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Rule {
    name: String,
    pid: u16,
    usage: u16,
    len: u16,
    protocol: Protocol,
}

#[derive(Default, Debug)]
pub(crate) struct Rules {
    hub: BTreeMap<(u16, u16), (usize, Box<str>)>,
    passive: BTreeMap<(u16, u16), Rule>,
    queries: BTreeMap<(u16, u16), queries::Query>,
}

impl Rules {
    pub(crate) fn validate_source(source: &str) -> Result<(u32, usize), String> {
        let pack = parse(source)?;
        Ok((pack.revision, Self::from_pack(pack)?.count()))
    }

    pub(crate) fn load(source: &str, revision: u32) -> Result<Self, String> {
        let pack = parse(source)?;
        if pack.revision != revision {
            return Err("设备库版本不一致".into());
        }
        Self::from_pack(pack)
    }

    fn from_pack(pack: Pack<'_>) -> Result<Self, String> {
        let mut out = Self::default();
        for row in pack.devices {
            let rule = Rule::from_model(row)?;
            if reserved(rule.key().0, rule.pid) {
                return Err("VID/PID 已有内置适配，禁止覆盖".into());
            }
            out.passive.insert(rule.key(), rule);
        }
        for addition in pack.queries.into_iter().flatten() {
            let (key, query) = addition.validate()?;
            if out.passive.contains_key(&key) || out.queries.insert(key, query).is_some() {
                return Err("重复的查询型号".into());
            }
        }
        Ok(out)
    }

    pub(crate) fn extends(&self, old: &Self) -> bool {
        old.passive
            .iter()
            .all(|(k, r)| self.passive.get(k) == Some(r))
            && old
                .queries
                .iter()
                .all(|(k, r)| self.queries.get(k) == Some(r))
    }

    pub(crate) fn count(&self) -> usize {
        self.passive.len() + self.queries.len() + self.hub.len()
    }

    fn contains(&self, key: (u16, u16)) -> bool {
        self.passive.contains_key(&key) || self.queries.contains_key(&key)
    }

    fn find(&self, i: &HidInterface) -> Option<&Rule> {
        self.passive
            .get(&(i.vendor_id, i.product_id))
            .filter(|r| r.matches(i))
    }

    pub(super) fn lookup(&self, i: &HidInterface) -> Option<ProtoEntry<'_>> {
        if let Some(q) = self.queries.get(&(i.vendor_id, i.product_id)) {
            return q.lookup(i);
        }
        let rule = self.find(i)?;
        Some(rule.entry())
    }

    #[cfg(test)]
    pub(crate) fn replay_match(&self, i: &HidInterface, frame: &[u8]) -> Option<(&str, u8)> {
        let name = self.lookup(i)?.name;
        let Parsed::Battery(battery) = self.find(i)?.decode(frame)? else { return None; };
        Some((name, battery.percent?))
    }

    pub(super) fn read(&self, api: &HidApi, i: &HidInterface) -> Result<Parsed, String> {
        if let Some(q) = self.queries.get(&(i.vendor_id, i.product_id)) {
            let entry = q.lookup(i).ok_or(UNAVAILABLE)?;
            return query_entry(api, i, &entry);
        }
        let rule = self.find(i).ok_or(UNAVAILABLE)?;
        rule.listen_on(i)
    }
}

impl Rule {
    // Called only on a model already checked by parse().
    fn from_model(row: Model<'_>) -> Result<Self, String> {
        let [usage] = row.usages.as_slice() else {
            return Err("必须指定唯一 Usage".into());
        };
        Ok(Self {
            name: row.name.into(),
            pid: hex(row.pid)?,
            usage: hex(usage)?,
            len: row.input_len.ok_or("缺少 Input 长度")?,
            protocol: row.protocol,
        })
    }

    fn key(&self) -> (u16, u16) {
        (self.protocol.profile().vid, self.pid)
    }

    pub(super) fn entry(&self) -> ProtoEntry<'_> {
        self.protocol.profile().entry(&self.name, self.pid, self.usage)
    }

    fn listen_budget(&self) -> Duration {
        // Rapoo 7-byte BB B0 receivers can broadcast just once every three seconds.
        if self.protocol == Protocol::Vt9 && self.len == 7 && self.usage == 2 {
            Duration::from_millis(3500)
        } else {
            Duration::from_millis(500)
        }
    }

    pub(super) fn listen_on(&self, i: &HidInterface) -> Result<Parsed, String> {
        read_passive_for(i, self.listen_budget(), |frame| self.decode(frame))
    }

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

mod local;
mod trial;
#[cfg(test)]
pub(crate) use local::local_fixture;
pub(crate) use local::{
    local_rules, local_rules_error, remove_local_rule, set_local_rule_enabled, LocalRules,
    VerifiedTrial,
};
pub(crate) use queries::query_table;
pub(crate) use trial::{replay_sample, run, table, TrialFile, TrialMode};
