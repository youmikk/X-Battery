//! User-owned passive rules. Signed pack installs never read or write this file.
use super::*;
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

type Key = (u16, u16);
const MAX_ENTRIES: usize = 128;
const MAX_BYTES: usize = 128 * 1024;

pub(crate) struct VerifiedTrial {
    rule: Rule,
    pub(crate) percent: u8,
    pub(crate) charging: Option<bool>,
}

impl VerifiedTrial {
    pub(super) fn from_reading(rule: Rule, reading: Parsed) -> Result<Self, String> {
        let Parsed::Battery(battery) = reading else {
            return Err(UNAVAILABLE.into());
        };
        let percent = battery.percent.ok_or_else(|| {
            crate::ui::feedback::text("未获得电量", "No battery value").to_string()
        })?;
        Ok(Self { rule, percent, charging: battery.charging })
    }

    pub(crate) fn key(&self) -> Key {
        self.rule.key()
    }

    pub(crate) fn save(&self) -> Result<(), String> {
        update(|rules| rules.save(self.rule.clone()))
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Entry {
    rule: Rule,
    enabled: bool,
    preferred: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct LocalRules {
    entries: BTreeMap<Key, Entry>,
}

pub(crate) struct LocalRow<'a> {
    pub(crate) key: Key,
    pub(crate) name: &'a str,
    pub(crate) enabled: bool,
    pub(crate) official: bool,
    pub(crate) preferred: bool,
    pub(crate) reserved: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u8,
    entries: Vec<FileEntry>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FileEntry {
    enabled: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    preferred: bool,
    template: serde_json::Value,
}

impl Rule {
    fn local_template(&self) -> serde_json::Value {
        serde_json::json!({
            "schema": 2, "revision": 1,
            "devices": [{
                "vid": format!("{:04X}", self.key().0),
                "pid": format!("{:04X}", self.pid),
                "name": self.name, "protocol": self.protocol,
                "usages": [format!("{:04X}", self.usage)], "input_len": self.len,
            }],
        })
    }
}

fn official_covers(key: Key, official: &Rules) -> bool {
    official.contains(key) || reserved(key.0, key.1)
}

impl LocalRules {
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(in crate::backends::readonly_table) fn find(
        &self,
        i: &HidInterface,
        official: &Rules,
    ) -> Option<&Rule> {
        let key = (i.vendor_id, i.product_id);
        let entry = self.entries.get(&key)?;
        (entry.enabled && entry.rule.matches(i) && !reserved(key.0, key.1)
            && (entry.preferred || !official.contains(key)))
            .then_some(&entry.rule)
    }

    pub(crate) fn rows<'a>(&'a self, official: &'a Rules) -> impl Iterator<Item = LocalRow<'a>> {
        self.entries.iter().map(|(&key, entry)| LocalRow {
            key,
            name: &entry.rule.name,
            enabled: entry.enabled,
            official: official_covers(key, official),
            preferred: entry.enabled && entry.preferred && !reserved(key.0, key.1),
            reserved: reserved(key.0, key.1),
        })
    }

    pub(crate) fn contains(&self, key: Key) -> bool {
        self.entries.contains_key(&key)
    }

    #[cfg(test)]
    pub(crate) fn replay_match(&self, i: &HidInterface, official: &Rules, frame: &[u8]) -> Option<u8> {
        let (_, RuleSource::Local(rule)) = resolve_rule(i, official, self)? else { return None };
        let Parsed::Battery(b) = rule.decode(frame)? else { return None };
        b.percent
    }

    fn load(path: &Path) -> Result<Self, String> {
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
        };
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            return Err("本地适配不是普通文件".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("本地适配文件过长".into());
        }
        let file: File = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if file.schema != 1 || file.entries.len() > MAX_ENTRIES {
            return Err("本地适配版本或条目数量无效".into());
        }
        let mut out = Self::default();
        for entry in file.entries {
            // Validate the passive profile again, but retain newly reserved models for export.
            let rule = Rule::parse_trial(&entry.template.to_string())?;
            if out.entries.insert(rule.key(), Entry { rule, enabled: entry.enabled, preferred: entry.preferred && entry.enabled }).is_some() {
                return Err("重复的本地适配型号".into());
            }
        }
        Ok(out)
    }

    fn persist(&self, path: &Path) -> Result<(), String> {
        let file = File {
            schema: 1,
            entries: self.entries.values().map(|entry| FileEntry {
                enabled: entry.enabled,
                preferred: entry.preferred,
                template: entry.rule.local_template(),
            }).collect(),
        };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("本地适配文件过长".into());
        }
        crate::paths::write_atomic(path, &bytes)
    }

    fn save(&mut self, rule: Rule) -> Result<(), String> {
        let key = rule.key();
        if self.entries.len() >= MAX_ENTRIES && !self.contains(key) {
            return Err(crate::ui::feedback::text("本地适配已达到数量上限", "Too many local rules").into());
        }
        let preferred = self.entries.get(&key).is_some_and(|e| e.preferred);
        self.entries.insert(key, Entry { rule, enabled: true, preferred });
        Ok(())
    }

    fn set_enabled(&mut self, key: Key, enabled: bool) -> Result<(), String> {
        let entry = self.entries.get_mut(&key).ok_or("未找到本地适配")?;
        if enabled && reserved(key.0, key.1) {
            return Err("专用适配不能被覆盖".into());
        }
        entry.enabled = enabled;
        entry.preferred = enabled;
        Ok(())
    }

    fn remove(&mut self, key: Key) -> Result<(), String> {
        self.entries.remove(&key).ok_or("未找到本地适配")?;
        Ok(())
    }

    pub(crate) fn export(&self, key: Key, path: &Path) -> Result<(), String> {
        let entry = self.entries.get(&key).ok_or("未找到本地适配")?;
        let bytes = serde_json::to_vec_pretty(&entry.rule.local_template()).map_err(|e| e.to_string())?;
        let mut file = std::fs::File::create_new(path).map_err(|e| e.to_string())?;
        file.write_all(&bytes).and_then(|()| file.sync_all()).map_err(|e| e.to_string())
    }
}

struct Store {
    path: Option<PathBuf>,
    live: Arc<LocalRules>,
    error: Option<String>,
}

impl Store {
    fn open(path: Option<PathBuf>) -> Self {
        let mut store = Self { path, live: Arc::default(), error: None };
        if let Some(p) = &store.path {
            match LocalRules::load(p) {
                Ok(rules) => store.live = Arc::new(rules),
                Err(e) => store.error = Some(format!("{}: {e}", p.display())),
            }
        }
        store
    }

