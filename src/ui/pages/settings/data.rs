use super::*;

fn compact_path(path: &str, max_len: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max_len {
        path.to_string()
    } else if max_len <= 3 {
        chars[..max_len].iter().collect()
    } else {
        let prefix_len = 12.min(max_len - 3);
        let prefix: String = chars[..prefix_len].iter().collect();
        let suffix_len = max_len - prefix_len - 3;
        let suffix: String = chars[chars.len() - suffix_len..].iter().collect();
        format!("{prefix}...{suffix}")
    }
}


pub(super) fn draw(p: &mut Painter, ui: &mut Ui, d: &Data, c: &mut Cursor) {
    c.h2(p, crate::tr!("数据备份与历史"), true);
    let card = c.card(p, layout::ROW_H * 3.0);
    let mut y = card.y;
    // 备份与还原
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::tr!("备份与还原"),
            Some(crate::tr!("将设备的完整参数设置备份为本地文本文件")),
            230.0,
        );
        let b1 = R::new(ctl.x, ctl.cy() - 15.0, 105.0, 30.0);
        button(p, ui, b1, crate::tr!("备份到文件"), false, Act::Backup);
        let b2 = R::new(b1.right() + 10.0, ctl.cy() - 15.0, 105.0, 30.0);
        button(p, ui, b2, crate::tr!("从文件还原"), false, Act::Restore);
        row_rule(p, card, area);
        y += layout::ROW_H;
    }
    // 记录电量历史开关（默认开启，可手动关闭以停止采样与写盘）
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::ui::feedback::text("记录电量历史", "Record battery history"),
            Some(crate::ui::feedback::text(
                "关闭后不再采集新电量采样点、写入历史文件或计算续航估算",
                "Stop sampling, saving history files, and estimating battery life when off",
            )),
            44.0,
        );
        let sw = R::new(ctl.x + 4.0, ctl.cy() - 10.0, 40.0, 20.0);
        p.switch(sw, d.cfg.battery_history_enabled, true);
        ui.hot(sw, Act::Toggle(Pref::BatteryHistory));
        row_rule(p, card, area);
        y += layout::ROW_H;
    }
    // 历史记录
    {
        let area = row_area(card, y);
        let ctl = row_label(
            p,
            area,
            crate::tr!("电量历史"),
            Some(crate::tr!("电量采样点，最多保留 48 小时")),
            230.0,
        );
        let b1 = R::new(ctl.x, ctl.cy() - 15.0, 130.0, 30.0);
        button(
            p,
            ui,
            b1,
            crate::tr!("打开所在文件夹"),
            false,
            Act::OpenHistoryFolder,
        );
        let b2 = R::new(b1.right() + 10.0, ctl.cy() - 15.0, 80.0, 30.0);
        button(p, ui, b2, crate::tr!("清空"), false, Act::ClearHistory);
    }
    c.y = card.bottom();

    // ---- 存储路径 ----
    c.h2(p, crate::tr!("存储路径管理"), false);
    let card = c.card(p, layout::ROW_H * 2.0);
    {
        // 历史文件
        let area = row_area(card, card.y);
        let hp = crate::history::history_path().display().to_string();
        let short_hp = compact_path(&hp, 36);
        let status = if crate::history::history_path_is_custom() {
            crate::tr!("已自定义")
        } else {
            crate::tr!("默认")
        };
        let title = crate::trf!("历史文件保存位置（{status}）", status = status);
        let ctl = row_label(p, area, &title, Some(&short_hp), 128.0);
        let b1 = R::new(ctl.right() - 54.0, ctl.cy() - 15.0, 54.0, 30.0);
        button(p, ui, b1, crate::tr!("更改"), false, Act::ChangeHistoryPath);
        let b2 = R::new(b1.x - 62.0, ctl.cy() - 15.0, 54.0, 30.0);
        button(p, ui, b2, crate::tr!("默认"), false, Act::ResetHistoryPath);
        row_rule(p, card, area);
    }
    {
        // 设置文件
        let area = row_area(card, card.y + layout::ROW_H);
        let sp = crate::paths::settings_file().display().to_string();
        let short_sp = compact_path(&sp, 36);
        let status = if crate::paths::custom_settings_file().is_some() {
            crate::tr!("已自定义")
        } else {
            crate::tr!("默认")
        };
        let title = crate::trf!("设置文件保存位置（{status}）", status = status);
        let ctl = row_label(p, area, &title, Some(&short_sp), 128.0);
        let b1 = R::new(ctl.right() - 54.0, ctl.cy() - 15.0, 54.0, 30.0);
        button(
            p,
            ui,
            b1,
            crate::tr!("更改"),
            false,
            Act::ChangeSettingsPath,
        );
        let b2 = R::new(b1.x - 62.0, ctl.cy() - 15.0, 54.0, 30.0);
        button(p, ui, b2, crate::tr!("默认"), false, Act::ResetSettingsPath);
    }
    c.y = card.bottom();
}

#[cfg(test)]
mod compact_path_tests {
    use super::compact_path;

    #[test]
    fn shortened_paths_preserve_unicode_prefix_and_filename() {
        let path = format!("C:\\{}\\history.jsonl", "电量历史资料".repeat(10));
        let shortened = compact_path(&path, 36);
        let prefix: String = path.chars().take(12).collect();
        assert_eq!(shortened.chars().count(), 36);
        assert!(shortened.starts_with(&prefix));
        assert!(shortened.ends_with("\\history.jsonl"));
        assert!(shortened.contains("..."));
    }

    #[test]
    fn short_paths_are_unchanged_and_small_limits_do_not_panic() {
        assert_eq!(compact_path("C:\\data", 36), "C:\\data");
        for max_len in 0..16 {
            assert!(compact_path("C:\\很长的历史文件保存路径\\history.jsonl", max_len).chars().count() <= max_len);
        }
    }
}
