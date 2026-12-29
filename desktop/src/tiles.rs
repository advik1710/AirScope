//! Downloads OpenFreeMap vector tiles and turns them into triangles, lines and labels.
use crate::api;
use egui::Color32;
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, mpsc::{Receiver, Sender, channel}};
use std::time::{Duration, Instant};

const TILEJSON: &str = "https://tiles.openfreemap.org/planet";
const KEEP: usize = 160;
pub const MAX_ZOOM: u8 = 14;
/// Tile coordinates run from 0 to 1 across the tile.
pub type Point = [f32; 2];

const WOOD: Color32 = Color32::from_rgb(0x21, 0x23, 0x26);
const RESIDENTIAL: Color32 = Color32::from_rgb(0x23, 0x24, 0x27);
const WATER: Color32 = Color32::from_rgb(0x0d, 0x0e, 0x10);
const ROAD: Color32 = Color32::from_rgb(0x2c, 0x2d, 0x31);
const RUNWAY: Color32 = Color32::from_rgb(0x4a, 0x4b, 0x51);
const STATE: Color32 = Color32::from_rgb(0x35, 0x36, 0x3b);
const COUNTRY: Color32 = Color32::from_rgb(0x4a, 0x4b, 0x51);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Id { pub z: u8, pub x: u32, pub y: u32 }

pub struct Stroke { pub from: Point, pub to: Point, pub width: f32, pub color: Color32 }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Place { Country, City, State, Town, Village }

pub struct Label { pub at: Point, pub name: String, pub place: Place, pub rank: i64 }

#[derive(Default)]
pub struct Tile {
    pub vertices: Vec<(Point, Color32)>,
    pub indices: Vec<u32>,
    pub strokes: Vec<Stroke>,
    pub labels: Vec<Label>,
}

#[derive(Default)]
struct Queue { wanted: Vec<Id>, busy: HashSet<Id> }

#[derive(Default)]
struct Shared { queue: Mutex<Queue>, ready: Condvar, template: Mutex<Option<(String, Instant)>> }

pub struct Tiles {
    shared: Arc<Shared>,
    results: Receiver<(Id, Option<Tile>)>,
    loaded: HashMap<Id, (Arc<Tile>, u64)>,
    failed: HashMap<Id, (Instant, u32)>,
    frame: u64,
    /// True while downloads are failing, until one succeeds again.
    pub offline: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> { mutex.lock().unwrap_or_else(|error| error.into_inner()) }

impl Tiles {
    pub fn new(wake: impl Fn() + Clone + Send + 'static) -> Self {
        let shared = Arc::new(Shared::default());
        let (sender, results) = channel();
        let agent = api::agent(api::APP_NAME, Duration::from_secs(20));
        for _ in 0..4 {
            let (shared, sender, agent, wake) = (shared.clone(), sender.clone(), agent.clone(), wake.clone());
            std::thread::spawn(move || work(&shared, &sender, &agent, wake));
        }
        Self { shared, results, loaded: HashMap::new(), failed: HashMap::new(), frame: 0, offline: false }
    }

    pub fn begin_frame(&mut self) {
        self.frame += 1;
        while let Ok((id, tile)) = self.results.try_recv() {
            self.offline = tile.is_none();
            match tile {
                Some(tile) => { self.failed.remove(&id); self.loaded.insert(id, (Arc::new(tile), self.frame)); }
                None => { let entry = self.failed.entry(id).or_insert((Instant::now(), 0)); *entry = (Instant::now(), entry.1 + 1); }
            }
        }
    }

    pub fn get(&mut self, id: Id) -> Option<Arc<Tile>> {
        let slot = self.loaded.get_mut(&id)?;
        slot.1 = self.frame;
        Some(slot.0.clone())
    }

