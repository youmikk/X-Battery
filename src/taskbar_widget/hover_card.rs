//! Reference-style battery card: layout from the user's BatteryHub cards.rs;
//! rounded alpha/shadow adapted from Quiet Battery band_hover.rs (PolyForm
//! Noncommercial; see assets/taskbar-icons/LICENSE and NOTICE).
use super::{icons, render::Raster};
use crate::ui::gfx::{self, Align, Canvas, Fonts, R};
use crate::{
    history::ReferenceForecast,
    tray_prefs::TrayKind,
    win32::{Handle, Rect},
};
use std::{mem, ptr};
use winapi::shared::windef::{HDC, HGDIOBJ};
use winapi::um::{wingdi as gd, winuser as wu};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Details {
    pub name: String,
    pub connection: String,
    pub updated: Option<u64>,
    pub forecast: Option<ReferenceForecast>,
    pub history_enabled: bool,
    pub full: bool,
}

pub(super) struct HoverCard {
    window: Handle,
    last: Option<(
        Details,
        Option<crate::device::BatteryPercent>,
        bool,
        TrayKind,
        bool,
        Rect,
        u32,
        u64,
    )>,
    fonts: Option<Fonts>,
    digits: Option<Fonts>,
    canvas: Canvas,
}

impl Default for HoverCard {
    fn default() -> Self {
        Self {
            window: ptr::null_mut(),
            last: None,
            fonts: Fonts::from_candidates(&["Microsoft YaHei UI", "Segoe UI", "Arial"]),
            digits: Fonts::from_candidates(&["Segoe UI", "Arial"]),
            canvas: Canvas::opaque(),
        }
    }
}

pub(super) fn forecast_text(
    details: &Details,
    level: Option<crate::device::BatteryPercent>,
    charging: bool,
    now: u64,
) -> String {
    let en = crate::i18n::english();
    if details.full {
        return if en { "Full" } else { "已充满" }.into();
    }
    if let Some(forecast) = details.forecast.as_ref().filter(|f| {
        f.charging == charging
            && level.is_some_and(|p| p.value == f.level)
            && details
                .updated
                .is_some_and(|at| now >= at && now - at <= 1200)
    }) {
        let duration = duration_text(forecast.seconds, en);
        return match (charging, en) {
            (true, true) => format!("Full in about {duration}"),
            (true, false) => format!("约 {duration} 后充满"),
            (false, true) => format!("About {duration} left"),
            (false, false) => format!("约剩 {duration}"),
        };
    }
    if charging {
        return if en { "Charging" } else { "充电中" }.into();
    }
    if !details.history_enabled {
        return if en {
            "Battery history is off"
        } else {
            "电量历史记录未开启"
        }
        .into();
    }
    if level.is_none() {
        return if en {
            "Waiting for a battery reading"
        } else {
            "等待电量更新"
        }
        .into();
    }
    if en {
        "Time left: not enough data yet"
    } else {
        "剩余时间：数据还不够"
    }
    .into()
}

fn duration_text(seconds: u64, en: bool) -> String {
    let minutes = (seconds.saturating_add(30) / 60).max(1);
    let hours = (minutes + 30) / 60;
    if seconds < 60 {
        return if en { "under 1 min" } else { "不到 1 分钟" }.into();
    }
    if minutes < 60 {
        return if en {
            format!("{minutes} min")
        } else {
            format!("{minutes} 分钟")
        };
    }
    if hours >= 48 {
        return match (en, hours % 24) {
            (true, 0) => format!("{} d", hours / 24),
            (true, _) => format!("{} d {} h", hours / 24, hours % 24),
            (false, 0) => format!("{} 天", hours / 24),
            (false, _) => format!("{} 天 {} 小时", hours / 24, hours % 24),
        };
    }
    if minutes / 60 >= 10 || minutes % 60 == 0 {
        return if en {
            format!("{hours} h")
        } else {
            format!("{hours} 小时")
        };
    }
    if en {
        format!("{} h {} min", minutes / 60, minutes % 60)
    } else {
        format!("{} 小时 {} 分钟", minutes / 60, minutes % 60)
    }
}

fn age_text(updated: Option<u64>, now: u64) -> String {
    let en = crate::i18n::english();
    let Some(age) = updated.map(|at| now.saturating_sub(at)) else {
        return if en {
            "Update time unknown"
        } else {
            "更新时间未知"
        }
        .into();
    };
    match age / 60 {
        0 => if en { "Just now" } else { "刚刚" }.into(),
        minutes @ 1..=59 => {
            if en {
                format!("{minutes} min ago")
            } else {
                format!("{minutes} 分钟前")
            }
        }
        minutes @ 60..=1439 => {
            if en {
                format!("{} h ago", minutes / 60)
            } else {
                format!("{} 小时前", minutes / 60)
            }
        }
        minutes => {
            if en {
                format!("{} d ago", minutes / 1440)
            } else {
                format!("{} 天前", minutes / 1440)
            }
        }
    }
}

