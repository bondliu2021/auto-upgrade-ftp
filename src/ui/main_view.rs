//! 主视图：对照 upgradeui.html 还原（header / body 左右两列 / footer）。

use crate::app::{ThemeChoice, UpgradeApp};
use crate::core::events::Command;
use crate::core::state::Stage;
use crate::ui::palette::{self, human_size, Palette, PRIMARY};
use crate::ui::widgets;
use egui::{Align, Align2, Button, Color32, CornerRadius, Id, Pos2, Rect, Sense, Shadow, Stroke, StrokeKind, Ui, Vec2};
use std::time::Instant;

const HEADER_H: f32 = 54.0;
const FOOTER_H: f32 = 76.0;
const RING_SIDE: f32 = 130.0;

pub fn render(app: &mut UpgradeApp, ui: &mut Ui) {
    // 主窗口模式下检测阶段（含连接失败）：显示等待窗口（400×124，统一 UI 风格 + 动画 + 步骤）
    if app.mode == crate::app::Mode::Main && (app.state.stage == Stage::Detecting || matches!(app.state.stage, Stage::Failed(_))) {
        render_waiting(app, ui);
        return;
    }
    let palette = app.palette();
    let full = ui.max_rect();
    let header_rect = Rect::from_min_size(full.left_top(), Vec2::new(full.width(), HEADER_H));
    let footer_rect = Rect::from_min_size(Pos2::new(full.left(), full.bottom() - FOOTER_H), Vec2::new(full.width(), FOOTER_H));
    {
        let painter = ui.painter();
        if !app.acrylic { painter.rect_filled(full, CornerRadius::ZERO, palette.bg()); }
        let glow_alpha = if palette.dark { 0.25 } else { 0.4 };
        widgets::radial_glow(painter, Pos2::new(100.0, 100.0), 200.0, PRIMARY, glow_alpha);
        widgets::radial_glow(painter, Pos2::new(full.right() - 95.0, full.bottom() - 95.0), 175.0, palette::VIOLET, glow_alpha * 0.75);
        painter.rect_filled(full, CornerRadius::ZERO, palette.card());
        painter.line_segment([header_rect.left_bottom(), header_rect.right_bottom()], Stroke::new(1.0, palette.border()));
        painter.line_segment([footer_rect.left_top(), footer_rect.right_top()], Stroke::new(1.0, palette.border()));
    }
    render_header(app, ui, header_rect);
    let body_rect = Rect::from_min_max(Pos2::new(full.left(), header_rect.bottom()), Pos2::new(full.right(), full.bottom() - FOOTER_H));
    render_body(app, ui, body_rect);
    render_footer(app, ui, footer_rect);
    if app.confirm_close { render_confirm_close(app, ui, full); }
    if let Stage::ClosingApp(name) = app.state.stage.clone() { render_need_close(app, ui, full, name); }
}

/// 等待窗口（400×124）：统一 UI 风格 + 内置 Spinner 旋转动画 + 单行当前步骤（居左、上下居中）。
fn render_waiting(app: &mut UpgradeApp, ui: &mut Ui) {
    let palette = app.palette();
    let full = ui.max_rect();
    let ctx = ui.ctx().clone();

    // 右上角关闭按钮（失败时可关闭）——先分配，避免与 painter 借用冲突
    if matches!(app.state.stage, Stage::Failed(_)) {
        let close_rect = Rect::from_center_size(Pos2::new(full.right() - 16.0, full.top() + 12.0), Vec2::new(20.0, 20.0));
        let resp = ui.allocate_rect(close_rect, Sense::click());
        let p = ui.painter();
        if resp.hovered() { p.rect_filled(close_rect, CornerRadius::same(4), palette.border()); }
        let fg = palette.text_secondary();
        let c = close_rect.center();
        p.line_segment([Pos2::new(c.x - 4.0, c.y - 4.0), Pos2::new(c.x + 4.0, c.y + 4.0)], Stroke::new(1.6, fg));
        p.line_segment([Pos2::new(c.x - 4.0, c.y + 4.0), Pos2::new(c.x + 4.0, c.y - 4.0)], Stroke::new(1.6, fg));
        if resp.clicked() { app.request_close(&ctx); }
    }

    // 卡片背景（与主窗口一致的半透明卡片 + 光晕）
    let painter = ui.painter();
    painter.rect_filled(full, CornerRadius::ZERO, palette.card());
    let glow_alpha = if palette.dark { 0.25 } else { 0.4 };
    widgets::radial_glow(painter, Pos2::new(60.0, 60.0), 120.0, PRIMARY, glow_alpha);

    let error = match app.state.stage.clone() {
        Stage::Failed(m) => Some(m),
        _ => None,
    };
    draw_waiting_content(ui, full, &palette, &app.state.waiting_step, error.as_deref());
}

