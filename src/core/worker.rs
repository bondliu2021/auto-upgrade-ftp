//! worker 线程（Win7 兼容：CreateThread 而非 std::thread——
//! 现代 Rust std 的线程 parking 静态导入 WaitOnAddress，Win8+ 才有）。

use crate::core::error::CoreError;
use crate::core::events::{Command, Event};
use crate::embedded::config::{Config, FtpCfg};
use crate::net::downloader::{download_one, DownEvent};
use crate::net::ftp_client::Ftp;
use crate::net::lister::{list_recursive, RemoteFile};
use crate::platform::paths::exe_dir;
use crate::platform::threads;
use crate::sync::download_log::DownloadLog;
use crate::sync::{planner, runner};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct WorkerCtx {
    cfg: Config,
    force: bool,
    ev_tx: flume::Sender<Event>,
    cmd_rx: flume::Receiver<Command>,
    ctx: egui::Context,
    cancel: Arc<AtomicBool>,
}

unsafe extern "system" fn worker_trampoline(param: usize) -> u32 {
    let w = Box::from_raw(param as *mut WorkerCtx);
    run_worker(*w);
    0
}

/// 启动 worker 线程（Win32 线程）。返回后主流程在后台推进，事件经 `ev_tx` 发给 UI。
pub fn spawn(
    cfg: Config,
    force: bool,
    ev_tx: flume::Sender<Event>,
    cmd_rx: flume::Receiver<Command>,
    ctx: egui::Context,
) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    let w = Box::new(WorkerCtx {
        cfg,
        force,
        ev_tx,
        cmd_rx,
        ctx,
        cancel: cancel.clone(),
    });
    let raw = Box::into_raw(w);
    unsafe {
        threads::spawn_thread("sync-worker", worker_trampoline, raw as usize);
    }
    cancel
}

fn notify(ctx: &egui::Context) {
    ctx.request_repaint();
}

fn run_worker(w: WorkerCtx) {
    let WorkerCtx { cfg, force, ev_tx, cmd_rx, ctx, cancel } = w;
    let local_dir = exe_dir();
    let log = DownloadLog::for_exe_dir(&local_dir);

    // 连接（重试 2 次，间隔 3s）
    let mut ftp = match connect_retry(&cfg.ftp, &ev_tx, &ctx) {
        Some(f) => {
            let _ = ev_tx.send(Event::DetectStep {
                step: "连接服务器完成".into(),
            });
            f
        }
        None => return,
    };

    // 列目录 → 比较计划
    let files = match list_recursive(&mut ftp, &cfg.ftp.path) {
        Ok(v) => v,
        Err(e) => {
            send_failed(&ev_tx, &ctx, &e);
            ftp.quit();
            return;
        }
    };
    tracing::info!("列举完成：{} 个文件", files.len());
    let _ = ev_tx.send(Event::DetectStep {
        step: "检查更新完成".into(),
    });

    let total = files.len();
    let result = planner::build(files, &local_dir, &log, force);
    let plan = result.plan;
    let skipped = result.skipped;
    if result.skipped_no_mtime > 0 {
        tracing::warn!("{} 个文件因服务器不支持 MDTM 而跳过（存在即跳过）", result.skipped_no_mtime);
    }
    let _ = ev_tx.send(Event::DetectStep {
        step: "文件对比完成".into(),
    });

    if plan.is_empty() {
        ftp.quit();
        let _ = ev_tx.send(Event::Listed { total, plan: vec![], skipped });
        notify(&ctx);
        // 等待 UI 的 Run / Exit（run_when_nothing 时 UI 会发 Run）
        loop {
            match cmd_rx.recv_timeout(Duration::from_secs(3600)) {
                Ok(Command::Run) => break,
                Ok(Command::Exit) => return,
                Ok(_) => {}
                Err(_) => return,
            }
        }
        run_target(&cfg, &local_dir, &ev_tx, &ctx);
        return;
    }

    let _ = ev_tx.send(Event::Listed { total, plan: plan.clone(), skipped });
    notify(&ctx);

    // 等待 Start（auto_start 时 UI 立即下发）
    loop {
        match cmd_rx.recv() {
            Ok(Command::Start) | Ok(Command::Retry) => break,
            Ok(Command::Exit) => return,
            Ok(_) => {}
            Err(_) => return,
        }
    }

    match download_flow(&cfg, &mut ftp, &plan, &local_dir, &log, &cancel, &ev_tx, &ctx, &cmd_rx) {
        Ok(downloaded) => {
            ftp.quit();
            let _ = ev_tx.send(Event::Complete { downloaded });
            notify(&ctx);
            loop {
                match cmd_rx.recv_timeout(Duration::from_secs(3600)) {
                    Ok(Command::Run) => break,
                    Ok(Command::Exit) => return,
                    Ok(_) => {}
                    Err(_) => return,
                }
            }
            run_target(&cfg, &local_dir, &ev_tx, &ctx);
        }
        Err(e) => {
            ftp.quit();
            send_failed(&ev_tx, &ctx, &e);
        }
    }
    let _ = Instant::now;
}

