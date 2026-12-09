//! 比较规则（必须单测覆盖全分支）：
//! 1. 本地不存在 → 下载
//! 2. 本地存在 → FTP 修改时间 > 日志中该文件最后一次下载时间（+2s 容差）→ 下载，否则跳过
//! 3. 服务器不支持 MDTM → 已存在即跳过

use crate::net::lister::RemoteFile;
use crate::sync::download_log::DownloadLog;
use chrono::Duration;
use std::path::Path;

/// 2 秒容差，防时钟抖动。
const TOLERANCE: Duration = Duration::seconds(2);

pub struct PlanResult {
    pub plan: Vec<RemoteFile>,
    pub skipped: u32,
    /// 服务器修改时间缺失（已存在即跳过）而被跳过的文件数
    pub skipped_no_mtime: u32,
}

pub fn build(
    files: Vec<RemoteFile>,
    local_dir: &Path,
    log: &DownloadLog,
    force: bool,
) -> PlanResult {
    let mut plan = Vec::new();
    let mut skipped = 0u32;
    let mut skipped_no_mtime = 0u32;
    for f in files {
        let local = local_dir.join(f.rel.replace('/', "\\"));
        let need = if force {
            true
        } else if !local.exists() {
            true // 规则 1：本地没有 → 下载
        } else {
            match (f.mtime, log.last_download(&f.rel)) {
                (Some(remote), Some(downloaded)) => {
                    // 规则 2：服务器更新才下载
                    remote > downloaded + TOLERANCE
                }
                (Some(_), None) => true, // 有文件但无记录（手动拷贝进来的）→ 下载
                (None, _) => {
                    // 服务器不支持 MDTM → 已存在即跳过
                    skipped_no_mtime += 1;
                    tracing::warn!("{} 无服务器修改时间，本地已存在，跳过", f.rel);
                    false
                }
            }
        };
        if need {
            plan.push(f);
        } else {
            tracing::info!("跳过 {}（已是最新）", f.rel);
            skipped += 1;
        }
    }
    PlanResult { plan, skipped, skipped_no_mtime }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, TimeZone, Utc};

    fn rf(rel: &str, mtime: Option<DateTime<Utc>>) -> RemoteFile {
        RemoteFile { rel: rel.into(), size: 1, mtime }
    }

    fn ts(s: &str) -> Option<DateTime<Utc>> {
        DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc))
    }

    /// 临时目录（每次唯一，避免并发测试互相删除）。
    fn tmpdir() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let d = std::env::temp_dir()
            .join(format!("upgrade-planner-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn mkfile(dir: &Path, rel: &str) {
        let p = dir.join(rel.replace('/', "\\"));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    fn log_with(rel: &str, downloaded: &str) -> DownloadLog {
        let dir = tmpdir();
        let path = dir.join("download.log");
        let line = format!(
            "{}|{}|1|{}",
            downloaded, rel, "2026-01-01T00:00:00Z"
        );
        std::fs::write(&path, line + "\n").unwrap();
        DownloadLog::new(&path)
    }

    #[test]
    fn force_downloads_everything() {
        let dir = tmpdir();
        mkfile(&dir, "app/main.exe");
        let log = DownloadLog::new(&dir.join("download.log"));
        let files = vec![rf("app/main.exe", ts("2026-01-01T00:00:00Z"))];
        let r = build(files, &dir, &log, true);
        assert_eq!(r.plan.len(), 1);
        assert_eq!(r.skipped, 0);
    }

    #[test]
    fn missing_local_file_is_downloaded() {
        let dir = tmpdir();
        let log = DownloadLog::new(&dir.join("download.log"));
        let files = vec![rf("new/file.dll", ts("2026-01-01T00:00:00Z"))];
        let r = build(files, &dir, &log, false);
        assert_eq!(r.plan.len(), 1);
    }

    #[test]
    fn newer_remote_is_downloaded() {
        let dir = tmpdir();
        mkfile(&dir, "app/main.exe");
        let log = log_with("app/main.exe", "2026-01-01T00:00:00+08:00");
        let files = vec![rf("app/main.exe", ts("2026-01-02T00:00:00Z"))];
        let r = build(files, &dir, &log, false);
        assert_eq!(r.plan.len(), 1, "服务器更新时间晚于下载时间 → 应下载");
    }

    #[test]
    fn same_remote_time_is_skipped_with_tolerance() {
        let dir = tmpdir();
        mkfile(&dir, "app/main.exe");
        // 下载时间 00:00:02+08:00（= 前一天 16:00:02 UTC），服务器 00:00:03Z：
        // 差值不足 2s 容差 → 跳过
        let log = log_with("app/main.exe", "2026-01-01T00:00:02+08:00");
        let remote = Utc.with_ymd_and_hms(2025, 12, 31, 16, 0, 3).single().unwrap();
        let files = vec![rf("app/main.exe", Some(remote))];
        let r = build(files, &dir, &log, false);
        assert_eq!(r.plan.len(), 0, "2s 容差内的时钟抖动应跳过");
    }

    #[test]
    fn older_remote_is_skipped() {
        let dir = tmpdir();
        mkfile(&dir, "app/main.exe");
        // 下载时间 2026-01-02，服务器 2026-01-01 → 跳过
        let log = log_with("app/main.exe", "2026-01-02T00:00:00+08:00");
        let files = vec![rf("app/main.exe", ts("2026-01-01T00:00:00Z"))];
        let r = build(files, &dir, &log, false);
        assert_eq!(r.plan.len(), 0);
        assert_eq!(r.skipped, 1);
    }

    #[test]
    fn local_file_without_log_entry_is_downloaded() {
        let dir = tmpdir();
        mkfile(&dir, "app/main.exe");
        // 日志记录的是别的文件
        let log = log_with("other/file.dll", "2026-01-01T00:00:00+08:00");
        let files = vec![rf("app/main.exe", ts("2026-01-01T00:00:00Z"))];
        let r = build(files, &dir, &log, false);
        assert_eq!(r.plan.len(), 1, "有文件但无下载记录 → 应下载");
    }

    #[test]
    fn no_mtime_existing_local_is_skipped() {
        let dir = tmpdir();
        mkfile(&dir, "app/main.exe");
        let log = DownloadLog::new(&dir.join("download.log"));
        let files = vec![rf("app/main.exe", None)];
        let r = build(files, &dir, &log, false);
        assert_eq!(r.plan.len(), 0);
        assert_eq!(r.skipped_no_mtime, 1);
    }
}
