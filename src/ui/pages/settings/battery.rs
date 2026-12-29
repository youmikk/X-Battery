use super::*;

pub(super) fn draw(p: &mut Painter, ui: &mut Ui, d: &Data, c: &mut Cursor) {
    c.h2(p, crate::tr!("通知与告警"), true);
    let card = c.card(p, layout::ROW_H * 3.0);
    let mut y = card.y;
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::ui::feedback::text("低电量提醒阈值", "Low battery threshold"),
            Some(crate::ui::feedback::text(
                "全局默认，可在设备详情页单独覆盖",
                "Global default; can be overridden per device",
            )),
            240.0,
        );
        let thresholds = crate::settings::LOW_BATTERY_THRESHOLDS;
        let sel = thresholds
            .iter()
            .enumerate()
            .min_by_key(|(_, &v)| v.abs_diff(d.cfg.low_battery_threshold))
            .map(|(i, _)| i)
            .unwrap_or(2);
        segmented(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, 240.0, 30.0),
            &["10%", "15%", "20%", "25%", "30%"],
            sel,
            |i| Act::SetLowBatteryThreshold(thresholds[i]),
        );
        row_rule(p, card, area);
        y += layout::ROW_H;
    }
    {
        let area = row_area(card, y);
        let low_help = if crate::i18n::english() {
            if d.native_notifications_supported {
                format!("Send a Windows notification below {}%", d.cfg.low_battery_threshold)
            } else {
                format!(
                    "Send a Windows notification below {}% (Microsoft Store version only)",
                    d.cfg.low_battery_threshold
                )
            }
        } else if d.native_notifications_supported {
            format!("低于 {}% 时通过 Windows 通知提醒", d.cfg.low_battery_threshold)
        } else {
            format!("低于 {}% 时通过 Windows 通知提醒（仅微软商店版支持）", d.cfg.low_battery_threshold)
        };
        let ctl = row_label(
            p,
            area,
            crate::tr!("低电量系统通知"),
            Some(&low_help),
            40.0,
        );
        let sw = R::new(ctl.x + 4.0, ctl.cy() - 10.0, 40.0, 20.0);
        p.switch(sw, d.cfg.notify_low_battery, d.native_notifications_supported);
        if d.native_notifications_supported {
            ui.hot(sw, Act::Toggle(Pref::LowBatteryNotify));
        }
        row_rule(p, card, area);
        y += layout::ROW_H;
    }
    {
        let area = row_area(card, y);
        let full_help = if d.native_notifications_supported {
            crate::ui::feedback::text(
                "充电至 100% 时通过 Windows 通知提醒拔线",
                "Notify via Windows when a charging device reaches 100%",
            )
        } else {
            crate::ui::feedback::text(
                "充电至 100% 时通过 Windows 通知提醒拔线（仅微软商店版支持）",
                "Notify via Windows when a charging device reaches 100% (Microsoft Store version only)",
            )
        };
        let ctl = row_label(
            p,
            area,
            crate::ui::feedback::text("充满电系统通知", "Full battery notification"),
            Some(full_help),
            40.0,
        );
        let sw = R::new(ctl.x + 4.0, ctl.cy() - 10.0, 40.0, 20.0);
        p.switch(sw, d.cfg.notify_full_battery, d.native_notifications_supported);
        if d.native_notifications_supported {
            ui.hot(sw, Act::Toggle(Pref::FullBatteryNotify));
        }
    }
    c.y = card.bottom();
    c.h2(p, crate::tr!("设备采样与通信"), false);
    let card = c.card(p, layout::ROW_H * 2.0);
    let mut y = card.y;
    // 刷新间隔
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::tr!("后台刷新间隔"),
            Some(crate::tr!("读取设备状态的频率")),
            150.0,
        );
        drop_button(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, 150.0, 30.0),
            Drop::Refresh,
            d,
        );
        row_rule(p, card, area);
        y += layout::ROW_H;
    }
    // 缓存有效期
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::tr!("快照缓存有效期"),
            Some(crate::tr!("启用缓存可更快加载数据；关闭缓存则会每次实时向设备读取")),
            150.0,
        );
        drop_button(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, 150.0, 30.0),
            Drop::CacheTtl,
            d,
        );
    }
    c.y = card.bottom();
}
