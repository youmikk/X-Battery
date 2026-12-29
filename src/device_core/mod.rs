//! Device state transitions. No window handles, worker locks, disk I/O or hardware access.
use crate::{
    backends::Target,
    hid, proto,
    settings::Settings,
    snapshot::{self, FetchOutcome},
};
use std::collections::BTreeMap;
use std::time::Duration;

mod merge;
pub(crate) mod readings;
pub(crate) mod rapoo_devices;
#[cfg(test)]
pub(crate) use merge::preserve_configuration;
pub(crate) use merge::{promote_key, Batch, Change, Publication};

/// 一次读取里「会变的那几项」。每轮轻量读取都会更新。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Quick {
    pub(crate) level: u8,
    pub(crate) charging: bool,
    pub(crate) voltage_mv: u16,
    pub(crate) poll_code: Option<u8>,
    pub(crate) active_stage: Option<u8>,
}

impl Quick {
    pub(crate) fn from_snapshot(snapshot: &snapshot::Snapshot) -> Option<Self> {
        snapshot.battery()?;
        let state = &snapshot.state;
        Some(Self {
            level: state.power,
            charging: state.charging != 0,
            voltage_mv: state.voltage_mv,
            poll_code: snapshot.parsed_frame("12:04:00").then_some(state.poll_code),
            active_stage: snapshot
                .parsed_frame("12:00:00")
                .then_some(state.active_stage),
        })
    }

    pub(crate) fn apply_to(self, state: &mut proto::State) {
        state.power = self.level;
        state.charging = u8::from(self.charging);
        state.voltage_mv = self.voltage_mv;
        if let Some(code) = self.poll_code {
            state.poll_code = code;
        }
        if let Some(stage) = self.active_stage {
            state.active_stage = stage;
        }
    }
}

#[derive(Clone)]
pub(crate) struct DeviceSnapshot {
    pub(crate) reading: crate::device::DeviceReading,
    pub(crate) state: Option<proto::State>,
    pub(crate) ident: proto::Identity,
    pub(crate) link: Option<hid::Link>,
    pub(crate) full_at: std::time::Instant,
    pub(crate) detail_loaded: bool,
    pub(crate) basic: Option<crate::backends::Snapshot>,
    pub(crate) basic_status: Option<crate::backends::status::Status>,
    pub(crate) battery_at: Option<std::time::Instant>,
}

pub(crate) fn rog_sample_lifetime(settings: &Settings) -> Duration {
    Duration::from_secs(settings.refresh_interval_sec.saturating_mul(3))
        .max(crate::backends::BackendId::Rog.sample_lifetime())
}

pub(crate) fn target_sample_lifetime(target: &Target, settings: &Settings) -> Duration {
    if target.backend == crate::backends::BackendId::Rog {
        rog_sample_lifetime(settings)
    } else {
        target.sample_lifetime()
    }
}

pub(crate) fn backend_sample_lifetime(backend: crate::backends::BackendId, settings: &Settings) -> Duration {
    if backend == crate::backends::BackendId::Rog {
        rog_sample_lifetime(settings)
    } else {
        backend.sample_lifetime()
    }
}

impl DeviceSnapshot {
    pub(crate) fn command_target(&self) -> Option<crate::commands::RogTarget> {
        Some(crate::commands::RogTarget {
            link: self.link.clone()?,
            identity: snapshot::device_identity(&self.ident),
        })
    }
}

pub(crate) fn rog_record(
    link: &hid::Link,
    outcome: &FetchOutcome,
    previous: Option<&DeviceSnapshot>,
) -> Option<DeviceSnapshot> {
    let current = &outcome.snapshot.identity;
    if current.device_id().is_none()
        && previous.is_some_and(|device| device.ident.device_id().is_some())
    {
        return None;
    }
    let battery = outcome.snapshot.battery()?;
    let same = previous.filter(|device| {
        device.ident.same_device(current)
            || (device.ident.device_id().is_none() && current.device_id().is_none())
    });
    let mut ident = same.map(|device| device.ident.clone()).unwrap_or_default();
    for (stored, observed) in [
        (&mut ident.model_name, &current.model_name),
        (&mut ident.mouse_sn, &current.mouse_sn),
        (&mut ident.dongle_sn, &current.dongle_sn),
        (&mut ident.dongle_mac, &current.dongle_mac),
        (&mut ident.dongle_firmware, &current.dongle_firmware),
    ] {
        if !observed.is_empty() {
            stored.clone_from(observed);
        }
    }
    if (proto::Identity {
        mouse_mac: current.mouse_mac.clone(),
        ..Default::default()
    })
    .device_id()
    .is_some()
    {
        ident.mouse_mac.clone_from(&current.mouse_mac);
    }
    if current.wired_pid != 0 {
        ident.wired_pid = current.wired_pid;
    }
    if current.wireless_pid != 0 {
        ident.wireless_pid = current.wireless_pid;
    }
    if outcome.snapshot.frames.contains_key("7D:20:02") {
        ident.booster = current.booster;
    }
    if ident.model_name.is_empty() {
        ident.model_name = link.iface.product.clone();
    }
    let key = crate::backends::rog::identity_key(link, &ident);
    let name = ident.display_name();
    let family = crate::device::family_of(&name);
    let configuration = outcome.snapshot.configuration().ok();
    let mut state = configuration
        .as_ref()
        .map(|configuration| configuration.state().clone())
        .or_else(|| same.and_then(|device| device.state.clone()));
    if let (Some(state), Some(quick)) = (&mut state, Quick::from_snapshot(&outcome.snapshot)) {
        quick.apply_to(state);
    }
    if link.read_only || ident.device_id().is_none() {
        state = None;
    }
    Some(DeviceSnapshot {
        reading: crate::device::DeviceReading {
            key,
            name: if name.is_empty() {
                family.noun().into()
            } else {
                name
            },
            family,
            battery: Some(battery),
            connected: true,
            quality: crate::device::ReadingQuality::Live,
        },
        state,
        ident,
        link: Some(link.clone()),
        basic: None,
        basic_status: None,
        battery_at: outcome.snapshot.taken,
        full_at: if configuration.is_some() {
            std::time::Instant::now()
        } else {
            same.map(|device| device.full_at)
                .unwrap_or_else(std::time::Instant::now)
        },
        detail_loaded: configuration.is_some() || same.is_some_and(|device| device.detail_loaded),
    })
}

