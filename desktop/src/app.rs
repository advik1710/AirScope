//! The window: top bar, map with aircraft, details panel, status bar and dialogs.
use crate::airports::Airports;
use crate::api::{self, Aircraft, Altitude, Command, Event, Failure};
use crate::fields::{self, Section};
use crate::map::{self, MapView, World};
use crate::photos::{Photos, State};
use crate::route_search::{self, Part, RouteSearch, route_query};
use crate::routes::{Routes, Stop};
use crate::{location, settings};
use crate::theme::{self, Icon};
use crate::tiles::Tiles;
use crate::updates::{self, Updates};
use egui::{Align, Align2, Color32, FontId, Id, Key, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, accesskit::Role, pos2, text::LayoutJob, vec2};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(180);
const SETTLE: Duration = Duration::from_millis(700);
const TYPING_PAUSE: Duration = Duration::from_millis(500);
const SEARCH_CACHE: Duration = Duration::from_secs(30);
const GLIDE: Duration = Duration::from_millis(850);
const TOAST: Duration = Duration::from_millis(2600);
const STALE_SECONDS: f64 = 300.0;
const MAX_RESULTS: usize = 8;
const HOME: (f64, f64, f64) = (50.5, 6.0, 4.6);

#[derive(Clone, Copy, PartialEq)]
pub enum Filter { All, Airborne, Ground }

#[derive(Clone, Copy, PartialEq)]
pub enum Dialog { About, Sources, Settings }

/// `Route` shows the state of `route_search`.
pub enum Search { Idle, Waiting, Found(Vec<Aircraft>), Failed(String), Route }

/// The formatted fields of the selected aircraft, kept until a newer record arrives.
struct Details { hex: String, received: Instant, sections: Vec<Section>, missing: Vec<&'static str>, emergency: bool }

pub struct App {
    pub map: MapView,
    photos: Photos,
    routes: Routes,
    route_search: RouteSearch,
    nearby: Sender<Command>,
    searches: Sender<Command>,
    events: Receiver<Event>,

    pub list: Vec<Aircraft>,
    /// A search result, kept on the map even when it is outside the loaded area.
    pinned: Option<Aircraft>,
    /// Latitude, longitude and radius (nmi) of the latest request.
    area: (f64, f64, u32),
    pub selected: Option<String>,
    /// Where aircraft were drawn when newer positions arrived, and when that was.
    glides: HashMap<String, (World, Instant)>,
    filter: Filter,
    details: Option<Details>,
    show_missing: bool,
    pub scroll_to: Option<f32>,
    /// A flight that starts once the details panel has taken its space.
    flight: Option<(World, f64)>,
    /// The answer to "Go to my location", while Windows is looking for it.
    locating: Option<Receiver<Option<(f64, f64)>>>,

    sequence: u64,
    loading: bool,
    failure: Option<Failure>,
    loaded_at: Option<Instant>,
    refresh_at: Instant,
    paused_until: Option<Instant>,

    pub query: String,
    search: Search,
    search_sequence: u64,
    search_at: Option<Instant>,
    search_open: bool,
    search_focused: bool,
    /// Recent answers by query, so a repeated search does not ask again.
    search_cache: HashMap<String, (Instant, Vec<Aircraft>)>,
    highlighted: Option<usize>,

    pub dialog: Option<Dialog>,
    /// The address being typed in Settings, and the one in use.
    worker_text: String,
    worker: String,
    pub updates: Updates,
    toast: Option<(String, Instant)>,
    #[cfg(feature = "capture")]
    capture: crate::capture::Capture,
}

impl App {
    pub fn new(context: &eframe::CreationContext<'_>, reduced_motion: bool) -> Self {
        let ctx = &context.egui_ctx;
        theme::install(ctx);
        let wake = { let ctx = ctx.clone(); move || ctx.request_repaint() };
        let saved_worker = settings::load();
        api::set_worker(&saved_worker);
        let (outbox, events) = channel();
        let worker = || {
            let (commands, inbox) = channel();
            let (outbox, wake) = (outbox.clone(), wake.clone());
            std::thread::spawn(move || api::run(inbox, outbox, wake));
            commands
        };
        let airports = Airports::load(wake.clone());
        Self {
            nearby: worker(),
            searches: worker(),
            events,
            map: MapView::new(Tiles::new(wake.clone()), airports.clone(), reduced_motion),
            photos: Photos::new(wake.clone()),
            route_search: RouteSearch::new(airports, wake.clone()),
            routes: Routes::new(wake),
            list: Vec::new(), pinned: None, area: (HOME.0, HOME.1, 0), selected: None, glides: HashMap::new(), filter: Filter::All, details: None, show_missing: false, scroll_to: None, flight: None, locating: None,
            sequence: 0, loading: false, failure: None, loaded_at: None, refresh_at: Instant::now(), paused_until: None,
            query: String::new(), search: Search::Idle, search_sequence: 0, search_at: None, search_open: false, search_focused: false, search_cache: HashMap::new(), highlighted: None,
            dialog: None, worker_text: String::new(), worker: saved_worker, updates: Updates::new(ctx.clone()), toast: None,
            #[cfg(feature = "capture")]
            capture: crate::capture::Capture::from_args(),
        }
    }

    fn get(&self, hex: &str) -> Option<&Aircraft> {
        self.list.iter().chain(&self.pinned).find(|aircraft| aircraft.hex == hex)
    }

    fn selected(&self) -> Option<&Aircraft> { self.get(self.selected.as_deref()?) }

    pub fn select(&mut self, hex: Option<String>) {
        if self.selected == hex { return; }
        if self.selected.is_some() != hex.is_some() { self.map.hold_left = true; }
        if self.pinned.as_ref().map(|aircraft| &aircraft.hex) != hex.as_ref() { self.pinned = None; }
        self.selected = hex;
        self.scroll_to = Some(0.0);
    }

    pub fn center_on_selected(&mut self, zoom: f64) {
        if let Some(aircraft) = self.selected() {
            self.flight = Some((World::new(aircraft.lat, aircraft.lon), self.map.zoom.max(zoom)));
        }
    }

    fn choose(&mut self, aircraft: Aircraft) {
        let hex = aircraft.hex.clone();
        self.select(Some(hex));
        self.pinned = Some(aircraft);
        self.center_on_selected(8.0);
        self.search_open = false;
    }

    fn say(&mut self, message: impl Into<String>) { self.toast = Some((message.into(), Instant::now())); }

