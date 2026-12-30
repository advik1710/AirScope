//! Aircraft positions from adsb.lol. A desktop app has no CORS limits, so it needs no Worker, but it can use one.
use crate::fields::Record;
use serde_json::Value;
use std::sync::{Mutex, OnceLock, RwLock, mpsc::{Receiver, Sender}};
use std::time::{Duration, Instant};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const API: &str = "https://api.adsb.lol";
/// Timetables always come from a Worker, because only a Worker can keep the provider's key secret.
const DEFAULT_WORKER: &str = "https://airscope-api.advikalok17.workers.dev";
const SPACING: Duration = Duration::from_millis(1100);
const RATE_LIMIT_PAUSE: Duration = Duration::from_secs(60);
pub const RATE_LIMITED: &str = "The data source is rate limiting requests. Please wait before trying again.";

static WORKER: RwLock<String> = RwLock::new(String::new());

/// Sends later requests through this Worker, or straight to adsb.lol when empty.
pub fn set_worker(url: &str) { *WORKER.write().unwrap_or_else(|e| e.into_inner()) = url.to_string(); }

fn address(worker: &str, path: &str) -> String {
    if worker.is_empty() { format!("{API}{path}") } else { format!("{worker}/api{path}") }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Altitude { Ground, Feet(f64), Unknown }

#[derive(Clone, Debug)]
pub struct Aircraft {
    pub hex: String,
    pub callsign: String,
    pub registration: String,
    pub kind: String,
    pub squawk: String,
    pub lat: f64,
    pub lon: f64,
    pub altitude: Altitude,
    pub track: Option<f64>,
    /// Seconds since the position was measured, when the record arrived.
    pub seen: Option<f64>,
    pub received: Instant,
    pub raw: Record,
}

impl Aircraft {
    pub fn age(&self) -> Option<f64> { self.seen.map(|seen| seen + self.received.elapsed().as_secs_f64()) }
    pub fn name(&self) -> &str {
        [&self.callsign, &self.registration].into_iter().find(|name| !name.is_empty()).unwrap_or(&self.hex)
    }
}

/// A departure from a timetable. Times are local to each airport, such as "Wed 15:05".
#[derive(Clone, Debug, PartialEq)]
pub struct Flight { pub number: String, pub airline: String, pub departs: String, pub arrives: String }

pub enum Command {
    Nearby { sequence: u64, lat: f64, lon: f64, radius: u32 },
    Search { sequence: u64, query: String },
}

pub enum Event {
    Nearby(u64, Result<Vec<Aircraft>, Failure>),
    Search(u64, Result<Vec<Aircraft>, Failure>),
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub message: String,
    /// How long to stop asking, when the source is limiting requests.
    pub pause: Option<Duration>,
}

/// Shared by every request. TLS is the one built into Windows.
pub fn agent(user_agent: &str, timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .https_only(true)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .user_agent(user_agent)
        .build()
        .into()
}

pub const APP_NAME: &str = concat!("AirScope/", env!("CARGO_PKG_VERSION"));

pub fn run(commands: Receiver<Command>, events: Sender<Event>, wake: impl Fn()) {
    let agent = agent(APP_NAME, Duration::from_secs(12));
    while let Ok(mut command) = commands.recv() {
        // Only the newest request of this kind matters; older ones are for a view that is gone.
        while let Ok(newer) = commands.try_recv() { command = newer; }
        let event = match command {
            Command::Nearby { sequence, lat, lon, radius } => Event::Nearby(sequence, get(&agent, &nearby_path(lat, lon, radius))),
            Command::Search { sequence, query } => Event::Search(sequence, search(&agent, &query)),
        };
        if events.send(event).is_err() { return; }
        wake();
    }
}

fn nearby_path(lat: f64, lon: f64, radius: u32) -> String {
    format!("/v2/point/{lat:.3}/{lon:.3}/{}", radius.clamp(1, 250))
}

/// The paths to try in order; the second is used only when the first finds nothing.
fn search_paths(query: &str) -> Vec<String> {
    let query = query.trim();
    let explicit = query.get(..4).filter(|start| start.eq_ignore_ascii_case("reg:")).map(|_| query[4..].trim());
    let value = explicit.unwrap_or(query);
    if explicit.is_none() && value.len() == 6 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return vec![format!("/v2/hex/{}", value.to_ascii_lowercase())];
    }
    let clean: String = value.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-')).collect();
    let clean = clean.trim().to_ascii_uppercase();
    if clean.is_empty() { return Vec::new(); }
    let path = clean.replace(' ', "%20");
    if explicit.is_some() || clean.contains('-') { return vec![format!("/v2/reg/{path}")]; }
    let mut paths = vec![format!("/v2/callsign/{path}")];
    if is_us_registration(&clean) { paths.push(format!("/v2/reg/{path}")); }
    paths
}