/// 等待窗口主体（loader + 右侧单行步骤/错误），供真实等待窗口与 /config 预览共用。
/// 左侧动画用 egui 内置 Spinner：iOS 经典旋转弧（1s/圈）+ 弧长呼吸伸缩，自带持续重绘，纯时间驱动与状态无关。
pub fn draw_waiting_content(ui: &mut Ui, full: Rect, palette: &Palette, waiting_step: &str, error: Option<&str>) {
    let ring_rect = Rect::from_center_size(Pos2::new(60.0, full.center().y), Vec2::new(56.0, 56.0));
    // 内置 Spinner：旋转弧 + 弧长呼吸，明亮蓝色
    egui::Spinner::new()
        .size(56.0)
        .color(Color32::from_rgb(0x30, 0x9f, 0xff))
        .paint_at(ui, ring_rect);
    {
        let painter = ui.painter();
        painter.text(
            ring_rect.center(),
            Align2::CENTER_CENTER,
            "检查中",
            egui::FontId::proportional(11.0),
            palette.text_secondary(),
        );
    }

    // 右侧：单行当前步骤（上下居中）或错误信息（换行 + 超出滚动）
    let right_rect = Rect::from_min_max(
        Pos2::new(full.left() + 100.0, full.top() + 10.0),
        Pos2::new(full.right() - 22.0, full.bottom() - 10.0),
    );
    if let Some(msg) = error {
        // 错误信息：自动换行；内容超出区域高度时用滚动条查看
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
        egui::ScrollArea::vertical()
            .id_salt("waiting-error")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.label(
                    egui::RichText::new(format!("✗ {msg}"))
                        .size(12.0)
                        .color(palette::DANGER),
                );
            });
    } else {
        let step = current_step(waiting_step);
        ui.painter().text(
            Pos2::new(right_rect.left(), right_rect.center().y),
            Align2::LEFT_CENTER,
            step,
            egui::FontId::proportional(13.0),
            palette.text_primary(),
        );
    }
}

/// 由等待步骤推导当前步骤文字（单行显示）。
fn current_step(waiting_step: &str) -> &'static str {
    if !waiting_step.contains("连接服务器完成") {
        "连接服务器"
    } else if !waiting_step.contains("检查更新完成") {
        "检查更新"
    } else {
        "文件对比"
    }
}

