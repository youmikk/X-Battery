//! 瓦尔基里 VK M3 lite 2.4G 接收器（249A:5C2F）的 33 字节中断协议后端。
//!
//! 协议取自官方驱动 `VK M3 Series.exe`：`0x44a240` 组包（`word[0]=0x1000`、
//! `[32]=sum([5..=31])`、`WriteFile` 33 字节、随后 30ms×50 次轮询 `[1]==0`），
//! `0x44a340` 通用收发；实机抓帧复核（见 docs/PROTOCOLS.md）。
//!
//! 帧格式：`[0]=0`、`[1]=命令`、`[3]=0`（读）/`1`（写）、`[4]=payload 长度`、
//! `[5..]` 为 payload、`[32]` 为校验和。读回帧的 `[2]/[3]` 表示状态：
//! `00 01` 带数据成功（写命令则是「接受并生效」）、`03 01` 写命令被拒收、
//! `01 00` 处理中（需重发）、`02 FF` 失败（鼠标休眠时设置命令一律如此）。
//!
//! 命令：`0x10` 设备信息/电量、`0x12` 回报率、`0x13` DPI 档位表；
//! 写 `0x02` 回报率、`0x03` DPI 整表（表头高半字节就是当前档）。
//! 设置写入后立刻读回校验，不发送 `0x0F`：实机证明 `0x0F` + `FF` 是「恢复默认」，
//! 会把回报率打回 250 Hz、DPI 打回 XML 默认值，绝不能跟在写后面当提交用。
//!
//! 该接口的 HID 描述符没有可解析的 Button/Value caps，且 `FeatureLen=0`，
//! 拿不到 report ID、也没有 Feature 报告可用 —— 只能走 WriteFile/ReadFile 的中断
//! OUT/IN 通道，因此身份证据是协议层的型号回显，而不是描述符。

use super::*;
use crate::device::{DpiStage, DpiWriteEffect, PollingRate, PollingRateConnection, StageContext};
use crate::hid::HidDevice;
use std::time::{Duration, Instant};

pub struct ValkyrieM3;

const VID: u16 = 0x249a;
const PID: u16 = 0x5c2f;
/// 只有 MI_02 是厂商命令接口（MI_00 是鼠标、MI_01 是键盘/多媒体）。
const INTERFACE: &str = "&mi_02";
const LENGTH: usize = 33;
const INFO: u8 = 0x10;
/// payload = "M220"(4) + bcdDevice(2) + `11 01 00 5B 01`(5)。
const PAYLOAD_LEN: usize = 0x0b;
const MODEL: &[u8] = b"M220";
/// payload 内 `11 01 [00] 5B 01` 的充电位（帧内下标）：放电 0、充电中 1，见 2026-12-10 实机对照。
const CHARGING: usize = 13;
/// payload 内 `11 01 00 [5B] 01` 的百分比位置（帧内下标）。
const PERCENT: usize = 14;
const RATE: u8 = 0x12;
const DPI_TABLE: u8 = 0x13;
const SET_RATE: u8 = 0x02;
const SET_DPI: u8 = 0x03;
/// 设备侧 DPI 以 50 为最小步进（raw × 50），本机实测 16..220（800..11000）。
const DPI_STEP: u16 = 50;
const DPI_MIN: u16 = 100;
const DPI_MAX: u16 = 26_000;
/// 官方 `0x434280` 给 DPI 写帧的 `[4]` 是常量 `0x25`（`1 + 4×9` 的最大记录长度），
/// 不是 payload 长度，原样照抄。
const DPI_WRITE_LEN: u8 = 0x25;
/// 官方 `device\mouse_vk m3 lite.xml` 的 `report_max="4"`，库里 `report_count=4`；
/// 实机只接受档位 1（250 Hz）与 2（500 Hz）：0 被接收器当成空值拒收，3（1000 Hz）也被拒。
/// 帧里的档位号仍是 `125 × 2^index`，读回值按此换算，不因可选列表收窄而误读。
const RATE_CODES: [(u8, u16); 2] = [(1, 250), (2, 500)];
const TIMEOUT_MS: u32 = 1500;
const WRITE_ATTEMPTS: usize = 4;
const READ_ATTEMPTS: usize = 3;
const RETRY_MS: u64 = 250;
const UNAVAILABLE: &str = "设备暂未响应，请唤醒鼠标或重新插拔接收器后重试";
const ASLEEP: &str = "鼠标处于休眠状态，设置未下发；请晃一下鼠标唤醒后重试";
const REFUSED: &str = "设备拒绝了该设置值，请确认取值在设备支持范围内";
const UNCONFIRMED: &str = "设备未确认新设置，请唤醒鼠标后刷新再试";
const STALE: &str = "设备配置已变化，请刷新后重试";
const DPI_RANGE: &str = "该设备 DPI 需为 50 的整数倍，且在 100 到 26000 之间";
const RATE_RANGE: &str = "该设备仅支持 250 / 500 Hz 回报率";

/// 校验和覆盖 `[5..=31]`，写入 `[32]`（官方 `0x44a240`/`0x44a340` 一致）。
fn checksum(frame: &[u8]) -> u8 {
    frame[5..=31].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte))
}

/// 读请求：`[3]=0`、无 payload。
fn read_request(command: u8) -> [u8; LENGTH] {
    let mut packet = [0u8; LENGTH];
    packet[1] = command;
    packet[LENGTH - 1] = checksum(&packet);
    packet
}