fn is_us_registration(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('N') else { return false };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let letters = &rest[digits..];
    (1..=5).contains(&digits) && !rest.starts_with('0') && letters.len() <= 2 && letters.bytes().all(|b| b.is_ascii_uppercase())
}

fn search(agent: &ureq::Agent, query: &str) -> Result<Vec<Aircraft>, Failure> {
    for path in search_paths(query) {
        let found = get(agent, &path)?;
        if !found.is_empty() { return Ok(found); }
    }
    Ok(Vec::new())
}

/// Aircraft using any of these callsigns. Stops early, with what it has, once `wanted` says no.
pub fn callsigns(agent: &ureq::Agent, callsigns: &[&str], wanted: &dyn Fn() -> bool) -> Result<Vec<Aircraft>, Failure> {
    let mut found = Vec::new();
    for batch in callsigns.chunks(100) {
        if !wanted() { break; }
        found.extend(get(agent, &format!("/v2/callsign/{}", batch.join(",")))?);
    }
    Ok(found)
}

/// Upcoming flights between two ICAO codes. `Ok(None)` means the Worker has no timetable source,
/// and `None` that the answer was no longer wanted when its turn came.
pub fn schedule(from: &str, to: &str, wanted: &dyn Fn() -> bool) -> Option<Result<Option<Vec<Flight>>, Failure>> {
    #[cfg(feature = "capture")]
    if let Ok(file) = std::env::var("AIRSCOPE_SCHEDULE") { return Some(Ok(parse_schedule(&std::fs::read(file).ok()?))); }
    wait_for_turn();
    if !wanted() { return None; }
    let worker = WORKER.read().unwrap_or_else(|e| e.into_inner()).clone();
    let worker = if worker.is_empty() { DEFAULT_WORKER } else { &worker };
    // Two slow provider requests can be behind one answer.
    let response = agent(APP_NAME, Duration::from_secs(25)).get(format!("{worker}/api/schedule/{from}/{to}")).header("Accept", "application/json").call();
    let flights = response.ok().and_then(|mut response| match response.status().as_u16() {
        // An older Worker does not know this address and answers 404.
        404 | 501 => Some(None),
        200 => parse_schedule(&response.body_mut().read_to_vec().ok()?).map(Some),
        _ => None,
    });
    Some(flights.ok_or_else(|| Failure { message: "The timetable is not available right now. Try again later.".into(), pause: None }))
}

fn parse_schedule(body: &[u8]) -> Option<Vec<Flight>> {
    let json: Value = serde_json::from_slice(body).ok()?;
    Some(json["flights"].as_array()?.iter().map(|flight| {
        let text = |key: &str| flight[key].as_str().unwrap_or("").to_string();
        Flight { number: text("number"), airline: text("airline"), departs: text("departs"), arrives: text("arrives") }
    }).collect())
}

/// Keeps requests from all threads at least `SPACING` apart.
fn wait_for_turn() {
    static NEXT: OnceLock<Mutex<Instant>> = OnceLock::new();
    let turn = {
        let mut next = NEXT.get_or_init(|| Mutex::new(Instant::now())).lock().unwrap_or_else(|e| e.into_inner());
        let turn = (*next).max(Instant::now());
        *next = turn + SPACING;
        turn
    };
    std::thread::sleep(turn.saturating_duration_since(Instant::now()));
}

fn get(agent: &ureq::Agent, path: &str) -> Result<Vec<Aircraft>, Failure> {
    let fail = |message: &str| Failure { message: message.into(), pause: None };
    wait_for_turn();
    let url = address(&WORKER.read().unwrap_or_else(|e| e.into_inner()), path);
    let mut response = agent.get(url).header("Accept", "application/json").call().map_err(|error| match error {
        ureq::Error::Timeout(_) => fail("The request timed out. Check your connection and try again."),
        _ => fail("Could not reach the aircraft data source. Check your connection or try again shortly."),
    })?;
    match response.status().as_u16() {
        200..=299 => {}
        400 if path.contains(',') => return Err(fail("This Cloudflare Worker is out of date. Deploy the current version to look up live flights.")),
        404 => return Ok(Vec::new()),
        429 => {
            let seconds = response.headers().get("Retry-After").and_then(|value| value.to_str().ok());
            return Err(Failure { message: RATE_LIMITED.into(), pause: Some(retry_after(seconds)) });
        }
        500.. => return Err(fail("The aircraft data source is temporarily unavailable.")),
        status => return Err(fail(&format!("Aircraft request failed ({status})."))),
    }
    let body = response.body_mut().with_config().limit(32 * 1024 * 1024).read_to_vec().map_err(|_| fail("The aircraft data stopped arriving. Try again shortly."))?;
    parse(&body).ok_or_else(|| fail("The aircraft data source sent an unreadable answer."))
}

