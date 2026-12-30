//! Looks up flights between two airports: aircraft flying the route now, and the next day's departures.
//! The website follows the same rules in frontend/js/route-search.js, and both are tested with tests/fixtures/route-search.json.
use crate::airports::{Airports, Place};
use crate::api::{self, Aircraft, Altitude, Failure, Flight};
use crate::routes::{MAX_DETOUR, bearing, distance};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Within this many nautical miles of an airport, an aircraft can point anywhere while it takes off or lands.
const TURNING: f64 = 20.0;
const LIST_FAILED: &str = "Could not load the route list. Check your connection and try again.";

/// Callsigns separated by spaces, by departure airport and then destination.
type RouteFile = HashMap<String, HashMap<String, String>>;

pub enum Part<T> { Waiting, Ready(T), Failed(String) }

pub enum State {
    Waiting,
    /// Nothing can be looked up, for the reason given.
    Message(String),
    Found { from: Place, to: Place, live: Part<Vec<Aircraft>>, scheduled: Part<Option<Vec<Flight>>> },
}

enum Answer {
    Message(String),
    Places(Place, Place),
    Live(Result<Vec<Aircraft>, Failure>),
    Scheduled(Result<Option<Vec<Flight>>, Failure>),
}

/// What the search threads share. A search that is no longer the latest stops at its next step.
struct Shared { airports: Airports, latest: AtomicU64, files: Mutex<HashMap<String, Arc<RouteFile>>>, wake: Box<dyn Fn() + Send + Sync> }

pub struct RouteSearch { pub state: State, shared: Arc<Shared>, outbox: Sender<(u64, Answer)>, answers: Receiver<(u64, Answer)> }

impl RouteSearch {
    pub fn new(airports: Airports, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (outbox, answers) = channel();
        let shared = Shared { airports, latest: AtomicU64::new(0), files: Mutex::default(), wake: Box::new(wake) };
        Self { state: State::Waiting, shared: Arc::new(shared), outbox, answers }
    }

    /// `limited` means the aircraft source asked for a pause, so only the timetable is requested.
    pub fn start(&mut self, codes: [String; 2], limited: bool) {
        self.cancel();
        self.state = State::Waiting;
        let job = Job { id: self.shared.latest.load(Ordering::Relaxed), shared: self.shared.clone(), outbox: self.outbox.clone() };
        std::thread::spawn(move || job.run(&codes, limited));
    }

    pub fn cancel(&mut self) { self.shared.latest.fetch_add(1, Ordering::Relaxed); }

    /// Takes in new answers and returns how long to stop asking, when the aircraft source is limiting requests.
    pub fn receive(&mut self) -> Option<Duration> {
        let mut pause = None;
        while let Ok((id, answer)) = self.answers.try_recv() {
            if id != self.shared.latest.load(Ordering::Relaxed) { continue; }
            match (answer, &mut self.state) {
                (Answer::Message(text), state) => *state = State::Message(text),
                (Answer::Places(from, to), state) => *state = State::Found { from, to, live: Part::Waiting, scheduled: Part::Waiting },
                (Answer::Live(result), State::Found { live, .. }) => {
                    if let Err(failure) = &result { pause = failure.pause; }
                    *live = part(result);
                }
                (Answer::Scheduled(result), State::Found { scheduled, .. }) => *scheduled = part(result),
                _ => {}
            }
        }
        pause
    }

    pub fn live(&self) -> &[Aircraft] {
        match &self.state { State::Found { live: Part::Ready(live), .. } => live, _ => &[] }
    }
}

fn part<T>(result: Result<T, Failure>) -> Part<T> {
    match result { Ok(found) => Part::Ready(found), Err(failure) => Part::Failed(failure.message) }
}

#[derive(Clone)]
struct Job { id: u64, shared: Arc<Shared>, outbox: Sender<(u64, Answer)> }

impl Job {
    fn current(&self) -> bool { self.shared.latest.load(Ordering::Relaxed) == self.id }

    fn send(&self, answer: Answer) {
        let _ = self.outbox.send((self.id, answer));
        (self.shared.wake)();
    }

    fn run(self, codes: &[String; 2], limited: bool) {
        let found = codes.each_ref().map(|code| self.shared.airports.find(code));
        let missing: Vec<&str> = codes.iter().zip(&found).filter(|(_, place)| place.is_none()).map(|(code, _)| code.as_str()).collect();
        if !missing.is_empty() { return self.send(Answer::Message(format!("No airport found for {}", missing.join(" or ")))); }
        let [Some(from), Some(to)] = found else { return };
        if from.icao == to.icao { return self.send(Answer::Message("Enter two different airports".into())); }
        self.send(Answer::Places(from.clone(), to.clone()));
        let other = (self.clone(), from.icao.clone(), to.icao.clone());
        std::thread::spawn(move || {
            let (job, from, to) = other;
            if let Some(result) = api::schedule(&from, &to, &|| job.current()) { job.send(Answer::Scheduled(result)); }
        });
        if limited { return self.send(Answer::Live(Err(Failure { message: api::RATE_LIMITED.into(), pause: None }))); }
        let result = self.live(&from, &to);
        self.send(Answer::Live(result));
    }

