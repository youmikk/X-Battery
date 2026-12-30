//! Optional receiver data. No background downloads or installation on startup.
use super::*;
use crate::ui::feedback::text;

fn repository() -> Result<Repository<'static>, Error> {
    let mut repo = super::repository()?;
    repo.dir.push("batteryhub-v1");
    repo.channel = Channel::BatteryHub;
    Ok(repo)
}

fn current() -> &'static RwLock<Catalog> {
    static ACTIVE: OnceLock<RwLock<Catalog>> = OnceLock::new();
    ACTIVE.get_or_init(|| {
        RwLock::new(if cfg!(test) || crate::paths::in_adaptation() {
            Catalog::builtin(false)
        } else {
            repository()
                .map(|repo| repo.startup())
                .unwrap_or_else(|_| Catalog::builtin(true))
        })
    })
}

pub(super) fn snapshot() -> Catalog {
    current().read().unwrap_or_else(|p| p.into_inner()).clone()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Download,
    Check,
    Install,
    Later,
    Remove,
    Confirm,
    Cancel,
}

pub(super) fn execute(
    action: Action,
    candidate: Option<Candidate>,
    repo: &Repository,
    active: &RwLock<Catalog>,
    download: impl FnOnce() -> Result<Vec<u8>, Error>,
) -> Response {
    match action {
        Action::Download => {
            let bytes = download()?;
            let mut live = active.write().unwrap_or_else(|p| p.into_inner());
            *live = repo.install(&bytes, &live)?;
            Ok(Outcome::Installed)
        }
        Action::Check | Action::Install => update(candidate, repo, active, download),
        Action::Confirm => {
            let mut live = active.write().unwrap_or_else(|p| p.into_inner());
            repo.uninstall_extension()?;
            *live = Catalog::builtin(false);
            Ok(Outcome::Installed)
        }
        _ => Err(Error::Invalid),
    }
}

#[derive(Default)]
pub(crate) struct Extension {
    controller: Controller,
    confirm: bool,
    removing: bool,
}

pub(crate) struct View {
    pub description: String,
    pub primary: (&'static str, Option<Action>),
    pub secondary: Option<(&'static str, Action)>,
}

impl Extension {
    pub(crate) fn start(&mut self, action: Action) {
        use Action::*;
        if self.controller.pending.is_some() {
            return;
        }
        match action {
            Remove => {
                self.confirm = true;
                return;
            }
            Cancel => {
                self.confirm = false;
                return;
            }
            Later => {
                self.controller.discard();
                return;
            }
            Confirm if !self.confirm => return,
            _ => {}
        }
        self.confirm = false;
        self.removing = action == Confirm;
        if self.removing {
            self.controller.discard();
        }
        self.controller
            .start_with(action == Install, move |candidate| {
                execute(action, candidate, &repository()?, current(), || {
                    registry::download_for(Channel::BatteryHub).map(|(_, bytes)| bytes)
                })
            });
    }

    pub(crate) fn poll(&mut self) -> Option<bool> {
        let result = self.controller.poll()?;
        self.removing = false;
        Some(result)
    }

    pub(crate) fn view(&self) -> View {
        self.render(&snapshot())
    }

    fn render(&self, cat: &Catalog) -> View {
        use Action::*;
        let installed = cat.revision > BASE;
        let ctrl = &self.controller;
        let mut description = if installed {
            format!("BatteryHub · {} r{}", text("当前", "Current"), cat.revision)
        } else {
            text(
                "来自第三方开源项目 BatteryHub，提供更多设备支持",
                "Additional devices from the open-source BatteryHub project",
            )
            .to_string()
        };
        if self.confirm {
            return View {
                description: text(
                    "卸载 BatteryHub？保留设备适配库和本机规则。",
                    "Remove BatteryHub? Other libraries and local rules are kept.",
                )
                .into(),
                primary: (text("确认卸载", "Remove"), Some(Confirm)),
                secondary: Some((text("取消", "Cancel"), Cancel)),
            };
        }
        if ctrl.pending.is_some() {
            let label = if self.removing {
                text("卸载中…", "Removing…")
            } else if ctrl.installing || !installed {
                text("安装中…", "Installing…")
            } else {
                text("检查中…", "Checking…")
            };
            return View {
                description,
                primary: (label, None),
                secondary: None,
            };
        }
        if let Some(next) = &ctrl.candidate {
            return View {
                description: format!("{description} → r{}", next.revision),
                primary: (text("安装更新", "Install"), Some(Install)),
                secondary: Some((text("稍后", "Later"), Later)),
            };
        }
        let note = match ctrl.result {
            Some(Err(Error::Unpublished)) => {
                Some(text("扩展包尚未发布", "Extension not published yet"))
            }
            Some(Err(e)) => Some(e.label()),
            Some(Ok(false)) => Some(text("已是最新版本", "Up to date")),
            _ if cat.fallback => Some(text("本地包异常或不兼容", "Unavailable or incompatible")),
            _ => None,
        };
        if let Some(msg) = note {
            if !installed {
                description = "BatteryHub".into();
            }
            description.push_str(" · ");
            description.push_str(msg);
        }
        View {
            description,
            primary: if installed {
                (text("检查更新", "Check now"), Some(Check))
            } else {
                (text("下载安装", "Download"), Some(Download))
            },
            secondary: (installed || cat.fallback).then_some((text("卸载", "Remove"), Remove)),
        }
    }
}

pub(crate) fn verify_file(path: &str, previous: Option<&str>) -> Result<String, String> {
    let load = |file: &str| {
        let raw = storage::read_file(file.as_ref(), verify::LIMIT)?;
        verify::verify_for(
            &raw,
            verify::PUBLIC,
            crate::gui::APP_VERSION,
            Channel::BatteryHub,
        )
    };
    let cat = load(path).map_err(|e| e.label())?;
    if let Some(old) = previous {
        if cat.revision <= load(old).map_err(|e| e.label())?.revision {
            return Err("Expected a newer BatteryHub revision".into());
        }
    }
    Ok(format!(
        "Verified BatteryHub r{} ({} records)",
        cat.revision,
        cat.rules.count()
    ))
}

pub(crate) fn validate_file(path: &str) -> Result<String, String> {
    let raw = storage::read_file(path.as_ref(), PAYLOAD_LIMIT).map_err(|e| e.label())?;
    #[derive(Deserialize)]
    struct Header {
        revision: u32,
    }
    let revision = serde_json::from_slice::<Header>(&raw)
        .map_err(|e| e.to_string())?
        .revision;
    let rules = Rules::load_extension(
        std::str::from_utf8(&raw).map_err(|_| "Invalid UTF-8")?,
        revision,
    )?;
    Ok(format!(
        "Validated BatteryHub r{revision} ({} records)",
        rules.count()
    ))
}