fn render_header(app: &mut UpgradeApp, ui: &mut Ui, rect: Rect) {
    let palette = app.palette();
    let ctx = ui.ctx().clone();
    let logo_rect = Rect::from_min_size(Pos2::new(rect.left() + 18.0, rect.center().y - 10.0), Vec2::new(20.0, 20.0));
    let painter = ui.painter();
    painter.rect_filled(logo_rect, CornerRadius::same(5), palette::PRIMARY);
    let c = logo_rect.center();
    painter.line_segment([Pos2::new(c.x, c.y + 5.0), Pos2::new(c.x, c.y - 5.0)], Stroke::new(2.0, Color32::WHITE));
    painter.line_segment([Pos2::new(c.x - 3.5, c.y - 1.0), Pos2::new(c.x, c.y - 5.5)], Stroke::new(2.0, Color32::WHITE));
    painter.line_segment([Pos2::new(c.x + 3.5, c.y - 1.0), Pos2::new(c.x, c.y - 5.5)], Stroke::new(2.0, Color32::WHITE));
    painter.text(Pos2::new(logo_rect.right() + 8.0, rect.center().y), Align2::LEFT_CENTER, &app.cfg.ui.title, egui::FontId::proportional(18.0), palette.text_primary());
    let close_rect = Rect::from_center_size(Pos2::new(rect.right() - 18.0 - 16.0, rect.center().y), Vec2::new(32.0, 32.0));
    let theme_rect = Rect::from_center_size(Pos2::new(close_rect.left() - 6.0 - 16.0, rect.center().y), Vec2::new(32.0, 32.0));
    let theme_resp = ui.allocate_rect(theme_rect, Sense::click());
    let painter = ui.painter();
    if theme_resp.hovered() { painter.rect_filled(theme_rect, CornerRadius::same(8), palette.border()); }
    let fg = if theme_resp.hovered() { palette.text_primary() } else { palette.text_secondary() };
    draw_sun(&painter, theme_rect.center(), fg);
    let close_resp = ui.allocate_rect(close_rect, Sense::click());
    let painter = ui.painter();
    if close_resp.hovered() { painter.rect_filled(close_rect, CornerRadius::same(8), palette.border()); }
    let fg = if close_resp.hovered() { palette.text_primary() } else { palette.text_secondary() };
    let c = close_rect.center();
    painter.line_segment([Pos2::new(c.x - 5.0, c.y - 5.0), Pos2::new(c.x + 5.0, c.y + 5.0)], Stroke::new(2.0, fg));
    painter.line_segment([Pos2::new(c.x - 5.0, c.y + 5.0), Pos2::new(c.x + 5.0, c.y - 5.0)], Stroke::new(2.0, fg));
    if close_resp.clicked() { app.request_close(&ctx); }
    egui::Popup::menu(&theme_resp).show(|ui| {
        for (label, choice) in [("浅色", ThemeChoice::Light), ("深色", ThemeChoice::Dark), ("跟随系统", ThemeChoice::System)] {
            let sel = app.theme_pref == choice;
            let resp = ui.add_sized(Vec2::new(100.0, 26.0), Button::new(egui::RichText::new(label).size(12.0).color(if sel { palette::PRIMARY } else { palette.text_secondary() })));
            if resp.clicked() {
                app.theme_pref = choice;
                app.cfg.ui.theme = match choice { ThemeChoice::Light => "light".into(), ThemeChoice::Dark => "dark".into(), ThemeChoice::System => "system".into() };
                ctx.set_theme(choice.preference());
            }
        }
    });
    let drag_rect = Rect::from_min_max(Pos2::new(logo_rect.right() + 90.0, rect.top()), Pos2::new(theme_rect.left() - 4.0, rect.bottom()));
    let drag_resp = ui.allocate_rect(drag_rect, Sense::click_and_drag());
    if drag_resp.dragged() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
}

fn draw_sun(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    painter.circle_stroke(Pos2::new(c.x, c.y), 4.5, stroke);
    for (dx, dy) in [(0.0, -8.0), (0.0, 8.0), (-8.0, 0.0), (8.0, 0.0), (-5.5, -5.5), (5.5, -5.5), (-5.5, 5.5), (5.5, 5.5)] {
        let (x, y) = (dx, dy);
        painter.line_segment([Pos2::new(c.x + x * 0.75, c.y + y * 0.75), Pos2::new(c.x + x, c.y + y)], stroke);
    }
}

