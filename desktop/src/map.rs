//! The map view: pan, zoom, tiles, place names, airport pins and flights between places.
use crate::airports::{Airports, NAME_ZOOM};
use crate::theme;
use crate::tiles::{Id, MAX_ZOOM, Place, Tile, Tiles};
use egui::{Align, Align2, Color32, Galley, Painter, Pos2, Rect, Shape, Stroke, Vec2, epaint::{Mesh, Vertex, WHITE_UV}, pos2, text::LayoutJob, vec2};
use std::sync::Arc;
use std::time::Instant;

const LAND: Color32 = Color32::from_rgb(0x1d, 0x1e, 0x21);
const HALO: Color32 = Color32::from_rgb(0x14, 0x15, 0x17);
const PLACE: Color32 = Color32::from_rgb(0x96, 0x96, 0x9c);
const PIN: Color32 = Color32::from_rgb(0xd6, 0xd6, 0xda);
const FLIGHT_SECONDS: f64 = 0.85;
/// Zoom levels count like the website's: the whole world is 512 px wide at zoom 0.
const WORLD: f64 = 512.0;
const MAX_VIEW_ZOOM: f64 = 15.0;

/// A place on the Web Mercator square, 0 to 1 in both directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct World { pub x: f64, pub y: f64 }

impl World {
    pub fn new(lat: f64, lon: f64) -> Self {
        let lat = lat.clamp(-85.051_128, 85.051_128).to_radians();
        Self { x: lon / 360.0 + 0.5, y: 0.5 - lat.tan().asinh() / std::f64::consts::TAU }
    }
    pub fn lat_lon(self) -> (f64, f64) {
        let lat = ((0.5 - self.y) * std::f64::consts::TAU).sinh().atan().to_degrees();
        (lat, (self.x.rem_euclid(1.0) - 0.5) * 360.0)
    }
}

/// Zooms out and back in along long moves (van Wijk and Nuij), as MapLibre's flyTo does.
struct Flight { start: Instant, from: World, to: World, zoom: f64, length: f64, k: f64, r0: f64, distance: f64, width: f64 }

const RHO: f64 = 1.42;

impl Flight {
    fn new(from: World, zoom: f64, mut to: World, end_zoom: f64, width: f64) -> Self {
        to.x = from.x + (to.x - from.x) - (to.x - from.x).round();
        let end_width = width / (end_zoom - zoom).exp2();
        let distance = (to.x - from.x).hypot(to.y - from.y) * WORLD * zoom.exp2();
        let r = |descent: bool| {
            let (sign, w) = if descent { (-1.0, end_width) } else { (1.0, width) };
            let b = (end_width.powi(2) - width.powi(2) + sign * RHO.powi(4) * distance.powi(2)) / (2.0 * w * RHO.powi(2) * distance);
            ((b * b + 1.0).sqrt() - b).ln()
        };
        let mut flight = Self { start: Instant::now(), from, to, zoom, length: 0.0, k: 0.0, r0: 0.0, distance, width };
        flight.length = if distance > 1.0 { flight.r0 = r(false); (r(true) - flight.r0) / RHO } else { f64::NAN };
        if !flight.length.is_finite() {
            flight.k = if end_width < width { -1.0 } else { 1.0 };
            flight.length = (end_width / width).ln().abs() / RHO;
        }
        flight
    }
    fn at(&self, time: f64) -> (World, f64) {
        let s = time * self.length;
        let (scale, along) = if self.k != 0.0 { ((self.k * RHO * s).exp(), time) } else {
            let scale = self.r0.cosh() / (self.r0 + RHO * s).cosh();
            (scale, self.width * ((self.r0.cosh() * (self.r0 + RHO * s).tanh() - self.r0.sinh()) / RHO.powi(2)) / self.distance)
        };
        (World { x: self.from.x + (self.to.x - self.from.x) * along, y: self.from.y + (self.to.y - self.from.y) * along }, self.zoom - scale.log2())
    }
}

pub struct MapView {
    pub tiles: Tiles,
    airports: Airports,
    pub center: World,
    pub zoom: f64,
    pub reduced_motion: bool,
    /// Set when a side panel opens or closes, so the map does not jump sideways.
    pub hold_left: bool,
    rect: Rect,
    flight: Option<Flight>,
    /// The view when last painted, to notice moves made between frames too.
    painted: (World, f64),
}

impl MapView {
    pub fn new(tiles: Tiles, airports: Airports, reduced_motion: bool) -> Self {
        Self { tiles, airports, center: World::new(50.5, 6.0), zoom: 4.6, reduced_motion, hold_left: false, rect: Rect::NOTHING, flight: None, painted: (World::new(50.5, 6.0), 4.6) }
    }

    fn size(&self) -> f64 { WORLD * self.zoom.exp2() }

