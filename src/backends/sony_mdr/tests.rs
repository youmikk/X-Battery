use super::*;
use std::collections::VecDeque;

fn decode_wire(wire: &[u8]) -> Option<Frame> {
    let mut decoder = Decoder::default();
    wire.iter().find_map(|b| decoder.push(*b))
}

#[test]
fn captured_xm5_response_and_reserved_byte_roundtrips() {
    // Published complete WH-1000XM5 reply in BatteryHub PR #868.
    let wire = [0x3e, 0x0c, 1, 0, 0, 0, 4, 0x23, 0, 15, 0, 0x43, 0x3c];
    let frame = decode_wire(&wire).unwrap();
    assert_eq!(parse(&frame.payload, 0x23, 0).unwrap().main.percent, 15);
    assert_eq!(encode(0x0c, 0, &[0x10, 0]), [0x3e, 0x0c, 0, 0, 0, 0, 2, 0x10, 0, 0x1e, 0x3c]);
    for percent in 0..=100 {
        let payload = [0x11, 0, percent, 0];
        let encoded = encode(0x0c, 1, &payload);
        for split in 0..encoded.len() {
            let mut decoder = Decoder::default();
            assert!(encoded[..split].iter().all(|b| decoder.push(*b).is_none()));
            assert_eq!(encoded[split..].iter().find_map(|b| decoder.push(*b)).unwrap().payload, payload);
        }
    }
}

#[test]
fn corruption_short_overlong_invalid_escape_and_sequence_are_rejected() {
    let valid = encode(0x0c, 1, &[0x23, 0, 80, 0]);
    for length in 0..valid.len() { assert!(decode_wire(&valid[..length]).is_none()); }
    for index in 1..valid.len()-1 {
        let mut corrupt = valid.clone(); corrupt[index] ^= 0x80;
        assert!(decode_wire(&corrupt).is_none());
    }
    assert!(decode_wire(&encode(0x0c, 2, &[0x23, 0, 80, 0])).is_none());
    assert!(decode_wire(&encode(1, 0, &[0])).is_none());
    assert!(decode(&[0x3d, 0x20]).is_none());
    assert!(decode(&[0x3d]).is_none());
    let mut decoder = Decoder::default();
    decoder.push(0x3e);
    for _ in 0..100_000 { assert!(decoder.push(0x55).is_none()); }
    assert!(decoder.bytes.len() <= MAX_FRAME);
    assert!(valid.iter().find_map(|b| decoder.push(*b)).is_some());
}

#[test]
fn levels_preserve_zero_and_unknown_charge_without_inventing_full() {
    for percent in [0, 15, 100] { for charge in [0, 1, 2, 3, 0xff] {
        let r = parse(&[0x23, 0, percent, charge], 0x23, 0).unwrap();
        assert_eq!(r.main.percent, percent);
        assert_eq!(r.main.charging, match charge { 0 | 3 => Some(false), 1 => Some(true), _ => None });
    } }
    for p in [&[0x23, 0, 101, 0][..], &[0x23, 0, 50, 4], &[0x24, 0, 50, 0], &[0x23, 0, 50], &[0x23, 0, 50, 0, 0]] {
        assert!(parse(p, 0x23, 0).is_none());
    }
}

#[test]
fn earbuds_use_weaker_connected_side_and_validate_threshold_layout() {
    let r = parse(&[0x23, 1, 94, 0, 97, 1], 0x23, 1).unwrap();
    let parts = Sample { reading: r.clone(), measured_at: Instant::now() }.parts().unwrap();
    assert_eq!(parts.left.unwrap().percent, 94);
    assert_eq!(parts.right.unwrap().charging, Some(true));
    assert!(parts.case.is_none());
    assert!(sample_for_test(50, Instant::now()).parts().is_none());
    assert_eq!(r.main.percent, 94); assert_eq!(r.main.charging, Some(false));
    assert_eq!(r.right.unwrap().percent, 97);
    assert_eq!(parse(&[0x11, 1, 0, 0, 35, 1], 0x11, 1).unwrap().main.percent, 35);
    assert!(parse(&[0x11, 1, 0, 0, 255, 255], 0x11, 1).is_none());
    assert!(parse(&[0x23, 1, 101, 0, 35, 1], 0x23, 1).is_none());
    assert!(parse(&[0x23, 1, 80, 9, 35, 1], 0x23, 1).is_none());
    assert!(parse(&[0x23, 9, 80, 0, 35, 1, 20], 0x23, 9).is_none());
    assert_eq!(parse(&[0x23, 9, 80, 0, 35, 1, 20, 20], 0x23, 9).unwrap().main.percent, 35);
    assert!(parse(&[0x23, 9, 80, 0, 35, 1, 101, 20], 0x23, 9).is_none());
}

