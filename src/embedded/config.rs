//! 内嵌配置：存储在 exe 尾部数据块（magic + len + JSON + crc32）。
//!
//! 写入方式：生成 `.exe.new` → rename 自身为 `.exe.old` → rename 新文件 →
//! spawn 新进程执行 `/cleanup-old` 清理（运行中的 exe 不能删除但可以 rename）。

use crate::core::error::CoreError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

pub const MAGIC: &[u8; 8] = b"UPCFGV1\0";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Config {
    pub ftp: FtpCfg,
    pub run: RunCfg,
    pub ui: UiCfg,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct FtpCfg {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    /// 0 = 普通 FTP（实现）；1 = FTPS 显式、2 = FTPS 隐式（仅枚举预留）
    #[serde(rename = "type")]
    pub ftp_type: u8,
    pub path: String,
    pub passive: bool,
}

impl Default for FtpCfg {
    fn default() -> Self {
        Self {
            host: "10.0.3.166".into(),
            port: 21,
            user: "ftpuser".into(),
            password: "bond#129".into(),
            ftp_type: 0,
            path: "/update".into(),
            passive: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct RunCfg {
    /// 相对路径相对 upgrade.exe 所在目录；绝对路径原样；空 = 不运行
    pub exe: String,
    pub args: String,
    pub auto_start: bool,
    /// 更新完成后自动运行程序
    pub auto_run: bool,
    pub run_when_nothing: bool,
}

impl Default for RunCfg {
    fn default() -> Self {
        Self { exe: String::new(), args: String::new(), auto_start: true, auto_run: true, run_when_nothing: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct UiCfg {
    pub title: String,
    /// "light" / "dark" / "system"
    pub theme: String,
    /// 窗口图标路径（.ico）；空 = 使用编译内置图标
    pub icon_path: String,
}

impl Default for UiCfg {
    fn default() -> Self {
        Self { title: "软件更新".into(), theme: "system".into(), icon_path: String::new() }
    }
}

/// 从 exe 自身读取配置；无块或校验失败 → None（调用方用默认值）。
pub fn read_from_path(exe: &Path) -> Option<Config> {
    let data = fs::read(exe).ok()?;
    read_block(&data)
}

/// 从当前运行的 exe 读取配置。
pub fn read_from_current_exe() -> Result<Option<Config>, CoreError> {
    let exe = std::env::current_exe().map_err(CoreError::Io)?;
    Ok(read_from_path(&exe))
}

pub fn read_block(data: &[u8]) -> Option<Config> {
    let n = data.len();
    if n < 16 {
        return None;
    }
    let crc = u32::from_le_bytes(data[n - 4..].try_into().ok()?);
    let len = u32::from_le_bytes(data[n - 8..n - 4].try_into().ok()?) as usize;
    if len == 0 || n < len + 16 {
        return None;
    }
    let json = &data[n - 8 - len..n - 8];
    if crc32fast::hash(json) != crc {
        return None;
    }
    if &data[n - 16 - len..n - 8 - len] != MAGIC {
        return None;
    }
    serde_json::from_slice(json).ok()
}

/// 返回已有数据块在文件中的起始偏移（不含块则为 None）。
fn block_offset(data: &[u8]) -> Option<usize> {
    let n = data.len();
    if n < 16 {
        return None;
    }
    let crc = u32::from_le_bytes(data[n - 4..].try_into().ok()?);
    let len = u32::from_le_bytes(data[n - 8..n - 4].try_into().ok()?) as usize;
    if len == 0 || n < len + 16 {
        return None;
    }
    let json = &data[n - 8 - len..n - 8];
    if crc32fast::hash(json) != crc {
        return None;
    }
    if &data[n - 16 - len..n - 8 - len] != MAGIC {
        return None;
    }
    Some(n - 16 - len)
}

/// 构造“原数据 + 新块”的完整文件字节（截掉旧块再追加）。
/// 块尾布局（自尾向头可解析）：
/// `[magic 8B][json L B][len 4B LE][crc32 4B LE]`
/// 说明：len 紧邻 crc（而非紧邻 magic），这样从文件尾部能依次读出 crc → len → json → magic。
fn build_with_block(base: &[u8], cfg: &Config) -> Vec<u8> {
    let mut out = base.to_vec();
    if let Some(off) = block_offset(base) {
        out.truncate(off);
    }
    let json = serde_json::to_vec_pretty(cfg).expect("serialize config");
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&json);
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&crc32fast::hash(&json).to_le_bytes());
    out
}

/// 目录可写检查：创建并删除一个临时文件。
pub fn dir_writable(dir: &Path) -> Result<(), CoreError> {
    let probe = dir.join(format!(".upgrade-write-probe-{}", std::process::id()));
    match fs::File::create(&probe) {
        Ok(mut f) => {
            let ok = f.write_all(b"probe").is_ok() && f.flush().is_ok();
            drop(f);
            let _ = fs::remove_file(&probe);
            if ok {
                Ok(())
            } else {
                Err(CoreError::ConfigWrite("目录不可写".into()))
            }
        }
        Err(e) => Err(CoreError::ConfigWrite(e.to_string())),
    }
}

/// 把配置写入当前运行的 exe 自身（rename 自替换流程）。
///
/// 成功后调用方应展示短暂成功提示，然后 spawn 的 `/cleanup-old` 进程会删除旧文件。
pub fn write_to_self(cfg: &Config) -> Result<(), CoreError> {
    let exe = std::env::current_exe().map_err(CoreError::Io)?;
    let dir = exe.parent().unwrap_or_else(|| Path::new("."));
    dir_writable(dir)?;

    let base = fs::read(&exe).map_err(CoreError::Io)?;
    let out = build_with_block(&base, cfg);

    let new = exe.with_extension("exe.new");
    let old = exe.with_extension("exe.old");

    if let Err(e) = fs::write(&new, &out) {
        let _ = fs::remove_file(&new);
        return Err(CoreError::ConfigWrite(e.to_string()));
    }
    // 图标资源写入 .exe.new（此时未运行，可安全更新 PE 资源）
    if !cfg.ui.icon_path.trim().is_empty() {
        if let Some(exe_str) = new.to_str() {
            if let Err(e) = crate::platform::icon::embed_icon_into_exe(exe_str, &cfg.ui.icon_path) {
                let _ = fs::remove_file(&new);
                return Err(CoreError::ConfigWrite(format!("图标写入失败：{e}")));
            }
        }
    }
    let _ = fs::remove_file(&old);
    if let Err(e) = fs::rename(&exe, &old) {
        let _ = fs::remove_file(&new);
        return Err(CoreError::ConfigWrite(e.to_string()));
    }
    if let Err(e) = fs::rename(&new, &exe) {
        // 回滚：把 .old 改回原名
        let _ = fs::rename(&old, &exe);
        let _ = fs::remove_file(&new);
        return Err(CoreError::ConfigWrite(e.to_string()));
    }

    // 图标资源已在 .exe.new 阶段写入（见上方）——rename 后即生效，
    // exe 放任何位置资源管理器都显示正确图标。

    // spawn 新 exe 执行 /cleanup-old <old>（分离进程、无窗口）
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new(&exe);
    cmd.arg("/cleanup-old")
        .arg(&old)
        .env("UPGRADE_PARENT_PID", std::process::id().to_string())
        .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW);
    if let Err(e) = cmd.spawn() {
        // 自替换已完成，只是清理失败：不视为致命错误
        tracing::warn!("spawn /cleanup-old failed: {e}");
    }
    Ok(())
}

/// `/cleanup-old`：等待父进程退出（≤10s）后删除旧 exe。
pub fn cleanup_old(path: &Path, parent_pid: u32) {
    crate::platform::process::wait_process_exit(parent_pid, Duration::from_secs(10));
    match fs::remove_file(path) {
        Ok(()) => tracing::info!("cleanup-old: removed {}", path.display()),
        Err(e) => tracing::warn!("cleanup-old: remove {} failed: {e}", path.display()),
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Config {
        Config {
            ftp: FtpCfg {
                host: "1.2.3.4".into(),
                port: 2121,
                user: "u".into(),
                password: "p@#\"x".into(),
                ftp_type: 0,
                path: "/upd".into(),
                passive: true,
            },
            run: RunCfg {
                exe: r"app\main.exe".into(),
                args: "-a 1".into(),
                auto_start: false,
                auto_run: true,
                run_when_nothing: true,
            },
            ui: UiCfg { title: "标题".into(), theme: "dark".into(), icon_path: String::new() },
        }
    }

    /// 任意字节 + 块 → 读回相同配置。
    #[test]
    fn roundtrip_on_arbitrary_binary() {
        let base: Vec<u8> = (0..=255u8).cycle().take(1024).collect();
        let out = build_with_block(&base, &sample());
        assert_eq!(read_block(&out), Some(sample()));
    }

    /// 截断 / 篡改后读取必须返回 None。
    #[test]
    fn corrupt_block_is_rejected() {
        let base = b"PE....".to_vec();
        let mut out = build_with_block(&base, &sample());
        // 篡改 JSON 中部
        let mid = out.len() / 2;
        out[mid] ^= 0xff;
        assert_eq!(read_block(&out), None);
        // 截断
        let truncated = out[..out.len() - 10].to_vec();
        assert_eq!(read_block(&truncated), None);
        // magic 破坏
        let mut bad2 = build_with_block(&base, &sample());
        let n2 = bad2.len();
        bad2[n2 - 20] ^= 0xff;
        assert_eq!(read_block(&bad2), None);
    }

    /// 二次写入不叠加：块只增长一次。
    #[test]
    fn double_write_does_not_accumulate() {
        let base = b"PE....".to_vec();
        let once = build_with_block(&base, &sample());
        let twice = build_with_block(&once, &sample());
        assert_eq!(once, twice);
        assert_eq!(read_block(&twice), Some(sample()));
    }

    /// 无块数据返回 None。
    #[test]
    fn plain_binary_has_no_config() {
        assert!(read_block(b"MZ...").is_none());
        assert!(read_block(&[]).is_none());
    }
}
