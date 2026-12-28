//! 适配报告使用白名单字段重新生成，不复制用户日志、路径或配置。
use std::fmt::Write;
pub mod client;
pub mod software;
pub mod inventory;

pub fn with_inventory(summary: &str, inventory: &str) -> String {
    const LIMIT: usize = 20 * 1024;
    const TRUNCATED: &str = "\nDiagnostic summary truncated to fit the report.\n";
    let available = LIMIT.saturating_sub(inventory.len() + TRUNCATED.len() + 1);
    let mut output = String::new();
    for line in summary.split_inclusive('\n') {
        if output.len() + line.len() > available {
            output.push_str(TRUNCATED);
            break;
        }
        output.push_str(line);
    }
    output.push('\n');
    output.push_str(inventory);
    output
}

#[derive(Clone)]
pub struct Candidate {
    pub key: u64,
    pub interface: Option<crate::hid::HidInterface>,
    pub capture_interface: Option<crate::hid::HidInterface>,
    /// Display-only name; the report uses the original device name below.
    pub label: String,
    pub device: client::Device,
    pub battery: String,
    pub diagnostics: String,
}

impl Candidate {
    pub fn same_source(&self, other: &Self) -> bool {
        self.key == other.key && match (&self.interface, &other.interface) {
            (Some(first), Some(second)) => first.path.eq_ignore_ascii_case(&second.path),
            (None, None) => true,
            _ => false,
        }
    }

    pub fn unavailable(&self) -> Self {
        let mut candidate = self.clone();
        candidate.battery = "—".into();
        candidate.diagnostics = format!("App: X-Battery {}\nSystem: {}\nModel: {}\nCaptured at (Unix ms): {}\nSnapshot source: shared state; selected device unavailable\nConnected: false\nBattery: unknown\nCharging: unknown\nCurrent DPI: unknown\nPolling rate: unknown\n",
            crate::gui::APP_VERSION, system_version(), clean(&self.device.name), crate::diagnostics::unix_millis());
        if let Some(interface) = &self.interface {
            let _ = writeln!(candidate.diagnostics, "Last known interface (not currently observed)\nVID/PID: {:04X}:{:04X}\nUsage: {:04X}:{:04X}\nReport bytes (input/output/feature): {}/{}/{}",
                interface.vendor_id, interface.product_id, interface.usage_page, interface.usage,
                interface.input_len, interface.output_len, interface.feature_len);
        }
        candidate
    }

    /// 导出单行匿名全机型摘要（仅使用白名单字段，不含路径、序列号或用户自定义别名）。
    pub fn summary_line(&self) -> String {
        let field = |prefix: &str| {
            self.diagnostics
                .lines()
                .find_map(|line| line.strip_prefix(prefix))
                .map(clean)
                .filter(|v| !v.is_empty())
        };
        let model = clean(&self.device.name);
        let family = clean(&self.device.family);
        let conn = clean(&self.device.connection);
        let battery = clean(&self.battery);
        let reading = field("Reading: ").unwrap_or_else(|| "unknown".into());
        let connected = field("Connected: ").unwrap_or_else(|| "unknown".into());
        let provider = field("Provider: ").unwrap_or_else(|| "unknown".into());
        let mut line = format!(
            "device={:016x}; model=\"{}\"; type={}; connection={}; battery={}; reading={}; connected={}; provider={}",
            self.key, model, family, conn, battery, reading, connected, provider
        );
        if let Some(iface) = &self.interface {
            let _ = write!(
                line,
                "; VID/PID={:04X}:{:04X}; Usage={:04X}:{:04X}; bytes={}/{}/{}",
                iface.vendor_id,
                iface.product_id,
                iface.usage_page,
                iface.usage,
                iface.input_len,
                iface.output_len,
                iface.feature_len
            );
        }
        line.push('\n');
        line
    }
}