struct Surface {
    dc: HDC,
    bitmap: HGDIOBJ,
    old: HGDIOBJ,
    bits: *mut u32,
}
impl Surface {
    fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let dc = gd::CreateCompatibleDC(ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: gd::BITMAPINFO = mem::zeroed();
            info.bmiHeader.biSize = mem::size_of::<gd::BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = ptr::null_mut();
            let bitmap =
                gd::CreateDIBSection(dc, &info, gd::DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                if !bitmap.is_null() {
                    gd::DeleteObject(bitmap as _);
                }
                gd::DeleteDC(dc);
                return None;
            }
            let old = gd::SelectObject(dc, bitmap as _);
            Some(Self {
                dc,
                bitmap: bitmap as _,
                old,
                bits: bits as _,
            })
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            gd::SelectObject(self.dc, self.old);
            gd::DeleteObject(self.bitmap);
            gd::DeleteDC(self.dc);
        }
    }
}

impl HoverCard {
    pub(super) fn hide(&mut self) {
        if !self.window.is_null() {
            unsafe {
                wu::ShowWindow(self.window as _, wu::SW_HIDE);
            }
        }
        self.last = None;
    }
    pub(super) fn show(
        &mut self,
        taskbar: Handle,
        anchor: Rect,
        item: &super::StripItem,
        light: bool,
    ) -> bool {
        let now = crate::snapshot::now_unix();
        let dpi = unsafe { super::GetDpiForWindow(taskbar) }.clamp(96, 480);
        let key = (
            item.details.clone(),
            item.level,
            item.charging,
            item.kind,
            light,
            anchor,
            dpi,
            now / 60,
        );
        let scale = dpi as f32 / 96.0;
        let mut mi: crate::win32::MonitorInfo = unsafe { mem::zeroed() };
        mi.cb_size = mem::size_of_val(&mi) as u32;
        let monitor = unsafe { crate::win32::MonitorFromWindow(taskbar, 2) };
        if unsafe { crate::win32::GetMonitorInfoW(monitor, &mut mi) } == 0 {
            return false;
        }
        if super::focus_guard::foreground_unsettled()
            || super::focus_guard::surface_paused(mi.rc_monitor)
        {
            self.hide();
            return false;
        }
        if self.last.as_ref() == Some(&key) {
            return true;
        }
        let Some(raster) = self.render(item, light, scale, now) else {
            return false;
        };
        if self.window.is_null() {
            self.window = create_window();
        }
        if self.window.is_null() {
            return false;
        }
        let summary = format!(
            "{}\n{}\n{}\n{}\n{}",
            item.details.name,
            item.details.connection,
            item.level
                .map(|p| p.label(true))
                .unwrap_or_else(|| "—".into()),
            forecast_text(&item.details, item.level, item.charging, now),
            age_text(item.details.updated, now)
        );
        unsafe {
            wu::SetWindowTextW(self.window as _, crate::win32::to_wide(&summary).as_ptr());
        }
        let left = (anchor.left + (anchor.width() - raster.width) / 2).clamp(
            mi.rc_work.left,
            (mi.rc_work.right - raster.width).max(mi.rc_work.left),
        );
        let gap = (5.0 * scale).round() as i32;
        let top = if anchor.top - raster.height - gap >= mi.rc_work.top {
            anchor.top - raster.height - gap
        } else {
            anchor.bottom + gap
        };
        let top = top.clamp(
            mi.rc_monitor.top,
            (mi.rc_monitor.bottom - raster.height).max(mi.rc_monitor.top),
        );
        if !super::paint_raster(self.window, &raster, (left, top)) {
            return false;
        }
        let shown = unsafe {
            wu::SetWindowPos(
                self.window as _,
                wu::HWND_TOPMOST,
                0,
                0,
                0,
                0,
                wu::SWP_NOMOVE
                    | wu::SWP_NOSIZE
                    | wu::SWP_SHOWWINDOW
                    | wu::SWP_NOACTIVATE
                    | wu::SWP_NOOWNERZORDER,
            )
        } != 0;
        if shown {
            self.last = Some(key);
        }
        shown
    }

