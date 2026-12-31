//! Fixed battery queries. The data can only select an audited Rust implementation.
use super::*;

const SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/query-models.json"));

// Preserve the legacy interface masks for built-ins only. Signed additions must
// narrow these to one concrete collection and pass capacities_match as well.
pub(super) static PROFILES: &[(&str, ProtoEntry<'static>, bool)] = {
    use DeviceFamily::*;
    use ProtoKind::*;
    macro_rules! define_profile {
        ($signed:literal,$id:literal,$vid:literal,$page:literal,$usage:literal,$mi:expr,$family:ident,$proto:expr) => {
            (
                $id,
                ProtoEntry {
                    name: "",
                    vid: $vid,
                    pid: 0,
                    usage_page: $page,
                    usage: $usage,
                    mi: $mi,
                    family: $family,
                    proto: $proto,
                },
                $signed,
            )
        };
    }
    include!("profiles.in")
};

fn profile(id: &str) -> Result<ProtoEntry<'static>, String> {
    PROFILES
        .iter()
        .find(|(key, ..)| *key == id)
        .map(|(_, e, _)| *e)
        .ok_or_else(|| "未知的电量查询协议".into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group<'a> {
    profile: &'a str,
    #[serde(borrow)]
    models: Vec<ModelId<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelId<'a> {
    name: &'a str,
    pid: &'a str,
}

fn groups() -> Result<Vec<Group<'static>>, String> {
    serde_json::from_str(SOURCE).map_err(|e| e.to_string())
}

#[cfg(test)]
pub(super) fn compile() -> Result<Vec<ProtoEntry<'static>>, String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for group in groups()? {
        let base = profile(group.profile)?;
        for model in group.models {
            let pid = hex(model.pid)?;
            if !valid_model(model.name, pid) || !seen.insert((base.vid, pid)) {
                return Err(format!("无效或重复的型号 {}", model.name));
            }
            out.push(ProtoEntry {
                name: model.name,
                pid,
                ..base
            });
        }
    }
    Ok(out)
}

// The signed schema requires exact collection evidence even if an older
// built-in profile accepts a range. No input here can specify command bytes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Addition<'a> {
    profile: &'a str,
    name: &'a str,
    vid: &'a str,
    pid: &'a str,
    product: &'a str,
    page: &'a str,
    usage: &'a str,
    mi: u8,
    input_len: u16,
    output_len: u16,
    feature_len: u16,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Query {
    name: String,
    product: String,
    page: u16,
    usage: u16,
    mi: u8,
    lengths: (u16, u16, u16),
    family: DeviceFamily,
    proto: ProtoKind,
}

// A VID alone cannot authorize a protocol. New profiles are built-in unless
// explicitly reviewed for signed updates, including on a previously used VID.
fn signed_profile(id: &str) -> bool {
    PROFILES.iter().any(|p| p.0 == id && p.2)
}

// Never displace a wildcard or a model that needs a separate XInput gate.
fn allows_addition(vid: u16, pid: u16) -> bool {
    match vid {
        0x20bc | 0x20dd => !matches!(pid, 0x511c | 0x5191),
        0x046a => !matches!(pid, 0x01e0 | 0x01de | 0x01e4 | 0x01e2),
        0x0ecb => pid != 0x20d9,
        0x372e => pid != 0x1026,
        0x362d => pid != 0xd101,
        0x3329 | 0x1e71 | 0x0db0 | 0x38c4 | 0x395a | 0x2e3c | 0x38b1 | 0x1956 | 0x413c | 0x0461
        | 0xb6a4 | 0x12d1 | 0x1a81 | 0x17ef => true,
        0x0b0e | 0x363c | 0x3710 | 0x3973 | 0x3434 | 0x1915 | 0x374a => true,
        _ => false,
    }
}