fn render_body(app: &mut UpgradeApp, ui: &mut Ui, rect: Rect) {
    let left_w = 150.0;
    let left = Rect::from_min_max(Pos2::new(rect.left() + 22.0, rect.top() + 18.0), Pos2::new(rect.left() + 22.0 + left_w, rect.bottom() - 6.0));
    let right = Rect::from_min_max(Pos2::new(left.right() + 20.0, rect.top() + 18.0), Pos2::new(rect.right() - 22.0, rect.bottom() - 6.0));
    // 环形进度顶部与右侧文件列表顶部顶端对齐（文件列表顶部含 30px 标题行）
    let list_top = right.top() + 30.0;
    render_left(app, ui, left, list_top);
    render_right(app, ui, right);
}

fn render_left(app: &mut UpgradeApp, ui: &mut Ui, rect: Rect, list_top: f32) {
    let palette = app.palette();
    let ctx = ui.ctx().clone();
    let t = ctx.input(|i| i.time);
    let painter = ui.painter();
    let stage = app.state.stage.clone();
    // 环形进度：左右居中于左列（中心定位），顶部与文件列表顶部顶端对齐
    let ring_rect = Rect::from_center_size(Pos2::new(rect.center().x, list_top + RING_SIDE / 2.0), Vec2::new(RING_SIDE, RING_SIDE));
    match &stage {
        Stage::Detecting => {
            widgets::ring_indeterminate(painter, ring_rect, &palette, t);
            painter.text(ring_rect.center(), Align2::CENTER_CENTER, "检测中", egui::FontId::proportional(12.0), palette.text_secondary());
        }
        Stage::Complete | Stage::NoUpdate => {
            let p = match &stage { Stage::Complete => { let since = app.complete_at.map(|i| i.elapsed().as_secs_f64()).unwrap_or(0.6); ((since / 0.6).min(1.0)) as f32 } _ => 1.0 };
            widgets::check_icon(ui.painter(), Rect::from_center_size(ring_rect.center(), Vec2::new(60.0, 60.0)), p);
        }
        Stage::Failed(_) => { widgets::ring_failed(painter, ring_rect, &palette); }
        _ => {
            let target = if matches!(stage, Stage::ClosingApp(_)) { 1.0 } else { app.state.percent };
            let anim = ctx.animate_value_with_time(Id::unique("ring-anim"), target, 0.3);
            widgets::ring_progress(painter, ring_rect, anim, &palette);
            let pct = (anim * 100.0).round() as i32;
            // 百分比在环形区域内上下居中
            painter.text(ring_rect.center(), Align2::CENTER_CENTER, format!("{pct}%"), egui::FontId::proportional(24.0), palette.text_primary());
        }
    }
    // 环形下方：当前已下载总大小 / 待更新文件总大小（左右居中）
    let size_line = format!("{} / {}", human_size(app.state.done_total), human_size(app.state.total_size));
    let sg = painter.layout_no_wrap(size_line.into(), egui::FontId::proportional(12.0), palette.text_secondary());
    // 文本顶缘距环形进度底缘 16px（文本垂直中心 = ring 底缘 + 16 + 半行高）
    let txt_y = ring_rect.bottom() + 16.0 + sg.size().y / 2.0;
    painter.galley(Pos2::new(rect.center().x - sg.size().x / 2.0, txt_y - sg.size().y / 2.0), sg, palette.text_secondary());
}

