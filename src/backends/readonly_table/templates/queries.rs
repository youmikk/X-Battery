//! Fixed battery queries. The data can only select an audited Rust implementation.
use super::*;

const SOURCE: &str = include_str!("../../../../protocols/query-models.json");

// Preserve the legacy interface masks for built-ins only. Signed additions must
// narrow these to one concrete collection and pass capacities_match as well.
#[rustfmt::skip]
fn profile(id: &str) -> Result<ProtoEntry<'static>, String> {
    use DeviceFamily::*;
    use ProtoKind::*;
    let (vid, usage_page, usage, mi, family, proto) = match id {
        "ajazz-hechi-363c" => (0x363c, 0xffa0, 0x0002, None, Mouse, AjazzHechi363c),
        "ajazz-hechi-373b" => (0x373b, 0xffa0, 0x0002, None, Mouse, AjazzHechi363c),
        "chaos-usb-1915" => (0x1915, 0xff00, 0x0001, None, Mouse, ChaosM2 { wired: true }),
        "chaos-wireless-1915" => (0x1915, 0xff0a, 0x0001, None, Mouse, ChaosM2 { wired: false }),
        "cherry-0-046a" => (0x046a, 0xff1c, 0x0092, None, Keyboard, CherryFf1cKb { variant: 0 }),
        "cherry-1-046a" => (0x046a, 0xff1c, 0x0092, None, Keyboard, CherryFf1cKb { variant: 1 }),
        "cherry-2-046a" => (0x046a, 0xff1c, 0x0092, None, Keyboard, CherryFf1cKb { variant: 2 }),
        "cherry-3-046a-mi0" => (0x046a, 0xff1c, 0x0092, Some(0), Keyboard, CherryFf1cKb { variant: 3 }),
        "cherry-3-046a-mi1" => (0x046a, 0xff1c, 0x0092, Some(1), Keyboard, CherryFf1cKb { variant: 3 }),
        "compx17-3537" => (0x3537, 0xff02, 0x0002, None, Mouse, CompX17Output),
        "compx17-35bb" => (0x35bb, 0xff02, 0x0002, None, Mouse, CompX17Output),
        "compx17-3710" => (0x3710, 0xff02, 0x0002, None, Mouse, CompX17Output),
        "compx17-391d" => (0x391d, 0xff02, 0x0002, None, Mouse, CompX17Output),
        "eweadn-beiyin-372e" => (0x372e, 0xff00, 0x0001, None, Mouse, EweadnBeiyinFeature),
        "eweadn-beiyin-374a" => (0x374a, 0xffff, 0x0001, None, Mouse, EweadnBeiyinFeature),
        "gwolves-usb-33e4" => (0x33e4, 0xffff, 0x0000, None, Mouse, GwolvesOld { cable: true }),
        "gwolves-wireless-33e4" => (0x33e4, 0xffff, 0x0000, None, Mouse, GwolvesOld { cable: false }),
        "jabra-04-u1-0b0e" => (0x0b0e, 0xff00, 0x0001, None, Headset, JabraGnp { addr: 0x04 }),
        "jabra-04-u5-0b0e" => (0x0b0e, 0xff00, 0x0005, None, Headset, JabraGnp { addr: 0x04 }),
        "jabra-08-u1-0b0e" => (0x0b0e, 0xff00, 0x0001, None, Headset, JabraGnp { addr: 0x08 }),
        "jabra-08-u5-0b0e" => (0x0b0e, 0xff00, 0x0005, None, Headset, JabraGnp { addr: 0x08 }),
        "jbl-v3-0ecb" => (0x0ecb, 0xff12, 0x0000, None, Headset, JblHidV3),
        "kp40-dual-20bc" => (0x20bc, 0x0000, 0x0003, None, Gamepad, BeitongKp40 { mode: 2 }),
        "kp40-dual-20dd" => (0x20dd, 0x0000, 0x0003, None, Gamepad, BeitongKp40 { mode: 2 }),
        "kp40-plain-20bc" => (0x20bc, 0x0000, 0x0003, None, Gamepad, BeitongKp40 { mode: 0 }),
        "kp40-plain-20dd" => (0x20dd, 0x0000, 0x0003, None, Gamepad, BeitongKp40 { mode: 0 }),
        "kp40-scrambled-20bc" => (0x20bc, 0x0000, 0x0003, None, Gamepad, BeitongKp40 { mode: 1 }),
        "kp40-scrambled-20dd" => (0x20dd, 0x0000, 0x0003, None, Gamepad, BeitongKp40 { mode: 1 }),
        "ninjutso-compact-1915" => (0x1915, 0xffa0, 0x0001, None, Mouse, NinjutsoLegacy { compact: true }),
        "ninjutso-standard-1915" => (0x1915, 0xffa0, 0x0001, None, Mouse, NinjutsoLegacy { compact: false }),
        "nordic-ff0a-1915" => (0x1915, 0xff0a, 0x0001, None, Mouse, NordicMouse { wireless: true }),
        "nordic-ff0a-3434" => (0x3434, 0xff0a, 0x0001, None, Mouse, NordicMouse { wireless: true }),
        "nordic-ffc1-3434" => (0x3434, 0xffc1, 0x0001, None, Mouse, NordicMouse { wireless: true }),
        "rawm-usb-1915" => (0x1915, 0xff00, 0x0001, None, Mouse, RawmJson { wired: true }),
        "rawm-wireless-1915" => (0x1915, 0xff00, 0x0001, None, Mouse, RawmJson { wired: false }),
        "rongyuan-f7-keyboard-3151-mi2" => (0x3151, 0xffff, 0x0002, Some(2), Keyboard, RongYuanF7),
        "rongyuan-f7-keyboard-391d-mi2" => (0x391d, 0xffff, 0x0002, Some(2), Keyboard, RongYuanF7),
        "rongyuan-f7-mouse-3151" => (0x3151, 0xffff, 0x0002, None, Mouse, RongYuanF7),
        "rongyuan-f7-mouse-374a-mi2" => (0x374a, 0xffff, 0x0002, Some(2), Mouse, RongYuanF7),
        "sinowealth65-258a" => (0x258a, 0xffa0, 0x0000, None, Mouse, Sinowealth65B),
        "sinowealth65-33e4" => (0x33e4, 0xffff, 0x0000, None, Mouse, Sinowealth65B),
        "sinowealth65-3973" => (0x3973, 0xffa0, 0x0002, None, Mouse, Sinowealth65B),
        "skn-8k-362d" => (0x362d, 0xffc1, 0x0001, None, Mouse, SknUltraLink8k),
        "skn-8k-391d" => (0x391d, 0xffc1, 0x0001, None, Mouse, SknUltraLink8k),
        "skn-8k-391d-mi1" => (0x391d, 0xffc1, 0x0001, Some(1), Mouse, SknUltraLink8k),
        "skn-8k-391d-mi2" => (0x391d, 0xffc1, 0x0001, Some(2), Mouse, SknUltraLink8k),
        _ => return Err("未知的电量查询协议".into()),
    };
    Ok(ProtoEntry { name:"", vid, pid:0, usage_page, usage, mi, family, proto })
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