#[allow(clippy::too_many_arguments)]
pub fn candidate(label: String, reading: &crate::device::DeviceReading,
    interface: Option<&crate::hid::HidInterface>, backend: Option<crate::backends::BackendId>,
    address: Option<u8>, connection: &str, family: crate::device::DeviceFamily,
    measured: Option<std::time::Instant>, lifetime: std::time::Duration,
    dpi: &crate::device::Dpi, polling_rate: &crate::device::PollingRate) -> Candidate {
    let family = family_code(family);
    let name = clean(&reading.name);
    let mut diagnostics = format!("App: X-Battery {}\nSystem: {}\nModel: {}\nType: {}\nConnection: {}\nBattery: {}\nReading: {:?}\nConnected: {}\n",
        crate::gui::APP_VERSION, system_version(), name, family, clean(connection),
        reading.battery_text(true), reading.quality, reading.connected);
    let charging = if reading.connected && reading.quality == crate::device::ReadingQuality::Live {
        reading.battery.as_ref().and_then(|battery| battery.charging)
    } else { None };
    let _ = writeln!(diagnostics, "Snapshot source: shared state\nCharging: {}",
        match charging { Some(true) => "yes", Some(false) => "no", None => "unknown" });
    append_configuration(&mut diagnostics, dpi, polling_rate);
    if let Some(interface) = interface {
        let _ = writeln!(diagnostics, "VID/PID: {:04X}:{:04X}\nUsage: {:04X}:{:04X}\nReport bytes (input/output/feature): {}/{}/{}",
            interface.vendor_id, interface.product_id, interface.usage_page, interface.usage,
            interface.input_len, interface.output_len, interface.feature_len);
        if let Some(backend) = backend {
            let _ = writeln!(diagnostics, "Provider: {}", backend.name());
            diagnostics.push_str(&crate::backends::trace::render_selected(backend, interface, address));
        }
    }
    diagnostics.push_str(&crate::diagnostics::readings::report(reading, measured, lifetime));
    Candidate { key: crate::diagnostics::anonymous_id(&format!("{}:{backend:?}:{address:?}", reading.key)),
        label, battery: reading.battery_text(true), diagnostics,
        interface: interface.cloned(),
        capture_interface: interface.filter(|interface| crate::capture::eligible(interface)).cloned(),
        device: client::Device { name, family: family.into(), connection: connection.into(), brand: None, model: None } }
}

fn append_configuration(output: &mut String, dpi: &crate::device::Dpi, rate: &crate::device::PollingRate) {
    let value = |value: Option<u16>| value.map(|value| value.to_string()).unwrap_or_else(|| "unknown".into());
    let _ = writeln!(output, "Current DPI: {}\nCurrent DPI Y: {}\nDPI writable: {}",
        value(dpi.current), value(dpi.current_y), dpi.writable);
    let stages = dpi.stages.iter().take(16).map(|stage| match dpi.stage_y.get(&stage.index) {
        Some(y) => format!("{}:X{}/Y{y}", u16::from(stage.index) + 1, stage.value),
        None => format!("{}:{}", u16::from(stage.index) + 1, stage.value),
    }).collect::<Vec<_>>().join(", ");
    let _ = writeln!(output, "DPI stages: {}\nActive DPI stage: {}\nDPI profile: {}",
        if stages.is_empty() { "unknown" } else { &stages },
        value(dpi.active_stage.map(|index| u16::from(index) + 1)), value(dpi.profile));
    let _ = writeln!(output, "Polling rate: {}\nPolling rate choices: {}\nPolling rate writable: {}",
        rate.current.map(|hz| format!("{hz} Hz")).unwrap_or_else(|| "unknown".into()),
        if rate.values.is_empty() { "unknown".into() } else {
            rate.values.iter().take(32).map(u16::to_string).collect::<Vec<_>>().join(", ")
        }, rate.writable);
}

fn family_code(family: crate::device::DeviceFamily) -> &'static str {
    use crate::device::DeviceFamily::*;
    match family { Mouse => "mouse", Keyboard => "keyboard", Headset => "headset", Gamepad => "gamepad", Unknown => "other" }
}

