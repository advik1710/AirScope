import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { findAirport, onRoute, routeQuery } from "../frontend/js/route-search.js";

const read = async (path) => JSON.parse(await readFile(new URL(path, import.meta.url), "utf8"));
const cases = await read("./fixtures/route-search.json");

test("recognizes a route among other searches", () => {
  for (const { text, codes } of cases.queries) assert.deepEqual(routeQuery(text), codes, text);
});

test("shows only aircraft that can be flying the route", () => {
  for (const { name, from, to, aircraft, shown } of cases.live) {
    assert.equal(onRoute(cases.airports[from], cases.airports[to], aircraft), shown, name);
  }
});

test("finds airports by either code and lists flights between them", async () => {
  const airports = await read("../assets/airports/airports.json");
  const heathrow = findAirport("LHR", airports);
  assert.deepEqual(findAirport("EGLL", airports), heathrow);
  assert.equal(heathrow.icao, "EGLL");
  assert.equal(findAirport("QQQ", airports), null);
  const routes = await read("../assets/routes/EG.json");
  assert.match(routes.EGLL.KJFK, /^[A-Z0-9]{3,8}( [A-Z0-9]{3,8})+$/);
});
