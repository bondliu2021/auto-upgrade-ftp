//! 递归列举 FTP 目录（CWD + LIST + 每文件 MDTM/SIZE）。

use crate::core::error::CoreError;
use crate::net::ftp_client::Ftp;
use chrono::{DateTime, TimeZone, Utc};
use std::str::FromStr;
use suppaftp::list::File as FtpFile;

/// 远端文件条目。
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteFile {
    /// 相对路径，`/` 分隔，如 `app/main.exe`
    pub rel: String,
    pub size: u64,
    /// 服务器修改时间（MDTM，UTC）；服务器不支持 MDTM 时为 None
    pub mtime: Option<DateTime<Utc>>,
}

pub fn list_recursive(ftp: &mut Ftp, root: &str) -> Result<Vec<RemoteFile>, CoreError> {
    let mut out = Vec::new();
    ftp.cwd(root)?;
    walk(ftp, "", &mut out)?;
    Ok(out)
}

/// LIST 结果解析：suppaftp 内部尝试 POSIX 再 DOS 格式。
fn parse_line(line: &str) -> Option<FtpFile> {
    FtpFile::from_str(line.trim()).ok()
}

/// 空目录时某些服务器 LIST 返回 550 —— 视为空目录。
fn is_empty_dir(e: &CoreError) -> bool {
    if let CoreError::Ftp(msg) = e {
        msg.starts_with("550")
    } else {
        false
    }
}

/// jiff 日期 → chrono UTC。
fn jiff_to_utc(dt: jiff::civil::DateTime) -> Option<DateTime<Utc>> {
    Utc.with_ymd_and_hms(
        dt.year().into(),
        dt.month().unsigned_abs().into(),
        dt.day().unsigned_abs().into(),
        dt.hour().unsigned_abs().into(),
        dt.minute().unsigned_abs().into(),
        dt.second().unsigned_abs().into(),
    )
    .single()
}

fn join_rel(rel: &str, name: &str) -> String {
    if rel.is_empty() {
        name.to_owned()
    } else {
        format!("{rel}/{name}")
    }
}

fn walk(ftp: &mut Ftp, rel: &str, out: &mut Vec<RemoteFile>) -> Result<(), CoreError> {
    let lines = match ftp.raw_list(None) {
        Ok(v) => v,
        Err(e) if is_empty_dir(&e) => vec![],
        Err(e) => return Err(e),
    };

    let mut dirs: Vec<String> = Vec::new();
    for line in lines {
        let parsed = match parse_line(&line) {
            Some(f) => f,
            None => {
                tracing::warn!("LIST 行解析失败，跳过：{line:?}");
                continue;
            }
        };
        let name = parsed.name().trim().to_owned();
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        // 排除服务器上遗留的下载日志与半成品文件
        if name.eq_ignore_ascii_case("download.log") || name.ends_with(".part") {
            continue;
        }
        if parsed.is_directory() {
            dirs.push(name);
        } else {
            let size = parsed.size() as u64;
            let mtime = match ftp.0.mdtm(&name) {
                Ok(dt) => jiff_to_utc(dt),
                Err(_) => {
                    tracing::warn!("MDTM 不支持/失败：{name}（按无修改时间处理，已存在即跳过）");
                    None
                }
            };
            out.push(RemoteFile { rel: join_rel(rel, &name), size, mtime });
        }
    }

    for d in dirs {
        ftp.cwd(&d)?;
        walk(ftp, &join_rel(rel, &d), out)?;
        ftp.cdup()?;
    }
    Ok(())
}
