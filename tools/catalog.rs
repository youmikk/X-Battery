//! Deterministic brand-file compiler. Only Cargo reads the source directories.
use serde::{de, Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

macro_rules! profile {
    ($id:literal,$vid:literal,$page:literal,$usage:literal,$mi:expr,$family:ident,$proto:expr) => {
        ($id, $vid, stringify!($family))
    };
}
const PROFILES: &[(&str, u16, &str)] =
    include!("../src/backends/readonly_table/templates/profiles.in");
const CATEGORIES: [(&str, &str); 4] = [
    ("mice", "Mouse"),
    ("keyboards", "Keyboard"),
    ("headsets", "Headset"),
    ("gamepads", "Gamepad"),
];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Model {
    pid: String,
    name: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Passive {
    vid: String,
    pid: String,
    name: String,
    protocol: String,
    usages: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    input_len: Option<u16>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Query {
    profile: String,
    vid: String,
    pid: String,
    name: String,
    product: String,
    page: String,
    usage: String,
    mi: u8,
    input_len: u16,
    output_len: u16,
    feature_len: u16,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Updates {
    devices: Vec<Passive>,
    queries: Vec<Query>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Brand {
    #[serde(default)]
    passive: Vec<Passive>,
    #[serde(default, deserialize_with = "query_groups")]
    queries: BTreeMap<String, Vec<Model>>,
    #[serde(default)]
    updates: Updates,
}

// A repeated profile key must not silently discard the first group.
fn query_groups<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Vec<Model>>, D::Error> {
    struct Groups;
    impl<'de> de::Visitor<'de> for Groups {
        type Value = BTreeMap<String, Vec<Model>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("profile -> models")
        }
        fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut groups = BTreeMap::new();
            while let Some((k, v)) = map.next_entry()? {
                if groups.insert(k, v).is_some() {
                    return Err(de::Error::custom("duplicate query profile"));
                }
            }
            Ok(groups)
        }
    }
    d.deserialize_map(Groups)
}

#[derive(Default)]
struct Catalog {
    passive: Vec<Passive>,
    queries: BTreeMap<String, Vec<Model>>,
    updates: Updates,
    index: BTreeMap<String, Value>,
}

fn hex(value: &str) -> Result<u16, String> {
    if value.len() != 4 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("invalid ID {value}"));
    }
    u16::from_str_radix(value, 16).map_err(|e| e.to_string())
}

fn query_profile(id: &str) -> Result<(u16, &'static str), String> {
    PROFILES
        .iter()
        .find(|(key, _, _)| *key == id)
        .map(|(_, vid, family)| (*vid, *family))
        .ok_or_else(|| format!("unknown profile {id}"))
}

impl Catalog {
    // Generate only numeric identifiers, Rust-escaped string literals and fixed
    // variant names. External signed data never enters the compiled table.
    fn static_entries(&self) -> Result<String, String> {
        let mut entries = Vec::new();
        for row in &self.passive {
            let proto = match row.protocol.as_str() {
                "vt9" => "Vt9",
                "v700" => "V700",
                "gm5se" => "Gm5se",
                "k330w" => "K330w",
                _ => return Err("unknown passive protocol".into()),
            };
            let (vid, pid) = (hex(&row.vid)?, hex(&row.pid)?);
            for usage in &row.usages {
                let usage = hex(usage)?;
                let entry = format!(
                    "Protocol::{proto}.profile().entry({:?},{pid},{usage})",
                    row.name
                );
                entries.push(((vid, pid), entry));
            }
        }
        for (id, models) in &self.queries {
            let idx = PROFILES
                .iter()
                .position(|p| p.0 == id)
                .ok_or("unknown profile")?;
            for row in models {
                let pid = hex(&row.pid)?;
                let entry = format!(
                    "ProtoEntry {{name:{:?},pid:{pid},..queries::PROFILES[{idx}].1}}",
                    row.name
                );
                entries.push(((PROFILES[idx].1, pid), entry));
            }
        }
        entries.sort_by_key(|e| e.0);
        let rows = entries
            .into_iter()
            .map(|(_, s)| s)
            .collect::<Vec<_>>()
            .join(",\n");
        Ok(format!("&[\n{rows}\n]\n"))
    }

    fn add(&mut self, path: &str, family: &str, raw: &str) -> Result<(), String> {
        let brand: Brand =
            serde_json::from_str(raw.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let mut register = |vid: u16,
                            pid: &str,
                            name: &str,
                            profile: &str,
                            kind: &str,
                            source: &str|
         -> Result<(), String> {
            let pid = hex(pid)?;
            if family != kind
                || matches!(pid, 0 | 0xffff)
                || name.trim().is_empty()
                || name.len() > 96
                || name
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '|' | '"' | '\\'))
            {
                return Err(format!("invalid {family} entry {name} ({profile})"));
            }
            let key = format!("{vid:04X}:{pid:04X}");
            let item = json!({"path":path,"name":name,"profile":profile,"source":source});
            if let Some(previous) = self.index.insert(key.clone(), item) {
                return Err(format!("duplicate {key}, already in {}", previous["path"]));
            }
            Ok(())
        };
        for (rows, update) in [(brand.passive, false), (brand.updates.devices, true)] {
            for row in rows {
                let (vid, kind, allowed, range) = match row.protocol.as_str() {
                    "vt9" => (0x24ae, "Mouse", &["0002", "000E"][..], 7..=4096),
                    "v700" => (0x24ae, "Keyboard", &["0002", "000E"][..], 9..=4096),
                    "gm5se" => (0x248a, "Mouse", &["0001"][..], 9..=9),
                    "k330w" => (0x2f68, "Keyboard", &["0002"][..], 65..=65),
                    id => return Err(format!("unknown passive protocol {id}")),
                };
                if hex(&row.vid)? != vid
                    || row.usages.is_empty()
                    || row.usages.len() > 2
                    || !row.usages.iter().all(|u| allowed.contains(&u.as_str()))
                    || row.usages.windows(2).any(|pair| pair[0] == pair[1])
                    || row.input_len.is_some() != update
                    || (update && row.usages.len() != 1)
                    || row.input_len.is_some_and(|n| !range.contains(&n))
                {
                    return Err(format!("invalid passive interface {}", row.name));
                }
                register(
                    vid,
                    &row.pid,
                    &row.name,
                    &row.protocol,
                    kind,
                    if update { "update" } else { "passive" },
                )?;
                if update {
                    self.updates.devices.push(row)
                } else {
                    self.passive.push(row)
                }
            }
        }
        for (id, models) in brand.queries {
            let (vid, kind) = query_profile(&id)?;
            if models.is_empty() {
                return Err(format!("empty profile {id}"));
            }
            for model in &models {
                register(vid, &model.pid, &model.name, &id, kind, "query")?;
            }
            self.queries.entry(id).or_default().extend(models);
        }
        for row in brand.updates.queries {
            let (vid, kind) = query_profile(&row.profile)?;
            if vid != hex(&row.vid)? {
                return Err(format!("VID does not match {}", row.profile));
            }
            register(vid, &row.pid, &row.name, &row.profile, kind, "update")?;
            self.updates.queries.push(row);
        }
        Ok(())
    }

    fn channel(&self, raw: &str) -> Result<String, String> {
        let meta: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let rev = meta["revision"]
            .as_u64()
            .filter(|n| (1..=u32::MAX as u64).contains(n))
            .ok_or("invalid channel revision")?;
        let legacy = json!({"schema":1,"revision":1,"vid":"24AE","devices":[]});
        if meta != legacy && (rev == 1 || meta != json!({"revision":rev})) {
            return Err("expected channel revision only".into());
        }
        let count = self.updates.devices.len() + self.updates.queries.len();
        if count == 0 && rev == 1 {
            return Ok(raw.into());
        }
        if count == 0 || count > 4096 {
            return Err("invalid cumulative update count".into());
        }
        let mut data = json!({"schema":2,"revision":rev,"devices":self.updates.devices});
        if !self.updates.queries.is_empty() {
            data["schema"] = json!(3);
            data["queries"] = json!(self.updates.queries);
        }
        let text = data.to_string();
        if text.len() > 1024 * 1024 {
            return Err("update exceeds 1 MiB".into());
        }
        Ok(text)
    }
}