fn render_right(app: &mut UpgradeApp, ui: &mut Ui, rect: Rect) {
    let palette = app.palette();
    let count = app.state.files.len();
    let top = rect.top();
    let count_text = format!("{count} 个文件");
    let count_w = galley_width(&count_text, 22.0);
    { let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(rect.left(), top - 6.0), Vec2::new(count_w + 4.0, 28.0)))); widgets::gradient_text(&mut ui2, &count_text, 22.0, Palette::ring_gradient); }
    let painter = ui.painter();
    let tag_text = match &app.state.stage { Stage::Detecting => "同步中", Stage::Ready | Stage::ClosingApp(_) => "需更新", Stage::Downloading => "同步中", Stage::Complete | Stage::NoUpdate => "最新", Stage::Failed(_) => "失败" };
    let tag_galley = painter.layout_no_wrap(tag_text.into(), egui::FontId::proportional(11.0), palette.tag_fg());
    let tag_w = tag_galley.size().x + 16.0;
    let tag_rect = Rect::from_min_size(Pos2::new(rect.left() + (count_w + 12.0).max(90.0), top - 1.0), Vec2::new(tag_w, 20.0));
    painter.rect_filled(tag_rect, CornerRadius::same(10), palette.tag_bg());
    painter.galley(tag_rect.center() - tag_galley.size() / 2.0, tag_galley, palette.tag_fg());
    let size_text = human_size(app.state.total_size);
    painter.text(Pos2::new(rect.right(), top + 2.0), Align2::RIGHT_TOP, format!("共 {size_text}"), egui::FontId::proportional(12.0), palette.text_secondary());
    let list_top = top + 30.0;
    let list_rect = Rect::from_min_max(Pos2::new(rect.left(), list_top), Pos2::new(rect.right(), rect.bottom()));
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
    egui::ScrollArea::vertical().id_salt("file-list").max_height(list_rect.height().min(200.0)).auto_shrink([false, false]).show(&mut ui2, |ui| {
        let fps = &app.state.file_progresses;
        let avail_w = ui.available_width();
        let row_h = 36.0;

        // 列宽（固定百分比）：进度条 24% | 文件大小 22% | 下载状态 12% | 文件名取剩余
        // 超列宽文本由 fit_text 截断加"…"兜底（极窄窗口防溢出）
        let bar_w = avail_w * 0.24;
        let size_w = avail_w * 0.22;
        let status_w = avail_w * 0.12;
        let name_w = avail_w - bar_w - size_w - status_w;
        // 渲染顺序：未完成在前，完成在后
        let mut order: Vec<usize> = (0..fps.len()).collect();
        order.sort_by_key(|&i| if fps[i].status == 2 { 1 } else { 0 });
        for &i in &order {
            let fp = &fps[i];
            let is_current = fp.status == 1;
            let row_top = ui.min_rect().bottom();
            let row_center_y = row_top + row_h / 2.0;
            let col_left = ui.min_rect().left();

            if is_current {
                let bg_rect = Rect::from_min_size(Pos2::new(col_left - 4.0, row_top - 2.0), Vec2::new(avail_w + 8.0, row_h + 4.0));
                ui.painter().rect_filled(bg_rect, CornerRadius::same(6), palette.tag_bg());
                let bar_rect = Rect::from_min_size(Pos2::new(bg_rect.left(), bg_rect.top() + 4.0), Vec2::new(3.0, row_h - 4.0));
                ui.painter().rect_filled(bar_rect, CornerRadius::same(2), palette::PRIMARY);
            }

            // 文件名（超长截断加"…"，严格限制在 name_w 内，绝不过界）
            let name_full = fp.name.replace('/', "\\\\");
            let (name_text, name_galley) = fit_text(ui.painter(), name_full, 13.0, palette.text_primary(), name_w);
            ui.painter().galley(Pos2::new(col_left, row_center_y - name_galley.size().y / 2.0), name_galley, palette.text_primary());

            // 进度条（只显示进度条，居中在 bar 列内）
            let bar_col_x = col_left + name_w;
            let bar_h = 6.0;
            let bar_rect = Rect::from_min_size(Pos2::new(bar_col_x, row_center_y - bar_h / 2.0), Vec2::new(bar_w, bar_h));
            ui.painter().rect_filled(bar_rect, CornerRadius::same(3), palette.border());
            if fp.status > 0 {
                let fill_w = (bar_w * (fp.done as f32 / fp.size.max(1) as f32)).min(bar_w);
                ui.painter().rect_filled(Rect::from_min_size(bar_rect.left_top(), Vec2::new(fill_w.max(2.0), bar_h)), CornerRadius::same(3), if fp.status == 1 { palette::VIOLET } else { palette::SUCCESS });
            }

            // 文件大小（居中于 size 列；超宽截断兜底，绝不过界不压进度条）
            let size_col_x = col_left + name_w + bar_w;
            let size_str = if fp.status == 1 && fp.size > 0 { format!("{}/{}", human_size(fp.done), human_size(fp.size)) } else { human_size(fp.size) };
            let (size_text, size_galley) = fit_text(ui.painter(), size_str, 11.0, palette.text_secondary(), size_w - 8.0);
            ui.painter().galley(Pos2::new(size_col_x + (size_w - size_galley.size().x) / 2.0, row_center_y - size_galley.size().y / 2.0), size_galley, palette.text_secondary());

            // 状态胶囊（居中于 status 列；超宽截断兜底）
            let status_col_x = col_left + name_w + bar_w + size_w;
            let (status_text, status_color, status_bg) = match fp.status {
                0 => ("等待".to_string(), palette.text_secondary(), palette.border()),
                1 => { let pct = if fp.size > 0 { (fp.done as f32 / fp.size as f32 * 100.0).round() as i32 } else { 0 }; (format!("{pct}%"), palette::VIOLET, palette.tag_bg()) }
                _ => ("完成".to_string(), palette::SUCCESS, palette.tag_bg()),
            };
            let (st_text, st_galley) = fit_text(ui.painter(), status_text.clone(), 11.0, status_color, status_w - 14.0);
            let sr = Rect::from_min_size(Pos2::new(status_col_x + (status_w - st_galley.size().x - 12.0) / 2.0, row_center_y - 11.0), Vec2::new(st_galley.size().x + 12.0, 22.0));
            ui.painter().rect_filled(sr, CornerRadius::same(11), status_bg);
            ui.painter().galley(sr.center() - st_galley.size() / 2.0, st_galley, status_color);

            ui.allocate_space(Vec2::new(0.0, row_h));
        }
    });
    ui.advance_cursor_after_rect(rect);
}

