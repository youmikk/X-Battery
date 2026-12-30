//! BatteryHub Rust 3.1 (GPL-3.0-or-later), selected battery codecs adapted
//! from src/drivers. Only byte slices and fixed-size requests cross this boundary.
pub(super) mod atk {
    pub const CMD_LEVEL: u8 = 0x07;
    pub const CMD_CHARGING: u8 = 0x0F;
    pub fn request(cmd: u8, target: u8) -> [u8; 64] {
        let mut r = [0u8; 64];
        r[0] = 0x08;
        r[2] = 0x72;
        r[3] = 0x02;
        r[5] = target;
        r[6] = cmd;
        r[7] = 0x01;
        r[1] = r[2..].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        r
    }
    pub fn parse(r: &[u8], cmd: u8) -> Option<Option<u8>> {
        if r.len() < 8 || r[0] != 0x08 || r[1] != 0x72 || r[5] != cmd {
            return None;
        }
        Some((r[2] != 0xFF).then_some(r[7]))
    }
}

pub(super) mod compx {
    pub const LEN: usize = 17;
    pub const REPORT: u8 = 0x08;
    pub const CMD_STATUS: u8 = 0x03;
    pub const CMD_POWER: u8 = 0x04;
    pub fn checksum(b: &[u8]) -> u8 {
        b[..LEN - 1].iter().fold(0x55u8, |a, &x| a.wrapping_sub(x))
    }
    pub fn request_with_selector(cmd: u8, selector: u8) -> [u8; LEN] {
        let mut r = [0u8; LEN];
        r[0] = REPORT;
        r[1] = cmd;
        r[5] = selector;
        r[LEN - 1] = checksum(&r);
        r
    }
    pub fn valid(r: &[u8], cmd: u8) -> bool {
        r.len() >= LEN && r[0] == REPORT && r[1] == cmd && r[LEN - 1] == checksum(r)
    }
    pub fn parse_status(r: &[u8]) -> Option<bool> {
        (valid(r, CMD_STATUS) && r[6] <= 1).then(|| r[6] == 1)
    }
    pub fn parse_power(r: &[u8]) -> Option<(i32, bool, i32)> {
        (valid(r, CMD_POWER) && r[6] <= 100 && r[7] <= 1)
            .then(|| (r[6] as i32, r[7] == 1, ((r[8] as i32) << 8) | r[9] as i32))
    }
}

pub(super) mod mad_g {
    pub fn parse(r: &[u8]) -> Option<Option<(i32, bool)>> {
        if r.len() < 10 || r[0] != 0x82 {
            return None;
        }
        if r[9] == 0 {
            return Some(None);
        }
        let level = i32::from(r[8] & 0x7F);
        if level > 100 {
            return None;
        }
        Some(Some((level, (r[8] & 0x80) != 0)))
    }
}

pub(super) mod drivercore {
    pub enum Reply {
        Battery {
            percent: i32,
            charging: bool,
        },
        /// The receiver answered but the mouse sleeps, is off or not linked.
        Offline,
    }

    pub const QUERY: [u8; 7] = [0x00, 0x00, 0x00, 0x02, 0x02, 0x00, 0x83];
    pub fn decode(r: &[u8]) -> Option<Reply> {
        let (st, chg, lvl) = if r.len() >= 9 && r[4] == 0x02 && r[6] == 0x83 && r[0] == 0x00 {
            (r[1], r[7], r[8])
        } else if r.len() >= 8 && r[3] == 0x02 && r[5] == 0x83 {
            (r[0], r[6], r[7])
        } else {
            return None;
        };
        match st {
            0xA0 => Some(Reply::Offline),
            0xA1 | 0xA2 if lvl == 0 && chg == 0 => Some(Reply::Offline),
            0xA1 | 0xA2 if lvl <= 100 => Some(Reply::Battery {
                percent: lvl as i32,
                charging: chg == 0x01,
            }),
            _ => None,
        }
    }
}

