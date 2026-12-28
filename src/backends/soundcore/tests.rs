use super::*;
use std::collections::VecDeque;

fn captured() -> Vec<u8> { include_bytes!("a3947-state.bin").to_vec() }
fn reply(body: &[u8]) -> Vec<u8> {
    let mut frame = vec![9, 0xff, 0, 0, 1, 1, 1];
    frame.extend_from_slice(&((body.len()+10) as u16).to_le_bytes());
    frame.extend_from_slice(body);
    frame.push(frame.iter().fold(0u8, |s, b| s.wrapping_add(*b)));
    frame
}

#[test]
fn upstream_a3947_capture_reads_both_buds_and_case_as_five_step_estimates() {
    let reading = parse(&captured()).unwrap();
    assert_eq!(reading.left.as_ref().unwrap(), &Level { percent: 40, charging: Some(false) });
    assert_eq!(reading.right.as_ref().unwrap().percent, 80);
    assert_eq!(reading.case, Some(40));
    assert_eq!(reading.battery().percent, Some(40));
    assert!(reading.battery().approximate);
    let parts = Sample { reading, measured_at: Instant::now() }.parts();
    assert_eq!(parts.left.unwrap().percent, 40);
    assert_eq!(parts.right.unwrap().percent, 80);
    assert_eq!(parts.case.unwrap().charging, None);
    assert_eq!(request(), [8, 0xee, 0, 0, 0, 1, 1, 10, 0, 2]);
    assert!(matches("soundcore liberty 4 NC"));
    assert!(matches("Liberty 4 NC"));
    for name in ["Liberty 4", "Liberty 4 Pro", "soundcore Life Q30", "liberty 4 nc fake"] { assert!(!matches(name)); }
}

#[test]
fn absent_buds_zero_charge_and_extended_layout_do_not_invent_readings() {
    let mut body = captured();
    body[2] = 0; body[4] = 1;
    let reading = parse(&body).unwrap();
    assert_eq!(reading.battery().percent, Some(0));
    assert_eq!(reading.battery().charging, Some(true));
    body[2] = 0xff;
    assert_eq!(parse(&body).unwrap().battery().percent, Some(80));
    body[3] = 0xff;
    assert!(parse(&body).is_none());
    body = captured(); body[1] = 0; body[0] = 1;
    assert!(parse(&body).unwrap().left.is_none());
    assert_eq!(parse(&body).unwrap().battery().percent, Some(80));
    body[5] = 0xff;
    assert_eq!(parse(&body).unwrap().battery().charging, None);
    body.push(0);
    assert_eq!(parse(&body).unwrap().case, None);
    let parts = Sample { reading: parse(&body).unwrap(), measured_at: Instant::now() }.parts();
    assert!(parts.left.is_none() && parts.case.is_none());
    assert_eq!(parts.right.unwrap().percent, 80);
}

#[test]
fn short_wrong_model_invalid_levels_and_corrupt_frames_are_rejected() {
    let body = captured();
    for len in 0..body.len() { assert!(parse(&body[..len]).is_none()); }
    for (at, value) in [(0, 2), (1, 2), (2, 6), (3, 100), (4, 2), (5, 3), (19, b'8')] {
        let mut bad = body.clone(); bad[at] = value; assert!(parse(&bad).is_none());
    }
    assert!(parse(&vec![0; MAX_FRAME]).is_none());
    let frame = reply(&body);
    for len in 0..frame.len() { assert!(packet(&frame[..len]).is_none()); }
    for at in 0..frame.len() {
        let mut bad = frame.clone(); bad[at] ^= 0x80; assert!(packet(&bad).is_none());
    }
    assert!(packet(&request()).is_none());
}

struct FakeLink { chunks: VecDeque<Vec<u8>>, sent: Vec<Vec<u8>>, fail: bool }
impl Link for FakeLink {
    fn send_all(&mut self, bytes: &[u8], _: Instant) -> bool { self.sent.push(bytes.to_vec()); !self.fail }
    fn receive(&mut self, _: Instant) -> Option<Vec<u8>> { self.chunks.pop_front() }
}
fn link(chunks: Vec<Vec<u8>>) -> FakeLink { FakeLink { chunks: chunks.into(), sent: Vec::new(), fail: false } }