/// 文本超宽时按字符截断加"…"（保证绘制宽度 ≤ max_w，绝不过界）。
fn fit_text(painter: &egui::Painter, text: String, size: f32, color: egui::Color32, max_w: f32) -> (String, std::sync::Arc<egui::Galley>) {
    let g = painter.layout_no_wrap(text.clone().into(), egui::FontId::proportional(size), color);
    if g.size().x <= max_w {
        return (text, g);
    }
    let ellipsis = "…";
    let chars: Vec<char> = text.chars().collect();
    let mut cut = chars.len();
    while cut > 0 {
        let candidate: String = chars[..cut].iter().collect::<String>() + ellipsis;
        let cg = painter.layout_no_wrap(candidate.clone().into(), egui::FontId::proportional(size), color);
        if cg.size().x <= max_w {
            return (candidate, cg);
        }
        cut -= 1;
    }
    let t = ellipsis.to_string();
    (t.clone(), painter.layout_no_wrap(t.into(), egui::FontId::proportional(size), color))
}

fn galley_width(text: &str, size: f32) -> f32 { let mut w = 0.0f32; for ch in text.chars() { w += if ch.is_ascii() { size * 0.55 } else { size }; } w }

fn render_footer(app: &mut UpgradeApp, ui: &mut Ui, rect: Rect) {
    let palette = app.palette();
    let ctx = ui.ctx().clone();
    let t = ctx.input(|i| i.time);
    let bar_rect = Rect::from_min_size(Pos2::new(rect.left() + 22.0, rect.top() + 12.0), Vec2::new(rect.width() - 44.0, 6.0));
    let painter = ui.painter();
    match &app.state.stage {
        Stage::Downloading => widgets::linear_progress(painter, bar_rect, app.state.percent, &palette, t, true),
        Stage::ClosingApp(_) => widgets::linear_progress(painter, bar_rect, 1.0, &palette, t, true),
        _ => widgets::linear_progress(painter, bar_rect, 0.0, &palette, t, false),
    }
    let btn_row_top = bar_rect.bottom() + 10.0;
    let btn_area = Rect::from_min_max(Pos2::new(rect.left() + 22.0, btn_row_top), Pos2::new(rect.right() - 22.0, rect.bottom() - 12.0));
    let stage = app.state.stage.clone();
    let (primary_text, primary_enabled, secondary) = match &stage {
        Stage::Detecting => ("检查中...".to_string(), false, None),
        Stage::Ready => ("立即更新".to_string(), true, Some(("退出".to_string(), false))),
        Stage::NoUpdate => { if app.cfg.run.exe.trim().is_empty() { ("关闭".to_string(), true, None) } else { ("运行程序".to_string(), true, None) } }
        Stage::Downloading => ("下载中...".to_string(), false, None),
        Stage::Complete => ("运行程序".to_string(), true, Some(("退出".to_string(), false))),
        Stage::ClosingApp(_) => ("等待中...".to_string(), false, Some(("取消".to_string(), true))),
        Stage::Failed(_) => ("重试".to_string(), true, Some(("退出".to_string(), false))),
    };
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(btn_area));
    ui2.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
        let primary_btn = gradient_button(ui, &primary_text, primary_enabled, 32.0);
        if primary_btn.clicked() {
            match &stage { Stage::Ready => { let _ = app.cmd_tx.send(Command::Start); } Stage::NoUpdate | Stage::Complete => { app.ran_sent = true; let _ = app.cmd_tx.send(Command::Run); } Stage::Failed(_) => { app.restart_worker(&ctx, false); } _ => {} }
        }
        if let Some((text, _)) = &secondary {
            ui.add_space(6.0);
            let btn = secondary_button(ui, text, palette);
            if btn.clicked() { match &stage { Stage::ClosingApp(_) => { app.confirm_close_cancel_download(&ctx); } _ => { app.request_close(&ctx); } } }
        }
    });
}

