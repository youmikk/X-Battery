//! A single publication is merged under the caller's existing lock. Return ordered
//! effects for history, command queues and UI state only after all records agree.
use super::{configuration_changed, rapoo_devices, DeviceSnapshot};
use crate::{
    backends::{BackendId, BackendScan, Poll, Snapshot},
    hid, proto,
    settings::Settings,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Publication {
    Complete,
    Presence,
    Battery,
    Detail,
}

pub(crate) enum Change {
    Interrupt(String),
    Promote {
        old: String,
        new: String,
        settings_changed: bool,
    },
    Retire {
        retired_keys: BTreeSet<String>,
        interrupted_keys: BTreeSet<String>,
    },
}

pub(crate) struct Batch<'a> {
    pub devices: &'a mut BTreeMap<String, DeviceSnapshot>,
    pub rapoo_devices: &'a mut rapoo_devices::Devices,
    pub rapoo_endpoint_snapshots: &'a mut BTreeMap<(String, u8), Snapshot>,
    pub key_aliases: &'a mut BTreeMap<String, String>,
    pub cfg: &'a mut Settings,
    pub scan: Option<&'a BackendScan>,
}

pub(crate) fn promote_key(
    cfg: &mut Settings,
    aliases: &mut BTreeMap<String, String>,
    old: &str,
    new: &str,
) -> bool {
    if old == new {
        return false;
    }
    for key in aliases.values_mut() {
        if key == old {
            *key = new.to_string();
        }
    }
    aliases.insert(old.to_string(), new.to_string());
    let mut changed = cfg.migrate_tray_key(old, new);
    if let Some(name) = cfg.hidden_devices.remove(old) {
        cfg.hidden_devices.entry(new.to_owned()).or_insert(name);
        changed = true;
    }
    for set in [
        &mut cfg.taskbar_hidden,
        &mut cfg.home_hidden,
        &mut cfg.panel_hidden,
        &mut cfg.desktop_hidden,
    ] {
        if set.remove(&old.to_ascii_lowercase()) {
            set.insert(new.to_ascii_lowercase());
            changed = true;
        }
    }
    let old_low_key = old.to_ascii_lowercase();
    let new_low_key = new.to_ascii_lowercase();
    if let Some(threshold) = cfg.device_low_threshold.remove(&old_low_key) {
        cfg.device_low_threshold
            .entry(new_low_key)
            .or_insert(threshold);
        changed = true;
    }
    let mut order = cfg.device_order.clone();
    for key in &mut order {
        if key == old {
            *key = new.to_string();
            changed = true;
        }
    }
    cfg.set_device_order(order);
    if !cfg.device_names.contains_key(new) {
        if let Some(name) = cfg.device_names.remove(old) {
            cfg.device_names.insert(new.to_string(), name);
            changed = true;
        }
    }
    if let Some(presets) = cfg.dpi_presets.remove(old) {
        cfg.dpi_presets.entry(new.to_string()).or_insert(presets);
        changed = true;
    }
    if cfg.device_tray.contains_key(new) {
        return changed;
    }
    if let Some(pref) = cfg.device_tray.get(old).copied() {
        cfg.device_tray.insert(new.to_string(), pref);
        return true;
    }
    changed
}

pub(crate) fn preserve_configuration(
    snapshot: &mut Snapshot,
    previous: &DeviceSnapshot,
    now: Instant,
) {
    let Some(stored) = &previous.basic else {
        return;
    };
    if !snapshot.connected
        || !stored.connected
        || !snapshot.target.same_channel(&stored.target)
        || snapshot.target.key != stored.target.key
        || snapshot.target.verified_identity != stored.target.verified_identity
    {
        return;
    }
    let live = snapshot.dpi.clone();
    // These read-only profiles arrive in the battery poll. An unconfirmed
    // VT9 block must not present old stages as the current configuration.
    if snapshot.target.backend == BackendId::RapooVt3Pro
        || (snapshot.target.backend == BackendId::HjsS1V2 && live.current.is_some())
    {
        return;
    }
    if configuration_changed(snapshot, stored) {
        return;
    }
    snapshot.dpi = stored.dpi.clone();
    for (stored, live) in [
        (&mut snapshot.dpi.current, live.current),
        (&mut snapshot.dpi.current_y, live.current_y),
        (&mut snapshot.dpi.profile, live.profile),
    ] {
        if live.is_some() {
            *stored = live;
        }
    }
    if live.active_stage.is_some() {
        snapshot.dpi.active_stage = live.active_stage;
    }
    snapshot.polling_rate = stored.polling_rate.clone();
    snapshot.sensor_mode = stored.sensor_mode.clone();
    if now.saturating_duration_since(previous.full_at) >= Duration::from_secs(30) {
        snapshot.disable_writes();
    }
}

