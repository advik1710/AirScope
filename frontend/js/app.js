import { fetchNearby, getCustomWorkerUrl, setWorkerUrl, ApiError } from "./api.js";
import { AircraftLayer } from "./aircraft.js";
import { createMap, pointRadiusForZoom } from "./map.js";
import { PhotoPanel } from "./photos.js";
import { AircraftSearch } from "./search.js";
import { ui, formatAge } from "./ui.js";

const REFRESH_MS = 180_000;
const $ = (selector) => document.querySelector(selector);
let map; let layer; let selected = null; let lastSuccessfulAt = 0; let latest = []; let pinnedAircraft = null;
let moveTimer; let requestController; let requestSequence = 0; let toastErrorAt = 0;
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
});
layer = new AircraftLayer(map, { onSelect: selectAircraft });
const photos = new PhotoPanel({ figure: $("#panel-photo"), image: $("#panel-photo-image"), link: $("#panel-photo-link"), caption: $("#panel-photo-caption") });
// Aircraft markers do not depend on the map style, so a slow or blocked tile server must not hold them back.
refreshNearby();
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
$("#close-panel").addEventListener("click", closePanel);
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && selected && !$("#info-dialog").open && event.target !== $("#search-input")) closePanel();
});
$("#recenter-button").addEventListener("click", () => { if (selected) layer.focus(selected.hex, 9, panelOffset()); });
$("#copy-hex").addEventListener("click", async () => {
  if (!selected?.hex) return;
  try { await navigator.clipboard.writeText(selected.hex); ui.toast("ICAO24 copied"); }
  catch { ui.toast(`ICAO24: ${selected.hex}`); }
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
    layer.update(mergePinned(latest));
    if (selected) {
      const updated = layer.get(selected.hex);
      if (updated) { selected = updated; showDetails(selected); }
      else clearSelection();
    }
    lastSuccessfulAt = Date.now();
    ui.count(latest.length);
    ui.status(latest.length ? "Aircraft positions received" : "No recent positions in this area", false);
    ui.connection("Live data", "live");
    updateFreshness();
  } catch (error) {
    if (error.name === "AbortError" || sequence !== requestSequence) return;
    ui.connection(error.status === 429 ? "Rate limited" : "Connection issue", error.status === 429 ? "warning" : "offline");
    ui.status(error.message, true);
    ui.freshness(lastSuccessfulAt ? `Last update ${formatAge((Date.now() - lastSuccessfulAt) / 1000)}` : "Waiting for data connection", true);
    const now = Date.now();
    if (now - toastErrorAt > 12_000) { ui.toast(error.message); toastErrorAt = now; }
    if (!(error instanceof ApiError)) console.warn("AirScope data update failed", error);
  }
}

function mergePinned(records) {
  if (!pinnedAircraft) return records;
  const { aircraft, at } = pinnedAircraft;
  const found = records.find((item) => item.hex === aircraft.hex);
  if (found) { pinnedAircraft = { aircraft: found, at: Date.now() }; return records; }
  // No newer report: keep showing it, but let its position age grow.
  return [...records, { ...aircraft, seen: aircraft.seen == null ? null : aircraft.seen + (Date.now() - at) / 1000 }];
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
  if (pinnedAircraft?.aircraft.hex !== hex) pinnedAircraft = null;
  selected = aircraft; layer.setSelected(hex); showDetails(aircraft);
}

function chooseSearchResult(aircraft) {
  pinnedAircraft = { aircraft, at: Date.now() };
  layer.update(mergePinned(latest));
  selectAircraft(aircraft.hex);
  layer.focus(aircraft.hex, 8, panelOffset());
}

function updateFreshness() {
  const newest = latest.reduce((best, item) => item.seen == null ? best : Math.min(best, item.seen), Infinity);
  if (!latest.length) ui.freshness("No recent positions in this area", false);
  else if (!Number.isFinite(newest)) ui.freshness("Position age unavailable", false);
  else ui.freshness(`Position ${formatAge(newest)}`, newest > 180);
}