/// Only the OS version is read; no computer, account or installation identifier.
pub fn system_version() -> String {
    #[repr(C)]
    struct Version { size: u32, major: u32, minor: u32, build: u32, platform: u32, service: [u16; 128] }
    unsafe {
        let module = crate::win32::GetModuleHandleW(crate::win32::to_wide("ntdll.dll").as_ptr());
        let address = crate::win32::GetProcAddress(module, c"RtlGetVersion".as_ptr().cast());
        if address.is_null() { return "Windows".into(); }
        let get: unsafe extern "system" fn(*mut Version) -> i32 = std::mem::transmute(address);
        let mut version: Version = std::mem::zeroed();
        version.size = std::mem::size_of::<Version>() as u32;
        if get(&mut version) != 0 { return "Windows".into(); }
        format!("Windows {}.{} build {}", version.major, version.minor, version.build)
    }
}

fn clean(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .take(96)
        .collect()
}

pub fn report(interfaces: &[crate::hid::HidInterface]) -> String {
    let mut report = format!(
        "X-Battery device compatibility report\nApp version: {}\n\n",
        crate::gui::APP_VERSION
    );
    let mut seen = std::collections::BTreeSet::new();
    for interface in interfaces {
        let identity = (
            interface.vendor_id,
            interface.product_id,
            interface.usage_page,
            interface.usage,
            interface.input_len,
            interface.output_len,
            interface.feature_len,
            interface.product.clone(),
        );
        if !seen.insert(identity) {
            continue;
        }
        let _ = writeln!(report, "Model: {}", clean(&interface.product));
        let _ = writeln!(
            report,
            "VID/PID: {:04X}:{:04X}",
            interface.vendor_id, interface.product_id
        );
        let _ = writeln!(
            report,
            "Usage page/usage: {:04X}:{:04X}",
            interface.usage_page, interface.usage
        );
        let _ = writeln!(
            report,
            "Input/output/feature bytes: {}/{}/{}\n",
            interface.input_len, interface.output_len, interface.feature_len
        );
        if seen.len() >= 64 {
            break;
        }
    }
    report
}

pub fn collect() -> Result<String, String> {
    let api = crate::win32::HidApi::load()?;
    let mut output = report(&crate::hid::enumerate_all_report(&api)?.interfaces);
    output.push_str(&super::backends::trace::render());
    Ok(output)
}

/// 独立诊断进程先查询再导出，摘要与读数来自同一次运行。
pub fn collect_probe() -> Result<String, String> {
    let api = crate::win32::HidApi::load()?;
    let interfaces = crate::hid::enumerate_all_report(&api)?.interfaces;
    let mut output = report(&interfaces);
    output.push_str("Read-only capability probe (no settings are changed)\n");
    for backend in std::iter::once(super::backends::BackendId::Rog)
        .chain(super::backends::ADDITIONAL_BACKENDS) {
        if backend == super::backends::BackendId::XInput {
            match super::backends::xinput::poll() {
                Ok(poll) if poll.snapshots.is_empty() => {
                    let outcome = if poll.present_channels.is_some_and(|channels| channels.is_empty()) {
                        "no-connected-slot"
                    } else { "query-failed" };
                    let _ = writeln!(output, "XInput: {outcome}");
                }
                Ok(poll) => for snapshot in poll.snapshots {
                    append_probe_result(&mut output, &snapshot.target, Some(&snapshot));
                },
                Err(_) => { let _ = writeln!(output, "XInput: query-failed"); }
            }
            continue;
        }
        if backend == super::backends::BackendId::Bluetooth {
            match super::backends::bluetooth::poll() {
                Ok(poll) if poll.snapshots.is_empty() => {
                    let outcome = if poll.present_channels.is_some_and(|channels| channels.is_empty()) {
                        "no-connected-device"
                    } else { "no-cached-battery" };
                    let _ = writeln!(output, "Bluetooth: {outcome}");
                }
                Ok(poll) => for snapshot in poll.snapshots {
                    append_probe_result(&mut output, &snapshot.target, Some(&snapshot));
                },
                Err(_) => { let _ = writeln!(output, "Bluetooth: query-failed"); }
            }
            continue;
        }
        let provider = super::backends::provider(backend);
        let Ok(targets) = provider.discover(&api, &interfaces) else {
            let _ = writeln!(output, "{}: discovery-failed", backend.name());
            continue;
        };
        if targets.is_empty() {
            let _ = writeln!(output, "{}: no-supported-interface", backend.name());
        }
        for target in targets.into_iter().take(64) {
            let reading = provider.read(&api, &target, true);
            append_probe_result(&mut output, &target, reading.as_ref().ok());
        }
    }
    output.push('\n');
    output.push_str(&super::backends::trace::render());
    Ok(output)
}

