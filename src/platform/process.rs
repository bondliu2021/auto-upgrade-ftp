//! Win32 进程窗口操作（Win7 兼容版：Toolhelp + psapi，避开 sysinfo 的 combase 依赖）。

use std::path::Path;
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_FAILED, WAIT_TIMEOUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};

const TH32CS_SNAPPROCESS: u32 = 0x00000002;

#[repr(C)]
#[allow(non_snake_case)]
struct PROCESSENTRY32W {
    dwSize: u32,
    cntUsage: u32,
    th32ProcessID: u32,
    th32DefaultHeapID: usize,
    th32ModuleID: u32,
    cntThreads: u32,
    th32ParentProcessID: u32,
    pcPriClassBase: i32,
    dwFlags: u32,
    szExeFile: [u16; 260],
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> windows_sys::Win32::Foundation::HANDLE;
    fn Process32FirstW(hSnapshot: windows_sys::Win32::Foundation::HANDLE, lppe: *mut PROCESSENTRY32W) -> i32;
    fn Process32NextW(hSnapshot: windows_sys::Win32::Foundation::HANDLE, lppe: *mut PROCESSENTRY32W) -> i32;
}

#[link(name = "psapi")]
extern "system" {
    fn GetModuleFileNameExW(
        hProcess: windows_sys::Win32::Foundation::HANDLE,
        hModule: *mut core::ffi::c_void,
        lpFilename: *mut u16,
        nSize: u32,
    ) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> windows_sys::Win32::Foundation::HANDLE;
    fn WaitForSingleObject(hHandle: windows_sys::Win32::Foundation::HANDLE, dwMilliseconds: u32) -> u32;
}

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const PROCESS_SYNCHRONIZE: u32 = 0x0010_0000;

fn wide_to_string(w: &[u16]) -> String {
    let len = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..len])
}

/// 目标 exe 是否正在运行；返回其 PID（Toolhelp 快照 + 全路径验证）。
pub fn find_running(exe_path: &Path) -> Option<u32> {
    let canon = match std::fs::canonicalize(exe_path) {
        Ok(c) => c,
        Err(_) => return None,
    };
    let want_name = exe_path.file_name()?.to_string_lossy().to_string();

    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut e: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

    let mut result = None;
    if unsafe { Process32FirstW(snap, &mut e) } != 0 {
        loop {
            let name = wide_to_string(&e.szExeFile);
            if name.eq_ignore_ascii_case(&want_name) {
                let pid = e.th32ProcessID;
                let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
                if !h.is_null() {
                    let mut buf = [0u16; 512];
                    let n = unsafe {
                        GetModuleFileNameExW(h, std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32)
                    };
                    unsafe { CloseHandle(h) };
                    if n > 0 {
                        let full = wide_to_string(&buf[..n as usize]);
                        if let Ok(cfull) = std::fs::canonicalize(Path::new(&full)) {
                            if cfull == canon {
                                result = Some(pid);
                                break;
                            }
                        }
                    }
                }
            }
            if unsafe { Process32NextW(snap, &mut e) } == 0 {
                break;
            }
        }
    }
    unsafe { CloseHandle(snap) };
    result
}

struct EnumCtx {
    pid: u32,
    handles: Vec<HWND>,
}

/// 关闭指定进程的所有顶层可见窗口（WM_CLOSE，礼貌关闭，不强杀）。
pub fn close_process_windows(pid: u32) {
    let mut ctx = EnumCtx { pid, handles: Vec::new() };
    let ctx_ptr = &mut ctx as *mut EnumCtx as LPARAM;
    unsafe {
        let _ = EnumWindows(Some(enum_proc), ctx_ptr);
    }
    for hwnd in ctx.handles {
        unsafe {
            let _ = PostMessageW(hwnd, WM_CLOSE, 0usize, 0isize);
        }
    }
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
    let ctx = unsafe { &mut *(lparam as *mut EnumCtx) };
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == ctx.pid && IsWindowVisible(hwnd) != 0 {
            ctx.handles.push(hwnd);
        }
    }
    1 // 继续枚举
}

/// 用 Win32 句柄等待进程退出（Win7 兼容）。
pub fn wait_process_exit(pid: u32, timeout: Duration) -> bool {
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            // 打不开（已退出或权限不足）——按已退出处理
            return true;
        }
        let ms = timeout.as_millis().min(u32::MAX as u128) as u32;
        let result = WaitForSingleObject(handle, ms);
        CloseHandle(handle);
        result != WAIT_TIMEOUT && result != WAIT_FAILED
    }
}
