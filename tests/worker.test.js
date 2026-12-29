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
