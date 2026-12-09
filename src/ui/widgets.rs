//! 自绘组件：环形进度（含不定态旋转）、渐变文字、完成对勾、背景光晕、线性进度条。

use super::palette::Palette;
use egui::{Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Response, Stroke, Ui, Vec2};
use std::sync::Arc;

const RING_SEGMENTS: usize = 240;

/// 环形进度（130×130 区域，描边 6.5，240 段渐变 + 圆头端点）。
/// 分段数取高（240）让前景弧的折线近似贴合背景圆环（circle_stroke 真圆），消除前景/背景轻微错位。
pub fn ring_progress(painter: &Painter, rect: Rect, percent: f32, palette: &Palette) {
    let center = rect.center();
    let radius = rect.width() / 2.0 - 3.25;
    let stroke = 6.5f32;

    painter.circle_stroke(center, radius, Stroke::new(stroke, palette.border()));

    let p = percent.clamp(0.0, 1.0);
    if p <= 0.001 {
        return;
    }
    let start = -std::f32::consts::FRAC_PI_2;
    let sweep = p * std::f32::consts::TAU;
    let seg = RING_SEGMENTS;
    let step = sweep / seg as f32;
    for i in 0..seg {
        let t0 = start + step * i as f32;
        let t1 = t0 + step;
        let gt0 = ((t0 - start) / std::f32::consts::TAU + 0.25).clamp(0.0, 1.0);
        let gt1 = ((t1 - start) / std::f32::consts::TAU + 0.25).clamp(0.0, 1.0);
        let c0 = Palette::ring_gradient(gt0);
        let c1 = Palette::ring_gradient(gt1);
        let p0 = center + Vec2::new(t0.cos(), t0.sin()) * radius;
        let p1 = center + Vec2::new(t1.cos(), t1.sin()) * radius;
        painter.line_segment([p0, p1], Stroke::new(stroke, avg_color(c0, c1)));
    }
    // 圆头端点（起止两端对称）
    let end_angle = start + sweep;
    let tip = center + Vec2::new(end_angle.cos(), end_angle.sin()) * radius;
    painter.circle_filled(tip, stroke / 2.0 + 0.5, Palette::ring_gradient(((end_angle - start) / std::f32::consts::TAU + 0.25).clamp(0.0, 1.0)));
    let start_tip = center + Vec2::new(start.cos(), start.sin()) * radius;
    painter.circle_filled(start_tip, stroke / 2.0 + 0.5, Palette::ring_gradient(0.25));
}

fn avg_color(a: Color32, b: Color32) -> Color32 {
    Color32::from_rgb(
        a.r() / 2 + b.r() / 2,
        a.g() / 2 + b.g() / 2,
        a.b() / 2 + b.b() / 2,
    )
}

/// 不定态环：110/452 弧，1.1s 一圈旋转。
pub fn ring_indeterminate(painter: &Painter, rect: Rect, palette: &Palette, t_secs: f64) {
    let center = rect.center();
    let radius = rect.width() / 2.0 - 3.25;
    let stroke = 6.5f32;
    painter.circle_stroke(center, radius, Stroke::new(stroke, palette.border()));

    let total = std::f32::consts::TAU;
    let arc = total * (110.0 / 452.39);
    let phase = ((t_secs % 1.1) as f32 / 1.1) * total;
    let start = phase - std::f32::consts::FRAC_PI_2;
    let seg = 24usize;
    let step = arc / seg as f32;
    for i in 0..seg {
        let f = i as f32 / seg as f32;
        let alpha = (f * 0.65 + 0.35) as u8;
        let t0 = start + step * i as f32;
        let t1 = t0 + step;
        let c = Palette::ring_gradient(f * 0.5);
        let p0 = center + Vec2::new(t0.cos(), t0.sin()) * radius;
        let p1 = center + Vec2::new(t1.cos(), t1.sin()) * radius;
        painter.line_segment(
            [p0, p1],
            Stroke::new(stroke, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)),
        );
    }
}

