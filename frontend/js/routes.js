const API = "https://vrs-standing-data.adsb.lol/routes";
const CACHE_MS = 12 * 60 * 60 * 1000;
const PAUSE_MS = 60_000;
const TIMEOUT_MS = 8000;
// How far, in nautical miles, an aircraft may be from the direct path before the listed route is not believed.
export const MAX_DETOUR = 100;
const cache = new Map();
let pausedUntil = 0;

// Only airline callsigns have listed routes: three letters, then a flight number that starts with a digit.
export function routePath(callsign) {
  const code = String(callsign || "").trim().toUpperCase();
  return /^[A-Z]{3}[0-9][A-Z0-9]{0,4}$/.test(code) ? `${code.slice(0, 2)}/${code}.json` : null;
}

export function parseRoute(data) {
  const listed = Array.isArray(data?._airports) ? data._airports : [];
  const airports = listed.map((airport) => ({
    code: String(airport?.iata || airport?.icao || "").trim(),
    name: String(airport?.name || airport?.location || "").trim(),
    lat: airport?.lat, lon: airport?.lon,
  }));
  // A stop that cannot be placed would join two airports with no flight between them.
  const complete = airports.every(({ code, lat, lon }) => code && Number.isFinite(lat) && Number.isFinite(lon));
  return complete && airports.length >= 2 ? airports : null;
}

const RAD = Math.PI / 180;

export function distance(a, b) {
  const half = Math.sin((a.lat - b.lat) * RAD / 2) ** 2
    + Math.cos(a.lat * RAD) * Math.cos(b.lat * RAD) * Math.sin((a.lon - b.lon) * RAD / 2) ** 2;
  return 2 * 3440.065 * Math.asin(Math.min(1, Math.sqrt(half)));
}

export function bearing(from, to) {
  const turn = (to.lon - from.lon) * RAD;
  const y = Math.sin(turn) * Math.cos(to.lat * RAD);
  const x = Math.cos(from.lat * RAD) * Math.sin(to.lat * RAD) - Math.sin(from.lat * RAD) * Math.cos(to.lat * RAD) * Math.cos(turn);
  return Math.atan2(y, x) / RAD;
}

// The leg of a listed route that the aircraft can be flying now, or null when none fits its position.
// A route with stops can pass the same place twice, so the heading decides between legs that fit.
export function currentLeg(airports, { lat, lon, heading, altitude }) {
  if (!airports || !Number.isFinite(lat) || !Number.isFinite(lon)) return null;
  const here = { lat, lon };
  const legs = [];
  for (let i = 1; i < airports.length; i += 1) {
    const from = airports[i - 1]; const to = airports[i];
    if (from.code === to.code) continue;
    const detour = distance(here, from) + distance(here, to) - distance(from, to);
    if (detour > MAX_DETOUR) continue;
    const off = Number.isFinite(heading) ? Math.abs(((bearing(here, to) - heading) % 360 + 540) % 360 - 180) : 0;
    legs.push({ from, to, score: detour + off });
  }
  // On the ground between two legs, nothing tells whether it has just arrived or is about to leave.
  if (!legs.length || (legs.length > 1 && (altitude === "ground" || !Number.isFinite(heading)))) return null;
  const { from, to } = legs.reduce((best, leg) => (leg.score < best.score ? leg : best));
  return { from, to };
}

export async function findRoute(callsign, signal) {
  const path = routePath(callsign);
  if (!path) return null;
  const cached = cache.get(path);
  if (cached && Date.now() - cached.at < CACHE_MS) return cached.airports;
  if (Date.now() < pausedUntil) return null;
  const response = await fetch(`${API}/${path}`, { signal: AbortSignal.any([signal, AbortSignal.timeout(TIMEOUT_MS)]) });
  if (response.status === 429) pausedUntil = Date.now() + PAUSE_MS;
  if (!response.ok && response.status !== 404) return null;
  const airports = response.ok ? parseRoute(await response.json()) : null;
  cache.set(path, { airports, at: Date.now() });
  if (cache.size > 200) cache.delete(cache.keys().next().value);
  return airports;
}

export class RoutePanel {
  constructor({ list, from, to, note }) {
    this.list = list; this.from = from; this.to = to; this.note = note;
    this.key = null; this.controller = null; this.airports = null; this.aircraft = null; this.loading = false;
  }

  // Called on every data refresh. Only a new callsign needs a lookup, but the current leg can change as it flies.
  async show(aircraft) {
    this.aircraft = aircraft;
    const key = aircraft ? `${aircraft.hex}|${aircraft.callsign || ""}` : null;
    if (key === this.key) { this.render(); return; }
    this.key = key;
    this.controller?.abort();
    this.airports = null; this.loading = Boolean(aircraft);
    this.render();
    if (!aircraft) return;
    this.controller = new AbortController();
    let airports = null;
    try { airports = await findRoute(aircraft.callsign, this.controller.signal); }
    catch (error) { if (this.key === key) console.info("Route lookup failed:", error.message); }
    if (this.key !== key) return;
    this.airports = airports; this.loading = false;
    this.render();
  }

  render() {
    const leg = this.aircraft && currentLeg(this.airports, this.aircraft);
    this.list.hidden = !leg;
    if (leg) for (const end of ["from", "to"]) {
      this[end].code.textContent = leg[end].code;
      this[end].name.textContent = leg[end].name;
    }
    this.note.textContent = this.loading ? "Looking for a route" : leg ? "Looked up from the callsign, so it may be wrong" : "No route found";
  }
}
