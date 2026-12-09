//! FTP 自动升级程序（32 位 x86）。
//!
//! 流程：双击 → 连 FTP 列 /update → 与本地比较 → 下载缺失/更新文件
//! → 写 download.log → 运行配置的目标 exe。
//! `/config` 打开配置窗口（写入 exe 尾部数据块）。
#![windows_subsystem = "windows"]

mod app;
mod cli;
mod core;
mod embedded;
mod net;
mod platform;
mod sync;
mod ui;

use crate::app::{Mode, UpgradeApp};
use crate::embedded::config::read_from_current_exe;
use crate::platform::backdrop::{center_pos, enable_backdrop, hwnd_from_handle};
use clap::Parser;
use raw_window_handle::HasWindowHandle;
use std::os::windows::process::CommandExt;

/// 全局退出码（app 线程设置，main 读取）。
static EXIT_CODE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

fn main() {
    // panic 信息落盘（GUI 子系统下 stderr 不可见）
    std::panic::set_hook(Box::new(|info| {
        use std::io::Write as _;
        let path = format!("{}\\panic.log", platform::paths::log_dir().display());
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(&path) {
            let _ = writeln!(f, "[panic] {}", info);
        }
    }));
    let cli = cli::Cli::parse_from(cli::normalize_args());

    // /cleanup-old <path>：内部清理进程
    if let Some(cli::Commands::CleanupOld { path }) = cli.command {
        let parent = std::env::var("UPGRADE_PARENT_PID").ok().and_then(|s| s.parse().ok());
        embedded::config::cleanup_old(&path, parent.unwrap_or_else(|| {
            // 无 PID 时轮询目标文件消失即可
            0
        }));
        return;
    }

    // /embed-icon <ico>：把 .ico 嵌入当前 exe（复刻保存流程：
    // 写 .exe.new → 嵌入 → rename 换位 → 清理旧文件）
    if let Some(ico) = &cli.embed_icon {
        use std::io::Write as _;
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => { eprintln!("无法获取自身路径：{e}"); std::process::exit(1); }
        };
        let new = exe.with_extension("exe.new");
        let old = exe.with_extension("exe.old");
        let log_path = format!("{}\\embed.log", platform::paths::log_dir().display());
        // 1) 复制自身到 .exe.new（未运行，可安全更新资源）
        if let Err(e) = std::fs::copy(&exe, &new) {
            let _ = writeln!(std::fs::File::create(&log_path).unwrap(), "[FAIL] 复制失败：{e}");
            std::process::exit(1);
        }
        // 2) 嵌入图标
        let result = crate::platform::icon::embed_icon_into_exe(&new.to_string_lossy(), ico);
        let msg = match &result {
            Ok(()) => format!("OK 图标已嵌入 {}（源 ico：{ico}）", new.display()),
            Err(e) => format!("FAIL 图标嵌入失败：{e}"),
        };
        let _ = writeln!(std::fs::File::create(&log_path).unwrap(), "[{}] {msg}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
        if result.is_err() {
            let _ = std::fs::remove_file(&new);
            std::process::exit(1);
        }
        // 3) rename 换位
        let _ = std::fs::remove_file(&old);
        if let Err(e) = std::fs::rename(&exe, &old) {
            let _ = std::fs::remove_file(&new);
            std::process::exit(1);
        }
        if let Err(e) = std::fs::rename(&new, &exe) {
            let _ = std::fs::rename(&old, &exe);
            std::process::exit(1);
        }
        // 4) 分离进程清理旧文件
        const DETACHED: u32 = 0x0000_0008;
        const NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new(&exe)
            .arg("/cleanup-old")
            .arg(&old)
            .env("UPGRADE_PARENT_PID", std::process::id().to_string())
            .creation_flags(DETACHED | NO_WINDOW)
            .spawn();
        std::process::exit(0);
    }

    // tracing 文件日志
    init_tracing();

    // 读内嵌配置；无配置块 → 自动打开 /config 窗口（方案 1.1 NoConfig）
    let cfg_opt = match read_from_current_exe() {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("读取内嵌配置失败：{e}，使用内置默认值");
            None
        }
    };
    let no_config = cfg_opt.is_none();
    let mut cfg = cfg_opt.unwrap_or_default();
    if no_config {
        tracing::warn!("exe 内无配置块，将打开配置窗口");
    }
    // Windows 7：强制深色主题（用户要求；同时 Win7 上浅色毛玻璃路径不可用）
    if crate::platform::os::is_windows7() {
        cfg.ui.theme = "dark".into();
        tracing::info!("检测到 Windows 7，主题强制为深色");
    }

    let force = cli.force;
    let mode = if cli.config || no_config { Mode::Config } else { Mode::Main };
    let title = cfg.ui.title.clone();
    let is_config = mode == Mode::Config;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&title)
            // 主模式先以 400×124 等待窗口启动，检测完成后切换 640×400
            .with_inner_size(if is_config { [680.0, 620.0] } else { [400.0, 124.0] })
            .with_min_inner_size(if is_config { [680.0, 620.0] } else { [400.0, 124.0] })
            .with_resizable(false)
            .with_decorations(false)
            .with_active(true),
        ..Default::default()
    };

    let force2 = force;
    eframe::run_native(
        "upgrade",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            // 毛玻璃：从 CreationContext 拿 HWND
            let hwnd = cc
                .window_handle()
                .ok()
                .and_then(|h| hwnd_from_handle(&h.as_raw()));
            // 注：acrylic 毛玻璃已禁用——透明窗口依赖 DWM 合成，在部分会话/系统上
            // 渲染不可靠；纯色卡片背景在所有 Windows 版本表现一致（Win7 毛玻璃本就不可用）。
            tracing::info!("acrylic disabled (solid background)");

            // 窗口居中：SetWindowPos（比 with_position 可靠）
            if let Some(hwnd) = hwnd {
                let (cw, ch) = if is_config { (680.0, 620.0) } else { (400.0, 124.0) };
                let pos = center_pos(cw, ch);
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                        hwnd as *mut std::ffi::c_void,
                        std::ptr::null_mut(),
                        pos.x as i32,
                        pos.y as i32,
                        0,
                        0,
                        windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                            | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
                    );
                }
            }

            // 窗口图标（/config 中配置的 .ico）
            if let Some(hwnd) = hwnd {
                crate::platform::icon::apply_window_icon(hwnd, &cfg.ui.icon_path);
            }
            let mut app = UpgradeApp::new(cfg.clone(), mode);
            app.hwnd = hwnd; // 供切换主窗口尺寸后重新居中
            if is_config {
                app.cfg_edit = ui::config_view::ConfigEdit::from_cfg(&cfg);
            }
            app.acrylic = false;
            app.init(ctx, force2);
            Ok(Box::new(app))
        }),
    )
    .expect("eframe run");

    std::process::exit(EXIT_CODE.load(std::sync::atomic::Ordering::SeqCst));
}

