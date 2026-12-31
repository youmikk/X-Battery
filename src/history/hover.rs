//! Adapt real X-Battery samples to the user's BatteryHub prediction engine.
//! No reference-app storage is opened or modified.
use super::HistoryRow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceForecast {
    pub seconds: u64,
    pub level: u8,
    pub charging: bool,
    pub early: bool,
}

pub fn reference_forecast(
    rows: &[HistoryRow],
    current: HistoryRow,
    now: i64,
) -> Option<ReferenceForecast> {
    if now < current.ts || now - current.ts > 1200 {
        return None;
    }
    let mut observed: Vec<_> = rows
        .iter()
        .copied()
        .filter(|r| r.ts <= current.ts)
        .collect();
    if let Some(last) = observed.last_mut().filter(|r| r.ts == current.ts) {
        let boundary = last.break_before;
        *last = current;
        last.break_before |= boundary;
    } else {
        observed.push(current);
    }
    let mut previous: Option<HistoryRow> = None;
    let points: Vec<_> = observed
        .into_iter()
        .filter_map(|row| {
            if row.ts < 0 || row.level > 100 {
                return None;
            }
            let broken = row.break_before
                || previous.is_none_or(|old| {
                    row.ts <= old.ts
                        || row.ts - old.ts > 1200
                        || row.mode != old.mode
                        || row.approximate != old.approximate
                        || row.charging_known != old.charging_known
                });
            previous = Some(row);
            Some(batteryhub::history::Point {
                t: row.ts as u64,
                level: row.level,
                flags: if broken {
                    batteryhub::history::START
                } else {
                    0
                } | if row.charging {
                    batteryhub::history::CHARGING
                } else {
                    0
                } | if row.charging_known
                    && super::decide_charge(row.level, row.charging, row.mode)
                        == super::ChargeState::Full
                {
                    batteryhub::history::FULL
                } else {
                    0
                },
            })
        })
        .collect();
    let stats =
        batteryhub::stats::compute(&points, Some((i32::from(current.level), current.charging)));
    let (hours, estimate) = stats.time_left(i32::from(current.level), current.charging)?;
    if !hours.is_finite() || hours < 0.0 {
        return None;
    }
    Some(ReferenceForecast {
        seconds: (hours * 3600.0).round() as u64,
        level: current.level,
        charging: current.charging,
        early: estimate.early,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_reference_engine_and_never_extrapolates_missing_data() {
        let rows: Vec<_> = (0..=6)
            .map(|n| HistoryRow::new(10000 + n * 600, 90 - n as u8, false, 2))
            .collect();
        let current = *rows.last().unwrap();
        let expected = batteryhub::stats::compute(
            &rows
                .iter()
                .enumerate()
                .map(|(i, r)| batteryhub::history::Point {
                    t: r.ts as u64,
                    level: r.level,
                    flags: if i == 0 {
                        batteryhub::history::START
                    } else {
                        0
                    },
                })
                .collect::<Vec<_>>(),
            Some((84, false)),
        )
        .time_left(84, false)
        .unwrap()
        .0;
        assert_eq!(
            reference_forecast(&rows, current, current.ts)
                .unwrap()
                .seconds,
            (expected * 3600.0).round() as u64
        );
        assert!(reference_forecast(&rows, current, current.ts + 1201).is_none());
        assert!(reference_forecast(&[], current, current.ts).is_none());
        let mut interrupted = rows.clone();
        for r in &mut interrupted {
            r.break_before = true;
        }
        assert!(reference_forecast(&interrupted, current, current.ts).is_none());
    }
}