    fn render(
        &mut self,
        item: &super::StripItem,
        light: bool,
        scale: f32,
        now: u64,
    ) -> Option<Raster> {
        let fonts = self.fonts.as_mut()?;
        let digits = self.digits.as_mut()?;
        let mut theme = if light {
            crate::ui::theme::LIGHT
        } else {
            crate::ui::theme::DARK
        };
        theme.card = if light { 0xFFF9F9F9 } else { 0xFF262626 };
        theme.text = if light { 0xFF182B40 } else { 0xFFF2F5F8 };
        theme.text2 = if light { 0xFF536B88 } else { 0xFFB7C7D9 };
        let w = 324.0;
        let h = 100.0;
        let shadow = 8.0;
        let width = ((w + 2.0 * shadow) * scale).round() as i32;
        let height = ((h + 2.0 * shadow) * scale).round() as i32;
        let surface = Surface::new(width, height)?;
        let dc = self.canvas.ensure(surface.dc as isize, width, height);
        if dc == 0 {
            return None;
        }
        let name = &item.details.name;
        let status = forecast_text(&item.details, item.level, item.charging, now);
        let age = age_text(item.details.updated, now);
        self.canvas.paint(
            fonts,
            &theme,
            scale,
            0.0,
            width as f32 / scale,
            height as f32 / scale,
            |p| {
                p.rect(
                    R::new(0.0, 0.0, width as f32 / scale, height as f32 / scale),
                    theme.card,
                );
                p.text(
                    name,
                    R::new(shadow + 41.0, shadow + 10.0, 146.0, 24.0),
                    14.0,
                    false,
                    theme.text,
                    Align::Left,
                );
                p.text(
                    &item.details.connection,
                    R::new(shadow + 197.0, shadow + 10.0, w - 213.0, 24.0),
                    12.0,
                    false,
                    theme.text2,
                    Align::Right,
                );
                p.text(
                    &status,
                    R::new(shadow + 126.0, shadow + 41.0, w - 142.0, 21.0),
                    13.0,
                    false,
                    if item.details.forecast.is_some() {
                        theme.text
                    } else {
                        theme.text2
                    },
                    Align::Right,
                );
                p.text(
                    &age,
                    R::new(shadow + 126.0, shadow + 62.0, w - 142.0, 17.0),
                    12.0,
                    false,
                    theme.text2,
                    Align::Right,
                );
                let bar = R::new(shadow + 16.0, shadow + 84.0, w - 32.0, 4.0);
                p.round(bar, 2.0, if light { 0xFFE0E6E1 } else { 0xFF49544E });
                if let Some(level) = item.level {
                    if level.value > 0 {
                        let color = if level.value < 20 {
                            0xFFE84A4A
                        } else if level.value < 60 {
                            0xFFEAB025
                        } else {
                            if light {
                                0xFF128019
                            } else {
                                0xFF54C562
                            }
                        };
                        p.round(
                            R::new(
                                bar.x,
                                bar.y,
                                (bar.w * f32::from(level.value) / 100.0).max(4.0),
                                bar.h,
                            ),
                            2.0,
                            color,
                        );
                    }
                }
            },
        );
        self.canvas.paint(
            digits,
            &theme,
            scale,
            0.0,
            width as f32 / scale,
            height as f32 / scale,
            |p| {
                let label = item
                    .level
                    .map(|p| p.label(true))
                    .unwrap_or_else(|| "—%".into());
                p.text(
                    &label,
                    R::new(shadow + 15.0, shadow + 38.0, 118.0, 41.0),
                    29.0,
                    true,
                    theme.text,
                    Align::Left,
                );
            },
        );
        gfx::blit(surface.dc as isize, dc, width, height);
        unsafe {
            gd::GdiFlush();
        }
        let mut pixels =
            unsafe { std::slice::from_raw_parts(surface.bits, (width * height) as usize) }.to_vec();
        let icon_h = (21.0 * scale).round() as i32;
        let icon_w = icons::width(item.kind, icon_h);
        let mask = icons::draw(item.kind, icon_h);
        let (ix, iy) = (
            ((shadow + 16.0) * scale).round() as i32,
            ((shadow + 11.0) * scale).round() as i32,
        );
        for y in 0..icon_h {
            for x in 0..icon_w {
                let a = mask[(y * icon_w + x) as usize].clamp(0.0, 1.0);
                let index = ((iy + y) * width + ix + x) as usize;
                let dst = pixels[index];
                let color = theme.text2;
                let blend = |shift: u32| {
                    let d = ((dst >> shift) & 255) as f32;
                    let s = ((color >> shift) & 255) as f32;
                    (d + (s - d) * a).round() as u32
                };
                pixels[index] = (blend(16) << 16) | (blend(8) << 8) | blend(0);
            }
        }
        round_pixels(
            &mut pixels,
            width,
            scale,
            shadow,
            w,
            h,
            if light { 0xFFD6D6D6 } else { 0xFF464646 },
        );
        Some(Raster {
            width,
            height,
            pixels,
        })
    }
}