fn retry_after(header: Option<&str>) -> Duration {
    header.and_then(|text| text.trim().parse().ok()).filter(|seconds| (1..=86_400).contains(seconds)).map_or(RATE_LIMIT_PAUSE, Duration::from_secs)
}

fn parse(body: &[u8]) -> Option<Vec<Aircraft>> {
    let mut payload: Value = serde_json::from_slice(body).ok()?;
    let Some(Value::Array(records)) = payload.get_mut("ac").map(Value::take) else { return Some(Vec::new()) };
    Some(records.into_iter().filter_map(|record| match record { Value::Object(raw) => aircraft(raw), _ => None }).collect())
}

fn aircraft(raw: Record) -> Option<Aircraft> {
    let text = |key: &str| raw.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let float = |key: &str| raw.get(key).and_then(Value::as_f64);
    let (lat, lon) = (float("lat")?, float("lon")?);
    let hex = text("hex").to_lowercase();
    if hex.is_empty() || lat.abs() > 90.0 || lon.abs() > 180.0 { return None; }
    let altitude = if text("alt_baro") == "ground" { Altitude::Ground } else { float("alt_baro").map_or(Altitude::Unknown, Altitude::Feet) };
    Some(Aircraft {
        hex, lat, lon, altitude,
        callsign: text("flight"), registration: text("r"), kind: text("t"), squawk: text("squawk"),
        track: float("track"), seen: float("seen_pos").or_else(|| float("seen")), received: Instant::now(),
        raw,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_records_and_skips_those_without_a_position() {
        let list = parse(br#"{"ac":[{"hex":"ABC123","flight":" TEST 42 ","lat":25.1,"lon":55.2,"alt_baro":"ground","seen":3},{"hex":"def456"},5]}"#).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].hex.as_str(), list[0].callsign.as_str(), list[0].altitude, list[0].seen), ("abc123", "TEST 42", Altitude::Ground, Some(3.0)));
        assert_eq!(list[0].raw.len(), 6);
        assert!(parse(b"not json").is_none());
        assert!(parse(b"{}").unwrap().is_empty());
    }

    #[test]
    fn chooses_search_paths_like_the_website() {
        assert_eq!(search_paths("ABC123"), ["/v2/hex/abc123"]);
        assert_eq!(search_paths("test 42"), ["/v2/callsign/TEST%2042"]);
        assert_eq!(search_paths("reg:ABCDEF"), ["/v2/reg/ABCDEF"]);
        assert_eq!(search_paths("g-neow"), ["/v2/reg/G-NEOW"]);
        assert_eq!(search_paths("N123AB"), ["/v2/callsign/N123AB", "/v2/reg/N123AB"]);
        assert_eq!(search_paths("N0123"), ["/v2/callsign/N0123"]);
        assert!(search_paths(" ?/ ").is_empty());
        assert_eq!(search_paths("é42"), ["/v2/callsign/42"]);
    }

    #[test]
    fn uses_a_worker_only_when_set() {
        assert_eq!(address("", "/v2/hex/abc123"), "https://api.adsb.lol/v2/hex/abc123");
        assert_eq!(address("https://w.example", "/v2/hex/abc123"), "https://w.example/api/v2/hex/abc123");
    }

    #[test]
    fn waits_as_long_as_the_source_asks() {
        assert_eq!(retry_after(Some("45")), Duration::from_secs(45));
        for unclear in [None, Some("0"), Some("soon"), Some("-3")] { assert_eq!(retry_after(unclear), RATE_LIMIT_PAUSE); }
    }

    #[test]
    fn reads_timetables() {
        let flights = parse_schedule(br#"{"flights":[{"number":"BA 117","airline":"British Airways","departs":"Wed 08:25","arrives":"Wed 11:20"}]}"#).unwrap();
        assert_eq!(flights, [Flight { number: "BA 117".into(), airline: "British Airways".into(), departs: "Wed 08:25".into(), arrives: "Wed 11:20".into() }]);
        assert!(parse_schedule(b"{}").is_none());
        assert!(parse_schedule(br#"{"flights":[]}"#).unwrap().is_empty());
    }

    #[test]
    fn limits_the_radius() { assert_eq!(nearby_path(25.1, 55.2, 800), "/v2/point/25.100/55.200/250"); }
}
