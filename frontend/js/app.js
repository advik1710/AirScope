import { fetchNearby, getCustomWorkerUrl, setWorkerUrl, ApiError } from "./api.js";
import { AircraftLayer, displayName, leftArea } from "./aircraft.js";
import { addAirports } from "./airports.js";
import { createMap, HOME, pointRadiusForZoom } from "./map.js";
import { PhotoPanel } from "./photos.js";
import { RoutePanel } from "./routes.js";
import { AircraftSearch } from "./search.js";
import { ui, formatAge } from "./ui.js";

const REFRESH_MS = 180_000;
const $ = (selector) => document.querySelector(selector);
let map; let layer; let selected = null; let lastSuccessfulAt = 0; let latest = []; let pinnedAircraft = null;
let moveTimer; let requestController; let requestSequence = 0; let failing = false;
let nextRefreshAt = 0; let shownHex = null; let refreshTimer;

try {
  await waitForMapLibre();
} catch (error) {
  ui.connection("Map unavailable", "offline");
  ui.status("The map library could not load. Check your connection and reload.", true);
  console.error(error);
  throw error;
}
map = createMap("map", () => {
  clearTimeout(moveTimer);
  moveTimer = setTimeout(() => refreshNearby(), 700);
}, (loading) => { $("#coverage").textContent = loading ? "Coverage depends on community receivers" : "Map images are not loading"; });
addAirports(map);
layer = new AircraftLayer(map, { onSelect: selectAircraft });
const photos = new PhotoPanel({ figure: $("#panel-photo"), image: $("#panel-photo-image"), link: $("#panel-photo-link"), caption: $("#panel-photo-caption") });
const route = new RoutePanel({
  list: $("#panel-route"), note: $("#panel-route-note"),
  from: { code: $("#panel-from"), name: $("#panel-from-name") }, to: { code: $("#panel-to"), name: $("#panel-to-name") }
});
// Aircraft markers do not depend on the map style, so a slow or blocked tile server must not hold them back.
refreshNearby();
setInterval(() => { if (!document.hidden) updateAges(); }, 1000);
document.addEventListener("visibilitychange", () => { if (!document.hidden && Date.now() >= nextRefreshAt) refreshNearby(); });

new AircraftSearch({ input: $("#search-input"), results: $("#search-results"), clearButton: $("#clear-search"), onChoose: chooseSearchResult });
document.querySelectorAll(".filter-chip").forEach((button) => button.addEventListener("click", () => {
  document.querySelectorAll(".filter-chip").forEach((chip) => {
    chip.classList.toggle("is-active", chip === button);
    chip.setAttribute("aria-pressed", String(chip === button));
  });
  layer.setFilter(button.dataset.filter);
}));

$("#zoom-in").addEventListener("click", () => map.zoomIn({ duration: 300 }));
$("#zoom-out").addEventListener("click", () => map.zoomOut({ duration: 300 }));
$("#home-button").addEventListener("click", goHome);
$("#close-panel").addEventListener("click", closePanel);
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && selected && !$("#info-dialog").open && event.target !== $("#search-input")) closePanel();
  else shortcut(event);
});
$("#recenter-button").addEventListener("click", () => { if (selected) layer.focus(selected.hex, 9, panelOffset()); });
$("#copy-hex").addEventListener("click", async () => {
  if (!selected?.hex) return;
  const code = selected.hex.toUpperCase();
  try { await navigator.clipboard.writeText(code); ui.toast("ICAO24 copied"); }
  catch { ui.toast(`ICAO24: ${code}`); }
});
$("#copy-data").addEventListener("click", async () => {
  if (!selected?.raw) return;
  try { await navigator.clipboard.writeText(JSON.stringify(selected.raw, null, 2)); ui.toast("Raw data copied"); }
  catch { ui.toast("Your browser blocked copying."); }
});
$("#locate-button").addEventListener("click", () => {
  if (!navigator.geolocation) return ui.toast("Location is not available in this browser.");
  navigator.geolocation.getCurrentPosition(({ coords }) => map.flyTo({ center: [coords.longitude, coords.latitude], zoom: 7, duration: 900 }), () => ui.toast("Location permission was unavailable."), { enableHighAccuracy: false, timeout: 9000 });
});
map.on("click", () => { if (selected) clearSelection(); });
$("#about-button").addEventListener("click", showAbout);
$("#data-sources-button").addEventListener("click", showSources);
$("#settings-button").addEventListener("click", showSettings);
$("#info-dialog").addEventListener("click", (event) => { if (event.target === $("#info-dialog")) $("#info-dialog").close(); });