    pub fn screen(&self, world: World) -> Pos2 {
        let dx = world.x - self.center.x;
        self.rect.center() + vec2(((dx - dx.round()) * self.size()) as f32, ((world.y - self.center.y) * self.size()) as f32)
    }

    pub fn is_flying(&self) -> bool { self.flight.is_some() }

    pub fn fly_to(&mut self, to: World, zoom: f64) {
        let zoom = zoom.clamp(self.min_zoom(), MAX_VIEW_ZOOM);
        if self.reduced_motion || !self.rect.is_positive() {
            (self.center, self.zoom, self.flight) = (to, zoom, None);
        } else {
            self.flight = Some(Flight::new(self.center, self.zoom, to, zoom, f64::from(self.rect.size().max_elem())));
        }
    }

    pub fn zoom_by(&mut self, steps: f64) {
        let from = self.flight.as_ref().map_or(self.zoom, |flight| flight.at(1.0).1);
        self.fly_to(self.center, (from + steps).round());
    }

    pub fn pan_by(&mut self, offset: Vec2) {
        self.flight = None;
        let size = self.size();
        self.center.x += f64::from(offset.x) / size;
        self.center.y += f64::from(offset.y) / size;
    }

    /// The world never gets smaller than the window, so nothing is drawn twice.
    fn min_zoom(&self) -> f64 {
        if self.rect.is_positive() { (f64::from(self.rect.size().max_elem()) / WORLD).log2().max(1.0) } else { 1.0 }
    }

    fn clamp(&mut self) {
        self.zoom = self.zoom.clamp(self.min_zoom(), MAX_VIEW_ZOOM);
        let half = (f64::from(self.rect.height()) / 2.0 / self.size()).min(0.5);
        self.center.y = self.center.y.clamp(half, 1.0 - half);
        self.center.x = self.center.x.rem_euclid(1.0);
    }

    /// Handles input and paints the map. Returns the response and whether the view changed.
    pub fn show(&mut self, ui: &mut egui::Ui) -> (egui::Response, bool) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        if self.hold_left && self.rect.is_positive() && self.rect.width() != rect.width() {
            // A panel opening shows the same places, so it does not count as a move.
            let shift = f64::from(rect.center().x - self.rect.center().x) / self.size();
            self.center.x += shift;
            self.painted.0.x += shift;
            self.hold_left = false;
        }
        self.rect = rect;