impl Addition<'_> {
    pub(super) fn validate(self) -> Result<((u16, u16), Query), String> {
        let p = profile(self.profile)?;
        let vid = hex(self.vid)?;
        let pid = hex(self.pid)?;
        let page = hex(self.page)?;
        let usage = hex(self.usage)?;
        if matches!(p.proto, ProtoKind::BatteryHub(_))
            || !signed_profile(self.profile)
            || vid != p.vid
            || !allows_addition(vid, pid)
            || !valid_model(self.name, pid)
            || self.product.trim() != self.product
            || !valid_model(self.product, pid)
            || matches!(page, 0 | 0xffff)
            || matches!(usage, 0 | 0xffff)
            || !matches_usage(&p, page, usage)
            || p.mi.is_some_and(|mi| mi != self.mi)
            || [self.input_len, self.output_len, self.feature_len]
                .into_iter()
                .any(|n| n > 4096)
            || !entries(vid, pid).is_empty()
            || TABLE.iter().any(|e| {
                e.vid == vid && (e.pid == pid || (e.pid == 0 && matches_usage(e, page, usage)))
            })
        {
            return Err("查询协议与接口不符，或该型号已被占用".into());
        }
        let i = HidInterface {
            vendor_id: vid,
            product_id: pid,
            usage_page: page,
            usage,
            input_len: self.input_len,
            output_len: self.output_len,
            feature_len: self.feature_len,
            path: String::new(),
            serial: String::new(),
            product: self.product.into(),
        };
        if !capacities_match(p.proto, &i) {
            return Err("查询协议不支持所填报告长度或产品名称".into());
        }
        Ok((
            (vid, pid),
            Query {
                name: self.name.into(),
                product: i.product,
                page,
                usage,
                mi: self.mi,
                lengths: (i.input_len, i.output_len, i.feature_len),
                family: p.family,
                proto: p.proto,
            },
        ))
    }
}

impl Query {
    // Called only through a map indexed by the exact (VID, PID).
    pub(super) fn lookup(&self, i: &HidInterface) -> Option<ProtoEntry<'_>> {
        if (i.usage_page, i.usage) != (self.page, self.usage)
            || (i.input_len, i.output_len, i.feature_len) != self.lengths
            || i.product.trim() != self.product
            || !path_has_mi(&i.path, self.mi)
            || !capacities_match(self.proto, i)
        {
            return None;
        }
        Some(ProtoEntry {
            name: &self.name,
            vid: i.vendor_id,
            pid: i.product_id,
            usage_page: self.page,
            usage: self.usage,
            mi: Some(self.mi),
            family: self.family,
            proto: self.proto,
        })
    }
}

