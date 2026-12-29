// Turns one raw ADS-B record into labelled, readable sections.
// desktop/src/fields.rs mirrors this file; tests/fixtures/fields.json keeps both in step.
const SOURCES = {
  adsb_icao: "ADS-B transponder", adsb_icao_nt: "ADS-B, not a transponder", adsr_icao: "ADS-B rebroadcast", tisb_icao: "TIS-B",
  adsc: "ADS-C by satellite", mlat: "Multilateration", other: "Other", mode_s: "Mode S, no position",
  adsb_other: "ADS-B, non-ICAO address", adsr_other: "ADS-B rebroadcast, non-ICAO address", tisb_other: "TIS-B, non-ICAO address", tisb_trackfile: "TIS-B radar track"
};
const CATEGORIES = {
  A0: "not specified", A1: "light", A2: "small", A3: "large", A4: "high vortex", A5: "heavy", A6: "high performance", A7: "rotorcraft",
  B0: "not specified", B1: "glider", B2: "lighter than air", B3: "parachutist", B4: "ultralight", B6: "drone", B7: "space vehicle",
  C0: "not specified", C1: "emergency vehicle", C2: "service vehicle", C3: "point obstacle", C4: "cluster obstacle", C5: "line obstacle"
};
const EMERGENCIES = {
  none: "None", general: "General emergency", lifeguard: "Medical flight", minfuel: "Minimum fuel", nordo: "No radio",
  unlawful: "Unlawful interference", downed: "Downed aircraft", reserved: "Reserved"
};
const MODES = { autopilot: "Autopilot", vnav: "VNAV", althold: "Altitude hold", approach: "Approach", lnav: "LNAV", tcas: "TCAS" };
const FLAGS = [[1, "Military"], [2, "Interesting"], [4, "PIA"], [8, "LADD"]];
const SIL_TYPES = { unknown: "Unknown", perhour: "Per flight hour", persample: "Per sample" };
const NAC_P = ["unknown", "under 10 nmi", "under 4 nmi", "under 2 nmi", "under 1 nmi", "under 0.5 nmi", "under 0.3 nmi", "under 0.1 nmi", "under 0.05 nmi", "under 30 m", "under 10 m", "under 3 m"];
const NAC_V = ["unknown", "under 10 m/s", "under 3 m/s", "under 1 m/s", "under 0.3 m/s"];
const RISK = ["unknown", "1 in 1,000", "1 in 100,000", "1 in 10 million"];
const GVA = ["unknown", "under 150 m", "under 45 m"];

const isNumber = (value) => typeof value === "number" && Number.isFinite(value);
const number = (value, digits = 0) => {
  const text = Math.abs(value).toFixed(digits);
  const [whole, fraction] = text.split(".");
  const grouped = whole.replace(/\B(?=(\d{3})+$)/g, ",") + (fraction ? `.${fraction}` : "");
  return value < 0 && Number(text) !== 0 ? `-${grouped}` : grouped;
};
const unit = (suffix, digits = 0) => (value) => isNumber(value) ? `${number(value, digits)}${suffix}` : null;
const signed = (suffix, digits = 0) => (value) => {
  if (!isNumber(value)) return null;
  const text = number(value, digits);
  return `${value > 0 && Number(text.replaceAll(",", "")) !== 0 ? "+" : ""}${text}${suffix}`;
};
const text = (value) => typeof value === "string" && value.trim() ? value.trim() : null;
const named = (names) => (value) => text(value) && (names[text(value)] ?? text(value));
const level = (names) => (value) => isNumber(value) ? (names[value] ? `${value}, ${names[value]}` : `${value}`) : null;
const yesNo = (value) => value === 1 || value === true ? "Yes" : value === 0 || value === false ? "No" : null;
const coordinates = (lat, lon) => isNumber(lat) && isNumber(lon) ? `${lat.toFixed(4)}, ${lon.toFixed(4)}` : null;
const altitude = (value) => value === "ground" ? "On ground" : unit(" ft")(value);
const list = (names = {}) => (value) => Array.isArray(value) ? value.map((item) => names[item] ?? String(item)).join(", ") || "None" : null;
const degrees = (value) => isNumber(value) ? `${((Math.round(value) % 360) + 360) % 360}°` : null;

function flags(value) {
  if (!isNumber(value)) return null;
  return FLAGS.filter(([bit]) => value & bit).map(([, name]) => name).join(", ") || "None";
}
function roll(value) {
  if (!isNumber(value)) return null;
  const size = number(Math.abs(value), 1);
  return size === "0.0" ? "Level" : `${size}° ${value < 0 ? "left" : "right"}`;
}
function utc(value) {
  if (!isNumber(value)) return null;
  const date = new Date(value * 1000);
  return Number.isNaN(date.getTime()) ? null : `${date.toISOString().slice(0, 16).replace("T", " ")} UTC`;
}
function lastPosition(value) {
  const place = coordinates(value?.lat, value?.lon);
  return place && (isNumber(value.seen_pos) ? `${place}, ${number(value.seen_pos)} s old` : place);
}
function category(value) {
  const code = text(value);
  return code && (CATEGORIES[code] ? `${code}, ${CATEGORIES[code]}` : code);
}

