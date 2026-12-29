use super::*;

pub(super) fn draw(p: &mut Painter, ui: &mut Ui, c: &mut Cursor) {
    c.h2(p, text("适配与诊断", "Support & diagnostics"), true);
    let h = layout::ROW_H;
    let card = c.card(p, h * 2.);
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
    let ctl = row_label(
        p,
        row_area(card, card.y + h),
        text("设备诊断", "Device diagnostics"),
        Some(text(
            "选择设备，查看识别结果或提交反馈",
            "Select a device to inspect it or send feedback.",
        )),
        118.,
    );
    button(
        p,
        ui,
        R::new(ctl.x, ctl.cy() - 15., ctl.w, 30.),
        text("选择设备", "Select device"),
        false,
        Act::DeviceFeedback,
    );
    c.y = card.bottom();

    c.h2(p, text("开发者工具", "Developer tools"), false);
    let expanded = ui.adaptation_expanded;
    let card = c.card(p, h * if expanded { 4. } else { 1. });
    let first = row_area(card, card.y);
    let ctl = row_label(
        p,
        first,
        text("本地适配", "Local testing"),
        Some(if ui.mcp_access {
            text("已允许本地 MCP 访问", "Local MCP access enabled")
        } else {
            text(
                "JSON 试配、适配提示词与 MCP",
                "JSON trial, setup prompt and MCP",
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
    let trial_note = if ui.trial.is_some() {
        text("正在监听…", "Listening…")
    } else {
        ui.trial_result.as_deref().unwrap_or(text(
            "确认后仅监听一次，不安装模板",
            "Listen once after confirmation. No installation.",
        ))
    };
    let ctl = row_label(
        p,
        row,
        text("被动电量试配", "Passive battery trial"),
        Some(trial_note),
        118.,
    );
    if ui.trial.is_none() {
        button(
            p,
            ui,
            R::new(ctl.x, ctl.cy() - 15., ctl.w, 30.),
            text("选择 JSON", "Choose JSON"),
            false,
            Act::TryTemplate,
        );
    }
    row_rule(p, card, row);
    let row = row_area(card, card.y + 2. * h);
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
        row_area(card, card.y + 3. * h),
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
