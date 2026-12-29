use super::*;
use crate::{backends::readonly_table::templates, capture, mcp_access, win32};

type Result<T> = std::result::Result<T, &'static str>;

fn selected(all: &[HidInterface], vid: u16, pid: u16) -> Result<&HidInterface> {
    let mut matches = all
        .iter()
        .filter(|i| (i.vendor_id, i.product_id) == (vid, pid) && templates::allows_mcp_query(i));
    let one = matches.next().ok_or("No supported interface")?;
    if matches.next().is_some() {
        return Err("More than one matching interface");
    }
    Ok(one)
}

fn confirm(i: &HidInterface, step: Option<usize>) -> bool {
    let action = match step {
        Some(n) => {
            let (zh, en) = capture::STEPS[n];
            format!("采集一步 · {zh} / Capture one step · {en}\n仅返回电量与传输计数，原始帧随后清除。\nOnly battery and counts are shared. Raw frames are discarded.")
        }
        None => "向客户端返回电量与充电状态。\nShare battery and charging status with the client."
            .into(),
    };
    let msg = format!("{:04X}:{:04X} · {:04X}:{:04X}\n\n{action}\n\n允许 MCP 客户端执行一次电量查询吗？可能唤醒设备。\nAllow one battery query? This may wake the device.",
        i.vendor_id, i.product_id, i.usage_page, i.usage);
    let title = win32::to_wide("X-Battery · MCP");
    let body = win32::to_wide(&msg);
    // Owned UTF-16 buffers outlive the modal call. Yes/No, default No.
    unsafe { win32::MessageBoxW(std::ptr::null_mut(), body.as_ptr(), title.as_ptr(), 0x124) == 6 }
}

pub(super) fn request(
    vid: u16,
    pid: u16,
    step: Option<usize>,
    scan: impl FnOnce() -> std::result::Result<Vec<HidInterface>, String>,
) -> Result<Value> {
    let all = scan().map_err(|_| "HID enumeration failed")?;
    let first = selected(&all, vid, pid)?;
    authorize(first, step, confirm, mcp_access::enabled, inventory, read)
}

fn authorize(
    first: &HidInterface,
    step: Option<usize>,
    consent: impl FnOnce(&HidInterface, Option<usize>) -> bool,
    enabled: impl Fn() -> bool,
    rescan: impl FnOnce() -> std::result::Result<Vec<HidInterface>, String>,
    query: impl FnOnce(&HidInterface, Option<usize>) -> Result<Value>,
) -> Result<Value> {
    if !consent(first, step) || !enabled() {
        return Err("Permission denied");
    }
    let all = rescan().map_err(|_| "HID enumeration failed")?;
    let now = selected(&all, first.vendor_id, first.product_id)?;
    if !first.path.eq_ignore_ascii_case(&now.path)
        || first.serial != now.serial
        || first.product != now.product
        || first.feature_len != now.feature_len
        || first.usage_page != now.usage_page
        || first.usage != now.usage
        || !enabled()
    {
        return Err("Target or permission changed");
    }
    let response = query(now, step)?;
    if !enabled() {
        return Err("Permission revoked");
    }
    Ok(response)
}

fn read(i: &HidInterface, step: Option<usize>) -> Result<Value> {
    if let Some(n) = step {
        capture::start(i).map_err(|_| "Capture unavailable")?;
        if n != 0 {
            capture::mark(n);
        }
    }
    let result = templates::mcp_battery(i);
    let counts = step.map(|n| {
        capture::stop();
        let s = capture::status();
        capture::clear();
        json!({"step":n,"transfers":s.frames,"with_data":s.data_frames})
    });
    let mut report = json!({"vid":i.vendor_id,"pid":i.product_id});
    match result {
        Ok(b) => {
            report["percent"] = json!(b.percent);
            report["charging"] = json!(b.charging);
        }
        Err(e) if counts.is_none() => return Err(e),
        Err(_) => report["unavailable"] = json!(true),
    }
    if let Some(c) = counts {
        report["capture"] = c;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> HidInterface {
        HidInterface {
            vendor_id: 0x3537,
            product_id: 0x2106,
            usage_page: 0xff02,
            usage: 2,
            input_len: 17,
            output_len: 17,
            feature_len: 0,
            path: "path".into(),
            product: "private".into(),
            serial: "serial".into(),
        }
    }
    #[test]
    fn only_one_exact_builtin_can_be_selected() {
        let i = fixture();
        let pick = |all: &[HidInterface]| selected(all, 0x3537, 0x2106).is_ok();
        assert!(pick(std::slice::from_ref(&i)));
        assert!(!pick(&[i.clone(), i.clone()]));
        assert!(!pick(&[HidInterface {
            input_len: 16,
            ..i.clone()
        }]));
        assert!(!pick(&[HidInterface {
            usage: 3,
            ..i.clone()
        }]));
        assert!(!pick(&[HidInterface {
            product_id: 0xffff,
            ..i
        }]));
    }
    #[test]
    fn cancellation_replacement_and_revocation_block_access() {
        let i = fixture();
        let never = |_: &HidInterface, _| -> Result<Value> { panic!("unexpected hardware access") };
        assert!(authorize(&i, None, |_, _| false, || true, || panic!(), never).is_err());
        assert!(authorize(&i, Some(1), |_, _| true, || false, || panic!(), never).is_err());
        assert!(authorize(
            &i,
            None,
            |_, _| true,
            || true,
            || Ok(vec![HidInterface {
                serial: "other".into(),
                ..i.clone()
            }]),
            never
        )
        .is_err());
        let ok = authorize(
            &i,
            Some(2),
            |_, _| true,
            || true,
            || Ok(vec![i.clone()]),
            |_, n| Ok(json!({"step":n})),
        )
        .unwrap();
        assert_eq!(ok, json!({"step":2}));
    }
}
