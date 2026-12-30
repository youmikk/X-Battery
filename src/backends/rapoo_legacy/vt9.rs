//! #146 / #180. Two fixed reads on the VT9 Pro / VT1 PRO BA command channel. No settings writes.
use super::*;
use crate::device::DpiStage;

const fn read_packet(offset: u8, len: u8) -> [u8; 32] {
    let mut p = [0; 32];
    p[0] = REPORT;
    p[1] = 0xa5;
    p[2] = 0xa4;
    p[3] = len;
    p[4] = offset;
    p[5] = 0x08;
    p
}
const STAGES: [u8; 32] = read_packet(0x88, 16);
const ACTIVE: [u8; 32] = read_packet(0x98, 4);

pub(super) fn allowed(p: &[u8]) -> bool {
    p == STAGES || p == ACTIVE
}

fn block(io: &mut impl Transport, request: &[u8; 32], short_replies: bool) -> Option<Vec<u8>> {
    if !allowed(request) {
        return None;
    }
    let expected_short = 4 + usize::from(request[3]);
    for _ in 0..2 {
        io.send(request, 150).ok()?;
        let deadline = Instant::now() + Duration::from_millis(120);
        let mut busy = false;
        // The last answer persists until the receiver actually starts work.
        // An OK without an intervening busy state can belong to a different block.
        for _ in 0..24 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let r = io.receive(REPORT, left.as_millis().max(1) as u32).ok()?;
            let (d, exact_short) = match r.as_slice() {
                [REPORT, rest @ ..] if r.len() == 32 => (rest, false),
                _ if matches!(r.len(), 31 | 32) && r[0] != REPORT => (r.as_slice(), false),
                _ if short_replies && (2..=32).contains(&r.len()) && r[0] != REPORT => {
                    (r.as_slice(), r.len() == expected_short)
                }
                _ => return None,
            };
            if d[0] != 1 {
                if d[0] != 0xa5 {
                    busy = true;
                }
            } else if exact_short && d[1] == 0 {
                // On 24AE:1230, BAT (3B), STAGES (20B) and ACTIVE (8B) have distinct
                // unpadded lengths, so an exact-length status=1/marker=0 reply cannot
                // be a stale answer from the preceding query even if it finished <1ms.
                return Some(d[4..expected_short].to_vec());
            } else if busy && d[1] == 0
                && d.len() >= if short_replies { 31 } else { expected_short }
            {
                return Some(d[4..expected_short].to_vec());
            }
            io.wait(3);
        }
    }
    None
}

