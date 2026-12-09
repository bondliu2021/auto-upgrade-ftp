//! /config 配置窗口：FTP 信息 + 运行目标 + UI 选项 + 测试连接 + 写入 exe。

use crate::app::{ThemeChoice, UpgradeApp};
use crate::core::worker;
use crate::embedded::config::{write_to_self, Config, FtpCfg, RunCfg, UiCfg};
use crate::ui::palette::{self, Palette, PRIMARY};
use egui::{Align, Align2, Button, Color32, ComboBox, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::time::{Duration, Instant};

pub struct ConfigEdit {
    pub host: String,
    pub port: String,
    pub user: String,
    pub password: String,
    pub show_password: bool,
    pub ftp_type: u8,
    pub path: String,
    pub run_exe: String,
    pub run_args: String,
    pub auto_start: bool,
    pub auto_run: bool,
    pub run_when_nothing: bool,
    pub title: String,
    pub theme: String,
    pub icon_path: String,
    /// (ok, message)
    pub test_result: Option<(bool, String)>,
    pub testing: bool,
    pub saved_at: Option<Instant>,
    pub save_error: Option<String>,
}

impl Default for ConfigEdit {
    fn default() -> Self {
        Self::from_cfg(&Config::default())
    }
}

impl ConfigEdit {
    pub fn from_cfg(cfg: &Config) -> Self {
        Self {
            host: cfg.ftp.host.clone(),
            port: cfg.ftp.port.to_string(),
            user: cfg.ftp.user.clone(),
            password: cfg.ftp.password.clone(),
            show_password: false,
            ftp_type: cfg.ftp.ftp_type,
            path: cfg.ftp.path.clone(),
            run_exe: cfg.run.exe.clone(),
            run_args: cfg.run.args.clone(),
            auto_start: cfg.run.auto_start,
            auto_run: cfg.run.auto_run,
            run_when_nothing: cfg.run.run_when_nothing,
            title: cfg.ui.title.clone(),
            theme: cfg.ui.theme.clone(),
            icon_path: cfg.ui.icon_path.clone(),
            test_result: None,
            testing: false,
            saved_at: None,
            save_error: None,
        }
    }

    pub fn ftp_cfg(&self) -> Option<FtpCfg> {
        let port: u16 = self.port.trim().parse().ok()?;
        if self.host.trim().is_empty() {
            return None;
        }
        Some(FtpCfg {
            host: self.host.trim().to_string(),
            port,
            user: self.user.clone(),
            password: self.password.clone(),
            ftp_type: self.ftp_type,
            path: self.path.trim().to_string(),
            passive: true,
        })
    }

    pub fn to_config(&self) -> Config {
        let port = self.port.trim().parse().unwrap_or(21u16);
        Config {
            ftp: FtpCfg {
                host: self.host.trim().to_string(),
                port,
                user: self.user.trim().to_string(),
                password: self.password.clone(),
                ftp_type: self.ftp_type,
                path: self.path.trim().to_string(),
                passive: true,
            },
            run: RunCfg {
                exe: self.run_exe.trim().to_string(),
                args: self.run_args.trim().to_string(),
                auto_start: self.auto_start,
                auto_run: self.auto_run,
                run_when_nothing: self.run_when_nothing,
            },
            ui: UiCfg {
                title: if self.title.trim().is_empty() { "软件更新".into() } else { self.title.clone() },
                theme: self.theme.clone(),
                icon_path: self.icon_path.trim().to_string(),
            },
        }
    }
}

pub fn render(app: &mut UpgradeApp, ui: &mut Ui) {
    let palette = app.palette();
    let ctx = ui.ctx().clone();
    let full = ui.max_rect();

    // 背景（与主视图一致的卡片风格）
    let painter = ui.painter();
    if !app.acrylic {
        painter.rect_filled(full, CornerRadius::ZERO, palette.bg());
    }
    let painter = ui.painter_at(full);
    widgets_bg_glow(&painter, full, &palette);
    painter.rect_filled(full, CornerRadius::ZERO, palette.card());

    // 内容（底部留 30px 内边距，按钮不贴窗口底边）
    let body = full.shrink2(egui::Vec2::new(22.0, 30.0));
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(body));

    ui2.vertical(|ui| {
        ui.add_space(6.0);
        // 标题栏拖动区（整行可拖动窗口）
        let header_rect = Rect::from_min_size(
            ui.min_rect().left_top(),
            Vec2::new(ui.available_width(), 28.0),
        );
        let drag_resp = ui.allocate_rect(header_rect, Sense::click_and_drag());
        let painter = ui.painter();
        painter.text(
            Pos2::new(header_rect.left(), header_rect.center().y),
            Align2::LEFT_CENTER,
            "升级程序配置",
            egui::FontId::proportional(16.0),
            palette.text_primary(),
        );
        if drag_resp.dragged() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.add_space(8.0);

        // ── FTP ──
        section(ui, "FTP 服务器", &palette);
        row2(
            ui,
            "FTP 服务器地址",
            &mut app.cfg_edit.host,
            240.0,
            "端口",
            &mut app.cfg_edit.port,
            80.0,
            &palette,
        );
        row1(ui, "用户名", &mut app.cfg_edit.user, 328.0, &palette);
        // 密码 + 显示按钮
        ui.horizontal(|ui| {
            label_col(ui, "密码", 96.0, &palette);
            let edit = egui::TextEdit::singleline(&mut app.cfg_edit.password)
                .desired_width(240.0)
                .font(egui::FontId::monospace(12.0))
                .password(!app.cfg_edit.show_password);
            ui.add(edit);
            if ui
                .add_sized(Vec2::new(56.0, 26.0), Button::new(if app.cfg_edit.show_password { "隐藏" } else { "显示" }).small())
                .clicked()
            {
                app.cfg_edit.show_password = !app.cfg_edit.show_password;
            }
        });
        // FTP 类型
        ui.horizontal(|ui| {
            label_col(ui, "FTP 类型", 96.0, &palette);
            ComboBox::from_id_salt("ftp-type")
                .selected_text(ftp_type_name(app.cfg_edit.ftp_type))
                .width(140.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.cfg_edit.ftp_type, 0, ftp_type_name(0));
                    ui.selectable_value(&mut app.cfg_edit.ftp_type, 1, ftp_type_name(1));
                    ui.selectable_value(&mut app.cfg_edit.ftp_type, 2, ftp_type_name(2));
                });
            if app.cfg_edit.ftp_type != 0 {
                ui.label(
                    egui::RichText::new("（暂不支持，仅普通 FTP 可用）")
                        .size(11.0)
                        .color(palette::DANGER),
                );
            }
        });
        row1(ui, "更新文件目录", &mut app.cfg_edit.path, 328.0, &palette);

        ui.add_space(6.0);
        sep(ui, &palette);
        ui.add_space(4.0);

        // ── 运行 ──
        section(ui, "更新完成后", &palette);
        ui.horizontal(|ui| {
            label_col(ui, "运行程序", 96.0, &palette);
            ui.add_sized(
                Vec2::new(220.0, 26.0),
                egui::TextEdit::singleline(&mut app.cfg_edit.run_exe),
            );
            ui.label(
                egui::RichText::new("可填相对/绝对路径")
                    .size(11.0)
                    .color(palette.text_secondary()),
            );
        });
        row1(ui, "启动参数", &mut app.cfg_edit.run_args, 328.0, &palette);
        // 3 个 checkbox 竖排（各占一行，最左端对齐，避免横向溢出）
        ui.vertical(|ui| {
            ui.add(egui::Checkbox::new(
                &mut app.cfg_edit.auto_start,
                "检测到更新时自动下载",
            ));
            ui.add(egui::Checkbox::new(
                &mut app.cfg_edit.auto_run,
                "更新完成后自动运行程序",
            ));
            ui.add(egui::Checkbox::new(
                &mut app.cfg_edit.run_when_nothing,
                "无更新时也运行程序",
            ));
        });

        ui.add_space(6.0);
        sep(ui, &palette);
        ui.add_space(4.0);

        // ── UI ──
        section(ui, "界面", &palette);
        ui.horizontal(|ui| {
            label_col(ui, "窗口标题", 96.0, &palette);
            ui.add_sized(
                Vec2::new(180.0, 26.0),
                egui::TextEdit::singleline(&mut app.cfg_edit.title),
            );
            ui.add_space(24.0);
            label_col(ui, "主题", 44.0, &palette);
            let theme_label = match ThemeChoice::from_str(&app.cfg_edit.theme) {
                ThemeChoice::Light => "浅色",
                ThemeChoice::Dark => "深色",
                ThemeChoice::System => "跟随系统",
            };
            ComboBox::from_id_salt("cfg-theme")
                .selected_text(theme_label)
                .width(110.0)
                .show_ui(ui, |ui| {
                    let mut t = app.cfg_edit.theme.clone();
                    ui.selectable_value(&mut t, "light".into(), "浅色");
                    ui.selectable_value(&mut t, "dark".into(), "深色");
                    ui.selectable_value(&mut t, "system".into(), "跟随系统");
                    app.cfg_edit.theme = t;
                });
        });
        // exe 图标（.ico 路径，手动输入或复制粘贴；浏览按钮已移除）
        ui.horizontal(|ui| {
            label_col(ui, "exe 图标", 96.0, &palette);
            ui.add_sized(
                Vec2::new(220.0, 26.0),
                egui::TextEdit::singleline(&mut app.cfg_edit.icon_path),
            );
            ui.label(
                egui::RichText::new("留空使用内置图标")
                    .size(11.0)
                    .color(palette.text_secondary()),
            );
        });

        // 与 exe 图标行保持 20px 距离
        ui.add_space(20.0);
        // 状态行（测试结果 / 保存提示）——与按钮行保持 20px 距离
        if let Some((ok, msg)) = &app.cfg_edit.test_result {
            let color = if *ok { palette::SUCCESS } else { palette::DANGER };
            ui.label(egui::RichText::new(msg.clone()).size(12.0).color(color));
        }
        if let Some(err) = &app.cfg_edit.save_error {
            ui.label(egui::RichText::new(err.clone()).size(12.0).color(palette::DANGER));
        }
        if let Some(t) = app.cfg_edit.saved_at {
            if t.elapsed() < Duration::from_millis(1500) {
                ui.label(
                    egui::RichText::new("配置已写入 exe，程序即将退出…")
                        .size(13.0)
                        .strong()
                        .color(palette::SUCCESS),
                );
            }
        }
        ui.add_space(20.0);

        // 按钮行
        ui.horizontal(|ui| {
                let palette2 = app.palette();
                // 测试连接（自绘：hover 时背景变浅 + 边框颜色加深）
                let test_label = if app.cfg_edit.testing { "测试中..." } else { "测试连接" };
                let test_resp = cfg_button(ui, test_label, !app.cfg_edit.testing, 84.0, &palette2);
                if test_resp.clicked() {
                    if let Some(f) = app.cfg_edit.ftp_cfg() {
                        app.cfg_edit.testing = true;
                        app.cfg_edit.test_result = None;
                        if let Some(tx) = &app.ev_tx_for_test {
                            worker::test_connection(f, tx.clone(), ctx.clone());
                        }
                    } else {
                        app.cfg_edit.test_result =
                            Some((false, "请填写正确的服务器地址与端口".into()));
                    }
                }

                ui.add_space(6.0);
                // 预览等待窗口（测试等待窗口视觉效果）
                let preview_resp = cfg_button(ui, "预览等待窗口", true, 108.0, &palette2);
                if preview_resp.clicked() {
                    app.preview_waiting = true;
                }

                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    // 保存并写入 exe
                    let save_btn = Button::new(
                        egui::RichText::new("保存并写入 exe").size(13.0).color(Color32::WHITE),
                    )
                    .min_size(Vec2::new(128.0, 30.0))
                    .corner_radius(8)
                    .fill(palette::PRIMARY);
                    if ui.add(save_btn).clicked() {
                        match validate(&app.cfg_edit) {
                            Ok(cfg) => match write_to_self(&cfg) {
                                Ok(()) => {
                                    app.cfg_edit.saved_at = Some(Instant::now());
                                    app.cfg_edit.save_error = None;
                                }
                                Err(e) => app.cfg_edit.save_error = Some(e.user_msg()),
                            },
                            Err(msg) => app.cfg_edit.save_error = Some(msg),
                        }
                    }
                    ui.add_space(6.0);
                    // 取消（自绘：hover 时背景变浅 + 边框颜色加深）
                    let cancel_resp = cfg_button(ui, "取消", true, 72.0, &palette2);
                    if cancel_resp.clicked() {
                        app.request_close(&ctx);
                    }
                });
            });
        });

    // 保存成功 1.5s 后退出；未到时间时请求重绘（egui 无输入不重绘，定时退出会饿死）
    if let Some(t) = app.cfg_edit.saved_at {
        if t.elapsed() >= Duration::from_millis(1500) {
            app.exit(&ctx);
        } else {
            ctx.request_repaint();
        }
    }

    // 等待窗口预览（/config 中"预览等待窗口"按钮）：400×124 浮层，与实际等待窗口完全一致
    if app.preview_waiting {
        let ctx2 = ui.ctx().clone();
        let screen = ctx2.viewport_rect();
        let anchor = Pos2::new(screen.center().x - 200.0, screen.center().y - 62.0);
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("preview-layer"));
        egui::Popup::new(egui::Id::new("waiting-preview"), ctx2, anchor, layer).show(|ui2| {
            let full = ui2.max_rect();
            // 预览区域固定 400×124
            let target = Rect::from_center_size(full.center(), Vec2::new(400.0, 124.0));
            let mut child = ui2.new_child(egui::UiBuilder::new().max_rect(target));
            let palette = app.palette();
            let painter = child.painter();
            painter.rect_filled(target, CornerRadius::same(10), palette.card());
            let glow_alpha = if palette.dark { 0.25 } else { 0.4 };
            crate::ui::widgets::radial_glow(painter, Pos2::new(60.0, 60.0), 120.0, PRIMARY, glow_alpha);
            // 右上角关闭按钮
            let close_rect = Rect::from_center_size(Pos2::new(target.right() - 16.0, target.top() + 12.0), Vec2::new(20.0, 20.0));
            let resp = child.allocate_rect(close_rect, Sense::click());
            let p = child.painter();
            if resp.hovered() { p.rect_filled(close_rect, CornerRadius::same(4), palette.border()); }
            let fg = palette.text_secondary();
            let c = close_rect.center();
            p.line_segment([Pos2::new(c.x - 4.0, c.y - 4.0), Pos2::new(c.x + 4.0, c.y + 4.0)], Stroke::new(1.6, fg));
            p.line_segment([Pos2::new(c.x - 4.0, c.y + 4.0), Pos2::new(c.x + 4.0, c.y - 4.0)], Stroke::new(1.6, fg));
            if resp.clicked() { app.preview_waiting = false; }
            // 主体（内置 Spinner + 当前步骤）——与实际等待窗口完全一致
            crate::ui::main_view::draw_waiting_content(&mut child, target, &palette, "", None);
        });
    }
}

