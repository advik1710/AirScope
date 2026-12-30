import test from "node:test";
import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";

// The website, the Windows app and the Android app are separate programs. These checks fail when only one of them changes.
const root = new URL("../", import.meta.url);
const read = path => readFile(new URL(path, root), "utf8");
const join = async (folder, end) => (await Promise.all((await readdir(new URL(folder, root))).filter(name => name.endsWith(end)).map(name => read(folder + name)))).join("\n");
const web = (await join("frontend/js/", ".js")) + await read("map.html");
const app = await join("desktop/src/", ".rs");
const android = await join("android/app/src/main/kotlin/io/github/advik1710/airscope/", ".kt");

const SHARED = [
  "Callsign, registration or route",
  "Live now", "Scheduled", "No airport found for", "Enter two different airports",
  "No live aircraft found. Not every flight has a listed route or is in range of a receiver.",
  "This Cloudflare Worker is out of date. Deploy the current version to look up live flights.",
  "Timetables are not set up on this Worker", "No departures found in the next day",
  "Times are local to each airport.", "Timetable from",
  "The timetable is not available right now. Try again later.",
  "Could not load the route list. Check your connection and try again.",
  "For a route, enter two airport codes, such as",
  "Searching for a route sends the callsigns listed for it to adsb.lol, and sends the two airports to a Cloudflare Worker, which gets the timetable from AeroDataBox.",
  "aircraft in this area",
  "Finding aircraft nearby",
  "No recent positions in this area",
  "Waiting for data connection",
  "Live data", "Updating", "Rate limited", "Connection issue",
  "The data source is rate limiting requests. Please wait before trying again.",
  "Coverage depends on community receivers",
  "Map images are not loading",
  "Zoom in", "Zoom out", "Go to my location", "Reset the view",
  "Location permission was unavailable.",
  "No aircraft found", "Callsigns must match exactly. You can also try a six-character ICAO24 code, or put",
  "is no longer reported",
  "Center on aircraft", "Copy raw data",
  "Looking for a route", "No route found", "Looked up from the callsign, so it may be wrong",
  "A route that does not fit the aircraft's position is not shown. Airport pins come from OurAirports, which is in the public domain.",
  "Looking for a photo", "No photo available", "Planespotters.net",
  "AirScope is a free, ad-free, open-source view of aircraft positions reported by a global community of radio receivers.",
  "Coverage is not complete or guaranteed.",
  "Interface icons are from Lucide, under the ISC license.",
  "There is no account and no tracking.",
  "You can send aircraft requests through your own Cloudflare Worker. Leave this blank to use the default connection.",
  "Cloudflare Worker URL", "Save connection", "Connection preference saved", "Use an HTTPS Worker URL."
];
// The website is always up to date, so only the apps check for updates.
const APPS = ["Checking asks GitHub for the latest release.", "Check for updates", "Checking for updates", "You have the latest version.", "Could not check for updates. Try again later.", "is available. Download it, then", "What's new", "The list of routes is loaded from GitHub Pages."];
// The Android app is used by touch.
const KEYBOARD = "Arrow keys move the map, + and − zoom, and Home resets the view.";

test("the website and the apps use the same wording", () => {
  for (const text of [...SHARED, KEYBOARD]) {
    assert.ok(web.includes(text), `website is missing: ${text}`);
    assert.ok(app.includes(text), `Windows app is missing: ${text}`);
  }
  for (const text of [...SHARED, ...APPS]) assert.ok(android.includes(text), `Android app is missing: ${text}`);
  for (const text of APPS) assert.ok(app.includes(text), `Windows app is missing: ${text}`);
});

test("the apps ask the same Worker for timetables as the website", () => {
  const worker = web.match(/DEFAULT_WORKER = "([^"]+)"/)[1];
  for (const source of [app, android]) assert.ok(source.includes(`"${worker}"`));
});

test("the website and the apps share timing and the starting view", () => {
  const number = (source, pattern) => {
    const found = source.match(pattern);
    assert.ok(found, `not found: ${pattern}`);
    return Number(found[1].replaceAll("_", ""));
  };
  assert.equal(number(web, /REFRESH_MS = ([\d_]+)/), number(app, /REFRESH: Duration = Duration::from_secs\((\d+)\)/) * 1000);
  const home = web.match(/HOME = \{ center: \[([\d.]+), ([\d.]+)\], zoom: ([\d.]+)/).slice(1).map(Number);
  const appHome = app.match(/HOME: \(f64, f64, f64\) = \(([\d.]+), ([\d.]+), ([\d.]+)\)/).slice(1).map(Number);
  assert.deepEqual([home[1], home[0], home[2]], appHome);
  assert.equal(number(web, /REFRESH_MS = ([\d_]+)/), number(android, /REFRESH_MS = ([\d_]+)L/));
  const androidHome = android.match(/HOME = Area\(lat = ([\d.]+), lon = ([\d.]+), zoom = ([\d.]+)\)/).slice(1).map(Number);
  assert.deepEqual(androidHome, appHome);
  const zooms = [web.match(/AIRPORT_ZOOM = \{ large: (\d+), medium: (\d+), small: (\d+)/), app.match(/ZOOM: \[f64; 3\] = \[([\d.]+), ([\d.]+), ([\d.]+)\]/), android.match(/LARGE\((\d+)f\), MEDIUM\((\d+)f\), SMALL\((\d+)f\)/)];
  for (const found of zooms) assert.deepEqual(found.slice(1).map(Number), [6, 8, 10]);
  assert.equal(number(web, /NAME_ZOOM = ([\d_]+)/), number(app, /NAME_ZOOM: f64 = ([\d.]+)/));
  assert.equal(number(web, /NAME_ZOOM = ([\d_]+)/), number(android, /NAME_ZOOM = ([\d_]+)f/));
});