#[test]
fn headbands_query_single_and_buds_query_sides_then_case() {
    for name in ["WH-1000XM3", "WH-1000XM4", "WH-1000XM5", "WH-1000XM6", "WI-C100", "MDR-XB950"] { assert!(!earbuds(name)); }
    for name in ["WF-1000XM4", "WF-1000XM5", "LinkBuds S", "Sony WF-C700N"] { assert!(earbuds(name)); }
    let mut sent = Vec::new();
    let single = query_with(|q, _, _| {
        sent.push(q.to_vec());
        if q == [0x22, 0] { Some(vec![0x23, 0, 15, 0]) } else { None }
    }, true, false).unwrap();
    assert_eq!(single.main.percent, 15);
    assert_eq!(sent, [vec![0, 0], vec![0x22, 0]]);
    let mut sent = Vec::new();
    let buds = query_with(|q, _, _| {
        sent.push(q.to_vec());
        match q { [0x22, 1] => Some(vec![0x23, 1, 94, 0, 97, 0]),
            [0x22, 2] => Some(vec![0x23, 2, 93, 0]), _ => None }
    }, true, true).unwrap();
    assert_eq!(buds.main.percent, 94); assert_eq!(buds.case.unwrap().percent, 93);
    assert_eq!(sent, [vec![0, 0], vec![0x22, 1], vec![0x22, 2]]);
    let mut sent = Vec::new();
    assert!(query_with(|q, _, _| { sent.push(q.to_vec()); None }, true, false).is_none());
    assert!(sent.iter().all(|q| matches!(q.as_slice(), [0, 0] | [0x22, 0 | 8] | [0x10, 0])));
}

struct FakeLink { inbound: VecDeque<Vec<u8>>, sent: Vec<Frame>, fail: bool }
impl Link for FakeLink {
    fn send_all(&mut self, bytes: &[u8], _: Instant) -> bool {
        self.sent.push(decode_wire(bytes).unwrap()); !self.fail
    }
    fn receive(&mut self, _: Instant) -> Option<Vec<u8>> { self.inbound.pop_front() }
}
fn session(chunks: Vec<Vec<u8>>) -> Session<FakeLink> {
    Session { link: FakeLink { inbound: chunks.into(), sent: vec![], fail: false },
        sequence: 0, decoder: Decoder::default(), end: Instant::now()+Duration::from_secs(10), healthy: true }
}

#[test]
fn session_handles_fragmentation_unrelated_frames_and_ack_after_reply() {
    let reply = encode(0x0c, 1, &[0x23, 0, 15, 0]);
    let mut s = session(vec![encode(0x0c, 0, &[0x24, 0, 80, 0]), reply[..4].to_vec(),
        [reply[4..].to_vec(), encode(1, 1, &[])].concat()]);
    assert_eq!(s.ask(&[0x22, 0], &[0x23, 0], 1000), Some(vec![0x23, 0, 15, 0]));
    assert_eq!(s.sequence, 1);
    assert_eq!(s.link.sent.iter().map(|f| (f.kind, f.sequence)).collect::<Vec<_>>(), [(0x0c, 0), (1, 1), (1, 0)]);
    s.link.inbound.push_back(encode(1, 0, &[]));
    assert_eq!(s.ask(&[0x22, 8], &[0x23, 8], 1000), None);
    assert_eq!(s.sequence, 0); assert!(s.healthy);
}

#[test]
fn send_failure_timeout_and_expired_deadline_cannot_start_another_query() {
    for fail in [false, true] {
        let mut s = session(vec![]); s.link.fail = fail;
        assert!(s.ask(&[0, 0], &[1], 1000).is_none());
        let count = s.link.sent.len();
        assert!(s.ask(&[0x22, 0], &[0x23, 0], 1000).is_none());
        assert_eq!(s.link.sent.len(), count);
    }
    let mut s = session(vec![]); s.end = Instant::now();
    assert!(s.ask(&[0, 0], &[1], 1000).is_none()); assert!(s.link.sent.is_empty());
}