    fn update(&mut self, edit: impl FnOnce(&mut LocalRules) -> Result<(), String>) -> Result<(), String> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        let path = self.path.as_deref().ok_or("本地适配存储不可用")?;
        // Two Windows sessions may share this profile. Atomic replacement alone
        // cannot prevent a stale in-memory editor from dropping another edit.
        use std::os::windows::fs::OpenOptionsExt;
        if let Some(parent) = path.parent() {
            crate::paths::ensure_dir(parent)?;
        }
        let _writer = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(path.with_extension("lock"))
            .map_err(|e| e.to_string())?;
        if LocalRules::load(path)? != *self.live {
            return Err(crate::ui::feedback::text(
                "本地适配已在其他位置修改，请重启软件后重试",
                "Local rules changed elsewhere. Restart X-Battery and try again.",
            ).into());
        }
        let mut next = (*self.live).clone();
        edit(&mut next)?;
        next.persist(path)?;
        self.live = Arc::new(next);
        Ok(())
    }
}

fn store() -> std::sync::MutexGuard<'static, Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(|| {
        let real = !cfg!(test) && !crate::paths::in_adaptation() && !crate::mock::enabled();
        let path = real.then(|| crate::paths::config_dir().join("local-device-rules.json"));
        Mutex::new(Store::open(path))
    }).lock().unwrap_or_else(|p| p.into_inner())
}

pub(crate) fn local_rules() -> Arc<LocalRules> {
    store().live.clone()
}

pub(crate) fn local_rules_error() -> Option<String> {
    store().error.clone()
}

fn update(edit: impl FnOnce(&mut LocalRules) -> Result<(), String>) -> Result<(), String> {
    store().update(edit)
}

pub(crate) fn set_local_rule_enabled(key: Key, enabled: bool) -> Result<(), String> {
    update(|rules| rules.set_enabled(key, enabled))
}

pub(crate) fn remove_local_rule(key: Key) -> Result<(), String> {
    update(|rules| rules.remove(key))
}

