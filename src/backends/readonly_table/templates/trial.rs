use super::*;

pub(crate) fn table() -> Result<String, String> {
    use std::fmt::Write;
    let pack = parse(SOURCE)?;
    let mut out = format!("# 被动电量模板 · 修订 {}\n\n由 `x-battery.exe template-table` 生成。仅表示已登记，不代表逐型号实测。MI 为任意时仍须匹配其余条件。\n\n| 型号 | VID:PID | Usage Page | Usage | MI | 协议 | Input 字节 |\n| --- | --- | --- | --- | --- | --- | --- |\n",pack.revision);
    for row in pack.devices {
        let p = row.protocol.profile();
        let protocol = match row.protocol {
            Protocol::Vt9 => "vt9",
            Protocol::V700 => "v700",
            Protocol::Gm5se => "gm5se",
            Protocol::K330w => "k330w",
        };
        let mi =
            p.mi.map_or_else(|| "任意".to_string(), |n| format!("{n:02X}"));
        let (min, max) = p.lengths.into_inner();
        let length = if min == max {
            min.to_string()
        } else {
            format!("{min}–{max}")
        };
        writeln!(
            out,
            "| {} | {:04X}:{} | {:04X} | {} | {mi} | {protocol} | {length} |",
            row.name,
            p.vid,
            row.pid,
            p.page,
            row.usages.join(" / ")
        )
        .unwrap();
    }
    Ok(out)
}

type Trial = Rule;

impl Rule {
    pub(super) fn parse_trial(source: &str) -> Result<Self, String> {
        if source.len() > TRIAL_LIMIT {
            return Err("试配文件过长".into());
        }
        let mut pack = parse(source)?;
        if pack.queries.is_some() || pack.devices.len() != 1 {
            return Err("试配只允许单个型号".into());
        }
        Rule::from_model(pack.devices.pop().ok_or("无试配型号")?)
    }

    fn new(source: &str) -> Result<Self, String> {
        let rule = Self::parse_trial(source)?;
        if reserved(rule.key().0, rule.pid) {
            return Err("VID/PID 已有内置适配，禁止覆盖".into());
        }
        Ok(rule)
    }

    fn select<'a>(&self, all: &'a [HidInterface]) -> Result<&'a HidInterface, String> {
        let mut matches = all.iter().filter(|i| self.matches(i));
        let one = matches.next().ok_or_else(|| {
            let has_id = all.iter().any(|i| (i.vendor_id, i.product_id) == self.key());
            if has_id {
                crate::ui::feedback::text("已找到设备，但 HID 接口与模板不符", "Device found; its HID interface does not match the template")
            } else {
                crate::ui::feedback::text("未检测到对应设备，请确认型号及连接方式", "Device not detected; check the model and connection mode")
            }
        })?;
        if matches.next().is_some() {
            return Err("存在多个匹配接口，请仅保留目标设备".into());
        }
        Ok(one)
    }

    fn replay(&self, raw: &str) -> Result<Parsed, String> {
        let bytes = raw
            .split_ascii_whitespace()
            .map(|s| {
                if s.len() != 2 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("帧格式错误");
                }
                u8::from_str_radix(s, 16).map_err(|_| "帧格式错误")
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.decode(&bytes).ok_or_else(|| "未匹配有效电量帧".into())
    }
}