    fn receive(&mut self) {
        self.updates.receive();
        if let Some(wait) = self.route_search.receive() { self.pause(wait); }
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Nearby(sequence, result) if sequence == self.sequence => {
                    self.loading = false;
                    match result {
                        Ok(list) => {
                            let before = self.selected().cloned();
                            self.start_glides(&list);
                            self.list = list;
                            (self.failure, self.loaded_at) = (None, Some(Instant::now()));
                            if let Some(pinned) = &mut self.pinned && let Some(newer) = self.list.iter().find(|aircraft| aircraft.hex == pinned.hex) { *pinned = newer.clone(); }
                            if let Some(before) = before && self.selected().is_none() {
                                // Outside the new area it may still be flying, so its details stay open and keep aging.
                                if left_area(&before, self.area) { self.pinned = Some(before); }
                                else { self.say(format!("{} is no longer reported", before.name().to_uppercase())); self.select(None); }
                            }
                        }
                        Err(failure) => {
                            // During a rate limit, ask again as soon as the provider allows it.
                            if let Some(wait) = failure.pause { self.pause(wait); self.refresh_at = Instant::now() + wait; }
                            if self.failure.is_none() { self.say(failure.message.clone()); }
                            self.failure = Some(failure);
                        }
                    }
                }
                Event::Search(sequence, result) if sequence == self.search_sequence => {
                    self.highlighted = None;
                    self.search = match result {
                        Ok(found) => {
                            self.search_cache.insert(search_key(&self.query), (Instant::now(), found.clone()));
                            Search::Found(found)
                        }
                        Err(failure) => {
                            if let Some(wait) = failure.pause { self.pause(wait); }
                            Search::Failed(failure.message)
                        }
                    };
                }
                _ => {}
            }
        }
        match self.locating.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(answer) => {
                self.locating = None;
                match answer {
                    Ok(Some((lat, lon))) => self.flight = Some((World::new(lat, lon), 7.0)),
                    _ => self.say("Location permission was unavailable."),
                }
            }
        }
    }

    /// Asks Windows for the location on its own thread, because the answer can take seconds.
    fn locate(&mut self, ctx: &egui::Context) {
        if self.locating.is_some() { return; }
        let (answer, waiting) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || { let _ = answer.send(location::find()); ctx.request_repaint(); });
        self.locating = Some(waiting);
    }

    /// Lets aircraft that are already drawn move smoothly to where `next` puts them.
    fn start_glides(&mut self, next: &[Aircraft]) {
        if self.map.reduced_motion { self.glides.clear(); return; }
        let now = Instant::now();
        let drawn: HashMap<&str, World> = self.list.iter().chain(&self.pinned).map(|aircraft| (aircraft.hex.as_str(), self.position(aircraft))).collect();
        let glides = next.iter().filter_map(|aircraft| {
            let from = *drawn.get(aircraft.hex.as_str())?;
            (from != World::new(aircraft.lat, aircraft.lon)).then(|| (aircraft.hex.clone(), (from, now)))
        }).collect();
        self.glides = glides;
    }

    /// Where to draw an aircraft right now.
    fn position(&self, aircraft: &Aircraft) -> World {
        let to = World::new(aircraft.lat, aircraft.lon);
        self.glides.get(&aircraft.hex).map_or(to, |(from, start)| glide(*from, to, start.elapsed().as_secs_f64() / GLIDE.as_secs_f64()))
    }

    fn pause(&mut self, wait: Duration) {
        let until = Instant::now() + wait;
        self.paused_until = Some(until);
        self.refresh_at = self.refresh_at.max(until);
    }

    fn refresh_if_due(&mut self) {
        let now = Instant::now();
        if now < self.refresh_at || self.map.is_flying() || self.flight.is_some() { return; }
        if let Some(until) = self.paused_until {
            if now < until { self.refresh_at = until; return; }
            self.paused_until = None;
        }
        self.sequence += 1;
        self.loading = true;
        self.refresh_at = now + REFRESH;
        let (lat, lon) = self.map.center.lat_lon();
        self.area = (lat, lon, map::radius(self.map.zoom));
        let _ = self.nearby.send(Command::Nearby { sequence: self.sequence, lat, lon, radius: self.area.2 });
    }

    pub fn search_now(&mut self) {
        self.search_at = None;
        self.search_sequence += 1;
        self.highlighted = None;
        self.search_open = true;
        self.route_search.cancel();
        let paused = self.paused_until.is_some_and(|until| Instant::now() < until);
        if let Some(codes) = route_query(&self.query) {
            self.search = Search::Route;
            return self.route_search.start(codes, paused);
        }
        self.search_cache.retain(|_, (at, _)| at.elapsed() < SEARCH_CACHE);
        if let Some((_, found)) = self.search_cache.get(&search_key(&self.query)) {
            self.search = Search::Found(found.clone());
            return;
        }
        if paused {
            self.search = Search::Failed(api::RATE_LIMITED.into());
            return;
        }
        self.search = Search::Waiting;
        let _ = self.searches.send(Command::Search { sequence: self.search_sequence, query: self.query.trim().to_string() });
    }

    pub fn clear_search(&mut self) {
        self.query.clear();
        self.search_sequence += 1;
        self.route_search.cancel();
        (self.search, self.search_at, self.search_open) = (Search::Idle, None, false);
    }

    pub fn open_settings(&mut self) {
        self.worker_text = self.worker.clone();
        self.updates.reset();
        self.dialog = Some(Dialog::Settings);
    }

    fn save_settings(&mut self) {
        let Some(worker) = settings::clean_worker(&self.worker_text) else { return self.say("Use an HTTPS Worker URL.") };
        if settings::save(&worker).is_err() { return self.say("The preference could not be saved."); }
        api::set_worker(&worker);
        self.worker = worker;
        // The pause belonged to the previous connection.
        self.paused_until = None;
        self.refresh_at = Instant::now();
        self.dialog = None;
        self.say("Connection preference saved");
    }

    fn shown(&self, aircraft: &Aircraft) -> bool {
        match self.filter {
            Filter::All => true,
            Filter::Airborne => aircraft.altitude != Altitude::Ground,
            Filter::Ground => aircraft.altitude == Altitude::Ground,
        }
    }

    // ---- Top bar ----

    fn top_bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme::LINE));
        theme::paint_plane(&painter, pos2(rect.left() + 28.0, rect.center().y), 22.0, 0.0, theme::ACCENT, Stroke::NONE);
        painter.text(pos2(rect.left() + 46.0, rect.center().y), Align2::LEFT_CENTER, "AirScope", theme::medium(16.0), theme::TEXT);

        let gear = Rect::from_center_size(pos2(rect.right() - 28.0, rect.center().y), Vec2::splat(32.0));
        let info = gear.translate(vec2(-36.0, 0.0));
        if icon_button(ui, info, Icon::Info, "About AirScope").clicked() { self.dialog = Some(Dialog::About); }
        if icon_button(ui, gear, Icon::Settings, "Settings").clicked() { self.open_settings(); }
        let (text, color) = match &self.failure {
            _ if self.loading => ("Updating", theme::ACCENT),
            Some(failure) if failure.pause.is_some() => ("Rate limited", theme::ACCENT),
            Some(_) => ("Connection issue", theme::BAD),
            None => ("Live data", theme::GOOD),
        };
        let state = painter.text(pos2(info.left() - 12.0, rect.center().y), Align2::RIGHT_CENTER, text, theme::sans(13.0), theme::TEXT_2);
        painter.circle_filled(pos2(state.left() - 11.0, rect.center().y), 3.5, color);
        self.search_box(ui, Rect::from_center_size(rect.center(), vec2(372.0, 34.0)));
    }

    /// The aircraft listed under the search box, which the arrow keys step through.
    fn results(&self) -> &[Aircraft] {
        match &self.search {
            Search::Found(found) => &found[..found.len().min(MAX_RESULTS)],
            Search::Route => self.route_search.live(),
            _ => &[],
        }
    }

    fn search_box(&mut self, ui: &mut Ui, rect: Rect) {
        let id = search_id();
        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::F)) { ui.memory_mut(|memory| memory.request_focus(id)); }
        let focused = ui.memory(|memory| memory.has_focus(id));
        // Read before the text field, which would otherwise take these keys.
        let (mut up, mut down) = (false, false);
        if focused && !self.results().is_empty() { ui.input_mut(|input| {
            up = input.consume_key(egui::Modifiers::NONE, Key::ArrowUp);
            down = input.consume_key(egui::Modifiers::NONE, Key::ArrowDown);
        }); }

        let edge = if focused { theme::ACCENT } else { theme::LINE };
        ui.painter().rect(rect, 8.0, theme::DEEP, Stroke::new(1.0, edge), StrokeKind::Inside);
        theme::paint_icon(ui.painter(), pos2(rect.left() + 20.0, rect.center().y), Icon::Search, theme::TEXT_2);
        let field = Rect::from_min_max(rect.min + vec2(36.0, 0.0), rect.max - vec2(34.0, 0.0));
        let edit = egui::TextEdit::singleline(&mut self.query)
            .id(id).font(theme::sans(14.0)).frame(egui::Frame::NONE).align(Align2::LEFT_CENTER).desired_width(field.width()).char_limit(32)
            .hint_text(RichText::new("Callsign, registration or route").font(theme::sans(14.0)).color(theme::TEXT_3));
        let response = ui.put(field, edit);
        self.search_focused = response.has_focus();
        if !self.query.is_empty() {
            let clear = icon_button(ui, Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(26.0)), Icon::Close, "Clear search");
            if clear.clicked() { self.clear_search(); ui.memory_mut(|memory| memory.request_focus(id)); }
        }

        let enough = self.query.trim().chars().count() >= 3;
        if response.changed() {
            self.search_sequence += 1;
            self.route_search.cancel();
            (self.search, self.search_open, self.highlighted) = (Search::Idle, enough, None);
            self.search_at = enough.then(|| Instant::now() + TYPING_PAUSE);
        }
        if response.gained_focus() && !matches!(self.search, Search::Idle) { self.search_open = true; }
        if self.search_at.is_some_and(|at| Instant::now() >= at) { self.search_now(); }

        let entered = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if up || down {
            let last = self.results().len().saturating_sub(1);
            if down { self.highlighted = Some(self.highlighted.map_or(0, |index| (index + 1).min(last))); }
            if up { self.highlighted = Some(self.highlighted.map_or(last, |index| index.saturating_sub(1))); }
            self.search_open = true;
        }
        if entered {
            let choice = self.highlighted.filter(|_| self.search_open).and_then(|index| self.results().get(index)).cloned();
            match choice {
                Some(aircraft) => self.choose(aircraft),
                None if enough && !matches!(self.search, Search::Waiting) => { self.search_now(); ui.memory_mut(|memory| memory.request_focus(id)); }
                None => ui.memory_mut(|memory| memory.request_focus(id)),
            }
        }
        if self.search_open && !matches!(self.search, Search::Idle) { self.search_results(ui, rect, up || down); }
    }

    /// `moved` means the arrow keys just chose another aircraft, which must then be in view.
    fn search_results(&mut self, ui: &Ui, under: Rect, moved: bool) {
        let mut chosen = None;
        let mut retry = false;
        let highlighted = self.highlighted;
        let height = (ui.ctx().content_rect().bottom() - under.bottom() - 60.0).max(120.0);
        let area = egui::Area::new(Id::unique("search-results")).order(egui::Order::Foreground).fixed_pos(under.left_bottom() + vec2(0.0, 6.0)).show(ui.ctx(), |ui| {
            egui::Frame::new().fill(theme::RAISED).stroke(Stroke::new(1.0, theme::LINE)).corner_radius(10.0).inner_margin(4.0).show(ui, |ui| {
                ui.set_width(under.width() - 10.0);
                let mut list = |ui: &mut Ui, found: &[Aircraft]| for (index, aircraft) in found.iter().enumerate() {
                    let response = aircraft_row(ui, aircraft, highlighted == Some(index));
                    if moved && highlighted == Some(index) { response.scroll_to_me(None); }
                    if response.clicked() { chosen = Some(aircraft.clone()); }
                };
                let message = |ui: &mut Ui, text: &str| { egui::Frame::new().inner_margin(10.0).show(ui, |ui| paragraph(ui, text)); };
                let section = |ui: &mut Ui, text: &str| { egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 6, bottom: 2 }).show(ui, |ui| ui.label(RichText::new(text).font(theme::medium(13.0)).color(theme::TEXT))); };
                growing_scroll(height).show(ui, |ui| match &self.search {
                    Search::Idle => {}
                    Search::Waiting => message(ui, "Searching"),
                    Search::Failed(text) => {
                        message(ui, text);
                        retry = button(ui, "Try again", false).clicked();
                    }
                    Search::Found(found) if found.is_empty() => message(ui, "No aircraft found. Callsigns must match exactly. You can also try a six-character ICAO24 code, or put reg: before a registration. For a route, enter two airport codes, such as LHR-JFK."),
                    Search::Found(found) => {
                        list(ui, &found[..found.len().min(MAX_RESULTS)]);
                        if found.len() > MAX_RESULTS { message(ui, &format!("Showing {MAX_RESULTS} of {} matches", found.len())); }
                    }
                    Search::Route => match &self.route_search.state {
                        route_search::State::Waiting => message(ui, "Searching"),
                        route_search::State::Message(text) => message(ui, text),
                        route_search::State::Found { from, to, live, scheduled } => {
                            egui::Frame::new().inner_margin(10.0).show(ui, |ui| {
                                ui.label(RichText::new(format!("{} to {}", from.code, to.code)).font(theme::mono_medium(16.0)).color(theme::TEXT));
                                paragraph(ui, &format!("{} to {}", from.name, to.name));
                            });
                            section(ui, "Live now");
                            match live {
                                Part::Waiting => message(ui, "Searching"),
                                Part::Failed(text) => { message(ui, text); retry |= ui.push_id("live", |ui| button(ui, "Try again", false).clicked()).inner; }
                                Part::Ready(found) if found.is_empty() => message(ui, "No live aircraft found. Not every flight has a listed route or is in range of a receiver."),
                                Part::Ready(found) => list(ui, found),
                            }
                            section(ui, "Scheduled");
                            match scheduled {
                                Part::Waiting => message(ui, "Searching"),
                                Part::Failed(text) => { message(ui, text); retry |= ui.push_id("scheduled", |ui| button(ui, "Try again", false).clicked()).inner; }
                                Part::Ready(None) => message(ui, "Timetables are not set up on this Worker"),
                                Part::Ready(Some(flights)) => {
                                    if flights.is_empty() { message(ui, "No departures found in the next day"); }
                                    for flight in flights { flight_row(ui, flight); }
                                    egui::Frame::new().inner_margin(10.0).show(ui, |ui| {
                                        if !flights.is_empty() { paragraph(ui, "Times are local to each airport."); }
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 0.0;
                                            paragraph(ui, "Timetable from ");
                                            ui.hyperlink_to(RichText::new("AeroDataBox").font(theme::sans(12.0)).color(theme::TEXT).underline(), "https://aerodatabox.com/");
                                        });
                                    });
                                }
                            }
                        }
                    },
                });
            });
        });
        if retry { self.search_now(); }
        if let Some(aircraft) = chosen { self.choose(aircraft); }
        let outside = ui.input(|input| input.pointer.any_pressed() && input.pointer.interact_pos().is_some_and(|at| !area.response.rect.contains(at) && !under.contains(at)));
        if outside { self.search_open = false; }
    }

    // ---- Map ----

    fn map_view(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let (response, changed) = self.map.show(ui);
        if let Some((to, zoom)) = self.flight.take() { self.map.fly_to(to, zoom); ui.ctx().request_repaint(); }
        if changed && self.loaded_at.is_some() { self.refresh_at = Instant::now() + SETTLE; }

        self.glides.retain(|_, (_, start)| start.elapsed() < GLIDE);
        if !self.glides.is_empty() { ui.ctx().request_repaint(); }
        let pointer = response.hover_pos().filter(|_| response.hovered());
        let hovered = self.paint_aircraft(ui, rect, pointer);
        // A click on empty map closes the details.
        if response.clicked() { self.select(hovered.clone()); }
        ui.ctx().set_cursor_icon(match (&hovered, response.dragged()) {
            (_, true) => egui::CursorIcon::Grabbing,
            (Some(_), _) => egui::CursorIcon::PointingHand,
            _ => return self.map_controls(ui, rect),
        });
        self.map_controls(ui, rect);
    }

    /// Draws every aircraft and returns the one under the pointer.
    fn paint_aircraft(&self, ui: &Ui, rect: Rect, pointer: Option<Pos2>) -> Option<String> {
        let painter = ui.painter_at(rect);
        let size = match self.map.zoom { z if z < 4.0 => 12.0, z if z < 6.0 => 16.0, z if z < 8.0 => 20.0, _ => 24.0 };
        let selected = self.selected.as_deref();
        let extra = self.pinned.iter().filter(|pinned| !self.list.iter().any(|aircraft| aircraft.hex == pinned.hex));
        let placed: Vec<(&Aircraft, Pos2)> = self.list.iter().chain(extra)
            .filter(|aircraft| self.shown(aircraft) || selected == Some(aircraft.hex.as_str()))
            .map(|aircraft| (aircraft, self.map.screen(self.position(aircraft))))
            .filter(|(_, at)| rect.expand(size).contains(*at))
            .collect();
        let hovered = pointer.and_then(|pointer| placed.iter()
            .map(|(aircraft, at)| (aircraft, at, at.distance(pointer)))
            .filter(|(_, _, distance)| *distance <= size.max(14.0) * 0.75)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(aircraft, at, _)| (*aircraft, *at)));

        for (aircraft, at) in &placed {
            if selected == Some(aircraft.hex.as_str()) { continue; }
            let fade = if aircraft.age().is_some_and(|age| age > STALE_SECONDS) { 0.45 } else { 1.0 };
            let color = altitude_color(aircraft.altitude).gamma_multiply(fade);
            let heading = aircraft.track.unwrap_or(0.0);
            if aircraft.altitude == Altitude::Unknown {
                theme::paint_plane(&painter, *at, size, heading, theme::SURFACE, Stroke::new(1.4, color));
            } else {
                theme::paint_plane(&painter, *at, size, heading, color, Stroke::new(1.6, theme::DEEP));
            }
        }
        if let Some((aircraft, at)) = placed.iter().find(|(aircraft, _)| selected == Some(aircraft.hex.as_str())) {
            map::ring(&painter, *at, size * 0.8 + 2.0, theme::ACCENT);
            theme::paint_plane(&painter, *at, size, aircraft.track.unwrap_or(0.0), theme::ACCENT, Stroke::new(1.6, theme::DEEP));
        }
        let (aircraft, at) = hovered?;
        if selected != Some(aircraft.hex.as_str()) { map::ring(&painter, at, size * 0.8 + 2.0, theme::TEXT); }
        let name = painter.layout_no_wrap(aircraft.name().to_uppercase(), theme::mono_medium(13.0), theme::TEXT);
        let kind = if aircraft.kind.is_empty() { String::new() } else { format!("{} · ", aircraft.kind) };
        let detail = painter.layout_no_wrap(format!("{kind}{}", altitude_text(aircraft.altitude)), theme::sans(12.0), theme::TEXT_2);
        let label = vec2(name.size().x.max(detail.size().x) + 20.0, name.size().y + detail.size().y + 12.0);
        let mut corner = at + vec2(size * 0.8 + 10.0, -label.y / 2.0);
        if corner.x + label.x > rect.right() - 8.0 { corner.x = at.x - size * 0.8 - 10.0 - label.x; }
        corner.y = corner.y.clamp(rect.top() + 8.0, (rect.bottom() - 8.0 - label.y).max(rect.top() + 8.0));
        painter.rect(Rect::from_min_size(corner, label), 6.0, theme::RAISED, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
        let below = corner + vec2(10.0, 6.0 + name.size().y);
        painter.galley(corner + vec2(10.0, 6.0), name, theme::TEXT);
        painter.galley(below, detail, theme::TEXT_2);
        Some(aircraft.hex.clone())
    }

    fn map_controls(&mut self, ui: &mut Ui, map: Rect) {
        // Area card
        let message = match &self.failure {
            _ if self.list.is_empty() && (self.loading || (self.loaded_at.is_none() && self.failure.is_none())) => Some("Finding aircraft nearby"),
            Some(failure) => Some(failure.message.as_str()),
            None => None,
        };
        let message = message.map(|text| ui.painter().layout(text.into(), theme::sans(13.0), theme::TEXT_2, 272.0));
        let extra = message.as_ref().map_or(0.0, |text| text.size().y + 12.0);
        let card = Rect::from_min_size(map.min + Vec2::splat(16.0), vec2(304.0, 162.0 + extra));
        ui.interact(card, Id::unique("area-card"), Sense::click_and_drag());
        ui.painter().rect(card, 12.0, theme::SURFACE, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
        let inner = card.shrink(16.0);
        let count = if self.loaded_at.is_some() { fields::number(self.list.len() as f64, 0) } else { "–".into() };
        let number = ui.painter().text(inner.left_top() - vec2(0.0, 5.0), Align2::LEFT_TOP, count, theme::medium(28.0), theme::TEXT);
        ui.painter().text(pos2(number.right() + 8.0, number.bottom() - 6.0), Align2::LEFT_BOTTOM, "aircraft in this area", theme::sans(13.0), theme::TEXT_2);

        if let Some(text) = message { ui.painter().galley(inner.min + vec2(0.0, 36.0), text, theme::TEXT_2); }

        let inner = Rect::from_min_max(inner.min + vec2(0.0, extra), inner.max);
        let track = Rect::from_min_size(inner.min + vec2(0.0, 36.0), vec2(inner.width(), 34.0));
        ui.painter().rect_filled(track, 8.0, theme::DEEP);
        let mut left = track.left() + 3.0;
        for (filter, label, width) in [(Filter::All, "All", 66.0), (Filter::Airborne, "Airborne", 96.0), (Filter::Ground, "On ground", 104.0)] {
            let rect = Rect::from_min_size(pos2(left, track.top() + 3.0), vec2(width, 28.0));
            left += width;
            let response = ui.interact(rect, Id::unique(("filter", label)), Sense::click());
            let on = self.filter == filter;
            if on { ui.painter().rect_filled(rect, 5.0, theme::HOVER); }
            focus_ring(ui, &response, rect, 5.0);
            let color = if on || response.hovered() { theme::TEXT } else { theme::TEXT_2 };
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, if on { theme::medium(13.0) } else { theme::sans(13.0) }, color);
            response.widget_info(|| egui::WidgetInfo::selected(Role::RadioButton, true, on, label));
            if response.clicked() { self.filter = filter; }
        }

        ui.painter().text(inner.left_top() + vec2(0.0, 82.0), Align2::LEFT_TOP, "Altitude, ft", theme::sans(12.0), theme::TEXT_2);
        let width = inner.width() / 5.0;
        for (index, (label, color)) in [("Ground", theme::ALT_GROUND), ("0–10k", theme::ALT_LOW), ("10–20k", theme::ALT_MID), ("20–30k", theme::ALT_HIGH), ("30k+", theme::ALT_CRUISE)].into_iter().enumerate() {
            let at = inner.left_top() + vec2(index as f32 * width, 103.0);
            ui.painter().rect_filled(Rect::from_min_size(at, vec2(width - 4.0, 4.0)), 2.0, color);
            ui.painter().text(at + vec2(0.0, 9.0), Align2::LEFT_TOP, label, theme::sans(12.0), theme::TEXT_2);
        }

        // Zoom, location and home
        let tools = Rect::from_min_size(pos2(map.left() + 16.0, map.bottom() - 16.0 - 152.0), vec2(42.0, 152.0));
        ui.interact(tools, Id::unique("map-tools"), Sense::click_and_drag());
        ui.painter().rect(tools, 10.0, theme::SURFACE, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
        let place = |row: f32| Rect::from_center_size(pos2(tools.center().x, tools.top() + 22.0 + row * 36.0), Vec2::splat(34.0));
        if icon_button(ui, place(0.0), Icon::Plus, "Zoom in").clicked() { self.map.zoom_by(1.0); }
        if icon_button(ui, place(1.0), Icon::Minus, "Zoom out").clicked() { self.map.zoom_by(-1.0); }
        if icon_button(ui, place(2.0), Icon::Locate, "Go to my location").clicked() { self.locate(ui.ctx()); }
        if icon_button(ui, place(3.0), Icon::Home, "Reset the view").clicked() { self.go_home(); }

        // Map credit
        let links = [("OpenFreeMap", "https://openfreemap.org"), ("© OpenMapTiles", "https://www.openmaptiles.org/"), ("Data from OpenStreetMap", "https://www.openstreetmap.org/copyright")];
        let sizes = links.map(|(text, _)| ui.painter().layout_no_wrap(text.into(), theme::sans(12.0), theme::TEXT_2).size().x);
        let total = sizes.iter().sum::<f32>() + 16.0 + 16.0;
        let credit = Rect::from_min_max(pos2(map.right() - total, map.bottom() - 24.0), map.max);
        ui.painter().rect_filled(credit, egui::CornerRadius { nw: 6, ..Default::default() }, theme::SURFACE.gamma_multiply(0.85));
        let mut left = credit.left() + 8.0;
        for ((text, url), width) in links.into_iter().zip(sizes) {
            let rect = Rect::from_min_size(pos2(left, credit.top()), vec2(width, credit.height()));
            ui.put(rect, egui::Hyperlink::from_label_and_url(RichText::new(text).font(theme::sans(12.0)).color(theme::TEXT_2), url));
            left += width + 8.0;
        }
    }

    fn go_home(&mut self) { self.flight = Some((World::new(HOME.0, HOME.1), HOME.2)); }

    // ---- Details panel ----

    fn panel(&mut self, ui: &mut Ui) {
        let Some(aircraft) = self.selected().cloned() else { return };
        if self.details.as_ref().is_none_or(|details| details.hex != aircraft.hex || details.received != aircraft.received) {
            let (sections, missing) = fields::describe(&aircraft.raw);
            self.details = Some(Details { hex: aircraft.hex.clone(), received: aircraft.received, sections, missing, emergency: fields::is_emergency(&aircraft.raw) });
        }
        self.photos.show(ui.ctx(), &aircraft);
        self.routes.show(&aircraft);

        let rect = ui.max_rect();
        ui.painter().vline(rect.left() + 0.5, rect.y_range(), Stroke::new(1.0, theme::LINE));
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), 48.0));
        ui.painter().text(header.left_center() + vec2(16.0, 0.0), Align2::LEFT_CENTER, "Aircraft details", theme::medium(14.0), theme::TEXT);
        if icon_button(ui, Rect::from_center_size(header.right_center() - vec2(26.0, 0.0), Vec2::splat(32.0)), Icon::Close, "Close details").clicked() { self.select(None); }

        let footer = Rect::from_min_max(pos2(rect.left() + 1.0, rect.bottom() - 92.0), rect.max);
        ui.painter().hline(footer.x_range(), footer.top(), Stroke::new(1.0, theme::LINE));
        let line = footer.top() + 20.0;
        ui.painter().text(pos2(footer.left() + 15.0, line), Align2::LEFT_CENTER, "ADS-B community network", theme::sans(12.0), theme::TEXT_2);
        ui.painter().text(pos2(footer.right() - 16.0, line), Align2::RIGHT_CENTER, age_text(aircraft.age()), theme::sans(12.0), theme::TEXT_2);
        let action = Rect::from_min_max(footer.min + vec2(15.0, 38.0), footer.max - Vec2::splat(16.0));
        if button_at(ui, action, "Center on aircraft", true).clicked() { self.center_on_selected(9.0); }

        let body = Rect::from_min_max(pos2(rect.left() + 1.0, header.bottom()), pos2(rect.right(), footer.top()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(body.intersect(ui.clip_rect()));
            let mut area = egui::ScrollArea::vertical().id_salt("details").auto_shrink(false);
            if let Some(offset) = self.scroll_to.take() { area = area.vertical_scroll_offset(offset); }
            area.show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin { left: 15, right: 16, top: 0, bottom: 16 }).show(ui, |ui| self.panel_body(ui, &aircraft));
            });
        });
    }

    fn panel_body(&mut self, ui: &mut Ui, aircraft: &Aircraft) {
        self.photo(ui);
        ui.add_space(16.0);
        let emergency = self.details.as_ref().is_some_and(|details| details.emergency);
        flight_strip(ui, aircraft, emergency);
        ui.add_space(8.0);
        let leg = self.routes.leg(aircraft);
        if let Some((from, to)) = leg { route_strip(ui, from, to); ui.add_space(8.0); }
        paragraph(ui, if self.routes.loading { "Looking for a route" } else if leg.is_some() { "Looked up from the callsign, so it may be wrong" } else { "No route found" });
        ui.add_space(8.0);

        let code = aircraft.hex.to_uppercase();
        let row = data_row(ui, "ICAO24", &code, 36.0);
        if icon_button(ui, Rect::from_center_size(row.right_center() - vec2(12.0, 0.0), Vec2::splat(28.0)), Icon::Copy, "Copy ICAO24").clicked() {
            ui.ctx().copy_text(code);
            self.say("ICAO24 copied");
        }

        let Some(details) = &self.details else { return };
        for section in &details.sections {
            heading(ui, section.title);
            for (label, value) in &section.rows { data_row(ui, label, value, 0.0); }
        }
        ui.add_space(16.0);
        if !details.missing.is_empty() {
            let (count, list) = (details.missing.len(), details.missing.join(", "));
            let text = format!("{count} {} not received", if count == 1 { "field" } else { "fields" });
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
            focus_ring(ui, &response, rect, 6.0);
            let color = if response.hovered() { theme::TEXT } else { theme::TEXT_2 };
            ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, &text, theme::sans(13.0), color);
            theme::paint_icon(ui.painter(), rect.right_center() - vec2(9.0, 0.0), if self.show_missing { Icon::Minus } else { Icon::Plus }, color);
            describe(&response, Role::Button, &text);
            if response.clicked() { self.show_missing = !self.show_missing; }
            if self.show_missing { paragraph(ui, &list); }
            ui.add_space(12.0);
        }
        if button(ui, "Copy raw data", false).clicked() {
            ui.ctx().copy_text(serde_json::to_string_pretty(&aircraft.raw).unwrap_or_default());
            self.say("Raw data copied");
        }
    }

    fn photo(&self, ui: &mut Ui) {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, (width / 1.5).round()), Sense::click());
        ui.painter().rect_filled(rect, 8.0, theme::RAISED);
        ui.add_space(8.0);
        let State::Ready(photo) = &self.photos.state else {
            theme::paint_plane(ui.painter(), rect.center(), 72.0, 45.0, theme::HOVER, Stroke::NONE);
            paragraph(ui, if matches!(self.photos.state, State::Loading) { "Looking for a photo" } else { "No photo available" });
            return;
        };
        // Fill the frame without stretching, trimming whichever sides stick out.
        let size = photo.texture.resolution_vec2();
        let ratio = (size.x / size.y) / rect.aspect_ratio();
        let kept = if ratio > 1.0 { vec2(1.0 / ratio, 1.0) } else { vec2(1.0, ratio) };
        egui::Image::new(&photo.texture).uv(Rect::from_center_size(pos2(0.5, 0.5), kept)).corner_radius(8.0).paint_at(ui, rect);
        focus_ring(ui, &response, rect, 8.0);
        describe(&response, Role::Link, photo.caption.as_deref().unwrap_or("Photo of this aircraft"));
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(&photo.source)); }
        if let Some(caption) = &photo.caption { paragraph(ui, caption); }
        ui.horizontal_wrapped(|ui| {
            let plain = |text: &str| RichText::new(text).font(theme::sans(12.0)).color(theme::TEXT_2);
            let linked = |text: &str| RichText::new(text).font(theme::sans(12.0)).color(theme::TEXT).underline();
            ui.label(plain("Photo: "));
            match &photo.license {
                Some((name, url)) => { ui.hyperlink_to(linked(&photo.author), &photo.source); ui.label(plain(", ")); ui.hyperlink_to(linked(name), url); }
                None => { ui.hyperlink_to(linked(&format!("{}, Planespotters.net", photo.author)), &photo.source); }
            }
        });
    }

    // ---- Status bar, dialogs, toast ----

    fn status_bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, theme::LINE));
        let y = rect.center().y;
        let updated = self.loaded_at.map(|at| at.elapsed().as_secs_f64());
        let (text, color) = match (&self.failure, updated) {
            (Some(_), None) => ("Waiting for data connection".into(), theme::ACCENT),
            (Some(_), Some(age)) => (format!("Last update {}", age_text(Some(age))), theme::ACCENT),
            (None, None) => ("Finding aircraft nearby".into(), theme::ACCENT),
            (None, Some(_)) if self.list.is_empty() => ("No recent positions in this area".into(), theme::TEXT_3),
            (None, Some(age)) => (format!("Updated {}", age_text(Some(age))), theme::GOOD),
        };
        painter.circle_filled(pos2(rect.left() + 20.0, y), 3.5, color);
        let status = painter.text(pos2(rect.left() + 31.0, y), Align2::LEFT_CENTER, text, theme::sans(13.0), theme::TEXT);
        let left = self.refresh_at.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u64;
        let next = if left == 0 { "Refreshing".into() } else { format!("Refresh in {}:{:02}", left / 60, left % 60) };
        let next = painter.text(pos2(status.right() + 16.0, y), Align2::LEFT_CENTER, next, theme::sans(13.0), theme::TEXT_2);

        let label = "Data and sources";
        let width = painter.layout_no_wrap(label.into(), theme::sans(13.0), theme::TEXT).size().x;
        let link = Rect::from_min_max(pos2(rect.right() - 16.0 - width, rect.top() + 4.0), pos2(rect.right() - 16.0, rect.bottom() - 4.0));
        let response = ui.interact(link, Id::unique("sources"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let words = painter.text(link.left_center(), Align2::LEFT_CENTER, label, theme::sans(13.0), theme::TEXT);
        painter.hline(words.x_range(), words.bottom(), Stroke::new(1.0, theme::TEXT_3));
        focus_ring(ui, &response, link.expand2(vec2(4.0, 0.0)), 4.0);
        describe(&response, Role::Button, label);
        if response.clicked() { self.dialog = Some(Dialog::Sources); }
        let note = if self.map.tiles.offline { "Map images are not loading" } else { "Coverage depends on community receivers" };
        let note = painter.layout_no_wrap(note.into(), theme::sans(13.0), theme::TEXT_2);
        let corner = pos2(link.left() - 24.0 - note.size().x, y - note.size().y / 2.0);
        if corner.x > next.right() + 24.0 { painter.galley(corner, note, theme::TEXT_2); }
    }

    fn show_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog else { return };
        let frame = egui::Frame::new().fill(theme::SURFACE).stroke(Stroke::new(1.0, theme::LINE)).corner_radius(14.0).inner_margin(24.0);
        let (mut close, mut save) = (false, false);
        let (id, title) = match dialog {
            Dialog::About => ("about-dialog", "About AirScope"),
            Dialog::Sources => ("sources-dialog", "Data and sources"),
            Dialog::Settings => ("settings-dialog", "Settings"),
        };
        let modal = egui::Modal::new(Id::unique(id)).frame(frame).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(460.0);
            // egui limits new areas to 400 points high unless told otherwise.
            ui.set_max_height((ctx.content_rect().height() - 100.0).max(240.0));
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
            ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, title, theme::medium(18.0), theme::TEXT);
            close = icon_button(ui, Rect::from_center_size(rect.right_center() - vec2(10.0, 0.0), Vec2::splat(32.0)), Icon::Close, "Close").clicked();
            ui.add_space(12.0);
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 160.0).max(200.0)).show(ui, |ui| match dialog {
                Dialog::About => about(ui),
                Dialog::Sources => sources(ui),
                Dialog::Settings => { save = settings_form(ui, &mut self.worker_text); updates_form(ui, &mut self.updates); }
            });
        });
        if save { self.save_settings(); }
        if close || modal.should_close() { self.dialog = None; }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some((message, since)) = &self.toast else { return };
        if since.elapsed() >= TOAST { self.toast = None; return; }
        ctx.request_repaint_after(TOAST.saturating_sub(since.elapsed()));
        egui::Area::new(Id::unique("toast")).order(egui::Order::Tooltip).interactable(false).pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(ctx.content_rect().center_bottom() - vec2(0.0, 56.0)).show(ctx, |ui| {
                egui::Frame::new().fill(theme::HOVER).stroke(Stroke::new(1.0, theme::LINE)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(14, 9)).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(message).font(theme::sans(13.0)).color(theme::TEXT)).extend());
                });
            });
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() { return; }
        if ctx.input(|input| input.key_pressed(Key::Escape)) {
            // egui has already taken the focus away, so give it back to an emptied search field.
            if self.search_focused { self.clear_search(); ctx.memory_mut(|memory| memory.request_focus(search_id())); }
            else if self.search_open { self.search_open = false; }
            else { self.select(None); }
        }
        if ctx.text_edit_focused() { return; }
        // Taken out of the input, or it would also be typed into the field. Some keyboards need Shift for it.
        let slash = ctx.input_mut(|input| {
            let before = input.events.len();
            input.events.retain(|event| !matches!(event, egui::Event::Text(text) if text == "/"));
            input.events.len() != before
        });
        if slash { ctx.memory_mut(|memory| memory.request_focus(search_id())); return; }
        let pressed = |key| ctx.input(|input| input.key_pressed(key));
        if pressed(Key::Home) { self.go_home(); }
        if pressed(Key::PageDown) { self.step_selection(1); }
        if pressed(Key::PageUp) { self.step_selection(-1); }
        if ctx.egui_wants_keyboard_input() { return; }
        let step = 120.0;
        for (key, offset) in [(Key::ArrowLeft, vec2(-step, 0.0)), (Key::ArrowRight, vec2(step, 0.0)), (Key::ArrowUp, vec2(0.0, -step)), (Key::ArrowDown, vec2(0.0, step))] {
            if pressed(key) { self.map.pan_by(offset); self.refresh_at = Instant::now() + SETTLE; }
        }
        if pressed(Key::Plus) || pressed(Key::Equals) { self.map.zoom_by(1.0); }
        if pressed(Key::Minus) { self.map.zoom_by(-1.0); }
        if pressed(Key::Enter) && self.selected.is_some() { self.center_on_selected(9.0); }
    }

    /// Moves the selection through the loaded aircraft from west to east.
    fn step_selection(&mut self, step: isize) {
        let mut order: Vec<&Aircraft> = self.list.iter().filter(|aircraft| self.shown(aircraft)).collect();
        if order.is_empty() { return; }
        order.sort_by(|a, b| a.lon.total_cmp(&b.lon).then_with(|| a.hex.cmp(&b.hex)));
        let current = self.selected.as_ref().and_then(|hex| order.iter().position(|aircraft| aircraft.hex == *hex));
        let next = match current { Some(index) => (index as isize + step).rem_euclid(order.len() as isize) as usize, None => 0 };
        let hex = order[next].hex.clone();
        self.select(Some(hex));
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive();
        // While minimized nothing is requested. The first frame after restoring catches up.
        if !ctx.input(|input| input.viewport().minimized.unwrap_or(false)) {
            self.refresh_if_due();
            let soonest = [Some(self.refresh_at), self.search_at].into_iter().flatten().min().map_or(REFRESH, |at| at.saturating_duration_since(Instant::now()));
            ctx.request_repaint_after(soonest.clamp(Duration::from_millis(20), Duration::from_secs(1)));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(feature = "capture")]
        crate::capture::step(self, &ctx);
        self.shortcuts(&ctx);
        let bar = egui::Frame::new().fill(theme::SURFACE);
        egui::Panel::top("top").exact_size(56.0).resizable(false).show_separator_line(false).frame(bar).show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status").exact_size(36.0).resizable(false).show_separator_line(false).frame(bar).show(ui, |ui| self.status_bar(ui));
        if self.selected().is_some() {
            egui::Panel::right("details").exact_size(360.0).resizable(false).show_separator_line(false).frame(bar).show(ui, |ui| self.panel(ui));
        }
        egui::CentralPanel::no_frame().show(ui, |ui| self.map_view(ui));
        self.show_dialog(&ctx);
        self.show_toast(&ctx);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] { theme::SURFACE.to_normalized_gamma_f32() }
}

