use super::*;

pub(super) fn draw(p: &mut Painter, ui: &mut Ui, c: &mut Cursor) {
    local_rules(p, ui, c);

    let h = layout::ROW_H;
    c.h2(p, text("开发者工具", "Developer tools"), false);
    let card = c.card(p, h * 2.);
    let row = row_area(card, card.y);
    let ctl = row_label(
        p,
        row,
        text("适配提示词", "Adaptation prompt"),
        Some(text(
            "复制给编程助手，不含设备标识",
            "Copy instructions without device identifiers.",
        )),
        118.,
    );
    button(
        p,
        ui,
        R::new(ctl.x, ctl.cy() - 15., ctl.w, 30.),
        text("复制提示词", "Copy prompt"),
        false,
        Act::CopyAdaptationPrompt,
    );
    row_rule(p, card, row);
    let ctl = row_label(
        p,
        row_area(card, card.y + h),
        text("允许本地 MCP 访问", "Allow local MCP access"),
        Some(text(
            "仅在客户端调用时启动，关闭后拒绝后续请求",
            "Starts on demand. Turning it off blocks further requests.",
        )),
        44.,
    );
    let sw = R::new(ctl.x + 4., ctl.cy() - 10., 40., 20.);
    p.switch(sw, ui.mcp_access, true);
    ui.hot(sw, Act::Toggle(Pref::McpAccess));
    c.y = card.bottom();
}

fn local_rules(p: &mut Painter, ui: &mut Ui, c: &mut Cursor) {
    use crate::backends::readonly_table::templates;
    let rules = templates::local_rules();
    let official = crate::device_pack::rules();
    let count = rules.len();
    let error = templates::local_rules_error();
    let h = layout::ROW_H;
    c.h2(p, text("我的本地适配", "My local rules"), true);
    let card = c.card(p, h * (2. + count as f32));
    let first = row_area(card, card.y);
    let trial_note = if ui.trial.is_some() {
        text("正在监听…", "Listening…")
    } else {
        ui.trial_result.as_deref().unwrap_or(text(
            "选择 JSON 并试配，读到电量后可保存",
            "Choose a JSON template. Save it after reading the battery.",
        ))
    };
    let savable = ui.verified_trial.is_some();
    let diagnostic = ui.trial_diagnostic.is_some();
    let ctl = row_label(
        p,
        first,
        text("被动电量试配", "Passive battery trial"),
        Some(trial_note),
        if savable || diagnostic { 220. } else { 118. },
    );
    if ui.trial.is_none() {
        button(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15., if savable || diagnostic { 94. } else { ctl.w }, 30.),
            text("选择 JSON", "Choose JSON"),
            false,
            Act::TryTemplate,
        );
        if savable {
            button(
                p, ui, R::new(ctl.right() - 104., ctl.cy() - 15., 104., 30.),
                text("保存并启用", "Save & enable"), true, Act::SaveLocalRule,
            );
        } else if diagnostic {
            button(
                p, ui, R::new(ctl.right() - 118., ctl.cy() - 15., 118., 30.),
                text("复制试配诊断", "Copy diagnostics"), false, Act::CopyTrialDiagnostic,
            );
        }
    }
    row_rule(p, card, first);
    let saved = row_area(card, card.y + h);
    let note = if error.is_some() {
        text("读取失败，原文件已保留", "Could not load rules. File kept.").into()
    } else if count == 0 {
        text("试配成功后，可保存到本机", "Save a rule after a successful trial.").into()
    } else if crate::i18n::english() {
        format!("{count} saved · kept when the library updates")
    } else {
        format!("已保存 {count} 项 · 更新设备库时保留")
    };
    row_label(p, saved, text("保存在本机", "Saved on this PC"), Some(&note), 0.);
    if count > 0 {
        let mut previous = saved;
        for (index, model) in rules.rows(&official).enumerate() {
            row_rule(p, card, previous);
            let row = row_area(card, card.y + (index + 2) as f32 * h);
            let status = if model.preferred {
                text("本机优先", "Local first")
            } else if model.official {
                text("已由官方适配接管", "Official rule takes priority")
            } else if model.enabled {
                text("已启用", "Enabled")
            } else {
                text("已停用", "Disabled")
            };
            let (vid, pid) = model.key;
            let note = format!("{vid:04X}:{pid:04X} · {status}");
            let ctl = row_label(p, row, model.name, Some(&note), 192.);
            let use_local = !model.enabled || (model.official && !model.preferred);
            let label = match (model.official, use_local) {
                (true, true) => text("用本机", "Local"),
                (true, false) => text("用官方", "Official"),
                (false, true) => text("启用", "Enable"),
                (false, false) => text("停用", "Disable"),
            };
            for (index, (label, act)) in [
                (label, Act::SetLocalRuleEnabled(model.key, use_local)),
                (text("导出", "Export"), Act::ExportLocalRule(model.key)),
                (text("移除", "Remove"), Act::RemoveLocalRule(model.key)),
            ].into_iter().enumerate() {
                if model.reserved && index == 0 { continue; }
                button(p, ui, R::new(ctl.x + index as f32 * 66., ctl.cy() - 15., 60., 30.), label, false, act);
            }
            previous = row;
        }
    }
    c.y = card.bottom();
}