async function refreshNearby() {
  requestController?.abort(); requestController = new AbortController();
  const sequence = ++requestSequence;
  scheduleRefresh();
  const center = map.getCenter().wrap();
  const radius = pointRadiusForZoom(map.getZoom());
  ui.connection("Updating", "warning");
  if (!latest.length) ui.status("Finding aircraft nearby");
  try {
    const result = await fetchNearby(center.lat, center.lng, radius, requestController.signal);
    if (sequence !== requestSequence) return;
    latest = result.aircraft;
    // Outside the new area it may still be flying, so its details stay open and keep aging.
    if (selected && !pinnedAircraft && !latest.some((item) => item.hex === selected.hex) && leftArea(selected, center, radius)) pinnedAircraft = selected;
    layer.update(mergePinned(latest));
    if (selected) {
      const updated = layer.get(selected.hex);
      if (updated) { selected = updated; showDetails(selected); }
      else { ui.toast(`${displayName(selected)} is no longer reported`); clearSelection(); }
    }
    lastSuccessfulAt = Date.now(); failing = false;
    ui.count(latest.length);
    ui.status(latest.length ? "Aircraft positions received" : "No recent positions in this area", false);
    ui.connection("Live data", "live");
    updateAges();
  } catch (error) {
    if (error.name === "AbortError" || sequence !== requestSequence) return;
    ui.connection(error.status === 429 ? "Rate limited" : "Connection issue", error.status === 429 ? "warning" : "offline");
    ui.status(error.message, true);
    // During a rate limit, ask again as soon as the provider allows it.
    if (error.status === 429) scheduleRefresh(error.retryAfter * 1000);
    if (!failing) ui.toast(error.message);
    failing = true;
    updateAges();
    if (!(error instanceof ApiError)) console.warn("AirScope data update failed", error);
  }
}

function mergePinned(records) {
  if (!pinnedAircraft) return records;
  const found = records.find((item) => item.hex === pinnedAircraft.hex);
  if (found) { pinnedAircraft = found; return records; }
  return [...records, pinnedAircraft];
}

function clearSelection() {
  selected = null; pinnedAircraft = null; layer.setSelected(null); showDetails(null);
}

function closePanel() {
  const hex = selected?.hex;
  clearSelection();
  // Return keyboard users to the aircraft they opened.
  if (hex) layer.focusMarker(hex);
}

function showDetails(aircraft) {
  if (aircraft && aircraft.hex !== shownHex) $("#aircraft-panel").scrollTop = 0;
  shownHex = aircraft?.hex ?? null;
  ui.details(aircraft);
  photos.show(aircraft);
  route.show(aircraft);
}

// Center on the part of the map that the open panel leaves visible.
function panelOffset() {
  const panel = $("#aircraft-panel");
  if (!window.matchMedia("(max-width: 760px)").matches) return [-panel.offsetWidth / 2, 0];
  // The sheet also covers the status bar, so only count the part that overlaps the map.
  const covered = map.getContainer().getBoundingClientRect().bottom - (window.innerHeight - panel.offsetHeight);
  return [0, -Math.max(0, covered) / 2];
}

function selectAircraft(hex) {
  const aircraft = layer.get(hex);
  if (!aircraft) return;
  if (pinnedAircraft?.hex !== hex) pinnedAircraft = null;
  selected = aircraft; layer.setSelected(hex); showDetails(aircraft);
}

function chooseSearchResult(aircraft) {
  pinnedAircraft = aircraft;
  layer.update(mergePinned(latest));
  selectAircraft(aircraft.hex);
  layer.focus(aircraft.hex, 8, panelOffset());
}

function goHome() { map.flyTo({ ...HOME, duration: 850 }); }

// Keys that work while nothing else needs them. MapLibre already pans and zooms when the map itself has focus.
function shortcut(event) {
  if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey || $("#info-dialog").open) return;
  const { key, target } = event;
  if (target.closest?.("input, textarea, select, .aircraft-panel")) return;
  const idle = target === document.body;
  const pan = { ArrowLeft: [-120, 0], ArrowRight: [120, 0], ArrowUp: [0, -120], ArrowDown: [0, 120] }[key];
  if (key === "/") $("#search-input").focus();
  else if (key === "Home") goHome();
  else if (key === "PageDown") stepSelection(1);
  else if (key === "PageUp") stepSelection(-1);
  else if (idle && pan) map.panBy(pan, { duration: 300 });
  else if (idle && (key === "+" || key === "=")) map.zoomIn({ duration: 300 });
  else if (idle && key === "-") map.zoomOut({ duration: 300 });
  else if (key === "Enter" && selected && (idle || target === map.getCanvas())) layer.focus(selected.hex, 9, panelOffset());
  else return;
  event.preventDefault();
}

// Moves the selection through the loaded aircraft from west to east.
function stepSelection(step) {
  const order = layer.inOrder();
  if (!order.length) return;
  const current = order.findIndex((item) => item.hex === selected?.hex);
  selectAircraft(order[current < 0 ? 0 : (current + step + order.length) % order.length].hex);
}

function updateAges() {
  if (selected) ui.positionAge(selected);
  layer.updateAges();
  const age = lastSuccessfulAt ? formatAge((Date.now() - lastSuccessfulAt) / 1000) : null;
  if (failing) ui.freshness(age ? `Last update ${age}` : "Waiting for data connection", true);
  else if (age) ui.freshness(latest.length ? `Updated ${age}` : "No recent positions in this area", false);
}