/// 写请求：`[3]=1`、`[4]=len`、payload 从 `[5]` 开始。
///
/// `len` 由调用方给出，因为 DPI 写帧的 `[4]` 是固件约定的常量而非真实长度。
fn write_request(command: u8, len: u8, payload: &[u8]) -> Option<[u8; LENGTH]> {
    if payload.is_empty() || 5 + payload.len() > LENGTH - 1 {
        return None;
    }
    let mut packet = [0u8; LENGTH];
    packet[1] = command;
    packet[3] = 0x01;
    packet[4] = len;
    packet[5..5 + payload.len()].copy_from_slice(payload);
    packet[LENGTH - 1] = checksum(&packet);
    Some(packet)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    Data,
    Ack,
    Pending,
    Rejected,
}

/// 只认命令字、校验和都对得上的帧，再按 `[2]/[3]` 分类。
fn status(frame: &[u8], command: u8) -> Option<Status> {
    if frame.len() != LENGTH || frame[0] != 0x00 || frame[1] != command {
        return None;
    }
    if checksum(frame) != frame[LENGTH - 1] {
        return None;
    }
    match (frame[2], frame[3]) {
        (0x00, 0x01) => Some(Status::Data),
        (0x03, _) => Some(Status::Ack),
        (0x01, _) => Some(Status::Pending),
        (0x02, _) => Some(Status::Rejected),
        _ => None,
    }
}

/// 取 payload：长度字段必须落在帧内，且其后直到校验位全为零。
fn payload(frame: &[u8]) -> Option<&[u8]> {
    let len = frame[4] as usize;
    if 5 + len > LENGTH - 1 || frame[5 + len..LENGTH - 1].iter().any(|byte| *byte != 0) {
        return None;
    }
    Some(&frame[5..5 + len])
}

fn control(i: &HidInterface) -> bool {
    i.vendor_id == VID && i.product_id == PID
        && i.usage_page == 0x0001 && i.usage == 0
        && i.input_len as usize == LENGTH && i.output_len as usize == LENGTH
        && i.feature_len == 0
        && i.path.to_ascii_lowercase().contains(INTERFACE)
}

fn discover_with(interfaces: &[HidInterface]) -> Vec<Target> {
    interfaces.iter().filter(|i| control(i) && interfaces.iter().filter(|other|
        control(other) && channel::collection_group(i) == channel::collection_group(other)).count() == 1)
        .map(|i| {
            let mut target = Target::new(BackendId::ValkyrieM3, i, 0);
            target.name = "Valkyrie VK M3 lite".into();
            target.family = DeviceFamily::Mouse;
            target
        }).collect()
}

/// 只接受型号回显与校验和都对得上的设备信息帧，其他帧一律不当作电量证据。
fn battery(frame: &[u8]) -> Option<Battery> {
    if status(frame, INFO) != Some(Status::Data) || payload(frame)?.len() != PAYLOAD_LEN {
        return None;
    }
    if frame[5..5 + MODEL.len()] != *MODEL {
        return None;
    }
    if frame[PERCENT] > 100 {
        return None;
    }
    // 2026-12-10 实测：同一只鼠标放电时 `[13]=0 [14]=91`，插线充电后 `[13]=1 [14]=100`，
    // 拔线立刻回 `[13]=0 [14]=94`。只认 0/1，其他取值留作未知，避免把新固件的别的语义当成充电状态。
    let charging = match frame[CHARGING] {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    // 充电态的 `[14]=100` 已被 91 → 100 → 94 的拔线对照证明是该状态下的固定读数，不是剩余容量。
    // 与英菲克 IN9 等路径一致：充电时只报充电，不发布这个占位百分比。
    let percent = (charging != Some(true)).then_some(frame[PERCENT]);
    Some(Battery { percent, charging, estimated_percent: None,
        voltage_mv: None, approximate: false, level: None })
}

/// `0x12` 回帧只有一字节档位号，`125 × 2^index`。
fn rate(frame: &[u8]) -> Option<u16> {
    if status(frame, RATE) != Some(Status::Data) {
        return None;
    }
    let [index] = payload(frame)? else { return None };
    if *index > 7 {
        return None;
    }
    125u16.checked_shl(*index as u32)
}

fn rate_index(hz: u16) -> Option<u8> {
    RATE_CODES.iter().find(|(_, rate)| *rate == hz).map(|(index, _)| *index)
}

fn rate_values() -> Vec<u16> {
    RATE_CODES.iter().map(|(_, rate)| *rate).collect()
}

/// `0x13` 回帧：`[4]=1+4×count`，`[5]=(active<<4)|count`，随后 count 组 `x,y`（小端 u16，单位 50 DPI）。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Table {
    active: u8,
    count: u8,
    stages: Vec<(u16, u16)>,
}

impl Table {
    fn token(&self) -> u64 {
        self.stages.iter().fold(
            (self.active as u64) << 8 | self.count as u64,
            |hash, (x, y)| (hash ^ ((*x as u64) << 16 | *y as u64)).wrapping_mul(0x100_0000_01b3),
        )
    }
}