pub(crate) fn query_table() -> Result<String, String> {
    use std::fmt::Write;
    let mut out=String::from("# 固定电量查询模板\n\n由 `x-battery.exe query-table` 生成。列出已登记的精确 VID/PID，不代表逐台实测。仅内置的分组不能通过签名包新增型号。可追加的分组仍须满足接口、产品名称、报告长度和冲突检查。\n\n| 协议配置 | VID | Page | Usage | MI | 设备 | 独立包 | 登记数 |\n| --- | --- | --- | --- | --- | --- | --- | ---: |\n");
    let groups = groups()?;
    for group in &groups {
        let p = profile(group.profile)?;
        let page = match p.usage_page {
            0 if matches!(p.proto, ProtoKind::BeitongKp40 { .. }) => "00FF / FF00".into(),
            0 => "任意".into(),
            0xffff => "厂商页".into(),
            v => format!("{v:04X}"),
        };
        let usage = if p.usage == 0 {
            "任意".into()
        } else {
            format!("{:04X}", p.usage)
        };
        let mi = p.mi.map_or_else(|| "任意".into(), |v| format!("{v:02X}"));
        let label = if signed_profile(group.profile)
            && allows_addition(p.vid, 0x8000)
            && !TABLE
                .iter()
                .any(|e| e.vid == p.vid && e.pid == 0 && matches_usage(e, p.usage_page, p.usage))
        {
            "可追加"
        } else {
            "仅内置"
        };
        writeln!(
            out,
            "| {} | {:04X} | {page} | {usage} | {mi} | {:?} | {label} | {} |",
            group.profile,
            p.vid,
            p.family,
            group.models.len()
        )
        .unwrap();
    }
    out.push_str("\n## 已登记型号\n\n| VID:PID | 型号 | 协议配置 |\n| --- | --- | --- |\n");
    for group in groups {
        let p = profile(group.profile)?;
        for model in group.models {
            writeln!(
                out,
                "| {:04X}:{} | {} | {} |",
                p.vid, model.pid, model.name, group.profile
            )
            .unwrap();
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::readonly_table::tests::iface;
    use serde_json::{json, Value};

    const SAMPLE: &str = include_str!("../../../../protocols/example-query.json");

    // Representative interface descriptors, including the product/path checks
    // used by shared receivers. These are synthetic and never touch hardware.
    fn sample(e: &ProtoEntry<'_>) -> HidInterface {
        use ProtoKind::*;
        let lengths = match e.proto {
            CompX17Output | UluReload => (17, 17, 0),
            GwolvesOld { .. }
            | DareuHsFeature { .. }
            | AkkoYzw
            | AlienwareKb
            | AmInfinity8k
            | LunafuryXvi
            | IlovbeeRongyuanF7 => (0, 0, 65),
            NinjutsoLegacy { compact } => (0, 0, if compact { 74 } else { 704 }),
            Em905Split => (0, 0, 17),
            LenovoM6x | AtkHfdKeyboard | XiaomiMouseM001 | KeychronNapePro | PmoRdrKeyboard
            | DarmosharkM3Telink | AulaV5Pro | MicLinkAiMouse | Nut108SignalRgb => (33, 33, 33),
            EposH3Pro { .. } => (64, 107, 0),
            LenovoM6xPro { is_8k: false } => (0, 0, 33),
            CherryMw5500 => (65, 65, 9),
            HpEngineer1 | RaigorB5 => (8, 8, 0),
            AlienwareAw610m
            | RkMg6Mouse
            | AsusRogKb { .. }
            | SavageSg
            | LangtuAa55
            | SonyInzoneMouse { .. }
            | DarkrimShadow
            | DailingG4
            | Ajazz997c
            | MchoseK99Usb => (65, 65, 0),
            Hs6219 => (32, 16, 0),
            Bytech916Feature { .. } => (0, 0, 520),
            LangtuM8Led { .. } => (0, 0, 41),
            Ikbc1a81 => (0, 0, 8),
            BloodyR72Direct | AtkHoltekF0 => (64, 0, 9),
            BytechUni21 => (21, 21, 0),
            MchoseFeat520 { .. } | LenovoLegion520 { .. } => (8, 0, 520),
            AtkPhantom8k | RoseFirstAngel | XiberiaK03s => (64, 64, 0),
            _ => (64, 64, 64),
        };
        let page = match e.proto {
            LunafuryXvi => 0xffa0,
            VgnZhou55 if e.vid == 0x2b0d => 0xff22,
            _ if matches!(e.usage_page, 0 | 0xffff) => 0xff00,
            _ => e.usage_page,
        };
        let usage = match e.proto {
            LenovoM6x => 0,
            EightBitDoDinput => 5,
            _ => e.usage.max(1),
        };
        let mut i = iface(e.vid, e.pid, page, usage, e.mi.unwrap_or(2), lengths);
        i.product = match e.proto {
            NinjutsoLegacy { compact: true } => "Ninjutso Sora V2 8K",
            NinjutsoLegacy { compact: false } => "Ninjutso Sora V2",
            Em905Split => "2.4G Wireless Receiver",
            DarmosharkM3Telink => "RF Dongle",
            VgnV4Direct if (e.vid, e.pid) == (0x258a, 0x02d7) => "LB Hi87 Pro",
            AulaV5Pro => "AULA-V5Pro",
            MicLinkAiMouse => "AIMouse",
            Nut108SignalRgb => "NUT108 2.4G Wireless",
            UluReload => "Reload",
            _ => e.name,
        }
        .into();
        if matches!(e.proto, MchoseFeat520 { is_g87: true }) {
            i.path = i.path.replace("col01", "col06");
        }
        i
    }

    #[test]
    fn only_reviewed_profiles_accept_new_exact_ids() {
        let mut ids = std::collections::HashSet::new();
        let mut accepted = 0;
        for &(id, p, signed) in PROFILES {
            assert!(ids.insert(id), "duplicate profile {id}");
            if matches!(p.proto, ProtoKind::BatteryHub(_)) {
                assert!(!signed);
                continue;
            }
            let mut i = sample(&ProtoEntry { pid: 0x8000, ..p });
            i.product = "Example receiver".into();
            if let ProtoKind::NinjutsoLegacy { compact } = p.proto {
                i.product = if compact {
                    "Ninjutso Sora V2 8K"
                } else {
                    "Ninjutso Sora V2"
                }
                .into();
            }
            let mut manifest: Value = serde_json::from_str(SAMPLE).unwrap();
            manifest["queries"][0] = json!({
                "profile":id, "vid":format!("{:04X}", p.vid), "pid":"8000",
                "name":"Example", "product":i.product, "mi":p.mi.unwrap_or(2),
                "page":format!("{:04X}", i.usage_page), "usage":format!("{:04X}", i.usage),
                "input_len":i.input_len, "output_len":i.output_len, "feature_len":i.feature_len
            });
            let parsed = Rules::load(&manifest.to_string(), 2);
            assert_eq!(parsed.is_ok(), signed, "{id}");
            if let Ok(rules) = parsed {
                accepted += 1;
                assert_eq!(rules.lookup(&i).unwrap().proto, p.proto, "{id}");
                i.product.clear();
                assert!(rules.lookup(&i).is_none(), "{id}");
            }
        }
        assert!(accepted >= 48);
    }

    #[test]
    fn migrated_ids_select_the_expected_query_before_any_wildcard() {
        let all = compile().unwrap();
        assert!(all.len() >= 658);
        let mut missing = Vec::new();
        for e in all {
            assert!(!TABLE.iter().any(|s| (s.vid, s.pid) == (e.vid, e.pid)));
            assert_eq!(entries(e.vid, e.pid).len(), 1);
            let mut i = sample(&e);
            let Some(hit) = match_entry(&i) else {
                missing.push(format!("{:04X}:{:04X} {}", e.vid, e.pid, e.name));
                continue;
            };
            assert_eq!(
                (hit.name, hit.proto, hit.family),
                (e.name, e.proto, e.family)
            );
            i.input_len = 0;
            i.output_len = 0;
            i.feature_len = 0;
            assert!(match_entry(&i).is_none(), "{}", e.name);
        }
        assert!(missing.is_empty(), "missing {missing:?}");
    }

    #[test]
    fn exact_collection_is_required_and_profile_cannot_grant_settings() {
        let rules = Rules::load(SAMPLE, 2).unwrap();
        let mut i = iface(0x363c, 0x8000, 0xffa0, 2, 2, (64, 64, 0));
        i.product = "Example Mouse".into();
        let e = rules.lookup(&i).unwrap();
        assert_eq!(e.proto, profile("ajazz-hechi-363c").unwrap().proto);
        let t = target(&i, &e);
        let api = HidApi::load().unwrap();
        assert!(ReadonlyTable.set_dpi(&api, &t, 800).is_err());
        assert!(ReadonlyTable.set_polling_rate(&api, &t, 1000).is_err());
        for change in [
            |v: &mut HidInterface| v.vendor_id += 1,
            |v: &mut HidInterface| v.product_id += 1,
            |v: &mut HidInterface| v.usage_page += 1,
            |v: &mut HidInterface| v.usage += 1,
            |v: &mut HidInterface| v.path.clear(),
            |v: &mut HidInterface| v.input_len -= 1,
            |v: &mut HidInterface| v.output_len = 256,
            |v: &mut HidInterface| v.feature_len = 1,
            |v: &mut HidInterface| v.product.clear(),
        ] {
            let mut wrong = i.clone();
            change(&mut wrong);
            assert!(rules.lookup(&wrong).is_none());
        }
    }

    #[test]
    fn rejects_commands_missing_evidence_conflicts_and_non_cumulative_updates() {
        let manifest: Value = serde_json::from_str(SAMPLE).unwrap();
        let old = Rules::load(SAMPLE, 2).unwrap();
        for (field, value) in [
            ("profile", json!("unknown")),
            ("vid", json!("373B")),
            ("pid", json!("EA00")),
            ("pid", json!("0000")),
            ("product", json!("")),
            ("usage", json!("0000")),
            ("page", json!("FFFF")),
            ("input_len", json!(63)),
            ("feature_len", json!(4097)),
            ("output_len", json!(17)),
            ("mi", Value::Null),
            ("command", json!([1, 2, 3])),
            ("dpi", json!(400)),
            ("write", json!(true)),
            ("mode", json!(2)),
        ] {
            let mut bad = manifest.clone();
            bad["queries"][0][field] = value;
            assert!(Rules::load(&bad.to_string(), 2).is_err(), "{field}");
        }
        let mut duplicate = manifest.clone();
        duplicate["queries"]
            .as_array_mut()
            .unwrap()
            .push(manifest["queries"][0].clone());
        assert!(Rules::load(&duplicate.to_string(), 2).is_err());
        let changed = Rules::load(&SAMPLE.replace("Example Mouse", "Other Mouse"), 2).unwrap();
        assert!(!changed.extends(&old));
        assert!(!allows_addition(0x20bc, 0x5191));
        assert!(!allows_addition(0x046a, 0x01e0));
        assert!(!allows_addition(0x372e, 0x1026));
        assert!(!allows_addition(0x373b, 0x8000));
        let mut blocked = manifest;
        let q = &mut blocked["queries"][0];
        q["profile"] = json!("nordic-ff0a-1915");
        q["vid"] = json!("1915");
        q["page"] = json!("FF0A");
        q["usage"] = json!("0001");
        assert!(Rules::load(&blocked.to_string(), 2).is_err());
    }
}