// One timer drives both the countdown and the refresh, so the label always matches what happens.
function scheduleRefresh(wait = REFRESH_MS) {
  nextRefreshAt = Date.now() + wait;
  clearTimeout(refreshTimer);
  const tick = () => {
    const seconds = Math.max(0, Math.ceil((nextRefreshAt - Date.now()) / 1000));
    $("#next-update").textContent = seconds ? `Refresh in ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}` : "Refreshing";
    if (seconds) refreshTimer = setTimeout(tick, 1000);
    else if (!document.hidden) refreshNearby();
  };
  tick();
}

const link = (label, url) => `<a href="${url}" target="_blank" rel="noopener">${label}</a>`;

// The Windows app shows the same text in desktop/src/app.rs, apart from what differs in how each one connects.
function showAbout() {
  ui.dialog({ title: "About AirScope", content: `
    <p>AirScope is a free, ad-free, open-source view of aircraft positions reported by a global community of radio receivers.</p>
    <p>Coverage is not complete or guaranteed. Aircraft may be missing, delayed or have fields unavailable. Do not use it for navigation or safety decisions.</p>
    <p><strong>Keyboard</strong><br>/ searches and Esc closes. Arrow keys move the map, + and − zoom, and Home resets the view. Page Down and Page Up step through the aircraft, and Enter centers the selected one.</p>
    <p><strong>Licenses</strong><br>AirScope code is MIT licensed. The IBM Plex fonts use the SIL Open Font License 1.1. Interface icons are from Lucide, under the ISC license.<br>${link("Source code", "https://github.com/advik1710/AirScope")} · ${link("Font license", "https://github.com/IBM/plex/blob/master/LICENSE.txt")} · ${link("Lucide", "https://lucide.dev/")}</p>` });
}

function showSources() {
  ui.dialog({ title: "Data and sources", content: `
    <p><strong>Aircraft data</strong><br>ADS-B and Mode S reports gathered by volunteer receivers, under the Open Database License 1.0. The center of the map, or what you search for, is sent to adsb.lol through a Cloudflare Worker, because adsb.lol does not accept direct requests from browsers.<br>${link("adsb.lol", "https://www.adsb.lol/docs/open-data/api")} · ${link("ODbL 1.0", "https://opendatacommons.org/licenses/odbl/1-0/")}</p>
    <p><strong>Map</strong><br>Map tiles from OpenFreeMap in the OpenMapTiles format, with data from OpenStreetMap contributors.<br>${link("OpenFreeMap", "https://openfreemap.org")} · ${link("OpenMapTiles", "https://www.openmaptiles.org/")} · ${link("OpenStreetMap", "https://www.openstreetmap.org/copyright")}</p>
    <p><strong>Photos</strong><br>Opening an aircraft sends its registration or ICAO24 code to Planespotters.net to look for a photo. If there is none, a built-in photo of the type in its manufacturer's livery is shown.<br>${link("Planespotters.net", "https://www.planespotters.net/")} · ${link("Built-in photo credits", "https://github.com/advik1710/AirScope/blob/main/assets/aircraft/CREDITS.md")}</p>
    <p><strong>Routes and airports</strong><br>Opening an aircraft sends its callsign to adsb.lol to look up its route. Routes are listed by callsign, not sent by the aircraft, so they can be missing or wrong. A route that does not fit the aircraft's position is not shown. Airport pins come from OurAirports, which is in the public domain. Searching for a route sends the callsigns listed for it to adsb.lol, and sends the two airports to a Cloudflare Worker, which gets the timetable from AeroDataBox.<br>${link("Route data", "https://github.com/vradarserver/standing-data")} · ${link("OurAirports", "https://ourairports.com/data/")} · ${link("AeroDataBox", "https://aerodatabox.com/")}</p>
    <p><strong>Privacy</strong><br>There is no account and no tracking. AirScope saves only your Worker address, in this browser. Each service sees your IP address, as any website does.</p>` });
}

function showSettings() {
  const current = getCustomWorkerUrl();
  ui.dialog({ title: "Settings", content: `<p>You can send aircraft requests through your own Cloudflare Worker. Leave this blank to use the default connection.</p><div class="settings-field"><label for="worker-url">Cloudflare Worker URL</label><input id="worker-url" type="url" placeholder="https://airscope-api.example.workers.dev" value="${escapeAttr(current)}" autocomplete="url"></div><button id="save-worker" class="dialog-action" type="button">Save connection</button><p>Setup instructions are in the repository README.</p>` });
  $("#save-worker").addEventListener("click", () => {
    try { setWorkerUrl($("#worker-url").value); $("#info-dialog").close(); ui.toast("Connection preference saved"); refreshNearby(); }
    catch (error) { ui.toast(error.message); }
  });
}

function escapeAttr(value) { return String(value).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]); }
async function waitForMapLibre() {
  if (window.maplibregl) return;
  await new Promise((resolve, reject) => {
    const start = Date.now();
    const poll = () => {
      if (window.maplibregl) resolve();
      else if (Date.now() - start > 10000) reject(new Error("Map engine failed to load. Check the network and reload AirScope."));
      else setTimeout(poll, 50);
    };
    poll();
  });
}
