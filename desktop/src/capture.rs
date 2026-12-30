//! Development only (`--features capture`): walks through the app with live data and saves screenshots.
//! Usage: airscope --capture <folder> [--animate]
//! AIRSCOPE_ROUTES (a folder) and AIRSCOPE_SCHEDULE (a file) replace the online route lists and timetable.
use crate::{app::{App, Dialog}, map::World};
use std::{path::PathBuf, time::Instant};

#[derive(Default)]
pub struct Capture { folder: Option<PathBuf>, start: Option<Instant>, next: usize, frames: usize }

impl Capture {
    pub fn from_args() -> Self {
        let mut args = std::env::args().skip_while(|arg| arg != "--capture").skip(1);
        Self { folder: args.next().map(PathBuf::from), ..Default::default() }
    }
}

type Step = (f64, &'static str, fn(&mut App));

/// Seconds from start, screenshot name (empty for none), and what to do afterwards.
const STEPS: &[Step] = &[
    (9.0, "map", |app| {
        let best = app.list.iter().filter(|a| !a.registration.is_empty() && !a.callsign.is_empty() && (a.kind.starts_with("A3") || a.kind.starts_with("B7"))).max_by_key(|a| a.raw.len()).map(|a| a.hex.clone());
        app.select(best);
    }),
    (13.0, "panel", |app| app.scroll_to = Some(620.0)),
    (14.0, "panel-middle", |app| app.scroll_to = Some(9000.0)),
    (15.0, "panel-end", |app| app.center_on_selected(9.0)),
    (20.0, "centered", |app| { let name = app.list.first().map(|a| a.hex.clone()).unwrap_or_default(); app.query = name; app.search_now(); }),
    (24.0, "search", |app| { app.select(None); app.query = "LHR-JFK".into(); app.search_now(); }),
    (32.0, "route", |app| { app.clear_search(); app.dialog = Some(Dialog::About); }),
    (33.0, "about", |app| app.dialog = Some(Dialog::Sources)),
    (34.0, "sources", |app| app.open_settings()),
    (35.0, "settings", |app| app.updates.check()),
    (38.0, "updates", |app| { app.dialog = None; app.select(None); app.map.fly_to(World::new(51.45, -0.35), 8.5); }),
    (42.0, "airports", |app| app.map.fly_to(World::new(51.47, -0.45), 11.5)),
    (46.0, "airport-names", |_| {}),
];

pub fn step(app: &mut App, ctx: &egui::Context) {
    let mut capture = app.take_capture();
    if let Some(folder) = &capture.folder {
        ctx.request_repaint();
        app.map.reduced_motion = !std::env::args().any(|arg| arg == "--animate");
        capture.frames += 1;
        let elapsed = capture.start.get_or_insert_with(Instant::now).elapsed().as_secs_f64();
        match STEPS.get(capture.next) {
            // Saving blocks for a moment, so a late step must still wait for the previous action.
            Some((at, name, _)) if elapsed >= *at && capture.frames > 30 => {
                println!("{name}: {} aircraft, zoom {:.1}, request {}", app.list.len(), app.map.zoom, app.request_summary());
                let path = folder.join(format!("app-{name}.png"));
                ctx.request_screenshot(move |shot| {
                    let bytes: Vec<u8> = shot.pixels().iter().flat_map(|pixel| pixel.to_array()).collect();
                    if let Err(error) = image::save_buffer(&path, &bytes, shot.width() as u32, shot.height() as u32, image::ColorType::Rgba8) { eprintln!("{}: {error}", path.display()); }
                });
                // The action waits a few frames, because the screenshot is of the next one.
                capture.next += 1;
                capture.frames = 0;
            }
            _ => {}
        }
        if capture.frames == 4 && capture.next > 0 { STEPS[capture.next - 1].2(app); }
        if capture.next == STEPS.len() && capture.frames > 8 { println!("aircraft {}", app.list.len()); ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
    }
    app.put_capture(capture);
}
