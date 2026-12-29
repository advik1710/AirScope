//! A photo of the exact aircraft from Planespotters.net, or a bundled one of its type in the manufacturer's livery.
use crate::api::{self, Aircraft};
use egui::{ColorImage, TextureHandle};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{OnceLock, mpsc::{Receiver, Sender, channel}};
use std::time::{Duration, Instant};

include!(concat!(env!("OUT_DIR"), "/livery.rs"));

/// Planespotters asks apps to identify themselves with a contact address.
const USER_AGENT: &str = concat!("AirScope/", env!("CARGO_PKG_VERSION"), " (+https://github.com/advik1710/AirScope)");
const KEEP: Duration = Duration::from_secs(12 * 3600);

/// A photo ready to show, with the credit its license or source requires.
#[derive(Clone)]
pub struct Photo {
    pub texture: TextureHandle,
    pub caption: Option<String>,
    pub author: String,
    pub source: String,
    pub license: Option<(String, String)>,
}

#[derive(Clone)]
pub enum State { Loading, Ready(Photo), Missing }

struct Found { image: ColorImage, author: String, link: String }

pub struct Photos {
    requests: Sender<String>,
    results: Receiver<(String, Option<Found>)>,
    key: String,
    kind: String,
    pub state: State,
}

impl Photos {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (requests, inbox) = channel();
        let (outbox, results) = channel();
        std::thread::spawn(move || run(&inbox, &outbox, wake));
        Self { requests, results, key: String::new(), kind: String::new(), state: State::Missing }
    }

    /// Safe to call every frame: a lookup starts only when the aircraft changes.
    pub fn show(&mut self, ctx: &egui::Context, aircraft: &Aircraft) {
        let path = lookup_path(aircraft);
        let key = path.clone().unwrap_or_else(|| aircraft.hex.clone());
        if self.key != key || self.kind != aircraft.kind {
            (self.key, self.kind, self.state) = (key, aircraft.kind.clone(), State::Loading);
            if path.is_none_or(|path| self.requests.send(path).is_err()) { self.state = livery(ctx, &self.kind); }
        }
        while let Ok((key, found)) = self.results.try_recv() {
            if key != self.key { continue; }
            self.state = match found {
                Some(found) => State::Ready(Photo {
                    texture: ctx.load_texture("photo", found.image, egui::TextureOptions::LINEAR),
                    caption: None, author: found.author, source: found.link, license: None,
                }),
                None => livery(ctx, &self.kind),
            };
        }
    }
}

/// A hex address can be reassigned, so it is used only when there is no registration.
fn lookup_path(aircraft: &Aircraft) -> Option<String> {
    let registration = aircraft.registration.trim().to_ascii_uppercase();
    if (2..=12).contains(&registration.len()) && registration.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { return Some(format!("reg/{registration}")); }
    (aircraft.hex.len() == 6 && aircraft.hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("hex/{}", aircraft.hex))
}

fn run(inbox: &Receiver<String>, outbox: &Sender<(String, Option<Found>)>, wake: impl Fn()) {
    let agent = api::agent(USER_AGENT, Duration::from_secs(8));
    // Only the photo addresses are remembered. The photos themselves are not stored.
    let mut known: HashMap<String, (Instant, Option<[String; 3]>)> = HashMap::new();
    let mut paused: Option<Instant> = None;
    while let Ok(mut path) = inbox.recv() {
        while let Ok(newer) = inbox.try_recv() { path = newer; }
        known.retain(|_, (at, _)| at.elapsed() < KEEP);
        if !known.contains_key(&path) && paused.is_none_or(|until| Instant::now() >= until) {
            match lookup(&agent, &path) {
                Ok(details) => { known.insert(path.clone(), (Instant::now(), details)); }
                Err(429) => paused = Some(Instant::now() + Duration::from_secs(60)),
                Err(_) => {}
            }
        }
        let found = known.get(&path).and_then(|(_, details)| details.as_ref()).and_then(|[image, author, link]| {
            let bytes = agent.get(image).call().ok().filter(|response| response.status() == 200)?.body_mut().with_config().limit(4 * 1024 * 1024).read_to_vec().ok()?;
            Some(Found { image: decode(&bytes)?, author: author.clone(), link: link.clone() })
        });
        if outbox.send((path, found)).is_err() { return; }
        wake();
    }
}