pub fn generate(root: &Path, out: &Path) -> Result<(), String> {
    let mut catalog = Catalog::default();
    for (dir, family) in CATEGORIES {
        let mut files = fs::read_dir(root.join(dir))
            .map_err(|e| format!("{dir}: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        files.sort_by_key(|f| f.file_name());
        for file in files {
            let name = file
                .file_name()
                .into_string()
                .map_err(|_| "invalid filename")?;
            let Some(slug) = name.strip_suffix(".json") else {
                continue;
            };
            if slug.is_empty()
                || !slug
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                || !file.file_type().map_err(|e| e.to_string())?.is_file()
            {
                return Err(format!("invalid brand file {name}"));
            }
            let rel = format!("protocols/{dir}/{name}");
            let raw = fs::read_to_string(file.path()).map_err(|e| e.to_string())?;
            catalog
                .add(&rel, family, &raw)
                .map_err(|e| format!("{rel}: {e}"))?;
        }
    }
    let raw = fs::read_to_string(root.join("channel-v1.json")).map_err(|e| e.to_string())?;
    let channel = catalog.channel(&raw)?;
    let groups: Vec<_> = catalog
        .queries
        .iter()
        .map(|(profile, models)| json!({"profile":profile,"models":models}))
        .collect();
    let passive = json!({"schema":2,"revision":1,"devices":catalog.passive});
    for (file, text) in [
        ("model-entries.in", catalog.static_entries()?),
        ("passive.json", passive.to_string()),
        ("query-models.json", json!(groups).to_string()),
        ("device-index.json", json!(catalog.index).to_string()),
        ("device-channel.json", channel),
    ] {
        fs::write(out.join(file), text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_brands_merge_deterministically_without_embedding_the_base_twice() {
        let root = std::env::temp_dir().join(format!(
            "xb-catalog-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        for (dir, _) in CATEGORIES {
            fs::create_dir(root.join(dir)).unwrap();
        }
        let write = |name: &str, data: Value| fs::write(root.join(name), data.to_string()).unwrap();
        let legacy = r#"{"schema":1,"revision":1,"vid":"24AE","devices":[]}"#;
        fs::write(root.join("channel-v1.json"), legacy).unwrap();
        write(
            "mice/ajazz.json",
            json!({"queries":{"ajazz-hechi-363c":[{"pid":"ED00","name":"AJAZZ AJ200"}]}}),
        );
        generate(&root, &root).unwrap();
        let read = || fs::read_to_string(root.join("device-channel.json")).unwrap();
        assert_eq!(read(), legacy);
        let sample: Value =
            serde_json::from_str(include_str!("../protocols/example-query.json")).unwrap();
        let passive: Value =
            serde_json::from_str(include_str!("../protocols/example-gm5-trial.json")).unwrap();
        write(
            "mice/leobog.json",
            json!({"updates":{"devices":passive["devices"]}}),
        );
        write("channel-v1.json", json!({"revision":2}));
        generate(&root, &root).unwrap();
        let old: Value = serde_json::from_str(&read()).unwrap();
        assert_eq!(
            old,
            json!({"schema":2,"revision":2,"devices":passive["devices"]})
        );
        write(
            "mice/ajazz.json",
            json!({"queries":{"ajazz-hechi-363c":[{"pid":"ED00","name":"AJAZZ AJ200"}]},"updates":{"queries":sample["queries"]}}),
        );
        write("channel-v1.json", json!({"revision":3}));
        generate(&root, &root).unwrap();
        let merged = read();
        let rules: Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(
            rules,
            json!({"schema":3,"revision":3,"devices":old["devices"],"queries":sample["queries"]})
        );
        assert!(!merged.contains("AJ200"));
        generate(&root, &root).unwrap();
        assert_eq!(read(), merged);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_brand_conflicts_unknown_protocols_and_bad_categories() {
        let mouse = r#"{"queries":{"ajazz-hechi-363c":[{"pid":"ED00","name":"Example"}]}}"#;
        let mut catalog = Catalog::default();
        catalog.add("a", "Mouse", mouse).unwrap();
        assert!(catalog.add("b", "Mouse", &mouse.to_lowercase()).is_err());
        assert!(Catalog::default().add("a", "Keyboard", mouse).is_err());
        for data in [
            mouse.replace("363c", "unknown"),
            mouse.replace("ED00", "0000"),
            mouse.replace("queries", "unknown"),
            mouse.replace("ED00", "invalid"),
            mouse.replace(r#""queries":{"#, r#""queries":{"ajazz-hechi-363c":[],"#),
        ] {
            assert!(Catalog::default().add("test", "Mouse", &data).is_err());
        }
    }

    #[test]
    fn generated_index_identifies_source_files_across_categories() {
        let index: Value =
            serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/device-index.json")))
                .unwrap();
        assert_eq!(index["363C:ED00"]["path"], "protocols/mice/ajazz.json");
        assert_eq!(index["24AE:1924"]["path"], "protocols/keyboards/rapoo.json");
        assert!(index.as_object().unwrap().len() >= 339);
    }
}
