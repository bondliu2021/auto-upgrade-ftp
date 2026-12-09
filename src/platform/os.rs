//! Windows 版本兼容：Win7 检测与 Win7 兼容的 UTC 时间源。
//!
//! 背景：Rust std 的 `SystemTime::now()` 在新版工具链上调用
//! `GetSystemTimePreciseAsFileTime`（Win8+ API），静态导入后 Win7
//! 启动即报“无法找到入口点”。本模块改用 Win7 就有的
//! `GetSystemTimeAsFileTime`。

use chrono::{DateTime, Utc};
use std::mem::size_of;

#[repr(C)]
#[allow(non_snake_case)]
struct OSVERSIONINFOEXW {
    dwOSVersionInfoSize: u32,
    dwMajorVersion: u32,
    dwMinorVersion: u32,
    dwBuildNumber: u32,
    dwPlatformId: u32,
    szCSDVersion: [u16; 128],
    wServicePackMajor: u16,
    wServicePackMinor: u16,
    wSuiteMask: u16,
    wProductType: u8,
    wReserved: u8,
}

#[repr(C)]
#[allow(non_snake_case)]
struct FILETIME {
    dwLowDateTime: u32,
    dwHighDateTime: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn RtlGetVersion(lpVersionInformation: *mut OSVERSIONINFOEXW) -> i32;
    fn GetSystemTimeAsFileTime(lpSystemTimeAsFileTime: *mut FILETIME);
}

/// 是否 Windows 7（6.1）。Win7 强制深色主题并规避 Win8+ API。
pub fn is_windows7() -> bool {
    unsafe {
        let mut vi: OSVERSIONINFOEXW = std::mem::zeroed();
        vi.dwOSVersionInfoSize = size_of::<OSVERSIONINFOEXW>() as u32;
        let _ = RtlGetVersion(&mut vi);
        vi.dwMajorVersion == 6 && vi.dwMinorVersion == 1
    }
}

/// Win7 兼容的 UTC 当前时间（GetSystemTimeAsFileTime，精度 ~15ms，足够日志用）。
pub fn now_utc() -> DateTime<Utc> {
    unsafe {
        let mut ft: FILETIME = std::mem::zeroed();
        GetSystemTimeAsFileTime(&mut ft);
        let ticks = ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
        let secs = ticks / 10_000_000 - 11_644_473_600;
        DateTime::from_timestamp(secs as i64, 0).unwrap_or_else(|| {
            // 兜底（不经过 SystemTime::now，避免重新引入 Win8+ 导入）：
            DateTime::<Utc>::from_timestamp(0, 0).unwrap()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// now_utc 必须返回当前年份（防 FILETIME 换算回归）。
    #[test]
    fn now_utc_is_current_year() {
        let now = now_utc();
        let year = now.format("%Y").to_string();
        assert!(
            (2020..=2035).contains(&year.parse::<i32>().unwrap()),
            "now_utc 年份异常：{year}"
        );
    }
}
