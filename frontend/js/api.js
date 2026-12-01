const PROVIDER = "https://api.adsb.lol";
const DEFAULT_WORKER = "https://airscope-api.advikalok17.workers.dev";
const REQUEST_TIMEOUT_MS = 12000;

export class ApiError extends Error {
  constructor(message, status = 0, retryAfter = null) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.retryAfter = retryAfter;
  }
}

export function getWorkerUrl() {
  return localStorage.getItem("airscope-worker-url") || DEFAULT_WORKER;
}

export function setWorkerUrl(value) {
  const clean = value.trim().replace(/\/$/, "");
  if (clean && !/^https:\/\//i.test(clean)) throw new Error("Use an HTTPS Worker URL.");
  if (clean) localStorage.setItem("airscope-worker-url", clean);
  else localStorage.removeItem("airscope-worker-url");
}

function endpoint(path) {
  const worker = getWorkerUrl();
  return worker ? `${worker}/api${path}` : `${PROVIDER}${path}`;
}

async function request(path, signal) {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
  if (signal) signal.addEventListener("abort", () => controller.abort(), { once: true });
  try {
    const response = await fetch(endpoint(path), { headers: { Accept: "application/json" }, signal: controller.signal, cache: "no-store" });
    if (!response.ok) {
      const retry = Number(response.headers.get("Retry-After"));
      if (response.status === 429) throw new ApiError("The data source is rate limiting requests. Please wait before trying again.", 429, retry || 60);
      if (response.status === 404) return { ac: [], total: 0 };
      if (response.status >= 500) throw new ApiError("The aircraft data source is temporarily unavailable.", response.status);
      throw new ApiError(`Aircraft request failed (${response.status}).`, response.status);
    }
    return await response.json();
  } catch (error) {
    if (error instanceof ApiError) throw error;
    if (error.name === "AbortError") throw new ApiError("The request timed out. Check your connection and try again.");
    throw new ApiError("Could not reach the aircraft data source. Check your connection or try again shortly.");
  } finally {
    clearTimeout(timeout);
  }
}

export async function fetchNearby(lat, lon, radius = 200, signal) {
  const boundedRadius = Math.max(1, Math.min(250, Math.round(radius)));
  const path = `/v2/point/${lat.toFixed(3)}/${lon.toFixed(3)}/${boundedRadius}`;
  return normalizeResponse(await request(path, signal));
}

export async function searchAircraft(query, signal) {
  let value = query.trim();
  const explicitRegistration = /^reg:\s*/i.test(value);
  if (explicitRegistration) value = value.replace(/^reg:\s*/i, "").trim();
  if (/^[0-9a-f]{6}$/i.test(value)) return normalizeResponse(await request(`/v2/hex/${encodeURIComponent(value.toLowerCase())}`, signal));
  const clean = value.replace(/[^a-z0-9 -]/gi, "").trim().toUpperCase();
  if (!clean) return { aircraft: [], total: 0 };
  if (explicitRegistration || clean.includes("-")) return normalizeResponse(await request(`/v2/reg/${encodeURIComponent(clean)}`, signal));
  const callsignResult = normalizeResponse(await request(`/v2/callsign/${encodeURIComponent(clean)}`, signal));
  if (callsignResult.aircraft.length || !/^N\d{1,5}[A-Z]?$/i.test(clean)) return callsignResult;
  return normalizeResponse(await request(`/v2/reg/${encodeURIComponent(clean)}`, signal));
}

export function normalizeResponse(payload) {
  const records = Array.isArray(payload?.ac) ? payload.ac : [];
  const aircraft = records.filter((item) => Number.isFinite(item.lat) && Number.isFinite(item.lon) && Number.isFinite(item.lat) && Number.isFinite(item.lon)).map((item) => ({
    hex: String(item.hex || "").trim().toLowerCase(),
    callsign: String(item.flight || "").trim(),
    registration: item.r ? String(item.r).trim() : "",
    type: item.t ? String(item.t).trim() : "",
    lat: Number(item.lat), lon: Number(item.lon),
    altitude: item.alt_baro === "ground" ? "ground" : finite(item.alt_baro),
    altitudeGeom: finite(item.alt_geom), speed: finite(item.gs), heading: finite(item.track), verticalRate: finite(item.baro_rate),
    squawk: item.squawk ? String(item.squawk).trim() : "",
    seen: finite(item.seen_pos) ?? finite(item.seen) ?? null,
    source: "adsb.lol"
  })).filter((item) => item.hex && Math.abs(item.lat) <= 90 && Math.abs(item.lon) <= 180);
  return { aircraft, total: Number(payload?.total) || aircraft.length, now: finite(payload?.now), message: payload?.msg || "" };
}

function finite(value) {
  const number = Number(value);
  return value !== null && value !== undefined && value !== "" && Number.isFinite(number) ? number : null;
}
