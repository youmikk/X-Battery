//! Optional, signed additions to existing battery profiles. Never starts a timer or
//! a downloader at startup. Only a manual check contacts the distribution channel.
mod registry;
pub(crate) mod extension;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channel {
    Official,
    BatteryHub,
}
impl Channel {
    fn id(self) -> &'static str {
        match self {
            Self::Official => "x-battery.rapoo-passive",
            Self::BatteryHub => "x-battery.batteryhub",
        }
    }
}
mod storage;
#[cfg(test)]
mod tests;
mod verify;

use crate::backends::readonly_table::templates::Rules;
use serde::Deserialize;
use std::sync::{mpsc, Arc, OnceLock, RwLock};
use storage::Repository;

const BASE: u32 = 1;
pub(crate) const MERGED: &str = include_str!(concat!(env!("OUT_DIR"), "/device-channel.json"));
pub(crate) const PAYLOAD_LIMIT: usize = 1024 * 1024;
pub(crate) const MODEL_LIMIT: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Error {
    Network,
    Unpublished,
    Invalid,
    Signature,
    Incompatible,
    Conflict,
    Older,
    Disk,
}
impl Error {
    fn label(self) -> &'static str {
        use crate::ui::feedback::text;
        match self {
            Self::Network => text("无法连接，稍后重试", "Connection failed. Try again later"),
            Self::Unpublished => text("暂未发布设备包", "No pack published yet"),
            Self::Invalid => text("设备包校验失败", "Invalid device pack"),
            Self::Signature => text("签名无效，已拒绝", "Invalid signature"),
            Self::Incompatible => text("与当前软件版本不兼容", "Incompatible app version"),
            Self::Conflict => text("型号或协议冲突", "Conflicting device rules"),
            Self::Older => text("已拒绝旧版本", "Older revision rejected"),
            Self::Disk => text("无法读写本地设备库", "Cannot access local library"),
        }
    }
}

#[derive(Debug, Clone)]
struct Catalog {
    revision: u32,
    rules: Arc<Rules>,
    fallback: bool,
}
impl Catalog {
    fn builtin(fallback: bool) -> Self {
        Self {
            revision: BASE,
            rules: Arc::default(),
            fallback,
        }
    }
}

fn cache_path(
    root: &std::path::Path,
    identity: crate::autostart::AutoStartPath,
) -> Result<std::path::PathBuf, Error> {
    use crate::autostart::AutoStartPath;
    let flavor = match identity {
        AutoStartPath::WinRt => "msix",
        AutoStartPath::Registry => "portable",
        AutoStartPath::Unknown => return Err(Error::Disk),
    };
    Ok(root.join("device-packs-v2").join(flavor))
}

fn repository() -> Result<Repository<'static>, Error> {
    Ok(Repository {
        channel: Channel::Official,
        dir: cache_path(&crate::paths::cache_dir(), crate::autostart::detect_path())?,
        key: verify::PUBLIC,
        app: crate::gui::APP_VERSION,
    })
}
fn active() -> &'static RwLock<Catalog> {
    static CURRENT: OnceLock<RwLock<Catalog>> = OnceLock::new();
    CURRENT.get_or_init(|| {
        RwLock::new(if cfg!(test) || crate::paths::in_adaptation() {
            Catalog::builtin(false)
        } else {
            repository()
                .map(|repo| repo.startup())
                .unwrap_or_else(|_| Catalog::builtin(true))
        })
    })
}

fn snapshot() -> Catalog {
    active().read().unwrap_or_else(|p| p.into_inner()).clone()
}
pub(crate) fn extension_rules() -> Arc<Rules> {
    extension::snapshot().rules
}
pub(crate) fn rules() -> Arc<Rules> {
    snapshot().rules
}

pub(crate) fn export_merged(path: &str) -> Result<String, String> {
    use std::io::Write;
    // Export the same snapshot that was validated with the compiled profiles.
    let data = MERGED;
    let (revision, count) = Rules::validate_source(data)?;
    if (revision == BASE) != (count == 0) {
        return Err("Increment the channel revision before signing new models".into());
    }
    let mut f = std::fs::File::create_new(path).map_err(|e| e.to_string())?;
    f.write_all(data.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "Merged unsigned channel r{revision} ({count} additions)"
    ))
}

pub(crate) fn validate_file(path: &str) -> Result<String, String> {
    let bytes = storage::read_file(path.as_ref(), PAYLOAD_LIMIT).map_err(|e| e.label())?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "Invalid UTF-8")?;
    let (revision, count) = Rules::validate_source(text)?;
    if (revision == BASE) != (count == 0) {
        return Err("Only the empty baseline can use revision 1".into());
    }
    Ok(format!(
        "Validated unsigned data r{revision} ({count} devices), no installation or device access"
    ))
}

pub(crate) fn verify_file(path: &str, previous: Option<&str>) -> Result<String, String> {
    let bytes = storage::read_file(path.as_ref(), verify::LIMIT).map_err(|e| e.label())?;
    let cat =
        verify::verify(&bytes, verify::PUBLIC, crate::gui::APP_VERSION).map_err(|e| e.label())?;
    if let Some(previous) = previous {
        let raw = storage::read_file(previous.as_ref(), verify::LIMIT).map_err(|e| e.label())?;
        let old =
            verify::verify(&raw, verify::PUBLIC, crate::gui::APP_VERSION).map_err(|e| e.label())?;
        if cat.revision <= old.revision || !cat.rules.extends(&old.rules) {
            return Err("New revision must preserve every existing device".into());
        }
    }
    Ok(format!(
        "Verified revision {} ({} devices)",
        cat.revision,
        cat.rules.count()
    ))
}