impl Batch<'_> {
    fn promote(&mut self, old: &str, new: &str, changes: &mut Vec<Change>) {
        if old == new {
            return;
        }
        let settings_changed = promote_key(self.cfg, self.key_aliases, old, new);
        changes.push(Change::Promote {
            old: old.to_owned(),
            new: new.to_owned(),
            settings_changed,
        });
    }

    fn coalesce_rapoo(&mut self, poll: &mut Poll, effects: &mut Vec<Change>) {
        let existing = self.devices.keys().cloned().collect();
        let changes = self.rapoo_devices.coalesce(poll, &existing);
        if !changes.retired_keys.is_empty() {
            self.key_aliases
                .retain(|old, _| !changes.retired_keys.contains(old));
            self.devices.retain(|key, device| {
                !device.basic.as_ref().is_some_and(|basic| {
                    self.rapoo_devices
                        .card_key(&basic.target)
                        .is_some_and(|owner| owner != key.as_str())
                })
            });
            effects.push(Change::Retire {
                retired_keys: changes.retired_keys,
                interrupted_keys: changes.interrupted_keys,
            });
        }
        for (old, new) in changes.migrations {
            self.promote(&old, &new, effects);
            if let Some(mut device) = self.devices.remove(&old) {
                device.reading.key = new.clone();
                if let Some(basic) = &mut device.basic {
                    basic.target.key = new.clone();
                }
                self.devices.entry(new).or_insert(device);
            }
        }
    }

    pub(crate) fn publish(
        mut self,
        backend: BackendId,
        mut poll: Poll,
        now: Instant,
        publication: Publication,
    ) -> Vec<Change> {
        let mut effects = Vec::new();
        // A removed SC580SE USB path is a retired transport, not another offline mouse.
        if backend == BackendId::AulaSc580Se
            && matches!(publication, Publication::Presence | Publication::Complete)
        {
            if let Some(present) = &poll.present_channels {
                self.devices.retain(|key, device| {
                    let removed = device.basic.as_ref().is_some_and(|s| {
                        s.target.backend == backend && !present.contains(&s.target.channel_key())
                    });
                    if removed {
                        effects.push(Change::Interrupt(key.clone()));
                    }
                    !removed
                });
            }
        }
        let incoming: Vec<_> = poll
            .snapshots
            .iter()
            .map(|snapshot| snapshot.target.clone())
            .collect();
        if backend == BackendId::Rapoo {
            self.prepare_rapoo(&mut poll, &incoming, now, publication, &mut effects);
        }
        // A paired CompX mouse moves both endpoints onto one key; carry the per-endpoint data over once.
        for snapshot in &poll.snapshots {
            let Some(old) = crate::backends::compx::unpaired_key(&snapshot.target) else {
                continue;
            };
            if self.key_aliases.contains_key(&old) {
                continue;
            }
            self.promote(&old, &snapshot.target.key, &mut effects);
            self.devices.remove(&old);
        }
        self.observe_presence(backend, &poll, now, publication);
        for snapshot in poll.snapshots {
            if !self.accept_provider(backend, &snapshot, &mut effects)
                || !self.accept_identity(backend, &snapshot, now, &mut effects)
            {
                continue;
            }
            let key = snapshot.target.key.clone();
            if backend == BackendId::XInput && !self.devices.contains_key(&key) {
                // XInput identifies a slot, not a physical controller across restarts.
                effects.push(Change::Interrupt(key.clone()));
            }
            let battery_only = publication == Publication::Battery
                || (publication == Publication::Detail
                    && !incoming
                        .iter()
                        .any(|target| target.same_channel(&snapshot.target)));
            let parts = poll.headset_parts.remove(&key);
            let lifetime = super::target_sample_lifetime(&snapshot.target, self.cfg);
            let record = merge_sample(snapshot, self.devices.get(&key), parts, battery_only, now, lifetime);
            self.devices.insert(key, record);
        }
        effects
    }

    fn prepare_rapoo(
        &mut self,
        poll: &mut Poll,
        incoming: &[crate::backends::Target],
        now: Instant,
        publication: Publication,
        effects: &mut Vec<Change>,
    ) {
        let backend = BackendId::Rapoo;
        if let Some(paths) = &poll.present_channels {
            self.rapoo_endpoint_snapshots.retain(|(path, _), _| {
                paths
                    .iter()
                    .any(|present| present.eq_ignore_ascii_case(path))
            });
        }
        for snapshot in &poll.snapshots {
            let mut endpoint = snapshot.clone();
            endpoint.disable_writes();
            self.rapoo_endpoint_snapshots.insert(
                (
                    endpoint.target.channel_key().to_ascii_lowercase(),
                    endpoint.target.address,
                ),
                endpoint,
            );
        }
        if matches!(publication, Publication::Battery | Publication::Detail) {
            let siblings: Vec<_> =
                self.rapoo_endpoint_snapshots
                    .values()
                    .filter(|snapshot| {
                        snapshot.target.backend == backend
                            && !incoming
                                .iter()
                                .any(|target| target.same_channel(&snapshot.target))
                            && poll.present_channels.as_ref().is_some_and(|paths| {
                                paths.iter().any(|path| {
                                    path.eq_ignore_ascii_case(&snapshot.target.channel_key())
                                })
                            })
                            && crate::backends::rapoo::device_signature(&snapshot.target)
                                .is_some_and(|signature| {
                                    !signature.serial.trim().is_empty()
                                        && incoming.iter().any(|target| {
                                            crate::backends::rapoo::device_signature(target)
                                                .is_some_and(|other| {
                                                    other.model == signature.model
                                                        && other.serial == signature.serial
                                                })
                                        })
                                })
                    })
                    .cloned()
                    .map(|mut snapshot| {
                        if let Some(previous) = self
                            .rapoo_devices
                            .card_key(&snapshot.target)
                            .and_then(|key| self.devices.get(key))
                        {
                            snapshot.target.key = previous.reading.key.clone();
                            preserve_configuration(&mut snapshot, previous, now);
                        }
                        snapshot.target.key = snapshot.target.unverified_key();
                        snapshot
                    })
                    .collect();
            poll.snapshots.extend(siblings);
        }
        for snapshot in &poll.snapshots {
            let Ok(i) = snapshot.target.hid() else {
                continue;
            };
            let old = crate::device::stable_key(&format!(
                "{}:{:04x}:{:04x}:{}:{}",
                backend.name(),
                i.vendor_id,
                i.product_id,
                i.serial,
                snapshot.target.address
            ));
            if poll.legacy_key_migrations.get(&old) != Some(&snapshot.target.key) {
                continue;
            }
            if old != snapshot.target.key
                && (self.cfg.device_names.contains_key(&old)
                    || self.cfg.device_tray.contains_key(&old)
                    || self.cfg.dpi_presets.contains_key(&old)
                    || self.cfg.device_low_threshold.contains_key(&old)
                    || self.cfg.hidden_devices.contains_key(&old)
                    || self.cfg.home_hidden.contains(&old)
                    || self.cfg.panel_hidden.contains(&old)
                    || self.cfg.taskbar_hidden.contains(&old)
                    || self.cfg.desktop_hidden.contains(&old)
                    || self.cfg.device_order.contains(&old)
                    || self.cfg.tray_device.as_ref() == Some(&old)
                    || self.cfg.tray_secondary_device.as_ref() == Some(&old))
            {
                self.promote(&old, &snapshot.target.key, effects);
                self.cfg.device_names.remove(&old);
                self.cfg.device_tray.remove(&old);
                self.devices.remove(&old);
            }
        }
        self.coalesce_rapoo(poll, effects);
    }

    fn observe_presence(
        &mut self,
        backend: BackendId,
        poll: &Poll,
        now: Instant,
        publication: Publication,
    ) {
        if matches!(publication, Publication::Battery | Publication::Detail) {
            return;
        }
        for device in self.devices.values_mut() {
            if let Some(basic) = &mut device.basic {
                if basic.target.backend != backend {
                    continue;
                }
                let connection = poll.present_channels.as_ref().and_then(|paths| {
                    let present = if backend == BackendId::Rapoo {
                        self.rapoo_devices
                            .is_present(&device.reading.key)
                            .unwrap_or_else(|| paths.contains(&basic.target.channel_key()))
                    } else {
                        paths.contains(&basic.target.channel_key())
                    };
                    (!present).then_some(false)
                });
                let status = device.basic_status.get_or_insert_with(Default::default);
                if publication == Publication::Presence
                    && connection.is_none()
                    && self.scan.is_some_and(|scan| {
                        scan.targets
                            .iter()
                            .any(|target| target.same_channel(&basic.target))
                    })
                {
                    continue;
                }
                status.observe(connection, None, now, super::target_sample_lifetime(&basic.target, self.cfg));
                if backend == BackendId::AulaSc580Se && !status.connected {
                    basic.dpi = Default::default();
                }
                if backend == BackendId::XInput && connection == Some(false) {
                    // A slot can be reused by a different controller after disconnection.
                    status.clear_battery();
                    basic.battery = None;
                    basic.battery_at = None;
                    device.reading.battery = None;
                    device.battery_at = None;
                }
                basic.connected = status.connected;
                basic.disable_writes();
                device.reading.connected = status.connected;
                device.reading.quality = status.quality;
            }
        }
    }

    fn accept_provider(
        &mut self,
        backend: BackendId,
        snapshot: &Snapshot,
        effects: &mut Vec<Change>,
    ) -> bool {
        if backend == BackendId::Bluetooth
            && self.devices.values().any(|device| {
                device.basic.as_ref().is_some_and(|other| {
                    other.connected
                        && other.target.backend != BackendId::Bluetooth
                        && crate::backends::bluetooth::same_physical_device(
                            &snapshot.target,
                            &other.target,
                        )
                })
            })
        {
            return false;
        }
        if backend != BackendId::Bluetooth {
            let duplicates: Vec<String> = self
                .devices
                .iter()
                .filter_map(|(key, device)| {
                    device.basic.as_ref().and_then(|other| {
                        (other.target.backend == BackendId::Bluetooth
                            && crate::backends::bluetooth::same_physical_device(
                                &other.target,
                                &snapshot.target,
                            ))
                        .then(|| key.clone())
                    })
                })
                .collect();
            for old_key in duplicates {
                self.promote(&old_key, &snapshot.target.key, effects);
                self.devices.remove(&old_key);
            }
        }
        if backend == BackendId::ReadonlyTable
            && self.devices.values().any(|device| {
                device.basic.as_ref().is_some_and(|other| {
                    other.target.backend.precedes_readonly_table()
                        && other.connected
                        && other.target.overlaps_reader(&snapshot.target)
                })
            })
        {
            return false;
        }
        if backend.precedes_readonly_table() {
            self.devices.retain(|_, device| {
                !device.basic.as_ref().is_some_and(|other| {
                    other.target.backend == BackendId::ReadonlyTable
                        && other.target.overlaps_reader(&snapshot.target)
                })
            });
        }
        if backend == BackendId::StandardHid
            && self.devices.values().any(|device| {
                device.basic.as_ref().is_some_and(|other| {
                    other.target.backend.precedes_standard()
                        && other.connected
                        && other.target.overlaps_reader(&snapshot.target)
                })
            })
        {
            return false;
        }
        if backend.precedes_standard() && (!snapshot.target.is_batteryhub() || snapshot.connected) {
            self.devices.retain(|_, device| {
                !device.basic.as_ref().is_some_and(|other| {
                    other.target.backend == BackendId::StandardHid
                        && other.target.overlaps_reader(&snapshot.target)
                })
            });
        }
        true
    }

    fn accept_identity(
        &mut self,
        backend: BackendId,
        snapshot: &Snapshot,
        now: Instant,
        effects: &mut Vec<Change>,
    ) -> bool {
        let lifetime = super::backend_sample_lifetime(backend, self.cfg);
        let previous = self
            .devices
            .values()
            .filter(|device| {
                device
                    .basic
                    .as_ref()
                    .is_some_and(|other| other.target.same_channel(&snapshot.target))
            })
            .max_by_key(|device| (device.reading.connected, device.full_at))
            .and_then(|device| device.basic.as_ref())
            .map(|other| other.target.clone());
        if previous.is_none() && snapshot.target.verified_identity {
            let discovery_key = snapshot.target.unverified_key();
            if discovery_key != snapshot.target.key
                && !self.key_aliases.contains_key(&discovery_key)
            {
                self.promote(&discovery_key, &snapshot.target.key, effects);
            }
        }
        if previous.as_ref().is_some_and(|previous| {
            previous.verified_identity && !snapshot.target.verified_identity
        }) {
            for device in self.devices.values_mut().filter(|device| {
                device
                    .basic
                    .as_ref()
                    .is_some_and(|basic| basic.target.same_channel(&snapshot.target))
            }) {
                if let Some(basic) = &mut device.basic {
                    basic.disable_writes();
                }
                if let Some(status) = &mut device.basic_status {
                    status.observe(None, None, now, lifetime);
                    device.reading.quality = status.quality;
                }
            }
            return false;
        }
        if let Some(previous) = previous.filter(|previous| previous.key != snapshot.target.key) {
            if snapshot.target.verified_identity && !previous.verified_identity {
                self.promote(&previous.key, &snapshot.target.key, effects);
                self.devices.remove(&previous.key);
            } else if let Some(device) = self.devices.get_mut(&previous.key) {
                if let Some(status) = &mut device.basic_status {
                    status.observe(Some(false), None, now, lifetime);
                }
                device.reading.connected = false;
                device.reading.quality = crate::device::ReadingQuality::Stale;
                if let Some(basic) = &mut device.basic {
                    basic.connected = false;
                    basic.disable_writes();
                }
            }
        }
        true
    }
}

