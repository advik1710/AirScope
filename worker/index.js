const PROVIDER = "https://api.adsb.lol";
const MAX_RADIUS_NM = 250;
const CACHE_SECONDS = 30;
const RATE_SECONDS = 1;
const lastRequestByIp = new Map();
const TIMETABLE_HOST = "aerodatabox.p.rapidapi.com";
const TIMETABLE_SECONDS = 6 * 60 * 60;
const TIMETABLE_WINDOW_MINUTES = 720;
const MAX_CALLSIGNS = 100;

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    const cors = corsHeaders(request, env);
    if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: headersWith(cors, { "Access-Control-Max-Age": "86400" }) });
    if (request.method !== "GET") return json({ error: "Only GET requests are supported." }, 405, cors);
    if (url.pathname === "/health") return json({ status: "ok", provider: "adsb.lol" }, 200, cors);
    if (url.pathname.startsWith("/api/schedule/")) return schedule(url.pathname, request, env, cors);
    if (!url.pathname.startsWith("/api/v2/")) return json({ error: "Not found." }, 404, cors);

    const providerPath = url.pathname.slice(4);
    if (!isAllowedPath(providerPath)) return json({ error: "Unsupported aircraft query." }, 400, cors);
    const cacheKey = new Request(`${PROVIDER}${providerPath}`, { method: "GET" });
    const cache = caches.default;
    const cached = await cache.match(cacheKey);
    if (cached) return withCors(cached, cors, { "X-AirScope-Cache": "HIT" });
    if (tooSoon(request)) return json({ error: "Please wait before making another request." }, 429, headersWith(cors, { "Retry-After": "1" }));

    try {
      const upstream = await fetch(`${PROVIDER}${providerPath}`, {
        headers: { Accept: "application/json", "User-Agent": "AirScope/0.1" },
        cf: { cacheTtl: CACHE_SECONDS, cacheEverything: true }
      });
      const headers = new Headers(upstream.headers);
      headers.set("Cache-Control", upstream.ok ? `public, max-age=${CACHE_SECONDS}` : "no-store");
      headers.set("Access-Control-Allow-Origin", cors.get("Access-Control-Allow-Origin"));
      headers.set("Access-Control-Allow-Methods", "GET, OPTIONS");
      headers.set("Access-Control-Allow-Headers", "Accept, Content-Type");
      headers.set("Access-Control-Expose-Headers", "Retry-After");
      headers.set("Vary", "Origin");
      headers.set("X-AirScope-Cache", "MISS");
      const response = new Response(upstream.body, { status: upstream.status, statusText: upstream.statusText, headers });
      if (upstream.ok) ctx.waitUntil(cache.put(cacheKey, response.clone()));
      return response;
    } catch {
      return json({ error: "The aircraft data provider could not be reached." }, 502, cors);
    }
  }
};

function tooSoon(request) {
  const clientIp = request.headers.get("CF-Connecting-IP") || "unknown";
  const now = Date.now();
  if (now - (lastRequestByIp.get(clientIp) || 0) < RATE_SECONDS * 1000) return true;
  lastRequestByIp.set(clientIp, now);
  // Bound the in-memory table; entries are only a best-effort edge-side guard.
  if (lastRequestByIp.size > 1000) {
    for (const [ip, timestamp] of lastRequestByIp) if (now - timestamp > 60_000) lastRequestByIp.delete(ip);
    while (lastRequestByIp.size > 1000) lastRequestByIp.delete(lastRequestByIp.keys().next().value);
  }
  return false;
}

// Upcoming flights between two airports. The provider lists whole airports and allows few requests a month, so one
// departure list is kept for hours and answers every destination. KV holds it because each data center has its own cache.
async function schedule(path, request, env, cors) {
  const [, from, to] = path.match(/^\/api\/schedule\/([A-Z]{4})\/([A-Z]{4})$/) || [];
  if (!from) return json({ error: "Use two four-letter ICAO airport codes." }, 400, cors);
  if (!env.AERODATABOX_KEY || !env.TIMETABLES) return json({ error: "Timetables are not set up on this Worker." }, 501, cors);
  try {
    let departures = await env.TIMETABLES.get(from, "json");
    if (!departures) {
      if (tooSoon(request)) return json({ error: "Please wait before making another request." }, 429, headersWith(cors, { "Retry-After": "1" }));
      departures = await fetchDepartures(from, env.AERODATABOX_KEY);
      await env.TIMETABLES.put(from, JSON.stringify(departures), { expirationTtl: TIMETABLE_SECONDS });
    }
    const now = Date.now();
    const flights = departures.filter((flight) => flight.to === to && flight.leaves >= now)
      .map(({ number, airline, departs, arrives }) => ({ number, airline, departs, arrives }));
    return json({ from, to, flights }, 200, cors);
  } catch (error) {
    console.error("Timetable request failed:", error.message);
    return json({ error: "The timetable provider could not answer." }, 503, cors);
  }
}

