//! Read only the GM3323D receiver, without taskbar/settings/network changes.
use batteryhub::{device::PollContext, drivers::attackshark, hid};

fn main() {
    if std::env::args().any(|a| a == "--trace") {
        // Only passive status collections; never capture mouse motion or keys.
        for c in hid::enum_hid().into_iter().filter(|c| c.vid == 0x1D57 && c.page() == 0x000A && c.in_len() == 5 && c.out_len() == 0 && c.feat_len() == 0) {
            println!("STATUS {:04X}:{:04X} product={:?}", c.vid, c.pid, hid::product_string(&c));
            let Some(d) = hid::HidDev::open_read_only(&c) else { continue };
            for i in 1..=8 {
                println!("frame={i} {:?}", d.read(3000).map(|r| r.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")));
            }
        }
        return;
    }
    let colls: Vec<_> = hid::enum_hid().into_iter().filter(|c| (c.vid, c.pid) == (0x1D57, 0xFA60)).collect();
    if colls.is_empty() {
        eprintln!("GM3323D receiver 1D57:FA60 not found");
        std::process::exit(1);
    }
    for c in &colls {
        println!("HID page={:04X} usage={:04X} input={} output={} feature={}", c.page(), c.usage(), c.in_len(), c.out_len(), c.feat_len());
    }
    for pass in 1..=3 {
        let started = std::time::Instant::now();
        let mut ctx = PollContext { colls: colls.clone(), ..Default::default() };
        attackshark::poll(&mut ctx);
        for s in &ctx.out {
            println!(
                "read={pass} name={} percent={} connected={} awaiting_report={} charging={} full={} measured_at={:?} elapsed_ms={}",
                s.name,
                s.percent,
                s.connected,
                s.awaiting_report,
                s.charging,
                s.full,
                s.measured_at,
                started.elapsed().as_millis()
            );
        }
        if !ctx.out.iter().any(|s| s.name == "AOC GM3323D" && s.percent >= 0 && s.connected && !s.awaiting_report) {
            eprintln!("No fresh GM3323D heartbeat; move the mouse and retry");
            std::process::exit(2);
        }
    }
}