pub(super) fn read(io: &mut impl Transport, short_replies: bool) -> Option<Dpi> {
    let table = block(io, &STAGES, short_replies)?;
    let count = usize::from(table[14]) + 1;
    if count > 7 {
        return None;
    }
    let mut stages = Vec::with_capacity(count);
    for (index, pair) in table.as_chunks::<2>().0.iter().take(count).enumerate() {
        let value = u16::from_le_bytes(*pair);
        if !(50..=26000).contains(&value) {
            return None;
        }
        stages.push(DpiStage {
            index: index as u8,
            value,
        });
    }
    let active = block(io, &ACTIVE, short_replies)?[0];
    let current = stages.get(usize::from(active))?.value;
    Some(Dpi {
        stages,
        current: Some(current),
        active_stage: Some(active),
        ..Default::default()
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::VecDeque;
    #[derive(Default)]
    struct Mock {
        requests: Vec<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
    }
    impl Transport for Mock {
        fn send(&mut self, p: &[u8], _: u32) -> Result<(), String> {
            assert!(allowed(p) || p == request());
            self.requests.push(p.to_vec());
            Ok(())
        }
        fn receive(&mut self, id: u8, _: u32) -> Result<Vec<u8>, String> {
            assert_eq!(id, REPORT);
            self.replies.pop_front().ok_or_else(|| "timeout".into())
        }
    }
    fn answer(data: &[u8]) -> Vec<u8> {
        let mut r = vec![0; 31];
        r[0] = 1;
        r[4..4 + data.len()].copy_from_slice(data);
        r
    }
    fn fixture(count: u8, active: u8) -> Mock {
        let mut table = answer(&[
            0x90, 1, 0x20, 3, 0xb0, 4, 0x40, 6, 0x80, 12, 0, 25, 0x90, 0x65, count, 0,
        ]);
        table.insert(0, REPORT);
        let stale = answer(&[3, 0, 0, 0]);
        Mock {
            requests: vec![],
            replies: VecDeque::from([
                stale.clone(),
                vec![0; 31],
                table,
                stale,
                vec![0; 32],
                answer(&[active, 0, 2, 1]),
            ]),
        }
    }
    pub(crate) fn replay_dpi() -> (Dpi, Vec<Vec<u8>>, bool) {
        let mut stale = fixture(2, 1);
        stale.replies.truncate(1);
        let mut io = fixture(2, 1);
        (read(&mut io, false).unwrap(), io.requests, read(&mut stale, false).is_some())
    }

    #[test]
    fn active_stage_uses_a_fresh_reply_and_never_offers_writes() {
        let mut io = fixture(2, 1);
        let dpi = read(&mut io, false).unwrap();
        assert_eq!(io.requests, [STAGES.to_vec(), ACTIVE.to_vec()]);
        assert_eq!(&STAGES[..8], &[0xba, 0xa5, 0xa4, 16, 0x88, 8, 0, 0]);
        assert_eq!(dpi.current, Some(800));
        assert_eq!(dpi.active_stage, Some(1));
        assert_eq!(dpi.stages.len(), 3);
        assert!(!dpi.writable && !dpi.stage_writable && !dpi.stage_editable);
        for k in 0..32 {
            let mut wrong = STAGES;
            wrong[k] ^= 1;
            assert!(!allowed(&wrong));
        }
    }
    #[test]
    fn ignores_malformed_tables_unconfirmed_and_out_of_range_slots() {
        assert!(read(&mut fixture(7, 1), false).is_none());
        assert!(read(&mut fixture(1, 2), false).is_none());
        let mut m = fixture(2, 1);
        m.replies[2].truncate(10);
        assert!(read(&mut m, false).is_none());
        let mut m = fixture(2, 1);
        m.replies.truncate(1);
        assert!(read(&mut m, false).is_none());
        let mut m = fixture(2, 1);
        m.replies[5][1] = 1;
        assert!(read(&mut m, false).is_none());
    }

    fn vt1_blocks() -> (Vec<u8>, Vec<u8>) {
        let stages = vec![
            0x01, 0x00, 0x00, 0x00, 0x90, 0x01, 0x20, 0x03, 0xd6, 0x06,
            0xfc, 0x08, 0x80, 0x0c, 0x00, 0x19, 0x90, 0x65, 0x06, 0x00,
        ];
        let active = vec![0x01, 0x00, 0x00, 0x00, 0x02, 0x00, 0x02, 0x01];
        (stages, active)
    }

    // #187 captured bytes, including a stale block from the previous request.
    pub(crate) fn replay_vt1() -> serde_json::Value {
        let (stages, active) = vt1_blocks();
        let mut io = Mock {
            requests: vec![],
            replies: VecDeque::from([
                vec![2, 0], active.clone(), vec![1, 1, 91], stages.clone(), stages, active,
            ]),
        };
        let battery = query_vt9_battery(&mut io, true);
        let dpi = read(&mut io, true).unwrap_or_default();
        serde_json::json!({
            "commands": io.requests.iter().map(|r| &r[..6]).collect::<Vec<_>>(),
            "percent": battery.as_ref().and_then(|b| b.percent),
            "charging": battery.and_then(|b| b.charging),
            "stages": dpi.stages.iter().map(|s| s.value).collect::<Vec<_>>(),
            "active": dpi.active_stage, "dpi": dpi.current,
            "writes": [dpi.writable, dpi.stage_writable, dpi.stage_editable],
        })
    }

    #[test]
    fn short_unpadded_replies_decode_live_vt1pro_stages_and_skip_stale_lengths() {
        let (stages, active) = vt1_blocks();
        let mut io = Mock {
            requests: vec![],
            replies: VecDeque::from([
                vec![0x01, 0x01, 0x5b],
                vec![0x02, 0x00],
                stages.clone(),
                stages.clone(),
                active.clone(),
            ]),
        };
        let dpi = read(&mut io, true).unwrap();
        assert_eq!(io.requests, [STAGES.to_vec(), ACTIVE.to_vec()]);
        assert_eq!(
            dpi.stages.iter().map(|s| s.value).collect::<Vec<_>>(),
            vec![400, 800, 1750, 2300, 3200, 6400, 26000]
        );
        assert_eq!(dpi.active_stage, Some(2));
        assert_eq!(dpi.current, Some(1750));
        assert!(!dpi.writable && !dpi.stage_writable && !dpi.stage_editable);

        // short_replies = false rejects unpadded 2/3/8/20-byte replies.
        for short in [vec![0x02, 0x00], vec![0x01, 0x01, 0x5b], active.clone(), stages.clone()] {
            let mut legacy = Mock { requests: vec![], replies: VecDeque::from([short]) };
            assert!(read(&mut legacy, false).is_none());
        }
        // Wrong marker byte or out-of-range active stage are rejected.
        let mut bad_marker = stages.clone();
        bad_marker[1] = 1;
        let mut m = Mock { requests: vec![], replies: VecDeque::from([bad_marker]) };
        assert!(read(&mut m, true).is_none());
        let mut bad_active = active;
        bad_active[4] = 7;
        let mut m = Mock { requests: vec![], replies: VecDeque::from([stages, bad_active]) };
        assert!(read(&mut m, true).is_none());
    }
}
