//! 窗口图标 + exe 图标资源：
//! - `embed_icon_into_exe`：把 .ico 写入 exe 的 PE 资源（RT_ICON + RT_GROUP_ICON），
//!   exe 放任何位置资源管理器都显示正确图标。
//! - `apply_window_icon`：运行时设置窗口/任务栏图标。
//! - `pick_icon_file`：Win32 打开文件对话框（.ico）。

use std::os::windows::ffi::OsStrExt;

#[link(name = "user32")]
extern "system" {
    fn LoadImageW(hinst: isize, name: *const u16, image_type: u32, cx: i32, cy: i32, fuLoad: u32) -> isize;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: isize, lparam: isize) -> isize;
    fn EnumWindows(lpEnumFunc: Option<unsafe extern "system" fn(isize, isize) -> i32>, lParam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, lpdwProcessId: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: isize) -> i32;
}

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(pofn: *mut OPENFILENAMEW) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn BeginUpdateResourceW(pFilename: *const u16, bDeleteExistingResources: i32) -> isize;
    fn UpdateResourceW(
        hUpdate: isize,
        lpType: *const std::ffi::c_void,
        lpName: *const std::ffi::c_void,
        wLanguage: u16,
        lpData: *const std::ffi::c_void,
        cbData: u32,
    ) -> isize;
    fn EndUpdateResourceW(hUpdate: isize, fDiscard: i32) -> isize;
    fn GetLastError() -> u32;
}

const IMAGE_ICON: u32 = 1;
const LR_LOADFROMFILE: u32 = 0x0010;
const WM_SETICON: u32 = 0x0080;
const ICON_SMALL: isize = 0;
const ICON_BIG: isize = 1;
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

#[repr(C)]
struct OPENFILENAMEW {
    lStructSize: u32,
    hwndOwner: isize,
    hInstance: isize,
    lpstrFilter: *const u16,
    lpstrCustomFilter: *const u16,
    nMaxCustFilter: u32,
    nFilterIndex: u32,
    lpstrFile: *mut u16,
    nMaxFile: u32,
    lpstrFileTitle: *mut u16,
    nMaxFileTitle: u32,
    lpstrInitialDir: *const u16,
    lpstrTitle: *const u16,
    Flags: u32,
}

const OFN_FILEMUSTEXIST: u32 = 0x0200;
const OFN_EXPLORER: u32 = 0x0008;

struct IconEntry {
    width: u8,
    height: u8,
    color_count: u8,
    planes: u16,
    bit_count: u16,
    size: usize,
    data: Vec<u8>,
}

fn parse_ico(bytes: &[u8]) -> Result<(Vec<IconEntry>, Vec<u8>), String> {
    if bytes.len() < 6 {
        return Err("ico 文件太小".into());
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if count == 0 || bytes.len() < 6 + count * 16 {
        return Err("ico 文件格式无效".into());
    }
    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let off = 6 + i * 16;
        let width = bytes[off];
        let height = bytes[off + 1];
        let color_count = bytes[off + 2];
        let planes = u16::from_le_bytes([bytes[off + 4], bytes[off + 5]]);
        let bit_count = u16::from_le_bytes([bytes[off + 6], bytes[off + 7]]);
        let size = u32::from_le_bytes([
            bytes[off + 8], bytes[off + 9], bytes[off + 10], bytes[off + 11],
        ]);
        let img_off = u32::from_le_bytes([
            bytes[off + 12], bytes[off + 13], bytes[off + 14], bytes[off + 15],
        ]) as usize;
        let end = img_off.checked_add(size as usize).ok_or("ico 偏移越界")?;
        if end > bytes.len() {
            return Err("ico 数据越界".into());
        }
        entries.push(IconEntry {
            width,
            height,
            color_count,
            planes,
            bit_count,
            size: size as usize,
            data: bytes[img_off..end].to_vec(),
        });
    }
    // group 数据：头部 + 条目（id 替换 offset）+ 图像数据拼接
    let mut group: Vec<u8> = Vec::with_capacity(6 + count * 16 + entries.iter().map(|e| e.size).sum::<usize>());
    group.extend_from_slice(&bytes[..6]);
    for (i, e) in entries.iter().enumerate() {
        group.push(e.width);
        group.push(e.height);
        group.push(e.color_count);
        group.push(0);
        group.extend_from_slice(&e.planes.to_le_bytes());
        group.extend_from_slice(&e.bit_count.to_le_bytes());
        group.extend_from_slice(&(e.size as u32).to_le_bytes());
        group.extend_from_slice(&((i + 1) as u16).to_le_bytes()); // RT_ICON 资源 id
        group.extend_from_slice(&[0, 0]); // 补齐 ico 条目 16 字节（id 占 2 + 2 填充）
    }
    for e in &entries {
        group.extend_from_slice(&e.data);
    }
    Ok((entries, group))
}

