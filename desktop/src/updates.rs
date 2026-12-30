//! Asks GitHub for the latest release, only when the user presses the button in Settings.
//! The Android app follows the same rules in Updates.kt, and both are tested with tests/fixtures/updates.json.
use crate::api;
use serde_json::Value;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES: &str = "https://github.com/advik1710/AirScope/releases";
const LATEST: &str = "https://api.github.com/repos/advik1710/AirScope/releases/latest";
const FILE: &str = "airscope.exe";

#[derive(Clone, Debug, PartialEq)]
pub enum State { Idle, Checking, Current, Newer { version: String, url: String }, Failed }

pub struct Updates { pub state: State, answer: Option<Receiver<State>>, ctx: egui::Context }

impl Updates {
    pub fn new(ctx: egui::Context) -> Self { Self { state: State::Idle, answer: None, ctx } }

    /// Forgets an earlier answer, which may be out of date. A check in progress goes on.
    pub fn reset(&mut self) { if self.answer.is_none() { self.state = State::Idle; } }

    pub fn check(&mut self) {
        if self.answer.is_some() { return; }
        let (outbox, answer) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = outbox.send(latest().unwrap_or(State::Failed));
            ctx.request_repaint();
        });
        (self.state, self.answer) = (State::Checking, Some(answer));
    }

    pub fn receive(&mut self) {
        self.state = match self.answer.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(state)) => state,
            Some(Err(TryRecvError::Disconnected)) => State::Failed,
        };
        self.answer = None;
    }
}

fn latest() -> Option<State> {
    let mut response = api::agent(api::APP_NAME, Duration::from_secs(12)).get(LATEST).header("Accept", "application/vnd.github+json").call().ok()?;
    if response.status().as_u16() != 200 { return None; }
    read_release(&serde_json::from_slice(&response.body_mut().read_to_vec().ok()?).ok()?, VERSION)
}

/// `None` means the release cannot be understood.
fn read_release(release: &Value, current: &str) -> Option<State> {
    let tag = release["tag_name"].as_str()?;
    let found = parts(tag.strip_prefix('v').unwrap_or(tag))?;
    // A release may carry only the other app.
    let ours = release["assets"].as_array()?.iter().any(|asset| asset["name"] == FILE);
    if found <= parts(current)? || !ours { return Some(State::Current); }
    let [major, minor, patch] = found;
    Some(State::Newer { version: format!("{major}.{minor}.{patch}"), url: format!("{RELEASES}/download/{tag}/{FILE}") })
}

fn parts(version: &str) -> Option<[u32; 3]> {
    let numbers: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok().filter(|_| part.bytes().all(|b| b.is_ascii_digit()))).collect();
    numbers?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_newer_releases_like_the_android_app() {
        let cases: Vec<Value> = serde_json::from_str(include_str!("../../tests/fixtures/updates.json")).unwrap();
        for case in cases {
            let tag = case["tag"].as_str().unwrap();
            let assets: Vec<Value> = case["files"].as_array().unwrap().iter().map(|name| json!({ "name": name })).collect();
            let expected = match case["answer"].as_str().unwrap() {
                "current" => Some(State::Current),
                "unreadable" => None,
                version => Some(State::Newer { version: version.into(), url: format!("https://github.com/advik1710/AirScope/releases/download/{tag}/airscope.exe") }),
            };
            assert_eq!(read_release(&json!({ "tag_name": tag, "assets": assets }), case["current"].as_str().unwrap()), expected, "{}", case["name"]);
        }
        assert_eq!(read_release(&json!({ "message": "Not Found" }), "0.2.0"), None);
    }

    #[test]
    fn this_version_can_be_compared() { assert!(parts(VERSION).is_some()); }
}