/// 连接 + 登录 + BINARY（重试 2 次，间隔 3s）。
fn connect_retry(c: &FtpCfg, ev_tx: &flume::Sender<Event>, ctx: &egui::Context) -> Option<Ftp> {
    let mut last_err: Option<CoreError> = None;
    for attempt in 0..3u32 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(3));
        }
        match Ftp::connect(c) {
            Ok(f) => return Some(f),
            Err(e) => {
                tracing::warn!("FTP 连接第 {} 次失败：{e}", attempt + 1);
                last_err = Some(e);
            }
        }
    }
    let e = last_err.expect("at least one attempt");
    send_failed(ev_tx, ctx, &e);
    None
}

fn send_failed(ev_tx: &flume::Sender<Event>, ctx: &egui::Context, e: &CoreError) {
    let _ = ev_tx.send(Event::Failed {
        user_msg: e.user_msg(),
        detail: e.to_string(),
    });
    notify(ctx);
}

fn run_target(cfg: &Config, local_dir: &std::path::Path, ev_tx: &flume::Sender<Event>, ctx: &egui::Context) {
    if let Err(e) = runner::run(&cfg.run, local_dir) {
        tracing::error!("运行目标 exe 失败：{e}");
    }
    let _ = ev_tx.send(Event::Ran);
    notify(ctx);
}

/// 速度差分器（每 1s 一次）。
struct SpeedGate {
    last_t: Instant,
    last_bytes: u64,
}

impl SpeedGate {
    fn new() -> Self {
        Self { last_t: Instant::now(), last_bytes: 0 }
    }
    /// 返回 Some(bps) 时恰好过了 1 秒窗口。
    fn tick(&mut self, done_total: u64) -> Option<f64> {
        let now = Instant::now();
        let dt = now.duration_since(self.last_t).as_secs_f64();
        if dt >= 1.0 {
            let bps = (done_total.saturating_sub(self.last_bytes)) as f64 / dt;
            self.last_t = now;
            self.last_bytes = done_total;
            Some(bps)
        } else {
            None
        }
    }
}