#[cfg(feature = "capture")]
impl App {
    pub fn request_summary(&self) -> String { format!("{} at {:.2}, {:.2} within {} nmi", self.sequence, self.area.0, self.area.1, self.area.2) }
    pub fn take_capture(&mut self) -> crate::capture::Capture { std::mem::take(&mut self.capture) }
    pub fn put_capture(&mut self, capture: crate::capture::Capture) { self.capture = capture; }
}

// ---- Small pieces ----

/// Whether an aircraft missing from the latest answer can be explained by the area requested.
/// The margin is how far an airliner flies between two refreshes.
fn left_area(aircraft: &Aircraft, (lat, lon, radius): (f64, f64, u32)) -> bool {
    const MARGIN: f64 = 30.0;
    let (a, b) = (lat.to_radians(), aircraft.lat.to_radians());
    let half = ((b - a) / 2.0).sin().powi(2) + a.cos() * b.cos() * ((aircraft.lon - lon).to_radians() / 2.0).sin().powi(2);
    2.0 * 3440.065 * half.sqrt().min(1.0).asin() > f64::from(radius) - MARGIN
}

fn search_id() -> Id { Id::unique("search") }

fn search_key(query: &str) -> String { query.trim().to_uppercase() }

/// A point on the way between two places, the short way around the world. Starts fast and settles.
fn glide(from: World, to: World, progress: f64) -> World {
    let eased = 1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(3);
    let across = to.x - from.x;
    World { x: from.x + (across - across.round()) * eased, y: from.y + (to.y - from.y) * eased }
}

