use super::*;

pub(super) fn draw(p: &mut Painter, ui: &mut Ui, d: &Data, c: &mut Cursor) {
    c.h2(p, crate::tr!("外观"), true);
    let card = c.card(p, layout::ROW_H * 3.0);
    let mut y = card.y;
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::tr!("语言"),
            Some(crate::tr!("立即生效，无需重启")),
            180.0,
        );
        drop_button(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, 180.0, 30.0),
            Drop::Language,
            d,
        );
        row_rule(p, card, area);
        y += layout::ROW_H;
    }

    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::tr!("配色"),
            Some(crate::tr!("跟随系统或手动选择")),
            210.0,
        );
        let sel = ui.theme_pref.min(2) as usize;
        segmented(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, 210.0, 30.0),
            &[
                crate::tr!("跟随系统"),
                crate::tr!("浅色"),
                crate::tr!("深色"),
            ],
            sel,
            |i| Act::SetTheme(i as u8),
        );
        row_rule(p, card, area);
        y += layout::ROW_H;
    }

    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::ui::feedback::text("界面缩放", "Interface scale"),
            Some(crate::ui::feedback::text(
                "在系统缩放基础上等比缩放主界面，立即生效",
                "Scale the main window relative to system DPI; applies immediately",
            )),
            180.0,
        );
        drop_button(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, 180.0, 30.0),
            Drop::UiScale,
            d,
        );
    }
    c.y = card.bottom();

    c.h2(p, crate::tr!("启动与窗口"), false);
    let card = c.card(p, layout::ROW_H * 2.0);
    let mut y = card.y;
    // 开机自启
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::tr!("开机自动启动"),
            Some(d.autostart_text),
            40.0,
        );
        // 真实状态从 `autostart` 模块来，这里只显示；点击发 Toggle。
        // 开关的布尔量也直接用状态机的值：以前是 `autostart_text.contains("已启用")`，
        // 文案一改开关就跟着错（而它俩本来没有关系）。
        let on = d.autostart_on;
        let sw = R::new(ctl.x + 4.0, ctl.cy() - 10.0, 40.0, 20.0);
        p.switch(sw, on, true);
        ui.hot(sw, Act::Toggle(Pref::AutoStart));
        row_rule(p, card, area);
        y += layout::ROW_H;
    }
    // 关闭窗口动作
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::tr!("关闭窗口动作"),
            Some(crate::tr!("点击窗口右上角 × 按钮时的操作")),
            160.0,
        );
        drop_button(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15.0, 160.0, 30.0),
            Drop::CloseMode,
            d,
        );
    }
    c.y = card.bottom();

    // 商店版与绿色版均展示自动检查更新与通知开关；关闭后仍可在“关于”页手动检查。
    if d.store.phase != crate::store::Phase::Unsupported {
        c.h2(p, crate::tr!("应用更新"), false);
        let rows = 1 + usize::from(d.cfg.auto_check_updates);
        let card = c.card(p, layout::ROW_H * rows as f32);
        let mut y = card.y;
        {
            let area = row_area(card, y);
            let auto_desc = if d.store.portable {
                crate::ui::feedback::text(
                    "每天自动检查 GitHub Releases 新版本，关闭后仍可在“关于”页手动检查",
                    "Check GitHub Releases daily; you can still check manually in About",
                )
            } else {
                crate::tr!("每天自动检查微软商店新版本，关闭后仍可在“关于”页手动检查")
            };
            let ctl = row_label(
                p,
                area,
                crate::tr!("自动检查更新"),
                Some(auto_desc),
                40.0,
            );
            let sw = R::new(ctl.x + 4.0, ctl.cy() - 10.0, 40.0, 20.0);
            p.switch(sw, d.cfg.auto_check_updates, true);
            ui.hot(sw, Act::Toggle(Pref::AutoCheckUpdates));
            if d.cfg.auto_check_updates {
                row_rule(p, card, area);
                y += layout::ROW_H;
            }
        }
        if d.cfg.auto_check_updates {
            let area = row_area(card, y);
            let notify_desc = if d.store.portable {
                crate::ui::feedback::text(
                    "检测到新版本时发送系统通知，支持一键更新或稍后提醒",
                    "Send a Windows notification when a new release is available",
                )
            } else {
                crate::tr!("检测到新版本时发送系统通知，支持直接静默更新或稍后")
            };
            let ctl = row_label(
                p,
                area,
                crate::tr!("更新通知提醒"),
                Some(notify_desc),
                40.0,
            );
            let sw = R::new(ctl.x + 4.0, ctl.cy() - 10.0, 40.0, 20.0);
            p.switch(sw, d.cfg.notify_updates, true);
            ui.hot(sw, Act::Toggle(Pref::UpdateNotify));
        }
        c.y = card.bottom();
    }
}
