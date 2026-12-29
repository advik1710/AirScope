//! Turns one raw ADS-B record into labelled, readable sections.
//! Mirrors frontend/js/fields.js; tests/fixtures/fields.json keeps both in step.
use serde_json::{Map, Value};

pub type Record = Map<String, Value>;

#[derive(Debug, PartialEq)]
pub struct Section {
    pub title: &'static str,
    pub rows: Vec<(String, String)>,
}

type Names = &'static [(&'static str, &'static str)];

const SOURCES: Names = &[
    ("adsb_icao", "ADS-B transponder"), ("adsb_icao_nt", "ADS-B, not a transponder"), ("adsr_icao", "ADS-B rebroadcast"),
    ("tisb_icao", "TIS-B"), ("adsc", "ADS-C by satellite"), ("mlat", "Multilateration"), ("other", "Other"),
    ("mode_s", "Mode S, no position"), ("adsb_other", "ADS-B, non-ICAO address"), ("adsr_other", "ADS-B rebroadcast, non-ICAO address"),
    ("tisb_other", "TIS-B, non-ICAO address"), ("tisb_trackfile", "TIS-B radar track"),
];
const CATEGORIES: Names = &[
    ("A0", "not specified"), ("A1", "light"), ("A2", "small"), ("A3", "large"), ("A4", "high vortex"), ("A5", "heavy"),
    ("A6", "high performance"), ("A7", "rotorcraft"), ("B0", "not specified"), ("B1", "glider"), ("B2", "lighter than air"),
    ("B3", "parachutist"), ("B4", "ultralight"), ("B6", "drone"), ("B7", "space vehicle"), ("C0", "not specified"),
    ("C1", "emergency vehicle"), ("C2", "service vehicle"), ("C3", "point obstacle"), ("C4", "cluster obstacle"), ("C5", "line obstacle"),
];
const EMERGENCIES: Names = &[
    ("none", "None"), ("general", "General emergency"), ("lifeguard", "Medical flight"), ("minfuel", "Minimum fuel"),
    ("nordo", "No radio"), ("unlawful", "Unlawful interference"), ("downed", "Downed aircraft"), ("reserved", "Reserved"),
];
const MODES: Names = &[
    ("autopilot", "Autopilot"), ("vnav", "VNAV"), ("althold", "Altitude hold"), ("approach", "Approach"), ("lnav", "LNAV"), ("tcas", "TCAS"),
];
const SIL_TYPES: Names = &[("unknown", "Unknown"), ("perhour", "Per flight hour"), ("persample", "Per sample")];
const FLAGS: &[(i64, &str)] = &[(1, "Military"), (2, "Interesting"), (4, "PIA"), (8, "LADD")];
const NAC_P: &[&str] = &[
    "unknown", "under 10 nmi", "under 4 nmi", "under 2 nmi", "under 1 nmi", "under 0.5 nmi", "under 0.3 nmi", "under 0.1 nmi",
    "under 0.05 nmi", "under 30 m", "under 10 m", "under 3 m",
];
const NAC_V: &[&str] = &["unknown", "under 10 m/s", "under 3 m/s", "under 1 m/s", "under 0.3 m/s"];
const RISK: &[&str] = &["unknown", "1 in 1,000", "1 in 100,000", "1 in 10 million"];
const GVA: &[&str] = &["unknown", "under 150 m", "under 45 m"];
const CHECKED: &[&str] = &["not checked", "checked"];