        if response.dragged() { self.pan_by(-response.drag_delta()); }
        if response.contains_pointer() && let Some(pointer) = ui.input(|input| input.pointer.hover_pos()) {
            let steps = ui.input(|input| f64::from(input.smooth_scroll_delta().y) / 160.0 + f64::from(input.zoom_delta()).log2());
            if steps != 0.0 { self.zoom_at(pointer, self.zoom + steps); }
            if response.double_clicked() { self.zoom_at(pointer, self.zoom + 1.0); }
        }
        if let Some(flight) = &self.flight {
            let time = flight.start.elapsed().as_secs_f64() / FLIGHT_SECONDS;
            let eased = 1.0 - (1.0 - time.min(1.0)).powi(3);
            (self.center, self.zoom) = flight.at(eased);
            if time >= 1.0 { self.flight = None; }
            ui.ctx().request_repaint();
        }
        self.clamp();
        self.paint(&ui.painter_at(rect));
        let before = std::mem::replace(&mut self.painted, (self.center, self.zoom));
        (response, before != self.painted)
    }

    fn zoom_at(&mut self, pointer: Pos2, zoom: f64) {
        self.flight = None;
        let zoom = zoom.clamp(self.min_zoom(), MAX_VIEW_ZOOM);
        let offset = pointer - self.rect.center();
        let shift = 1.0 / self.size() - 1.0 / (WORLD * zoom.exp2());
        self.center.x += f64::from(offset.x) * shift;
        self.center.y += f64::from(offset.y) * shift;
        self.zoom = zoom;
    }

    fn paint(&mut self, painter: &Painter) {
        painter.rect_filled(self.rect, 0.0, LAND);
        self.tiles.begin_frame();
        let z = (self.zoom.floor() as u8).min(MAX_ZOOM);
        let count = 1i64 << z;
        let edge = self.size() / count as f64;
        let origin = |x: i64, y: i64| self.rect.center() + vec2(((x as f64 / count as f64 - self.center.x) * self.size()) as f32, ((y as f64 / count as f64 - self.center.y) * self.size()) as f32);
        let half = self.rect.size() / 2.0;
        let range = |center: f64, half: f32| {
            let (middle, reach) = (center * count as f64, f64::from(half) / edge);
            (middle - reach).floor() as i64..=(middle + reach).floor() as i64
        };
        let mut visible: Vec<(Id, Rect)> = Vec::new();
        for y in range(self.center.y, half.y).filter(|y| (0..count).contains(y)) {
            for x in range(self.center.x, half.x) {
                let id = Id { z, x: x.rem_euclid(count) as u32, y: y as u32 };
                visible.push((id, Rect::from_min_max(origin(x, y), origin(x + 1, y + 1))));
            }
        }
        visible.sort_by(|a, b| {
            let far = |rect: &Rect| rect.center().distance_sq(self.rect.center());
            far(&b.1).total_cmp(&far(&a.1))
        });

        let mut missing = Vec::new();
        let mut drawn: Vec<(Arc<Tile>, Rect, Rect)> = Vec::new();
        for (id, rect) in visible {
            if let Some(tile) = self.tiles.get(id) { drawn.push((tile, rect, rect)); continue; }
            missing.push(id);
            // Until the tile arrives, enlarge a coarser one or shrink the four finer ones.
            let coarser = (1..=id.z).find_map(|up| {
                let tile = self.tiles.get(Id { z: id.z - up, x: id.x >> up, y: id.y >> up })?;
                let scale = (1u32 << up) as f32;
                let inside = vec2((id.x & ((1 << up) - 1)) as f32, (id.y & ((1 << up) - 1)) as f32);
                Some((tile, Rect::from_min_size(rect.min - inside * rect.size(), rect.size() * scale), rect))
            });
            if let Some(found) = coarser { drawn.push(found); continue; }
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                if let Some(tile) = self.tiles.get(Id { z: id.z + 1, x: id.x * 2 + dx, y: id.y * 2 + dy }) {
                    let part = Rect::from_min_size(rect.min + vec2(dx as f32, dy as f32) * rect.size() / 2.0, rect.size() / 2.0);
                    drawn.push((tile, part, part));
                }
            }
        }
        self.tiles.request(missing);

        for (tile, full, clip) in &drawn { paint_tile(painter, tile, *full, *clip); }
        // Airport names claim their space first, so a place name never hides one.
        let (pins, names) = self.airport_labels(painter);
        self.paint_labels(painter, &drawn, names.iter().map(|(at, galley)| galley.rect.translate(at.to_vec2())).collect());
        for (tip, scale) in pins { paint_pin(painter, tip, scale); }
        for (at, galley) in names { paint_text(painter, at, galley, theme::DEEP, PIN); }
    }

    /// Every pin in view, and the names that fit without covering each other.
    fn airport_labels(&self, painter: &Painter) -> (Vec<(Pos2, f32)>, Vec<(Pos2, Arc<Galley>)>) {
        let (mut pins, mut names, mut taken) = (Vec::new(), Vec::new(), Vec::<Rect>::new());
        let near = self.rect.expand2(vec2(70.0, 30.0));
        for airport in self.airports.visible(self.zoom) {
            let tip = self.screen(airport.at);
            if !near.contains(tip) { continue; }
            pins.push((tip, if airport.size == 2 { 0.75 } else { 1.0 }));
            let text = if self.zoom >= NAME_ZOOM { format!("{}\n{}", airport.code, airport.name) } else { airport.code.clone() };
            let mut job = LayoutJob::simple(text, theme::sans(11.0), PIN, 132.0);
            job.halign = Align::Center;
            let (at, galley) = (tip + vec2(0.0, 2.0), painter.layout_job(job));
            let area = galley.rect.translate(at.to_vec2()).expand(2.0);
            if taken.iter().any(|other| other.intersects(area)) { continue; }
            taken.push(area);
            names.push((at, galley));
        }
        (pins, names)
    }

    fn paint_labels(&self, painter: &Painter, drawn: &[(Arc<Tile>, Rect, Rect)], mut taken: Vec<Rect>) {
        let zoom = self.zoom;
        let mut labels: Vec<_> = drawn.iter().flat_map(|(tile, full, clip)| {
            tile.labels.iter().map(move |label| (label, full.min + vec2(label.at[0], label.at[1]) * full.size(), *clip))
        }).filter(|(label, at, clip)| {
            let wanted = match label.place {
                Place::Country => zoom < 8.0 && label.rank as f64 <= zoom + 1.0,
                Place::City => label.rank as f64 <= zoom * 1.3 - 1.0,
                Place::State => (4.5..8.0).contains(&zoom),
                Place::Town => zoom >= 8.0,
                Place::Village => zoom >= 10.5,
            };
            wanted && clip.contains(*at) && self.rect.contains(*at)
        }).map(|(label, at, _)| (label, at)).collect();
        labels.sort_by(|(a, _), (b, _)| (a.place, a.rank, &a.name).cmp(&(b.place, b.rank, &b.name)));

        for (label, at) in labels {
            let (size, color) = match label.place {
                Place::Country => (13.0, PLACE),
                Place::City => (if label.rank <= 4 { 13.0 } else { 12.0 }, PLACE),
                _ => (11.0, PLACE.gamma_multiply(0.8)),
            };
            let galley = painter.layout(label.name.clone(), theme::sans(size), color, 120.0);
            let rect = Align2::CENTER_CENTER.anchor_size(at, galley.size());
            let area = rect.expand2(vec2(10.0, 6.0));
            if taken.iter().any(|other| other.intersects(area)) { continue; }
            paint_text(painter, rect.min, galley, HALO, color);
            taken.push(area);
        }
    }
}

