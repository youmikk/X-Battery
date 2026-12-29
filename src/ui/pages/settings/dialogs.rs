use super::*;

/// 绘制「关闭窗口」确认模态对话框。
pub fn draw_close_dialog(p: &mut Painter, ui: &mut Ui, win_w: f32, win_h: f32) {
    let t = p.t;
    // 半透明遮罩蒙层
    p.rect(R::new(0.0, 0.0, win_w, win_h), 0x7500_0000);

    // 居中卡片
    let w = if crate::i18n::english() { 500.0 } else { 420.0 };
    let h = 240.0;
    let r = R::new((win_w - w) / 2.0, (win_h - h) / 2.0, w, h);
    p.card(r, 12.0, t.card, t.border);

    // 标题与副标题
    p.text(
        crate::tr!("关闭应用"),
        R::new(r.x + 24.0, r.y + 20.0, w - 48.0, 24.0),
        16.0,
        true,
        t.text,
        Align::Left,
    );
    p.text(
        crate::tr!("请选择点击关闭按钮时的操作："),
        R::new(r.x + 24.0, r.y + 48.0, w - 48.0, 20.0),
        12.5,
        false,
        t.text2,
        Align::Left,
    );

    // 单选项 1：最小化到系统托盘
    let opt1 = R::new(r.x + 24.0, r.y + 78.0, w - 48.0, 32.0);
    let sel1 = ui.close_choice == crate::ui::widget::CloseChoice::Minimize;
    p.circle_stroke(opt1.x + 10.0, opt1.cy(), 7.0, if sel1 { t.accent } else { t.border }, 1.5);
    if sel1 {
        p.circle(opt1.x + 10.0, opt1.cy(), 4.0, t.accent);
    }
    p.text(
        crate::tr!("最小化到系统托盘（在后台继续运行）"),
        R::new(opt1.x + 26.0, opt1.y + 4.0, opt1.w - 26.0, 24.0),
        13.0,
        false,
        t.text,
        Align::Left,
    );
    ui.dialog_hot(opt1, Act::SelectCloseChoice(crate::ui::widget::CloseChoice::Minimize));

    // 单选项 2：直接退出程序
    let opt2 = R::new(r.x + 24.0, r.y + 114.0, w - 48.0, 32.0);
    let sel2 = ui.close_choice == crate::ui::widget::CloseChoice::Quit;
    p.circle_stroke(opt2.x + 10.0, opt2.cy(), 7.0, if sel2 { t.accent } else { t.border }, 1.5);
    if sel2 {
        p.circle(opt2.x + 10.0, opt2.cy(), 4.0, t.accent);
    }
    p.text(
        crate::tr!("直接退出程序"),
        R::new(opt2.x + 26.0, opt2.y + 4.0, opt2.w - 26.0, 24.0),
        13.0,
        false,
        t.text,
        Align::Left,
    );
    ui.dialog_hot(opt2, Act::SelectCloseChoice(crate::ui::widget::CloseChoice::Quit));

    // 复选框：记住我的选择
    let cb_r = R::new(r.x + 24.0, r.y + 154.0, w - 48.0, 24.0);
    p.checkbox(
        R::new(cb_r.x + 2.0, cb_r.cy() - 8.0, 16.0, 16.0),
        ui.close_remember,
        true,
    );
    p.text(
        crate::tr!("记住我的选择，下次不再提示"),
        R::new(cb_r.x + 26.0, cb_r.y, cb_r.w - 26.0, 24.0),
        12.5,
        false,
        t.text2,
        Align::Left,
    );
    ui.dialog_hot(cb_r, Act::ToggleCloseRemember);

    // 底部按钮栏：确定 / 取消
    let btn_w = 84.0;
    let btn_h = 32.0;
    let btn_y = r.bottom() - 44.0;
    let confirm_r = R::new(r.right() - 24.0 - btn_w, btn_y, btn_w, btn_h);
    let cancel_r = R::new(confirm_r.x - 12.0 - btn_w, btn_y, btn_w, btn_h);

    // 取消按钮
    p.round(cancel_r, 6.0, t.card);
    p.round_stroke(cancel_r, 6.0, t.border, 1.0);
    p.text(
        crate::tr!("取消"),
        cancel_r,
        13.0,
        false,
        t.text,
        Align::Center,
    );
    ui.dialog_hot(cancel_r, Act::CancelCloseDialog);

    // 确定按钮
    p.round(confirm_r, 6.0, t.accent);
    p.text(
        crate::tr!("确定"),
        confirm_r,
        13.0,
        true,
        0xFFFF_FFFF,
        Align::Center,
    );
    ui.dialog_hot(confirm_r, Act::ConfirmCloseDialog);
}