    /// Replaces the download list, so tiles that scrolled out of view are not fetched. Most important last.
    pub fn request(&mut self, mut missing: Vec<Id>) {
        missing.retain(|id| self.failed.get(id).is_none_or(|(at, tries)| at.elapsed().as_secs() >= (5 << (*tries).min(5)) as u64));
        {
            let mut queue = lock(&self.shared.queue);
            missing.retain(|id| !queue.busy.contains(id));
            queue.wanted = missing;
            if !queue.wanted.is_empty() { self.shared.ready.notify_all(); }
        }
        if self.loaded.len() > KEEP {
            let mut ages: Vec<_> = self.loaded.iter().map(|(id, (_, used))| (*used, *id)).filter(|(used, _)| *used < self.frame).collect();
            ages.sort_unstable_by_key(|(used, _)| *used);
            for (_, id) in ages.into_iter().take(self.loaded.len() - KEEP) { self.loaded.remove(&id); }
        }
        if self.failed.len() > 1000 { self.failed.clear(); }
    }
}

fn work(shared: &Shared, sender: &Sender<(Id, Option<Tile>)>, agent: &ureq::Agent, wake: impl Fn()) {
    loop {
        let id = {
            let mut queue = lock(&shared.queue);
            loop {
                if let Some(id) = queue.wanted.pop() { queue.busy.insert(id); break id; }
                queue = shared.ready.wait(queue).unwrap_or_else(|error| error.into_inner());
            }
        };
        // A malformed tile must not take the worker down with it.
        let tile = catch_unwind(AssertUnwindSafe(|| fetch(shared, agent, id))).unwrap_or(None);
        let open = sender.send((id, tile)).is_ok();
        lock(&shared.queue).busy.remove(&id);
        if !open { return; }
        wake();
    }
}

fn fetch(shared: &Shared, agent: &ureq::Agent, id: Id) -> Option<Tile> {
    let url = template(shared, agent)?.replace("{z}", &id.z.to_string()).replace("{x}", &id.x.to_string()).replace("{y}", &id.y.to_string());
    let mut response = agent.get(url).call().ok()?;
    match response.status().as_u16() {
        200 => decode(&response.body_mut().with_config().limit(16 * 1024 * 1024).read_to_vec().ok()?, id.z),
        204 | 404 => Some(Tile::default()),
        _ => None,
    }
}

/// The tile address contains the map's build date, so it is looked up and refreshed twice a day.
fn template(shared: &Shared, agent: &ureq::Agent) -> Option<String> {
    let mut slot = lock(&shared.template);
    if let Some((url, at)) = &*slot && at.elapsed() < Duration::from_secs(12 * 3600) { return Some(url.clone()); }
    let mut response = agent.get(TILEJSON).call().ok()?;
    let body = response.body_mut().read_to_vec().ok()?;
    let json: serde_json::Value = serde_json::from_slice(&body).ok()?;
    let url = json["tiles"][0].as_str().filter(|url| url.starts_with("https://tiles.openfreemap.org/"))?.to_string();
    *slot = Some((url.clone(), Instant::now()));
    Some(url)
}

// Mapbox Vector Tile decoding: protocol buffers, read without copying.

struct Reader<'a>(&'a [u8]);
enum Field<'a> { Number(u64), Bytes(&'a [u8]), Other }

impl<'a> Reader<'a> {
    fn varint(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (first, rest) = self.0.split_first()?;
            self.0 = rest;
            value |= u64::from(first & 0x7f) << shift;
            if first & 0x80 == 0 { return Some(value); }
        }
        None
    }
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }
    fn field(&mut self) -> Option<(u64, Field<'a>)> {
        let key = self.varint()?;
        let field = match key & 7 {
            0 => Field::Number(self.varint()?),
            1 => { self.take(8)?; Field::Other }
            2 => { let count = usize::try_from(self.varint()?).ok()?; Field::Bytes(self.take(count)?) }
            5 => { self.take(4)?; Field::Other }
            _ => return None,
        };
        Some((key >> 3, field))
    }
}

#[derive(Clone, Copy)]
enum Val<'a> { Text(&'a str), Int(i64), None }

#[derive(Default)]
struct Layer<'a> { name: &'a str, keys: Vec<&'a str>, values: Vec<Val<'a>>, features: Vec<&'a [u8]>, extent: f32 }

struct Feature<'a> { kind: u64, tags: Vec<u32>, geometry: &'a [u8] }

impl<'a> Layer<'a> {
    fn read(bytes: &'a [u8]) -> Option<Self> {
        let mut layer = Layer { extent: 4096.0, ..Default::default() };
        let mut reader = Reader(bytes);
        while !reader.0.is_empty() {
            match reader.field()? {
                (1, Field::Bytes(name)) => layer.name = std::str::from_utf8(name).ok()?,
                (2, Field::Bytes(feature)) => layer.features.push(feature),
                (3, Field::Bytes(key)) => layer.keys.push(std::str::from_utf8(key).ok()?),
                (4, Field::Bytes(value)) => layer.values.push(match Reader(value).field() {
                    Some((1, Field::Bytes(text))) => Val::Text(std::str::from_utf8(text).ok()?),
                    Some((4 | 5 | 7, Field::Number(number))) => Val::Int(number as i64),
                    Some((6, Field::Number(number))) => Val::Int(zigzag(number)),
                    _ => Val::None,
                }),
                (5, Field::Number(extent)) if extent > 0 => layer.extent = extent as f32,
                _ => {}
            }
        }
        Some(layer)
    }
    fn feature(&self, bytes: &'a [u8]) -> Option<Feature<'a>> {
        let mut feature = Feature { kind: 0, tags: Vec::new(), geometry: &[] };
        let mut reader = Reader(bytes);
        while !reader.0.is_empty() {
            match reader.field()? {
                (2, Field::Bytes(tags)) => { let mut tags = Reader(tags); while !tags.0.is_empty() { feature.tags.push(tags.varint()? as u32); } }
                (3, Field::Number(kind)) => feature.kind = kind,
                (4, Field::Bytes(geometry)) => feature.geometry = geometry,
                _ => {}
            }
        }
        Some(feature)
    }
    fn value(&self, feature: &Feature, key: &str) -> Val<'a> {
        feature.tags.chunks_exact(2).find(|pair| self.keys.get(pair[0] as usize) == Some(&key))
            .and_then(|pair| self.values.get(pair[1] as usize)).copied().unwrap_or(Val::None)
    }
    fn text(&self, feature: &Feature, key: &str) -> &'a str { if let Val::Text(text) = self.value(feature, key) { text } else { "" } }
    fn int(&self, feature: &Feature, key: &str) -> Option<i64> { if let Val::Int(value) = self.value(feature, key) { Some(value) } else { None } }