impl Drop for HoverCard {
    fn drop(&mut self) {
        if !self.window.is_null() {
            unsafe {
                wu::DestroyWindow(self.window as _);
            }
        }
    }
}

fn create_window() -> Handle {
    unsafe {
        let class = crate::win32::to_wide("XBatteryHoverCard");
        let module = crate::win32::GetModuleHandleW(ptr::null()) as _;
        let mut wc: wu::WNDCLASSW = mem::zeroed();
        wc.hInstance = module;
        wc.lpfnWndProc = Some(card_proc);
        wc.lpszClassName = class.as_ptr();
        wu::RegisterClassW(&wc);
        wu::CreateWindowExW(
            wu::WS_EX_LAYERED | wu::WS_EX_NOACTIVATE | wu::WS_EX_TOOLWINDOW | wu::WS_EX_TRANSPARENT,
            class.as_ptr(),
            ptr::null(),
            wu::WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            module,
            ptr::null_mut(),
        ) as _
    }
}
unsafe extern "system" fn card_proc(
    hwnd: winapi::shared::windef::HWND,
    msg: u32,
    wp: usize,
    lp: isize,
) -> isize {
    match msg {
        wu::WM_NCHITTEST => wu::HTTRANSPARENT as isize,
        wu::WM_MOUSEACTIVATE => wu::MA_NOACTIVATE as isize,
        _ => wu::DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// Quiet Battery's signed-distance rounded panel and soft shadow, on native-size pixels.
fn round_pixels(
    pixels: &mut [u32],
    width: i32,
    scale: f32,
    shadow: f32,
    w: f32,
    h: f32,
    edge: u32,
) {
    let radius = 15.0 * scale;
    let cx = (shadow + w / 2.0) * scale;
    let cy = (shadow + h / 2.0) * scale;
    let hw = w * scale / 2.0 - radius;
    let hh = h * scale / 2.0 - radius;
    let distance = |x: f32, y: f32| {
        let dx = (x - cx).abs() - hw;
        let dy = (y - cy).abs() - hh;
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
    };
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let x = (i % width as usize) as f32 + 0.5;
        let y = (i / width as usize) as f32 + 0.5;
        let d = distance(x, y);
        if d <= -1.5 {
            *pixel |= 0xFF000000;
            continue;
        }
        let coverage = (0.5 - d).clamp(0.0, 1.0);
        let stroke = coverage - (-0.5 - d).clamp(0.0, 1.0);
        let shade = (1.0 - distance(x, y - 2.0 * scale) / radius)
            .clamp(0.0, 1.0)
            .powi(3)
            * 0.16;
        let alpha = ((coverage + shade * (1.0 - coverage)) * 255.0).round() as u32;
        let channel = |s: u32| {
            (((((*pixel >> s) & 255) as f32) * (coverage - stroke)
                + (((edge >> s) & 255) as f32) * stroke)
                .round() as u32)
                .min(alpha)
        };
        *pixel = (alpha << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forecast_requires_matching_fresh_reading() {
        let mut d = Details {
            history_enabled: true,
            updated: Some(10000),
            forecast: Some(ReferenceForecast {
                seconds: 806400,
                level: 100,
                charging: false,
                early: false,
            }),
            ..Default::default()
        };
        let p = Some(crate::device::BatteryPercent {
            value: 100,
            approximate: false,
        });
        assert!(forecast_text(&d, p, false, 10000).contains("9"));
        assert!(!forecast_text(&d, p, false, 11201).contains("9"));
        assert!(!forecast_text(&d, p, true, 10000).contains("9"));
        d.forecast = None;
        assert!(!forecast_text(&d, p, false, 10000).contains("9"));
    }
    #[test]
    fn rendered_card_is_native_size_and_premultiplied() {
        let item = super::super::StripItem {
            level: Some(crate::device::BatteryPercent {
                value: 100,
                approximate: false,
            }),
            charging: false,
            kind: TrayKind::Mouse,
            low_threshold: 20,
            tooltip: String::new(),
            details: Details {
                name: "AOC GM3323D".into(),
                connection: "2.4 GHz 接收器".into(),
                history_enabled: true,
                ..Default::default()
            },
        };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let mut card = HoverCard::default();
            let frame = card.render(&item, true, scale, 10000).unwrap();
            assert_eq!(frame.width, (340.0 * scale).round() as i32);
            assert!(frame.pixels.iter().any(|p| p >> 24 == 255));
            for p in &frame.pixels {
                assert!([0, 8, 16].into_iter().all(|s| ((p >> s) & 255) <= p >> 24));
            }
        }
    }
}