#[test]
fn query_handles_fragmentation_noise_and_unrelated_packets_with_only_a_state_read() {
    let frame = reply(&captured());
    for split in 1..frame.len() {
        let mut unrelated = reply(&[2, 3]); unrelated[6] = 3;
        let checksum = unrelated[..unrelated.len()-1].iter().fold(0u8, |s, b| s.wrapping_add(*b));
        *unrelated.last_mut().unwrap() = checksum;
        let mut link = link(vec![[vec![0, 9], unrelated, frame[..split].to_vec()].concat(), frame[split..].to_vec()]);
        assert_eq!(query(&mut link, Instant::now()+Duration::from_secs(2)).unwrap().battery().percent, Some(40));
        assert_eq!(link.sent, [request().to_vec()]);
    }
    let mut oversized = vec![9, 0xff, 0, 0, 1, 1, 1, 0xff, 0xff];
    oversized.extend(frame);
    assert_eq!(packet(&oversized), Some(captured().as_slice()));
}

#[test]
fn timeout_send_failure_and_stream_budget_close_without_a_setting_write() {
    let mut expired = link(vec![]);
    assert!(query(&mut expired, Instant::now()).is_none()); assert!(expired.sent.is_empty());
    let mut no_reply = link(vec![]);
    assert!(query(&mut no_reply, Instant::now()+Duration::from_secs(1)).is_none());
    let mut failed = link(vec![reply(&captured())]); failed.fail = true;
    assert!(query(&mut failed, Instant::now()+Duration::from_secs(1)).is_none());
    let mut overflow = link(vec![vec![0; 8193]]);
    assert!(query(&mut overflow, Instant::now()+Duration::from_secs(1)).is_none());
    assert_eq!(overflow.sent, [request().to_vec()]);
}

fn device(address: u64) -> Request { Request { address, services: vec![SPP] } }

#[test]
fn bounded_workers_disconnect_and_reconnect_reject_old_connection_results() {
    let now = Instant::now();
    let mut cache = Cache::default();
    let requests: Vec<_> = (1..=32).map(device).collect();
    let jobs = cache.prepare(&requests, now);
    assert_eq!(jobs.len(), MAX_WORKERS); assert_eq!(cache.slots.len(), MAX_DEVICES);
    assert!(cache.prepare(&requests, now).is_empty());
    cache.prepare(&[], now); assert!(cache.outcomes(now).is_empty());
    // An active worker prevents an overlapping socket for the same address.
    assert!(cache.prepare(&[device(1)], now).is_empty());
    cache.complete(1, jobs[0].1, Some(parse(&captured()).unwrap()), now);
    assert!(cache.outcomes(now)[&1].sample.is_none());
    let new_job = cache.prepare(&[device(1)], now).pop().unwrap();
    cache.complete(1, jobs[0].1, Some(parse(&captured()).unwrap()), now);
    assert!(cache.outcomes(now)[&1].sample.is_none());
    cache.complete(1, new_job.1, Some(parse(&captured()).unwrap()), now);
    assert_eq!(cache.outcomes(now)[&1].sample.as_ref().unwrap().battery().percent, Some(40));
}

#[test]
fn failed_refresh_keeps_original_timestamp_until_expiry_and_devices_stay_independent() {
    let now = Instant::now();
    let mut cache = Cache::default();
    let requests = [device(1), device(2)];
    for (r, token) in cache.prepare(&requests, now) {
        let mut body = captured(); if r.address == 2 { body[2] = 3; }
        cache.complete(r.address, token, Some(parse(&body).unwrap()), now);
    }
    assert!(cache.prepare(&requests, now+Duration::from_secs(299)).is_empty());
    for (r, token) in cache.prepare(&requests, now+Duration::from_secs(300)) {
        cache.complete(r.address, token, None, now+Duration::from_secs(301));
    }
    let outcomes = cache.outcomes(now+Duration::from_secs(500));
    assert_eq!(outcomes[&1].sample.as_ref().unwrap().measured_at, now);
    assert_eq!(outcomes[&2].sample.as_ref().unwrap().battery().percent, Some(60));
    assert!(cache.outcomes(now+SAMPLE_LIFETIME)[&1].sample.is_none());
    assert_eq!(delay(4), Duration::from_secs(1800));
}
