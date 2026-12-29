use super::*;
use crate::settings::{DisplayArea, WidgetStyle};
use crate::taskbar_widget::desktop;
use crate::ui::feedback::text;

fn cell(p: &mut Painter, ui: &mut Ui, area: R, act: Act, checked: bool) {
    if ui.hover == Some(act) {
        p.round(area.inset(3.), 6., p.t.accent_soft);
    }
    p.checkbox(
        R::new(area.cx() - 8., area.cy() - 8., 16., 16.),
        checked,
        true,
    );
    ui.hot(area, act);
}

pub(super) fn settings_display(p: &mut Painter, ui: &mut Ui, d: &Data, c: &mut Cursor) {
    let cfg = d.cfg;
    let t = p.t;
    let h = 48.;
    c.h2(p, text("显示位置", "Show devices in"), true);
    let columns = [
        (Some(DisplayArea::Home), text("首页", "Home")),
        (Some(DisplayArea::Panel), text("快速面板", "Panel")),
        (Some(DisplayArea::Taskbar), text("任务栏", "Taskbar")),
        (Some(DisplayArea::Desktop), text("小组件", "Widget")),
        (None, text("独立托盘", "Tray")),
    ];
    let count = if cfg.uses_multi_tray_icons() { 5 } else { 4 };
    let rows = (d.readings.len() + cfg.hidden_devices.len()).max(1);
    let card = c.card(p, 40. + h * rows as f32);
    let w = (card.w * 0.62 / count as f32).min(110.);
    let left = card.right() - 10. - count as f32 * w;
    let name_width = left - card.x - 22.;
    let title = R::new(card.x + 17., card.y, name_width, 40.);
    p.text(
        text("设备", "Device"),
        title,
        12.,
        false,
        t.text2,
        Align::Left,
    );
    for (j, (_, name)) in columns[..count].iter().enumerate() {
        let label = if w < 60. && j == 1 {
            text("面板", "Panel")
        } else {
            name
        };
        p.text(
            label,
            R::new(left + w * j as f32, card.y, w, 40.),
            if w < 60. { 11. } else { 12. },
            false,
            t.text2,
            Align::Center,
        );
    }
    p.hline(card.x, card.right(), card.y + 40., t.border);
    if d.readings.is_empty() && cfg.hidden_devices.is_empty() {
        p.text(
            text(
                "连接设备后可选择显示位置",
                "Connect a device to choose where it appears",
            ),
            R::new(card.x, card.y + 40., card.w, h),
            13.,
            false,
            t.text2,
            Align::Center,
        );
    }
    for (i, r) in d.readings.iter().enumerate() {
        let y = card.y + 40. + i as f32 * h;
        if i > 0 {
            p.hline(card.x + 14., card.right() - 14., y, t.border);
        }
        let icon = if name_width > 140. { 28. } else { 0. };
        if icon > 0. {
            crate::ui::panel_icons::draw(
                p,
                crate::ui::panel_icons::Icon::Device(cfg.device_kind(r)),
                R::new(title.x, y + 14., 20., 20.),
                t.text2,
                0.,
            );
        }
        let x = title.x + icon;
        let name = cfg.device_name(r);
        p.text(
            name,
            R::new(x, y + 4., name_width - icon, 21.),
            13.,
            true,
            t.text,
            Align::Left,
        );
        let status = if !r.connected {
            text("已断开", "Disconnected").into()
        } else {
            let mut value = r
                .display_percent()
                .map_or_else(|| "—".into(), |v| v.label(true));
            if r.is_charging() {
                value.push_str(text(" · 充电中", " · Charging"));
            }
            value
        };
        p.text(
            &status,
            R::new(x, y + 23., name_width - icon, 19.),
            11.5,
            false,
            if r.is_low_below(cfg.low_battery_threshold_for(&r.key)) {
                t.red
            } else {
                t.text2
            },
            Align::Left,
        );
        if let Ok(id) = u64::from_str_radix(&r.key, 16) {
            for (j, &(place, _)) in columns[..count].iter().enumerate() {
                let (act, checked) = match place {
                    Some(area) => (Act::ToggleArea(id, area), cfg.visible_in(area, &r.key)),
                    None => (Act::ToggleMultiTray(id), cfg.device_in_tray_multi(&r.key)),
                };
                cell(p, ui, R::new(left + w * j as f32, y, w, h), act, checked);
            }
        }
    }
    for (i, (key, name)) in cfg.hidden_devices.iter().enumerate() {
        let Ok(id) = u64::from_str_radix(key, 16) else {
            continue;
        };
        let y = card.y + 40. + (d.readings.len() + i) as f32 * h;
        p.hline(card.x + 14., card.right() - 14., y, t.border);
        let label = if name.is_empty() { key } else { name };
        p.text(
            label,
            R::new(title.x, y, card.w - 240., h),
            13.,
            true,
            t.text2,
            Align::Left,
        );
        p.text(
            text("已隐藏", "Hidden"),
            R::new(card.right() - 207., y, 80., h),
            12.,
            false,
            t.text2,
            Align::Right,
        );
        button(
            p,
            ui,
            R::new(card.right() - 110., y + 9., 96., 30.),
            text("恢复显示", "Restore"),
            false,
            Act::RestoreDevice(id),
        );
    }
    c.y = card.bottom() + 12.;
    p.text(text("显示位置不影响提醒与历史记录。", "Visibility does not affect alerts or history."),
        R::new(c.x, c.y, c.w, 22.), 12., false, t.text2, Align::Left);
    c.y += 22.;
}