fn widgets_bg_glow(painter: &egui::Painter, full: egui::Rect, _palette: &Palette) {
    let alpha = if _palette.dark { 0.25 } else { 0.4 };
    crate::ui::widgets::radial_glow(
        painter,
        egui::Pos2::new(80.0, 60.0),
        160.0,
        PRIMARY,
        alpha,
    );
    crate::ui::widgets::radial_glow(
        painter,
        egui::Pos2::new(full.right() - 60.0, full.bottom() - 40.0),
        140.0,
        palette::VIOLET,
        alpha * 0.75,
    );
}

/// 自绘按钮：hover 时背景变浅 + 边框颜色加深（与主窗口次按钮一致的交互反馈）。
fn cfg_button(ui: &mut Ui, text: &str, enabled: bool, w: f32, palette: &Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = resp.hovered() && enabled;
    let painter = ui.painter();
    let bg = if hovered { palette.border() } else { Color32::TRANSPARENT };
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    let border_color = if hovered { palette.text_primary() } else { palette.border() };
    painter.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, border_color), StrokeKind::Inside);
    let fg = if enabled {
        palette.text_secondary()
    } else {
        let c = palette.text_secondary().to_srgba_unmultiplied();
        Color32::from_rgba_unmultiplied(c[0] / 2, c[1] / 2, c[2] / 2, c[3] / 2)
    };
    painter.text(rect.center(), Align2::CENTER_CENTER, text.to_owned(), egui::FontId::proportional(13.0), fg);
    resp
}

