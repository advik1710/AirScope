const PROVIDER = "https://api.adsb.lol";
const MAX_RADIUS_NM = 250;
const CACHE_SECONDS = 30;
const RATE_SECONDS = 1;
const lastRequestByIp = new Map();

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    const cors = corsHeaders(request, env);
    if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: headersWith(cors, { "Access-Control-Max-Age": "86400" }) });
    if (request.method !== "GET") return json({ error: "Only GET requests are supported." }, 405, cors);
    if (url.pathname === "/health") return json({ status: "ok", provider: "adsb.lol" }, 200, cors);
    if (!url.pathname.startsWith("/api/v2/")) return json({ error: "Not found." }, 404, cors);

    const providerPath = url.pathname.slice(4);
    if (!isAllowedPath(providerPath)) return json({ error: "Unsupported aircraft query." }, 400, cors);
    const cacheKey = new Request(`${PROVIDER}${providerPath}`, { method: "GET" });
    const cache = caches.default;
    const cached = await cache.match(cacheKey);
    if (cached) return withCors(cached, cors, { "X-AirScope-Cache": "HIT" });
    const clientIp = request.headers.get("CF-Connecting-IP") || "unknown";
    const now = Date.now();
    const last = lastRequestByIp.get(clientIp) || 0;
    if (now - last < RATE_SECONDS * 1000) return json({ error: "Please wait before making another request." }, 429, headersWith(cors, { "Retry-After": "1" }));
    lastRequestByIp.set(clientIp, now);
    // Bound the in-memory table; entries are only a best-effort edge-side guard.
    if (lastRequestByIp.size > 1000) {
      for (const [ip, timestamp] of lastRequestByIp) if (now - timestamp > 60_000) lastRequestByIp.delete(ip);
      while (lastRequestByIp.size > 1000) lastRequestByIp.delete(lastRequestByIp.keys().next().value);
    }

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

function isAllowedPath(path) {
  const parts = path.split("/").filter(Boolean);
  if (parts[0] !== "v2") return false;
  if (parts[1] === "point" && parts.length === 5) {
    const [lat, lon, radius] = parts.slice(2).map(Number);
    return Number.isFinite(lat) && lat >= -90 && lat <= 90 && Number.isFinite(lon) && lon >= -180 && lon <= 180 && Number.isFinite(radius) && radius >= 1 && radius <= MAX_RADIUS_NM;
  }
  if ((parts[1] === "hex" || parts[1] === "callsign" || parts[1] === "reg") && parts.length === 3) {
    try { return /^[a-z0-9 -]{1,40}$/i.test(decodeURIComponent(parts[2])); }
    catch { return false; }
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