fn altitude_color(altitude: Altitude) -> Color32 {
    match altitude {
        Altitude::Ground | Altitude::Unknown => theme::ALT_GROUND,
        Altitude::Feet(feet) if feet < 10_000.0 => theme::ALT_LOW,
        Altitude::Feet(feet) if feet < 20_000.0 => theme::ALT_MID,
        Altitude::Feet(feet) if feet < 30_000.0 => theme::ALT_HIGH,
        Altitude::Feet(_) => theme::ALT_CRUISE,
    }
}

fn altitude_text(altitude: Altitude) -> String {
    match altitude {
        Altitude::Ground => "On ground".into(),
        Altitude::Feet(feet) => format!("{} ft", fields::number(feet, 0)),
        Altitude::Unknown => "Unknown".into(),
    }
}

fn age_text(age: Option<f64>) -> String {
    match age.filter(|age| age.is_finite() && *age >= 0.0) {
        None => "Age unavailable".into(),
        Some(age) if age < 60.0 => format!("{} sec ago", age as u64),
        Some(age) if age < 3600.0 => format!("{} min ago", (age / 60.0) as u64),
        Some(age) => format!("{} hr ago", (age / 3600.0) as u64),
    }
}

/// Tells screen readers what a painted widget is.
fn describe(response: &Response, role: Role, label: &str) {
    response.widget_info(|| egui::WidgetInfo::labeled(role, true, label));
}

fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: f32) {
    if response.has_focus() { ui.painter().rect_stroke(rect, radius, Stroke::new(2.0, theme::ACCENT), StrokeKind::Inside); }
}

fn icon_button(ui: &mut Ui, rect: Rect, icon: Icon, label: &str) -> Response {
    let response = ui.interact(rect, ui.scope_id().with(("icon", label)), Sense::click());
    if response.hovered() { ui.painter().rect_filled(rect, 8.0, theme::HOVER); }
    focus_ring(ui, &response, rect, 8.0);
    theme::paint_icon(ui.painter(), rect.center(), icon, if response.hovered() { theme::TEXT } else { theme::TEXT_2 });
    describe(&response, Role::Button, label);
    response.on_hover_text(RichText::new(label).font(theme::sans(12.0)))
}

fn button(ui: &mut Ui, label: &str, primary: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    button_at(ui, rect, label, primary)
}

fn button_at(ui: &mut Ui, rect: Rect, label: &str, primary: bool) -> Response {
    let response = ui.interact(rect, ui.scope_id().with(("button", label)), Sense::click());
    let (fill, color) = match (primary, response.hovered()) {
        (true, false) => (theme::ACCENT, theme::ON_ACCENT),
        (true, true) => (theme::ACCENT_HOVER, theme::ON_ACCENT),
        (false, false) => (theme::RAISED, theme::TEXT),
        (false, true) => (theme::HOVER, theme::TEXT),
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    if !primary { ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, theme::LINE), StrokeKind::Inside); }
    if response.has_focus() { ui.painter().rect_stroke(rect.shrink(3.0), 6.0, Stroke::new(2.0, if primary { theme::ON_ACCENT } else { theme::ACCENT }), StrokeKind::Inside); }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, theme::medium(14.0), color);
    describe(&response, Role::Button, label);
    response
}