/// 失败状态：红环 + 中心感叹号。
pub fn ring_failed(painter: &Painter, rect: Rect, palette: &Palette) {
    let center = rect.center();
    let radius = rect.width() / 2.0 - 3.25;
    painter.circle_stroke(center, radius, Stroke::new(6.5, super::palette::DANGER));
    let galley = painter.layout_no_wrap(
        "!".into(),
        egui::FontId::proportional(36.0),
        super::palette::DANGER,
    );
    let pos = center - galley.size() / 2.0;
    painter.galley(pos, galley, palette.text_primary());
}

/// 完成对勾（60×60，绿色折线描边生长）。
pub fn check_icon(painter: &Painter, rect: Rect, progress: f32) {
    let p = progress.clamp(0.0, 1.0);
    let pts = [Pos2::new(0.18, 0.52), Pos2::new(0.42, 0.76), Pos2::new(0.82, 0.26)];
    let l1 = ((pts[1].x - pts[0].x).powi(2) + (pts[1].y - pts[0].y).powi(2)).sqrt();
    let l2 = ((pts[2].x - pts[1].x).powi(2) + (pts[2].y - pts[1].y).powi(2)).sqrt();
    let total = l1 + l2;
    let drawn = p * total;
    let stroke = Stroke::new(3.0, super::palette::SUCCESS);
    let origin = rect.left_top();
    let sz = rect.size();
    let map = |pt: Pos2| -> Pos2 { origin + Vec2::new(pt.x * sz.x, pt.y * sz.y) };
    if drawn >= l1 {
        painter.line_segment([map(pts[0]), map(pts[1])], stroke);
        let rem = drawn - l1;
        if rem > 0.0 {
            let f = rem / l2;
            let mid = map(Pos2::new(
                pts[1].x + (pts[2].x - pts[1].x) * f,
                pts[1].y + (pts[2].y - pts[1].y) * f,
            ));
            painter.line_segment([map(pts[1]), mid], stroke);
        }
    } else {
        let f = drawn / l1;
        let mid = map(Pos2::new(
            pts[0].x + (pts[1].x - pts[0].x) * f,
            pts[0].y + (pts[1].y - pts[0].y) * f,
        ));
        painter.line_segment([map(pts[0]), mid], stroke);
    }
}

/// 渐变文字（每字符独立取色）。
pub fn gradient_text(ui: &mut Ui, text: &str, size: f32, color_fn: impl Fn(f32) -> Color32) -> Response {
    let mut job = egui::text::LayoutJob::default();
    let n = text.chars().count().max(1);
    for (i, ch) in text.chars().enumerate() {
        let t = i as f32 / n as f32;
        job.append(
            &ch.to_string(),
            0.0,
            egui::text::TextFormat::simple(egui::FontId::proportional(size), color_fn(t)),
        );
    }
    ui.add(egui::Label::new(egui::WidgetText::LayoutJob(Arc::new(job))))
}