fn dpi_table(frame: &[u8]) -> Option<Table> {
    if status(frame, DPI_TABLE) != Some(Status::Data) {
        return None;
    }
    let data = payload(frame)?;
    let (&head, rest) = data.split_first()?;
    let count = head & 0x0f;
    let active = head >> 4;
    if count == 0 || count > 9 || active >= count || rest.len() != count as usize * 4 {
        return None;
    }
    let mut stages = Vec::with_capacity(count as usize);
    for entry in rest.as_chunks::<4>().0 {
        let x = u16::from_le_bytes([entry[0], entry[1]]).checked_mul(DPI_STEP)?;
        let y = u16::from_le_bytes([entry[2], entry[3]]).checked_mul(DPI_STEP)?;
        stages.push((x, y));
    }
    Some(Table { active, count, stages })
}

fn dpi_of(table: &Table) -> Dpi {
    let mut dpi = Dpi {
        values: (DPI_MIN..=DPI_MAX).step_by(usize::from(DPI_STEP)).collect(),
        writable: true,
        write_effect: Some(DpiWriteEffect::Current),
        active_stage: Some(table.active),
        configuration_token: Some(table.token()),
        stage_writable: true,
        stage_editable: true,
        // The table has a fixed stage count: allow value edits, not add/remove.
        ..Default::default()
    };
    for (position, (x, y)) in table.stages.iter().enumerate() {
        let index = position as u8;
        dpi.stages.push(DpiStage { index, value: *x });
        dpi.stage_y.insert(index, *y);
        if index == table.active {
            dpi.current = Some(*x);
            dpi.current_y = Some(*y);
        }
    }
    dpi
}

fn rate_of(hz: u16) -> PollingRate {
    PollingRate {
        current: Some(hz),
        values: rate_values(),
        writable: true,
        connection: Some(PollingRateConnection::Wireless),
        onboard_mode: false,
    }
}

fn raw(dpi: u16) -> Option<u16> {
    (dpi.is_multiple_of(DPI_STEP) && (DPI_MIN..=DPI_MAX).contains(&dpi)).then_some(dpi / DPI_STEP)
}

/// `0x03` 写帧：**整张表**一次写入，`[5]=(当前档<<4)|档数`，随后每档 x、y 各一个 u16。
///
/// 只发单档会被设备当成「整表只有这一档」收下，再读就是残缺表，所以必须整表覆盖。
/// `[4]` 固定 `0x25`（官方 `0x434280` 里的常量，即 9 档的最大记录长度）。
fn dpi_packet(active: u8, stages: &[(u16, u16)]) -> Option<[u8; LENGTH]> {
    if stages.is_empty() || stages.len() > 9 || active as usize >= stages.len() {
        return None;
    }
    let mut body = [0u8; 1 + 4 * 9];
    body[0] = (active << 4) | (stages.len() as u8 & 0x0f);
    for (position, (x, y)) in stages.iter().enumerate() {
        let offset = 1 + position * 4;
        body[offset..offset + 2].copy_from_slice(&raw(*x)?.to_le_bytes());
        body[offset + 2..offset + 4].copy_from_slice(&raw(*y)?.to_le_bytes());
    }
    write_request(SET_DPI, DPI_WRITE_LEN, &body[..1 + stages.len() * 4])
}

/// 把某一档替换成新的 x/y，其余档原样保留。
fn with_stage(table: &Table, index: u8, x: u16, y: u16) -> Option<Vec<(u16, u16)>> {
    if index as usize >= table.stages.len() {
        return None;
    }
    let mut stages = table.stages.clone();
    stages[index as usize] = (x, y);
    Some(stages)
}

fn context_ok(table: &Table, context: StageContext) -> Result<(), String> {
    match context {
        StageContext::Configuration(given) if given == table.token() => Ok(()),
        _ => Err(STALE.into()),
    }
}

fn read_with(target: &Target, detail: bool,
    mut exchange: impl FnMut(&[u8]) -> Option<Vec<u8>>) -> Result<Snapshot, String> {
    if target.backend != BackendId::ValkyrieM3 || target.address != 0 || !control(target.hid()?) {
        return Err(UNAVAILABLE.into());
    }
    let info = exchange(&read_request(INFO)).ok_or(UNAVAILABLE)?;
    let battery = battery(&info).ok_or(UNAVAILABLE)?;
    let (dpi, polling_rate) = if detail {
        let dpi = exchange(&read_request(DPI_TABLE))
            .and_then(|frame| dpi_table(&frame)).map(|table| dpi_of(&table)).unwrap_or_default();
        let polling_rate = exchange(&read_request(RATE))
            .and_then(|frame| rate(&frame)).map(rate_of).unwrap_or_default();
        (dpi, polling_rate)
    } else {
        (Dpi::default(), PollingRate::default())
    };
    let mut target = target.clone();
    target.verified_identity = true;
    Ok(Snapshot { target, battery: Some(battery), battery_at: Some(Instant::now()),
        connected: true, battery_unavailable: false, dpi, polling_rate,
        sensor_mode: Default::default() })
}

fn talk(device: &mut HidDevice, interface: &HidInterface, packet: &[u8],
    operation: &'static str) -> Option<Vec<u8>> {
    let command = packet[1];
    let started = Instant::now();
    let response = device.transact(packet, TIMEOUT_MS, |frame| status(frame, command).is_some());
    trace::record(interface, BackendId::ValkyrieM3, operation, 0, command, packet.len(),
        response.as_ref().map_or(0, Vec::len), started,
        if response.is_some() { trace::Outcome::Ok } else { trace::Outcome::NoReply });
    response
}

