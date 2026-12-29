//! Shared, read-only diagnostics. Only explicit CLI probe mode can request live readings.
use crate::{backends, device_core::readings::ReadingInfo, hid::HidInterface};
use std::fmt::Write as _;

#[derive(Clone, Copy, serde::Serialize)]
pub(crate) struct InterfaceInfo {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub input: u16,
    pub output: u16,
    pub feature: u16,
    pub capture_eligible: bool,
}

impl From<&HidInterface> for InterfaceInfo {
    fn from(hid: &HidInterface) -> Self {
        Self {
            vid: hid.vendor_id,
            pid: hid.product_id,
            usage_page: hid.usage_page,
            usage: hid.usage,
            input: hid.input_len,
            output: hid.output_len,
            feature: hid.feature_len,
            capture_eligible: hid.usage_page >= 0xff00
                && [hid.input_len, hid.output_len, hid.feature_len]
                    .into_iter()
                    .any(|len| (2..=4096).contains(&len)),
        }
    }
}

pub(crate) fn inventory() -> Result<Vec<HidInterface>, String> {
    let api = crate::win32::HidApi::load()?;
    Ok(crate::hid::enumerate_all_report(&api)?.interfaces)
}

pub(crate) fn append_reading(output: &mut String, info: &ReadingInfo) {
    let _ = writeln!(
        output,
        "Battery source: {}\nReading status: {:?}",
        info.source.unwrap_or("unknown"),
        info.reason
    );
    if let Some(valid) = info.valid_for {
        let _ = writeln!(output, "Valid for (ms): {}", valid.as_millis());
    }
    append_parts(output, info.parts);
}

fn append_parts(output: &mut String, parts: Option<crate::device::HeadsetParts>) {
    if let Some(parts) = parts {
        for (name, part) in [
            ("left", parts.left),
            ("right", parts.right),
            ("case", parts.case),
        ] {
            if let Some(level) = part {
                let _ = writeln!(
                    output,
                    "Headset {name}: {}%; charging={}",
                    level.percent,
                    match level.charging {
                        Some(true) => "yes",
                        Some(false) => "no",
                        None => "unknown",
                    }
                );
            }
        }
    }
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
        let _ = writeln!(
            report,
            "Model: {}",
            interface
                .product
                .chars()
                .filter(|c| !c.is_control())
                .take(96)
                .collect::<String>()
        );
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
            "Input/output/feature bytes: {}/{}/{}",
            interface.input_len, interface.output_len, interface.feature_len
        );
        let _ = writeln!(
            report,
            "Guided capture eligible: {}\n",
            InterfaceInfo::from(interface).capture_eligible
        );
        if seen.len() >= 64 {
            break;
        }
    }
    report
}

pub fn collect() -> Result<String, String> {
    let mut output = report(&inventory()?);
    output.push_str(&backends::trace::render());
    Ok(output)
}

