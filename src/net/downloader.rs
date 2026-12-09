//! 顺序下载：RETR → `.part` → 校验大小 → rename 覆盖。
//! 单文件不做续传，每次整文件；被占用文件 rename 失败时回退 `.bak.tmp`。

use crate::core::error::CoreError;
use crate::net::ftp_client::Ftp;
use crate::net::lister::RemoteFile;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
/// 下载过程回调（worker 用于节流后转发 UI；总进度由 worker 按字节加权计算）。
pub enum DownEvent {
    FileStarted { index: usize, count: usize, name: String, size: u64 },
    Progress { file_done: u64, file_size: u64 },
}

/// 进度事件节流器：Progress ≤ 10 次/秒。
struct Throttle {
    last: Instant,
    min_interval: Duration,
}

impl Throttle {
    fn new(min_interval: Duration) -> Self {
        Self { last: Instant::now() - min_interval, min_interval }
    }
    fn allow(&mut self) -> bool {
        let now = Instant::now();
        if now.duration_since(self.last) >= self.min_interval {
            self.last = now;
            true
        } else {
            false
        }
    }
}

fn part_path(target: &Path) -> PathBuf {
    let mut s = target.as_os_str().to_os_string();
    s.push(".part");
    PathBuf::from(s)
}

fn bak_path(target: &Path) -> PathBuf {
    let mut s = target.file_stem().unwrap_or_default().to_os_string();
    s.push(".bak.tmp");
    target.with_file_name(s)
}

/// 下载单个文件（不含重试）。成功后返回字节数。
#[allow(clippy::too_many_arguments)]
pub fn download_one(
    ftp: &mut Ftp,
    f: &RemoteFile,
    local_dir: &Path,
    index: usize,
    count: usize,
    cancel: &AtomicBool,
    mut on_event: impl FnMut(DownEvent),
) -> Result<u64, CoreError> {
    let target = local_dir.join(f.rel.replace('/', "\\"));
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = part_path(&target);
    if part.exists() {
        fs::remove_file(&part)?;
    }

    on_event(DownEvent::FileStarted {
        index,
        count,
        name: f.rel.clone(),
        size: f.size,
    });

    let mut reader = ftp.0.retr_as_stream(f.rel.as_str())?;
    let file = File::create(&part);
    let mut file = match file {
        Ok(f) => BufWriter::with_capacity(256 * 1024, f),
        Err(e) => {
            // 放弃数据连接（best-effort）
            drop(reader);
            return Err(CoreError::Io(e));
        }
    };

    let mut buf = vec![0u8; 64 * 1024];
    let mut got: u64 = 0;
    let mut throttle = Throttle::new(Duration::from_millis(100));
    let result = loop {
        if cancel.load(Ordering::Relaxed) {
            break Err(CoreError::Cancelled);
        }
        match reader.read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                if let Err(e) = file.write_all(&buf[..n]) {
                    break Err(CoreError::Io(e));
                }
                got += n as u64;
                if throttle.allow() {
                    on_event(DownEvent::Progress { file_done: got, file_size: f.size });
                }
            }
            Err(e) => break Err(CoreError::Io(e)),
        }
    };

    match result {
        Ok(()) => {
            if let Err(e) = file.flush() {
                let _ = fs::remove_file(&part);
                return Err(CoreError::Io(e));
            }
            drop(file);
            // 消费 226 应答，控制连接可复用
            if let Err(e) = reader.finish() {
                let _ = fs::remove_file(&part);
                return Err(CoreError::from(e));
            }
        }
        Err(e) => {
            drop(file);
            drop(reader); // best-effort 放弃数据连接
            let _ = fs::remove_file(&part);
            return Err(e);
        }
    }

    if f.size > 0 && got != f.size {
        let _ = fs::remove_file(&part);
        return Err(CoreError::SizeMismatch { rel: f.rel.clone(), expected: f.size, got });
    }

    // 目标存在 → 先挪走；随后 rename 覆盖
    let bak = bak_path(&target);
    let _ = fs::remove_file(&bak);
    if target.exists() {
        if fs::rename(&target, &bak).is_err() {
            // 目标被占用且无法挪走：直接尝试覆盖
            return Err(CoreError::FileLocked(f.rel.clone()));
        }
    }
    match fs::rename(&part, &target) {
        Ok(()) => {
            let _ = fs::remove_file(&bak);
            Ok(got)
        }
        Err(e) => {
            // 回滚 bak
            if bak.exists() && fs::rename(&bak, &target).is_err() {
                tracing::error!("rollback bak failed for {}", f.rel);
            }
            let _ = fs::remove_file(&part);
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                Err(CoreError::FileLocked(f.rel.clone()))
            } else {
                Err(CoreError::Io(e))
            }
        }
    }
}
