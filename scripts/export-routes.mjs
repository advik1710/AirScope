// Writes the route lists that the website and both apps search by airport pair, from the CC0 standing-data routes.
// Usage: node scripts/export-routes.mjs [routes.csv]. Without a file, it downloads the current list.
import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { gunzipSync } from "node:zlib";

const SOURCE = "https://vrs-standing-data.adsb.lol/routes.csv.gz";
const FOLDER = new URL("../assets/routes/", import.meta.url);

async function load(path) {
  if (path) return readFile(path, "utf8");
  const response = await fetch(SOURCE);
  if (!response.ok) throw new Error(`The route list answered ${response.status}`);
  const data = Buffer.from(await response.arrayBuffer());
  return (data[0] === 0x1f && data[1] === 0x8b ? gunzipSync(data) : data).toString("utf8");
}

const [header, ...lines] = (await load(process.argv[2])).replace(/^\uFEFF/, "").split(/\r?\n/);
const names = header.split(",");
const callsignAt = names.indexOf("Callsign");
const airportsAt = names.indexOf("AirportCodes");
if (callsignAt < 0 || airportsAt < 0) throw new Error(`Unexpected columns: ${header}`);

// Files are named after the first two letters of the departure airport's ICAO code, so a search downloads only one.
const files = new Map();
let count = 0;
for (const line of lines) {
  const cells = line.split(",");
  const callsign = cells[callsignAt];
  const stops = (cells[airportsAt] || "").split("-");
  if (!/^[A-Z0-9]{3,8}$/.test(callsign) || stops.length < 2 || !stops.every((code) => /^[A-Z]{4}$/.test(code))) continue;
  count += 1;
  // Someone looking for A to C also wants the flight that stops at B on the way.
  stops.forEach((from, index) => {
    for (const to of stops.slice(index + 1)) {
      if (from === to) continue;
      const name = from.slice(0, 2);
      if (!files.has(name)) files.set(name, new Map());
      const file = files.get(name);
      if (!file.has(from)) file.set(from, new Map());
      const destinations = file.get(from);
      if (!destinations.has(to)) destinations.set(to, new Set());
      destinations.get(to).add(callsign);
    }
  });
}
if (count < 400_000) throw new Error(`Only ${count} routes found, so nothing was written`);

const sorted = (map) => [...map].sort(([a], [b]) => (a < b ? -1 : 1));
await rm(FOLDER, { recursive: true, force: true });
await mkdir(FOLDER, { recursive: true });
for (const [name, origins] of files) {
  // One departure airport a line keeps later updates readable in a diff.
  const rows = sorted(origins).map(([from, destinations]) =>
    `${JSON.stringify(from)}:${JSON.stringify(Object.fromEntries(sorted(destinations).map(([to, callsigns]) => [to, [...callsigns].sort().join(" ")])))}`);
  await writeFile(new URL(`${name}.json`, FOLDER), `{\n${rows.join(",\n")}\n}\n`);
}
console.log(`${count} routes written to ${files.size} files`);
