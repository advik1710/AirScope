// Writes the airport lists that the website and both apps share, from the public-domain OurAirports data.
// Usage: node scripts/export-airports.mjs [airports.csv]. Without a file, it downloads the current list.
import { readFile, writeFile } from "node:fs/promises";

const SOURCE = "https://davidmegginson.github.io/ourairports-data/airports.csv";
const SIZES = { large_airport: 0, medium_airport: 1, small_airport: 2 };

function parseCsv(text) {
  const rows = [];
  let row = [];
  let field = "";
  let quoted = false;
  for (let i = 0; i < text.length; i += 1) {
    const char = text[i];
    if (quoted) {
      if (char !== '"') field += char;
      else if (text[i + 1] === '"') { field += '"'; i += 1; }
      else quoted = false;
    } else if (char === '"') quoted = true;
    else if (char === "," || char === "\n") {
      row.push(field);
      field = "";
      if (char === "\n") { rows.push(row); row = []; }
    } else if (char !== "\r") field += char;
  }
  if (field || row.length) rows.push([...row, field]);
  const [header, ...body] = rows;
  return body.filter((cells) => cells.length === header.length)
    .map((cells) => Object.fromEntries(header.map((name, index) => [name, cells[index]])));
}

async function load(path) {
  if (path) return readFile(path, "utf8");
  const response = await fetch(SOURCE);
  if (!response.ok) throw new Error(`OurAirports answered ${response.status}`);
  return response.text();
}

const airports = parseCsv(await load(process.argv[2]))
  .filter((row) => row.type in SIZES && row.latitude_deg && row.longitude_deg)
  .map((row) => [
    row.icao_code || row.gps_code || row.ident,
    row.iata_code,
    row.name.trim(),
    Number(Number(row.latitude_deg).toFixed(4)),
    Number(Number(row.longitude_deg).toFixed(4)),
    SIZES[row.type],
  ])
  .sort((a, b) => a[5] - b[5] || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
if (airports.length < 40_000) throw new Error(`Only ${airports.length} airports found, so nothing was written`);

// Each row is [ICAO or local code, IATA code, name, latitude, longitude, size]. Size 0 is large, 1 medium, 2 small.
const save = (name, rows) => writeFile(
  new URL(`../assets/airports/${name}.json`, import.meta.url),
  `[\n${rows.map((row) => JSON.stringify(row)).join(",\n")}\n]\n`,
);
await save("airports", airports.filter((row) => row[5] < 2));
await save("airfields", airports.filter((row) => row[5] === 2));
console.log(`${airports.length} airports written`);
