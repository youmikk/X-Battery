use super::*;

pub(super) fn draw(p: &mut Painter, ui: &mut Ui, d: &Data, c: &mut Cursor) {
    use crate::settings::{TrayIconStyle, TraySlot};
    c.h2(p, text("任务栏电量条", "Taskbar battery strip"), true);
    let style = d.cfg.tray_icon_style;
    let show_tray_device = d.cfg.shows_tray_battery_device();
    let is_number = style == TrayIconStyle::BatteryNumber;
    let number_preview = d.cfg.tray_numbers(d.readings).next();
    let show_single_picker = is_number && !d.cfg.tray_multi_icons;
    let rows = 1 + 3 * usize::from(d.cfg.taskbar_widget_enabled);
    let card = c.card(p, layout::ROW_H * rows as f32);
    let mut y = card.y;
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::tr!("在任务栏显示电量"),
            Some(crate::ui::feedback::text("无设备时自动隐藏，可通过托盘打开主页", "Hides with no devices; open Home from the tray")),
            40.0,
        );
        let sw = R::new(ctl.x + 4.0, ctl.cy() - 10.0, 40.0, 20.0);
        p.switch(sw, d.cfg.taskbar_widget_enabled, true);
        ui.hot(sw, Act::Toggle(Pref::TaskbarWidget));
        if d.cfg.taskbar_widget_enabled { row_rule(p, card, area); }
        y += layout::ROW_H;
    }
    if d.cfg.taskbar_widget_enabled {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::ui::feedback::text("任务栏显示位置", "Taskbar position"),
            Some(crate::ui::feedback::text(
                "选择电量条显示在任务栏的左侧或右侧",
                "Place the battery strip on the left or right side of the taskbar",
            )),
            140.0,
        );
        let sel = usize::from(d.cfg.taskbar_widget_position == crate::settings::TaskbarPosition::Right);
        segmented(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, 140.0, 30.0),
            &[
                crate::ui::feedback::text("左侧", "Left"),
                crate::ui::feedback::text("右侧", "Right"),
            ],
            sel,
            |i| {
                Act::SetTaskbarPosition(if i == 0 {
                    crate::settings::TaskbarPosition::Left
                } else {
                    crate::settings::TaskbarPosition::Right
                })
            },
        );
        row_rule(p, card, area);
        y += layout::ROW_H;
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::ui::feedback::text("所在显示器", "Taskbar display"),
            Some(crate::ui::feedback::text(
                "副屏需开启系统多屏任务栏",
                "Enable the taskbar on secondary displays first",
            )),
            200.0,
        );
        drop_button(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, 200.0, 30.0),
            Drop::TaskbarMonitor,
            d,
        );
        row_rule(p, card, area);
        y += layout::ROW_H;
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::ui::feedback::text("自动隐藏无电量设备", "Hide devices without battery"),
            Some(crate::ui::feedback::text(
                "任务栏电量条不显示无电池或暂未读到电量的设备（不再显示「—」）",
                "Skip devices with no battery or unavailable reading on the taskbar",
            )),
            40.0,
        );
        let sw = R::new(ctl.x + 4.0, ctl.cy() - 10.0, 40.0, 20.0);
        p.switch(sw, d.cfg.taskbar_hide_no_battery, true);
        ui.hot(sw, Act::Toggle(Pref::TaskbarHideNoBattery));
    }
    c.y = card.bottom();
    c.h2(p, text("系统托盘", "System tray"), false);
    let rows = 2 + usize::from(is_number) + usize::from(show_single_picker)
        + 2 * usize::from(style.is_dual());
    let card = c.card(p, layout::ROW_H * rows as f32);
    let mut y = card.y;
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p, area,
            text("任务栏显示电量时隐藏托盘图标", "Hide tray icons when the taskbar shows battery levels"),
            Some(if d.cfg.taskbar_widget_enabled {
                text("没有电量读数或电量条不可用时，自动恢复托盘",
                     "Tray icons return when readings or the strip are unavailable")
            } else {
                text("开启任务栏电量条后生效", "Applies when the taskbar battery strip is on")
            }),
            40.0,
        );
        let sw = R::new(ctl.x + 4.0, ctl.cy() - 10.0, 40.0, 20.0);
        p.switch(sw, d.cfg.tray_auto_hide, true);
        ui.hot(sw, Act::Toggle(Pref::TrayAutoHide));
        row_rule(p, card, area);
        y += layout::ROW_H;
    }
    {
        let mut area = row_area(card, y);
        let origin = (area.x, area.cy() - 16.0);
        if style.is_dual() {
            crate::tray_icon::DualIcon::from_readings(d.cfg, d.readings)
                .paint(p, style, origin.0, origin.1);
        } else if let Some(r) = number_preview {
            crate::tray_icon::paint_device_content(
                p, r.display_percent(), r.is_charging(), d.cfg.device_kind(r),
                crate::tray_prefs::TrayContent::Number, p.t, origin,
            );
        } else {
            p.image_rounded(crate::ui::gfx::app_icon_bitmap(),
                R::new(origin.0, origin.1, 32.0, 32.0), 6.0);
        }
        area.x += 46.0;
        area.w -= 46.0;
        let hint = text("托盘可见时使用", "When visible");
        let ctl = row_label(p, area, crate::tr!("托盘显示样式"), Some(hint), 308.0);
        let styles = TrayIconStyle::ALL;
        segmented(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 16.0, ctl.w, 32.0),
            &styles.map(TrayIconStyle::label),
            styles.iter().position(|s| *s == style).unwrap_or(0),
            |i| Act::SetTrayIconStyle(styles[i]),
        );
        if show_tray_device {
            row_rule(p, card, area);
        }
        y += layout::ROW_H;
    }
    if style.is_dual() {
        for slot in TraySlot::BOTH {
            let area = row_area(card, y);
            let first = slot == TraySlot::Primary;
            let hint = if first && style == TrayIconStyle::StackedBatteries {
                crate::tr!("其他设备低电量时，右侧显示红点")
            } else if first {
                crate::tr!("其他设备低电量时，圆心显示红点")
            } else {
                crate::tr!("选择另一位置的设备可交换位置")
            };
            let ctl = row_label(p, area, slot.label(style), Some(hint), 232.0);
            drop_button(
                p, ui, R::new(ctl.x, ctl.cy() - 15.0, ctl.w, 30.0),
                if first { Drop::TrayDevice } else { Drop::TraySecondary }, d,
            );
            if first {
                row_rule(p, card, area);
            }
            y += layout::ROW_H;
        }
    } else if is_number {
        let area = row_area(card, y);
        let hint = if number_preview.is_none() {
            crate::tr!("无读数时显示软件图标")
        } else if d.cfg.tray_multi_icons {
            crate::tr!("为每台开启托盘显示的设备独立显示电量图标（最多 8 个）")
        } else {
            crate::ui::feedback::text("托盘只显示下方所选设备", "Shows the device selected below")
        };
        let ctl = row_label(p, area, crate::tr!("电量数字模式"), Some(hint), 184.0);
        segmented(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, ctl.w, 30.0),
            &[crate::tr!("单设备"), crate::tr!("多设备平铺")],
            usize::from(d.cfg.tray_multi_icons),
            |i| Act::SetTrayMultiIcons(i == 1),
        );
        if show_single_picker {
            row_rule(p, card, area);
        }
        y += layout::ROW_H;
        if show_single_picker {
            let area = row_area(card, y);
            let ctl = row_label(
                p,
                area,
                crate::tr!("标准托盘图标设备"),
                Some(if number_preview.is_none() {
                    crate::ui::feedback::text("暂无读数，可选择其他有电量的设备", "No reading. Choose a device with battery data.")
                } else {
                    crate::ui::feedback::text("单击打开快速面板", "Click to open the quick panel")
                }),
                180.0,
            );
            drop_button(
                p,
                ui,
                R::new(ctl.x, ctl.cy() - 15.0, 180.0, 30.0),
                Drop::TrayDevice,
                d,
            );
        }
    }
    c.y = card.bottom();
}
