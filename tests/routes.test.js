import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { currentLeg, parseRoute, routePath } from "../frontend/js/routes.js";
import { airportFeatures } from "../frontend/js/airports.js";

const cases = JSON.parse(await readFile(new URL("fixtures/routes.json", import.meta.url), "utf8"));

test("only airline callsigns are looked up", () => {
  for (const { callsign, path } of cases.paths) assert.equal(routePath(callsign), path, callsign);
});

test("picks the leg that fits the aircraft, or none", () => {
  for (const { name, stops, aircraft, leg } of cases.legs) {
    const airports = parseRoute({ _airports: stops.map(stop => ({ ...cases.airports[stop], iata: stop, name: stop })) });
    const found = currentLeg(airports, aircraft);
    assert.deepEqual(found && [found.from.code, found.to.code], leg, name);
  }
});

test("rejects routes that cannot be placed", () => {
  assert.equal(parseRoute(null), null);
  assert.equal(parseRoute({ _airports: [{ iata: "LHR", lat: 51.5, lon: -0.5 }] }), null);
  assert.equal(parseRoute({ _airports: [{ iata: "LHR", lat: 51.5, lon: -0.5 }, { iata: "VCE" }] }), null);
});

test("the airport files are complete and in the expected format", async () => {
  for (const [file, sizes, least] of [["airports", [0, 1], 5000], ["airfields", [2], 40000]]) {
    const rows = JSON.parse(await readFile(new URL(`../assets/airports/${file}.json`, import.meta.url), "utf8"));
    assert.ok(rows.length >= least);
    for (const [code, iata, name, lat, lon, size] of rows) {
      assert.ok(code && typeof iata === "string" && name && Math.abs(lat) <= 90 && Math.abs(lon) <= 180 && sizes.includes(size), code);
    }
    if (file === "airports") {
      const heathrow = airportFeatures(rows).features.find(({ properties }) => properties.code === "LHR");
      const [lon, lat] = heathrow.geometry.coordinates;
      assert.ok(Math.abs(lat - 51.47) < 0.02 && Math.abs(lon + 0.46) < 0.02);
    }
  }
});
