//! Opt-in, local stdio transport. No GUI, raw HID, network, file or shell tools.
use crate::diagnostics::device::{inventory, InterfaceInfo};
use crate::hid::HidInterface;
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};

const MAX_LINE: u64 = 65536;
const NAME: &str = "inspect_hid";
const VERSION: &str = "2025-06-18";

#[derive(Default, PartialEq)]
enum Stage {
    #[default]
    New,
    Initializing,
    Ready,
}

fn tool() -> Value {
    let id = json!({"type":"string","pattern":"^[0-9a-fA-F]{4}$"});
    json!({
        "name":NAME,
        "description":"Inspect numeric HID interface metadata for a user-selected VID and PID. Identical models may share IDs. No battery probe, capture or device settings.",
        "inputSchema":{"type":"object","properties":{"vid":id,"pid":id},
            "required":["vid","pid"],"additionalProperties":false},
        "annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false}
    })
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
        "tools/list" => json!({"tools":[tool()]}),
        "tools/call" => {
            let args = &params["arguments"];
            if params["name"] != NAME || args.as_object().is_none_or(|a| a.len() != 2) {
                return invalid();
            }
            let (Some(vid), Some(pid)) = (hex_id(&args["vid"]), hex_id(&args["pid"])) else {
                return invalid();
            };
            let (failed, text) = match scan() {
                Ok(interfaces) => (false, inspect(&interfaces, vid, pid).to_string()),
                Err(_) => (true, String::from("HID enumeration failed")),
            };
            json!({"isError":failed,"content":[{"type":"text","text":text}]})
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

pub(super) fn serve() -> io::Result<()> {
    if !crate::mcp_access::enabled() {
        eprintln!("MCP 已关闭。请在 X-Battery 设置 → 数据与存储中开启。 / Enable MCP in Settings → Data & storage.");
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
