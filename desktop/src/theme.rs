//! Colors, fonts and icons, matching the website.
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Stroke, Vec2, epaint::{Mesh, Vertex, WHITE_UV}, pos2, vec2};
use std::sync::{Arc, OnceLock};

pub const DEEP: Color32 = Color32::from_rgb(0x0f, 0x0f, 0x10);
pub const SURFACE: Color32 = Color32::from_rgb(0x14, 0x14, 0x15);
pub const RAISED: Color32 = Color32::from_rgb(0x19, 0x19, 0x1b);
pub const HOVER: Color32 = Color32::from_rgb(0x23, 0x23, 0x25);
pub const LINE: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2b);
pub const TEXT: Color32 = Color32::from_rgb(0xed, 0xed, 0xed);
pub const TEXT_2: Color32 = Color32::from_rgb(0xa1, 0xa1, 0xa6);
pub const TEXT_3: Color32 = Color32::from_rgb(0x8b, 0x8b, 0x91);
pub const ACCENT: Color32 = Color32::from_rgb(0xf0, 0xa8, 0x3c);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xf6, 0xbb, 0x60);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x1c, 0x14, 0x05);
pub const GOOD: Color32 = Color32::from_rgb(0x4c, 0xc3, 0x8a);
pub const BAD: Color32 = Color32::from_rgb(0xef, 0x6a, 0x6e);
pub const PAPER: Color32 = Color32::from_rgb(0xe6, 0xe3, 0xd8);
pub const PAPER_LINE: Color32 = Color32::from_rgb(0xbd, 0xb9, 0xab);
pub const INK: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1a);
pub const INK_2: Color32 = Color32::from_rgb(0x57, 0x54, 0x4a);
pub const INK_BAD: Color32 = Color32::from_rgb(0xa3, 0x16, 0x1b);

pub const ALT_GROUND: Color32 = Color32::from_rgb(0x85, 0x85, 0x8b);
pub const ALT_LOW: Color32 = Color32::from_rgb(0x3f, 0xa5, 0x8f);
pub const ALT_MID: Color32 = Color32::from_rgb(0x58, 0xb7, 0xc4);
pub const ALT_HIGH: Color32 = Color32::from_rgb(0x9c, 0xcb, 0xe8);
pub const ALT_CRUISE: Color32 = Color32::from_rgb(0xed, 0xf4, 0xfb);

pub fn sans(size: f32) -> FontId { FontId::new(size, FontFamily::Proportional) }
pub fn medium(size: f32) -> FontId { FontId::new(size, FontFamily::Name("medium".into())) }
pub fn mono(size: f32) -> FontId { FontId::new(size, FontFamily::Monospace) }
pub fn mono_medium(size: f32) -> FontId { FontId::new(size, FontFamily::Name("mono-medium".into())) }

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    let files: [(&str, &'static [u8], FontFamily); 4] = [
        ("sans", include_bytes!("../assets/IBMPlexSans-Regular.ttf"), FontFamily::Proportional),
        ("sans-medium", include_bytes!("../assets/IBMPlexSans-Medium.ttf"), FontFamily::Name("medium".into())),
        ("mono", include_bytes!("../assets/IBMPlexMono-Regular.ttf"), FontFamily::Monospace),
        ("mono-medium", include_bytes!("../assets/IBMPlexMono-Medium.ttf"), FontFamily::Name("mono-medium".into())),
    ];
    for (name, bytes, family) in files {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        // Regular Plex Sans covers symbols the other cuts may lack.
        fonts.families.insert(family, if name == "sans" { vec!["sans".into()] } else { vec![name.into(), "sans".into()] });
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = Vec2::ZERO;
        style.interaction.selectable_labels = false;
        let visuals = &mut style.visuals;
        visuals.panel_fill = SURFACE;
        visuals.window_fill = SURFACE;
        visuals.window_stroke = Stroke::new(1.0, LINE);
        visuals.window_corner_radius = 12.into();
        visuals.extreme_bg_color = DEEP;
        visuals.override_text_color = Some(TEXT);
        visuals.selection.bg_fill = Color32::from_rgb(0x5a, 0x42, 0x1e);
        visuals.selection.stroke = Stroke::new(1.0, TEXT);
        visuals.hyperlink_color = TEXT;
    });
}

