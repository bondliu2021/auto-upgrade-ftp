//! 路径工具：exe 位置、日志目录。

use std::path::PathBuf;

/// 当前 exe 所在目录；失败时回退当前工作目录。
pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 运行日志目录：`%LOCALAPPDATA%\upgrade\logs`。
pub fn log_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join("upgrade").join("logs");
    let _ = std::fs::create_dir_all(&dir);
    dir
}