pub(crate) fn replay_sample(template: &str, frame: &str) -> Result<serde_json::Value, String> {
    let trial = Trial::new(template)?;
    match trial.replay(frame)? {
        Parsed::Battery(b) => Ok(serde_json::json!({"percent":b.percent,"charging":b.charging})),
        Parsed::Offline => Ok(serde_json::json!({"offline":true})),
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum TrialMode {
    Check,
    Replay(String),
    Listen,
}

/// Keep the validated rule in memory between preview and consent.
pub(crate) struct TrialFile(Rule);

pub(crate) struct TrialFailure {
    pub(crate) message: String,
    pub(crate) report: String,
}

impl TrialFile {
    fn extract(source: &str, id: &str) -> Result<String, String> {
        let (vid, pid) = id.split_once(':').ok_or("请指定 VID:PID")?;
        let (vid, pid) = (hex(vid)?, hex(pid)?);
        let pack = parse(source)?;
        let row = pack.devices.into_iter().find(|row| {
            row.vid.is_some_and(|v| hex(v) == Ok(vid)) && hex(row.pid) == Ok(pid)
        }).ok_or("未找到该型号的被动更新记录")?;
        let single = serde_json::json!({"schema":2,"revision":1,"devices":[row]});
        let text = serde_json::to_string_pretty(&single).map_err(|e| e.to_string())?;
        Trial::new(&text)?;
        Ok(text)
    }

    pub(crate) fn export(id: &str, path: &str) -> Result<String, String> {
        use std::io::Write;
        let text = Self::extract(crate::device_pack::MERGED, id)?;
        let mut file = std::fs::File::create_new(path).map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
        Ok(format!("已导出 {id} 单接口被动试配模板，未访问设备或安装设备包"))
    }

    pub(crate) fn load(path: &std::path::Path) -> Result<Self, String> {
        use std::io::Read;
        let mut data = String::new();
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            return Err("请选择普通 JSON 文件".into());
        }
        file.take(TRIAL_LIMIT as u64 + 1)
            .read_to_string(&mut data)
            .map_err(|e| e.to_string())?;
        Trial::new(&data).map(Self)
    }

    pub(crate) fn target(&self) -> String {
        let trial = &self.0;
        let profile = trial.protocol.profile();
        let mi = profile
            .mi
            .map_or_else(String::new, |m| format!(" MI_{m:02X}"));
        format!(
            "{:04X}:{:04X}  {:04X}:{:04X}{mi}  Input {} · {} ms",
            profile.vid, trial.pid, profile.page, trial.usage, trial.len, trial.listen_budget().as_millis()
        )
    }

    fn listen(&self) -> Result<Parsed, String> {
        let all = crate::diagnostics::device::inventory()?;
        self.listen_from(&all)
    }

    fn listen_from(&self, all: &[HidInterface]) -> Result<Parsed, String> {
        let i = self.0.select(all)?;
        let lock = channel::lock(&channel::collection_group(i));
        let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
        self.0.listen_on(i).map_err(|_| crate::ui::feedback::text(
            "接口已匹配，但未读到有效电量帧",
            "Interface matched, but no valid battery report was read",
        ).into())
    }

    fn report(&self, interfaces: &[HidInterface], result: &str) -> String {
        use std::fmt::Write;
        let profile = self.0.protocol.profile();
        let mut out = format!("X-Battery {}\nExpected: {}\nResult: {result}\n", crate::gui::APP_VERSION, self.target());
        let mut rows = BTreeMap::new();
        for i in interfaces.iter().filter(|i| (i.vendor_id, i.product_id) == self.0.key()) {
            let correct_mi = profile.mi.map(|mi| path_has_mi(&i.path, mi));
            let key = (i.usage_page, i.usage, i.input_len, i.output_len, i.feature_len, correct_mi);
            *rows.entry(key).or_insert(0usize) += 1;
        }
        let _ = writeln!(out, "Same VID/PID collections: {}", rows.values().sum::<usize>());
        for ((page, usage, input, output, feature, mi), count) in rows.iter().take(32) {
            let mi = match mi { Some(true) => "; MI matches", Some(false) => "; MI does not match", None => "" };
            let _ = writeln!(out, "{page:04X}:{usage:04X} Input/Output/Feature {input}/{output}/{feature}{mi} × {count}");
        }
        if rows.len() > 32 { let _ = writeln!(out, "… {} additional interface profiles", rows.len() - 32); }
        out
    }

    pub(crate) fn listen_once(self) -> Result<VerifiedTrial, TrialFailure> {
        use crate::ui::feedback::text;
        let fail = |message: String, interfaces: &[HidInterface]| TrialFailure {
            report: self.report(interfaces, &message), message,
        };
        let all = crate::diagnostics::device::inventory().map_err(|_| fail(
            text("无法读取 HID 接口列表", "Could not enumerate HID interfaces").into(), &[],
        ))?;
        let result = self.listen_from(&all)
            .and_then(|reading| VerifiedTrial::from_reading(self.0.clone(), reading));
        result.map_err(|message| fail(message, &all))
    }
}

pub(crate) fn run(path: &str, mode: TrialMode) -> Result<String, String> {
    let trial = TrialFile::load(path.as_ref())?;
    let parsed = match mode {
        TrialMode::Check => return Ok(format!("模板有效 {}，未访问设备", trial.target())),
        TrialMode::Replay(raw) => trial.0.replay(&raw)?,
        TrialMode::Listen => trial.listen()?,
    };
    let Parsed::Battery(b) = parsed else {
        return Err(UNAVAILABLE.into());
    };
    Ok(serde_json::json!({"percent":b.percent,"charging":b.charging}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::readonly_table::tests::iface;
    const SAMPLE: &str = include_str!("../../../../protocols/example-trial.json");
    const GM5: &str = include_str!("../../../../protocols/example-gm5-trial.json");
    const MULTI: &str = r#"{"schema":2,"revision":2,"devices":[
        {"vid":"24AE","name":"Example only","pid":"F001","protocol":"vt9","usages":["0002"],"input_len":7},
        {"vid":"248A","name":"Mouse","pid":"F001","protocol":"gm5se","usages":["0001"],"input_len":9},
        {"vid":"2F68","name":"Keyboard","pid":"F001","protocol":"k330w","usages":["0002"],"input_len":65}
    ]}"#;

    #[test]
    fn failed_trial_report_lists_only_matching_ids_without_private_fields() {
        let trial = TrialFile(Trial::new(GM5).unwrap());
        let mut wrong = iface(0x248a, 0xf001, 0xff05, 1, 1, (8, 3, 2));
        wrong.serial = "private-serial".into();
        wrong.product = "private-product".into();
        let unrelated = iface(0x248a, 0xf002, 0xff04, 1, 2, (9, 0, 0));
        let report = trial.report(&[wrong.clone(), wrong.clone(), unrelated], "Mismatch");
        assert!(report.contains("Expected: 248A:F001  FF05:0001 MI_02  Input 9"));
        assert!(report.contains("Same VID/PID collections: 2"));
        assert!(report.contains("FF05:0001 Input/Output/Feature 8/3/2; MI does not match × 2"));
        for private in [wrong.path.as_str(), "private-serial", "private-product", "FF04"] {
            assert!(!report.contains(private));
        }
        assert!(trial.report(&[], "Missing").contains("Same VID/PID collections: 0"));
    }

    #[test]
    fn combo_receiver_trial_replays_the_owners_frame_and_skips_other_collections() {
        let text = TrialFile::extract(crate::device_pack::MERGED, "24ae:1235").unwrap();
        let trial = Trial::new(&text).unwrap();
        let mouse = iface(RAPOO, 0x1235, 0xff00, 2, 1, (7, 7, 0));
        let sibling = iface(RAPOO, 0x1235, 0xff00, 2, 1, (10, 10, 0));
        let keyboard = iface(RAPOO, 0x1235, 1, 6, 1, (7, 0, 0));
        let collections = [sibling, keyboard, mouse.clone()];
        assert_eq!(trial.select(&collections).unwrap().input_len, 7);
        assert!(trial.select(&[mouse.clone(), mouse]).is_err());
        // ferloom/Wireless-Device-Battery-Monitor #1048, 24AE:1235 at 9%.
        assert_eq!(trial.replay("BB B0 71 60 09 01 09").unwrap(), exact_battery(9, None, None));
        assert_eq!(trial.listen_budget(), Duration::from_millis(3500));
        assert_eq!(Trial::new(GM5).unwrap().listen_budget(), Duration::from_millis(500));
        for id in ["24AE:123", "24AE:1235:12", "1235", "24AE:1200", "363C:ED00", "0000:1235"] {
            assert!(TrialFile::extract(crate::device_pack::MERGED, id).is_err());
        }
        let one = TrialFile::extract(MULTI, "248A:F001").unwrap();
        assert_eq!(Trial::new(&one).unwrap().protocol, Protocol::Gm5se);
    }

    #[test]
    fn mixed_pack_extends_legacy_and_separates_same_pid_across_vendors() {
        let old = Rules::load(SAMPLE, 1).unwrap();
        let mixed = Rules::load(MULTI, 2).unwrap();
        assert!(mixed.extends(&old));
        assert!(!old.extends(&mixed));
        assert!(Trial::new(MULTI).is_err());
        let api = HidApi::load().unwrap();
        for (vid, page, usage, len, name) in [
            (0x24ae, 0xff00, 2, 7, "Example only"),
            (0x248a, 0xff05, 1, 9, "Mouse"),
            (0x2f68, 0xffc2, 2, 65, "Keyboard"),
        ] {
            let i = iface(vid, 0xf001, page, usage, 2, (len, 0, 0));
            let e = mixed.lookup(&i).unwrap();
            let t = target(&i, &e);
            assert_eq!(t.name, name);
            assert!(ReadonlyTable.set_dpi(&api, &t, 800).is_err());
            assert!(ReadonlyTable.set_polling_rate(&api, &t, 1000).is_err());
            let mut wrong = i.clone();
            wrong.input_len += 1;
            assert!(mixed.lookup(&wrong).is_none());
            wrong = i.clone();
            wrong.usage_page += 1;
            assert!(mixed.lookup(&wrong).is_none());
        }
        assert!(Rules::load(
            &MULTI.replace("F001\",\"protocol\":\"k330w", "8041\",\"protocol\":\"k330w"),
            2
        )
        .is_err());
    }

    #[test]
    fn fixed_profiles_reject_overrides_and_foreign_interfaces() {
        for (from, to) in [
            ("248A", "2F68"),
            ("248A", "24AE"),
            ("0001", "0002"),
            ("gm5se", "vt9"),
            ("F001", "5B4A"),
            ("F001", "5B2F"),
            ("F001", "5B2E"),
            ("F001", "FF4C"),
            (":9", ":8"),
            (":9", ":10"),
            ("\"vid\"", "\"mi\":1,\"vid\""),
            ("\"vid\"", "\"usage_page\":\"FF00\",\"vid\""),
            ("\"vid\"", "\"output\":[0],\"vid\""),
            ("\"vid\":\"248A\",", ""),
            ("\"schema\": 2", "\"schema\": 1"),
            ("\"schema\": 2", "\"schema\": 2,\"vid\":\"24AE\""),
        ] {
            assert!(Trial::new(&GM5.replace(from, to)).is_err(), "{to}");
        }
        let trial = Trial::new(GM5).unwrap();
        let rules = Rules::load(GM5, 1).unwrap();
        let i = iface(0x248a, 0xf001, 0xff05, 1, 2, (9, 0, 0));
        let mut wrong = i.clone();
        wrong.path.clear();
        let mut all = vec![wrong, iface(0x248a, 0xf001, 0xff05, 1, 1, (9, 0, 0))];
        assert!(trial.select(&all).is_err());
        assert!(all.iter().all(|i| rules.lookup(i).is_none()));
        all.push(i.clone());
        assert_eq!(trial.select(&all).unwrap().path, i.path);
        assert_eq!(rules.lookup(&i).unwrap().mi, Some(2));
        all.push(i);
        assert!(trial.select(&all).is_err());
    }

    #[test]
    fn fixed_frame_decoders_keep_offline_and_percentage_semantics() {
        let mouse = Trial::new(GM5).unwrap();
        assert_eq!(
            mouse.replay("09 43 00 00 00 00 00 00 00").unwrap(),
            exact_battery(67, None, None)
        );
        assert_eq!(
            mouse.replay("09 00 00 00 00 00 00 00 00").unwrap(),
            Parsed::Offline
        );
        for frame in [
            "09 41",
            "09 65 00 00 00 00 00 00 00",
            "08 41 00 00 00 00 00 00 00",
        ] {
            assert!(mouse.replay(frame).is_err());
        }
        let rules = Rules::load(MULTI, 2).unwrap();
        let key = rules
            .find(&iface(0x2f68, 0xf001, 0xffc2, 2, 1, (65, 0, 0)))
            .unwrap();
        let mut frame = [0u8; 65];
        frame[..10].copy_from_slice(&[0, 0x83, 7, 0xe3, 0x10, 0xc1, 1, 0, 1, 100]);
        assert_eq!(key.decode(&frame), Some(exact_battery(100, None, None)));
        assert!(key.decode(&frame[1..]).is_none());
        for (idx, value) in [(0, 1), (1, 0x82), (4, 1), (9, 0), (9, 101)] {
            let mut bad = frame;
            bad[idx] = value;
            assert!(key.decode(&bad).is_none());
        }
    }

    #[test]
    fn fixed_passive_models_keep_original_interface_and_identity() {
        for (vid, pid, page, usage, len, mi, name, proto, family) in [
            (
                0x248a,
                0x5b4a,
                0xff05,
                1,
                9,
                Some(2),
                "LEOBOG GM5 SE",
                ProtoKind::LeobogGm5Se,
                DeviceFamily::Mouse,
            ),
            (
                0x2f68,
                0x8041,
                0xffc2,
                2,
                65,
                None,
                "DURGOD K330W",
                ProtoKind::DurgodK330w,
                DeviceFamily::Keyboard,
            ),
        ] {
            for actual in [None, Some(1), Some(2), Some(3)] {
                for n in [len - 1, len, len + 1] {
                    let mut i = iface(vid, pid, page, usage, actual.unwrap_or_default(), (n, 0, 0));
                    if actual.is_none() {
                        i.path.clear();
                    }
                    let hit = match_entry(&i);
                    assert_eq!(hit.is_some(), n == len && (mi.is_none() || mi == actual));
                    if let Some(e) = hit {
                        assert_eq!((e.proto, e.family, e.mi), (proto, family, mi));
                        let t = target(&i, e);
                        assert_eq!(t.name, name);
                        assert_eq!(t.backend, BackendId::ReadonlyTable);
                        assert_eq!(t.address, 0);
                        i.product = "Specific model".into();
                        assert_eq!(target(&i, e).name, "Specific model");
                    }
                }
            }
            for wrong in [
                iface(vid, pid, page, usage + 1, 2, (len, 0, 0)),
                iface(vid, pid, page + 1, usage, 2, (len, 0, 0)),
                iface(vid, pid + 1, page, usage, 2, (len, 0, 0)),
                iface(vid + 1, pid, page, usage, 2, (len, 0, 0)),
            ] {
                assert!(match_entry(&wrong).is_none());
            }
        }
    }

    #[test]
    fn compatibility_doc_is_generated_from_the_builtin_pack() {
        assert_eq!(
            queries::query_table().unwrap(),
            include_str!("../../../../docs/query-models.md").replace("\r\n", "\n")
        );
        assert_eq!(
            table().unwrap(),
            include_str!("../../../../docs/passive.md").replace("\r\n", "\n")
        );
        let mut expected = compile(SOURCE).unwrap();
        assert_eq!(expected.len(), 12);
        expected.extend(queries::compile().unwrap());
        expected.sort_by_key(|e| (e.vid, e.pid));
        assert_eq!(builtins().len(), expected.len());
        eprintln!(
            "Built-in interface table: {} entries, {} bytes, mapped read-only",
            builtins().len(),
            std::mem::size_of_val(builtins())
        );
        for (a, b) in builtins().iter().zip(expected) {
            assert_eq!(
                (
                    a.vid,
                    a.pid,
                    a.name,
                    a.usage_page,
                    a.usage,
                    a.mi,
                    a.family,
                    a.proto
                ),
                (
                    b.vid,
                    b.pid,
                    b.name,
                    b.usage_page,
                    b.usage,
                    b.mi,
                    b.family,
                    b.proto
                )
            );
        }
    }

    #[test]
    fn matches_previous_records_and_keeps_the_separate_feature_interface() {
        for (pid, name, usages, min) in [
            (0x1221, "Rapoo VT9 PRO Dual 8K", &[0x000e][..], 7),
            (0x1200, "Rapoo VT9 Air", &[0x0002][..], 7),
            (0x1211, "Rapoo VT9 PRO", &[0x0002][..], 7),
            (0x1214, "Rapoo Wireless Mouse", &[0x0002][..], 7),
            (0x1601, "Rapoo VT9 PRO", &[0x0002][..], 7),
            (0x4405, "Rapoo VT9 PRO (USB)", &[0x0002][..], 7),
            (
                0x1924,
                "Rapoo V700DIY-98 长续航版",
                &[0x0002, 0x000e][..],
                9,
            ),
            (
                0x4824,
                "Rapoo V700DIY-98 长续航版 (USB)",
                &[0x0002, 0x000e][..],
                9,
            ),
        ] {
            for usage in [0, 2, 3, 14] {
                for len in [min - 1, min, 32, 4096, 4097] {
                    let i = iface(RAPOO, pid, 0xff00, usage, 1, (len, 0, 0));
                    let entry = match_entry(&i);
                    assert_eq!(
                        entry.is_some(),
                        usages.contains(&usage) && (min..=4096).contains(&len)
                    );
                    if let Some(e) = entry {
                        assert_eq!(e.name, name);
                        assert_eq!(
                            (e.proto, e.family),
                            if min == 7 {
                                (ProtoKind::RapooVt9Passive, DeviceFamily::Mouse)
                            } else {
                                (ProtoKind::RapooV700Passive, DeviceFamily::Keyboard)
                            }
                        );
                    }
                    assert!(
                        match_entry(&iface(RAPOO, pid, 0xff01, usage, 1, (len, 0, 0))).is_none()
                    );
                }
            }
        }
        let feature = iface(RAPOO, 0x1221, 0xff0b, 0x104, 1, (0, 0, 10));
        assert_eq!(
            match_entry(&feature).unwrap().proto,
            ProtoKind::RapooVt9Feature2A
        );
    }

    #[test]
    fn dedicated_rapoo_receivers_cannot_be_claimed_by_a_pack_or_trial() {
        for pid in ["1230", "185A", "1205", "1244", "187B"] {
            let source = SAMPLE.replace("F001", pid);
            assert!(Trial::new(&source).is_err(), "{pid}");
            assert!(Rules::load(&source, 1).is_err(), "{pid}");
        }
        let combo = SAMPLE.replace("F001", "1235");
        assert!(Rules::load(&combo, 1).is_ok());
        assert!(Trial::new(&combo).is_ok());
    }

    #[test]
    fn only_one_passive_unclaimed_target_is_allowed() {
        let query = include_str!("../../../../protocols/example-query.json");
        assert!(Trial::new(query).is_err());
        let mut mixed: serde_json::Value = serde_json::from_str(query).unwrap();
        mixed["devices"] =
            serde_json::from_str::<serde_json::Value>(GM5).unwrap()["devices"].clone();
        let mixed = mixed.to_string();
        assert!(Trial::new(&mixed).is_err());
        let combined = Rules::load(&mixed, 2).unwrap();
        assert_eq!(combined.count(), 2);
        assert!(combined.extends(&Rules::load(query, 2).unwrap()));
        assert!(combined.extends(&Rules::load(GM5, 1).unwrap()));
        assert!(Trial::new(SAMPLE).is_ok());
        assert!(Trial::new(SOURCE).is_err());
        for pid in [
            "0000", "FFFF", "F01", "+001", "1200", "1221", "1415", "185A", "187B", "1870", "1872",
            "407B",
        ] {
            assert!(Trial::new(&SAMPLE.replace("F001", pid)).is_err(), "{pid}");
        }
        for (from, to) in [
            ("24AE", "24AF"),
            ("vt9", "raw"),
            ("0002", "0001"),
            ("0002", "0002\",\"000E"),
            ("\"schema\": 1", "\"schema\": 2"),
            ("\"revision\": 1", "\"revision\": 0"),
            ("\"input_len\":7", "\"input_len\":6"),
            ("\"input_len\":7", "\"input_len\":4097"),
            (",\"input_len\":7", ""),
            ("\"pid\"", "\"write\":true,\"pid\""),
            ("\"vid\"", "\"feature\":1,\"vid\""),
        ] {
            assert!(Trial::new(&SAMPLE.replace(from, to)).is_err(), "{to}");
        }
        assert!(parse(&SOURCE.replace("1214", "1211")).is_err());
        assert!(Trial::new(&format!("{SAMPLE}{}", " ".repeat(TRIAL_LIMIT))).is_err());
    }

    #[test]
    fn external_rules_use_the_exact_input_interface_and_keep_passive_decoders() {
        let rules = Rules::load(SAMPLE, 1).unwrap();
        let i = iface(RAPOO, 0xf001, 0xff00, 2, 1, (7, 0, 0));
        let hit = rules.lookup(&i).unwrap();
        assert_eq!(hit.proto, ProtoKind::RapooVt9Passive);
        assert_eq!(target(&i, &hit).name, "Example only");
        assert_eq!(
            rules
                .find(&i)
                .unwrap()
                .decode(&[0xbb, 0xb0, 0, 0, 0, 1, 47]),
            Some(exact_battery(47, None, None))
        );
        for wrong in [
            iface(RAPOO, 0xf001, 0xff00, 14, 1, (7, 0, 0)),
            iface(RAPOO, 0xf001, 0xff00, 2, 1, (8, 0, 0)),
            iface(RAPOO, 0xf001, 1, 2, 1, (7, 0, 0)),
            iface(1, 0xf001, 0xff00, 2, 1, (7, 0, 0)),
        ] {
            assert!(rules.lookup(&wrong).is_none());
        }
        assert!(Rules::load(SAMPLE, 2).is_err());
    }

    #[test]
    fn listen_requires_one_exact_collection() {
        let trial = Trial::new(SAMPLE).unwrap();
        let i = iface(RAPOO, 0xf001, 0xff00, 2, 1, (7, 0, 0));
        assert!(trial.select(&[]).is_err());
        assert!(trial.select(&[i.clone(), i.clone()]).is_err());
        let mut all = vec![
            iface(RAPOO, 0xf001, 0xff00, 2, 1, (32, 0, 0)),
            iface(RAPOO, 0xf001, 0xff00, 14, 1, (7, 0, 0)),
            iface(RAPOO, 0xf001, 1, 2, 1, (7, 0, 0)),
            iface(RAPOO, 0xf002, 0xff00, 2, 1, (7, 0, 0)),
            iface(1, 0xf001, 0xff00, 2, 1, (7, 0, 0)),
        ];
        assert!(trial.select(&all).is_err());
        all.push(i);
        assert_eq!(trial.select(&all).unwrap().product_id, 0xf001);
    }

    #[test]
    fn replay_reuses_passive_parsers_with_exact_frame_size() {
        let trial = Trial::new(SAMPLE).unwrap();
        assert_eq!(
            trial.replay("BB B0 00 00 00 01 00").unwrap(),
            exact_battery(0, None, None)
        );
        for frame in [
            "BB B0 00 00 00 01",
            "BB B0 00 00 00 01 65",
            "BA B0 00 00 00 01 42",
            "BB B0 00 00 00 03 42",
            "BB B0 00 00 00 01 42 00",
        ] {
            assert!(trial.replay(frame).is_err());
        }
        let kbd = Trial::new(&SAMPLE.replace("vt9", "v700").replace(":7", ":9")).unwrap();
        assert_eq!(
            kbd.replay("BD 01 00 07 00 46 00 02 54").unwrap(),
            exact_battery(84, Some(true), None)
        );
        assert_eq!(
            kbd.replay("07 00 00 00 00 00 00 01 64").unwrap(),
            exact_battery(100, Some(false), None)
        );
        assert!(kbd.replay("BD 01 00 07 00 46 00 03 54").is_err());
    }
}