/// 把 .ico 写入 exe 的 PE 资源（RT_ICON 条目 + RT_GROUP_ICON 组）。
/// exe 必须不是正在运行的进程镜像（rename 后调用）。
pub fn embed_icon_into_exe(exe_path: &str, ico_path: &str) -> Result<(), String> {
    if ico_path.trim().is_empty() {
        return Ok(());
    }
    let ico_bytes = std::fs::read(ico_path).map_err(|e| format!("读取 ico 失败：{e}"))?;
    let (entries, group) = parse_ico(&ico_bytes)?;

    let mut exe_w: Vec<u16> = std::ffi::OsStr::new(exe_path).encode_wide().collect();
    exe_w.push(0);

    unsafe {
        let h = BeginUpdateResourceW(exe_w.as_ptr(), 0);
        if h == 0 {
            return Err(format!("BeginUpdateResource 失败，GetLastError={}", GetLastError()));
        }
        tracing::info!("embed: BeginUpdateResource OK, entries={}", entries.len());
        // MAKEINTRESOURCE 语义：资源 ID（整数）直接当指针值，
        // 不能传变量地址（&RT_ICON 是地址，会被当字符串资源名导致失败）
        for (i, e) in entries.iter().enumerate() {
            let name: *const std::ffi::c_void = (i + 1) as *const std::ffi::c_void;
            let r = UpdateResourceW(
                h,
                RT_ICON as *const std::ffi::c_void,
                name,
                0,
                e.data.as_ptr() as *const std::ffi::c_void,
                e.data.len() as u32,
            );
            if r == 0 {
                EndUpdateResourceW(h, 1);
                return Err(format!("写入 RT_ICON {} 失败，GetLastError={}", name as usize, GetLastError()));
            }
        }
        let group_name: *const std::ffi::c_void = 1 as *const std::ffi::c_void;
        let r = UpdateResourceW(
            h,
            RT_GROUP_ICON as *const std::ffi::c_void,
            group_name,
            0,
            group.as_ptr() as *const std::ffi::c_void,
            group.len() as u32,
        );
        if r == 0 {
            EndUpdateResourceW(h, 1);
            return Err(format!("写入 RT_GROUP_ICON 失败，GetLastError={}", GetLastError()));
        }
        let c = EndUpdateResourceW(h, 0);
        if c == 0 {
            return Err(format!("EndUpdateResource 失败，GetLastError={}", GetLastError()));
        }
        tracing::info!("embed: 全部写入成功（commit={c}）");
    }
    tracing::info!("图标已写入 exe 资源：{ico_path}");
    Ok(())
}

/// 把 .ico 文件设为窗口图标（大/小）。路径空或文件不存在则跳过。
pub fn apply_window_icon(hwnd: isize, icon_path: &str) {
    if icon_path.trim().is_empty() || !std::path::Path::new(icon_path).exists() {
        return;
    }
    let mut path: Vec<u16> = std::ffi::OsStr::new(icon_path).encode_wide().collect();
    path.push(0);
    unsafe {
        let h = LoadImageW(0, path.as_ptr(), IMAGE_ICON, 0, 0, LR_LOADFROMFILE);
        if h != 0 {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, h);
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, h);
        } else {
            tracing::warn!("加载图标失败：{icon_path}");
        }
    }
}

/// 当前进程的主窗口句柄（用于对话框 owner）。
fn main_window_hwnd() -> isize {
    let mut found: isize = 0;
    unsafe {
        let _ = EnumWindows(Some(enum_proc), &mut found as *mut isize as isize);
    }
    found
}

unsafe extern "system" fn enum_proc(hwnd: isize, lparam: isize) -> i32 {
    let found = &mut *(lparam as *mut isize);
    let mut wpid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut wpid);
        if wpid == std::process::id() && IsWindowVisible(hwnd) != 0 {
            *found = hwnd;
            return 0; // 停止枚举
        }
    }
    1
}