pub(super) mod darmoshark_m3pro {
    pub const SUM: u8 = 0xA1;
    pub const FRAME: usize = 64;
    pub const REPLY: u8 = 0x8C;
    pub const OP_RECEIVER: u8 = 0x41;
    pub fn checksum(frame: &[u8]) -> u8 {
        frame[..frame.len().saturating_sub(1)]
            .iter()
            .fold(SUM, |acc, b| acc.wrapping_sub(*b))
    }
    pub fn request(op: u8) -> [u8; FRAME + 1] {
        let mut r = [0u8; FRAME + 1];
        r[1] = op;
        r[3] = 0x81;
        r[4] = 0x01;
        r[FRAME] = checksum(&r[1..]);
        r
    }
    pub fn level(r: &[u8], op: u8) -> Option<(i32, bool)> {
        if r.len() < FRAME || r[0] != op || r[2] != REPLY || r[3] != 0x01 {
            return None;
        }
        // The cable's reply has not been observed to carry the trailer checksum.
        if op == OP_RECEIVER && r[FRAME - 1] != checksum(&r[..FRAME]) {
            return None;
        }
        (1..=100).contains(&r[6]).then(|| (r[6] as i32, r[5] != 0))
    }
}

pub(super) mod pressplay {
    pub const REQUEST: [u8; 2] = [0x06, 0x05];
    pub fn parse(r: &[u8]) -> Option<(i32, bool)> {
        if let &[0x06, 0xFA, 0x03, _, _, 0x03, level @ 0..=100, charging @ 0..=1, ..] = r {
            return Some((i32::from(level), charging == 1));
        }
        (r.len() > 13 && r[..2] == REQUEST && matches!(r[2], 0x24 | 0x26) && r[13] <= 100)
            .then(|| (i32::from(r[13]), false))
    }
}

pub(super) mod raigor {
    pub const REPORT: u8 = 0xB5;
    pub const REQUEST: [u8; 8] = [REPORT, 0x05, 0, 0, 0, 0, 0, 0];
    pub const LINKED: u8 = 0x40;
    pub fn status(r: &[u8]) -> Option<u8> {
        if r.len() != 8 || r[0] != REPORT {
            return None;
        }
        if r[1] == 0x05 && r[2] == 0x94 && r[3] == 0x04 && r[6] <= 100 {
            return Some(r[6]);
        }
        (r[1] == 0x67 && r[7] <= 100).then_some(r[7])
    }
    pub fn decode(r: &[u8]) -> Option<(i32, bool)> {
        status(r).map(|b| match b {
            0 => (-1, false),
            LINKED => (-1, true),
            level => (level as i32, true),
        })
    }
}

pub(super) mod sinowealth {
    pub const REPORT: u8 = 0x05;
    pub const CMD_LINK: u8 = 0x80;
    pub const CMD_BATTERY: u8 = 0x90;
    pub fn parse_link(r: &[u8]) -> Option<bool> {
        (r.len() >= 3 && r[0] == REPORT && r[1] == CMD_LINK).then(|| r[2] == 0x01)
    }
    pub fn parse_battery(r: &[u8]) -> Option<u8> {
        (r.len() >= 4 && r[0] == REPORT && r[1] == CMD_BATTERY && r[2] == 0x11 && r[3] <= 100)
            .then(|| r[3])
    }
}

pub(super) mod ml903_nearlink {
    pub const LEN: usize = 64;
    pub fn parse(r: &[u8]) -> Option<i32> {
        (r.len() == LEN && r[..2] == [0xA1, 0x02] && r[20..22] == [0x02, 0x25] && r[22] <= 100)
            .then(|| i32::from(r[22]))
    }
}

pub(super) mod mchose_g3 {
    pub fn request() -> [u8; 65] {
        let mut r = [0u8; 65];
        r[1..9].copy_from_slice(&[0x55, 0x30, 0xA5, 0x0B, 0x2E, 0x01, 0x01, 0x01]);
        r
    }
    pub fn decode(r: &[u8]) -> Option<(i32, bool)> {
        (r.len() >= 10 && r[0] == 0xAA && r[1] == 0x30 && (1..=100).contains(&r[8]))
            .then(|| (r[8] as i32, r[9] == 1))
    }
}

