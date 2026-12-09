//! 中文字体加载：msyh.ttc（index 0）→ 失败回退 simhei.ttf。
//! 粗体由 egui 合成（FontId 无 weight 字段），msyhbd 作为家族后备加载。

use egui::{
    Context, FontData, FontFamily, FontInsert, FontPriority, InsertFontFamily,
};

const CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\msyh.ttc",
    r"C:\Windows\Fonts\msyhl.ttc",
    r"C:\Windows\Fonts\simhei.ttf",
    r"C:\Windows\Fonts\simsun.ttc",
];

const BOLD_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\msyhbd.ttc",
    r"C:\Windows\Fonts\simhei.ttf",
];

fn load_first(paths: &[&str]) -> Option<std::sync::Arc<Vec<u8>>> {
    for p in paths {
        if let Ok(bytes) = std::fs::read(p) {
            tracing::info!("字体加载：{p}（{}KB）", bytes.len() / 1024);
            return Some(std::sync::Arc::new(bytes));
        }
    }
    tracing::warn!("未找到可用中文字体（msyh/simhei）");
    None
}

/// 把中文字体注册为 Proportional 家族的首选。
pub fn install(ctx: &Context) {
    if let Some(regular) = load_first(CANDIDATES) {
        ctx.add_font(FontInsert {
            name: "cn-regular".into(),
            data: FontData::from_owned((*regular).clone()),
            families: vec![InsertFontFamily {
                family: FontFamily::Proportional,
                priority: FontPriority::Highest,
            }],
        });
    }
    if let Some(bold) = load_first(BOLD_CANDIDATES) {
        ctx.add_font(FontInsert {
            name: "cn-bold".into(),
            data: FontData::from_owned((*bold).clone()),
            families: vec![InsertFontFamily {
                family: FontFamily::Proportional,
                priority: FontPriority::Lowest,
            }],
        });
    }
}
