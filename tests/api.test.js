import test from "node:test";
import assert from "node:assert/strict";
import { fetchNearby, normalizeResponse, searchAircraft } from "../frontend/js/api.js";

const originalFetch = globalThis.fetch;
const originalStorage = globalThis.localStorage;
const calls = [];
let providerFetch;

test.before(() => {
  globalThis.localStorage = { getItem: () => null, removeItem: () => {}, setItem: () => {} };
  providerFetch = async (url) => {
    calls.push(String(url));
    return new Response(JSON.stringify({ ac: [{ hex: "abc123", flight: "TEST 42 ", lat: 25.1, lon: 55.2, alt_baro: 31000, gs: 420.4, track: 183, baro_rate: -64, squawk: "1200", seen_pos: 4, r: "N123AB", t: "A320" }], total: 1 }), { status: 200, headers: { "Content-Type": "application/json" } });
  };
  globalThis.fetch = providerFetch;
});

test.after(() => { globalThis.fetch = originalFetch; globalThis.localStorage = originalStorage; });

test("normalizes aircraft fields and preserves missing fields as null or empty", () => {
  const normalized = normalizeResponse({ ac: [{ hex: "ABC123", lat: 25.1, lon: 55.2, flight: " TEST 42 " }] });
  assert.equal(normalized.aircraft[0].hex, "abc123");
  assert.equal(normalized.aircraft[0].callsign, "TEST 42");
  assert.equal(normalized.aircraft[0].speed, null);
  assert.equal(normalized.aircraft[0].registration, "");
  assert.equal(normalized.aircraft[0].lat, 25.1);
});

test("fetches nearby aircraft and clamps radius to the provider maximum", async () => {
  const result = await fetchNearby(25.1, 55.2, 800);
  assert.match(calls.at(-1), /\/v2\/point\/25\.100\/55\.200\/250$/);
  assert.equal(result.aircraft[0].registration, "N123AB");
  assert.equal(result.aircraft[0].heading, 183);
  assert.equal(result.aircraft[0].altitude, 31000);
});

test("searches by ICAO24, exact callsign, and registration", async () => {
  await searchAircraft("abc123");
  assert.match(calls.at(-1), /\/v2\/hex\/abc123$/);
  await searchAircraft("TEST 42");
  assert.match(calls.at(-1), /\/v2\/callsign\/TEST%2042$/);
  await searchAircraft("reg:N123AB");
  assert.match(calls.at(-1), /\/v2\/reg\/N123AB$/);
  await searchAircraft("reg:ABCDEF");
  assert.match(calls.at(-1), /\/v2\/reg\/ABCDEF$/);
});

test("falls back to registration for N-numbers and spaces the two requests", async () => {
  const times = [];
  globalThis.fetch = async (url) => {
    times.push([String(url).replace(/^.*\/v2/, ""), Date.now()]);
    return new Response(JSON.stringify({ ac: [] }), { status: 200 });
  };
  try {
    await searchAircraft("N123AB");
    assert.deepEqual(times.map(([path]) => path), ["/callsign/N123AB", "/reg/N123AB"]);
    assert.ok(times[1][1] - times[0][1] >= 1000);
  } finally { globalThis.fetch = providerFetch; }
});

test("reports a cancelled request as AbortError, not as a timeout", async () => {
  globalThis.fetch = (url, { signal }) => new Promise((resolve, reject) => {
    signal.addEventListener("abort", () => reject(new DOMException("aborted", "AbortError")));
  });
  try {
    const inFlight = new AbortController();
    setTimeout(() => inFlight.abort(), 1300);
    await assert.rejects(fetchNearby(25, 55, 100, inFlight.signal), { name: "AbortError" });
    const waiting = new AbortController();
    waiting.abort();
    await assert.rejects(fetchNearby(25, 55, 100, waiting.signal), { name: "AbortError" });
  } finally { globalThis.fetch = providerFetch; }
});

test("surfaces provider rate limits and retry hints", async () => {
  globalThis.fetch = async () => new Response(JSON.stringify({ error: "limited" }), { status: 429, headers: { "Retry-After": "45" } });
  try {
    await assert.rejects(fetchNearby(25, 55), (error) => error.status === 429 && error.retryAfter === 45);
  } finally { globalThis.fetch = providerFetch; }
});