/// `Ok(None)` means there is no photo of this aircraft; `Err` carries the HTTP status, or 0.
fn lookup(agent: &ureq::Agent, path: &str) -> Result<Option<[String; 3]>, u16> {
    let mut response = agent.get(format!("https://api.planespotters.net/pub/photos/{path}")).call().map_err(|_| 0u16)?;
    match response.status().as_u16() { 200 => {} 404 => return Ok(None), status => return Err(status) }
    let body = response.body_mut().read_to_vec().map_err(|_| 0u16)?;
    let json: Value = serde_json::from_slice(&body).map_err(|_| 0u16)?;
    Ok(photo_details(&json))
}

fn photo_details(json: &Value) -> Option<[String; 3]> {
    let photo = &json["photos"][0];
    let image = ["thumbnail_large", "thumbnail"].iter().find_map(|size| photo[*size]["src"].as_str())?;
    let (author, link) = (photo["photographer"].as_str()?.trim(), photo["link"].as_str()?);
    let trusted = |url: &str, domain: &str| {
        let host = url.strip_prefix("https://").and_then(|rest| rest.split(['/', '?', '#']).next()).unwrap_or("");
        host == domain || host.strip_suffix(domain).is_some_and(|start| start.ends_with('.'))
    };
    (!author.is_empty() && trusted(image, "plnspttrs.net") && trusted(link, "planespotters.net")).then(|| [image, author, link].map(str::to_string))
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(4096), Some(4096));
    reader.limits(limits);
    let rgb = reader.decode().ok()?.into_rgb8();
    Some(ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], rgb.as_raw()))
}

fn livery_details(kind: &str) -> Option<(&'static str, &'static Value, bool)> {
    static LIST: OnceLock<Value> = OnceLock::new();
    let list = LIST.get_or_init(|| serde_json::from_str(include_str!("../assets/type-photos.json")).expect("type-photos.json is valid"));
    let (slug, exact) = match list["exact"][kind].as_str() { Some(slug) => (slug, true), None => (list["closest"][kind].as_str()?, false) };
    Some((slug, &list["photos"][slug], exact))
}

fn livery(ctx: &egui::Context, kind: &str) -> State {
    let find = || {
        let (slug, details, exact) = livery_details(&kind.to_uppercase())?;
        let text = |key: &str| details[key].as_str().map(str::to_string);
        let name = text("name")?;
        Some(Photo {
            texture: ctx.load_texture(slug, decode(photo(slug)?)?, egui::TextureOptions::LINEAR),
            caption: Some(if exact { format!("{name} in manufacturer livery, not this aircraft") } else { format!("Closest match: {name} in manufacturer livery") }),
            author: text("author")?, source: text("source")?, license: Some((text("license")?, text("licenseUrl")?)),
        })
    };
    find().map_or(State::Missing, State::Ready)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_listed_type_has_a_readable_photo() {
        let list: Value = serde_json::from_str(include_str!("../assets/type-photos.json")).unwrap();
        for table in ["exact", "closest"] {
            for kind in list[table].as_object().unwrap().keys() {
                let (slug, details, exact) = livery_details(kind).unwrap();
                assert_eq!(exact, table == "exact");
                for key in ["name", "author", "source", "license", "licenseUrl"] { assert!(details[key].is_string(), "{slug} {key}"); }
            }
        }
        for slug in list["photos"].as_object().unwrap().keys() { assert!(decode(photo(slug).unwrap()).is_some(), "{slug}"); }
        assert!(livery_details("ZZZZ").is_none());
    }

    #[test]
    fn accepts_only_credited_photos_from_planespotters() {
        let make = |image: &str, link: &str, author: &str| photo_details(&json!({"photos": [{"thumbnail_large": {"src": image}, "link": link, "photographer": author}]}));
        let (image, link) = ("https://t.plnspttrs.net/1/a.jpg", "https://www.planespotters.net/photo/1");
        assert_eq!(make(image, link, "A. Person").unwrap()[1], "A. Person");
        assert!(make("https://evilplnspttrs.net/a.jpg", link, "A").is_none());
        assert!(make("http://t.plnspttrs.net/a.jpg", link, "A").is_none());
        assert!(make(image, "https://example.com/planespotters.net", "A").is_none());
        assert!(make(image, link, " ").is_none());
        assert!(photo_details(&json!({"photos": []})).is_none());
    }
}
