use super::*;

pub(crate) fn table() -> Result<String, String> {
    use std::fmt::Write;
    let pack = parse(SOURCE)?;
    let mut out = format!("# 雷柏被动电量模板 · 修订 {}\n\n由 `x-battery-adapt.exe template-table` 生成。仅表示已登记，不代表逐型号实测。\n\n| 型号 | VID:PID | FF00 Usage | 协议 | Input 字节 |\n| --- | --- | --- | --- | --- |\n",pack.revision);
    for row in pack.devices {
        let protocol = match row.protocol {
            Protocol::Vt9 => "vt9",
            Protocol::V700 => "v700",
        };
        writeln!(
            out,
            "| {} | {}:{} | {} | {} | {}–4096 |",
            row.name,
            pack.vid,
            row.pid,
            row.usages.join(" / "),
            protocol,
            row.protocol.min_len()
        )
        .unwrap();
    }
    Ok(out)
}

struct Trial {
    pid: u16,
    usage: u16,
    len: u16,
    protocol: Protocol,
}

impl Trial {
    fn new(source: &str) -> Result<Self, String> {
        let pack = parse(source)?;
        let [row] = pack.devices.as_slice() else {
            return Err("试配只允许单个型号".into());
        };
        let [usage] = row.usages.as_slice() else {
            return Err("试配必须指定唯一 Usage".into());
        };
        let len = row.input_len.ok_or("试配必须指定 input_len")?;
        let pid = hex(row.pid)?;
        if TABLE
            .iter()
            .chain(entries(VID))
            .any(|e| e.vid == VID && e.pid == pid)
            || crate::backends::rapoo::model(pid).is_some()
            || matches!(
                pid,
                0x1851 | 0x185a | 0x1244 | 0x1205 | 0x187b | 0x1872 | 0x1870 | 0x407b
            )
        {
            return Err("PID 已有内置适配，禁止覆盖".into());
        }
        Ok(Self {
            pid,
            usage: hex(usage)?,
            len,
            protocol: row.protocol,
        })
    }

    fn select<'a>(&self, all: &'a [HidInterface]) -> Result<&'a HidInterface, String> {
        let mut matches = all.iter().filter(|i| {
            (
                i.vendor_id,
                i.product_id,
                i.usage_page,
                i.usage,
                i.input_len,
            ) == (VID, self.pid, 0xff00, self.usage, self.len)
        });
        let one = matches.next().ok_or("未找到匹配接口")?;
        if matches.next().is_some() {
            return Err("存在多个匹配接口，请仅保留目标设备".into());
        }
        Ok(one)
    }

    fn decode(&self, frame: &[u8]) -> Option<Parsed> {
        if frame.len() != usize::from(self.len) {
            return None;
        }
        match self.protocol {
            Protocol::Vt9 => parse_rapoo_vt9_passive(frame),
            Protocol::V700 => parse_rapoo_v700_passive(frame),
        }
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

#[cfg(feature = "adaptation")]
#[derive(Debug, PartialEq)]
pub(crate) enum TrialMode {
    Check,
    Replay(String),
    Listen,
}

#[cfg(feature = "adaptation")]
pub(crate) fn run(path: &str, mode: TrialMode) -> Result<String, String> {
    use std::io::Read;
    let mut data = String::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(LIMIT as u64 + 1).read_to_string(&mut data))
        .map_err(|e| e.to_string())?;
    let trial = Trial::new(&data)?;
    let parsed = match mode {
        TrialMode::Check => {
            return Ok(format!(
                "模板有效 24AE:{:04X} FF00:{:04X} Input {}，未访问设备",
                trial.pid, trial.usage, trial.len
            ))
        }
        TrialMode::Replay(raw) => trial.replay(&raw)?,
        TrialMode::Listen => {
            let all = crate::diagnostics::device::inventory()?;
            let i = trial.select(&all)?;
            let lock = channel::lock(&channel::collection_group(i));
            let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
            read_passive(i, |frame| trial.decode(frame))?
        }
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

    #[test]
    fn compatibility_doc_is_generated_from_the_builtin_pack() {
        assert_eq!(
            table().unwrap(),
            include_str!("../../../../docs/rapoo-passive.md").replace("\r\n", "\n")
        );
        assert_eq!(compile(SOURCE).unwrap().len(), 10);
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
                    let i = iface(VID, pid, 0xff00, usage, 1, (len, 0, 0));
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
                    assert!(match_entry(&iface(VID, pid, 0xff01, usage, 1, (len, 0, 0))).is_none());
                }
            }
        }
        let feature = iface(VID, 0x1221, 0xff0b, 0x104, 1, (0, 0, 10));
        assert_eq!(
            match_entry(&feature).unwrap().proto,
            ProtoKind::RapooVt9Feature2A
        );
    }

    #[test]
    fn only_one_passive_unclaimed_target_is_allowed() {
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
        assert!(parse(&format!("{SAMPLE}{}", " ".repeat(LIMIT))).is_err());
    }

    #[test]
    fn listen_requires_one_exact_collection() {
        let trial = Trial::new(SAMPLE).unwrap();
        let i = iface(VID, 0xf001, 0xff00, 2, 1, (7, 0, 0));
        assert!(trial.select(&[]).is_err());
        assert!(trial.select(&[i.clone(), i.clone()]).is_err());
        let mut all = vec![
            iface(VID, 0xf001, 0xff00, 2, 1, (32, 0, 0)),
            iface(VID, 0xf001, 0xff00, 14, 1, (7, 0, 0)),
            iface(VID, 0xf001, 1, 2, 1, (7, 0, 0)),
            iface(VID, 0xf002, 0xff00, 2, 1, (7, 0, 0)),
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