    fn live(&self, from: &Place, to: &Place) -> Result<Vec<Aircraft>, Failure> {
        let agent = api::agent(api::APP_NAME, Duration::from_secs(12));
        let file = self.file(&agent, &from.icao[..2]).ok_or_else(|| Failure { message: LIST_FAILED.into(), pause: None })?;
        let Some(listed) = file.get(&from.icao).and_then(|routes| routes.get(&to.icao)) else { return Ok(Vec::new()) };
        let callsigns: Vec<&str> = listed.split(' ').collect();
        let aircraft = api::callsigns(&agent, &callsigns, &|| self.current())?;
        Ok(aircraft.into_iter().filter(|aircraft| on_route((from.lat, from.lon), (to.lat, to.lon), (aircraft.lat, aircraft.lon), aircraft.track, aircraft.altitude)).collect())
    }

    /// The routes that start in one region, kept until the app closes.
    fn file(&self, agent: &ureq::Agent, region: &str) -> Option<Arc<RouteFile>> {
        let files = || self.shared.files.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(file) = files().get(region) { return Some(file.clone()); }
        let file = Arc::new(download(agent, region)?);
        files().insert(region.into(), file.clone());
        Some(file)
    }
}

fn download(agent: &ureq::Agent, region: &str) -> Option<RouteFile> {
    #[cfg(feature = "capture")]
    if let Ok(folder) = std::env::var("AIRSCOPE_ROUTES") { return serde_json::from_slice(&std::fs::read(format!("{folder}/{region}.json")).ok()?).ok(); }
    let mut response = agent.get(format!("https://advik1710.github.io/AirScope/assets/routes/{region}.json")).call().ok()?;
    match response.status().as_u16() {
        200 => serde_json::from_slice(&response.body_mut().read_to_vec().ok()?).ok(),
        // There is no route file for a region without listed flights.
        404 => Some(RouteFile::new()),
        _ => None,
    }
}

/// "LHR-JFK", "LHR JFK" and "EGLL to KJFK" are routes. Callsigns and registrations never look like that.
pub fn route_query(text: &str) -> Option<[String; 2]> {
    let text = text.trim().to_uppercase();
    let (from, to) = if let Some((from, to)) = text.split_once(['-', '–', '→', '>']) { (from.trim(), to.trim()) } else {
        match text.split_whitespace().collect::<Vec<_>>()[..] { [from, to] | [from, "TO", to] => (from, to), _ => return None }
    };
    let code = |text: &str| matches!(text.len(), 3 | 4) && text.bytes().all(|b| b.is_ascii_uppercase());
    (code(from) && code(to)).then(|| [from.to_string(), to.to_string()])
}

/// Whether an aircraft whose callsign is listed for a route can be flying it now, from one airport towards the other.
fn on_route(from: (f64, f64), to: (f64, f64), here: (f64, f64), track: Option<f64>, altitude: Altitude) -> bool {
    let (start, end) = (distance(here, from), distance(here, to));
    if start + end - distance(from, to) > MAX_DETOUR { return false; }
    let Some(track) = track.filter(|track| track.is_finite()) else { return true };
    if altitude == Altitude::Ground || start.min(end) <= TURNING { return true; }
    // The same callsign can fly back again, so an aircraft heading the other way is not on this route.
    ((bearing(here, to) - track + 180.0).rem_euclid(360.0) - 180.0).abs() <= 90.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn cases() -> Value { serde_json::from_str(include_str!("../../tests/fixtures/route-search.json")).unwrap() }

    #[test]
    fn recognizes_routes_like_the_website() {
        for case in cases()["queries"].as_array().unwrap() {
            let codes = route_query(case["text"].as_str().unwrap());
            assert_eq!(serde_json::to_value(codes).unwrap(), case["codes"], "{case}");
        }
    }

    #[test]
    fn keeps_only_aircraft_on_the_route() {
        let cases = cases();
        let place = |code: &Value| { let place = &cases["airports"][code.as_str().unwrap()]; (place["lat"].as_f64().unwrap(), place["lon"].as_f64().unwrap()) };
        for case in cases["live"].as_array().unwrap() {
            let plane = &case["aircraft"];
            let altitude = plane["altitude"].as_f64().map_or(Altitude::Ground, Altitude::Feet);
            let shown = on_route(place(&case["from"]), place(&case["to"]), (plane["lat"].as_f64().unwrap(), plane["lon"].as_f64().unwrap()), plane["heading"].as_f64(), altitude);
            assert_eq!(Some(shown), case["shown"].as_bool(), "{}", case["name"]);
        }
    }

    #[test]
    fn ignores_answers_to_an_older_search() {
        let mut search = RouteSearch::new(Airports::default(), || {});
        let old = search.shared.latest.load(Ordering::Relaxed);
        search.cancel();
        search.outbox.send((old, Answer::Message("old".into()))).unwrap();
        search.receive();
        assert!(matches!(search.state, State::Waiting));
        search.outbox.send((old + 1, Answer::Message("new".into()))).unwrap();
        search.receive();
        assert!(matches!(&search.state, State::Message(text) if text == "new"));
    }

    #[test]
    fn reads_the_route_list() {
        let file: RouteFile = serde_json::from_str(include_str!("../../assets/routes/EG.json")).unwrap();
        assert!(file["EGLL"]["KJFK"].split(' ').any(|callsign| callsign.starts_with("BAW")));
    }
}