pub(crate) fn check_channel() -> Result<String, String> {
    let (channel, bytes) = registry::download().map_err(|e| e.label())?;
    let cat =
        verify::verify(&bytes, verify::PUBLIC, crate::gui::APP_VERSION).map_err(|e| e.label())?;
    let digest = verify::hash(&bytes).map_err(|e| e.label())?;
    Ok(format!(
        "GHCR {channel} verified r{} ({} devices) sha256:{digest}",
        cat.revision,
        cat.rules.count()
    ))
}

struct Candidate {
    bytes: Vec<u8>,
    revision: u32,
    count: usize,
}
enum Outcome {
    Current,
    Ready(Candidate),
    Installed,
}
type Response = Result<Outcome, Error>;

fn check(bytes: Vec<u8>, repo: &Repository, live: &Catalog) -> Response {
    match repo.check(&bytes, live)? {
        Some(new) => Ok(Outcome::Ready(Candidate {
            bytes,
            revision: new.revision,
            count: new.rules.count(),
        })),
        None => Ok(Outcome::Current),
    }
}

fn run(candidate: Option<Candidate>) -> Response {
    let repo = repository()?;
    update(candidate, &repo, active(), || {
        registry::download().map(|(_, bytes)| bytes)
    })
}

fn update(
    candidate: Option<Candidate>,
    repo: &Repository,
    current: &RwLock<Catalog>,
    download: impl FnOnce() -> Result<Vec<u8>, Error>,
) -> Response {
    let live = || current.read().unwrap_or_else(|p| p.into_inner()).clone();
    if let Some(candidate) = candidate {
        let installed = repo.install(&candidate.bytes, &live())?;
        *current.write().unwrap_or_else(|p| p.into_inner()) = installed;
        Ok(Outcome::Installed)
    } else {
        let bytes = download()?;
        check(bytes, repo, &live())
    }
}

#[derive(Default)]
pub(crate) struct Controller {
    pending: Option<mpsc::Receiver<Response>>,
    candidate: Option<Candidate>,
    installing: bool,
    result: Option<Result<bool, Error>>,
}
impl Controller {
    pub(crate) fn discard(&mut self) {
        self.candidate = None;
    }

    pub(crate) fn start(&mut self, install: bool) {
        self.start_with(install, run);
    }

    fn start_with(
        &mut self,
        install: bool,
        operation: impl FnOnce(Option<Candidate>) -> Response + Send + 'static,
    ) {
        if self.pending.is_some() || self.candidate.is_some() != install {
            return;
        }
        let candidate = self.candidate.take();
        let (tx, rx) = mpsc::channel();
        self.installing = install;
        self.result = None;
        if std::thread::Builder::new()
            .name("device-pack".into())
            .spawn(move || {
                let _ = tx.send(operation(candidate));
            })
            .is_ok()
        {
            self.pending = Some(rx);
        } else {
            self.result = Some(Err(Error::Disk));
        }
    }

    // None means no repaint. Some(true) additionally requests a fresh discovery.
    pub(crate) fn poll(&mut self) -> Option<bool> {
        let reply = match self.pending.as_ref()?.try_recv() {
            Ok(value) => value,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err(Error::Disk),
        };
        self.pending = None;
        let installed = matches!(reply, Ok(Outcome::Installed));
        self.result = match reply {
            Ok(Outcome::Ready(candidate)) => {
                self.candidate = Some(candidate);
                None
            }
            Ok(_) => Some(Ok(installed)),
            Err(err) => Some(Err(err)),
        };
        Some(installed)
    }

    pub(crate) fn view(&self) -> (String, &'static str, Option<bool>) {
        use crate::ui::feedback::text;
        let cat = snapshot();
        let status = if cat.fallback {
            text("已回退", "Fallback")
        } else if cat.revision == BASE {
            text("内置", "Built-in")
        } else {
            text("当前", "Active")
        };
        let current = format!("{status} r{}", cat.revision);
        if self.pending.is_some() {
            return (
                current,
                if self.installing {
                    text("安装中…", "Installing…")
                } else {
                    text("检查中…", "Checking…")
                },
                None,
            );
        }
        if let Some(c) = &self.candidate {
            let info = if crate::i18n::english() {
                format!("{current} → r{} · {} devices", c.revision, c.count)
            } else {
                format!("{current} → r{} · 包含 {} 条适配", c.revision, c.count)
            };
            return (info, text("安装更新", "Install"), Some(true));
        }
        let note = match self.result {
            Some(Ok(true)) => text("已更新", "Updated"),
            Some(Ok(false)) => text("已是最新版本", "Up to date"),
            Some(Err(e)) => e.label(),
            None if cat.fallback => text("本地包异常或不兼容", "Pack unavailable or incompatible"),
            None => text("只读电量适配", "Read-only battery support"),
        };
        (
            format!("{current} · {note}"),
            text("检查更新", "Check now"),
            Some(false),
        )
    }
}