#[cfg(test)]
pub(crate) fn local_fixture(path: &Path, source: &str) -> LocalRules {
    let mut store = Store::open(Some(path.to_owned()));
    let rule = Rule::parse_trial(source).unwrap();
    let verified = VerifiedTrial::from_reading(rule, exact_battery(9, None, None)).unwrap();
    store.update(|rules| rules.save(verified.rule)).unwrap();
    LocalRules::load(path).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::readonly_table::tests::iface;
    use std::fs;

    const SAMPLE: &str = include_str!("../../../../protocols/example-trial.json");

    fn with_dir(test: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(format!(
            "xb-local-rules-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
        ));
        fs::create_dir(&dir).unwrap();
        test(&dir);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saved_trial_can_be_disabled_reloaded_reenabled_exported_and_removed() {
        with_dir(|dir| {
            let path = dir.join("rules.json");
            let key = (RAPOO, 0xf001);
            let i = iface(RAPOO, key.1, 0xff00, 2, 1, (7, 0, 0));
            let official = Rules::default();
            let local = local_fixture(&path, SAMPLE);
            assert!(local.find(&i, &official).is_some());
            let mut store = Store::open(Some(path.clone()));
            store.update(|rules| rules.set_enabled(key, false)).unwrap();
            let mut store = Store::open(Some(path.clone()));
            assert!(store.live.find(&i, &official).is_none());
            assert!(!store.live.rows(&official).next().unwrap().enabled);
            store.update(|rules| rules.set_enabled(key, true)).unwrap();
            let reload = LocalRules::load(&path).unwrap();
            let (entry, source) = resolve_rule(&i, &official, &reload).unwrap();
            let RuleSource::Local(rule) = source else { panic!("expected local rule") };
            assert_eq!(entry.pid, key.1);
            assert_eq!(rule.decode(&[0xbb, 0xb0, 0, 0, 0, 1, 73]), Some(exact_battery(73, None, None)));
            let export = dir.join("export.json");
            reload.export(key, &export).unwrap();
            assert_eq!(&Rule::parse_trial(&fs::read_to_string(&export).unwrap()).unwrap(), rule);
            assert!(reload.export(key, &export).is_err());
            store.update(|rules| rules.remove(key)).unwrap();
            assert!(LocalRules::load(&path).unwrap().find(&i, &official).is_none());
        });
    }

    #[test]
    fn explicit_local_choice_survives_reload_without_replacing_official_data() {
        with_dir(|dir| {
            let path = dir.join("rules.json");
            let key = (RAPOO, 0xf001);
            let i = iface(RAPOO, key.1, 0xff00, 2, 1, (7, 0, 0));
            let official = Rules::load(SAMPLE, 1).unwrap();
            let local = local_fixture(&path, SAMPLE);
            assert!(matches!(resolve_rule(&i, &official, &local), Some((_, RuleSource::Official))));
            let mut store = Store::open(Some(path.clone()));
            store.update(|rules| rules.set_enabled(key, true)).unwrap();
            let reload = LocalRules::load(&path).unwrap();
            assert!(reload.rows(&official).next().unwrap().preferred);
            assert!(matches!(resolve_rule(&i, &official, &reload), Some((_, RuleSource::Local(_)))));
            store.update(|rules| rules.set_enabled(key, false)).unwrap();
            let reload = LocalRules::load(&path).unwrap();
            assert!(reload.contains(key));
            assert!(matches!(resolve_rule(&i, &official, &reload), Some((_, RuleSource::Official))));
        });
    }

    #[test]
    fn stale_editor_cannot_replace_a_newer_or_damaged_rules_file() {
        with_dir(|dir| {
            let path = dir.join("rules.json");
            let mut first = Store::open(Some(path.clone()));
            let mut stale = Store::open(Some(path.clone()));
            first.update(|rules| rules.save(Rule::parse_trial(SAMPLE)?)).unwrap();
            let other = SAMPLE.replace("F001", "F002");
            assert!(stale.update(|rules| rules.save(Rule::parse_trial(&other)?)).is_err());
            assert!(LocalRules::load(&path).unwrap().contains((RAPOO, 0xf001)));
            assert_eq!(stale.live.len(), 0);
            fs::write(&path, b"{broken").unwrap();
            assert!(first.update(|rules| rules.remove((RAPOO, 0xf001))).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"{broken");
            assert_eq!(first.live.len(), 1);
        });
    }

    #[test]
    fn corrupt_file_is_not_replaced_and_failed_write_does_not_activate_rule() {
        with_dir(|dir| {
            let path = dir.join("rules.json");
            for damaged in [b"{bad".to_vec(), vec![b' '; MAX_BYTES + 1]] {
                fs::write(&path, &damaged).unwrap();
                let mut store = Store::open(Some(path.clone()));
                let rule = Rule::parse_trial(SAMPLE).unwrap();
                assert!(store.update(|rules| rules.save(rule)).is_err());
                assert!(store.error.is_some());
                assert_eq!(store.live.len(), 0);
                assert_eq!(fs::read(&path).unwrap(), damaged);
            }

            let path = dir.join("missing-at-load");
            let mut store = Store::open(Some(path.clone()));
            fs::create_dir(&path).unwrap();
            assert!(store.update(|rules| rules.save(Rule::parse_trial(SAMPLE).unwrap())).is_err());
            assert_eq!(store.live.len(), 0);
        });
    }

    #[test]
    fn built_in_takeover_keeps_export_and_no_reading_cannot_be_saved() {
        with_dir(|dir| {
            let path = dir.join("rules.json");
            let reserved = SAMPLE.replace("F001", "1200");
            let local = local_fixture(&path, &reserved);
            let official = Rules::default();
            let key = (RAPOO, 0x1200);
            let i = iface(RAPOO, key.1, 0xff00, 2, 1, (7, 0, 0));
            assert!(local.rows(&official).next().unwrap().official);
            assert!(matches!(resolve_rule(&i, &official, &local), Some((_, RuleSource::Builtin))));
            assert!(local.find(&i, &official).is_none());
            local.export(key, &dir.join("export.json")).unwrap();
            let rule = || Rule::parse_trial(SAMPLE).unwrap();
            assert!(VerifiedTrial::from_reading(rule(), Parsed::Offline).is_err());
            let Parsed::Battery(mut missing) = exact_battery(9, None, None) else { unreachable!() };
            missing.percent = None;
            assert!(VerifiedTrial::from_reading(rule(), Parsed::Battery(missing)).is_err());
        });
    }
}