/// A floating panel remembers its last size, which would stop a list inside it from growing when more arrives.
fn growing_scroll(height: f32) -> egui::ScrollArea {
    egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height)
}

/// One aircraft in the search results.
fn aircraft_row(ui: &mut Ui, aircraft: &Aircraft, highlighted: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    if response.hovered() || highlighted { ui.painter().rect_filled(rect, 6.0, theme::HOVER); }
    focus_ring(ui, &response, rect, 6.0);
    let kind = if aircraft.kind.is_empty() { String::new() } else { format!(" · {}", aircraft.kind) };
    let detail = format!("{}{kind}", aircraft.hex.to_uppercase());
    let (name, font) = if aircraft.callsign.is_empty() { ("No callsign".to_string(), theme::medium(14.0)) } else { (aircraft.callsign.to_uppercase(), theme::mono_medium(14.0)) };
    theme::paint_plane(ui.painter(), rect.left_center() + vec2(20.0, 0.0), 18.0, 0.0, theme::TEXT_2, Stroke::NONE);
    ui.painter().text(rect.left_top() + vec2(40.0, 5.0), Align2::LEFT_TOP, &name, font, theme::TEXT);
    ui.painter().text(rect.left_bottom() + vec2(40.0, -5.0), Align2::LEFT_BOTTOM, &detail, theme::sans(12.0), theme::TEXT_2);
    ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, altitude_text(aircraft.altitude), theme::mono(13.0), theme::TEXT_2);
    describe(&response, Role::Button, &format!("{name}, {detail}"));
    response
}

