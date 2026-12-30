use super::*;

pub(super) fn draw(p: &mut Painter, ui: &mut Ui, d: &Data, c: &mut Cursor) {
    use super::{feedback_row, FEEDBACK_ROW_H};

    c.h2(p, text("适配与反馈", "Support & feedback"), true);
    let h = layout::ROW_H;
    let card = c.card(p, h * 2. + FEEDBACK_ROW_H * 2.);
    let (description, label, action) = ui.device_pack.view();
    let row = row_area(card, card.y);
    let ctl = row_label(
        p,
        row,
        text("设备适配库", "Device library"),
        Some(&description),
        if action == Some(true) { 202. } else { 118. },
    );
    let check = R::new(ctl.right() - 118., ctl.cy() - 15., 118., 30.);
    if action == Some(true) {
        button(
            p,
            ui,
            R::new(ctl.x, check.y, 76., 30.),
            text("稍后", "Later"),
            false,
            Act::DiscardDevicePack,
        );
    }
    if let Some(install) = action {
        button(p, ui, check, label, install, Act::DevicePack(install));
    } else {
        p.text(label, check, font::BODY, false, p.t.text3, Align::Center);
    }
    row_rule(p, card, row);
    let row = row_area(card, card.y + h);
    let view = ui.extension_pack.view();
    let ctl = row_label(p, row, text("扩展适配库", "Extension library"),
        Some(&view.description), if view.secondary.is_some() {202.} else {118.});
    let primary = R::new(ctl.right() - 118., ctl.cy() - 15., 118., 30.);
    if let Some((label, action)) = view.secondary {
        button(p, ui, R::new(ctl.x, primary.y, 76., 30.), label, false, Act::ExtensionPack(action));
    }
    if let (label, Some(action)) = view.primary {
        button(p, ui, primary, label, false, Act::ExtensionPack(action));
    } else {
        p.text(view.primary.0, primary, font::BODY, false, p.t.text3, Align::Center);
    }
    row_rule(p, card, row);
    let feedback = R::new(card.x, card.y + h * 2., card.w, FEEDBACK_ROW_H);
    feedback_row(
        p, ui, feedback,
        (None, text("反馈设备", "Device feedback"),
            text("设备未识别、电量异常或其他使用问题", "Unrecognized devices, battery issues or other problems"),
            text("反馈", "Feedback"), Act::DeviceFeedback),
        0,
    );
    row_rule(p, card, feedback);
    feedback_row(
        p, ui, R::new(card.x, feedback.bottom(), card.w, FEEDBACK_ROW_H),
        (None, text("我的反馈", "My feedback"),
            text("查看处理进度和回复，补充设备信息", "Track progress, read replies and add device details"),
            text("查看", "View"), Act::FeedbackHistory),
        d.feedback_unread,
    );
    c.y = card.bottom();

    local_rules(p, ui, c);

    c.h2(p, text("下载设置", "Downloads"), false);
    let enabled = d.cfg.github_acceleration;
    let card = c.card(p, if enabled { h*2. } else { h });
    let row = row_area(card, card.y);
    let ctl = row_label(p, row, text("GitHub 下载加速", "GitHub download acceleration"),
        Some(text("适用于适配库和绿色版安装包，失败时自动直连", "Mirrors device packs and portable downloads. Falls back to GitHub.")),48.);
    let sw = R::new(ctl.x + 4., ctl.cy() - 10., 40., 20.);
    p.switch(sw, enabled, true);
    ui.hot(sw, Act::ToggleGitHubAcceleration);
    if enabled {
        row_rule(p, card, row);
        let row = row_area(card,card.y+h);
        let prefix = if d.cfg.github_prefix.is_empty() {crate::store::portable::DEFAULT_PREFIX} else {&d.cfg.github_prefix};
        let ctl = row_label(p,row, text("加速地址", "Mirror prefix"),Some(prefix),118.);
        button(p,ui,R::new(ctl.x,ctl.cy()-15.,118.,30.),text("自定义","Customize"),false,Act::EditGitHubPrefix);
    }
    c.y = card.bottom();

    c.h2(p, text("开发者工具", "Developer tools"), false);
    let expanded = ui.adaptation_expanded;
    let card = c.card(p, h * if expanded { 3. } else { 1. });
    let first = row_area(card, card.y);
    let ctl = row_label(
        p,
        first,
        text("适配工具", "Adaptation tools"),
        Some(if ui.mcp_access {
            text("已允许本地 MCP 访问", "Local MCP access enabled")
        } else {
            text(
                "适配提示词与 MCP",
                "Adaptation prompt and MCP",
            )
        }),
        118.,
    );
    button(
        p,
        ui,
        R::new(ctl.x, ctl.cy() - 15., ctl.w, 30.),
        if expanded {
            text("收起", "Collapse")
        } else {
            text("展开", "Expand")
        },
        false,
        Act::ToggleAdaptation,
    );
    c.y = card.bottom();
    if !expanded {
        return;
    }
    row_rule(p, card, first);
    let row = row_area(card, card.y + h);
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
        row_area(card, card.y + 2. * h),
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
}

fn local_rules(p: &mut Painter, ui: &mut Ui, c: &mut Cursor) {
    use crate::backends::readonly_table::templates;
    let rules = templates::local_rules();
    let official = crate::device_pack::rules();
    let count = rules.len();
    let error = templates::local_rules_error();
    let show_rows = ui.local_rules_expanded && count > 0;
    let h = layout::ROW_H;
    c.h2(p, text("我的本地适配", "My local rules"), false);
    let card = c.card(p, h * (2. + if show_rows { count as f32 } else { 0. }));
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
    let ctl = row_label(p, saved, text("保存在本机", "Saved on this PC"), Some(&note), 108.);
    if count > 0 {
        button(
            p, ui, R::new(ctl.x, ctl.cy() - 15., ctl.w, 30.),
            if show_rows { text("收起", "Collapse") } else { text("管理", "Manage") },
            false, Act::ToggleLocalRules,
        );
    }
    if show_rows {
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
