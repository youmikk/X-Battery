//! Explicit commands in the GUI executable. No arguments still launch the normal window.
use crate::backends::readonly_table::templates::{self, TrialMode};
use std::process::ExitCode;
mod mcp;

#[derive(Debug, PartialEq)]
enum Operation {
    Inventory,
    Probe,
    Mcp,
    Table,
    QueryTable,
    MergePack(String),
    ValidatePack(String),
    VerifyPack(String, Option<String>),
    CheckPack,
    VerifyHub(String, Option<String>),
    ValidateHub(String),
    ExportTrial(String, String),
    Trial(String, TrialMode),
}

fn parse(args: &[String]) -> Option<Operation> {
    match args {
        [cmd] if cmd == "mcp" => Some(Operation::Mcp),
        [cmd] if cmd == "template-table" => Some(Operation::Table),
        [cmd] if cmd == "query-table" => Some(Operation::QueryTable),
        [cmd, path] if cmd == "pack-merge" => Some(Operation::MergePack(path.clone())),
        [cmd, path] if cmd == "pack-validate" => Some(Operation::ValidatePack(path.clone())),
        [cmd,path] if cmd == "pack-batteryhub-validate" => Some(Operation::ValidateHub(path.clone())),
        [cmd,path] if cmd == "pack-batteryhub-verify" => Some(Operation::VerifyHub(path.clone(),None)),
        [cmd,path,flag,old] if cmd == "pack-batteryhub-verify" && flag == "--previous" => Some(Operation::VerifyHub(path.clone(),Some(old.clone()))),
        [cmd] if cmd == "pack-check" => Some(Operation::CheckPack),
        [cmd, path] if cmd == "pack-verify" => Some(Operation::VerifyPack(path.clone(), None)),
        [cmd, path, flag, old] if cmd == "pack-verify" && flag == "--previous" => {
            Some(Operation::VerifyPack(path.clone(), Some(old.clone())))
        }
        [cmd, id, path] if cmd == "template-export" && !path.starts_with("--") => {
            Some(Operation::ExportTrial(id.clone(), path.clone()))
        }
        [cmd, path] if cmd == "template-check" => {
            Some(Operation::Trial(path.clone(), TrialMode::Check))
        }
        [cmd, path, hex] if cmd == "template-replay" => Some(Operation::Trial(
            path.clone(),
            TrialMode::Replay(hex.clone()),
        )),
        [cmd, path, flag] if cmd == "template-try" && flag == "--listen" => {
            Some(Operation::Trial(path.clone(), TrialMode::Listen))
        }
        [cmd] if cmd == "device-report" => Some(Operation::Inventory),
        [cmd, flag] if cmd == "device-report" && flag == "--probe" => Some(Operation::Probe),
        _ => None,
    }
}

fn report(probe: bool) -> ExitCode {
    display(if probe {
        crate::diagnostics::device::collect_probe()
    } else {
        crate::diagnostics::device::collect()
    })
}

fn display(output: Result<String, String>) -> ExitCode {
    use std::io::Write;
    match output {
        Ok(text) => {
            // A Windows GUI executable can outlive its parent shell's pipe.
            let mut out = std::io::stdout().lock();
            match writeln!(out, "{text}").and_then(|_| out.flush()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            }
        }
        Err(message) => {
            let _ = writeln!(std::io::stderr().lock(), "{message}");
            ExitCode::FAILURE
        }
    }
}

pub(super) fn handles(args: &[String]) -> bool {
    args.first().is_some_and(|cmd| {
        matches!(cmd.as_str(), "mcp" | "device-report" | "query-table")
            || cmd.starts_with("pack-")
            || cmd.starts_with("template-")
    })
}

pub(super) fn run(args: &[String]) -> ExitCode {
    crate::paths::isolate_adaptation();
    match parse(args) {
        Some(Operation::Table) => display(templates::table()),
        Some(Operation::QueryTable) => display(templates::query_table()),
        Some(Operation::MergePack(path)) => display(crate::device_pack::export_merged(&path)),
        Some(Operation::ValidatePack(path)) => display(crate::device_pack::validate_file(&path)),
        Some(Operation::ValidateHub(path)) => display(crate::device_pack::extension::validate_file(&path)),
        Some(Operation::VerifyHub(path,previous)) => display(crate::device_pack::extension::verify_file(&path,previous.as_deref())),
        Some(Operation::CheckPack) => display(crate::device_pack::check_channel()),
        Some(Operation::VerifyPack(path, previous)) => {
            display(crate::device_pack::verify_file(&path, previous.as_deref()))
        }
        Some(Operation::Trial(path, mode)) => display(templates::run(&path, mode)),
        Some(Operation::ExportTrial(id, path)) => display(templates::TrialFile::export(&id, &path)),
        Some(Operation::Mcp) => match mcp::serve() {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        Some(Operation::Inventory) => report(false),
        Some(Operation::Probe) => report(true),
        None => display(Err("Invalid adaptation command. Run x-battery.exe --help.".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probe_requires_an_explicit_request_and_rejects_regular_commands() {
        for cmd in [
            "setdpi 1 800",
            "save",
            "raw A5 01",
            "device-report --probe --save",
            "--probe",
            "mcp --probe",
            "template-try file",
            "template-try file --write",
            "template-check file --listen",
            "template-export 24AE:1235 --listen",
            "template-export 24AE:1235 file --listen",
        ] {
            assert_eq!(
                parse(&cmd.split_whitespace().map(String::from).collect::<Vec<_>>()),
                None
            );
        }
        assert!(!handles(&[]));
        assert_eq!(parse(&[]), None);
        for arg in [
            "version",
            "--startup",
            "--help",
            "info",
            "setdpi",
            "devices",
        ] {
            assert!(!handles(&[arg.into()]));
        }
        for arg in [
            "mcp",
            "template-table",
            "query-table",
            "pack-check",
            "template-check",
            "pack-validate",
            "device-report",
        ] {
            assert!(handles(&[arg.into()]));
        }
        assert_eq!(parse(&["device-report".into()]), Some(Operation::Inventory));
        assert_eq!(
            parse(&["device-report".into(), "--probe".into()]),
            Some(Operation::Probe)
        );
    }
}