    fn paths(&self, geometry: &[u8]) -> Option<Vec<Vec<Point>>> {
        let (mut reader, mut x, mut y) = (Reader(geometry), 0i64, 0i64);
        let mut paths: Vec<Vec<Point>> = Vec::new();
        while !reader.0.is_empty() {
            let command = reader.varint()?;
            if command & 7 == 7 { continue; }
            for _ in 0..command >> 3 {
                x = x.wrapping_add(zigzag(reader.varint()?));
                y = y.wrapping_add(zigzag(reader.varint()?));
                if command & 7 == 1 { paths.push(Vec::new()); }
                paths.last_mut()?.push([x as f32 / self.extent, y as f32 / self.extent]);
            }
        }
        Some(paths)
    }
}

fn zigzag(value: u64) -> i64 { (value >> 1) as i64 ^ -((value & 1) as i64) }

const ORDER: &[&str] = &["landcover", "park", "landuse", "water", "waterway", "transportation", "aeroway", "boundary", "place"];

fn decode(bytes: &[u8], zoom: u8) -> Option<Tile> {
    let mut layers = Vec::new();
    let mut reader = Reader(bytes);
    while !reader.0.is_empty() {
        if let (3, Field::Bytes(layer)) = reader.field()? { layers.push(Layer::read(layer)?); }
    }
    let mut tile = Tile::default();
    for name in ORDER {
        for layer in layers.iter().filter(|layer| layer.name == *name) {
            for bytes in &layer.features { add(&mut tile, layer, &layer.feature(bytes)?, zoom)?; }
        }
    }
    Some(tile)
}

fn add(tile: &mut Tile, layer: &Layer, feature: &Feature, zoom: u8) -> Option<()> {
    let class = layer.text(feature, "class");
    let fill = match (layer.name, class) {
        ("landcover", "wood") | ("park", _) => Some(WOOD),
        ("landuse", "residential") => Some(RESIDENTIAL),
        ("water", _) => Some(WATER),
        ("aeroway", _) => Some(STATE),
        _ => None,
    };
    let line = match (layer.name, class) {
        ("waterway", "river" | "canal") => Some((WATER, 1.2)),
        ("transportation", "motorway") if zoom >= 5 => Some((ROAD, if zoom < 9 { 1.0 } else { 2.0 })),
        ("transportation", "trunk") if zoom >= 7 => Some((ROAD, if zoom < 10 { 0.8 } else { 1.6 })),
        ("transportation", "primary") if zoom >= 9 => Some((ROAD, 1.0)),
        ("transportation", "secondary") if zoom >= 11 => Some((ROAD, 1.0)),
        ("aeroway", "runway") => Some((RUNWAY, if zoom < 12 { 2.0 } else { 5.0 })),
        ("aeroway", "taxiway") if zoom >= 12 => Some((RUNWAY, 1.2)),
        // Sea borders look like stray outlines around every coast.
        ("boundary", _) if layer.int(feature, "maritime") != Some(1) => match layer.int(feature, "admin_level") {
            Some(2) => Some((COUNTRY, 1.2)),
            Some(4) if zoom >= 3 => Some((STATE, 1.0)),
            _ => None,
        },
        _ => None,
    };
    match feature.kind {
        1 if layer.name == "place" => add_label(tile, layer, feature, class, zoom)?,
        2 => if let Some((color, width)) = line {
            for path in layer.paths(feature.geometry)? {
                tile.strokes.extend(path.windows(2).map(|pair| Stroke { from: pair[0], to: pair[1], width, color }));
            }
        },
        3 => if let Some(color) = fill { add_polygons(tile, layer.paths(feature.geometry)?, color); },
        _ => {}
    }
    Some(())
}

