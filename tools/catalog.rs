//! Deterministic brand-file compiler. Only Cargo reads the source directories.
use serde::{de, Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

macro_rules! define_profile {
    ($signed:literal,$id:literal,$vid:literal,$page:literal,$usage:literal,$mi:expr,$family:ident,$proto:expr) => {
        ($id, $vid, stringify!($family), $signed)
    };
}
const PROFILES: &[(&str, u16, &str, bool)] =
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
    #[serde(default, deserialize_with = "query_groups")]
    shared: BTreeMap<String, Vec<Model>>,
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
    gm3323d: Option<String>,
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
    if id.starts_with("bh-") {
        return Err("BatteryHub profiles are reserved for the compatibility catalog".into());
    }
    PROFILES
        .iter()
        .find(|(key, ..)| *key == id)
        .map(|(_, vid, family, _)| (*vid, *family))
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
        // A shared receiver has one reader. The discriminator is compiled
        // into that reader; a second query entry would race for input.
        for (id, models) in brand.shared {
            let [model] = models.as_slice() else {
                return Err("expected one shared decoder".into());
            };
            if id != "gm3323d" || hex(&model.pid)? != 0xfa60 {
                return Err(format!("unknown shared receiver {id}"));
            }
            register(0x1d57, &model.pid, &model.name, &id, "Mouse", "shared")?;
            self.gm3323d = Some(model.name.clone());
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
            if !PROFILES.iter().any(|p| p.0 == row.profile && p.3) {
                return Err(format!("built-in only profile {}", row.profile));
            }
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

// Secondary static index. It may contain the same VID/PID as a native
// record: ownership is resolved against the actual collection at discovery.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receiver {
    id: String,
    name: String,
    family: String,
    cable: bool,
    profile: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Exceptions {
    exclude: Vec<String>,
}

fn batteryhub_entries(root: &Path, catalog: &Catalog) -> Result<String, String> {
    let path = "upstream/batteryhub/models.json";
    if !root.join(path).exists() {
        return Ok("[]".into());
    }
    let load = |p: &str| fs::read_to_string(root.join(p)).map_err(|e| e.to_string());
    let rows: Vec<Receiver> = serde_json::from_str(&load(path)?).map_err(|e| e.to_string())?;
    let overrides: Exceptions =
        serde_json::from_str(&load("overrides/batteryhub.json")?).map_err(|e| e.to_string())?;
    let mut entries = BTreeMap::new();
    let mut seen = std::collections::BTreeSet::new();
    for row in rows {
        let (v, p) = row.id.split_once(':').ok_or("invalid BatteryHub ID")?;
        let key = (hex(v)?, hex(p)?);
        if !seen.insert(key) || matches!(key.0, 0 | 0xffff) || matches!(key.1, 0 | 0xffff) {
            return Err(format!("duplicate or invalid BatteryHub ID {}", row.id));
        }
        let Some(profile) = row.profile else { continue };
        let family = match (row.family.as_str(), row.cable) {
            ("Hecate", true) => "HecateCable",
            ("HecateMouse", true) => "HecateMouseCable",
            ("SemicoMouse", _) => "Semico",
            (family, _) => family,
        };
        let expected = format!("bh-{family}-{v}").to_ascii_lowercase();
        PROFILES
            .iter()
            .find(|(id, vid, ..)| *id == profile && *vid == key.0)
            .ok_or_else(|| format!("unreviewed BatteryHub protocol {profile}"))?;
        if profile != expected
            || row.name.trim().is_empty()
            || row.name.len() > 96
            || row
                .name
                .chars()
                .any(|c| c.is_control() || matches!(c, '|' | '"' | '\\'))
        {
            return Err(format!("bad BatteryHub model {}", row.id));
        }
        if overrides.exclude.contains(&row.id) || catalog.index.contains_key(&row.id) {
            continue;
        }
        entries.insert(
            key,
            json!({"id":row.id, "name":row.name, "profile":profile}),
        );
    }
    Ok(json!(entries.into_values().collect::<Vec<_>>()).to_string())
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
    let upstream = batteryhub_entries(root, &catalog)?;
    let revision = if root.join("upstream/batteryhub/models.json").exists() {
        let info: Value = serde_json::from_str(
            &fs::read_to_string(root.join("batteryhub-version.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        info["revision"]
            .as_u64()
            .filter(|v| (2..=u32::MAX as u64).contains(v))
            .ok_or("invalid BatteryHub revision")?
    } else {
        1
    };
    let extension = format!(r#"{{"schema":1,"revision":{revision},"devices":{upstream}}}"#);
    let groups: Vec<_> = catalog
        .queries
        .iter()
        .map(|(profile, models)| json!({"profile":profile,"models":models}))
        .collect();
    let passive = json!({"schema":2,"revision":1,"devices":catalog.passive});
    for (file, text) in [
        (
            "gm3323d.in",
            format!("{:?}", catalog.gm3323d.as_deref().unwrap_or_default()),
        ),
        ("batteryhub-channel.json", extension),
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
    fn native_ownership_survives_resync_and_invalid_profiles_fail_closed() {
        let root = std::env::temp_dir().join(format!("xb-bh-{}", std::process::id()));
        let dir = root.join("upstream/batteryhub");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(root.join("overrides")).unwrap();
        let exclusions = root.join("overrides/batteryhub.json");
        fs::write(&exclusions, r#"{"exclude":[]}"#).unwrap();
        let path = dir.join("models.json");
        let model = json!({"id":"373B:11DC","family":"Bitmouse","name":"Example",
            "cable":false,"profile":"bh-bitmouse-373b"});
        fs::write(&path, json!([model]).to_string()).unwrap();
        let mut native = Catalog::default();
        native
            .index
            .insert("373B:11DC".into(), json!({"source":"query"}));
        assert!(!batteryhub_entries(&root, &native)
            .unwrap()
            .contains("Example"));
        assert_eq!(native.index["373B:11DC"]["source"], "query");
        assert!(batteryhub_entries(&root, &Catalog::default())
            .unwrap()
            .contains("Example"));
        fs::write(&exclusions, r#"{"exclude":["373B:11DC"]}"#).unwrap();
        assert!(!batteryhub_entries(&root, &Catalog::default())
            .unwrap()
            .contains("Example"));
        fs::write(&path, json!([model, model]).to_string()).unwrap();
        assert!(batteryhub_entries(&root, &Catalog::default()).is_err());
        fs::write(
            &path,
            json!([model])
                .to_string()
                .replace("bh-bitmouse-373b", "bh-unknown-373b"),
        )
        .unwrap();
        assert!(batteryhub_entries(&root, &Catalog::default()).is_err());
        assert!(query_profile("bh-bitmouse-373b").is_err());
        fs::remove_dir_all(&root).unwrap();
    }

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
        assert!(!index
            .as_object()
            .unwrap()
            .values()
            .any(|e| e["source"] == "batteryhub"));
        assert_eq!(index["363C:ED00"]["path"], "protocols/mice/ajazz.json");
        assert_eq!(index["24AE:1924"]["path"], "protocols/keyboards/rapoo.json");
        assert_eq!(index["03F0:06BE"]["path"], "protocols/headsets/hyperx.json");
        assert_eq!(
            index["057E:2009"]["path"],
            "protocols/gamepads/nintendo.json"
        );
        assert_eq!(index["1A81:1202"]["path"], "protocols/keyboards/ikbc.json");
        assert_eq!(index["395A:0004"]["path"], "protocols/mice/scyrox.json");
        let hub: Value = serde_json::from_str(include_str!(concat!(
            env!("OUT_DIR"),
            "/batteryhub-channel.json"
        )))
        .unwrap();
        for device in hub["devices"].as_array().unwrap() {
            let id = device["id"].as_str().unwrap();
            assert!(index.get(id).is_none(), "duplicate BatteryHub entry {id}");
        }
        assert!(index.as_object().unwrap().len() >= 668);
    }

    #[test]
    fn signed_updates_cannot_select_other_profiles_on_an_approved_vendor() {
        let sample: Value =
            serde_json::from_str(include_str!("../protocols/example-query.json")).unwrap();
        let mut row = sample["queries"][0].clone();
        row["vid"] = json!("046A");
        row["profile"] = json!("cherry-m50-mouse-046a-ffa0-u0002");
        let data = json!({"updates":{"queries":[row]}}).to_string();
        let error = Catalog::default().add("test", "Mouse", &data).unwrap_err();
        assert!(error.contains("built-in only"), "{error}");
    }
}
