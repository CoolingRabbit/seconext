use std::path::PathBuf;

use tiny_skia::{
    Color, LinearGradient, Paint, PathBuilder, Pixmap, Point, RadialGradient, SpreadMode,
    Transform,
};

fn rgba(hex: u32, alpha: f32) -> Color {
    let r = ((hex >> 16) & 0xFF) as u8;
    let g = ((hex >> 8) & 0xFF) as u8;
    let b = (hex & 0xFF) as u8;
    Color::from_rgba8(r, g, b, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> tiny_skia::Path {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = 0.5522848 * r;
    let (x0, x1, x2, x3) = (x, x + r, x + w - r, x + w);
    let (y0, y1, y2, y3) = (y, y + r, y + h - r, y + h);
    let mut b = PathBuilder::new();
    b.move_to(x1, y0);
    b.line_to(x2, y0);
    b.cubic_to(x2 + k, y0, x3, y1 - k, x3, y1);
    b.line_to(x3, y2);
    b.cubic_to(x3, y2 + k, x2 + k, y3, x2, y3);
    b.line_to(x1, y3);
    b.cubic_to(x1 - k, y3, x0, y2 + k, x0, y2);
    b.line_to(x0, y1);
    b.cubic_to(x0, y1 - k, x1 - k, y0, x1, y0);
    b.close();
    b.finish().expect("rounded rect path")
}

fn arch_path() -> tiny_skia::Path {
    // 屏幕坐标（左上原点）下的对称拱门：左竖边 -> 半圆顶 -> 右竖边
    let k = 0.5522848 * 198.0;
    let mut b = PathBuilder::new();
    b.move_to(314.0, 734.0);
    b.line_to(314.0, 490.0);
    b.cubic_to(314.0, 490.0 - k, 512.0 - k, 292.0, 512.0, 292.0);
    b.cubic_to(512.0 + k, 292.0, 710.0, 490.0 - k, 710.0, 490.0);
    b.line_to(710.0, 734.0);
    b.finish().expect("arch path")
}

fn render_png(size: u32, out: &std::path::Path) {
    let mut pixmap = Pixmap::new(size, size).expect("create pixmap");
    let scale = size as f32 / 1024.0;
    let ts = Transform::from_scale(scale, scale);

    let mut tile_paint = Paint::default();
    let grad = LinearGradient::new(
        Point::from_xy(220.0 * scale, 96.0 * scale),
        Point::from_xy(824.0 * scale, 928.0 * scale),
        vec![
            tiny_skia::GradientStop::new(0.0, rgba(0x1C2D4D, 1.0)),
            tiny_skia::GradientStop::new(0.55, rgba(0x121E36, 1.0)),
            tiny_skia::GradientStop::new(1.0, rgba(0x0B1324, 1.0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    )
    .expect("linear gradient");
    tile_paint.shader = grad;
    tile_paint.anti_alias = true;

    let tile = rounded_rect_path(96.0, 96.0, 832.0, 832.0, 196.0);
    let tile_scaled = tile.transform(ts).expect("scale tile");
    pixmap.fill_path(&tile_scaled, &tile_paint, tiny_skia::FillRule::Winding, Transform::identity(), None);

    let mut glow_paint = Paint::default();
    glow_paint.anti_alias = true;
    if let Some(glow) = RadialGradient::new(
        Point::from_xy(512.0 * scale, 424.0 * scale),
        Point::from_xy(512.0 * scale, 424.0 * scale),
        470.0 * scale,
        vec![
            tiny_skia::GradientStop::new(0.0, rgba(0x22D3EE, 0.26)),
            tiny_skia::GradientStop::new(0.5, rgba(0x2DD4BF, 0.08)),
            tiny_skia::GradientStop::new(1.0, rgba(0x0B1324, 0.0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        glow_paint.shader = glow;
        // 用 tile 蒙版限制光晕只在圆角底板内部显示：直接重绘 tile 形状路径填充径向渐变
        pixmap.fill_path(&tile_scaled, &glow_paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
    }

    // 拱门柔和暗色底影 + 白色描边
    let arch = arch_path();
    let arch_scaled = arch.transform(ts).expect("scale arch");
    let mut shadow_paint = Paint::default();
    shadow_paint.set_color(rgba(0x000000, 0.22));
    shadow_paint.anti_alias = true;
    let mut shadow_stroke = tiny_skia::Stroke::default();
    shadow_stroke.width = 106.0 * scale;
    shadow_stroke.line_cap = tiny_skia::LineCap::Round;
    shadow_stroke.line_join = tiny_skia::LineJoin::Round;
    let shadow_shift = Transform::from_translate(0.0, 10.0 * scale);
    pixmap.stroke_path(&arch_scaled, &shadow_paint, &shadow_stroke, shadow_shift, None);

    let mut arch_paint = Paint::default();
    arch_paint.set_color(rgba(0xF5F8FF, 1.0));
    arch_paint.anti_alias = true;
    let mut arch_stroke = tiny_skia::Stroke::default();
    arch_stroke.width = 88.0 * scale;
    arch_stroke.line_cap = tiny_skia::LineCap::Round;
    arch_stroke.line_join = tiny_skia::LineJoin::Round;
    pixmap.stroke_path(&arch_scaled, &arch_paint, &arch_stroke, Transform::identity(), None);

    // 中央青绿渐变胶囊
    let pill = rounded_rect_path(466.0, 468.0, 92.0, 294.0, 46.0).transform(ts).expect("scale pill");
    let mut pill_paint = Paint::default();
    pill_paint.anti_alias = true;
    if let Some(pg) = LinearGradient::new(
        Point::from_xy(512.0 * scale, 468.0 * scale),
        Point::from_xy(512.0 * scale, 762.0 * scale),
        vec![
            tiny_skia::GradientStop::new(0.0, rgba(0x67E8F9, 1.0)),
            tiny_skia::GradientStop::new(1.0, rgba(0x2DD4BF, 1.0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        pill_paint.shader = pg;
    }
    pixmap.fill_path(&pill, &pill_paint, tiny_skia::FillRule::Winding, Transform::identity(), None);

    let rim = rounded_rect_path(97.5, 97.5, 829.0, 829.0, 194.5).transform(ts).expect("scale rim");
    let mut rim_paint = Paint::default();
    rim_paint.set_color(rgba(0xFFFFFF, 0.12));
    rim_paint.anti_alias = true;
    let mut rim_stroke = tiny_skia::Stroke::default();
    rim_stroke.width = 3.0 * scale;
    pixmap.stroke_path(&rim, &rim_paint, &rim_stroke, Transform::identity(), None);

    pixmap.save_png(out).expect("save png");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out_dir = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("build/AppIcon.iconset"));
    std::fs::create_dir_all(&out_dir).expect("create iconset dir");

    let mapping: [(u32, &str); 10] = [
        (16, "icon_16x16.png"), (32, "icon_16x16@2x.png"),
        (32, "icon_32x32.png"), (64, "icon_32x32@2x.png"),
        (128, "icon_128x128.png"), (256, "icon_128x128@2x.png"),
        (256, "icon_256x256.png"), (512, "icon_256x256@2x.png"),
        (512, "icon_512x512.png"), (1024, "icon_512x512@2x.png"),
    ];
    for (size, name) in mapping {
        render_png(size, &out_dir.join(name));
    }
    let preview = PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "build/icon-preview.png".into()));
    render_png(1024, &preview);
    println!("iconset generated by pure Rust tool at {}", out_dir.display());
}
