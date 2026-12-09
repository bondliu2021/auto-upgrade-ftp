//! 下载日志：`download.log`，UTF-8 无 BOM，每行一条，`|` 分隔。
//!
//! ```text
//! 下载时间(本地时区 ISO8601)|相对路径|字节数|服务器修改时间(UTC)
//! ```
//! `last_download` 从文件末尾向前找该路径的最后一条记录（追加写，不覆盖旧行）。

use crate::core::error::CoreError;
use chrono::{DateTime, Local, Utc};
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub struct DownloadLog {
    path: PathBuf,
}

impl DownloadLog {
    pub fn new(path: &Path) -> Self {
        Self { path: path.to_path_buf() }
    }

    /// exe 目录下的 download.log。
    pub fn for_exe_dir(dir: &Path) -> Self {
        Self::new(&dir.join("download.log"))
    }

    /// 追加一条记录并 flush。
    pub fn append(
        &self,
        rel: &str,
        bytes: u64,
        mtime: Option<DateTime<Utc>>,
        downloaded_at: DateTime<Utc>,
    ) -> Result<(), CoreError> {
        let mtime_s = mtime.map(|t| t.to_rfc3339()).unwrap_or_default();
        let line = format!(
            "{}|{}|{}|{}\n",
            downloaded_at.with_timezone(&Local).to_rfc3339(),
            rel,
            bytes,
            mtime_s
        );
        let mut f = File::options().create(true).append(true).open(&self.path)?;
        f.write_all(line.as_bytes())?;
        f.flush()?;
        Ok(())
    }

    /// 最后一条记录的下载时间（UTC）；无记录 / 文件不存在 → None。
    pub fn last_download(&self, rel: &str) -> Option<DateTime<Utc>> {
        let f = File::open(&self.path).ok()?;
        let reader = BufReader::new(f);
        let mut last = None;
        for line in reader.lines() {
            let Ok(line) = line else { continue };
            let mut parts = line.split('|');
            let (Some(downloaded), Some(path)) = (parts.next(), parts.next()) else {
                tracing::warn!("download.log 行解析失败，跳过：{line:?}");
                continue;
            };
            if path.trim() != rel {
                continue;
            }
            match DateTime::parse_from_rfc3339(downloaded.trim()) {
                Ok(dt) => last = Some(dt.with_timezone(&Utc)),
                Err(_) => tracing::warn!("download.log 时间解析失败，跳过：{line:?}"),
            }
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let d = std::env::temp_dir().join(format!("upgrade-log-test-{name}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d.join("download.log")
    }

    #[test]
    fn append_and_last_download() {
        let p = tmp("basic");
        let log = DownloadLog::new(&p);
        let mtime = Utc.with_ymd_and_hms(2026, 12, 1, 8, 0, 0).single().unwrap();
        let dl1 = Utc.with_ymd_and_hms(2026, 12, 3, 1, 0, 12).single().unwrap();
        log.append("app/main.exe", 100, Some(mtime), dl1).unwrap();
        let dl2 = Utc.with_ymd_and_hms(2026, 12, 3, 1, 0, 40).single().unwrap();
        log.append("runtime/libs.dll", 8, Some(mtime), dl2).unwrap();
        // 再写一条 main.exe 的更新记录：取最后一条
        let dl3 = Utc.with_ymd_and_hms(2026, 12, 4, 9, 0, 0).single().unwrap();
        log.append("app/main.exe", 200, Some(mtime), dl3).unwrap();

        assert_eq!(log.last_download("app/main.exe"), Some(dl3));
        assert_eq!(log.last_download("runtime/libs.dll"), Some(dl2));
        assert_eq!(log.last_download("other.dll"), None);
    }

    #[test]
    fn missing_file_is_empty() {
        let p = tmp("missing");
        let log = DownloadLog::new(&p);
        assert_eq!(log.last_download("any"), None);
    }

    #[test]
    fn corrupt_lines_are_skipped() {
        let p = tmp("corrupt");
        fs::write(&p, "not a valid line\n### comment line\n").unwrap();
        let log = DownloadLog::new(&p);
        assert_eq!(log.last_download("x"), None);
        // 追加有效行后仍可读取
        let dl = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).single().unwrap();
        log.append("ok.dll", 1, None, dl).unwrap();
        assert_eq!(log.last_download("ok.dll"), Some(dl));
        // 无 mtime 的行也能读出下载时间
        let content = fs::read_to_string(&p).unwrap();
        assert!(content.contains("ok.dll|1|"));
    }
}