pub(super) fn settings_desktop(p: &mut Painter, ui: &mut Ui, d: &Data, c: &mut Cursor) {
    let cfg = d.cfg;
    let t = p.t;
    c.h2(p, text("桌面小组件", "Desktop widget"), true);

    let mut prefs = cfg.desktop.clone();
    ui.preview_desktop(&mut prefs);
    let preview = c.w >= 750.;
    let width = if preview { c.w - 293. } else { c.w };
    let card = c.card_w(p, width, layout::ROW_H * 5.);
    let row = |i: f32| row_area(card, card.y + i * layout::ROW_H);
    let area = row(0.);
    let hint = if width < 470. {
        text("无读数时自动隐藏", "Hides when empty")
    } else {
        text(
            "拖动调整位置，双击打开首页，右键进入设置",
            "Drag to move, double-click for Home, right-click for settings",
        )
    };
    let ctl = row_label(
        p,
        area,
        text("显示桌面小组件", "Show desktop widget"),
        Some(hint),
        40.,
    );
    let sw = R::new(ctl.x, ctl.cy() - 10., 40., 20.);
    p.switch(sw, prefs.enabled, true);
    ui.hot(sw.inset(-5.), Act::ToggleDesktop);
    row_rule(p, card, area);
    let area = row(1.);
    let ctl = row_label(
        p,
        area,
        text("显示样式", "Style"),
        None,
        (area.w * 0.7).min(276.),
    );
    let styles = [WidgetStyle::Mini, WidgetStyle::Compact, WidgetStyle::Card];
    segmented(
        p,
        ui,
        R::new(ctl.x, ctl.cy() - 16., ctl.w, 32.),
        &[
            text("极简", "Mini"),
            text("紧凑", "Compact"),
            text("卡片", "Card"),
        ],
        styles.iter().position(|s| *s == prefs.style).unwrap_or(1),
        |i| Act::DesktopStyle(styles[i]),
    );
    row_rule(p, card, area);
    for (index, label, slide, value, f) in [
        (
            2.,
            text("小组件大小", "Widget size"),
            Slide::DesktopScale,
            prefs.scale,
            prefs.scale_fraction(),
        ),
        (
            3.,
            text("背景不透明度", "Opacity"),
            Slide::Opacity,
            prefs.opacity,
            (prefs.opacity as f32 - 20.) / 80.,
        ),
    ] {
        let area = row(index);
        let size = slide == Slide::DesktopScale;
        let locked = size && prefs.locked;
        let ctl = row_label(
            p,
            area,
            label,
            size.then_some(if locked {
                text("已锁定位置和大小", "Size and position locked")
            } else if area.w > 510. {
                text(
                    "拖动小组件边缘或四角 · 75% – 200%",
                    "Drag edges or corners · 75% – 200%",
                )
            } else {
                "75% – 200%"
            }),
            (area.w - 112.).clamp(135., 276.),
        );
        let reset = if size { 64. } else { 0. };
        let track = R::new(ctl.x, ctl.cy() - 10., ctl.w - 51. - reset, 20.);
        p.slider(track, f, !locked);
        if !locked {
            ui.hot(track, Act::SetSlide(slide, f));
        }
        p.text(
            &format!("{value}%"),
            R::new(track.right(), ctl.y, 50., ctl.h),
            13.,
            false,
            t.text,
            Align::Right,
        );
        if size {
            button(
                p,
                ui,
                R::new(ctl.right() - 56., ctl.cy() - 15., 56., 30.),
                if locked {
                    text("解锁", "Unlock")
                } else {
                    text("重置", "Reset")
                },
                false,
                if locked {
                    Act::UnlockDesktop
                } else {
                    Act::ResetDesktopScale
                },
            );
        }
        row_rule(p, card, area);
    }
    let area = row(4.);
    row_label(
        p,
        area,
        text("小组件位置", "Widget position"),
        Some(text(
            "在小组件上可固定位置或置顶",
            "Lock or pin directly on the widget",
        )),
        114.,
    );
    button(
        p,
        ui,
        R::new(area.right() - 114., area.cy() - 15., 114., 30.),
        text("重置位置", "Reset position"),
        false,
        Act::ResetDesktopPosition,
    );
    let area = if preview {
        R::new(card.right() + 13., card.y, 280., card.h)
    } else {
        R::new(c.x, card.bottom() + 12., c.w, card.h)
    };
    desktop::preview(p, area, d.readings, cfg, &prefs);
    c.y = area.bottom();
}