fn init_tracing() {
    use std::fs::OpenOptions;
    use std::io::Write;
    use tracing_subscriber::fmt::writer::MakeWriter;
    use tracing_subscriber::fmt::time::FormatTime;
    use tracing_subscriber::fmt::format::Writer;

    // 自定义计时器：走 Win7 兼容时间源（避免 tracing 默认 SystemTime →
    // GetSystemTimePreciseAsFileTime 的 Win8+ 导入）
    struct LogTime;
    impl FormatTime for LogTime {
        fn format_time(&self, w: &mut Writer<'_>) -> std::fmt::Result {
            write!(w, "{}", crate::platform::os::now_utc().format("%Y-%m-%d %H:%M:%S%.3f"))
        }
    }

    // 同步文件写入器（无后台线程，避免 std 线程 parking 的 Win8+ 导入）
    struct FileWriter {
        path: String,
    }
    impl Write for FileWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let mut f = OpenOptions::new().create(true).append(true).open(&self.path)?;
            let n = f.write(buf)?;
            let _ = f.flush();
            Ok(n)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    struct FileMakeWriter;
    impl MakeWriter<'_> for FileMakeWriter {
        type Writer = FileWriter;
        fn make_writer(&self) -> FileWriter {
            let name = crate::platform::os::now_utc().format("%Y-%m-%d").to_string();
            FileWriter { path: format!("{}\\upgrade.log.{name}", platform::paths::log_dir().display()) }
        }
    }

    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(FileMakeWriter)
        .with_timer(LogTime)
        .with_ansi(false)
        .init();
}

/// 由 app 设置退出码。
pub fn set_exit_code(code: i32) {
    EXIT_CODE.store(code, std::sync::atomic::Ordering::SeqCst);
}