/// 背景光晕：扇形三角网格顶点色（近似 blur(80px) 的径向辉光）。
pub fn radial_glow(painter: &Painter, center: Pos2, radius: f32, color: Color32, alpha: f32) {
    let mut mesh = Mesh::default();
    let v0 = mesh.vertices.len() as u32;
    mesh.colored_vertex(center, color.gamma_multiply(alpha));
    let segs = 48;
    let mut ring = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let a = i as f32 / segs as f32 * std::f32::consts::TAU;
        let p = center + Vec2::new(a.cos(), a.sin()) * radius;
        let idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(p, Color32::TRANSPARENT);
        ring.push(idx);
    }
    for i in 0..segs {
        mesh.add_triangle(v0, ring[i], ring[i + 1]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 圆角矩形轮廓顶点（每角 6 段弧）。
fn rounded_outline(rect: Rect, corner: f32, segs: usize) -> Vec<Pos2> {
    let l = rect.left();
    let t = rect.top();
    let r = rect.right();
    let b = rect.bottom();
    let pi = std::f32::consts::PI;
    let arcs = [
        (Pos2::new(l + corner, t + corner), pi, pi * 1.5),          // 左上
        (Pos2::new(r - corner, t + corner), pi * 1.5, pi * 2.0),    // 右上
        (Pos2::new(r - corner, b - corner), 0.0, pi * 0.5),        // 右下
        (Pos2::new(l + corner, b - corner), pi * 0.5, pi),         // 左下
    ];
    let mut pts = Vec::with_capacity(arcs.len() * (segs + 1));
    for (center, a0, a1) in arcs {
        for i in 0..=segs {
            let a = a0 + (a1 - a0) * i as f32 / segs as f32;
            pts.push(Pos2::new(
                center.x + corner * a.cos(),
                center.y + corner * a.sin(),
            ));
        }
    }
    pts
}

/// 圆角矩形 + 顶点色线性渐变（中心扇形三角化，GPU 插值 → 完全光滑连续）。
/// `color_at` 按像素位置取色；线性渐变在三角形上为精确重构，无分段感。
pub fn gradient_rect(painter: &Painter, rect: Rect, corner: f32, color_at: impl Fn(Pos2) -> Color32) {
    let outline = rounded_outline(rect, corner, 6);
    let c = rect.center();
    let mut mesh = Mesh::default();
    let ci = mesh.vertices.len() as u32;
    mesh.colored_vertex(c, color_at(c));
    let mut idxs = Vec::with_capacity(outline.len());
    for p in &outline {
        let idx = mesh.vertices.len() as u32;
        mesh.colored_vertex(*p, color_at(*p));
        idxs.push(idx);
    }
    let n = outline.len();
    for i in 0..n {
        mesh.add_triangle(ci, idxs[i], idxs[(i + 1) % n]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 线性进度条（6px 高、圆角 3、一体渐变 + 1.5s 高光扫过）。
pub fn linear_progress(painter: &Painter, rect: Rect, percent: f32, palette: &Palette, shine_t: f64, fill_visible: bool) {
    painter.rect_filled(rect, CornerRadius::same(3), palette.border());
    if !fill_visible {
        return;
    }
    let p = percent.clamp(0.0, 1.0);
    if p <= 0.001 {
        return;
    }
    let fill_w = rect.width() * p;
    let fill = Rect::from_min_size(rect.left_top(), Vec2::new(fill_w, rect.height()));
    // 一体光滑渐变（Mesh 顶点色，GPU 插值无分段）
    gradient_rect(painter, fill, 3.0, |pos| {
        let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        Palette::linear_gradient(t)
    });
    // 高光扫过（1.5s 周期）
    let phase = ((shine_t % 1.5) as f32) / 1.5;
    let shine_w = rect.width() * 0.5;
    let shine_x = rect.left() + (rect.width() + shine_w) * phase - shine_w;
    let shine = Rect::from_min_size(Pos2::new(shine_x, rect.top()), Vec2::new(shine_w, rect.height()));
    let inter = shine.intersect(fill);
    if inter.width() > 1.0 {
        let mut m = Mesh::default();
        let a = inter.left_top();
        let b = inter.right_top();
        let c = inter.right_bottom();
        let d = inter.left_bottom();
        let hi = Color32::from_rgba_unmultiplied(255, 255, 255, 70);
        let lo = Color32::TRANSPARENT;
        let va = m.vertices.len() as u32;
        m.colored_vertex(a, lo);
        let vb = m.vertices.len() as u32;
        m.colored_vertex(b, hi);
        let vc = m.vertices.len() as u32;
        m.colored_vertex(c, hi);
        let vd = m.vertices.len() as u32;
        m.colored_vertex(d, lo);
        m.add_triangle(va, vb, vc);
        m.add_triangle(va, vc, vd);
        painter.add(egui::Shape::mesh(m));
    }
}

