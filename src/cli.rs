//! 命令行参数：/config、/force、/cleanup-old。
//! argv 预处理：把 `/xxx` 转成 `--xxx` 交给 clap。

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "upgrade", version, about = "FTP 自动升级程序")]
pub struct Cli {
    /// 打开配置窗口（写入 exe）
    #[arg(long = "config")]
    pub config: bool,

    /// 忽略比较，全部重新下载
    #[arg(long = "force")]
    pub force: bool,

    /// 把指定 .ico 嵌入当前 exe 的图标资源（/embed-icon <ico路径>）
    #[arg(long = "embed-icon")]
    pub embed_icon: Option<String>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// 内部命令：删除被替换的旧 exe
    #[command(hide = true)]
    CleanupOld {
        path: PathBuf,
    },
}

/// 把 `/xxx` 形式参数转为 `--xxx`（Windows 风格支持）。
pub fn normalize_args() -> Vec<String> {
    let mut out = Vec::new();
    for a in std::env::args_os() {
        let s = a.to_string_lossy();
        if s.starts_with('/') && s.len() > 1 && !s.contains(':') {
            out.push(format!("--{}", &s[1..]));
        } else {
            out.push(s.to_string());
        }
    }
    out
}