// [label, format, ...keys]: format receives the value of each key.
const SECTIONS = [
  ["Altitude and speed", [
    ["Barometric altitude", altitude, "alt_baro"],
    ["Geometric altitude", unit(" ft"), "alt_geom"],
    ["Barometric climb rate", signed(" ft/min"), "baro_rate"],
    ["Geometric climb rate", signed(" ft/min"), "geom_rate"],
    ["Ground speed", unit(" kt"), "gs"],
    ["Indicated airspeed", unit(" kt"), "ias"],
    ["True airspeed", unit(" kt"), "tas"],
    ["Mach", unit("", 3), "mach"]
  ]],
  ["Direction", [
    ["Ground track", degrees, "track"],
    ["Calculated track", degrees, "calc_track"],
    ["True heading", degrees, "true_heading"],
    ["Magnetic heading", degrees, "mag_heading"],
    ["Turn rate", signed("°/s", 2), "track_rate"],
    ["Bank angle", roll, "roll"]
  ]],
  ["Autopilot settings", [
    ["Selected altitude", unit(" ft"), "nav_altitude_mcp"],
    ["FMS altitude", unit(" ft"), "nav_altitude_fms"],
    ["Selected heading", degrees, "nav_heading"],
    ["Altimeter setting", unit(" hPa", 1), "nav_qnh"],
    ["Modes on", list(MODES), "nav_modes"]
  ]],
  ["Weather, calculated", [
    ["Wind from", degrees, "wd"],
    ["Wind speed", unit(" kt"), "ws"],
    ["Outside air", unit(" °C"), "oat"],
    ["Total air", unit(" °C"), "tat"]
  ]],
  ["Identity and status", [
    ["Aircraft", text, "desc"],
    ["Category", category, "category"],
    ["Emergency", named(EMERGENCIES), "emergency"],
    ["Alert", yesNo, "alert"],
    ["Ident", yesNo, "spi"],
    ["Collision advisory", text, "acas_ra"],
    ["Database flags", flags, "dbFlags"],
    ["ADS-B version", level([]), "version"]
  ]],
  ["Position", [
    ["Coordinates", coordinates, "lat", "lon"],
    ["Position age at update", unit(" s", 1), "seen_pos"],
    ["Distance from map center", unit(" nmi", 1), "dst"],
    ["Bearing from map center", degrees, "dir"],
    ["Last known position", lastPosition, "lastPosition"],
    ["Estimated position", coordinates, "rr_lat", "rr_lon"],
    ["GPS last reliable", utc, "gpsOkBefore"],
    ["GPS last reliable at", coordinates, "gpsOkLat", "gpsOkLon"]
  ]],
  ["Reception", [
    ["Source", named(SOURCES), "type"],
    ["Signal strength", unit(" dBFS", 1), "rssi"],
    ["Messages received", unit(""), "messages"],
    ["Last message at update", unit(" s", 1), "seen"],
    ["From multilateration", list(), "mlat"],
    ["From TIS-B", list(), "tisb"]
  ]],
  ["Accuracy and integrity", [
    ["Position accuracy (NACp)", level(NAC_P), "nac_p"],
    ["Velocity accuracy (NACv)", level(NAC_V), "nac_v"],
    ["Altitude accuracy (GVA)", level(GVA), "gva"],
    ["Position integrity (NIC)", level([]), "nic"],
    ["Containment radius", (value) => value === 0 ? "Unknown" : unit(" m")(value), "rc"],
    ["Altitude cross-check", level(["not checked", "checked"]), "nic_baro"],
    ["Source integrity (SIL)", level(RISK), "sil"],
    ["SIL basis", named(SIL_TYPES), "sil_type"],
    ["Design assurance (SDA)", level(RISK), "sda"]
  ]]
];
// Shown in the strip above the sections.
const SHOWN_ABOVE = ["hex", "flight", "r", "t", "squawk"];
const KNOWN = new Set([...SHOWN_ABOVE, ...SECTIONS.flatMap(([, rows]) => rows.flatMap(([, , ...keys]) => keys))]);

export function describeAircraft(raw = {}) {
  const missing = [];
  const sections = SECTIONS.map(([title, rows]) => ({
    title,
    rows: rows.flatMap(([label, format, ...keys]) => {
      const values = keys.map((key) => raw[key]);
      if (values.every((value) => value === undefined || value === null)) { missing.push(label); return []; }
      // Anything the formatter does not recognize is shown as sent rather than hidden.
      return [{ label, value: format(...values) ?? plain(values.length > 1 ? values : values[0]) }];
    })
  }));
  // Fields added to the feed later still appear, under their original names.
  const extra = Object.keys(raw).filter((key) => !KNOWN.has(key) && raw[key] !== null).sort();
  sections.push({ title: "Other fields", rows: extra.map((key) => ({ label: key, value: plain(raw[key]) })) });
  return { sections: sections.filter((section) => section.rows.length), missing };
}

function plain(value) { return (typeof value === "string" ? value.trim() : JSON.stringify(value)) || "Empty"; }

export function isEmergency(raw = {}) {
  return ["7500", "7600", "7700"].includes(raw.squawk) || !["none", "reserved", undefined, null, ""].includes(raw.emergency);
}