// Shared vendors with unreviewed dedicated backends stay built-in only.
// Never displace a wildcard or a model that needs a separate XInput gate.
fn allows_addition(vid: u16, pid: u16) -> bool {
    match vid {
        0x20bc | 0x20dd => !matches!(pid, 0x511c | 0x5191),
        0x046a => !matches!(pid, 0x01e0 | 0x01de | 0x01e4 | 0x01e2),
        0x0ecb => pid != 0x20d9,
        0x372e => pid != 0x1026,
        0x362d => pid != 0xd101,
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
        if vid != p.vid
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

#[cfg(any(test, feature = "adaptation"))]
pub(crate) fn query_table() -> Result<String, String> {
    use std::fmt::Write;
    let mut out=String::from("# 固定电量查询模板\n\n由 `x-battery-adapt.exe query-table` 生成。列出已登记的精确 VID/PID，不代表逐台实测。仅内置的分组不能通过签名包新增型号。可追加的分组仍须满足接口、产品名称、报告长度和冲突检查。\n\n| 协议配置 | VID | Page | Usage | MI | 设备 | 独立包 | 登记数 |\n| --- | --- | --- | --- | --- | --- | --- | ---: |\n");
    let groups = groups()?;
    for group in &groups {
        let p = profile(group.profile)?;
        let page = match p.usage_page {
            0 => "00FF / FF00".into(),
            0xffff => "厂商页".into(),
            v => format!("{v:04X}"),
        };
        let usage = if p.usage == 0 {
            "任意".into()
        } else {
            format!("{:04X}", p.usage)
        };
        let mi = p.mi.map_or_else(|| "任意".into(), |v| format!("{v:02X}"));
        let label = if allows_addition(p.vid, 0x8000)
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

    #[test]
    fn migrated_ids_select_the_expected_query_before_any_wildcard() {
        let all = compile().unwrap();
        assert!(all.len() >= 329);
        for e in all {
            assert!(!TABLE.iter().any(|s| (s.vid, s.pid) == (e.vid, e.pid)));
            assert_eq!(entries(e.vid, e.pid).len(), 1);
            let (input, output, feature) = match e.proto {
                ProtoKind::CompX17Output => (17, 17, 0),
                ProtoKind::GwolvesOld { .. } => (0, 0, 65),
                ProtoKind::NinjutsoLegacy { compact } => (0, 0, if compact { 74 } else { 704 }),
                _ => (64, 64, 64),
            };
            let page = match e.usage_page {
                0 | 0xffff => 0xff00,
                n => n,
            };
            let mut i = iface(
                e.vid,
                e.pid,
                page,
                e.usage.max(1),
                e.mi.unwrap_or(2),
                (input, output, feature),
            );
            i.product = match e.proto {
                ProtoKind::NinjutsoLegacy { compact: true } => "Ninjutso Sora V2 8K",
                ProtoKind::NinjutsoLegacy { compact: false } => "Ninjutso Sora V2",
                _ => e.name,
            }
            .into();
            let hit = match_entry(&i).unwrap_or_else(|| panic!("missing {}", e.name));
            assert_eq!(
                (hit.name, hit.proto, hit.family),
                (e.name, e.proto, e.family)
            );
            i.input_len = 0;
            i.output_len = 0;
            i.feature_len = 0;
            assert!(match_entry(&i).is_none(), "{}", e.name);
        }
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
