//! Where an aircraft is flying from and to, looked up from its callsign in adsb.lol's open route list.
//! The website follows the same rules in frontend/js/routes.js, and both are tested with tests/fixtures/routes.json.
use crate::api::{self, Aircraft, Altitude};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const USER_AGENT: &str = concat!("AirScope/", env!("CARGO_PKG_VERSION"), " (+https://github.com/advik1710/AirScope)");
const KEEP: Duration = Duration::from_secs(12 * 3600);
/// How far, in nautical miles, an aircraft may be from the direct path before the listed route is not believed.
pub const MAX_DETOUR: f64 = 100.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Stop { pub code: String, pub name: String, pub lat: f64, pub lon: f64 }

pub struct Routes {
    requests: Sender<String>,
    results: Receiver<(String, Option<Vec<Stop>>)>,
    /// The aircraft and callsign on show, and the lookup path they lead to.
    key: (String, String),
    path: Option<String>,
    stops: Option<Vec<Stop>>,
    pub loading: bool,
}

impl Routes {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (requests, inbox) = channel();
        let (outbox, results) = channel();
        std::thread::spawn(move || run(&inbox, &outbox, wake));
        Self { requests, results, key: Default::default(), path: None, stops: None, loading: false }
    }

    /// Safe to call every frame: a lookup starts only when the aircraft or its callsign changes.
    pub fn show(&mut self, aircraft: &Aircraft) {
        if self.key.0 != aircraft.hex || self.key.1 != aircraft.callsign {
            self.key = (aircraft.hex.clone(), aircraft.callsign.clone());
            self.path = route_path(&aircraft.callsign);
            self.stops = None;
            self.loading = self.path.clone().is_some_and(|path| self.requests.send(path).is_ok());
        }
        while let Ok((path, stops)) = self.results.try_recv() {
            if self.path.as_ref() == Some(&path) { (self.stops, self.loading) = (stops, false); }
        }
    }

    /// The leg being flown, worked out again each time because it can change as the aircraft moves.
    pub fn leg(&self, aircraft: &Aircraft) -> Option<(&Stop, &Stop)> {
        current_leg(self.stops.as_deref()?, (aircraft.lat, aircraft.lon), aircraft.track, aircraft.altitude)
    }
}

/// Only airline callsigns have listed routes: three letters, then a flight number that starts with a digit.
fn route_path(callsign: &str) -> Option<String> {
    let code = callsign.trim().to_ascii_uppercase();
    let bytes = code.as_bytes();
    let listed = (4..=8).contains(&bytes.len()) && bytes[..3].iter().all(u8::is_ascii_uppercase) && bytes[3].is_ascii_digit() && bytes[4..].iter().all(u8::is_ascii_alphanumeric);
    listed.then(|| format!("{}/{code}.json", &code[..2]))
}

fn run(inbox: &Receiver<String>, outbox: &Sender<(String, Option<Vec<Stop>>)>, wake: impl Fn()) {
    let agent = api::agent(USER_AGENT, Duration::from_secs(8));
    let mut known: HashMap<String, (Instant, Option<Vec<Stop>>)> = HashMap::new();
    let mut paused: Option<Instant> = None;
    while let Ok(mut path) = inbox.recv() {
        while let Ok(newer) = inbox.try_recv() { path = newer; }
        known.retain(|_, (at, _)| at.elapsed() < KEEP);
        if !known.contains_key(&path) && paused.is_none_or(|until| Instant::now() >= until) {
            match lookup(&agent, &path) {
                Ok(stops) => { known.insert(path.clone(), (Instant::now(), stops)); }
                Err(429) => paused = Some(Instant::now() + Duration::from_secs(60)),
                Err(_) => {}
            }
        }
        let stops = known.get(&path).and_then(|(_, stops)| stops.clone());
        if outbox.send((path, stops)).is_err() { return; }
        wake();
    }
}

/// `Ok(None)` means no usable route is listed; `Err` carries the HTTP status, or 0.
fn lookup(agent: &ureq::Agent, path: &str) -> Result<Option<Vec<Stop>>, u16> {
    let mut response = agent.get(format!("https://vrs-standing-data.adsb.lol/routes/{path}")).call().map_err(|_| 0u16)?;
    match response.status().as_u16() { 200 => {} 404 => return Ok(None), status => return Err(status) }
    let body = response.body_mut().read_to_vec().map_err(|_| 0u16)?;
    let json: Value = serde_json::from_slice(&body).map_err(|_| 0u16)?;
    Ok(parse_route(&json))
}