fn append_probe_result(output: &mut String, target: &super::backends::Target,
    reading: Option<&super::backends::Snapshot>) {
    let source = match &target.endpoint {
        super::backends::Endpoint::Hid(i) => format!("{:04X}:{:04X}", i.vendor_id, i.product_id),
        super::backends::Endpoint::XInput { slot, .. } => format!("slot={}", slot + 1),
    };
    let _ = writeln!(output, "{} {} result={}", target.backend.name(), source,
        match reading {
            Some(reading) if reading.connected && (reading.battery.is_some() || reading.dpi.current.is_some()
                || reading.polling_rate.current.is_some()) => "ok",
            Some(_) => "no-valid-reading",
            None => "read-failed",
        });
    if let Some(reading) = reading {
        let percent = reading.battery.as_ref().and_then(|battery| battery.display_percent())
            .map(|percent| percent.label(true)).unwrap_or_else(|| "unknown".into());
        let charging = match reading.battery.as_ref().and_then(|battery| battery.charging) {
            Some(true) => "yes", Some(false) => "no", None => "unknown",
        };
        let dpi = reading.dpi.current.map(|dpi| dpi.to_string()).unwrap_or_else(|| "unknown".into());
        let _ = writeln!(output, "Battery: {percent}; charging: {charging}; current DPI: {dpi}; DPI writable: {}",
            reading.dpi.writable);
        if let Some(battery) = &reading.battery {
            if let Some(level) = battery.level {
                let _ = writeln!(output, "Battery level: {level:?}; approximate: {}", battery.approximate);
            }
        }
        if let Some(y) = reading.dpi.current_y { let _ = writeln!(output, "Current DPI Y: {y}"); }
        let rate = reading.polling_rate.current.map(|hz| hz.to_string()).unwrap_or_else(|| "unknown".into());
        let _ = writeln!(output, "Polling rate: {rate} Hz; choices: {:?}; writable: {}",
            reading.polling_rate.values, reading.polling_rate.writable);
        if !reading.dpi.stages.is_empty() {
            let stages = reading.dpi.stages.iter().map(|stage| match reading.dpi.stage_y.get(&stage.index) {
                Some(y) => format!("{}:X{}/Y{y}",stage.index + 1,stage.value),
                None => format!("{}:{}",stage.index + 1,stage.value),
            })
                .collect::<Vec<_>>().join(", ");
            let active = reading.dpi.active_stage.map(|index| (index + 1).to_string()).unwrap_or_else(|| "unknown".into());
            let _ = writeln!(output, "Onboard DPI stages: {stages}; active stage: {active}; stage switching: {}",
                reading.dpi.stage_writable);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_keep_source_interfaces_independently_of_capture_eligibility() {
        let mut interface = crate::hid::HidInterface {
            path: "private-source-path".into(), serial: "private-serial".into(),
            vendor_id: 0x1234, product_id: 0x5678, usage_page: 1, usage: 2,
            input_len: 8, output_len: 0, feature_len: 8, product: "Factory mouse".into(),
        };
        let reading = crate::device::DeviceReading { name: "Factory mouse".into(), ..Default::default() };
        let make = |interface: Option<&crate::hid::HidInterface>| candidate("private-alias".into(), &reading,
            interface, None, None, "unknown", crate::device::DeviceFamily::Mouse, None,
            std::time::Duration::from_secs(120), &Default::default(), &Default::default());
        let standard = make(Some(&interface));
        assert_eq!(standard.interface.as_ref().unwrap().path, interface.path);
        assert!(standard.capture_interface.is_none());
        for private in [&interface.path, &interface.serial, &standard.label] {
            assert!(!standard.diagnostics.contains(private));
        }
        interface.usage_page = 0xff00;
        let vendor = make(Some(&interface));
        assert_eq!(vendor.capture_interface.as_ref().unwrap().path, interface.path);
        assert_eq!(vendor.interface.as_ref().unwrap().path, interface.path);
        let non_hid = make(None);
        assert!(non_hid.interface.is_none());
        assert!(non_hid.capture_interface.is_none());
    }

    #[test]
    fn candidate_snapshot_preserves_charging_configuration_and_last_known_identity() {
        let interface = crate::hid::HidInterface { path: "private-path".into(), serial: "private-serial".into(),
            vendor_id: 0x1234, product_id: 0x5678, usage_page: 0xff00, usage: 1,
            input_len: 64, output_len: 32, feature_len: 8, product: "Mouse".into() };
        let mut reading = crate::device::DeviceReading { key: "private-key".into(), name: "Mouse".into(), connected: true,
            battery: Some(crate::device::Battery { percent: Some(0), estimated_percent: None, charging: Some(false),
                voltage_mv: None, approximate: false, level: None }), ..Default::default() };
        let dpi = crate::device::Dpi { current: Some(800), current_y: Some(1600), active_stage: Some(1),
            stages: vec![crate::device::DpiStage { index: 1, value: 800 }],
            stage_y: [(1, 1600)].into(), profile: Some(2), writable: true, ..Default::default() };
        let rate = crate::device::PollingRate { current: Some(1000), values: vec![500, 1000], writable: true, ..Default::default() };
        let make = |reading: &crate::device::DeviceReading, slot, dpi: &crate::device::Dpi, rate: &crate::device::PollingRate|
            candidate("private-alias".into(), reading, Some(&interface), Some(crate::backends::BackendId::Logitech),
                Some(slot), "USB", crate::device::DeviceFamily::Mouse, Some(std::time::Instant::now()),
                std::time::Duration::from_secs(120), dpi, rate);
        let current = make(&reading, 1, &dpi, &rate);
        for field in ["Captured at (Unix ms):", "Battery: 0%", "Charging: no", "Current DPI: 800",
            "Current DPI Y: 1600", "DPI stages: 2:X800/Y1600", "Active DPI stage: 2", "DPI profile: 2",
            "Polling rate: 1000 Hz", "Polling rate choices: 500, 1000"] {
            assert!(current.diagnostics.contains(field), "{field}");
        }
        assert!(!current.same_source(&make(&reading, 2, &dpi, &rate)));
        let absent = current.unavailable();
        for field in ["Last known interface", "VID/PID: 1234:5678", "Usage: FF00:0001",
            "Report bytes (input/output/feature): 64/32/8", "Connected: false", "Charging: unknown"] {
            assert!(absent.diagnostics.contains(field), "{field}");
        }
        assert!(!absent.diagnostics.contains("Connected: true"));
        for private in ["private-key", "private-path", "private-serial", "private-alias"] {
            assert!(!current.diagnostics.contains(private));
            assert!(!absent.diagnostics.contains(private));
        }
        reading.battery.as_mut().unwrap().charging = Some(true);
        assert!(make(&reading, 1, &dpi, &rate).diagnostics.contains("Charging: yes"));
        reading.battery.as_mut().unwrap().charging = None;
        let unknown = make(&reading, 1, &Default::default(), &Default::default());
        for field in ["Charging: unknown", "Current DPI: unknown", "DPI stages: unknown", "Polling rate: unknown"] {
            assert!(unknown.diagnostics.contains(field));
        }
        reading.connected = false;
        reading.battery.as_mut().unwrap().charging = Some(true);
        assert!(make(&reading, 1, &dpi, &rate).diagnostics.contains("Charging: unknown"));
    }

    #[test]
    fn report_budget_preserves_inventory_and_marks_truncated_history() {
        let mut inventory = "HID interface inventory\n".to_string();
        inventory.extend(std::iter::repeat_n('x', 10 * 1024 - inventory.len()));
        inventory.push_str("\nBluetooth battery diagnostics\n");
        inventory.extend(std::iter::repeat_n('y', 14 * 1024 + 1 - inventory.len()));
        let summary = "battery state change\n".repeat(1500);
        let report = with_inventory(&summary, &inventory);
        assert!(report.len() <= 20 * 1024);
        assert!(report.contains("Diagnostic summary truncated"));
        assert!(report.ends_with(&inventory));
    }
    #[test]
    fn xinput_report_uses_slot_without_fabricated_usb_identity() {
        let target = crate::backends::xinput::target(1);
        let reading = crate::backends::Snapshot { target: target.clone(), battery: None,
            battery_at: None, battery_unavailable: true, connected: true,
            dpi: Default::default(), polling_rate: Default::default() ,
 sensor_mode: Default::default(),};
        let mut output = String::new();
        append_probe_result(&mut output, &target, Some(&reading));
        assert!(output.contains("XInput slot=2 result=no-valid-reading"));
        assert!(output.contains("Battery: unknown; charging: unknown"));
        assert!(!output.contains("0000:0000"));
        assert!(!output.contains(&target.key));
    }

    #[test]
    fn exported_report_never_contains_paths_or_serial_numbers() {
        let interface = crate::hid::HidInterface {
            path: "sensitive-interface-path".into(),
            serial: "private-device-serial".into(),
            vendor_id: 0x046d,
            product_id: 0xc52b,
            usage_page: 0xff00,
            usage: 1,
            input_len: 20,
            output_len: 20,
            feature_len: 0,
            product: "Test mouse\n\r".into(),
        };
        let result = report(&[interface]);
        assert!(!result.contains("sensitive-interface-path"));
        assert!(!result.contains("private-device-serial"));
        assert!(result.contains("046D:C52B"));
        assert!(result.contains("Model: Test mouse\n"));
    }

    #[test]
    fn probe_results_export_only_readings_and_protocol_identifiers() {
        let interface = crate::hid::HidInterface { path: "private-path".into(),
            serial: "private-serial".into(), product: "Factory model".into(),
            vendor_id: 0x258a, product_id: 0x024e, usage_page: 0xff02, usage: 1,
            input_len: 0, output_len: 0, feature_len: 520 };
        let mut target = super::super::backends::Target::new(super::super::backends::BackendId::Vgn, &interface, 0);
        target.name = "private-custom-name".into();
        let snapshot = super::super::backends::Snapshot { target: target.clone(),
            battery: Some(crate::device::Battery { estimated_percent: None, percent: Some(75), charging: None,
                voltage_mv: None, approximate: false, level: None }),
            dpi: crate::device::Dpi { current: Some(800),
                stages: vec![crate::device::DpiStage { index: 1, value: 800 },
                    crate::device::DpiStage { index: 4, value: 3200 }],
                active_stage: Some(1), profile: Some(1), stage_writable: true,
                ..Default::default() }, polling_rate: Default::default(), sensor_mode: Default::default(), connected: true, battery_unavailable: false, battery_at: Some(std::time::Instant::now()) };
        let mut output = String::new();
        append_probe_result(&mut output, &target, Some(&snapshot));
        assert!(output.contains("Battery: 75%; charging: unknown"));
        assert!(output.contains("2:800, 5:3200"));
        for private in ["private-path", "private-serial", "private-custom-name", &target.key] {
            assert!(!output.contains(private));
        }
        let coarse = super::super::backends::Snapshot {
            battery: Some(crate::device::Battery { estimated_percent: Some(50), percent: None, charging: Some(false),
                voltage_mv: None, approximate: true, level: Some(crate::device::BatteryLevel::Medium) }),
            ..snapshot.clone()
        };
        let mut output = String::new();
        append_probe_result(&mut output, &target, Some(&coarse));
        assert!(output.contains("Battery: ≈50%; charging: no"));
        assert!(output.contains("Battery level: Medium; approximate: true"));
        assert!(!output.contains("Battery: 50%"));
        let missing = super::super::backends::Snapshot { connected: false, battery: None, ..snapshot };
        let mut output = String::new();
        append_probe_result(&mut output, &target, Some(&missing));
        assert!(output.contains("result=no-valid-reading"));
    }
}
