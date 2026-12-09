//! 运行目标 exe 与占用进程处理。
//!
//! - `find_running`：枚举进程，比对 exe 路径
//! - `close`：枚举该进程顶层窗口 → PostMessage(WM_CLOSE) → 轮询等待
//! - `run`：spawn 目标 exe（工作目录 = 目标 exe 所在目录）

use crate::core::error::CoreError;
use crate::embedded::config::RunCfg;
use crate::platform::process;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// 解析 run.exe：相对路径相对 base_dir；绝对路径原样使用。
pub fn resolve(exe: &str, base_dir: &Path) -> PathBuf {
    let p = Path::new(exe);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base_dir.join(p)
    }
}

/// 目标 exe 是否正在运行；返回其 PID（Toolhelp + 全路径验证，Win7 兼容）。
pub fn find_running(exe_path: &Path) -> Option<u32> {
    crate::platform::process::find_running(exe_path)
}

/// 关闭占用进程：先礼后兵（仅 WM_CLOSE，不强杀）。
/// 返回 Err 时附带用户提示。
pub fn close_running(exe_path: &Path, timeout: Duration) -> Result<(), CoreError> {
    let Some(pid) = find_running(exe_path) else {
        return Ok(()); // 已退出
    };
    process::close_process_windows(pid);
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if find_running(exe_path).is_none() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(CoreError::Process(format!(
        "无法自动关闭 {}，请手动关闭后重试",
        exe_path.file_name().unwrap_or_default().to_string_lossy()
    )))
}

/// 按类似 Windows 规则拆分参数（处理成对引号内的空格）。
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_content = false;
    for ch in s.trim().chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_content = true; // 空引号参数（如 ""）也视为一个参数
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_content || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has_content = false;
                }
            }
            c => {
                cur.push(c);
                has_content = true;
            }
        }
    }
    if has_content || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 运行目标 exe；spawn 后立即返回，不等待。
pub fn run(cfg_run: &RunCfg, base_dir: &Path) -> Result<(), CoreError> {
    if cfg_run.exe.trim().is_empty() {
        return Ok(());
    }
    let exe = resolve(&cfg_run.exe, base_dir);
    if !exe.exists() {
        return Err(CoreError::Process(format!(
            "目标程序不存在：{}",
            exe.display()
        )));
    }
    let args = split_args(&cfg_run.args);
    let workdir = exe.parent().unwrap_or(base_dir).to_path_buf();
    // CREATE_NO_WINDOW：目标若是控制台程序也不闪黑框（GUI 程序无影响）
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new(&exe)
        .args(args)
        .current_dir(&workdir)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| CoreError::Process(format!("启动 {} 失败：{e}", exe.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_args_basic() {
        assert_eq!(split_args("-a 1 -b 2"), ["-a", "1", "-b", "2"]);
        assert_eq!(split_args(""), Vec::<String>::new());
        assert_eq!(split_args("   "), Vec::<String>::new());
    }

    #[test]
    fn split_args_quotes() {
        assert_eq!(split_args(r#"-path "C:\Program Files\App" -v"#), [
            "-path",
            r"C:\Program Files\App",
            "-v"
        ]);
        // 空引号 = 一个空参数
        assert_eq!(split_args("a \"\" b"), ["a", "", "b"]);
        // 引号内的空格保留
        assert_eq!(split_args(r#""x y""#), ["x y"]);
    }

    #[test]
    fn resolve_relative_and_absolute() {
        let base = Path::new(r"D:\apps");
        assert_eq!(resolve(r"app\main.exe", base), PathBuf::from(r"D:\apps\app\main.exe"));
        assert_eq!(resolve(r"D:\x\y.exe", base), PathBuf::from(r"D:\x\y.exe"));
    }
}
