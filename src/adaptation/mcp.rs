//! Local stdio transport. Hardware queries require native per-call consent.
mod live;
use crate::diagnostics::device::{inventory, InterfaceInfo};
use crate::hid::HidInterface;
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};

const MAX_LINE: u64 = 65536;
const NAME: &str = "inspect_hid";
const LOOKUP: &str = "lookup_template";
const REPLAY: &str = "replay_battery";
const PROBE: &str = "query_battery";
const CAPTURE: &str = "capture_battery";
const VERSION: &str = "2025-06-18";

#[derive(Default, PartialEq)]
enum Stage {
    #[default]
    New,
    Initializing,
    Ready,
}

fn tools() -> Value {
    let id = json!({"type":"string","pattern":"^[0-9a-fA-F]{4}$"});
    let ids = json!({"type":"object","properties":{"vid":id,"pid":id},"required":["vid","pid"],"additionalProperties":false});
    let annotations = json!({"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false});
    json!([
        {"name":NAME,"description":"Inspect numeric HID interface metadata for a user-selected VID and PID. No queries, capture or settings.","inputSchema":ids,"annotations":annotations},
        {"name":LOOKUP,"description":"Look up a VID and PID in the compiled brand templates offline. No device scan. An unknown template can still have a dedicated driver.","inputSchema":ids,"annotations":annotations},
        {"name":REPLAY,"description":"Offline only. Decode one user-provided hex report using an inline passive trial template for a new PID. Does not open files or devices.",
         "inputSchema":{"type":"object","properties":{"template":{"type":"object","description":"One passive trial JSON document, schema 1 or 2."},"frame":{"type":"string","maxLength":12288}},
            "required":["template","frame"],"additionalProperties":false},"annotations":annotations},
        {"name":PROBE,"description":"Ask the device owner locally before one fixed battery query on a unique built-in CompX17 interface. May wake the device.","inputSchema":ids},
        {"name":CAPTURE,"description":"Request one locally confirmed guided CompX17 battery sample. Return only battery and transfer counts. Raw data is discarded.",
         "inputSchema":{"type":"object","properties":{"vid":id,"pid":id,"step":{"type":"integer","minimum":0,"maximum":4,"description":"0 normal, 1 charging, 2 unplugged, 3 off, 4 reconnected"}},"required":["vid","pid","step"],"additionalProperties":false}}
    ])
}

fn lookup(vid: u16, pid: u16) -> Value {
    static INDEX: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let index = INDEX.get_or_init(|| {
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/device-index.json")))
            .expect("generated device index")
    });
    let key = format!("{vid:04X}:{pid:04X}");
    json!({"id":key,"template":index.get(&key)})
}

fn tool_result(result: Result<Value, &str>) -> Value {
    let failed = result.is_err();
    let text = result.map(|v| v.to_string()).unwrap_or_else(str::to_owned);
    json!({"isError":failed,"content":[{"type":"text","text":text}]})
}

fn hex_id(value: &Value) -> Option<u16> {
    let s = value.as_str()?;
    if s.len() != 4 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(s, 16).ok()
}

fn inspect(interfaces: &[HidInterface], vid: u16, pid: u16) -> Value {
    let mut matching = interfaces
        .iter()
        .filter(|h| h.vendor_id == vid && h.product_id == pid);
    let items: Vec<_> = matching
        .by_ref()
        .take(64)
        .map(InterfaceInfo::from)
        .collect();
    json!({"interfaces":items,"truncated":matching.next().is_some()})
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn dispatch(
    stage: &mut Stage,
    req: Value,
    scan: impl FnOnce() -> Result<Vec<HidInterface>, String>,
) -> Option<Value> {
    let id = &req["id"];
    let invalid = || Some(error(id, -32602, "Invalid parameters"));
    let method = req["method"].as_str();
    if req["jsonrpc"] != "2.0" || method.is_none() {
        return Some(error(&Value::Null, -32600, "Invalid request"));
    }
    if req.get("id").is_none() {
        if method == Some("notifications/initialized") && *stage == Stage::Initializing {
            *stage = Stage::Ready;
        }
        return None;
    }
    if !id.is_string() && !id.is_i64() && !id.is_u64() {
        return Some(error(&Value::Null, -32600, "Invalid request id"));
    }
    let params = &req["params"];
    let result = match method? {
        "initialize" if *stage == Stage::New => {
            if !params["protocolVersion"].is_string()
                || !params["capabilities"].is_object()
                || !params["clientInfo"].is_object()
            {
                return invalid();
            }
            *stage = Stage::Initializing;
            json!({"protocolVersion":VERSION,"capabilities":{"tools":{"listChanged":false}},
                "serverInfo":{"name":"x-battery-adapt","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        _ if *stage != Stage::Ready => return Some(error(id, -32002, "Not initialized")),
        "tools/list" => json!({"tools":tools()}),
        "tools/call" => {
            let args = &params["arguments"];
            let name = params["name"].as_str();
            let count = if name == Some(CAPTURE) { 3 } else { 2 };
            if args.as_object().is_none_or(|a| a.len() != count) {
                return invalid();
            }
            match name {
                Some(REPLAY) => {
                    let Some(frame) = args["frame"].as_str() else {
                        return invalid();
                    };
                    if frame.len() > 12288 || !args["template"].is_object() {
                        return invalid();
                    }
                    let data = args["template"].to_string();
                    tool_result(
                        super::templates::replay_sample(&data, frame)
                            .map_err(|_| "Invalid passive trial template or report"),
                    )
                }
                Some(name @ (NAME | LOOKUP | PROBE | CAPTURE)) => {
                    let (Some(vid), Some(pid)) = (hex_id(&args["vid"]), hex_id(&args["pid"]))
                    else {
                        return invalid();
                    };
                    if matches!(name, PROBE | CAPTURE) {
                        let step = if name == CAPTURE {
                            let Some(n) = args["step"]
                                .as_u64()
                                .filter(|n| *n < crate::capture::STEPS.len() as u64)
                            else {
                                return invalid();
                            };
                            Some(n as usize)
                        } else {
                            None
                        };
                        tool_result(live::request(vid, pid, step, scan))
                    } else if name == LOOKUP {
                        tool_result(Ok(lookup(vid, pid)))
                    } else {
                        tool_result(
                            scan()
                                .map(|i| inspect(&i, vid, pid))
                                .map_err(|_| "HID enumeration failed"),
                        )
                    }
                }
                _ => return invalid(),
            }
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

pub(super) fn serve() -> io::Result<()> {
    if !crate::mcp_access::enabled() {
        let _ = writeln!(io::stderr().lock(), "MCP 已关闭。请在设置 → 设备工具 → 开发者工具中开启。 / Enable MCP in Settings → Device tools → Developer tools.");
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut stage = Stage::New;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = (&mut input)
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(());
        }
        if n as u64 > MAX_LINE {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // Recheck after the blocking read. Revocation also applies to an idle client.
        if !crate::mcp_access::enabled() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let response = match serde_json::from_slice(&line) {
            Ok(request) => dispatch(&mut stage, request, inventory),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(response) = response {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(name: &str, args: Value) -> Value {
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})
    }
    #[test]
    fn offline_tools_never_scan_open_paths_or_echo_report_bytes() {
        let mut stage = Stage::Ready;
        let mut invoke = |name, args| {
            dispatch(&mut stage, call(name, args), || {
                panic!("offline tool enumerated devices")
            })
            .unwrap()
        };
        let found = invoke(LOOKUP, json!({"vid":"363c","pid":"ed00"}));
        let text = found["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("protocols/mice/ajazz.json"));
        assert!(text.contains("ajazz-hechi-363c"));
        let unknown = invoke(LOOKUP, json!({"vid":"FFFF","pid":"FFFF"}));
        let body: Value =
            serde_json::from_str(unknown["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert!(body["template"].is_null());
        let trial: Value =
            serde_json::from_str(include_str!("../../protocols/example-gm5-trial.json")).unwrap();
        let valid = invoke(
            REPLAY,
            json!({"template":trial,"frame":"09 43 00 00 00 00 00 00 00"}),
        );
        let value: Value =
            serde_json::from_str(valid["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(value["percent"], 67);
        let active: Value =
            serde_json::from_str(include_str!("../../protocols/example-query.json")).unwrap();
        for template in [trial, active] {
            let invalid = invoke(
                REPLAY,
                json!({"template":template,"frame":"private-report"}),
            );
            assert_eq!(invalid["result"]["isError"], true);
            assert!(!invalid.to_string().contains("private-report"));
        }
        for args in [
            json!({"template":"private-path","frame":"00"}),
            json!({"template":{},"frame":"00","probe":true}),
        ] {
            assert_eq!(invoke(REPLAY, args)["error"]["code"], -32602);
        }
    }
    #[test]
    fn no_implicit_scan_or_arbitrary_commands() {
        let mut stage = Stage::New;
        let args = json!({"vid":"24AE","pid":"187b"});
        let never = || panic!("unexpected device access");
        assert!(
            dispatch(&mut stage, call(NAME, args.clone()), never).unwrap()["error"].is_object()
        );
        let init = json!({"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":VERSION,"clientInfo":{},"capabilities":{}}});
        assert_eq!(
            dispatch(&mut stage, init, never).unwrap()["result"]["protocolVersion"],
            VERSION
        );
        assert!(dispatch(
            &mut stage,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            never
        )
        .is_none());
        for invalid in [
            call("raw", args),
            call(NAME, json!({})),
            call(NAME, json!({"vid":"+123","pid":"9999"})),
            call(NAME, json!({"vid":"24AE","pid":"187B","probe":true})),
            call(PROBE, json!({"vid":"3537","pid":"2106","confirmed":true})),
            call(CAPTURE, json!({"vid":"3537","pid":"2106","step":5})),
            call(CAPTURE, json!({"vid":"3537","pid":"2106","frame":"00"})),
        ] {
            assert_eq!(
                dispatch(&mut stage, invalid, never).unwrap()["error"]["code"],
                -32602
            );
        }
    }

    #[test]
    fn selected_metadata_only_and_errors_are_redacted() {
        let hid = HidInterface {
            vendor_id: 0x24ae,
            product_id: 0x187b,
            usage_page: 0xff00,
            usage: 14,
            input_len: 32,
            output_len: 32,
            feature_len: 0,
            path: "private-path".into(),
            product: "private-name".into(),
            serial: "private-serial".into(),
        };
        let req = call(NAME, json!({"vid":"24AE","pid":"187b"}));
        let mut stage = Stage::Ready;
        let reply = dispatch(&mut stage, req.clone(), || {
            Ok(vec![
                hid.clone(),
                HidInterface {
                    product_id: 2,
                    ..hid
                },
            ])
        })
        .unwrap();
        assert!(!reply.to_string().contains("private"));
        let data: Value =
            serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(data["interfaces"].as_array().unwrap().len(), 1);
        assert_eq!(data["interfaces"][0]["capture_eligible"], true);
        let failed = dispatch(&mut stage, req, || Err("private-path".into())).unwrap();
        assert!(!failed.to_string().contains("private"));
        assert_eq!(failed["result"]["isError"], true);
    }
}