/// One departure from a timetable.
fn flight_row(ui: &mut Ui, flight: &api::Flight) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    let times = [&flight.departs, &flight.arrives].into_iter().filter(|time| !time.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" – ");
    let times_at = ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, &times, theme::mono(13.0), theme::TEXT_2);
    let painter = ui.painter().with_clip_rect(Rect::from_min_max(rect.min, pos2(times_at.left() - 8.0, rect.bottom())).intersect(ui.clip_rect()));
    painter.text(rect.left_top() + vec2(10.0, 5.0), Align2::LEFT_TOP, &flight.number, theme::mono_medium(14.0), theme::TEXT);
    painter.text(rect.left_bottom() + vec2(10.0, -5.0), Align2::LEFT_BOTTOM, &flight.airline, theme::sans(12.0), theme::TEXT_2);
    describe(&response, Role::Label, &format!("{}, {}, {times}", flight.number, flight.airline));
}

fn paragraph(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::sans(12.0)).color(theme::TEXT_2).line_height(Some(18.0))).wrap());
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(20.0);
    ui.label(RichText::new(text).font(theme::medium(14.0)).color(theme::TEXT));
    ui.add_space(4.0);
}

/// One label and value. `reserved` leaves room at the right for a button.
fn data_row(ui: &mut Ui, label: &str, value: &str, reserved: f32) -> Rect {
    let width = ui.available_width();
    let name = ui.painter().layout(label.into(), theme::sans(13.0), theme::TEXT_2, width * 0.55);
    let mut job = LayoutJob::simple(value.into(), theme::mono(13.5), theme::TEXT, width - reserved - name.size().x - 16.0);
    job.halign = Align::RIGHT;
    let value_text = ui.painter().layout_job(job);
    let height = (name.size().y.max(value_text.size().y) + 16.0).max(36.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.painter().galley(pos2(rect.left(), rect.center().y - name.size().y / 2.0), name, theme::TEXT_2);
    ui.painter().galley(pos2(rect.right() - reserved, rect.center().y - value_text.size().y / 2.0), value_text, theme::TEXT);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme::LINE));
    describe(&response, Role::Label, &format!("{label}: {value}"));
    rect
}

/// The identity block, laid out like a controller's paper flight strip.
fn flight_strip(ui: &mut Ui, aircraft: &Aircraft, emergency: bool) {
    let or = |text: &str, fallback: &str| if text.is_empty() { fallback.to_string() } else { text.to_uppercase() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 114.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, theme::PAPER);
    let column = rect.width() / 3.0;
    let middle = rect.top() + 58.0;
    let line = Stroke::new(1.0, theme::PAPER_LINE);
    painter.hline(rect.x_range(), middle, line);
    painter.vline(rect.left() + column * 2.0, rect.y_range(), line);
    painter.vline(rect.left() + column, middle..=rect.bottom(), line);
    let callsign = if aircraft.callsign.is_empty() { ("No callsign".to_string(), theme::medium(18.0)) } else { (aircraft.callsign.to_uppercase(), theme::mono_medium(22.0)) };
    let small = || theme::mono_medium(14.0);
    let squawk_color = if emergency { theme::INK_BAD } else { theme::INK };
    let cells: [(&str, (String, FontId), Pos2, f32, Color32); 5] = [
        ("Callsign", callsign, rect.min, column * 2.0, theme::INK),
        ("Altitude", (altitude_text(aircraft.altitude), small()), pos2(rect.left() + column * 2.0, rect.top()), column, theme::INK),
        ("Registration", (or(&aircraft.registration, "Unknown"), small()), pos2(rect.left(), middle), column, theme::INK),
        ("Type", (or(&aircraft.kind, "Unknown"), small()), pos2(rect.left() + column, middle), column, theme::INK),
        ("Squawk", (or(&aircraft.squawk, "Unknown"), small()), pos2(rect.left() + column * 2.0, middle), column, squawk_color),
    ];
    let mut spoken = Vec::new();
    for (label, (value, font), corner, width, color) in cells {
        painter.text(corner + vec2(12.0, 7.0), Align2::LEFT_TOP, label, theme::sans(12.0), theme::INK_2);
        let painter = painter.with_clip_rect(Rect::from_min_size(corner, vec2(width - 4.0, 58.0)).intersect(painter.clip_rect()));
        painter.text(pos2(corner.x + 12.0, corner.y + 37.0), Align2::LEFT_CENTER, &value, font, color);
        spoken.push(format!("{label}: {value}"));
    }
    describe(&response, Role::Label, &spoken.join(", "));
}

/// Departure and arrival side by side, on the same paper as the flight strip.
fn route_strip(ui: &mut Ui, from: &Stop, to: &Stop) {
    let width = ui.available_width();
    let column = width / 2.0;
    let names = [from, to].map(|stop| ui.painter().layout(stop.name.clone(), theme::sans(12.0), theme::INK_2, column - 20.0));
    let height = 54.0 + names.iter().map(|name| name.size().y).fold(0.0, f32::max) + 8.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, theme::PAPER);
    painter.vline(rect.left() + column, rect.y_range(), Stroke::new(1.0, theme::PAPER_LINE));
    for (index, ((label, stop), name)) in [("From", from), ("To", to)].into_iter().zip(names).enumerate() {
        let corner = rect.min + vec2(column * index as f32 + 12.0, 0.0);
        painter.text(corner + vec2(0.0, 7.0), Align2::LEFT_TOP, label, theme::sans(12.0), theme::INK_2);
        painter.text(corner + vec2(0.0, 37.0), Align2::LEFT_CENTER, &stop.code, theme::mono_medium(22.0), theme::INK);
        painter.galley(corner + vec2(0.0, 54.0), name, theme::INK_2);
    }
    describe(&response, Role::Label, &format!("From: {}, {}, To: {}, {}", from.code, from.name, to.code, to.name));
}

