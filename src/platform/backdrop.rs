//! 窗口毛玻璃背景：Win11 优先 DWMWA_SYSTEMBACKDROP_TYPE，回退
//! SetWindowCompositionAttribute(ACCENT_ENABLE_ACRYLBLURBEHIND)。

use std::ffi::c_void;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_ENABLE_ACRYLBLURBEHIND: u32 = 4;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;

#[repr(C)]
#[allow(non_snake_case)]
struct ACCENT_POLICY {
    nAccentState: u32,
    nFlags: u32,
    nColor: u32,
    nAnimationId: u32,
}

#[repr(C)]
#[allow(non_snake_case)]
struct WINDOWCOMPOSITIONATTRIBDATA {
    attrib: u32,
    pvData: *mut c_void,
    cbData: usize,
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attr: u32, val: *const c_void, size: u32) -> i32;
}

// SetWindowCompositionAttribute 仅 Win8+ 存在——动态加载，
// 避免静态导入导致 Win7 启动即报“无法找到入口点”。
type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(hwnd: isize, data: *mut WINDOWCOMPOSITIONATTRIBDATA) -> i32;

fn load_set_window_composition_attribute() -> Option<SetWindowCompositionAttributeFn> {
    unsafe {
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleA(std::ptr::null());
        if module.is_null() {
            return None;
        }
        let name = b"SetWindowCompositionAttribute\0";
        let proc = windows_sys::Win32::System::LibraryLoader::GetProcAddress(module, name.as_ptr())?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, SetWindowCompositionAttributeFn>(proc))
    }
}
/// 尝试为窗口启用毛玻璃；返回是否成功（失败时 UI 用纯色背景）。
pub fn enable_backdrop(hwnd: isize) -> bool {
    // 1) Win11：DWM 系统背景（Mica/Acrylic）
    let backdrop: u32 = 3; // DWMSB_TRANSIENTWINDOW (Acrylic)
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const u32 as *const c_void,
            4,
        )
    };
    if hr == 0 {
        return true;
    }
    // 2) 回退：AcrylicBlurBehind（Win8+ API，Win7 上动态加载失败 → 返回 false）
    let set_attr = match load_set_window_composition_attribute() {
        Some(f) => f,
        None => return false,
    };
    let mut policy = ACCENT_POLICY {
        nAccentState: ACCENT_ENABLE_ACRYLBLURBEHIND,
        nFlags: 0,
        // ABGR：黑底 + 低透明度，颜色由 egui 卡片叠加
        nColor: 0x01000000,
        nAnimationId: 0,
    };
    let mut data = WINDOWCOMPOSITIONATTRIBDATA {
        attrib: WCA_ACCENT_POLICY,
        pvData: &mut policy as *mut ACCENT_POLICY as *mut c_void,
        cbData: std::mem::size_of::<ACCENT_POLICY>(),
    };
    let ok = unsafe { set_attr(hwnd, &mut data as *mut _) };
    ok == 0
}

/// 从 raw window handle 提取 Win32 HWND。
pub fn hwnd_from_handle(
    handle: &raw_window_handle::RawWindowHandle,
) -> Option<isize> {
    match handle {
        raw_window_handle::RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

/// 计算窗口居中位置（主显示器，物理像素）。
pub fn center_pos(w: f32, h: f32) -> egui::Pos2 {
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) } as f32;
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) } as f32;
    egui::Pos2::new((sw - w) / 2.0, (sh - h) / 2.0)
}

/// 移动窗口位置（不改尺寸），用于切换窗口尺寸后重新居中。
pub fn set_window_pos(hwnd: isize, x: i32, y: i32) {
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPos(h: isize, hWndInsertAfter: isize, X: i32, Y: i32, cx: i32, cy: i32, uFlags: u32) -> i32;
    }
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;
    unsafe {
        SetWindowPos(hwnd, 0, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    }
}