#[test]
fn reply_before_ack_in_a_separate_chunk_does_not_guess_sequence() {
    let mut s = session(vec![encode(0x0c, 1, &[0x23, 0, 60, 0]), encode(1, 1, &[])]);
    assert!(s.ask(&[0x22, 0], &[0x23, 0], 1000).is_some());
    assert!(s.healthy); assert_eq!(s.sequence, 1);
    let mut missing = session(vec![encode(0x0c, 1, &[0x23, 0, 60, 0])]);
    assert!(missing.ask(&[0x22, 0], &[0x23, 0], 1000).is_some());
    assert!(!missing.healthy);
    let sent = missing.link.sent.len();
    assert!(missing.ask(&[0x22, 8], &[0x23, 8], 1000).is_none());
    assert_eq!(sent, missing.link.sent.len());
}

fn request(address: u64) -> Request { Request { address, services: SERVICES.to_vec(), earbuds: false } }
fn reading(percent: u8) -> Reading { parse(&[0x23, 0, percent, 0], 0x23, 0).unwrap() }

#[test]
fn workers_are_bounded_and_disconnect_invalidates_late_results() {
    let now = Instant::now();
    let mut cache = Cache::default();
    let requests: Vec<_> = (1..=40).map(request).collect();
    let jobs = cache.prepare(&requests, now);
    assert_eq!(jobs.len(), MAX_WORKERS); assert_eq!(cache.slots.len(), MAX_DEVICES);
    assert!(cache.prepare(&requests, now).is_empty());
    cache.prepare(&[], now);
    assert!(cache.outcomes(now).is_empty());
    cache.complete(1, jobs[0].1, Some(reading(80)), now);
    let new_job = cache.prepare(&[request(1)], now).pop().unwrap();
    cache.complete(2, jobs[1].1, Some(reading(30)), now);
    assert!(cache.outcomes(now)[&1].sample.is_none());
    cache.complete(1, new_job.1, Some(reading(60)), now);
    assert_eq!(cache.outcomes(now)[&1].sample.as_ref().unwrap().battery().percent, Some(60));
}

#[test]
fn retry_backoff_cached_age_and_identical_devices_remain_independent() {
    let now = Instant::now();
    let mut cache = Cache::default();
    let requests = [request(1), request(2)];
    let jobs = cache.prepare(&requests, now);
    for (r, token) in jobs { cache.complete(r.address, token, Some(reading(r.address as u8 * 20)), now); }
    assert!(cache.prepare(&requests, now+Duration::from_secs(299)).is_empty());
    for (r, token) in cache.prepare(&requests, now+Duration::from_secs(300)) {
        cache.complete(r.address, token, None, now+Duration::from_secs(301));
    }
    assert_eq!(cache.outcomes(now+Duration::from_secs(500))[&1].sample.as_ref().unwrap().measured_at, now);
    assert_eq!(cache.outcomes(now)[&2].sample.as_ref().unwrap().battery().percent, Some(40));
    assert!(cache.outcomes(now+SAMPLE_LIFETIME)[&1].sample.is_none());
    assert_eq!([delay(0).as_secs(), delay(1).as_secs(), delay(2).as_secs(), delay(9).as_secs()], [300,300,600,1800]);
}

#[test]
fn reconnect_rejects_the_previous_generation_and_slot_limit_holds_when_order_changes() {
    let now = Instant::now(); let mut cache = Cache::default();
    let old = cache.prepare(&[request(1)], now).pop().unwrap();
    cache.prepare(&[], now);
    assert!(cache.prepare(&[request(1)], now).is_empty()); // old socket still closing
    cache.complete(1, old.1, Some(reading(90)), now);
    assert!(cache.outcomes(now)[&1].sample.is_none());
    let current = cache.prepare(&[request(1)], now).pop().unwrap();
    cache.complete(1, old.1, Some(reading(99)), now); // duplicate/late completion
    assert!(cache.outcomes(now)[&1].sample.is_none());
    assert_eq!(cache.active.len(), 1);
    cache.complete(1, current.1, Some(reading(20)), now);
    assert_eq!(cache.outcomes(now)[&1].sample.as_ref().unwrap().battery().percent, Some(20));
    cache.prepare(&(1..=40).map(request).collect::<Vec<_>>(), now);
    cache.prepare(&(1..=70).rev().map(request).collect::<Vec<_>>(), now);
    assert!(cache.slots.len() <= MAX_DEVICES);
}