/// 独立诊断进程先查询再导出，摘要与读数来自同一次运行。
pub fn collect_probe() -> Result<String, String> {
    let api = crate::win32::HidApi::load()?;
    let interfaces = crate::hid::enumerate_all_report(&api)?.interfaces;
    let mut output = report(&interfaces);
    output.push_str("Read-only capability probe (no settings are changed)\n");
    for backend in std::iter::once(backends::BackendId::Rog).chain(backends::ADDITIONAL_BACKENDS) {
        if backend == backends::BackendId::XInput {
            match backends::xinput::poll() {
                Ok(poll) if poll.snapshots.is_empty() => {
                    let outcome = if poll
                        .present_channels
                        .is_some_and(|channels| channels.is_empty())
                    {
                        "no-connected-slot"
                    } else {
                        "query-failed"
                    };
                    let _ = writeln!(output, "XInput: {outcome}");
                }
                Ok(poll) => {
                    for snapshot in poll.snapshots {
                        append_probe_result(&mut output, &snapshot.target, Some(&snapshot));
                    }
                }
                Err(_) => {
                    let _ = writeln!(output, "XInput: query-failed");
                }
            }
            continue;
        }
        if backend == backends::BackendId::Bluetooth {
            match backends::bluetooth::poll() {
                Ok(poll) if poll.snapshots.is_empty() => {
                    let outcome = if poll
                        .present_channels
                        .is_some_and(|channels| channels.is_empty())
                    {
                        "no-connected-device"
                    } else {
                        "no-cached-battery"
                    };
                    let _ = writeln!(output, "Bluetooth: {outcome}");
                }
                Ok(poll) => {
                    for snapshot in poll.snapshots {
                        append_probe_result(&mut output, &snapshot.target, Some(&snapshot));
                        append_parts(
                            &mut output,
                            poll.headset_parts.get(&snapshot.target.key).copied(),
                        );
                    }
                }
                Err(_) => {
                    let _ = writeln!(output, "Bluetooth: query-failed");
                }
            }
            continue;
        }
        let provider = backends::provider(backend);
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
    output.push_str(&backends::trace::render());
    Ok(output)
}

pub(crate) fn append_probe_result(
    output: &mut String,
    target: &backends::Target,
    reading: Option<&backends::Snapshot>,
) {
    let source = match &target.endpoint {
        backends::Endpoint::XInput { slot, .. } => format!("slot={}", slot + 1),
        _ => target.hid().map(|i| format!("{:04X}:{:04X}", i.vendor_id, i.product_id)).unwrap_or_default(),
    };
    let _ = writeln!(
        output,
        "{} {} result={}",
        target.backend.name(),
        source,
        match reading {
            Some(reading)
                if reading.connected
                    && (reading.battery.is_some()
                        || reading.dpi.current.is_some()
                        || reading.polling_rate.current.is_some()) =>
                "ok",
            Some(_) => "no-valid-reading",
            None => "read-failed",
        }
    );
    if let Some(reading) = reading {
        let percent = reading
            .battery
            .as_ref()
            .and_then(|battery| battery.display_percent())
            .map(|percent| percent.label(true))
            .unwrap_or_else(|| "unknown".into());
        let charging = match reading
            .battery
            .as_ref()
            .and_then(|battery| battery.charging)
        {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        };
        let dpi = reading
            .dpi
            .current
            .map(|dpi| dpi.to_string())
            .unwrap_or_else(|| "unknown".into());
        let _ = writeln!(
            output,
            "Battery: {percent}; charging: {charging}; current DPI: {dpi}; DPI writable: {}",
            reading.dpi.writable
        );
        if let Some(battery) = &reading.battery {
            if let Some(level) = battery.level {
                let _ = writeln!(
                    output,
                    "Battery level: {level:?}; approximate: {}",
                    battery.approximate
                );
            }
        }
        if let Some(y) = reading.dpi.current_y {
            let _ = writeln!(output, "Current DPI Y: {y}");
        }
        let rate = reading
            .polling_rate
            .current
            .map(|hz| hz.to_string())
            .unwrap_or_else(|| "unknown".into());
        let _ = writeln!(
            output,
            "Polling rate: {rate} Hz; choices: {:?}; writable: {}",
            reading.polling_rate.values, reading.polling_rate.writable
        );
        if !reading.dpi.stages.is_empty() {
            let stages = reading
                .dpi
                .stages
                .iter()
                .map(|stage| match reading.dpi.stage_y.get(&stage.index) {
                    Some(y) => format!("{}:X{}/Y{y}", stage.index + 1, stage.value),
                    None => format!("{}:{}", stage.index + 1, stage.value),
                })
                .collect::<Vec<_>>()
                .join(", ");
            let active = reading
                .dpi
                .active_stage
                .map(|index| (index + 1).to_string())
                .unwrap_or_else(|| "unknown".into());
            let _ = writeln!(
                output,
                "Onboard DPI stages: {stages}; active stage: {active}; stage switching: {}",
                reading.dpi.stage_writable
            );
        }
    }
}
