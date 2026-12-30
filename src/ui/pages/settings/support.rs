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
}
