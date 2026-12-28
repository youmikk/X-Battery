//! #146. Two fixed reads on the VT9 Pro BA command channel. No settings writes.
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

fn block(io: &mut impl Transport, request: &[u8; 32]) -> Option<Vec<u8>> {
    if !allowed(request) {
        return None;
    }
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
            let d = match r.as_slice() {
                [REPORT, rest @ ..] if r.len() == 32 => rest,
                _ if matches!(r.len(), 31 | 32) && r[0] != REPORT => &r,
                _ => return None,
            };
            if d[0] != 1 {
                if d[0] != 0xa5 {
                    busy = true;
                }
            } else if busy && d[1] == 0 {
                return Some(d[4..4 + request[3] as usize].to_vec());
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }
    None
}

pub(super) fn read(io: &mut impl Transport) -> Option<Dpi> {
    let table = block(io, &STAGES)?;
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
    let active = block(io, &ACTIVE)?[0];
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
            assert!(allowed(p));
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
        (read(&mut io).unwrap(), io.requests, read(&mut stale).is_some())
    }

    #[test]
    fn active_stage_uses_a_fresh_reply_and_never_offers_writes() {
        let mut io = fixture(2, 1);
        let dpi = read(&mut io).unwrap();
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
        assert!(read(&mut fixture(7, 1)).is_none());
        assert!(read(&mut fixture(1, 2)).is_none());
        let mut m = fixture(2, 1);
        m.replies[2].truncate(10);
        assert!(read(&mut m).is_none());
        let mut m = fixture(2, 1);
        m.replies.truncate(1);
        assert!(read(&mut m).is_none());
        let mut m = fixture(2, 1);
        m.replies[5][1] = 1;
        assert!(read(&mut m).is_none());
    }
}
