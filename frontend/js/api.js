// adsb.lol sends no CORS headers, so browser requests always go through a Worker.
const DEFAULT_WORKER = "https://airscope-api.advikalok17.workers.dev";
const REQUEST_TIMEOUT_MS = 12000;
// The Worker may need two slow answers from the timetable provider.
const SCHEDULE_TIMEOUT_MS = 25000;
// The Worker answers 429 to uncached requests from one IP less than a second apart.
const REQUEST_SPACING_MS = 1100;
let nextRequestAt = 0;
let pausedUntil = 0;

export class ApiError extends Error {
  constructor(message, status = 0, retryAfter = null) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.retryAfter = retryAfter;
  }
}

export function getCustomWorkerUrl() {
  return localStorage.getItem("airscope-worker-url") || "";
}

export function setWorkerUrl(value) {
  const clean = value.trim().replace(/\/$/, "");
  if (clean && !/^https:\/\//i.test(clean)) throw new Error("Use an HTTPS Worker URL.");
  if (clean) localStorage.setItem("airscope-worker-url", clean);
  else localStorage.removeItem("airscope-worker-url");
  // The pause belonged to the previous connection.
  pausedUntil = 0;
}

function endpoint(path) {
  return `${getCustomWorkerUrl() || DEFAULT_WORKER}/api${path}`;
}

function abortError() { return new DOMException("The request was cancelled.", "AbortError"); }

function delay(ms, signal) {
  return new Promise((resolve, reject) => {
    const onAbort = () => { clearTimeout(timer); reject(abortError()); };
    const timer = setTimeout(() => { signal?.removeEventListener("abort", onAbort); resolve(); }, ms);
    signal?.addEventListener("abort", onAbort, { once: true });
  });
}

async function waitForTurn(signal) {
  if (signal?.aborted) throw abortError();
  while (Date.now() < nextRequestAt) await delay(nextRequestAt - Date.now(), signal);
  nextRequestAt = Date.now() + REQUEST_SPACING_MS;
}

function rateLimited(seconds) {
  return new ApiError("The data source is rate limiting requests. Please wait before trying again.", 429, seconds);
}

async function request(path, signal) {
  await waitForTurn(signal);
  // Asking again during a rate limit only prolongs it.
  if (Date.now() < pausedUntil) throw rateLimited(Math.ceil((pausedUntil - Date.now()) / 1000));
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
  const onAbort = () => controller.abort();
  signal?.addEventListener("abort", onAbort, { once: true });
  try {
    const response = await fetch(endpoint(path), { headers: { Accept: "application/json" }, signal: controller.signal, cache: "no-store" });
    if (!response.ok) {
      if (response.status === 429) {
        const retry = Number(response.headers.get("Retry-After"));
        const seconds = retry > 0 ? retry : 60;
        pausedUntil = Date.now() + seconds * 1000;
        throw rateLimited(seconds);
      }
      if (response.status === 404) return { ac: [], total: 0 };
      if (response.status >= 500) throw new ApiError("The aircraft data source is temporarily unavailable.", response.status);
      throw new ApiError(`Aircraft request failed (${response.status}).`, response.status);
    }
    return await response.json();
  } catch (error) {
    if (signal?.aborted) throw abortError();
    if (error instanceof ApiError) throw error;
    if (error.name === "AbortError") throw new ApiError("The request timed out. Check your connection and try again.");
    throw new ApiError("Could not reach the aircraft data source. Check your connection or try again shortly.");
  } finally {
    clearTimeout(timeout);
    signal?.removeEventListener("abort", onAbort);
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
  if (!explicitRegistration && /^[0-9a-f]{6}$/i.test(value)) return normalizeResponse(await request(`/v2/hex/${encodeURIComponent(value.toLowerCase())}`, signal));
  const clean = value.replace(/[^a-z0-9 -]/gi, "").trim().toUpperCase();
  if (!clean) return { aircraft: [], total: 0 };
  if (explicitRegistration || clean.includes("-")) return normalizeResponse(await request(`/v2/reg/${encodeURIComponent(clean)}`, signal));
  const callsignResult = normalizeResponse(await request(`/v2/callsign/${encodeURIComponent(clean)}`, signal));
  if (callsignResult.aircraft.length || !/^N[1-9]\d{0,4}[A-Z]{0,2}$/.test(clean)) return callsignResult;
  return normalizeResponse(await request(`/v2/reg/${encodeURIComponent(clean)}`, signal));
}

// Aircraft using any of these callsigns now. The Worker accepts up to 100 in one request.
export async function fetchCallsigns(callsigns, signal) {
  const aircraft = [];
  for (let i = 0; i < callsigns.length; i += 100) {
    try { aircraft.push(...normalizeResponse(await request(`/v2/callsign/${callsigns.slice(i, i + 100).join(",")}`, signal)).aircraft); }
    catch (error) {
      if (error.status === 400) throw new ApiError("This Cloudflare Worker is out of date. Deploy the current version to look up live flights.", 400);
      throw error;
    }
  }
  return aircraft;
}

// Upcoming flights between two ICAO codes, or null when the Worker has no timetable source.
export async function fetchSchedule(from, to, signal) {
  await waitForTurn(signal);
  try {
    const response = await fetch(endpoint(`/schedule/${from}/${to}`), { headers: { Accept: "application/json" }, signal: AbortSignal.any([signal, AbortSignal.timeout(SCHEDULE_TIMEOUT_MS)]), cache: "no-store" });
    // An older Worker does not know this address and answers 404.
    if (response.status === 501 || response.status === 404) return null;
    if (response.ok) return (await response.json()).flights;
  } catch { if (signal.aborted) throw abortError(); }
  throw new ApiError("The timetable is not available right now. Try again later.");
}

// Seconds since the position was measured. It keeps growing after the response arrived.
export function positionAge(aircraft) {
  return aircraft.seen == null ? null : aircraft.seen + (Date.now() - aircraft.receivedAt) / 1000;
}

export function normalizeResponse(payload) {
  const receivedAt = Date.now();
  const records = Array.isArray(payload?.ac) ? payload.ac : [];
  const aircraft = records.filter((item) => Number.isFinite(item.lat) && Number.isFinite(item.lon)).map((item) => ({
    hex: String(item.hex || "").trim().toLowerCase(),
    callsign: String(item.flight || "").trim(),
    registration: item.r ? String(item.r).trim() : "",
    type: item.t ? String(item.t).trim() : "",
    lat: Number(item.lat), lon: Number(item.lon),
    altitude: item.alt_baro === "ground" ? "ground" : finite(item.alt_baro),
    altitudeGeom: finite(item.alt_geom), speed: finite(item.gs), heading: finite(item.track), verticalRate: finite(item.baro_rate),
    squawk: item.squawk ? String(item.squawk).trim() : "",
    seen: finite(item.seen_pos) ?? finite(item.seen) ?? null,
    receivedAt,
    source: "adsb.lol",
    raw: item
  })).filter((item) => item.hex && Math.abs(item.lat) <= 90 && Math.abs(item.lon) <= 180);
  return { aircraft, total: Number(payload?.total) || aircraft.length, now: finite(payload?.now), message: payload?.msg || "" };
}

function finite(value) {
  const number = Number(value);
  return value !== null && value !== undefined && value !== "" && Number.isFinite(number) ? number : null;
}
