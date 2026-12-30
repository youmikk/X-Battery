//! One projection for all battery surfaces. Per-area filters stay with the caller.
use super::{rog_sample_lifetime, DeviceSnapshot};
use crate::{
    backends::{BackendId, BatterySource},
    device::{DeviceReading, HeadsetParts, ReadingQuality},
    settings::Settings,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

pub(crate) fn published(
    records: &BTreeMap<String, DeviceSnapshot>,
    pending: impl Iterator<Item = DeviceReading>,
    cfg: &Settings,
    now: Instant,
    mut observe: impl FnMut(&DeviceSnapshot, bool),
) -> Vec<DeviceReading> {
    let redundant = crate::backends::flydigi::redundant_slot(
        records.values().filter_map(|device| device.basic.as_ref()),
        now,
    );
    let mut readings: Vec<_> = records
        .values()
        .filter_map(|device| {
            let visible = redundant != Some(device.reading.key.as_str());
            observe(device, visible);
            visible.then(|| device.reading.clone())
        })
        .chain(pending)
        .filter(|r| !cfg.hidden_devices.contains_key(&r.key))
        .collect();
    sort(&mut readings, cfg);
    readings
}

pub(crate) fn sort(readings: &mut [DeviceReading], cfg: &Settings) {
    readings.sort_by(|a, b| {
        (
            cfg.device_order_index(&a.key).unwrap_or(usize::MAX),
            cfg.device_kind(a).order(),
            cfg.device_name(a),
            &a.key,
        )
            .cmp(&(
                cfg.device_order_index(&b.key).unwrap_or(usize::MAX),
                cfg.device_kind(b).order(),
                cfg.device_name(b),
                &b.key,
            ))
    });
}

impl DeviceSnapshot {
    pub(crate) fn lifetime(&self, cfg: &Settings) -> Duration {
        self.basic
            .as_ref()
            .map(|s| super::target_sample_lifetime(&s.target, cfg))
            .unwrap_or_else(|| rog_sample_lifetime(cfg))
    }

    pub(crate) fn expire(&mut self, now: Instant, cfg: &Settings) -> bool {
        let ttl = self.lifetime(cfg);
        if let Some(basic) = &mut self.basic {
            let Some(status) = &mut self.basic_status else {
                return false;
            };
            if !status.expire(now, ttl) {
                return false;
            }
            self.reading.quality = status.quality;
            basic.disable_writes();
        } else {
            if self.reading.quality == ReadingQuality::Stale
                || self
                    .battery_at
                    .is_none_or(|at| now.saturating_duration_since(at) < ttl)
            {
                return false;
            }
            self.reading.quality = ReadingQuality::Stale;
            self.state = None;
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    Discovering,
    NoResponse,
    Disconnected,
    Expired,
    NoSystemValue,
    ChargingOnly,
    NoValue,
    CoarseOnly,
    Cached,
    Current,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ReadingInfo {
    pub source: Option<&'static str>,
    pub lifetime: Option<Duration>,
    pub valid_for: Option<Duration>,
    pub reason: Reason,
    pub parts: Option<HeadsetParts>,
}

impl ReadingInfo {
    pub(crate) fn new(
        reading: &DeviceReading,
        record: Option<&DeviceSnapshot>,
        cfg: &Settings,
        now: Instant,
    ) -> Self {
        let record = record.filter(|r| &r.reading == reading);
        let status = record.and_then(|r| r.basic_status.as_ref());
        let target = record.and_then(|r| r.basic.as_ref()).map(|s| &s.target);
        let source = target
            .map(|t| match t.battery_source {
                BatterySource::AirPods => "AirPods BLE",
                BatterySource::SonyMdr => "Sony MDR",
                BatterySource::Soundcore => "Soundcore",
                BatterySource::Windows => "Windows Bluetooth",
                BatterySource::BatteryHub => "BatteryHub",
                BatterySource::Device => t.backend.name(),
            })
            .or_else(|| {
                record
                    .filter(|r| r.link.is_some())
                    .map(|_| BackendId::Rog.name())
            });
        let age = record
            .and_then(|r| r.battery_at)
            .map(|t| now.saturating_duration_since(t));
        let lifetime = record.map(|r| r.lifetime(cfg));
        // Confirmation may extend visibility of the Windows cache, never its measurement time.
        let confirmed = status
            .and_then(|s| s.confirmed_at)
            .map(|t| now.saturating_duration_since(t));
        let visible = reading.connected
            && matches!(
                reading.quality,
                ReadingQuality::Live | ReadingQuality::Cached
            );
        let valid_for = age
            .zip(lifetime)
            .filter(|_| visible)
            .map(|(age, ttl)| ttl.saturating_sub(confirmed.map_or(age, |c| c.min(age))));
        let reason = match reading.quality {
            ReadingQuality::Discovering => Reason::Discovering,
            ReadingQuality::Unavailable => Reason::NoResponse,
            _ if !reading.connected => Reason::Disconnected,
            ReadingQuality::Stale => Reason::Expired,
            _ if reading.coarse_level().is_some() && reading.display_percent().is_none() => {
                Reason::CoarseOnly
            }
            _ if reading.display_percent().is_none()
                && reading
                    .battery
                    .as_ref()
                    .is_some_and(|b| b.charging.is_some()) =>
            {
                Reason::ChargingOnly
            }
            _ if reading.display_percent().is_none()
                && target.is_some_and(|t| t.battery_source == BatterySource::Windows) =>
            {
                Reason::NoSystemValue
            }
            _ if reading.display_percent().is_none() => Reason::NoValue,
            _ if confirmed.is_some() || reading.quality == ReadingQuality::Cached => Reason::Cached,
            _ => Reason::Current,
        };
        let parts = status
            .and_then(|s| s.headset_parts.as_deref())
            .filter(|_| {
                visible
                    && reading.display_percent().is_some()
                    && target.is_some_and(|t| {
                        matches!(
                            t.battery_source,
                            BatterySource::SonyMdr
                                | BatterySource::AirPods
                                | BatterySource::Soundcore
                        )
                    })
            })
            .and_then(|parts| parts.fresh(now, lifetime?));
        Self {
            source,
            lifetime,
            valid_for,
            reason,
            parts,
        }
    }
}