enum Format {
    Altitude,
    Unit(&'static str, usize),
    Signed(&'static str, usize),
    Degrees,
    Roll,
    Text,
    Named(Names),
    Category,
    Level(&'static [&'static str]),
    YesNo,
    Flags,
    List(Names),
    Coordinates,
    LastPosition,
    Utc,
    Radius,
}
use Format::*;

type Row = (&'static str, Format, &'static [&'static str]);
const SECTIONS: &[(&str, &[Row])] = &[
    ("Altitude and speed", &[
        ("Barometric altitude", Altitude, &["alt_baro"]),
        ("Geometric altitude", Unit(" ft", 0), &["alt_geom"]),
        ("Barometric climb rate", Signed(" ft/min", 0), &["baro_rate"]),
        ("Geometric climb rate", Signed(" ft/min", 0), &["geom_rate"]),
        ("Ground speed", Unit(" kt", 0), &["gs"]),
        ("Indicated airspeed", Unit(" kt", 0), &["ias"]),
        ("True airspeed", Unit(" kt", 0), &["tas"]),
        ("Mach", Unit("", 3), &["mach"]),
    ]),
    ("Direction", &[
        ("Ground track", Degrees, &["track"]),
        ("Calculated track", Degrees, &["calc_track"]),
        ("True heading", Degrees, &["true_heading"]),
        ("Magnetic heading", Degrees, &["mag_heading"]),
        ("Turn rate", Signed("°/s", 2), &["track_rate"]),
        ("Bank angle", Roll, &["roll"]),
    ]),
    ("Autopilot settings", &[
        ("Selected altitude", Unit(" ft", 0), &["nav_altitude_mcp"]),
        ("FMS altitude", Unit(" ft", 0), &["nav_altitude_fms"]),
        ("Selected heading", Degrees, &["nav_heading"]),
        ("Altimeter setting", Unit(" hPa", 1), &["nav_qnh"]),
        ("Modes on", List(MODES), &["nav_modes"]),
    ]),
    ("Weather, calculated", &[
        ("Wind from", Degrees, &["wd"]),
        ("Wind speed", Unit(" kt", 0), &["ws"]),
        ("Outside air", Unit(" °C", 0), &["oat"]),
        ("Total air", Unit(" °C", 0), &["tat"]),
    ]),
    ("Identity and status", &[
        ("Aircraft", Text, &["desc"]),
        ("Category", Category, &["category"]),
        ("Emergency", Named(EMERGENCIES), &["emergency"]),
        ("Alert", YesNo, &["alert"]),
        ("Ident", YesNo, &["spi"]),
        ("Collision advisory", Text, &["acas_ra"]),
        ("Database flags", Flags, &["dbFlags"]),
        ("ADS-B version", Level(&[]), &["version"]),
    ]),
    ("Position", &[
        ("Coordinates", Coordinates, &["lat", "lon"]),
        ("Position age at update", Unit(" s", 1), &["seen_pos"]),
        ("Distance from map center", Unit(" nmi", 1), &["dst"]),
        ("Bearing from map center", Degrees, &["dir"]),
        ("Last known position", LastPosition, &["lastPosition"]),
        ("Estimated position", Coordinates, &["rr_lat", "rr_lon"]),
        ("GPS last reliable", Utc, &["gpsOkBefore"]),
        ("GPS last reliable at", Coordinates, &["gpsOkLat", "gpsOkLon"]),
    ]),
    ("Reception", &[
        ("Source", Named(SOURCES), &["type"]),
        ("Signal strength", Unit(" dBFS", 1), &["rssi"]),
        ("Messages received", Unit("", 0), &["messages"]),
        ("Last message at update", Unit(" s", 1), &["seen"]),
        ("From multilateration", List(&[]), &["mlat"]),
        ("From TIS-B", List(&[]), &["tisb"]),
    ]),
    ("Accuracy and integrity", &[
        ("Position accuracy (NACp)", Level(NAC_P), &["nac_p"]),
        ("Velocity accuracy (NACv)", Level(NAC_V), &["nac_v"]),
        ("Altitude accuracy (GVA)", Level(GVA), &["gva"]),
        ("Position integrity (NIC)", Level(&[]), &["nic"]),
        ("Containment radius", Radius, &["rc"]),
        ("Altitude cross-check", Level(CHECKED), &["nic_baro"]),
        ("Source integrity (SIL)", Level(RISK), &["sil"]),
        ("SIL basis", Named(SIL_TYPES), &["sil_type"]),
        ("Design assurance (SDA)", Level(RISK), &["sda"]),
    ]),
];
/// Shown in the strip above the sections.
const SHOWN_ABOVE: &[&str] = &["hex", "flight", "r", "t", "squawk"];

/// The sections that have data, and the labels of the fields that were not received.
pub fn describe(raw: &Record) -> (Vec<Section>, Vec<&'static str>) {
    let get = |key: &str| raw.get(key).filter(|value| !value.is_null());
    let mut missing = Vec::new();
    let mut sections: Vec<Section> = SECTIONS.iter().map(|(title, rows)| {
        let rows = rows.iter().filter_map(|(label, format, keys)| {
            let values: Vec<Option<&Value>> = keys.iter().map(|key| get(key)).collect();
            if values.iter().all(Option::is_none) {
                missing.push(*label);
                return None;
            }
            // Anything the formatter does not recognize is shown as sent rather than hidden.
            let value = apply(format, &values).unwrap_or_else(|| match values.as_slice() {
                [Some(value)] => plain(value),
                many => plain(&Value::Array(many.iter().map(|value| value.cloned().unwrap_or(Value::Null)).collect())),
            });
            Some((label.to_string(), value))
        }).collect();
        Section { title, rows }
    }).collect();

    // Fields added to the feed later still appear, under their original names.
    let known = |key: &str| SHOWN_ABOVE.contains(&key) || SECTIONS.iter().any(|(_, rows)| rows.iter().any(|(_, _, keys)| keys.contains(&key)));
    let mut extra: Vec<(String, String)> = raw.iter()
        .filter(|(key, value)| !value.is_null() && !known(key))
        .map(|(key, value)| (key.clone(), plain(value)))
        .collect();
    extra.sort();
    sections.push(Section { title: "Other fields", rows: extra });
    sections.retain(|section| !section.rows.is_empty());
    (sections, missing)
}

pub fn is_emergency(raw: &Record) -> bool {
    let field = |key: &str| raw.get(key).and_then(Value::as_str).unwrap_or("");
    matches!(field("squawk"), "7500" | "7600" | "7700") || !matches!(field("emergency"), "" | "none" | "reserved")
}

fn apply(format: &Format, values: &[Option<&Value>]) -> Option<String> {
    let value = values[0];
    let float = || value.and_then(Value::as_f64);
    let text = || value.and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    match format {
        Altitude => if text() == Some("ground") { Some("On ground".into()) } else { Some(format!("{} ft", number(float()?, 0))) },
        Unit(suffix, digits) => Some(format!("{}{suffix}", number(float()?, *digits))),
        Signed(suffix, digits) => {
            let (value, shown) = (float()?, number(float()?, *digits));
            let zero = !shown.contains(|c: char| ('1'..='9').contains(&c));
            Some(format!("{}{shown}{suffix}", if value > 0.0 && !zero { "+" } else { "" }))
        }
        Degrees => Some(format!("{}°", ((float()? + 0.5).floor() as i64).rem_euclid(360))),
        Roll => {
            let size = number(float()?.abs(), 1);
            Some(if size == "0.0" { "Level".into() } else { format!("{size}° {}", if float()? < 0.0 { "left" } else { "right" }) })
        }
        Text => text().map(str::to_string),
        Named(names) => text().map(|key| find(names, key).unwrap_or(key).to_string()),
        Category => text().map(|code| find(CATEGORIES, code).map_or(code.to_string(), |name| format!("{code}, {name}"))),
        Level(names) => {
            let shown = plain(&Value::from(float()?));
            let name = value.and_then(Value::as_u64).and_then(|index| names.get(index as usize));
            Some(name.map_or(shown.clone(), |name| format!("{shown}, {name}")))
        }
        YesNo => match value? {
            Value::Bool(yes) => Some(if *yes { "Yes" } else { "No" }.into()),
            other => match other.as_f64()? { 1.0 => Some("Yes".into()), 0.0 => Some("No".into()), _ => None },
        },
        Flags => {
            let bits = float()? as i64;
            Some(or_none(FLAGS.iter().filter(|(bit, _)| bits & bit != 0).map(|(_, name)| name.to_string()).collect()))
        }
        List(names) => Some(or_none(value?.as_array()?.iter().map(|item| match item.as_str() {
            Some(key) => find(names, key).unwrap_or(key).to_string(),
            None => plain(item),
        }).collect())),
        Coordinates => coordinates(value, values.get(1).copied().flatten()),
        LastPosition => {
            let place = coordinates(value?.get("lat"), value?.get("lon"))?;
            Some(match value?.get("seen_pos").and_then(Value::as_f64) {
                Some(age) => format!("{place}, {} s old", number(age, 0)),
                None => place,
            })
        }
        Utc => utc(float()?),
        Radius => Some(if float()? == 0.0 { "Unknown".into() } else { format!("{} m", number(float()?, 0)) }),
    }
}

fn find(names: Names, key: &str) -> Option<&'static str> {
    names.iter().find(|(name, _)| *name == key).map(|(_, label)| *label)
}

fn or_none(items: Vec<String>) -> String {
    if items.is_empty() { "None".into() } else { items.join(", ") }
}

fn coordinates(lat: Option<&Value>, lon: Option<&Value>) -> Option<String> {
    Some(format!("{}, {}", fixed(lat?.as_f64()?, 4), fixed(lon?.as_f64()?, 4)))
}

/// Like JavaScript's `toFixed`: exact ties round away from zero.
fn fixed(value: f64, digits: usize) -> String {
    let exact = format!("{:.60}", value.abs());
    let rest = &exact[exact.find('.').unwrap_or(0) + 1 + digits..];
    let tie = rest.starts_with('5') && rest[1..].bytes().all(|digit| digit == b'0');
    let size = format!("{:.digits$}", if tie { value.abs().next_up() } else { value.abs() });
    if value < 0.0 { format!("-{size}") } else { size }
}

/// Fixed decimals with thousands separators, and no "-0".
pub fn number(value: f64, digits: usize) -> String {
    let text = fixed(value.abs(), digits);
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 { grouped.push(','); }
        grouped.push(digit);
    }
    if !fraction.is_empty() { grouped = format!("{grouped}.{fraction}"); }
    if value < 0.0 && grouped.contains(|c: char| ('1'..='9').contains(&c)) { format!("-{grouped}") } else { grouped }
}

fn utc(seconds: f64) -> Option<String> {
    if !seconds.is_finite() || seconds.abs() > 8.64e12 { return None; }
    let minutes = (seconds / 60.0).floor() as i64;
    let (days, minute) = (minutes.div_euclid(1440), minutes.rem_euclid(1440));
    // Days since 1970 to a calendar date, with years starting in March.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Some(format!("{year:04}-{month:02}-{:02} {:02}:{:02} UTC", doy - (153 * mp + 2) / 5 + 1, minute / 60, minute % 60))
}

fn plain(value: &Value) -> String {
    let shown = match value { Value::String(text) => text.trim().to_string(), other => whole_numbers(other).to_string() };
    if shown.is_empty() { "Empty".into() } else { shown }
}

/// JavaScript prints 5.0 as 5.
fn whole_numbers(value: &Value) -> Value {
    match value {
        Value::Number(n) => match n.as_f64() { Some(f) if f.fract() == 0.0 && f.abs() < 9e15 => Value::from(f as i64), _ => value.clone() },
        Value::Array(items) => Value::Array(items.iter().map(whole_numbers).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(key, item)| (key.clone(), whole_numbers(item))).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_website() {
        let cases: Vec<Value> = serde_json::from_str(include_str!("../../tests/fixtures/fields.json")).unwrap();
        assert!(cases.len() >= 4);
        for case in cases {
            let raw = case["raw"].as_object().unwrap();
            let (sections, missing) = describe(raw);
            let expected: Vec<(String, Vec<(String, String)>)> = case["expected"]["sections"].as_array().unwrap().iter().map(|section| {
                let text = |value: &Value| value.as_str().unwrap().to_string();
                (text(&section["title"]), section["rows"].as_array().unwrap().iter().map(|row| (text(&row["label"]), text(&row["value"]))).collect())
            }).collect();
            let actual: Vec<_> = sections.into_iter().map(|section| (section.title.to_string(), section.rows)).collect();
            assert_eq!(actual, expected);
            assert_eq!(Value::from(missing), case["expected"]["missing"]);
            assert_eq!(is_emergency(raw), case["emergency"].as_bool().unwrap());
        }
    }

    #[test]
    fn rounds_ties_like_javascript() {
        assert_eq!(number(0.5, 0), "1");
        assert_eq!(number(2.5, 0), "3");
        assert_eq!(number(-0.4, 0), "0");
        assert_eq!(number(0.25, 1), "0.3");
        assert_eq!(number(1.005, 2), "1.00");
        assert_eq!(number(-1_234_567.0, 0), "-1,234,567");
    }
}
