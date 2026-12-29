use super::*;

pub(super) fn draw(p: &mut Painter, ui: &mut Ui, d: &Data, c: &mut Cursor) {
    use crate::ui::feedback_icons::{self, Icon as FeedbackIcon};

    let t = p.t;
    let tr = |zh: &'static str, en: &'static str| {
        if crate::i18n::english() { en } else { zh }
    };
    let light = t.bg == crate::ui::theme::LIGHT.bg;
    let sunken = if light { 0xFFF5F7F4 } else { t.bg_sunken };
    let hover = if light { 0xFFF3F6F0 } else { t.card_hover };
    let w = c.w.min(760.0);
    let x = c.x + (c.w - w) / 2.0;
    let y = c.y + if c.w < 730.0 { 25.0 } else { 34.0 };

    let draw_button = |p: &mut Painter, ui: &mut Ui, r: R, label: &str,
                       act: Act, next: bool| {
        let fill = if ui.hover == Some(act) { hover } else { t.card };
        p.card(r, 8.0, fill, t.border_strong);
        let suffix_w = if next { 23.0 } else { 0.0 };
        let label_rect = R::new(r.x + 10.0, r.y, r.w - 20.0 - suffix_w, r.h);
        p.text(
            label,
            label_rect,
            12.0,
            false,
            t.text,
            Align::Center,
        );
        if next {
            feedback_icons::draw(p, FeedbackIcon::Next,
                R::new(r.right() - 24.0, r.cy() - 8.0, 16.0, 16.0), t.text);
        }
        ui.hot(r, act);
    };

    let logo = R::new(x, y, 58.0, 58.0);
    p.image_rounded(crate::ui::gfx::about_icon_bitmap(), logo, 15.0);
    let brand_x = logo.right() + 15.0;
    let brand_w = p.measure(crate::gui::WINDOW_TITLE, 23.0, true).0.ceil() + 12.0;
    p.text(crate::gui::WINDOW_TITLE, R::new(brand_x, y, brand_w, 36.0),
        23.0, true, t.text, Align::Left);
    let version = format!("v{}", d.version);
    let version_w = p.measure(&version, 13.0, true).0 + 20.0;
    let badge = R::new(brand_x + brand_w + 10.0, y + 5.0, version_w, 26.0);
    p.round(badge, 7.0, t.accent_soft);
    p.text(&version, badge, 13.0, true, t.accent, Align::Center);
    // 将“检查更新”按钮右对齐到页头右侧，与下方卡片右缘对齐并和图标垂直居中。
    let mut tagline_right = x + w;
    if d.store.phase != crate::store::Phase::Unsupported {
        let check_label = if d.store.phase.busy() {
            if matches!(d.store.phase, crate::store::Phase::Checking) {
                tr("检查中…", "Checking…")
            } else {
                tr("更新中…", "Updating…")
            }
        } else {
            tr("检查更新", "Check for updates")
        };
        let check_w = (p.measure(check_label, 12.0, false).0 + 28.0).max(88.0);
        let check = R::new(x + w - check_w, logo.cy() - 17.0, check_w, 34.0);
        if d.store.phase.busy() {
            p.card(check, 8.0, sunken, t.border);
            p.text(check_label, check, 12.0, false, t.text3, Align::Center);
        } else {
            draw_button(p, ui, check, check_label, Act::CheckUpdate, false);
        }
        tagline_right = (check.x - 16.0).max(brand_x + 120.0);
    }
    p.text(tr("所有设备的电量，一眼就好。", "Battery levels at a glance."),
        R::new(brand_x, y + 36.0, (tagline_right - brand_x).max(80.0), 19.0),
        12.0, false, t.text2, Align::Left);

    let row_h = 74.0;
    let update = R::new(x, logo.bottom() + 24.0, w, 0.0);
    let update_h = crate::ui::store_updates::card(p, ui, &d.store, update, false);
    let project_y = if update_h > 0.0 { update.y + update_h + 18.0 } else { update.y };
    let project = R::new(x, project_y, w, row_h);
    p.card(project, 10.0, t.card, t.border);
    let repo_w = (p.measure("GitHub", 12.0, false).0 + 53.0).max(86.0);
    let repo = R::new(project.right() - 18.0 - repo_w, project.cy() - 18.0, repo_w, 36.0);
    let store_label = tr("微软商城", "Microsoft Store");
    let store_w = (p.measure(store_label, 12.0, false).0 + 53.0).max(86.0);
    let store = R::new(repo.x - 8.0 - store_w, repo.y, store_w, repo.h);
    let project_text_w = store.x - (project.x + 18.0) - 16.0;
    p.text(tr("项目主页", "Project homepage"),
        R::new(project.x + 18.0, project.y + 14.0, project_text_w, 22.0),
        14.0, false, t.text, Align::Left);
    p.text(tr("查看源代码、支持设备与更新记录", "Source code, supported devices and updates"),
        R::new(project.x + 18.0, project.y + 41.0, project_text_w, 19.0),
        12.0, false, t.text2, Align::Left);
    draw_button(p, ui, store, store_label, Act::OpenStore, true);
    draw_button(p, ui, repo, "GitHub", Act::OpenRepo, true);

    let heading_y = project.bottom() + 24.0;
    p.text(tr("支持与反馈", "Support & feedback"),
        R::new(x + 2.0, heading_y, w - 4.0, 19.0),
        12.0, true, t.text2, Align::Left);
    let rows = [
        (FeedbackIcon::Message, tr("反馈设备", "Device feedback"),
            tr("设备未识别、电量异常或其他使用问题", "Unrecognized devices, battery issues or other problems"),
            tr("反馈", "Feedback"), Act::DeviceFeedback),
        (FeedbackIcon::File, tr("反馈软件问题", "Software feedback"),
            tr("描述软件问题，附带诊断摘要", "Describe the problem and include a diagnostic summary"),
            tr("反馈", "Feedback"), Act::SoftwareFeedback),
        (FeedbackIcon::History, tr("我的反馈", "My feedback"),
            tr("查看处理进度和回复，补充设备信息", "Track progress, read replies and add device details"),
            tr("查看", "View"), Act::FeedbackHistory),
        (FeedbackIcon::Message, tr("评价 X-Battery", "Review X-Battery"),
            tr("你的好评，是开发者持续更新的最大动力", "Your positive review is the developer's greatest motivation to keep improving"),
            tr("前往", "View"), Act::ReviewStore),
    ];
    let support = R::new(x, heading_y + 29.0, w, row_h * rows.len() as f32);
    p.card(support, 10.0, t.card, t.border);
    for (index, (icon, title, description, label, act)) in rows.into_iter().enumerate() {
        let row = R::new(support.x, support.y + index as f32 * row_h, support.w, row_h);
        if index != 0 {
            p.hline(row.x + 1.0, row.right() - 1.0, row.y, t.border);
        }
        let icon_box = R::new(row.x + 18.0, row.cy() - 17.5, 35.0, 35.0);
        p.round(icon_box, 8.0, sunken);
        feedback_icons::draw(p, icon,
            R::new(icon_box.cx() - 10.0, icon_box.cy() - 10.0, 20.0, 20.0), t.text2);
        let has_unread = act == Act::FeedbackHistory && d.feedback_unread > 0;
        if has_unread {
            p.dot(icon_box.right() - 3.0, icon_box.y + 3.0, 4.0, t.red);
        }
        let text_x = icon_box.right() + 12.0;
        let control = R::new(row.right() - 18.0 - 86.0, row.cy() - 18.0, 86.0, 36.0);
        let text_w = control.x - text_x - 16.0;
        p.text(title, R::new(text_x, row.y + 14.0, text_w, 22.0),
            14.0, false, t.text, Align::Left);
        let unread_desc = if has_unread {
            Some(if crate::i18n::english() {
                format!("{} feedback item(s) have new developer replies", d.feedback_unread)
            } else {
                format!("有 {} 条反馈收到了开发者新回复，点击查看", d.feedback_unread)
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
        draw_button(p, ui, control, label, act, false);
        if has_unread {
            p.dot(control.right() - 4.0, control.y + 4.0, 3.5, t.red);
        }
    }
    let foot = R::new(x, support.bottom() + 25.0, w, 19.0);
    p.text(tr("X-Battery · Windows 外设电量与设置", "X-Battery · Windows peripheral batteries and settings"),
        foot, 12.0, false, t.text3, Align::Center);
    c.y = foot.bottom();
}
