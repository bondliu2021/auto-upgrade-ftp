//! Win32 线程（Win7 兼容：CreateThread——现代 Rust std 的线程 parking
//! 会静态导入 WaitOnAddress（Win8+ API），Win7 上无法启动）。

use std::ffi::c_void;

#[link(name = "kernel32")]
extern "system" {
    fn CreateThread(
        lpThreadAttributes: *mut c_void,
        dwStackSize: u32,
        lpStartAddress: unsafe extern "system" fn(usize) -> u32,
        lpParameter: usize,
        dwCreationFlags: u32,
        lpThreadId: *mut u32,
    ) -> windows_sys::Win32::Foundation::HANDLE;
}

/// spawn 一个 Win32 线程。参数所有权移交线程函数（Box::from_raw 还原）。
/// 线程句柄不关闭（进程生命周期内 worker 常驻；句柄数量可忽略）。
pub fn spawn_thread(_name: &str, start: unsafe extern "system" fn(usize) -> u32, param: usize) {
    unsafe {
        CreateThread(
            std::ptr::null_mut(),
            0,
            start,
            param,
            0,
            std::ptr::null_mut(),
        );
    }
}