// One timer drives both the countdown and the refresh, so the label always matches what happens.
function scheduleRefresh() {
  nextRefreshAt = Date.now() + REFRESH_MS;
  clearTimeout(refreshTimer);
  const tick = () => {
    const seconds = Math.max(0, Math.ceil((nextRefreshAt - Date.now()) / 1000));
    $("#next-update").textContent = seconds ? `Refresh in ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}` : "Refreshing";
    if (seconds) refreshTimer = setTimeout(tick, 1000);
    else if (!document.hidden) refreshNearby();
  };
  tick();
}

function showAbout() {
  ui.dialog({ title: "About AirScope", content: `<p>AirScope is a free, ad-free, open-source view of aircraft positions reported by a global community of radio receivers.</p><p class="notice">ADS-B coverage is not complete or guaranteed. Aircraft may be missing, delayed, or have fields unavailable. This is a situational awareness tool, not a source for navigation or safety decisions.</p><p>No account is needed. Aircraft data is provided by <a href="https://www.adsb.lol/docs/open-data/api" target="_blank" rel="noreferrer">adsb.lol</a> and is licensed under ODbL 1.0. The map is provided by <a href="https://openfreemap.org/" target="_blank" rel="noreferrer">OpenFreeMap</a>.</p><p>AirScope application code is MIT licensed. Third-party data and map services have separate terms and licenses.</p>` });
}

function showSources() {
  ui.dialog({ title: "Data and sources", content: `<p><strong>Aircraft data</strong><br><a href="https://www.adsb.lol/docs/open-data/api" target="_blank" rel="noreferrer">adsb.lol API</a> · ADS-B/Mode S reports gathered by volunteer receivers. Public aircraft data is licensed under the <a href="https://opendatacommons.org/licenses/odbl/1-0/" target="_blank" rel="noreferrer">Open Database License (ODbL) 1.0</a>. Requests from this app go through a Cloudflare Worker, because the provider does not accept direct requests from browsers.</p><p><strong>Map</strong><br><a href="https://openfreemap.org/" target="_blank" rel="noreferrer">OpenFreeMap</a> · <a href="https://www.openmaptiles.org/" target="_blank" rel="noreferrer">OpenMapTiles</a> · map data © <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noreferrer">OpenStreetMap contributors</a>. Map style and hosting terms are set by their respective providers.</p><p><strong>Photos</strong><br>Photos of the exact aircraft come from <a href="https://www.planespotters.net/" target="_blank" rel="noopener">Planespotters.net</a> and belong to the credited photographers. Opening an aircraft sends its registration or ICAO24 code to that site. When it has no photo, AirScope shows the aircraft type in its manufacturer's livery, from Wikimedia Commons, with the <a href="https://github.com/advik1710/AirScope/blob/main/assets/aircraft/CREDITS.md" target="_blank" rel="noopener">credits listed here</a>.</p><p><strong>Type and icons</strong><br>IBM Plex, under the SIL Open Font License. Interface icons from <a href="https://lucide.dev/" target="_blank" rel="noopener">Lucide</a>, under the ISC license.</p><p class="notice">The public adsb.lol API allows 500 unauthenticated requests per day per IP. AirScope refreshes automatically every 3 minutes, but manual panning and search also make requests. Your provider may throttle usage. Coverage varies with receiver availability and is not complete worldwide.</p>` });
}

function showSettings() {
  const current = getCustomWorkerUrl();
  ui.dialog({ title: "Settings", content: `<p>Optionally route aircraft requests through your own Cloudflare Worker to share short-lived cached responses across visitors. Leave blank to use the default AirScope Worker.</p><div class="settings-field"><label for="worker-url">Cloudflare Worker URL</label><input id="worker-url" type="url" placeholder="https://airscope-api.example.workers.dev" value="${escapeAttr(current)}" autocomplete="url"></div><button id="save-worker" class="dialog-action" type="button">Save connection</button><p>Worker setup instructions are in the repository README. No provider key or login is stored by AirScope.</p>` });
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