/// 下载：先处理 run.exe 占用，再逐文件下载（单文件最多 3 次，每次重连）。
#[allow(clippy::too_many_arguments)]
fn download_flow(
    cfg: &Config,
    ftp: &mut Ftp,
    plan: &[RemoteFile],
    local_dir: &std::path::Path,
    log: &DownloadLog,
    cancel: &Arc<AtomicBool>,
    ev_tx: &flume::Sender<Event>,
    ctx: &egui::Context,
    cmd_rx: &flume::Receiver<Command>,
) -> Result<usize, CoreError> {
    // 1. run.exe 占用检查
    if !cfg.run.exe.trim().is_empty() {
        let exe_path = runner::resolve(&cfg.run.exe, local_dir);
        if exe_path.exists() && runner::find_running(&exe_path).is_some() {
            let name = exe_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let _ = ev_tx.send(Event::NeedCloseApp { name });
            notify(ctx);
            loop {
                match cmd_rx.recv() {
                    Ok(Command::ConfirmCloseApp) => break,
                    Ok(Command::Exit) => return Err(CoreError::Cancelled),
                    Ok(_) => {}
                    Err(_) => return Err(CoreError::Cancelled),
                }
            }
            runner::close_running(&exe_path, Duration::from_secs(10))?;
        }
    }

    // 2. 逐文件下载
    let total: u64 = plan.iter().map(|f| f.size).sum();
    let mut done_total: u64 = 0;
    let mut downloaded_count = 0usize;
    let mut speed = SpeedGate::new();

    for (i, f) in plan.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        let mut done_before_file = done_total; // 本文件开始前的累计
        let mut attempt = 0u32;
        let bytes = loop {
            attempt += 1;
            let ev_tx2 = ev_tx.clone();
            let ctx2 = ctx.clone();
            let base = done_before_file;
            let result = download_one(ftp, f, local_dir, i, plan.len(), cancel, move |ev| {
                match ev {
                    DownEvent::FileStarted { index, count, name, size } => {
                        let _ = ev_tx2.send(Event::FileStarted { index, count, name, size });
                    }
                    DownEvent::Progress { file_done, file_size } => {
                        let _ = ev_tx2.send(Event::Progress {
                            done_total: base + file_done,
                            total,
                            file_done,
                            file_size,
                        });
                    }
                }
                ctx2.request_repaint();
            });
            match result {
                Ok(bytes) => break bytes,
                Err(CoreError::Cancelled) => return Err(CoreError::Cancelled),
                Err(e) => {
                    if attempt >= 3 {
                        return Err(e);
                    }
                    tracing::warn!("下载 {} 第 {attempt} 次失败：{e}，重连重试", f.rel);
                    std::thread::sleep(Duration::from_secs(2));
                    *ftp = match Ftp::connect(&cfg.ftp) {
                        Ok(f) => f,
                        Err(e2) => {
                            tracing::error!("重连失败：{e2}");
                            return Err(e);
                        }
                    };
                    if let Err(e2) = ftp.cwd(&cfg.ftp.path) {
                        tracing::error!("重连后 CWD 失败：{e2}");
                        return Err(e);
                    }
                    done_before_file = done_total;
                }
            }
        };

        // 写业务日志（Win7 兼容时间源）
        if let Err(e) = log.append(&f.rel, bytes, f.mtime, crate::platform::os::now_utc()) {
            tracing::warn!("写 download.log 失败：{e}");
        }
        done_total += bytes;
        downloaded_count += 1;
        let _ = ev_tx.send(Event::FileDone { index: i, name: f.rel.clone(), bytes });
        let _ = ev_tx.send(Event::Progress {
            done_total,
            total,
            file_done: bytes,
            file_size: bytes,
        });
        if let Some(bps) = speed.tick(done_total) {
            let eta = if bps > 0.0 {
                Some(((total - done_total) as f64 / bps).min(359999.0))
            } else {
                None
            };
            let _ = ev_tx.send(Event::Speed { bps, eta });
        }
        notify(ctx);
    }
    Ok(downloaded_count)
}

/// /config 的“测试连接”：连接 + CWD + 递归列目录，统计文件数。
pub fn test_connection(c: FtpCfg, ev_tx: flume::Sender<Event>, ctx: egui::Context) {
    struct TestConnCtx {
        c: FtpCfg,
        ev_tx: flume::Sender<Event>,
        ctx: egui::Context,
    }
    unsafe extern "system" fn trampoline(param: usize) -> u32 {
        let w = Box::from_raw(param as *mut TestConnCtx);
        let msg = match Ftp::connect(&w.c) {
            Ok(mut ftp) => match ftp.cwd(&w.c.path) {
                Ok(()) => match list_recursive(&mut ftp, &w.c.path) {
                    Ok(files) => {
                        ftp.quit();
                        format!("连接成功，目录下共 {} 个文件", files.len())
                    }
                    Err(e) => format!("列举失败：{}", e.user_msg()),
                },
                Err(e) => format!("进入目录失败：{}", e.user_msg()),
            },
            Err(e) => e.user_msg(),
        };
        let ok = msg.starts_with("连接成功");
        let _ = w.ev_tx.send(Event::TestConnection { ok, message: msg });
        w.ctx.request_repaint();
        0
    }
    let w = Box::new(TestConnCtx { c, ev_tx, ctx });
    let raw = Box::into_raw(w);
    unsafe {
        threads::spawn_thread("test-conn", trampoline, raw as usize);
    }
}