/// 下发一个写帧并等待应答。
///
/// 实机语义：`00 01` 是接受（回帧原样带回写入的值，并且设备状态随即改变）、
/// `03 01` 是拒收（同为回显，但状态不走）、`02 FF` 是休眠。
/// 因此 `03 01` 不能当成成功，休眠也不能靠重发唤醒。
fn send(exchange: &mut impl FnMut(&[u8], &'static str) -> Option<Vec<u8>>, packet: &[u8],
    operation: &'static str) -> Result<(), String> {
    let command = packet[1];
    for attempt in 0..WRITE_ATTEMPTS {
        match exchange(packet, operation)
            .as_deref().and_then(|frame| status(frame, command)) {
            Some(Status::Data) => return Ok(()),
            Some(Status::Ack) => return Err(REFUSED.into()),
            Some(Status::Rejected) => return Err(ASLEEP.into()),
            _ => {}
        }
        if attempt + 1 < WRITE_ATTEMPTS {
            std::thread::sleep(Duration::from_millis(RETRY_MS));
        }
    }
    Err(UNAVAILABLE.into())
}

fn read_table(exchange: &mut impl FnMut(&[u8], &'static str) -> Option<Vec<u8>>) -> Option<Table> {
    let frame = exchange(&read_request(DPI_TABLE), "query-dpi")?;
    dpi_table(&frame)
}

fn read_rate(exchange: &mut impl FnMut(&[u8], &'static str) -> Option<Vec<u8>>) -> Option<u16> {
    let frame = exchange(&read_request(RATE), "query-rate")?;
    rate(&frame)
}

/// 回读要重试：设备处理中会先回 `01 00`，静默也可能只是慢一拍。
fn confirm<T>(mut read: impl FnMut() -> Option<T>) -> Option<T> {
    for attempt in 0..READ_ATTEMPTS {
        if let Some(value) = read() {
            return Some(value);
        }
        if attempt + 1 < READ_ATTEMPTS {
            std::thread::sleep(Duration::from_millis(RETRY_MS / 2));
        }
    }
    None
}

fn with_device<T>(api: &HidApi, target: &Target,
    f: impl FnOnce(&mut HidDevice, &HidInterface) -> Result<T, String>) -> Result<T, String> {
    let interface = target.hid()?;
    let lock = channel::lock(&channel::collection_group(interface));
    let _guard = lock.lock().unwrap_or_else(|poison| poison.into_inner());
    if target.backend != BackendId::ValkyrieM3 || target.address != 0 || !control(interface)
        || target.key != Target::new(BackendId::ValkyrieM3, interface, 0).key {
        return Err(UNAVAILABLE.into());
    }
    let scan = enumeration::scan(api)?;
    let current = discover_with(&scan.interfaces).into_iter().find(|current|
        current.hid().is_ok_and(|i| i.path.eq_ignore_ascii_case(&interface.path)
            && i.serial == interface.serial)).ok_or(UNAVAILABLE)?;
    let interface = current.hid()?;
    let mut device = HidDevice::open(interface)?;
    f(&mut device, interface)
}

enum Change {
    Dpi(u16),
    Stage(DpiStage, StageContext),
    Edit(DpiStage, StageContext, u16, u16, u16),
    Rate(u16),
}

fn apply_with(change: Change,
    mut exchange: impl FnMut(&[u8], &'static str) -> Option<Vec<u8>>) -> Result<(), String> {
    // A generic receiver can change its paired device between reads and writes.
    // Recheck the model in the same locked session before any setting command.
    let info = exchange(&read_request(INFO), "verify-identity").ok_or(UNAVAILABLE)?;
    battery(&info).ok_or(UNAVAILABLE)?;
    if let Change::Rate(hz) = change {
        let index = rate_index(hz).ok_or(RATE_RANGE)?;
        let packet = write_request(SET_RATE, 1, &[index]).ok_or(RATE_RANGE)?;
        send(&mut exchange, &packet, "set-polling-rate")?;
        return if confirm(|| read_rate(&mut exchange).filter(|rate| *rate == hz)).is_some() {
            Ok(())
        } else { Err(UNCONFIRMED.into()) };
    }
    let table = confirm(|| read_table(&mut exchange)).ok_or(UNAVAILABLE)?;
    let mut expected = table.clone();
    let operation = match change {
        Change::Dpi(dpi) => {
            expected.stages = with_stage(&table, table.active, dpi, dpi).ok_or(STALE)?;
            "set-dpi"
        }
        Change::Stage(stage, context) => {
            context_ok(&table, context)?;
            if table.stages.get(stage.index as usize).map(|(x, _)| *x) != Some(stage.value) {
                return Err(STALE.into());
            }
            expected.active = stage.index;
            "set-dpi-stage"
        }
        Change::Edit(stage, context, expected_y, x, y) => {
            context_ok(&table, context)?;
            if table.stages.get(stage.index as usize) != Some(&(stage.value, expected_y)) {
                return Err(STALE.into());
            }
            expected.stages = with_stage(&table, stage.index, x, y).ok_or(STALE)?;
            "edit-dpi-stage"
        }
        Change::Rate(_) => unreachable!(),
    };
    let packet = dpi_packet(expected.active, &expected.stages).ok_or(DPI_RANGE)?;
    send(&mut exchange, &packet, operation)?;
    // This command replaces the whole table: verify every slot and the header.
    if confirm(|| read_table(&mut exchange).filter(|after| after == &expected)).is_none() {
        return Err(UNCONFIRMED.into());
    }
    Ok(())
}

impl DeviceBackend for ValkyrieM3 {
    fn discover(&self, _api: &HidApi, interfaces: &[HidInterface]) -> Result<Vec<Target>, String> {
        Ok(discover_with(interfaces))
    }

    fn read(&self, _api: &HidApi, target: &Target, detail: bool) -> Result<Snapshot, String> {
        let i = target.hid()?;
        let lock = channel::lock(&channel::collection_group(i));
        let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
        if target.backend != BackendId::ValkyrieM3 || target.address != 0 || !control(i) {
            return Err(UNAVAILABLE.into());
        }
        let mut device = HidDevice::open(i)?;
        read_with(target, detail, |packet| {
            let operation = match packet[1] {
                INFO => "query-battery",
                DPI_TABLE => "query-dpi",
                _ => "query-rate",
            };
            talk(&mut device, i, packet, operation)
        })
    }

    fn set_dpi(&self, api: &HidApi, target: &Target, dpi: u16) -> Result<(), String> {
        if raw(dpi).is_none() { return Err(DPI_RANGE.into()); }
        with_device(api, target, |device, interface| apply_with(Change::Dpi(dpi),
            |packet, operation| talk(device, interface, packet, operation)))
    }

    fn set_dpi_stage(&self, api: &HidApi, target: &Target, stage: DpiStage,
        context: StageContext) -> Result<(), String> {
        with_device(api, target, |device, interface| apply_with(Change::Stage(stage, context),
            |packet, operation| talk(device, interface, packet, operation)))
    }

    fn edit_dpi_stage(&self, api: &HidApi, target: &Target, stage: DpiStage,
        context: StageContext, expected_y: u16, x: u16, y: u16) -> Result<(), String> {
        if raw(x).is_none() || raw(y).is_none() { return Err(DPI_RANGE.into()); }
        with_device(api, target, |device, interface| apply_with(Change::Edit(stage, context, expected_y, x, y),
            |packet, operation| talk(device, interface, packet, operation)))
    }

    fn set_polling_rate(&self, api: &HidApi, target: &Target, hz: u16) -> Result<(), String> {
        rate_index(hz).ok_or(RATE_RANGE)?;
        with_device(api, target, |device, interface| apply_with(Change::Rate(hz),
            |packet, operation| talk(device, interface, packet, operation)))
    }

}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn interface(instance: &str) -> HidInterface {
        HidInterface { path: format!(r"\\?\hid#vid_249a&pid_5c2f&mi_02#8&{instance}&0&0000#{{fixture}}"),
            vendor_id: VID, product_id: PID, usage_page: 0x0001, usage: 0,
            input_len: LENGTH as u16, output_len: LENGTH as u16, feature_len: 0,
            product: "Wireless-Receiver".into(), serial: "2025".into() }
    }

    fn info_frame(percent: u8) -> Vec<u8> {
        let mut frame = vec![0u8; LENGTH];
        frame[1] = INFO;
        frame[3] = 0x01;
        frame[4] = PAYLOAD_LEN as u8;
        frame[5..9].copy_from_slice(MODEL);
        frame[9] = 0x84;
        frame[10] = 0x01;
        frame[11] = 0x11;
        frame[12] = 0x01;
        frame[14] = percent;
        frame[15] = 0x01;
        frame[LENGTH - 1] = checksum(&frame);
        frame
    }

    fn rate_frame(index: u8) -> Vec<u8> {
        let mut frame = vec![0u8; LENGTH];
        frame[1] = RATE;
        frame[3] = 0x01;
        frame[4] = 1;
        frame[5] = index;
        frame[LENGTH - 1] = checksum(&frame);
        frame
    }

    /// 实机抓到的 `0x13` 回帧原样固定在这里。
    fn captured_table_frame() -> Vec<u8> {
        vec![0x00, 0x13, 0x00, 0x01, 0x19, 0x16, 0x10, 0x00, 0x10, 0x00, 0x18, 0x00,
            0x18, 0x00, 0x28, 0x00, 0x28, 0x00, 0x64, 0x00, 0x64, 0x00, 0xa0, 0x00,
            0xa0, 0x00, 0xdc, 0x00, 0xdc, 0x00, 0x00, 0x00, 0x76]
    }

    pub(crate) fn snapshot_for_test() -> Snapshot {
        let target = discover_with(&[interface("gui-regression")]).remove(0);
        read_with(&target, true, |packet| Some(match packet[1] {
            INFO => info_frame(74),
            DPI_TABLE => captured_table_frame(),
            RATE => rate_frame(2),
            _ => panic!("unexpected query"),
        })).unwrap()
    }

    #[test]
    fn read_request_matches_the_captured_packet() {
        let expected = [0, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(read_request(INFO), expected);
        assert_eq!(read_request(RATE)[1], 0x12);
        assert_eq!(read_request(DPI_TABLE)[1], 0x13);
    }

    #[test]
    fn captured_reply_is_accepted_with_its_percentage() {
        let captured = [0x00, 0x10, 0x00, 0x01, 0x0b, 0x4d, 0x32, 0x32, 0x30, 0x84, 0x01,
            0x11, 0x01, 0x00, 0x5b, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xd4];
        assert_eq!(checksum(&captured), 0xd4);
        let sample = battery(&captured).unwrap();
        assert_eq!(sample.percent, Some(91));
        assert_eq!(sample.charging, Some(false));
    }

    /// 2026-12-10 插线充电时抓到的同一命令回帧：`[13]` 由 0 变 1、`[14]` 报 100。
    /// 100 是充电态的固定读数，不发布为剩余电量。
    #[test]
    fn captured_charging_reply_hides_the_placeholder_percentage() {
        let captured = [0x00, 0x10, 0x00, 0x01, 0x0b, 0x4d, 0x32, 0x32, 0x30, 0x84, 0x01,
            0x11, 0x01, 0x01, 0x64, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xde];
        assert_eq!(checksum(&captured), 0xde);
        let sample = battery(&captured).unwrap();
        assert_eq!(sample.percent, None);
        assert_eq!(sample.charging, Some(true));
        assert_eq!(sample.display_percent(), None);
    }

    /// 2026-12-10 拔线后立刻抓到的回帧：`[13]` 回到 0、`[14]` 从充电态的 100 落到真实值 94。
    #[test]
    fn captured_unplugged_reply_reports_the_real_percentage_again() {
        let captured = [0x00, 0x10, 0x00, 0x01, 0x0b, 0x4d, 0x32, 0x32, 0x30, 0x84, 0x01,
            0x11, 0x01, 0x00, 0x5e, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xd7];
        assert_eq!(checksum(&captured), 0xd7);
        let sample = battery(&captured).unwrap();
        assert_eq!(sample.percent, Some(94));
        assert_eq!(sample.charging, Some(false));
    }

    /// 充电位只解释 0/1；别的新值不能猜成“正在充电”。
    #[test]
    fn unknown_charge_flag_stays_unknown() {
        for flag in 2..=0xffu8 {
            let mut frame = info_frame(80);
            frame[CHARGING] = flag;
            frame[LENGTH - 1] = checksum(&frame);
            assert_eq!(battery(&frame).unwrap().charging, None, "flag {flag}");
        }
    }

    #[test]
    fn battery_requires_model_echo_checksum_and_full_length() {
        for percent in [0, 1, 50, 91, 100].into_iter().map(|p| p as u8) {
            assert_eq!(battery(&info_frame(percent)).unwrap().percent, Some(percent));
        }
        assert!(battery(&info_frame(101)).is_none());
        for end in 0..LENGTH { assert!(battery(&info_frame(80)[..end]).is_none()); }
        let mut extended = info_frame(80);
        extended.push(0);
        assert!(battery(&extended).is_none());

        let wrong_checksum = { let mut frame = info_frame(80); frame[LENGTH - 1] ^= 0xff; frame };
        assert!(battery(&wrong_checksum).is_none());
        let wrong_model = { let mut frame = info_frame(80); frame[5] = b'E'; frame[LENGTH - 1] = checksum(&frame); frame };
        assert!(battery(&wrong_model).is_none());
        let trailing = { let mut frame = info_frame(80); frame[20] = 0x01; frame[LENGTH - 1] = checksum(&frame); frame };
        assert!(battery(&trailing).is_none());
        for command in [0x11u8, 0x13, 0x00] {
            let mut frame = info_frame(80); frame[1] = command; frame[LENGTH - 1] = checksum(&frame);
            assert!(battery(&frame).is_none());
        }
    }

    #[test]
    fn reply_status_follows_the_captured_acknowledgements() {
        assert_eq!(status(&info_frame(50), INFO), Some(Status::Data));
        assert_eq!(status(&rate_frame(2), RATE), Some(Status::Data));

        let accepted = { let mut frame = write_request(SET_RATE, 1, &[2]).unwrap().to_vec();
            frame[2] = 0x00; frame };
        assert_eq!(status(&accepted, SET_RATE), Some(Status::Data));
        let refused = { let mut frame = write_request(SET_RATE, 1, &[3]).unwrap().to_vec();
            frame[2] = 0x03; frame };
        assert_eq!(status(&refused, SET_RATE), Some(Status::Ack));
        let pending = { let mut frame = rate_frame(0); frame[2] = 0x01; frame[3] = 0x00; frame };
        assert_eq!(status(&pending, RATE), Some(Status::Pending));
        let rejected = { let mut frame = write_request(SET_RATE, 1, &[0]).unwrap().to_vec();
            frame[2] = 0x02; frame[3] = 0xff; frame };
        assert_eq!(status(&rejected, SET_RATE), Some(Status::Rejected));
        assert_eq!(status(&refused, SET_DPI), None);
    }

    #[test]
    fn write_requests_keep_the_official_length_fields() {
        let rate = write_request(SET_RATE, 1, &[2]).unwrap();
        assert_eq!(&rate[..6], &[0x00, 0x02, 0x00, 0x01, 0x01, 0x02]);
        assert_eq!(rate[LENGTH - 1], 2);

        // 整表写入：表头 + 每档 4 字节，`[4]` 仍是官方的常量 0x25。
        let table = dpi_table(&captured_table_frame()).unwrap();
        let packet = dpi_packet(table.active, &table.stages).unwrap();
        assert_eq!(&packet[..10], &[0x00, 0x03, 0x00, 0x01, 0x25, 0x16, 0x10, 0x00, 0x10, 0x00]);
        assert_eq!(&packet[26..30], &[0xdc, 0x00, 0xdc, 0x00]);
        assert_eq!(packet[30], 0);
        assert_eq!(packet[31], 0);
        assert_eq!(packet[LENGTH - 1], checksum(&packet));

        // 切换当前档只改表头，数值不动。
        let switched = dpi_packet(2, &table.stages).unwrap();
        assert_eq!(switched[5], 0x26);
        assert_eq!(&switched[6..LENGTH - 1], &packet[6..LENGTH - 1]);
        assert_eq!(switched[LENGTH - 1], checksum(&switched));

        // 改一档的数值：只影响该档，当前档不变。
        let edited = with_stage(&table, 2, 2500, 2500).unwrap();
        let packet = dpi_packet(table.active, &edited).unwrap();
        assert_eq!(&packet[14..18], &[0x32, 0x00, 0x32, 0x00]);
        assert_eq!(packet[5], 0x16);
        assert!(with_stage(&table, 6, 1600, 1600).is_none());
        assert!(dpi_packet(6, &table.stages).is_none());
        assert!(dpi_packet(table.active, &[(1610, 1600)]).is_none());
    }

    #[test]
    fn captured_dpi_table_yields_six_stages_and_the_active_index() {
        let frame = captured_table_frame();
        assert_eq!(checksum(&frame), 0x76);
        let table = dpi_table(&frame).unwrap();
        assert_eq!(table.active, 1);
        assert_eq!(table.count, 6);
        assert_eq!(table.stages, vec![(800, 800), (1200, 1200), (2000, 2000),
            (5000, 5000), (8000, 8000), (11000, 11000)]);

        let dpi = dpi_of(&table);
        assert_eq!(dpi.current, Some(1200));
        assert_eq!(dpi.current_y, Some(1200));
        assert_eq!(dpi.active_stage, Some(1));
        assert_eq!(dpi.stages.len(), 6);
        assert_eq!(dpi.stages[5].value, 11000);
        assert_eq!(dpi.stage_y.get(&5), Some(&11000));
        assert_eq!(dpi.values.first(), Some(&DPI_MIN));
        assert_eq!(dpi.values.last(), Some(&DPI_MAX));
        assert_eq!(dpi.max_stages, 0);
        assert!(dpi.writable && dpi.stage_writable && dpi.stage_editable);
        assert_eq!(dpi.write_effect, Some(DpiWriteEffect::Current));
        assert_eq!(dpi.stage_context(), Some(StageContext::Configuration(table.token())));
    }

    #[test]
    fn reported_dpi_values_match_the_write_range_including_independent_y_values() {
        let mut table = dpi_table(&captured_table_frame()).unwrap();
        table.stages[1].1 = 1250;
        let dpi = dpi_of(&table);
        for value in 0..=u16::MAX {
            assert_eq!(dpi.values.contains(&value), raw(value).is_some(), "DPI {value}");
        }
        assert_eq!(dpi.current_y, Some(1250));
        assert!(dpi.values.contains(&1600) && dpi.values.contains(&2500));
    }

    #[test]
    fn dpi_table_rejects_inconsistent_frames() {
        let frame = captured_table_frame();
        for broken in [
            { let mut f = frame.clone(); f[4] = 0x1d; f[LENGTH - 1] = checksum(&f); f },
            { let mut f = frame.clone(); f[5] = 0x60; f[LENGTH - 1] = checksum(&f); f },
            { let mut f = frame.clone(); f[5] = 0x10; f[LENGTH - 1] = checksum(&f); f },
            { let mut f = frame.clone(); f[1] = RATE; f[LENGTH - 1] = checksum(&f); f },
            { let mut f = frame.clone(); f[LENGTH - 1] ^= 0xff; f },
        ] {
            assert!(dpi_table(&broken).is_none());
        }
    }

    #[test]
    fn rate_frames_map_to_hertz_and_back() {
        assert_eq!(rate(&rate_frame(2)), Some(500));
        assert_eq!(rate(&rate_frame(0)), Some(125));
        assert_eq!(rate(&rate_frame(3)), Some(1000));
        assert_eq!(rate(&rate_frame(8)), None);
        assert_eq!(rate_index(250), Some(1));
        assert_eq!(rate_index(500), Some(2));
        // 实机拒收 0（125 Hz）与 3（1000 Hz），因此不放进可写列表。
        assert_eq!(rate_index(125), None);
        assert_eq!(rate_index(1000), None);
        assert_eq!(rate_values(), vec![250, 500]);
        let mut wrong = rate_frame(2);
        wrong[4] = 2;
        wrong[LENGTH - 1] = checksum(&wrong);
        assert_eq!(rate(&wrong), None);
    }

    #[test]
    fn discovery_is_scoped_to_the_vendor_collection_and_keeps_receivers_separate() {
        let first = interface("first");
        let second = interface("second");
        for change in [|i: &mut HidInterface| i.vendor_id = 0x248a,
            |i: &mut HidInterface| i.product_id = 0x5c2e,
            |i: &mut HidInterface| i.usage_page = 0x000c,
            |i: &mut HidInterface| i.usage = 2,
            |i: &mut HidInterface| i.input_len = 8,
            |i: &mut HidInterface| i.output_len = 8,
            |i: &mut HidInterface| i.feature_len = 33,
            |i: &mut HidInterface| i.path = i.path.replace("mi_02", "mi_00")] {
            let mut wrong = first.clone(); change(&mut wrong);
            assert!(discover_with(&[wrong]).is_empty());
        }
        assert!(discover_with(&[first.clone(), first.clone()]).is_empty());

        let targets = discover_with(&[first, second]);
        assert_eq!(targets.len(), 2);
        assert_ne!(targets[0].key, targets[1].key);
        assert_eq!(targets[0].name, "Valkyrie VK M3 lite");
        assert_eq!(targets[0].family, DeviceFamily::Mouse);
    }

    #[test]
    fn read_requires_a_model_echo_and_never_publishes_a_placeholder() {
        let targets = discover_with(&[interface("first")]);
        let target = &targets[0];
        let sample = read_with(target, false, |packet| {
            assert_eq!(packet, read_request(INFO));
            Some(info_frame(67))
        }).unwrap();
        assert_eq!(sample.battery.unwrap().percent, Some(67));
        assert!(sample.connected);
        assert!(!sample.battery_unavailable);
        assert!(!sample.dpi.writable && !sample.polling_rate.writable);
        assert!(sample.battery_at.is_some());

        assert!(read_with(target, false, |_| None).is_err());
        assert!(read_with(target, false, |_| Some(vec![0xff; LENGTH])).is_err());

        let mut wrong = target.clone();
        wrong.backend = BackendId::ReadonlyTable;
        assert!(read_with(&wrong, false, |_| panic!("wrong backend")).is_err());
        let mut wrong_address = target.clone();
        wrong_address.address = 1;
        assert!(read_with(&wrong_address, false, |_| panic!("wrong address")).is_err());
    }

    #[test]
    fn detailed_read_publishes_dpi_and_polling_rate() {
        let targets = discover_with(&[interface("first")]);
        let target = &targets[0];
        let table = captured_table_frame();
        let sample = read_with(target, true, |packet| Some(match packet[1] {
            INFO => info_frame(74),
            DPI_TABLE => table.clone(),
            _ => rate_frame(2),
        })).unwrap();
        assert_eq!(sample.battery.unwrap().percent, Some(74));
        assert_eq!(sample.dpi.current, Some(1200));
        assert_eq!(sample.dpi.stages.len(), 6);
        assert_eq!(sample.polling_rate.current, Some(500));
        assert_eq!(sample.polling_rate.values, vec![250, 500]);
        assert!(sample.polling_rate.writable);
        assert_eq!(sample.polling_rate.connection, Some(PollingRateConnection::Wireless));

        // 休眠时设置类命令一律回 02 FF：此时不发布任何可写能力。
        let asleep = read_with(target, true, |packet| {
            if packet[1] == INFO { return Some(info_frame(74)); }
            let mut frame = vec![0u8; LENGTH];
            frame[1] = packet[1];
            frame[2] = 0x02;
            frame[3] = 0xff;
            Some(frame)
        }).unwrap();
        assert!(asleep.dpi.stages.is_empty() && !asleep.dpi.writable);
        assert!(!asleep.polling_rate.writable && asleep.polling_rate.current.is_none());
    }

    #[test]
    fn every_write_rechecks_model_and_sends_no_set_on_identity_failure() {
        for bad in [None, Some(vec![0; LENGTH]), Some({
            let mut frame = info_frame(80);
            frame[5..9].copy_from_slice(b"E023");
            frame[LENGTH - 1] = checksum(&frame);
            frame
        })] {
            for change in [Change::Dpi(1600), Change::Rate(500),
                Change::Stage(DpiStage { index: 1, value: 1200 }, StageContext::Configuration(0)),
                Change::Edit(DpiStage { index: 1, value: 1200 }, StageContext::Configuration(0), 1200, 1600, 1600)] {
                let mut calls = 0;
                assert!(apply_with(change, |packet, _| {
                    calls += 1;
                    assert_eq!(packet, read_request(INFO));
                    bad.clone()
                }).is_err());
                assert_eq!(calls, 1);
            }
        }
    }

    #[test]
    fn whole_table_readback_rejects_lost_slots_other_slot_changes_and_wrong_active() {
        let original = dpi_table(&captured_table_frame()).unwrap();
        for defect in 0..4 {
            let mut expected = original.clone();
            expected.stages[1] = (1600, 1600);
            let mut actual = expected.clone();
            match defect {
                0 => { actual.stages.pop(); actual.count -= 1; }
                1 => actual.stages[0].1 = 850,
                2 => actual.active = 2,
                _ => {}
            }
            let mut reads = 0;
            let mut writes = 0;
            let result = apply_with(Change::Dpi(1600), |packet, _| match packet[1] {
                INFO => Some(info_frame(80)),
                DPI_TABLE => {
                    reads += 1;
                    if reads == 1 { return Some(captured_table_frame()); }
                    let mut frame = dpi_packet(actual.active, &actual.stages).unwrap().to_vec();
                    frame[1] = DPI_TABLE;
                    frame[4] = (1 + actual.stages.len() * 4) as u8;
                    Some(frame)
                }
                SET_DPI => {
                    writes += 1;
                    assert_eq!(packet, dpi_packet(expected.active, &expected.stages).unwrap());
                    Some(packet.to_vec())
                }
                _ => panic!("unexpected command"),
            });
            assert_eq!(writes, 1);
            assert_eq!(result.is_ok(), defect == 3);
        }
    }
}
