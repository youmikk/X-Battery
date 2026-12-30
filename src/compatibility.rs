//! Hardware-free behaviour snapshots. The release baseline lives outside the
//! driver fixtures, so editing a parser and its own tests cannot silently bless it.
use crate::backends::{self, status::Status, Snapshot};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub(crate) fn reading(sample: Option<Snapshot>) -> Value {
    let Some(s) = sample else { return Value::Null };
    json!({
        "name": s.target.name, "verified": s.target.verified_identity,
        "connected": s.connected,
        "percent": s.battery.as_ref().and_then(|b| b.percent),
        "charging": s.battery.as_ref().and_then(|b| b.charging),
        "dpi": s.dpi.current, "stage": s.dpi.active_stage, "rate": s.polling_rate.current,
        "writes": {
            "dpi": s.dpi.writable, "switch": s.dpi.stage_writable, "edit": s.dpi.stage_editable,
            "rate": s.polling_rate.writable, "sensor": s.sensor_mode.writable,
        }
    })
}

fn sleep_and_wake() -> Value {
    let start = Instant::now();
    let ttl = Duration::from_secs(10);
    let mut status = Status::default();
    let mut events = Vec::new();
    for (second, measured, percent) in [
        (0, 0, Some(83)),
        (4, 4, None),
        (10, 10, None),
        (11, 11, Some(75)),
        (12, 0, Some(83)),
    ] {
        let battery = percent.map(|percent| crate::device::Battery {
            percent: Some(percent),
            charging: None,
            approximate: false,
            level: None,
            estimated_percent: None,
            voltage_mv: None,
        });
        status.observe_sample(
            percent.map(|_| true),
            battery.as_ref(),
            Some(start + Duration::from_secs(measured)),
            start + Duration::from_secs(second),
            ttl,
        );
        events.push(json!({
            "at":second, "connected":status.connected, "quality":format!("{:?}",status.quality),
            "stored":status.battery.as_ref().and_then(|b|b.percent),
            "measured": status.measured_at.map(|at| at.duration_since(start).as_secs())
        }));
    }
    Value::Array(events)
}

fn changes(path: &str, old: &Value, new: &Value, out: &mut Vec<String>) {
    if old == new {
        return;
    }
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => {
            for k in a
                .keys()
                .chain(b.keys())
                .collect::<std::collections::BTreeSet<_>>()
            {
                let field = format!("{path}/{k}");
                match (a.get(k), b.get(k)) {
                    (Some(x), Some(y)) => changes(&field, x, y, out),
                    (None, _) => out.push(format!("{field} added")),
                    _ => out.push(format!("{field} removed")),
                }
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                changes(&format!("{path}/{i}"), x, y, out);
            }
        }
        _ => out.push(format!("{path} {old} -> {new}")),
    }
}

fn baseline() -> Value {
    serde_json::from_str(include_str!("../tools/compatibility/v1.6.0.json")).unwrap()
}

#[test]
fn compatibility_diff_flags_lost_match_and_new_write_permission() {
    let old = baseline();
    let mut new = old.clone();
    new["M350/passive"]["matches"] = json!(0);
    new["K99/identity"]["result"]["writes"]["dpi"] = json!(true);
    let mut diff = Vec::new();
    changes("", &old, &new, &mut diff);
    assert_eq!(
        diff,
        [
            "/K99/identity/result/writes/dpi false -> true",
            "/M350/passive/matches 1 -> 0",
        ]
    );
}

#[test]
fn release_161_replay() {
    let expected = serde_json::from_str(include_str!("../tools/compatibility/v1.6.1.json")).unwrap();
    let current = json!({
        "VT1PRO/busy-late-block": backends::rapoo_legacy::replay_vt1(),
        "ATK8KNANO/battery-only": backends::atk_nano::tests::replay_nano_8k(),
        "CompX17/echo-then-zero": backends::readonly_table::replay_compx17_echo(),
    });
    let mut diff = Vec::new();
    changes("", &expected, &current, &mut diff);
    assert!(diff.is_empty(), "v1.6.1 -> candidate\n{}", diff.join("\n"));
}

#[test]
fn release_replay() {
    use backends::{aula_f108, keyboard20, rapoo_vt3pro, rog_keyboard};
    let cases = [
        ("M350/passive", rapoo_vt3pro::tests::replay(true)),
        ("VT9Pro/late-then-busy", rapoo_vt3pro::tests::replay(false)),
        ("K99/identity", keyboard20::tests::replay(true, false)),
        ("K99/unknown-model", keyboard20::tests::replay(true, true)),
        ("G98Pro/identity", keyboard20::tests::replay(false, false)),
        (
            "G98Pro/pairing-changed",
            keyboard20::tests::replay(false, true),
        ),
        ("GANSS/FF60-vs-FFB5", aula_f108::tests::replay()),
        ("OMNI/two-slots", rog_keyboard::tests::replay(false)),
        ("OMNI/pairing-changed", rog_keyboard::tests::replay(true)),
        ("Status/sleep-wake-late", sleep_and_wake()),
    ];
    let current = Value::Object(
        cases
            .into_iter()
            .map(|(name, row)| (name.to_string(), row))
            .collect(),
    );
    let expected = baseline();
    if current != expected {
        let output = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        std::fs::create_dir_all(&output).unwrap();
        std::fs::write(
            output.join("replay-current.json"),
            serde_json::to_string_pretty(&current).unwrap() + "\n",
        )
        .unwrap();
        let mut diff = Vec::new();
        changes("", &expected, &current, &mut diff);
        panic!(
            "v1.6.0 -> candidate (target/replay-current.json)\n{}",
            diff.join("\n")
        );
    }
}
