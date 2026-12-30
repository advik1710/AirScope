import test from "node:test";
import assert from "node:assert/strict";
import worker from "../worker/index.js";

const cacheEntries = new Map();
let upstreamRequests = 0;
globalThis.caches = { default: {
  async match(request) { return cacheEntries.get(request.url)?.clone(); },
  async put(request, response) { cacheEntries.set(request.url, response.clone()); }
} };
globalThis.fetch = async () => {
  upstreamRequests += 1;
  return new Response(JSON.stringify({ ac: [], total: 0 }), { status: 200, headers: { "Content-Type": "application/json" } });
};

const invoke = (path, ip = "192.0.2.10") => worker.fetch(new Request(`https://worker.example${path}`, { headers: { Origin: "https://example.github.io", "CF-Connecting-IP": ip } }), { ALLOWED_ORIGIN: "https://example.github.io" }, { waitUntil: (promise) => promise });

test("validates, proxies, caches, and returns CORS for allowed nearby query", async () => {
  const first = await invoke("/api/v2/point/25/55/100");
  assert.equal(first.status, 200);
  assert.equal(first.headers.get("Access-Control-Allow-Origin"), "https://example.github.io");
  assert.equal(first.headers.get("X-AirScope-Cache"), "MISS");
  const second = await invoke("/api/v2/point/25/55/100");
  assert.equal(second.status, 200);
  assert.equal(second.headers.get("X-AirScope-Cache"), "HIT");
  assert.equal(upstreamRequests, 1);
  const limited = await invoke("/api/v2/point/26/55/100");
  assert.equal(limited.status, 429);
  assert.equal(limited.headers.get("Access-Control-Expose-Headers"), "Retry-After");
  assert.equal(limited.headers.get("Access-Control-Allow-Origin"), "https://example.github.io");
});

test("rejects unsupported and out-of-range requests", async () => {
  const unsupported = await invoke("/api/v2/all");
  assert.equal(unsupported.status, 400);
  const tooFar = await invoke("/api/v2/point/25/55/900", "192.0.2.11");
  assert.equal(tooFar.status, 400);
});

test("answers browser preflight requests with CORS headers", async () => {
  const response = await worker.fetch(new Request("https://worker.example/api/v2/point", { method: "OPTIONS", headers: { Origin: "https://example.github.io" } }), { ALLOWED_ORIGIN: "https://example.github.io" }, { waitUntil: () => {} });
  assert.equal(response.status, 204);
  assert.equal(response.headers.get("Access-Control-Allow-Origin"), "https://example.github.io");
  assert.equal(response.headers.get("Access-Control-Max-Age"), "86400");
});

test("does not let clients cache provider errors", async () => {
  const workingFetch = globalThis.fetch;
  globalThis.fetch = async () => new Response("{}", { status: 503 });
  try {
    const response = await invoke("/api/v2/hex/abcdef", "192.0.2.12");
    assert.equal(response.status, 503);
    assert.equal(response.headers.get("Access-Control-Expose-Headers"), "Retry-After");
    assert.equal(response.headers.get("Cache-Control"), "no-store");
  } finally { globalThis.fetch = workingFetch; }
});

test("accepts a list of callsigns, but only in a callsign search", async () => {
  const list = (count) => Array.from({ length: count }, (_, index) => `BAW${index}`).join(",");
  assert.equal((await invoke(`/api/v2/callsign/${list(100)}`, "192.0.2.13")).status, 200);
  assert.equal((await invoke(`/api/v2/callsign/${list(101)}`, "192.0.2.14")).status, 400);
  assert.equal((await invoke("/api/v2/callsign/BAW1,,BAW2", "192.0.2.14")).status, 400);
  assert.equal((await invoke("/api/v2/reg/ABCD,EFGH", "192.0.2.14")).status, 400);
});

test("lists upcoming flights between two airports and asks the provider once per departure airport", async () => {
  const stored = new Map();
  const TIMETABLES = {
    async get(key) { return stored.has(key) ? JSON.parse(stored.get(key)) : null; },
    async put(key, value, { expirationTtl }) { assert.equal(expirationTtl, 21600); stored.set(key, value); },
  };
  const ask = (path, env, ip) => worker.fetch(new Request(`https://worker.example/api/schedule/${path}`, { headers: { "CF-Connecting-IP": ip } }), env, {});
  assert.equal((await ask("EGLL/KJFK", {}, "192.0.2.20")).status, 501);
  assert.equal((await ask("EGLL/KJFK", { AERODATABOX_KEY: "key" }, "192.0.2.20")).status, 501);

  const env = { AERODATABOX_KEY: "key", TIMETABLES };
  assert.equal((await ask("LHR/JFK", env, "192.0.2.20")).status, 400);
  const at = (hours) => `${new Date(Date.now() + hours * 3_600_000).toISOString().slice(0, 16).replace("T", " ")}Z`;
  const flight = (number, icao, hours, revised) => ({
    number, airline: { name: "British Airways" },
    departure: { scheduledTime: { utc: at(hours), local: "2026-12-30 23:05+00:00" }, ...(revised && { revisedTime: { utc: at(revised) } }) },
    arrival: { airport: { icao }, scheduledTime: { utc: at(hours + 8), local: "2026-12-31 02:10-05:00" } },
  });
  const workingFetch = globalThis.fetch;
  const asked = [];
  globalThis.fetch = async (url, { headers }) => {
    asked.push(new URL(url).searchParams.get("offsetMinutes"));
    assert.equal(headers["X-RapidAPI-Key"], "key");
    if (asked.length > 1) return new Response(JSON.stringify({ departures: [flight("BA 3", "KJFK", 13), flight("BA 2", "KJFK", 2)] }));
    return new Response(JSON.stringify({ departures: [flight("BA 2", "KJFK", 2), flight("BA 9", "OMDB", 3), flight("BA 0", "KJFK", -1), flight("BA 1", "KJFK", -1, 1), { number: "BA 5" }] }));
  };
  try {
    const answer = await (await ask("EGLL/KJFK", env, "192.0.2.21")).json();
    assert.deepEqual(answer.flights.map(({ number }) => number), ["BA 1", "BA 2", "BA 3"]);
    assert.deepEqual(answer.flights[1], { number: "BA 2", airline: "British Airways", departs: "Wed 23:05", arrives: "Thu 02:10" });
    // Another destination from the same airport needs no new request, so it is not rate limited either.
    const other = await (await ask("EGLL/OMDB", env, "192.0.2.21")).json();
    assert.deepEqual(other.flights.map(({ number }) => number), ["BA 9"]);
    assert.deepEqual(asked, ["0", "720"]);
    globalThis.fetch = async () => new Response("{}", { status: 429 });
    const failed = await ask("EHAM/KJFK", env, "192.0.2.22");
    assert.equal(failed.status, 503);
    assert.equal(stored.has("EHAM"), false);
  } finally { globalThis.fetch = workingFetch; }
});
