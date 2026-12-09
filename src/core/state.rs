//! UI 状态快照（worker 事件驱动更新，渲染层只读）。

use crate::net::lister::RemoteFile;

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Detecting,
    /// Ready（auto_start=false 时停留）：待更新
    Ready,
    /// 无更新
    NoUpdate,
    /// 下载中
    Downloading,
    /// 完成
    Complete,
    /// 等待用户关闭占用程序（G1）
    ClosingApp(String),
    /// 失败（user_msg）
    Failed(String),
}

impl Stage {
    pub fn status_text(&self, count: usize) -> String {
        match self {
            Stage::Detecting => "正在检查更新文件...".into(),
            Stage::Ready => format!("发现 {count} 个文件需要更新"),
            Stage::NoUpdate => "所有文件均为最新".into(),
            Stage::Downloading => "正在下载更新文件...".into(),
            Stage::Complete => "更新完成".into(),
            Stage::ClosingApp(name) => format!("请关闭 {name} 后继续…"),
            Stage::Failed(msg) => format!("更新失败：{msg}"),
        }
    }
}

/// 单文件下载进度。
#[derive(Clone, Debug)]
pub struct FileProgress {
    pub name: String,
    pub size: u64,
    pub done: u64,
    /// 0=等待, 1=下载中, 2=完成
    pub status: u8,
}

#[derive(Clone, Debug)]
pub struct UiState {
    pub stage: Stage,
    /// 计划文件列表（空 = 无更新）
    pub files: Vec<RemoteFile>,
    pub total_size: u64,
    pub skipped: u32,
    /// 加权总进度（0~1）
    pub percent: f32,
    pub done_total: u64,
    pub download_total: u64,
    pub current_file: Option<String>,
    pub speed_bps: f64,
    pub eta_secs: Option<f64>,
    /// 失败详情（日志用）
    pub fail_detail: String,
    /// 每文件下载进度（按 index 索引）
    pub file_progresses: Vec<FileProgress>,
    /// 等待窗口当前步骤（连接服务器/检查更新/文件对比）
    pub waiting_step: String,
}

impl UiState {
    pub fn detecting() -> Self {
        Self {
            stage: Stage::Detecting,
            files: vec![],
            total_size: 0,
            skipped: 0,
            percent: 0.0,
            done_total: 0,
            download_total: 0,
            current_file: None,
            speed_bps: 0.0,
            eta_secs: None,
            fail_detail: String::new(),
            file_progresses: vec![],
            waiting_step: String::new(),
        }
    }
}