/// The plane outline from the website's icon, centered on the origin in a 24-unit box.
fn plane() -> &'static (Vec<Vec2>, Vec<u32>) {
    static PLANE: OnceLock<(Vec<Vec2>, Vec<u32>)> = OnceLock::new();
    PLANE.get_or_init(|| {
        let mut points = vec![(12.0, 2.0), (12.65, 2.25), (13.2, 3.2), (13.5, 5.0)];
        points.extend([(13.5, 9.2), (21.5, 14.0), (21.5, 16.0), (13.5, 13.6), (13.5, 18.2), (16.0, 20.1), (16.0, 22.0), (12.0, 20.9)]);
        points.extend([(8.0, 22.0), (8.0, 20.1), (10.5, 18.2), (10.5, 13.6), (2.5, 16.0), (2.5, 14.0), (10.5, 9.2)]);
        points.extend([(10.5, 5.0), (10.8, 3.2), (11.35, 2.25)]);
        let flat: Vec<f64> = points.iter().flat_map(|(x, y)| [*x, *y]).collect();
        let indices = earcutr::earcut(&flat, &[], 2).unwrap_or_default().into_iter().map(|index| index as u32).collect();
        (points.into_iter().map(|(x, y)| vec2(x as f32 - 12.0, y as f32 - 12.0)).collect(), indices)
    })
}

pub fn paint_plane(painter: &Painter, center: Pos2, size: f32, heading: f64, fill: Color32, outline: Stroke) {
    let (points, indices) = plane();
    let (sin, cos) = (heading.to_radians() as f32).sin_cos();
    let placed: Vec<Pos2> = points.iter().map(|p| center + vec2(p.x * cos - p.y * sin, p.x * sin + p.y * cos) * (size / 24.0)).collect();
    if outline.width > 0.0 { painter.add(egui::Shape::closed_line(placed.clone(), outline)); }
    painter.add(egui::Shape::mesh(Mesh {
        indices: indices.clone(),
        vertices: placed.into_iter().map(|pos| Vertex { pos, uv: WHITE_UV, color: fill }).collect(),
        ..Default::default()
    }));
}

#[derive(Clone, Copy)]
pub enum Icon { Search, Close, Plus, Minus, Copy, Locate, Home, Settings, Info }

/// Lucide-style icons drawn as strokes in an 18 px box.
pub fn paint_icon(painter: &Painter, center: Pos2, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    let at = |x: f32, y: f32| center + vec2(x - 12.0, y - 12.0) * 0.75;
    let line = |a: (f32, f32), b: (f32, f32)| { painter.line_segment([at(a.0, a.1), at(b.0, b.1)], stroke); };
    match icon {
        Icon::Search => { painter.circle_stroke(at(11.0, 11.0), 6.0, stroke); line((16.65, 16.65), (21.0, 21.0)); }
        Icon::Close => { line((6.0, 6.0), (18.0, 18.0)); line((18.0, 6.0), (6.0, 18.0)); }
        Icon::Plus => { line((5.0, 12.0), (19.0, 12.0)); line((12.0, 5.0), (12.0, 19.0)); }
        Icon::Minus => line((5.0, 12.0), (19.0, 12.0)),
        Icon::Copy => {
            painter.rect_stroke(egui::Rect::from_two_pos(at(9.0, 9.0), at(21.0, 21.0)), 2.0, stroke, egui::StrokeKind::Middle);
            painter.line(vec![at(5.5, 15.0), at(3.0, 14.0), at(3.0, 3.0), at(14.0, 3.0), at(15.0, 5.5)], stroke);
        }
        Icon::Locate => {
            for radius in [5.25, 2.25] { painter.circle_stroke(center, radius, stroke); }
            for (a, b) in [((12.0, 2.0), (12.0, 5.0)), ((12.0, 19.0), (12.0, 22.0)), ((2.0, 12.0), (5.0, 12.0)), ((19.0, 12.0), (22.0, 12.0))] { line(a, b); }
        }
        Icon::Home => {
            painter.add(egui::Shape::closed_line(vec![at(3.0, 10.0), at(12.0, 3.0), at(21.0, 10.0), at(21.0, 21.0), at(3.0, 21.0)], stroke));
            painter.line(vec![at(9.0, 21.0), at(9.0, 13.0), at(15.0, 13.0), at(15.0, 21.0)], stroke);
        }
        Icon::Settings => {
            line((11.0, 7.0), (20.0, 7.0));
            line((5.0, 17.0), (14.0, 17.0));
            for (x, y) in [(17.0, 17.0), (7.0, 7.0)] { painter.circle_stroke(at(x, y), 2.25, stroke); }
        }
        Icon::Info => { painter.circle_stroke(center, 7.0, stroke); line((12.0, 11.5), (12.0, 16.0)); painter.circle_filled(pos2(center.x, at(0.0, 8.3).y), 0.9, color); }
    }
}