/// Win32 打开文件对话框（选 .ico）。返回所选路径；取消返回 None。
pub fn pick_icon_file(_parent_hwnd: isize) -> Option<String> {
    let filter: Vec<u16> = "图标文件\0*.ico\0所有文件\0*.*\0\0".encode_utf16().collect();
    let title: Vec<u16> = "选择 exe 图标（.ico）".encode_utf16().chain(std::iter::once(0)).collect();

    let mut file_buf = [0u16; 260];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: main_window_hwnd(),
        hInstance: 0,
        lpstrFilter: filter.as_ptr(),
        lpstrCustomFilter: std::ptr::null(),
        nMaxCustFilter: 0,
        nFilterIndex: 1,
        lpstrFile: file_buf.as_mut_ptr(),
        nMaxFile: file_buf.len() as u32,
        lpstrFileTitle: std::ptr::null_mut(),
        nMaxFileTitle: 0,
        lpstrInitialDir: std::ptr::null(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_EXPLORER,
    };

    unsafe {
        if GetOpenFileNameW(&mut ofn) != 0 {
            let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            Some(String::from_utf16_lossy(&file_buf[..len]))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_ico() -> Vec<u8> {
        // 1 个 16x16 条目，图像数据 4 字节
        let mut ico = Vec::new();
        ico.extend_from_slice(&0u16.to_le_bytes());
        ico.extend_from_slice(&1u16.to_le_bytes()); // type = icon
        ico.extend_from_slice(&1u16.to_le_bytes()); // count = 1
        // 条目（16 字节）
        ico.push(16); ico.push(16); ico.push(0); ico.push(0); // w, h, colors, reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bit count
        ico.extend_from_slice(&4u32.to_le_bytes()); // size
        ico.extend_from_slice(&22u32.to_le_bytes()); // offset = 6 + 16 = 22
        ico.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]); // 图像数据
        ico
    }

    #[test]
    fn parse_ico_group_layout() {
        let (entries, group) = parse_ico(&make_ico()).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].size, 4);
        assert_eq!(entries[0].data, vec![0xAA, 0xBB, 0xCC, 0xDD]);
        // group：6 字节头 + 16 字节条目（id=1）+ 4 字节数据
        assert_eq!(group.len(), 6 + 16 + 4);
        assert_eq!(&group[..6], &make_ico()[..6]);
        // 条目 id 字段在偏移 6+12=18，值为 1
        let id = u16::from_le_bytes([group[18], group[19]]);
        assert_eq!(id, 1);
        // 条目尾部 2 字节填充为 0
        assert_eq!(group[20], 0);
        assert_eq!(group[21], 0);
        // 数据段在条目之后
        assert_eq!(&group[22..26], &[0xAA, 0xBB, 0xCC, 0xDD]);
    }

    #[test]
    fn parse_ico_rejects_truncated() {
        assert!(parse_ico(&[0u8; 5]).is_err());
        assert!(parse_ico(&make_ico()[..20]).is_err());
    }

    // ExtractIconExW：验证嵌入后的 exe 图标资源可提取
    #[link(name = "shell32")]
    extern "system" {
        fn ExtractIconExW(
            lpszFile: *const u16,
            nIconIndex: i32,
            phiconLarge: *mut isize,
            phiconSmall: *mut isize,
            nIcons: u32,
        ) -> u32;
    }

    #[test]
    fn embed_icon_smoke() {
        let exe = std::env::current_exe().unwrap();
        let copy = std::env::temp_dir().join("upgrade_embed_test.exe");
        std::fs::copy(&exe, &copy).unwrap();
        let ico = "assets/icon.ico";
        let r = embed_icon_into_exe(&copy.to_string_lossy(), ico);
        assert!(r.is_ok(), "嵌入失败：{r:?}");
        // 验证嵌入后 exe 的图标资源可提取（ExtractIconExW 返回句柄数 > 0）
        let mut path_w: Vec<u16> = copy.to_string_lossy().encode_utf16().collect();
        path_w.push(0);
        let mut h_large: isize = 0;
        unsafe {
            let n = ExtractIconExW(
                path_w.as_ptr(),
                0,
                &mut h_large,
                std::ptr::null_mut(),
                1,
            );
            assert!(n > 0 && h_large != 0, "嵌入后图标资源不可提取（n={n}, h={h_large}）");
        }
        // 二次嵌入应仍成功（说明 PE 结构完好）
        let r2 = embed_icon_into_exe(&copy.to_string_lossy(), ico);
        assert!(r2.is_ok(), "二次嵌入失败：{r2:?}");
        let _ = std::fs::remove_file(&copy);
    }
}