pub(super) mod evision {
    pub const REPORT: u8 = 0x04;
    pub const CMD_BATTERY: u8 = 0x1A;
    pub const G3M_SUM: u16 = 0x0020;
    pub fn request(seq: u16, vgn: bool) -> [u8; 32] {
        let mut r = [0u8; 32];
        r[0] = REPORT;
        r[1..3].copy_from_slice(&seq.to_le_bytes());
        r[3] = CMD_BATTERY;
        r[4] = if vgn { 0x06 } else { 0x00 };
        r
    }
    pub fn parse(r: &[u8], seq: u16) -> Option<Option<(i32, bool)>> {
        let [lo, hi] = seq.to_le_bytes();
        if r.len() < 10
            || r[0] != REPORT
            || r[1] != lo
            || r[2] != hi
            || r[3] != CMD_BATTERY
            || r[5] != 0
            || r[6] != 0
        {
            return None;
        }
        // The request echoed back: the Rainy75's receiver does that long before the answer (#1056).
        if r[8] == 0 && r[9] == 0 {
            return None;
        }
        Some((r[8] <= 100 && r[9] <= 2).then(|| (r[8] as i32, r[9] != 0)))
    }
    pub fn g3m_state(level: i32, state: u8, cable: bool) -> (i32, bool) {
        (level, state == 2 || state == 1 && cable && level < 100)
    }
}

pub(super) mod crociris {
    pub fn parse(r: &[u8]) -> Option<(i32, bool, bool)> {
        if r.len() < 6
            || r[..2] != [0x55, 0x12]
            || r[2] < 2
            || r.len() < 4 + r[2] as usize
            || r[4] > 1
            || !(1..=100).contains(&r[5])
        {
            return None;
        }
        Some((i32::from(r[5]), r[4] == 1, r[2] > 2 && r.get(6) == Some(&1)))
    }
}

pub(super) mod scyrox {
    pub const REPORT_LEN: u16 = 64;
    pub fn request() -> [u8; REPORT_LEN as usize] {
        let mut r = [0u8; REPORT_LEN as usize];
        r[0] = 8;
        r[1] = 0x2E;
        r[63] = r[..63].iter().fold(0u8, |a, &b| a.wrapping_add(b));
        r
    }
    pub fn parse_battery(report: &[u8]) -> Option<(i32, bool)> {
        let &[8, kind, _, _, level, charging, linked, ..] = report else {
            return None;
        };
        // The request itself is an unlinked card, so one read back is no reading.
        (matches!((kind, linked), (0x0E, _) | (0x2E, 1)) && level <= 100)
            .then_some((i32::from(level), charging == 1))
    }
}

pub(super) mod semico {
    pub const LEN: usize = 65;
    pub fn request() -> [u8; LEN] {
        let mut r = [0u8; LEN];
        r[1..6].copy_from_slice(&[0xAA, 0x55, 0xCC, 0x33, 0x0E]);
        r
    }
    pub fn parse(r: &[u8]) -> Option<Option<i32>> {
        if r.len() < 7 || r[..5] != [0xAA, 0x55, 0xCC, 0x33, 0x0E] {
            return None;
        }
        match r[6] {
            0 => Some(None),
            1..=3 if r[5] <= 100 => Some(Some(r[5] as i32)),
            _ => None,
        }
    }
}

pub(super) mod hecate {
    pub fn parse(r: &[u8], report: u8) -> Option<(i32, bool)> {
        let kinds: &[u8] = if report == 0xE0 {
            &[0x07]
        } else {
            &[0x0A, 0x03, 0x04]
        };
        (r.len() >= 8
            && r[..3] == [report, 0x35, 0xBB]
            && kinds.contains(&r[3])
            && r[4] == 0
            && r[5] <= 1
            && (1..=100).contains(&r[6]))
        .then(|| (r[6] as i32, r[7] != 0))
    }
}

pub(super) mod headsets_55 {
    pub const REQUEST: [u8; 3] = [0x55, 0x65, 0x01];
    pub fn stated_parse(r: &[u8]) -> Option<(i32, bool, bool)> {
        match *r {
            [0x55, 0x65, _, 0x04, ..] => Some((100, true, true)),
            [0x55, 0x65, level @ 1..=100, state @ (0x02 | 0x03), ..] => {
                Some((i32::from(level), state == 0x03, false))
            }
            _ => None,
        }
    }
}

pub(super) mod xiberia {
    pub fn parse_actions(r: &[u8]) -> Option<i32> {
        (r.len() >= 4 && r[..3] == [0x55, 0x65, 0x00] && (1..=100).contains(&r[3]))
            .then(|| i32::from(r[3]))
    }
    pub fn parse_status(r: &[u8]) -> Option<i32> {
        let ok = r.len() >= 8 && r[..3] == [0x55, 0x10, 0x01] && r[4] == 0x01 && r[7] & 0x7F <= 100;
        ok.then(|| i32::from(r[7] & 0x7F))
    }
}