fn ftp_type_name(t: u8) -> &'static str {
    match t {
        1 => "FTPS 显式（暂不支持）",
        2 => "FTPS 隐式（暂不支持）",
        _ => "普通 FTP",
    }
}

fn validate(edit: &ConfigEdit) -> Result<Config, String> {
    if edit.host.trim().is_empty() {
        return Err("FTP 服务器地址不能为空".into());
    }
    let port: u16 = edit
        .port
        .trim()
        .parse()
        .map_err(|_| "端口必须是 1~65535 的数字".to_string())?;
    if port == 0 {
        return Err("端口必须是 1~65535 的数字".into());
    }
    if edit.path.trim().is_empty() {
        return Err("更新文件目录不能为空（如 /update）".into());
    }
    // exe 允许空；非空的相对路径不校验存在性（部署目录与配置机不同）
            Ok(edit.to_config())
}

fn section(ui: &mut Ui, text: &str, palette: &Palette) {
    ui.label(egui::RichText::new(text).size(12.0).color(palette.text_secondary()));
}

fn sep(ui: &mut Ui, palette: &Palette) {
    let w = ui.available_width();
    let (_, rect) = ui.allocate_space(Vec2::new(w, 1.0));
    ui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0, palette.border()),
    );
}

fn label_col(ui: &mut Ui, text: &str, w: f32, palette: &Palette) {
    ui.add_sized(
        Vec2::new(w, 18.0),
        egui::Label::new(
            egui::RichText::new(text.to_owned()).size(12.5).color(palette.text_secondary()),
        )
        .selectable(false),
    );
}

fn row1(ui: &mut Ui, label: &str, buf: &mut String, w: f32, palette: &Palette) {
    ui.horizontal(|ui| {
        label_col(ui, label, 96.0, palette);
        ui.add_sized(Vec2::new(w, 26.0), egui::TextEdit::singleline(buf));
    });
}

fn row2(
    ui: &mut Ui,
    label: &str,
    buf: &mut String,
    w1: f32,
    label2: &str,
    buf2: &mut String,
    w2: f32,
    palette: &Palette,
) {
    ui.horizontal(|ui| {
        label_col(ui, label, 96.0, palette);
        ui.add_sized(Vec2::new(w1, 26.0), egui::TextEdit::singleline(buf));
        label_col(ui, label2, 36.0, palette);
        ui.add_sized(Vec2::new(w2, 26.0), egui::TextEdit::singleline(buf2));
    });
}
