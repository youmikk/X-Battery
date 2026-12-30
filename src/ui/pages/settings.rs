use super::*;

// ───────────────────────── 设置页 ─────────────────────────

use crate::ui::feedback::text;
mod about;
mod battery;
mod data;
mod device_tools;
mod dialogs;
mod general;
mod support;
mod tray;
pub use dialogs::{draw_close_dialog, draw_onboarding_dialog};

fn sections() -> [(SettingsSection, &'static str, &'static str); SettingsSection::COUNT] {
    use SettingsSection::*;
    [
        (General, crate::tr!("常规"), "\u{E713}"),
        (Display, text("设备显示", "Devices"), "\u{E772}"),
        (Desktop, text("桌面小组件", "Widget"), "\u{E8A9}"),
        (Tray, text("托盘与任务栏", "Tray & taskbar"), "\u{E7F4}"),
        (Battery, text("电量与提醒", "Battery"), "\u{EBA5}"),
        (Data, text("数据与存储", "Storage"), "\u{E7B8}"),
        (Support, text("设备适配", "Device support"), "\u{E90F}"),
        (DeviceTools, text("设备工具", "Device tools"), "\u{E943}"),
        (About, text("关于与反馈", "About & help"), "\u{E946}"),
    ]
}

pub fn settings_header(p: &mut Painter, ui: &mut Ui, d: &Data, f: &Frame) {
    let (rail, body) = f.settings_columns();
    let header = R::new(
        0.0,
        layout::CONTENT_TOP,
        f.viewport.w,
        rail.y - layout::CONTENT_TOP,
    );
    p.rect(header, p.t.bg);
    ui.chrome_hot(header, Act::None);
    let mut c = Cursor {
        x: rail.x,
        y: f.content.y,
        w: body.right() - rail.x,
    };
    let previous = ui.settings_back_page();
    let content_hits = ui.hots.len();
    page_heading(p, ui, &mut c, crate::tr!("设置"), Some(Act::Nav(previous)));
    ui.chrome.extend(ui.hots.drain(content_hits..));
    ui.chrome_hot(rail, Act::None);
    let wide = rail.w > 140.;
    let step = ((rail.h - 36.) / SettingsSection::COUNT as f32).clamp(32., 46.);
    let mut y = rail.y + 4.;
    for (section, label, glyph) in sections() {
        if matches!(section, SettingsSection::Display | SettingsSection::Data) {
            p.hline(rail.x + 8., rail.right() - 8., y + 4., p.t.border);
            y += 10.;
        }
        let r = R::new(rail.x, y, rail.w, step - 4.);
        let act = Act::SettingsSection(section);
        let on = section == ui.settings_section;
        if on {
            p.round(r, 8., with_alpha(p.t.accent, 0x20));
            p.round(R::new(r.x, r.cy() - 9., 3., 18.), 1.5, p.t.accent);
        } else if ui.hover == Some(act) {
            p.round(r, 8., p.t.card_hover);
        }
        let fg = if on { p.t.text } else { p.t.text2 };
        let icon = wide && p.fluent_icon(glyph, R::new(r.x + 13., r.cy() - 10., 20., 20.), 16., fg);
        let indent = if icon { 43. } else { 12. };
        p.text(
            label,
            R::new(r.x + indent, r.y, r.w - indent - 10., r.h),
            if wide { 13.5 } else { 12. },
            on,
            fg,
            Align::Left,
        );
        if matches!(section, SettingsSection::About | SettingsSection::Support) && d.feedback_unread > 0 {
            p.dot(r.right() - 9., r.cy(), 3.2, p.t.red);
        }
        ui.chrome_hot(r, act);
        y += step;
    }
}

pub(super) fn settings(p: &mut Painter, ui: &mut Ui, d: &Data, _f: &Frame, c: &mut Cursor) {
    match ui.settings_section {
        SettingsSection::General => general::draw(p, ui, d, c),
        SettingsSection::Display => super::display::settings_display(p, ui, d, c),
        SettingsSection::Desktop => super::display::settings_desktop(p, ui, d, c),
        SettingsSection::Tray => tray::draw(p, ui, d, c),
        SettingsSection::Support => support::draw(p, ui, d, c),
        SettingsSection::DeviceTools => device_tools::draw(p, ui, c),
        SettingsSection::Battery => battery::draw(p, ui, d, c),
        SettingsSection::Data => data::draw(p, ui, d, c),
        SettingsSection::About => about::draw(p, ui, d, c),
    }
}

const FEEDBACK_ROW_H: f32 = 74.0;

fn feedback_row(
    p: &mut Painter, ui: &mut Ui, row: R,
    (icon, title, description, label, act): (Option<crate::ui::feedback_icons::Icon>, &str, &str, &str, Act),
    unread: usize,
) {
    use crate::ui::feedback_icons;
    let t = p.t;
    let light = t.bg == crate::ui::theme::LIGHT.bg;
    let sunken = if light { 0xFFF5F7F4 } else { t.bg_sunken };
    let hover = if light { 0xFFF3F6F0 } else { t.card_hover };
    let has_unread = act == Act::FeedbackHistory && unread > 0;
    let text_x = if let Some(icon) = icon {
        let icon_box = R::new(row.x + 18.0, row.cy() - 17.5, 35.0, 35.0);
        p.round(icon_box, 8.0, sunken);
        feedback_icons::draw(p, icon,
            R::new(icon_box.cx() - 10.0, icon_box.cy() - 10.0, 20.0, 20.0), t.text2);
        if has_unread {
            p.dot(icon_box.right() - 3.0, icon_box.y + 3.0, 4.0, t.red);
        }
        icon_box.right() + 12.0
    } else {
        row.x + 18.0
    };
    let control = R::new(row.right() - 18.0 - 86.0, row.cy() - 18.0, 86.0, 36.0);
    let text_w = control.x - text_x - 16.0;
    p.text(title, R::new(text_x, row.y + 14.0, text_w, 22.0),
        14.0, false, t.text, Align::Left);
    let unread_desc = if has_unread {
        Some(if crate::i18n::english() {
            format!("{} feedback item(s) have new developer replies", unread)
        } else {
            format!("有 {} 条反馈收到了开发者新回复，点击查看", unread)
        })
    } else {
        None
    };
    p.text(
        unread_desc.as_deref().unwrap_or(description),
        R::new(text_x, row.y + 41.0, text_w, 19.0),
        12.0,
        has_unread,
        if has_unread { t.red } else { t.text2 },
        Align::Left,
    );
    let fill = if ui.hover == Some(act) { hover } else { t.card };
    p.card(control, 8.0, fill, t.border_strong);
    p.text(label, control, 12.0, false, t.text, Align::Center);
    ui.hot(control, act);
    if has_unread {
        p.dot(control.right() - 4.0, control.y + 4.0, 3.5, t.red);
    }
}
