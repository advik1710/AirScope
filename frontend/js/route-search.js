import { fetchCallsigns, fetchSchedule } from "./api.js";
import { bearing, distance, MAX_DETOUR } from "./routes.js";

// Within this many nautical miles of an airport, an aircraft can point anywhere while it takes off or lands.
const TURNING = 20;
const files = new Map();

// "LHR-JFK", "LHR JFK" and "EGLL to KJFK" are routes. Callsigns and registrations never look like that.
export function routeQuery(text) {
  const found = String(text).trim().toUpperCase().match(/^([A-Z]{3,4})(?:\s*[-–→>]\s*|\s+TO\s+|\s+)([A-Z]{3,4})$/);
  return found && [found[1], found[2]];
}

// Whether an aircraft whose callsign is listed for a route can be flying it now, from one airport towards the other.
export function onRoute(from, to, { lat, lon, heading, altitude }) {
  const here = { lat, lon };
  const start = distance(here, from); const end = distance(here, to);
  if (start + end - distance(from, to) > MAX_DETOUR) return false;
  if (altitude === "ground" || !Number.isFinite(heading) || Math.min(start, end) <= TURNING) return true;
  // The same callsign can fly back again, so an aircraft heading the other way is not on this route.
  return Math.abs(((bearing(here, to) - heading) % 360 + 540) % 360 - 180) <= 90;
}

async function load(path) {
  if (!files.has(path)) {
    const file = fetch(new URL(`../../assets/${path}.json`, import.meta.url)).then((response) => {
      // There is no route file for a region without listed flights.
      if (response.status === 404 && path.startsWith("routes/")) return {};
      if (!response.ok) throw new Error(`${path} answered ${response.status}`);
      return response.json();
    });
    files.set(path, file);
    file.catch(() => files.delete(path));
  }
  try { return await files.get(path); }
  catch { throw new Error("Could not load the route list. Check your connection and try again."); }
}

// Route lists and timetables use four-letter ICAO codes, so an airport without one cannot be looked up.
export function findAirport(code, rows) {
  const row = rows.find((item) => /^[A-Z]{4}$/.test(item[0]) && item[code.length === 3 ? 1 : 0] === code);
  return row ? { icao: row[0], code: row[1] || row[0], name: row[2], lat: row[3], lon: row[4] } : null;
}

export async function findAirports(codes) {
  const airports = await load("airports/airports");
  const found = codes.map((code) => findAirport(code, airports));
  if (found.every(Boolean)) return found;
  // Some small airfields have airline flights too, but their list is large, so it is read only when needed.
  const airfields = await load("airports/airfields");
  return found.map((airport, index) => airport || findAirport(codes[index], airfields));
}

export async function findLive(from, to, signal) {
  const listed = (await load(`routes/${from.icao.slice(0, 2)}`))[from.icao]?.[to.icao];
  if (!listed) return [];
  const aircraft = await fetchCallsigns(listed.split(" "), signal);
  return aircraft.filter((item) => onRoute(from, to, item));
}

export const findScheduled = (from, to, signal) => fetchSchedule(from.icao, to.icao, signal);