fn parse_route(json: &Value) -> Option<Vec<Stop>> {
    // A stop that cannot be placed would join two airports with no flight between them, so it drops the whole route.
    let stops = json["_airports"].as_array()?.iter().map(|airport| {
        let text = |keys: [&str; 2]| keys.iter().filter_map(|key| airport[*key].as_str()).find(|text| !text.is_empty()).unwrap_or("").trim().to_string();
        let code = text(["iata", "icao"]);
        (!code.is_empty()).then_some(Stop { code, name: text(["name", "location"]), lat: airport["lat"].as_f64()?, lon: airport["lon"].as_f64()? })
    }).collect::<Option<Vec<_>>>()?;
    (stops.len() >= 2).then_some(stops)
}

pub fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    let half = ((a.0 - b.0).to_radians() / 2.0).sin().powi(2) + a.0.to_radians().cos() * b.0.to_radians().cos() * ((a.1 - b.1).to_radians() / 2.0).sin().powi(2);
    2.0 * 3440.065 * half.sqrt().min(1.0).asin()
}

pub fn bearing(from: (f64, f64), to: (f64, f64)) -> f64 {
    let (turn, start, end) = ((to.1 - from.1).to_radians(), from.0.to_radians(), to.0.to_radians());
    (turn.sin() * end.cos()).atan2(start.cos() * end.sin() - start.sin() * end.cos() * turn.cos()).to_degrees()
}

/// The leg of a listed route that the aircraft can be flying now, or `None` when none fits its position.
/// A route with stops can pass the same place twice, so the heading decides between legs that fit.
fn current_leg(stops: &[Stop], here: (f64, f64), track: Option<f64>, altitude: Altitude) -> Option<(&Stop, &Stop)> {
    let track = track.filter(|track| track.is_finite());
    let legs: Vec<_> = stops.windows(2).filter_map(|pair| {
        let (from, to) = (&pair[0], &pair[1]);
        if from.code == to.code { return None; }
        let (start, end) = ((from.lat, from.lon), (to.lat, to.lon));
        let detour = distance(here, start) + distance(here, end) - distance(start, end);
        let off = track.map_or(0.0, |track| ((bearing(here, end) - track + 180.0).rem_euclid(360.0) - 180.0).abs());
        (detour <= MAX_DETOUR).then_some((detour + off, from, to))
    }).collect();
    // On the ground between two legs, nothing tells whether it has just arrived or is about to leave.
    if legs.len() > 1 && (track.is_none() || matches!(altitude, Altitude::Ground)) { return None; }
    legs.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, from, to)| (from, to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cases() -> Value { serde_json::from_str(include_str!("../../tests/fixtures/routes.json")).unwrap() }

    #[test]
    fn looks_up_only_airline_callsigns() {
        for case in cases()["paths"].as_array().unwrap() {
            assert_eq!(route_path(case["callsign"].as_str().unwrap_or("")).as_deref(), case["path"].as_str(), "{case}");
        }
        assert_eq!(route_path("ÀBC123"), None);
    }

    #[test]
    fn picks_the_leg_being_flown() {
        let cases = cases();
        for case in cases["legs"].as_array().unwrap() {
            let stops: Vec<Stop> = case["stops"].as_array().unwrap().iter().map(|code| {
                let code = code.as_str().unwrap();
                let place = &cases["airports"][code];
                Stop { code: code.into(), name: String::new(), lat: place["lat"].as_f64().unwrap(), lon: place["lon"].as_f64().unwrap() }
            }).collect();
            let plane = &case["aircraft"];
            let altitude = plane["altitude"].as_f64().map_or(Altitude::Ground, Altitude::Feet);
            let leg = current_leg(&stops, (plane["lat"].as_f64().unwrap(), plane["lon"].as_f64().unwrap()), plane["heading"].as_f64(), altitude);
            assert_eq!(leg.map_or(Value::Null, |(from, to)| json!([from.code, to.code])), case["leg"], "{}", case["name"]);
        }
    }

    #[test]
    fn drops_routes_with_a_stop_that_cannot_be_placed() {
        let good = json!({"iata": "VCE", "icao": "LIPZ", "name": "Venice", "lat": 45.5, "lon": 12.35});
        let no_iata = json!({"iata": "", "icao": "EGLL", "location": "London", "lat": 51.47, "lon": -0.46});
        let route = parse_route(&json!({"_airports": [good, no_iata]})).unwrap();
        assert_eq!((route[0].code.as_str(), route[1].code.as_str(), route[1].name.as_str()), ("VCE", "EGLL", "London"));
        assert!(parse_route(&json!({"_airports": [good, {"iata": "LHR", "lat": null, "lon": 1.0}]})).is_none());
        assert!(parse_route(&json!({"_airports": [good]})).is_none());
        assert!(parse_route(&json!({})).is_none());
    }
}
