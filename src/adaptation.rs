//! Optional console build. Do not dispatch normal UI, settings, update or raw commands.
use crate::backends::readonly_table::templates::{self, TrialMode};
use std::process::ExitCode;
mod mcp;

#[derive(Debug, PartialEq)]
enum Operation {
    Interactive,
    Version,
    Inventory,
    Probe,
    Mcp,
    Table,
    QueryTable,
    MergePack(String),
    ValidatePack(String),
    VerifyPack(String, Option<String>),
    CheckPack,
    Trial(String, TrialMode),
}

fn parse(args: &[String]) -> Option<Operation> {
    match args {
        [] => Some(Operation::Interactive),
        [cmd] if cmd == "version" => Some(Operation::Version),
        [cmd] if cmd == "mcp" => Some(Operation::Mcp),
        [cmd] if cmd == "template-table" => Some(Operation::Table),
        [cmd] if cmd == "query-table" => Some(Operation::QueryTable),
        [cmd, path] if cmd == "pack-merge" => Some(Operation::MergePack(path.clone())),
        [cmd, path] if cmd == "pack-validate" => Some(Operation::ValidatePack(path.clone())),
        [cmd] if cmd == "pack-check" => Some(Operation::CheckPack),
        [cmd, path] if cmd == "pack-verify" => Some(Operation::VerifyPack(path.clone(), None)),
        [cmd, path, flag, old] if cmd == "pack-verify" && flag == "--previous" => {
            Some(Operation::VerifyPack(path.clone(), Some(old.clone())))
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
    match output {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

pub(super) fn run(args: Vec<String>) -> ExitCode {
    match parse(&args) {
        Some(Operation::Table) => display(templates::table()),
        Some(Operation::QueryTable) => display(templates::query_table()),
        Some(Operation::MergePack(path)) => display(crate::device_pack::export_merged(&path)),
        Some(Operation::ValidatePack(path)) => display(crate::device_pack::validate_file(&path)),
        Some(Operation::CheckPack) => display(crate::device_pack::check_channel()),
        Some(Operation::VerifyPack(path, previous)) => {
            display(crate::device_pack::verify_file(&path, previous.as_deref()))
        }
        Some(Operation::Trial(path, mode)) => display(templates::run(&path, mode)),
        Some(Operation::Mcp) => match mcp::serve() {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        Some(Operation::Version) => {
            println!("X-Battery adaptation {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some(Operation::Inventory) => report(false),
        Some(Operation::Probe) => report(true),
        Some(Operation::Interactive) => {
            println!("X-Battery 设备适配测试版 · 仅在本机显示结果");
            println!("请先退出正式版。查询会访问所有已支持的设备，可能唤醒休眠设备。");
            loop {
                println!("输入 i 列出接口，p 查询电量和 DPI，回车退出。");
                let mut line = String::new();
                if std::io::stdin().read_line(&mut line).is_err() {
                    return ExitCode::FAILURE;
                }
                match line.trim() {
                    "p" => {
                        let _ = report(true);
                    }
                    "i" => {
                        let _ = report(false);
                    }
                    "" => return ExitCode::SUCCESS,
                    _ => continue,
                }
            }
        }
        None => {
            eprintln!("Usage: x-battery-adapt.exe [version | device-report [--probe] | mcp | pack-check | pack-merge NEW_FILE | pack-validate FILE | pack-verify FILE | template-table | query-table | template-check FILE | template-replay FILE HEX | template-try FILE --listen]");
            ExitCode::FAILURE
        }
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
        ] {
            assert_eq!(
                parse(&cmd.split_whitespace().map(String::from).collect::<Vec<_>>()),
                None
            );
        }
        assert_eq!(parse(&[]), Some(Operation::Interactive));
        assert_eq!(parse(&["device-report".into()]), Some(Operation::Inventory));
        assert_eq!(
            parse(&["device-report".into(), "--probe".into()]),
            Some(Operation::Probe)
        );
    }
}