fn gradient_button(ui: &mut Ui, text: &str, enabled: bool, h: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(96.0, h), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = resp.hovered() && enabled;
    let mut r = rect;
    if hovered { r = r.translate(Vec2::new(0.0, -1.0)); }
    let painter = ui.painter();
    let shadow_a = if hovered { 0.40 } else { 0.30 };
    let shadow = Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_rgba_unmultiplied(79, 70, 229, (shadow_a * 255.0) as u8) };
    painter.add(shadow.as_shape(r, CornerRadius::same(8)));
    widgets::gradient_rect(painter, r, 8.0, |pos| { let tx = (pos.x - r.left()) / r.width().max(1.0); let ty = (pos.y - r.top()) / r.height().max(1.0); let t = ((tx + ty) / 2.0).clamp(0.0, 1.0); let mut c = palette::lerp_color(palette::PRIMARY, palette::ACCENT, t); if !enabled { c = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 128); } c });
    let mut text_color = Color32::WHITE;
    if !enabled { text_color = Color32::from_rgba_unmultiplied(255, 255, 255, 128); }
    painter.text(r.center(), Align2::CENTER_CENTER, text.to_owned(), egui::FontId::proportional(13.0), text_color);
    resp
}

fn secondary_button(ui: &mut Ui, text: &str, palette: Palette) -> egui::Response {
    // 自绘次按钮：hover 时背景变浅 + 边框颜色加深（与主按钮一致的交互反馈）
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(72.0, 32.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let painter = ui.painter();
    let bg = if hovered { palette.border() } else { Color32::TRANSPARENT };
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    let border_color = if hovered { palette.text_primary() } else { palette.border() };
    painter.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, border_color), StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, text.to_owned(), egui::FontId::proportional(13.0), palette.text_secondary());
    resp
}