fn text_block(ui: &mut Ui, title: &str, body: &str, links: &[(&str, &str)]) {
    if !title.is_empty() { ui.label(RichText::new(title).font(theme::medium(14.0)).color(theme::TEXT)); ui.add_space(4.0); }
    ui.add(egui::Label::new(RichText::new(body).font(theme::sans(14.0)).color(theme::TEXT_2).line_height(Some(21.0))).wrap());
    if !links.is_empty() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| for (text, url) in links {
            ui.hyperlink_to(RichText::new(*text).font(theme::sans(13.0)).color(theme::TEXT).underline(), *url);
            ui.add_space(14.0);
        });
    }
    ui.add_space(16.0);
}

/// Returns whether the button was pressed.
fn settings_form(ui: &mut Ui, address: &mut String) -> bool {
    text_block(ui, "", "You can send aircraft requests through your own Cloudflare Worker. Leave this blank to use the default connection.", &[]);
    let label = ui.label(RichText::new("Cloudflare Worker URL").font(theme::sans(13.0)).color(theme::TEXT));
    ui.add_space(6.0);
    let frame = egui::Frame::new().fill(theme::DEEP).stroke(Stroke::new(1.0, theme::LINE)).corner_radius(8.0).inner_margin(egui::Margin::symmetric(10, 9));
    let hint = RichText::new("https://airscope-api.example.workers.dev").font(theme::sans(14.0)).color(theme::TEXT_3);
    let field = egui::TextEdit::singleline(address).font(theme::sans(14.0)).frame(frame).desired_width(f32::INFINITY).char_limit(300).hint_text(hint);
    let field = ui.add(field).labelled_by(label.id);
    focus_ring(ui, &field, field.rect, 8.0);
    ui.add_space(14.0);
    let save = button(ui, "Save connection", true).clicked();
    ui.add_space(14.0);
    text_block(ui, "", "Setup instructions are in the repository README.", &[("Source code", "https://github.com/advik1710/AirScope")]);
    save
}

fn updates_form(ui: &mut Ui, updates: &mut Updates) {
    text_block(ui, "Updates", &format!("You have version {}. Checking asks GitHub for the latest release.", updates::VERSION), &[]);
    if button(ui, "Check for updates", false).clicked() { updates.check(); }
    ui.add_space(12.0);
    match &updates.state {
        updates::State::Idle => {}
        updates::State::Checking => text_block(ui, "", "Checking for updates", &[]),
        updates::State::Current => text_block(ui, "", "You have the latest version.", &[]),
        updates::State::Failed => text_block(ui, "", "Could not check for updates. Try again later.", &[]),
        updates::State::Newer { version, url } => text_block(ui, "", &format!("Version {version} is available. Download it, then replace the airscope.exe you use now."), &[("Download", url), ("What's new", &format!("{}/latest", updates::RELEASES))]),
    }
}

// The website shows the same text in frontend/js/app.js, apart from what differs in how each one connects.
fn about(ui: &mut Ui) {
    text_block(ui, "", "AirScope is a free, ad-free, open-source view of aircraft positions reported by a global community of radio receivers.", &[]);
    text_block(ui, "", "Coverage is not complete or guaranteed. Aircraft may be missing, delayed or have fields unavailable. Do not use it for navigation or safety decisions.", &[]);
    text_block(ui, "Keyboard", "/ searches and Esc closes. Arrow keys move the map, + and − zoom, and Home resets the view. Page Down and Page Up step through the aircraft, and Enter centers the selected one.", &[]);
    text_block(ui, "Licenses", "AirScope code is MIT licensed. The IBM Plex fonts use the SIL Open Font License 1.1. Interface icons are from Lucide, under the ISC license.", &[("Source code", "https://github.com/advik1710/AirScope"), ("Font license", "https://github.com/IBM/plex/blob/master/LICENSE.txt"), ("Lucide", "https://lucide.dev/")]);
    text_block(ui, "", concat!("Version ", env!("CARGO_PKG_VERSION")), &[]);
}

fn sources(ui: &mut Ui) {
    text_block(ui, "Aircraft data", "ADS-B and Mode S reports gathered by volunteer receivers, under the Open Database License 1.0. The center of the map, or what you search for, is sent to adsb.lol, directly or through your own Cloudflare Worker.", &[("adsb.lol", "https://www.adsb.lol/docs/open-data/api"), ("ODbL 1.0", "https://opendatacommons.org/licenses/odbl/1-0/")]);
    text_block(ui, "Map", "Map tiles from OpenFreeMap in the OpenMapTiles format, with data from OpenStreetMap contributors.", &[("OpenFreeMap", "https://openfreemap.org"), ("OpenMapTiles", "https://www.openmaptiles.org/"), ("OpenStreetMap", "https://www.openstreetmap.org/copyright")]);
    text_block(ui, "Photos", "Opening an aircraft sends its registration or ICAO24 code to Planespotters.net to look for a photo. If there is none, a built-in photo of the type in its manufacturer's livery is shown.", &[("Planespotters.net", "https://www.planespotters.net/"), ("Built-in photo credits", "https://github.com/advik1710/AirScope/blob/main/assets/aircraft/CREDITS.md")]);
    text_block(ui, "Routes and airports", "Opening an aircraft sends its callsign to adsb.lol to look up its route. Routes are listed by callsign, not sent by the aircraft, so they can be missing or wrong. A route that does not fit the aircraft's position is not shown. Airport pins come from OurAirports, which is in the public domain. Searching for a route sends the callsigns listed for it to adsb.lol, and sends the two airports to a Cloudflare Worker, which gets the timetable from AeroDataBox. The list of routes is loaded from GitHub Pages.", &[("Route data", "https://github.com/vradarserver/standing-data"), ("OurAirports", "https://ourairports.com/data/"), ("AeroDataBox", "https://aerodatabox.com/")]);
    text_block(ui, "Privacy", "There is no account and no tracking. AirScope saves only your Worker address, on this computer. Each service sees your IP address, as any website does.", &[]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_follow_the_legend() {
        for (feet, color) in [(-50.0, theme::ALT_LOW), (9_999.0, theme::ALT_LOW), (10_000.0, theme::ALT_MID), (20_000.0, theme::ALT_HIGH), (30_000.0, theme::ALT_CRUISE)] {
            assert_eq!(altitude_color(Altitude::Feet(feet)), color);
        }
    }

    #[test]
    fn a_results_list_grows_when_more_arrives() {
        let ctx = egui::Context::default();
        let height = |rows: usize| {
            let mut shown = 0.0;
            for _ in 0..4 {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| {
                    let area = egui::Area::new(Id::unique("results")).show(ui.ctx(), |ui| {
                        growing_scroll(600.0).show(ui, |ui| for _ in 0..rows { ui.allocate_exact_size(vec2(300.0, 46.0), Sense::hover()); });
                    });
                    shown = area.response.rect.height();
                });
                output.textures_delta.clear();
            }
            shown
        };
        let one = height(1);
        assert!((46.0..100.0).contains(&one), "{one}");
        let eight = height(8);
        assert!(eight >= 8.0 * 46.0, "{eight}");
        let many = height(40);
        assert!((590.0..=610.0).contains(&many), "{many}");
    }

    #[test]
    fn tells_a_lost_aircraft_from_one_outside_the_area() {
        let at = |lat, lon| Aircraft {
            hex: "abc123".into(), callsign: String::new(), registration: String::new(), kind: String::new(), squawk: String::new(),
            lat, lon, altitude: Altitude::Unknown, track: None, seen: None, received: Instant::now(), raw: Default::default(),
        };
        // One degree of latitude is 60 nmi.
        assert!(!left_area(&at(53.0, 6.0), (50.0, 6.0, 250)));
        assert!(left_area(&at(54.0, 6.0), (50.0, 6.0, 250)));
        assert!(!left_area(&at(0.0, -179.5), (0.0, 179.5, 250)));
    }

    #[test]
    fn glides_the_short_way_and_ends_on_target() {
        let (from, to) = (World { x: 0.99, y: 0.4 }, World { x: 0.01, y: 0.5 });
        assert_eq!(glide(from, to, 0.0), from);
        let (half, end) = (glide(from, to, 0.5), glide(from, to, 2.0));
        assert!((half.x - 1.0075).abs() < 1e-9 && (half.y - 0.4875).abs() < 1e-9);
        assert!((end.x - 1.01).abs() < 1e-9 && (end.y - 0.5).abs() < 1e-9);
    }

    #[test]
    fn formats_ages_and_altitudes() {
        assert_eq!([Some(0.4), Some(59.9), Some(60.0), Some(7200.0), None, Some(f64::NAN)].map(age_text), ["0 sec ago", "59 sec ago", "1 min ago", "2 hr ago", "Age unavailable", "Age unavailable"]);
        assert_eq!(altitude_text(Altitude::Feet(37_000.0)), "37,000 ft");
    }
}