pub(crate) fn mark_rog_unread(
    device: &mut DeviceSnapshot,
    present: Option<&std::collections::BTreeSet<String>>,
    now: std::time::Instant,
    lifetime: Duration,
) {
    if present.is_some_and(|paths| {
        device.link.as_ref().is_some_and(|link| {
            !paths
                .iter()
                .any(|path| path.eq_ignore_ascii_case(&link.iface.path))
        })
    }) {
        device.reading.connected = false;
    }
    device.state = None;
    device.reading.quality = match device.battery_at {
        Some(measured)
            if device.reading.connected && now.saturating_duration_since(measured) < lifetime =>
        {
            crate::device::ReadingQuality::Cached
        }
        Some(_) => crate::device::ReadingQuality::Stale,
        None => crate::device::ReadingQuality::Unknown,
    };
}

pub(crate) fn reconcile_rog_identity(
    records: &mut BTreeMap<String, DeviceSnapshot>,
    link: &hid::Link,
    identity: &proto::Identity,
) -> Option<DeviceSnapshot> {
    let link_key = link.device_key();
    let same = records
        .values()
        .filter(|previous| previous.ident.same_device(identity))
        .max_by_key(|previous| previous.battery_at)
        .cloned();
    if same.is_some() {
        records.retain(|_, previous| {
            !(previous.ident.device_id().is_none()
                && previous
                    .link
                    .as_ref()
                    .is_some_and(|previous| previous.device_key() == link_key))
        });
    }
    for previous in records.values_mut().filter(|previous| {
        previous
            .link
            .as_ref()
            .is_some_and(|previous| previous.device_key() == link_key)
            && previous.ident.conflicts_with(identity)
    }) {
        previous.reading.connected = false;
        previous.reading.quality = crate::device::ReadingQuality::Stale;
        previous.state = None;
    }
    same
}

pub(crate) fn legacy_rog_history_owner(
    devices: &std::collections::BTreeMap<String, DeviceSnapshot>,
) -> Option<String> {
    let owners: Vec<_> = devices
        .values()
        .filter(|device| {
            device.basic.is_none()
                && device.link.is_some()
                && device.reading.family == crate::device::DeviceFamily::Mouse
        })
        .collect();
    (owners.len() == 1).then(|| owners[0].reading.key.clone())
}

pub(crate) fn same_descriptor(first: &Target, second: &Target) -> bool {
    match (first.hid(), second.hid()) {
        (Ok(first), Ok(second)) => {
            first.vendor_id == second.vendor_id
                && first.product_id == second.product_id
                && first.serial == second.serial
        }
        _ => first.same_channel(second),
    }
}

fn dpi_context_changed(live: &crate::device::Dpi, stored: &crate::device::Dpi) -> bool {
    [
        (live.current, stored.current),
        (live.current_y, stored.current_y),
        (live.profile, stored.profile),
    ]
    .iter()
    .any(|(new, old)| new.is_some() && new != old)
        || live
            .active_stage
            .is_some_and(|stage| Some(stage) != stored.active_stage)
}

pub(crate) fn configuration_changed(
    snapshot: &crate::backends::Snapshot,
    stored: &crate::backends::Snapshot,
) -> bool {
    dpi_context_changed(&snapshot.dpi, &stored.dpi)
        || !same_descriptor(&snapshot.target, &stored.target)
        || snapshot.target.verified_identity != stored.target.verified_identity
        || (snapshot.target.verified_identity && snapshot.target.key != stored.target.key)
}