async function fetchDepartures(airport, key) {
  const flights = new Map();
  for (const offset of [0, TIMETABLE_WINDOW_MINUTES]) {
    // The provider's smaller plans allow one request a second.
    if (offset) await new Promise((resolve) => setTimeout(resolve, 1100));
    const query = new URLSearchParams({
      offsetMinutes: offset, durationMinutes: TIMETABLE_WINDOW_MINUTES, direction: "Departure",
      withLeg: true, withCancelled: false, withCodeshared: false, withCargo: true, withPrivate: false,
    });
    const response = await fetch(`https://${TIMETABLE_HOST}/flights/airports/icao/${airport}?${query}`, {
      headers: { Accept: "application/json", "X-RapidAPI-Key": key, "X-RapidAPI-Host": TIMETABLE_HOST },
      signal: AbortSignal.timeout(10_000),
    });
    if (response.status === 204) continue;
    if (!response.ok) throw new Error(`the provider answered ${response.status}`);
    for (const item of (await response.json()).departures || []) {
      const scheduled = item.departure?.scheduledTime;
      const leaves = utc(item.departure?.revisedTime) ?? utc(scheduled);
      if (!item.number || !item.arrival?.airport?.icao || leaves === null) continue;
      flights.set(`${item.number}|${scheduled?.utc}`, {
        number: item.number, airline: item.airline?.name || "", to: item.arrival.airport.icao, leaves,
        departs: localTime(scheduled), arrives: localTime(item.arrival.scheduledTime),
      });
    }
  }
  return [...flights.values()].sort((a, b) => a.leaves - b.leaves);
}

// The provider writes times as "2026-12-30 14:05Z" and "2026-12-30 15:05+01:00".
function utc(time) {
  const value = Date.parse(String(time?.utc || "").replace(" ", "T"));
  return Number.isNaN(value) ? null : value;
}

// The day and time on the clocks at that airport, such as "Wed 15:05".
function localTime(time) {
  const [, date, clock] = String(time?.local || "").match(/^(\d{4}-\d{2}-\d{2})[ T](\d{2}:\d{2})/) || [];
  return date ? `${["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][new Date(`${date}T00:00:00Z`).getUTCDay()]} ${clock}` : "";
}

function isAllowedPath(path) {
  const parts = path.split("/").filter(Boolean);
  if (parts[0] !== "v2") return false;
  if (parts[1] === "point" && parts.length === 5) {
    const [lat, lon, radius] = parts.slice(2).map(Number);
    return Number.isFinite(lat) && lat >= -90 && lat <= 90 && Number.isFinite(lon) && lon >= -180 && lon <= 180 && Number.isFinite(radius) && radius >= 1 && radius <= MAX_RADIUS_NM;
  }
  if ((parts[1] === "hex" || parts[1] === "callsign" || parts[1] === "reg") && parts.length === 3) {
    let value;
    try { value = decodeURIComponent(parts[2]); }
    catch { return false; }
    if (/^[a-z0-9 -]{1,40}$/i.test(value)) return true;
    const callsigns = value.split(",");
    return parts[1] === "callsign" && callsigns.length <= MAX_CALLSIGNS && callsigns.every((callsign) => /^[A-Z0-9]{3,8}$/.test(callsign));
  }
  return false;
}

function corsHeaders(request, env) {
  const origin = request.headers.get("Origin") || "*";
  const configured = env.ALLOWED_ORIGIN;
  const allowed = configured && configured !== "*" && origin !== configured ? "null" : origin;
  return new Headers({ "Access-Control-Allow-Origin": allowed, "Access-Control-Allow-Methods": "GET, OPTIONS", "Access-Control-Allow-Headers": "Accept, Content-Type", "Access-Control-Expose-Headers": "Retry-After", "Vary": "Origin" });
}

function withCors(response, cors, extra = {}) {
  const headers = new Headers(response.headers);
  for (const [key, value] of cors) headers.set(key, value);
  for (const [key, value] of Object.entries(extra)) headers.set(key, value);
  return new Response(response.body, { status: response.status, statusText: response.statusText, headers });
}

function headersWith(base, extra) {
  const headers = new Headers(base);
  for (const [key, value] of Object.entries(extra)) headers.set(key, value);
  return headers;
}

function json(value, status, headers = new Headers()) {
  const output = new Headers(headers);
  output.set("Content-Type", "application/json; charset=utf-8");
  output.set("Cache-Control", "no-store");
  return new Response(JSON.stringify(value), { status, headers: output });
}
