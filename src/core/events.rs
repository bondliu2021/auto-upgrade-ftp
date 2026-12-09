//! UI 线程与 worker 线程之间的命令与事件。

use crate::net::lister::RemoteFile;

/// UI → worker
#[derive(Debug)]
pub enum Command {
    /// 开始下载（Ready 状态下用户点击或 auto_start）
    Start,
    /// 取消（下载中）
    Cancel,
    /// 失败后重试（预留：当前 UI 走 worker 重启而非命令）
    #[allow(dead_code)]
    Retry,
    /// 确认关闭占用程序（ClosingApp 状态）
    ConfirmCloseApp,
    /// 运行配置的目标 exe
    Run,
    /// 退出
    Exit,
}

/// worker → UI
#[derive(Debug)]
pub enum Event {
    /// 无内嵌配置（预留：主线程已在启动时判断，不走事件通道）
    #[allow(dead_code)]
    NoConfig,
    /// 检测步骤进度（等待窗口显示：连接服务器/检查更新/文件对比）
    DetectStep { step: String },
    /// 列举完成：总数、计划、跳过数（plan 为空即无更新）
    Listed {
        total: usize,
        plan: Vec<RemoteFile>,
        skipped: u32,
    },
    /// 目标 exe 正在运行，需要用户确认关闭
    NeedCloseApp { name: String },
    FileStarted { index: usize, count: usize, name: String, size: u64 },
    FileDone { index: usize, name: String, bytes: u64 },
    Progress {
        done_total: u64,
        total: u64,
        /// 文件级进度（预留：UI 只用总进度）
        #[allow(dead_code)]
        file_done: u64,
        #[allow(dead_code)]
        file_size: u64,
    },
    Speed { bps: f64, eta: Option<f64> },
    Complete { downloaded: usize },
    Failed { user_msg: String, detail: String },
    /// /config 的“测试连接”结果
    TestConnection { ok: bool, message: String },
    /// 配置已写入 exe（预留：当前 /config 保存直接在 UI 更新状态）
    #[allow(dead_code)]
    ConfigWritten,
    /// 目标 exe 已启动，程序应退出
    Ran,
}