fn add_label(tile: &mut Tile, layer: &Layer, feature: &Feature, class: &str, zoom: u8) -> Option<()> {
    let place = match class {
        "country" => Place::Country,
        "city" => Place::City,
        "state" | "province" if zoom >= 4 => Place::State,
        "town" if zoom >= 7 => Place::Town,
        "village" if zoom >= 10 => Place::Village,
        _ => return Some(()),
    };
    let name = ["name:en", "name_en", "name:latin", "name"].iter().map(|key| layer.text(feature, key)).find(|name| !name.is_empty());
    let at = *layer.paths(feature.geometry)?.first()?.first()?;
    // Neighboring tiles repeat labels near their edges; only the tile that contains the point keeps it.
    if let Some(name) = name && at.iter().all(|value| (0.0..1.0).contains(value)) {
        let name = if place == Place::Country || place == Place::State { name.to_uppercase() } else { name.to_string() };
        tile.labels.push(Label { at, name, place, rank: layer.int(feature, "rank").unwrap_or(99) });
    }
    Some(())
}

/// Rings with positive area start a polygon; the negative ones after it are its holes.
fn add_polygons(tile: &mut Tile, rings: Vec<Vec<Point>>, color: Color32) {
    let area = |ring: &[Point]| -> f32 { (0..ring.len()).map(|i| { let (a, b) = (ring[i], ring[(i + 1) % ring.len()]); a[0] * b[1] - b[0] * a[1] }).sum() };
    let mut polygons: Vec<Vec<Vec<Point>>> = Vec::new();
    for ring in rings.into_iter().filter(|ring| ring.len() >= 3) {
        if area(&ring) > 0.0 { polygons.push(vec![ring]); } else if let Some(polygon) = polygons.last_mut() { polygon.push(ring); }
    }
    for polygon in polygons {
        let mut holes = Vec::new();
        let mut points: Vec<Point> = Vec::new();
        for (index, ring) in polygon.into_iter().enumerate() {
            if index > 0 { holes.push(points.len()); }
            points.extend(ring);
        }
        let flat: Vec<f32> = points.iter().flatten().copied().collect();
        let Ok(triangles) = earcutr::earcut(&flat, &holes, 2) else { continue };
        let base = tile.vertices.len() as u32;
        tile.vertices.extend(points.into_iter().map(|point| (point, color)));
        tile.indices.extend(triangles.into_iter().map(|index| base + index as u32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(number: u8, bytes: &[u8]) -> Vec<u8> { [&[number << 3 | 2, bytes.len() as u8], bytes].concat() }

    fn sample() -> Vec<u8> {
        // A water square covering the tile (0,0)-(4096,4096) with a square hole.
        let z = |value: i32| -> Vec<u8> { let mut n = ((value << 1) ^ (value >> 31)) as u32; let mut out = vec![]; while n > 127 { out.push(n as u8 | 128); n >>= 7; } out.push(n as u8); out };
        let ring = |points: &[(i32, i32)]| { let mut out = vec![9]; for (i, (x, y)) in points.iter().enumerate() { if i == 1 { out.push((points.len() as u8 - 1) << 3 | 2); } out.extend(z(*x)); out.extend(z(*y)); } out.push(15); out };
        let geometry = [ring(&[(0, 0), (4096, 0), (0, 4096), (-4096, 0)]), ring(&[(1024, -3072), (0, 1024), (1024, 0), (0, -1024)])].concat();
        let feature = [vec![0x18, 3], field(4, &geometry)].concat();
        field(3, &[field(1, b"water"), field(2, &feature)].concat())
    }

    #[test]
    fn decodes_a_polygon_with_a_hole() {
        let tile = decode(&sample(), 4).unwrap();
        assert_eq!(tile.vertices.len(), 8);
        let area: f32 = tile.indices.chunks(3).map(|t| {
            let [a, b, c] = [0, 1, 2].map(|i| tile.vertices[t[i] as usize].0);
            ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
        }).sum();
        assert!((area - 0.9375).abs() < 1e-4, "{area}");
    }

    #[test]
    fn survives_damaged_tiles() {
        let good = sample();
        for cut in 1..good.len() { let _ = decode(&good[..cut], 4); }
        for index in 0..good.len() { for bit in 0..8 { let mut bad = good.clone(); bad[index] ^= 1 << bit; let _ = catch_unwind(|| decode(&bad, 4)); } }
        assert!(decode(&[], 4).unwrap().indices.is_empty());
    }

    #[test]
    #[ignore = "needs AIRSCOPE_TILE, a downloaded .pbf file"]
    fn decodes_a_real_tile() {
        let bytes = std::fs::read(std::env::var("AIRSCOPE_TILE").unwrap()).unwrap();
        for zoom in [4, 9] {
            let start = Instant::now();
            let tile = decode(&bytes, zoom).unwrap();
            println!("z{zoom}: {} vertices, {} strokes, {} labels in {:?}", tile.vertices.len(), tile.strokes.len(), tile.labels.len(), start.elapsed());
            assert!(!tile.indices.is_empty());
        }
    }
}
