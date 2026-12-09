//! eframe App：事件泵、模式（主窗口 / 配置窗口）、退出流程。

use crate::core::events::{Command, Event};
use crate::core::state::{Stage, UiState};
use crate::core::worker;
use crate::embedded::config::Config;
use crate::ui::{config_view, fonts, main_view, palette::Palette};
use egui::{Context, ThemePreference, ViewportCommand};
use std::time::{Duration, Instant};
pub struct UpgradeApp {
    pub mode: Mode,
    pub cfg: Config,
    pub state: UiState,
    pub cmd_tx: flume::Sender<Command>,
    ev_rx: flume::Receiver<Event>,
    pub cfg_edit: config_view::ConfigEdit,
    /// 供 /config “测试连接”使用的事件发送端
    pub ev_tx_for_test: Option<flume::Sender<Event>>,
    pub theme_pref: ThemeChoice,
    pub dark: bool,
    pub acrylic: bool,
    /// auto_start 时 Listed 一到就发 Start
    pub started_worker: bool,
    /// Complete 显示起始时刻（0.8s 后自动 Run）
    pub complete_at: Option<Instant>,
    /// NoUpdate 显示起始时刻（0.5s 后 Run）
    pub no_update_at: Option<Instant>,
    /// 用户是否已主动运行（避免重复 Run）
    pub ran_sent: bool,
    /// 退出流程中（忽略重复关闭）
    exiting: bool,
    /// 下载中关闭窗口：弹确认
    pub confirm_close: bool,
    pub exit_code: i32,
    /// 窗口句柄（切换主窗口尺寸后重新居中用）
    pub hwnd: Option<isize>,
    /// /config 中"预览等待窗口"按钮打开的预览浮层
    pub preview_waiting: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Main,
    Config,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ThemeChoice {
    Light,
    Dark,
    System,
}

impl ThemeChoice {
    pub fn from_str(s: &str) -> Self {
        match s {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
    pub fn preference(self) -> ThemePreference {
        match self {
            Self::Light => ThemePreference::Light,
            Self::Dark => ThemePreference::Dark,
            Self::System => ThemePreference::System,
        }
    }
}

impl UpgradeApp {
    pub fn new(cfg: Config, mode: Mode) -> Self {
        let (_ev_tx, ev_rx) = flume::unbounded::<Event>();
        let (cmd_tx, _cmd_rx) = flume::unbounded::<Command>();
        let theme_pref = ThemeChoice::from_str(&cfg.ui.theme);
        Self {
            mode,
            cfg,
            state: UiState::detecting(),
            cmd_tx,
            ev_rx,
            cfg_edit: config_view::ConfigEdit::default(),
            ev_tx_for_test: None,
            theme_pref,
            dark: false,
            acrylic: true,
            started_worker: false,
            complete_at: None,
            no_update_at: None,
            ran_sent: false,
            exiting: false,
            confirm_close: false,
            exit_code: 0,
            hwnd: None,
            preview_waiting: false,
        }
    }

    /// 在 CreationContext 里初始化：装字体、主题；主窗口模式下启动 worker。
    pub fn init(&mut self, ctx: &Context, force: bool) {
        fonts::install(ctx);
        ctx.set_theme(self.theme_pref.preference());
        if !self.started_worker && self.mode == Mode::Main {
            self.started_worker = true;
            let (ev_tx, ev_rx) = flume::unbounded::<Event>();
            let (cmd_tx, cmd_rx) = flume::unbounded::<Command>();
            self.ev_rx = ev_rx;
            self.cmd_tx = cmd_tx;
            self.ev_tx_for_test = Some(ev_tx.clone());
            worker::spawn(self.cfg.clone(), force, ev_tx, cmd_rx, ctx.clone());
        }
    }

    /// 失败后重试：重启 worker 线程（新通道）并复位状态。
    pub fn restart_worker(&mut self, ctx: &Context, force: bool) {
        let (ev_tx, ev_rx) = flume::unbounded::<Event>();
        let (cmd_tx, cmd_rx) = flume::unbounded::<Command>();
        self.ev_rx = ev_rx;
        self.cmd_tx = cmd_tx;
        self.ev_tx_for_test = Some(ev_tx.clone());
        self.state = UiState::detecting();
        self.ran_sent = false;
        self.complete_at = None;
        self.no_update_at = None;
        worker::spawn(self.cfg.clone(), force, ev_tx, cmd_rx, ctx.clone());
    }

    pub fn palette(&self) -> Palette {
        Palette::new(self.dark)
    }

    fn pump_events(&mut self, ctx: &Context) {
        while let Ok(ev) = self.ev_rx.try_recv() {
            match ev {
                Event::NoConfig => {
                    self.mode = Mode::Config;
                    self.cfg_edit = config_view::ConfigEdit::from_cfg(&self.cfg);
                }
                Event::DetectStep { step } => {
                    self.state.waiting_step = step;
                }
                Event::Listed { total, plan, skipped } => {
                    self.state.total_size = plan.iter().map(|f| f.size).sum();
                    self.state.download_total = self.state.total_size;
                    self.state.skipped = skipped;
                    tracing::info!("检测完成：服务器 {} 个文件，需更新 {} 个，跳过 {} 个", total, plan.len(), skipped);
                    if plan.is_empty() {
                        if !self.cfg.run.exe.trim().is_empty() {
                            // 无更新且配置了目标 exe：保持等待窗口（不出现主窗口），
                            // 直接运行目标 exe——worker 启动后发 Ran，程序退出、等待窗口关闭。
                            tracing::info!("无更新，直接运行目标程序：{}", self.cfg.run.exe);
                            self.ran_sent = true;
                            let _ = self.cmd_tx.send(Command::Run);
                            // stage 保持 Detecting → 等待窗口继续显示（全步骤 ✓），退出后关闭
                        } else {
                            // 未配置 exe：切回主窗口显示“所有文件均为最新”
                            self.state.stage = Stage::NoUpdate;
                            self.no_update_at = Some(Instant::now());
                            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::Vec2::new(640.0, 400.0)));
                            if let Some(hwnd) = self.hwnd {
                                let pos = crate::platform::backdrop::center_pos(640.0, 400.0);
                                crate::platform::backdrop::set_window_pos(hwnd, pos.x as i32, pos.y as i32);
                            }
                        }
                    } else {
                        // 有更新：切换到主窗口（640×400）并重新居中
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::Vec2::new(640.0, 400.0)));
                        if let Some(hwnd) = self.hwnd {
                            let pos = crate::platform::backdrop::center_pos(640.0, 400.0);
                            crate::platform::backdrop::set_window_pos(hwnd, pos.x as i32, pos.y as i32);
                        }
                        self.state.files = plan;
                        // 初始化每文件进度为等待
                        self.state.file_progresses = self.state.files.iter().map(|f| crate::core::state::FileProgress {
                            name: f.rel.clone(),
                            size: f.size,
                            done: 0,
                            status: 0,
                        }).collect();
                        self.state.stage = Stage::Ready;
                        // auto_start → 立即开始
                        if self.cfg.run.auto_start {
                            let _ = self.cmd_tx.send(Command::Start);
                        }
                    }
                }
                Event::NeedCloseApp { name } => {
                    self.state.stage = Stage::ClosingApp(name);
                }
                Event::FileStarted { index, count, name, size } => {
                    self.state.stage = Stage::Downloading;
                    tracing::info!("开始下载 {}/{}：{}（{}）", index + 1, count, name, crate::ui::palette::human_size(size));
                    self.state.current_file = Some(name.clone());
                    if index < self.state.file_progresses.len() {
                        self.state.file_progresses[index].status = 1; // 下载中
                    }
                }
                Event::Progress { done_total, total, file_done, file_size } => {
                    self.state.stage = Stage::Downloading;
                    self.state.done_total = done_total;
                    self.state.download_total = total;
                    self.state.percent = if total > 0 {
                        done_total as f32 / total as f32
                    } else {
                        0.0
                    };
                    // 更新当前文件的已下载字节数
                    if let Some(ref fp) = self.state.current_file {
                        if let Some(entry) = self.state.file_progresses.iter_mut().find(|f| f.name == *fp) {
                            entry.done = file_done;
                        }
                    }
                }
                Event::Speed { bps, eta } => {
                    self.state.speed_bps = bps;
                    self.state.eta_secs = eta;
                }
                Event::FileDone { index, name, bytes } => {
                    tracing::info!("第 {} 个文件完成：{}（{}）", index + 1, name, crate::ui::palette::human_size(bytes));
                    if index < self.state.file_progresses.len() {
                        self.state.file_progresses[index].status = 2; // 完成
                        self.state.file_progresses[index].done = bytes;
                    }
                }
                Event::Complete { downloaded } => {
                    self.state.stage = Stage::Complete;
                    self.state.percent = 1.0;
                    self.state.current_file = None;
                    // 全部标记完成
                    for fp in &mut self.state.file_progresses {
                        fp.status = 2;
                    }
                    tracing::info!("更新完成，共下载 {downloaded} 个文件");
                    self.complete_at = Some(Instant::now());
                }
                Event::Failed { user_msg, detail } => {
                    self.state.stage = Stage::Failed(user_msg);
                    self.state.fail_detail = detail;
                    self.exit_code = 5;
                }
                Event::TestConnection { ok, message } => {
                    self.cfg_edit.test_result = Some((ok, message));
                }
                Event::ConfigWritten => {
                    self.cfg_edit.saved_at = Some(Instant::now());
                }
                Event::Ran => {
                    // 目标 exe 已启动 → 退出
                    self.exit_code = 0;
                    self.exit(ctx);
                }
            }
        }
        // 定时触发的动作
        if let (Some(t), false) = (self.complete_at, self.ran_sent) {
            if self.cfg.run.auto_run && t.elapsed() >= Duration::from_millis(800) {
                self.ran_sent = true;
                let _ = self.cmd_tx.send(Command::Run);
            }
        }
        if let (Some(t), false) = (self.no_update_at, self.ran_sent) {
            if self.cfg.run.run_when_nothing && t.elapsed() >= Duration::from_millis(500) {
                self.ran_sent = true;
                let _ = self.cmd_tx.send(Command::Run);
            }
        }
        // egui 无输入事件不会重绘 → 定时动作（下载完成 800ms 后运行 exe 等）会卡住，
        // 存在待触发的定时器时主动请求下一帧重绘，直到动作触发完毕
        if !self.exiting {
            let pending_run = (self.complete_at.is_some() && !self.ran_sent && self.cfg.run.auto_run)
                || (self.no_update_at.is_some() && !self.ran_sent && self.cfg.run.run_when_nothing);
            if pending_run {
                ctx.request_repaint();
            }
        }
    }

    pub fn exit(&mut self, ctx: &Context) {
        if !self.exiting {
            self.exiting = true;
            crate::set_exit_code(self.exit_code);
            let _ = self.cmd_tx.send(Command::Exit);
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    /// 用户点 ✕ / 关闭按钮（下载中需确认）。
    pub fn request_close(&mut self, ctx: &Context) {
        if self.state.stage == Stage::Downloading && !self.confirm_close {
            self.confirm_close = true; // UI 弹确认
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        } else {
            if self.state.stage == Stage::Downloading {
                let _ = self.cmd_tx.send(Command::Cancel);
            }
            self.exit(ctx);
        }
    }

    pub fn confirm_close_cancel_download(&mut self, ctx: &Context) {
        let _ = self.cmd_tx.send(Command::Cancel);
        self.confirm_close = false;
        self.exit_code = 8;
        self.exit(ctx);
    }

    pub fn keep_downloading(&mut self) {
        self.confirm_close = false;
    }
}

impl eframe::App for UpgradeApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.acrylic {
            [0.0; 4]
        } else {
            let bg = self.palette().bg();
            let r = egui::Rgba::from(bg);
            [r[0], r[1], r[2], r[3]]
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.dark = ctx.theme() == egui::Theme::Dark;
        self.pump_events(&ctx);

        if self.mode == Mode::Config {
            config_view::render(self, ui);
        } else {
            main_view::render(self, ui);
        }
    }
}
