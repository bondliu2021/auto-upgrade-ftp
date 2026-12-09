//! 颜色 Token（对照方案 5.2 / upgradeui.html）。

use egui::Color32;

pub const PRIMARY: Color32 = Color32::from_rgb(0x4f, 0x46, 0xe5);
pub const ACCENT: Color32 = Color32::from_rgb(0x06, 0xb6, 0xd4);
pub const SUCCESS: Color32 = Color32::from_rgb(0x10, 0xb9, 0x81);
pub const DANGER: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);
pub const VIOLET: Color32 = Color32::from_rgb(0x8b, 0x5c, 0xf6);

/// 主题调色板：浅色 / 深色两套值。
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        Self { dark }
    }

    pub fn bg(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(0x0f, 0x17, 0x2a)
        } else {
            Color32::from_rgb(0xf8, 0xfa, 0xfc)
        }
    }

    /// 卡片半透明（毛玻璃窗口上叠加）
    pub fn card(&self) -> Color32 {
        if self.dark {
            Color32::from_rgba_unmultiplied(30, 41, 59, 178)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 178)
        }
    }

    pub fn border(&self) -> Color32 {
        if self.dark {
            Color32::from_rgba_unmultiplied(71, 85, 105, 76)
        } else {
            Color32::from_rgba_unmultiplied(148, 163, 184, 51)
        }
    }

    pub fn text_primary(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(0xf1, 0xf5, 0xf9)
        } else {
            Color32::from_rgb(0x1e, 0x29, 0x3b)
        }
    }

    pub fn text_secondary(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(0x94, 0xa3, 0xb8)
        } else {
            Color32::from_rgb(0x64, 0x74, 0x8b)
        }
    }

    pub fn tag_bg(&self) -> Color32 {
        if self.dark {
            Color32::from_rgba_unmultiplied(129, 140, 248, 38)
        } else {
            Color32::from_rgba_unmultiplied(79, 70, 229, 25)
        }
    }

    pub fn tag_fg(&self) -> Color32 {
        if self.dark {
            Color32::from_rgb(0xa5, 0xb4, 0xfc)
        } else {
            Color32::from_rgb(0x4f, 0x46, 0xe5)
        }
    }

    /// 组圆点颜色（按目录组轮换）
    pub fn group_dot(&self, idx: usize) -> Color32 {
        match idx % 3 {
            0 => SUCCESS,
            1 => Color32::from_rgb(0x3b, 0x82, 0xf6),
            _ => Color32::from_rgb(0xf5, 0x9e, 0x0b),
        }
    }

    /// 环形进度渐变：#4f46e5 → #06b6d4 → #8b5cf6
    pub fn ring_gradient(t: f32) -> Color32 {
        let (a, b, f) = if t < 0.5 {
            (PRIMARY, ACCENT, t * 2.0)
        } else {
            (ACCENT, VIOLET, (t - 0.5) * 2.0)
        };
        lerp_color(a, b, f)
    }

    /// 线性进度渐变（水平）：同上三色。
    pub fn linear_gradient(t: f32) -> Color32 {
        Self::ring_gradient(t.clamp(0.0, 1.0))
    }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ar = a.r() as f32;
    let ag = a.g() as f32;
    let ab = a.b() as f32;
    let br = b.r() as f32;
    let bg = b.g() as f32;
    let bb = b.b() as f32;
    Color32::from_rgb(
        (ar + (br - ar) * t) as u8,
        (ag + (bg - ag) * t) as u8,
        (ab + (bb - ab) * t) as u8,
    )
}

/// 大小格式化：KB/MB/GB 1 位小数。
pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// 速度格式化（MB/s）。
pub fn human_speed(bps: f64) -> String {
    let mbps = bps / (1024.0 * 1024.0);
    if mbps >= 1.0 {
        format!("{mbps:.1} MB/s")
    } else {
        format!("{:.0} KB/s", bps / 1024.0)
    }
}

/// 剩余时间 mm:ss。
pub fn human_eta(eta: Option<f64>) -> String {
    match eta {
        Some(sec) => {
            let sec = sec.max(0.0) as u64;
            format!("剩余 {:02}:{:02}", sec / 60, sec % 60)
        }
        None => "剩余 --:--".to_string(),
    }
}