/// Text with a dark edge, so it stays readable over the map.
fn paint_text(painter: &Painter, at: Pos2, galley: Arc<Galley>, halo: Color32, color: Color32) {
    for offset in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] {
        painter.galley_with_override_text_color(at + offset, galley.clone(), halo);
    }
    painter.galley(at, galley, color);
}

/// The website's airport pin. Its tip marks the airport.
fn paint_pin(painter: &Painter, tip: Pos2, scale: f32) {
    let center = tip - vec2(0.0, 11.0 * scale);
    let mut points: Vec<Pos2> = (0..=16).map(|step| center + Vec2::angled(std::f32::consts::PI * (0.85 + 1.3 * step as f32 / 16.0)) * 6.0 * scale).collect();
    points.push(tip);
    painter.add(Shape::closed_line(points.clone(), Stroke::new(2.0 * scale, theme::DEEP)));
    painter.add(Shape::convex_polygon(points, PIN, Stroke::NONE));
    painter.circle_filled(center, 2.25 * scale, theme::DEEP);
}

fn paint_tile(painter: &Painter, tile: &Tile, full: Rect, clip: Rect) {
    // Whole pixels, so neighboring tiles meet without a seam or an overlap.
    let clip = Rect::from_min_max(clip.min.round(), clip.max.round()).intersect(painter.clip_rect());
    if !clip.is_positive() { return; }
    let painter = painter.with_clip_rect(clip);
    let place = |point: [f32; 2]| pos2(full.min.x + point[0] * full.width(), full.min.y + point[1] * full.height());
    let near = clip.expand(8.0);
    painter.add(egui::Shape::mesh(Mesh {
        indices: tile.indices.clone(),
        vertices: tile.vertices.iter().map(|(point, color)| Vertex { pos: place(*point), uv: WHITE_UV, color: *color }).collect(),
        ..Default::default()
    }));
    let mut lines = Mesh::default();
    for stroke in &tile.strokes {
        let (a, b) = (place(stroke.from), place(stroke.to));
        if !near.intersects(Rect::from_two_pos(a, b)) || a == b { continue; }
        let along = (b - a).normalized() * stroke.width / 2.0;
        let side = along.rot90();
        let base = lines.vertices.len() as u32;
        // Extending both ends by half the width closes the gaps at bends.
        for pos in [a - along + side, a - along - side, b + along - side, b + along + side] { lines.vertices.push(Vertex { pos, uv: WHITE_UV, color: stroke.color }); }
        lines.indices.extend([0, 1, 2, 0, 2, 3].map(|index| base + index));
    }
    painter.add(egui::Shape::mesh(lines));
}

/// Search radius in nautical miles, wide enough for the view without asking for more than the service allows.
pub fn radius(zoom: f64) -> u32 {
    match zoom { z if z < 3.0 => 250, z if z < 5.0 => 220, z if z < 7.0 => 160, z if z < 9.0 => 90, _ => 45 }
}

pub fn ring(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    painter.circle_stroke(center, radius, Stroke::new(4.0, HALO));
    painter.circle_stroke(center, radius, Stroke::new(1.8, color));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_both_ways() {
        for (lat, lon) in [(0.0, 0.0), (50.5, 6.0), (-33.9, 151.2), (64.1, -21.9)] {
            let (a, b) = World::new(lat, lon).lat_lon();
            assert!((a - lat).abs() < 1e-9 && (b - lon).abs() < 1e-9);
        }
    }

    #[test]
    fn flights_start_and_end_where_asked() {
        let from = World::new(50.5, 6.0);
        for (lat, lon, zoom) in [(25.2, 55.3, 9.0), (50.5, 6.0, 9.0), (50.5, 6.0, 4.6), (-33.9, 151.2, 4.6), (50.6, 6.1, 2.0)] {
            let to = World::new(lat, lon);
            let flight = Flight::new(from, 4.6, to, zoom, 1200.0);
            let (start, end) = (flight.at(0.0), flight.at(1.0));
            assert!((start.0.x - from.x).abs() < 1e-9 && (start.1 - 4.6).abs() < 1e-9, "{start:?}");
            assert!((end.0.x - to.x).abs() < 1e-6 && (end.0.y - to.y).abs() < 1e-6 && (end.1 - zoom).abs() < 1e-6, "{end:?} {to:?}");
        }
    }
}