/// 首次安装「快速上手」单页引导弹窗：一次配好开机自启、关闭常驻、任务栏电量条（左/右）与托盘数字图标，
/// 同时展示托盘快速面板、DPI/回报率切换及右键直达设备详情页的操作指引。
pub fn draw_onboarding_dialog(p: &mut Painter, ui: &mut Ui, win_w: f32, win_h: f32) {
    use crate::settings::TaskbarPosition;
    let t = p.t;
    let en = crate::i18n::english();

    // 半透明遮罩蒙层
    p.rect(R::new(0.0, 0.0, win_w, win_h), 0x7500_0000);

    // 居中卡片（小窗口下自动收窄，避免超出客户区）
    let w = (if en { 548.0_f32 } else { 496.0_f32 }).min((win_w - 32.0).max(360.0));
    let h = (if en { 496.0_f32 } else { 472.0_f32 }).min((win_h - 24.0).max(400.0));
    let r = R::new((win_w - w) / 2.0, (win_h - h) / 2.0, w, h);
    p.card(r, 12.0, t.card, t.border);

    let pad = 24.0;
    let inner_w = w - pad * 2.0;
    let mut y = r.y + 20.0;

    // 标题与副标题
    p.text(
        crate::tr!("欢迎使用 X-Battery"),
        R::new(r.x + pad, y, inner_w, 26.0),
        17.0,
        true,
        t.text,
        Align::Left,
    );
    y += 28.0;
    p.text_wrap(
        crate::tr!("完成几项常用设置，随时在任务栏查看电量与调节外设。"),
        R::new(r.x + pad, y, inner_w, if en { 34.0 } else { 22.0 }),
        12.5,
        t.text2,
    );
    y += if en { 38.0 } else { 28.0 };

    // 勾选 1：开机自动启动
    let row1 = R::new(r.x + pad, y, inner_w, 42.0);
    p.checkbox(
        R::new(row1.x + 2.0, row1.y + 4.0, 16.0, 16.0),
        ui.onboarding.autostart,
        true,
    );
    p.text(
        crate::tr!("开机自动启动"),
        R::new(row1.x + 26.0, row1.y + 1.0, row1.w - 26.0, 20.0),
        13.0,
        true,
        t.text,
        Align::Left,
    );
    p.text(
        crate::tr!("开机后静默常驻后台，无需每次手动打开。"),
        R::new(row1.x + 26.0, row1.y + 22.0, row1.w - 26.0, 18.0),
        11.5,
        false,
        t.text3,
        Align::Left,
    );
    ui.dialog_hot(row1, Act::ToggleOnboardingAutoStart);
    y += 46.0;

    // 勾选 2：关闭主窗口时后台常驻
    let row2 = R::new(r.x + pad, y, inner_w, 42.0);
    p.checkbox(
        R::new(row2.x + 2.0, row2.y + 4.0, 16.0, 16.0),
        ui.onboarding.minimize_on_close,
        true,
    );
    p.text(
        crate::tr!("关闭主窗口时后台常驻"),
        R::new(row2.x + 26.0, row2.y + 1.0, row2.w - 26.0, 20.0),
        13.0,
        true,
        t.text,
        Align::Left,
    );
    p.text(
        crate::tr!("点击右上角关闭仅隐藏主窗口，保留任务栏电量条与托盘。"),
        R::new(row2.x + 26.0, row2.y + 22.0, row2.w - 26.0, 18.0),
        11.5,
        false,
        t.text3,
        Align::Left,
    );
    ui.dialog_hot(row2, Act::ToggleOnboardingMinimize);
    y += 46.0;

    // 勾选 3：在任务栏显示电量 + 同行右侧紧凑「左侧 / 右侧」位置切换
    let pos_w = if en { 56.0 } else { 52.0 };
    let pos_gap = 6.0;
    let pos_total_w = pos_w * 2.0 + pos_gap;
    let row3_text_w = (inner_w - 26.0 - pos_total_w - 10.0).max(140.0);
    let row3_hit = R::new(r.x + pad, y, inner_w - pos_total_w - 8.0, 42.0);
    p.checkbox(
        R::new(row3_hit.x + 2.0, row3_hit.y + 4.0, 16.0, 16.0),
        ui.onboarding.taskbar_strip,
        true,
    );
    p.text(
        crate::tr!("在任务栏显示电量"),
        R::new(row3_hit.x + 26.0, row3_hit.y + 1.0, row3_text_w, 20.0),
        13.0,
        true,
        t.text,
        Align::Left,
    );
    p.text(
        crate::tr!("直接在任务栏显示多台设备图标与实时电量，可选左侧或右侧。"),
        R::new(row3_hit.x + 26.0, row3_hit.y + 22.0, inner_w - 26.0, 18.0),
        11.5,
        false,
        t.text3,
        Align::Left,
    );
    ui.dialog_hot(row3_hit, Act::ToggleOnboardingTaskbar);

    let pos_y = y;
    let pos_h = 24.0;
    let pos_x0 = r.right() - pad - pos_total_w;
    for (idx, (pos, label)) in [
        (TaskbarPosition::Left, crate::tr!("左侧")),
        (TaskbarPosition::Right, crate::tr!("右侧")),
    ]
    .into_iter()
    .enumerate()
    {
        let seg_r = R::new(pos_x0 + idx as f32 * (pos_w + pos_gap), pos_y, pos_w, pos_h);
        let enabled = ui.onboarding.taskbar_strip;
        let active = enabled && ui.onboarding.taskbar_position == pos;
        let act = Act::SelectOnboardingTaskbarPos(pos);
        let hovered = enabled && ui.hover == Some(act);
        let bg = if active {
            with_alpha(t.accent, 0x24)
        } else if hovered {
            t.bg_sunken
        } else {
            t.card
        };
        let border = if active { t.accent } else { t.border };
        let fg = if !enabled {
            t.text3
        } else if active {
            t.accent
        } else {
            t.text2
        };
        p.round(seg_r, 6.0, bg);
        p.round_stroke(seg_r, 6.0, border, if active { 1.3 } else { 1.0 });
        p.text(label, seg_r, 11.5, active, fg, Align::Center);
        if enabled {
            ui.dialog_hot(seg_r, act);
        }
    }
    y += 46.0;

    // 首次使用时也可直接选择一个双设备图标。
    let row4 = R::new(r.x + pad, y, inner_w, 46.0);
    p.text(
        crate::tr!("托盘显示样式"),
        R::new(row4.x + 2.0, row4.y, row4.w - 2.0, 20.0),
        13.0, true, t.text, Align::Left,
    );
    let item_w = (inner_w - 18.0) / 4.0;
    for (index, style) in crate::settings::TrayIconStyle::ALL.into_iter().enumerate() {
        let label = style.label();
        let rect = R::new(row4.x + index as f32 * (item_w + 6.0), row4.y + 22.0, item_w, 24.0);
        let active = ui.onboarding.tray_style == style;
        p.round(rect, 6.0, if active { with_alpha(t.accent, 0x24) } else { t.card });
        p.round_stroke(rect, 6.0, if active { t.accent } else { t.border }, 1.0);
        p.text(label, rect, 11.5, active, if active { t.accent } else { t.text2 }, Align::Center);
        ui.dialog_hot(rect, Act::SelectOnboardingTrayStyle(style));
    }
    y += 56.0;

    // 快捷操作指引卡片（托盘快捷面板 + DPI/回报率切换 + 右键直达设备详情）
    let tips_bottom = r.bottom() - 56.0;
    let tips_h = (tips_bottom - y).max(108.0);
    let tips_r = R::new(r.x + pad, y, inner_w, tips_h);
    p.round(tips_r, 10.0, t.bg_sunken);
    p.round_stroke(tips_r, 10.0, t.border, 1.0);
    p.text(
        crate::tr!("快捷操作指引"),
        R::new(tips_r.x + 14.0, tips_r.y + 10.0, tips_r.w - 28.0, 20.0),
        12.5,
        true,
        t.text,
        Align::Left,
    );
    let tips = [
        crate::tr!("• 左键单击任务栏电量条或托盘图标，展开快速面板查看全部设备。"),
        crate::tr!("• 在快速面板左键点击设备可原地展开抽屉，支持型号可直接切换 DPI 与回报率。"),
        crate::tr!("• 右键点击快速面板中的设备行，可直达该设备的详情与设置页。"),
    ];
    let mut ty = tips_r.y + 34.0;
    let line_step = ((tips_r.bottom() - 10.0 - ty) / 3.0).max(24.0);
    for tip in tips {
        p.text_wrap(
            tip,
            R::new(tips_r.x + 14.0, ty, tips_r.w - 28.0, line_step),
            11.5,
            t.text2,
        );
        ty += line_step;
    }

    // 底部按钮栏：跳过 / 应用并开始使用
    let apply_label = crate::tr!("应用并开始使用");
    let skip_label = crate::tr!("跳过");
    let apply_w = (p.measure(apply_label, 13.0, true).0 + 32.0).max(126.0);
    let skip_w = (p.measure(skip_label, 13.0, false).0 + 28.0).max(78.0);
    let btn_h = 34.0;
    let btn_y = r.bottom() - 46.0;
    let apply_r = R::new(r.right() - pad - apply_w, btn_y, apply_w, btn_h);
    let skip_r = R::new(apply_r.x - 10.0 - skip_w, btn_y, skip_w, btn_h);

    let skip_hovered = ui.hover == Some(Act::SkipOnboarding);
    p.round(skip_r, 7.0, if skip_hovered { t.bg_sunken } else { t.card });
    p.round_stroke(skip_r, 7.0, t.border, 1.0);
    p.text(skip_label, skip_r, 13.0, false, t.text, Align::Center);
    ui.dialog_hot(skip_r, Act::SkipOnboarding);

    let apply_hovered = ui.hover == Some(Act::ApplyOnboarding);
    p.round(
        apply_r,
        7.0,
        if apply_hovered {
            with_alpha(t.accent, 0xE0)
        } else {
            t.accent
        },
    );
    p.text(apply_label, apply_r, 13.0, true, 0xFFFF_FFFF, Align::Center);
    ui.dialog_hot(apply_r, Act::ApplyOnboarding);
}