fn merge_sample(
    mut snapshot: Snapshot,
    previous: Option<&DeviceSnapshot>,
    parts: Option<crate::device::HeadsetParts>,
    battery_only: bool,
    now: Instant,
    lifetime: Duration,
) -> DeviceSnapshot {
    let backend = snapshot.target.backend;
    let key = snapshot.target.key.clone();
    if battery_only && backend != BackendId::AulaSc580Se {
        if let Some(previous) = previous {
            preserve_configuration(&mut snapshot, previous, now);
        }
    }
    let full_at = if battery_only {
        previous.map(|previous| previous.full_at).unwrap_or(now)
    } else {
        now
    };
    let detail_loaded = if battery_only {
        previous.is_some_and(|previous| previous.detail_loaded)
    } else {
        true
    };
    let mut status = previous
        .and_then(|device| device.basic_status.clone())
        .unwrap_or_default();
    if backend == BackendId::Bluetooth
        && previous
            .and_then(|d| d.basic.as_ref())
            .is_some_and(|old| old.target.battery_source != snapshot.target.battery_source)
    {
        // Windows can carry an older timestamp than a protocol sample.
        // Switch the whole sample when its source changes.
        status.clear_battery();
        if snapshot.target.battery_source == crate::backends::BatterySource::Windows {
            status.fallback_at = Some(now);
        }
    }
    status.observe_sample(
        Some(snapshot.connected),
        snapshot.battery.as_ref(),
        snapshot.battery_at,
        now,
        lifetime,
    );
    // A late report must not attach its earbud levels to a newer aggregate.
    if backend == BackendId::Bluetooth
        && status.connected
        && status.measured_at == snapshot.battery_at
        && status.battery == snapshot.battery
    {
        status.headset_parts = parts
            .and_then(|p| p.fresh(now, lifetime))
            .map(Box::new);
    }
    if backend == BackendId::Bluetooth
        && snapshot.connected
        && !matches!(
            snapshot.target.battery_source,
            crate::backends::BatterySource::SonyMdr
                | crate::backends::BatterySource::Soundcore
                | crate::backends::BatterySource::AirPods
        )
    {
        status.confirm_cached(now, snapshot.battery.as_ref());
        if let (Some(fallback), Some(at)) = (status.fallback_at, status.measured_at) {
            if at > fallback {
                status.fallback_at = None;
            } else {
                status.quality = crate::device::ReadingQuality::Cached;
            }
        }
    }
    if snapshot.battery_unavailable {
        status.clear_battery();
    }
    if backend != BackendId::AulaSc580Se
        && snapshot.dpi.current.is_none()
        && !snapshot.dpi.writable
        && !(battery_only && snapshot.dpi.profile.is_some())
    {
        if let Some(previous) = previous
            .and_then(|device| device.basic.as_ref())
            .filter(|old| {
                old.target.same_channel(&snapshot.target) && !configuration_changed(&snapshot, old)
            })
        {
            snapshot.dpi = previous.dpi.clone();
            snapshot.dpi.disable_writes();
        }
    }
    let reading = crate::device::DeviceReading {
        key: key.clone(),
        name: snapshot.target.name.clone(),
        family: snapshot.target.family,
        battery: status.battery.clone(),
        connected: status.connected,
        quality: status.quality,
    };
    let ident = proto::Identity {
        model_name: snapshot.target.name.clone(),
        ..Default::default()
    };
    let link = (backend == BackendId::Bluetooth)
        .then(|| snapshot.target.hid().ok().cloned())
        .flatten()
        .map(|iface| hid::Link {
            mode: "Bluetooth".into(),
            report_id: 0,
            read_only: true,
            battery_only_pid: None,
            iface,
            all_interfaces: Vec::new(),
        });
    DeviceSnapshot {
        reading,
        ident,
        state: None,
        link,
        battery_at: status.measured_at,
        full_at,
        detail_loaded,
        basic: Some(snapshot),
        basic_status: Some(status),
    }
}