fn render_need_close(app: &mut UpgradeApp, ui: &mut Ui, full: Rect, name: String) {
    let ctx = ui.ctx().clone();
    let palette = app.palette();
    let painter = ui.painter();
    painter.rect_filled(full, CornerRadius::ZERO, Color32::from_black_alpha(96));
    let size = Vec2::new(340.0, 160.0);
    let win = Rect::from_center_size(full.center(), size);
    let painter = ui.painter();
    painter.rect_filled(win, CornerRadius::same(10), palette.card());
    painter.rect_stroke(win, CornerRadius::same(10), Stroke::new(1.0, palette.border()), StrokeKind::Inside);
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(win.shrink(16.0)));
    ui2.vertical_centered(|ui| {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(format!("程序 {name} 正在运行")).size(14.0).strong().color(palette.text_primary()));
        ui.add_space(6.0);
        ui.label(egui::RichText::new("更新需要替换它的文件。是否关闭该程序并继续更新？").size(12.0).color(palette.text_secondary()));
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let btn = Button::new(egui::RichText::new("关闭程序并继续").size(13.0).color(Color32::WHITE)).min_size(Vec2::new(128.0, 32.0)).corner_radius(8).fill(palette::PRIMARY);
            if ui.add(btn).clicked() { let _ = app.cmd_tx.send(Command::ConfirmCloseApp); }
            ui.add_space(8.0);
            let btn = Button::new(egui::RichText::new("取消更新").size(13.0).color(palette.text_secondary())).min_size(Vec2::new(96.0, 32.0)).corner_radius(8).stroke(egui::Stroke::new(1.0, palette.border())).fill(Color32::TRANSPARENT);
            if ui.add(btn).clicked() { app.confirm_close_cancel_download(&ctx); }
        });
    });
}

fn render_confirm_close(app: &mut UpgradeApp, ui: &mut Ui, full: Rect) {
    let ctx = ui.ctx().clone();
    let palette = app.palette();
    let dim = full;
    let painter = ui.painter();
    painter.rect_filled(dim, CornerRadius::ZERO, Color32::from_black_alpha(96));
    let size = Vec2::new(320.0, 150.0);
    let win = Rect::from_center_size(dim.center(), size);
    let painter = ui.painter();
    painter.rect_filled(win, CornerRadius::same(10), palette.card());
    painter.rect_stroke(win, CornerRadius::same(10), Stroke::new(1.0, palette.border()), StrokeKind::Inside);
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(win.shrink(16.0)));
    ui2.vertical_centered(|ui| {
        ui.add_space(6.0);
        ui.label(egui::RichText::new("正在下载更新文件，确定要退出吗？").size(14.0).strong().color(palette.text_primary()));
        ui.add_space(6.0);
        ui.label(egui::RichText::new("退出后已下载的文件会保留，下次继续。").size(12.0).color(palette.text_secondary()));
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let btn = Button::new(egui::RichText::new("取消下载并退出").size(13.0).color(Color32::WHITE)).min_size(Vec2::new(120.0, 32.0)).corner_radius(8).fill(palette::PRIMARY);
            if ui.add(btn).clicked() { app.confirm_close_cancel_download(&ctx); }
            ui.add_space(8.0);
            let btn = Button::new(egui::RichText::new("继续下载").size(13.0).color(palette.text_secondary())).min_size(Vec2::new(120.0, 32.0)).corner_radius(8).stroke(egui::Stroke::new(1.0, palette.border())).fill(Color32::TRANSPARENT);
            if ui.add(btn).clicked() { app.keep_downloading(); }
        });
    });
}

#[allow(dead_code)]
fn auto_run_hint() -> Instant { Instant::now() }
