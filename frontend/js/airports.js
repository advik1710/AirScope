// Airports appear in steps, so a wide view is not covered in pins. The apps use the same zoom levels.
export const AIRPORT_ZOOM = { large: 6, medium: 8, small: 10 };
const NAME_ZOOM = 11;
const FILES = [
  { source: "airports", url: "assets/airports/airports.json", zoom: AIRPORT_ZOOM.large },
  { source: "airfields", url: "assets/airports/airfields.json", zoom: AIRPORT_ZOOM.small },
];
const LAYERS = [["small", "airfields", 2], ["medium", "airports", 1], ["large", "airports", 0]];
const EMPTY = { type: "FeatureCollection", features: [] };

// Rows are [ICAO or local code, IATA code, name, latitude, longitude, size], as scripts/export-airports.mjs writes them.
export function airportFeatures(rows) {
  return { type: "FeatureCollection", features: rows.map(([code, iata, name, lat, lon, size]) => ({
    type: "Feature", properties: { code: iata || code, name, size }, geometry: { type: "Point", coordinates: [lon, lat] },
  })) };
}

export function addAirports(map) {
  const requested = new Set();
  const load = async () => {
    for (const { source, url, zoom } of FILES) {
      if (map.getZoom() < zoom || requested.has(source) || !map.getSource(source)) continue;
      requested.add(source);
      try {
        const response = await fetch(url);
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        map.getSource(source).setData(airportFeatures(await response.json()));
      } catch (error) {
        requested.delete(source); // The next move of the map tries again.
        console.warn("Airports could not load:", error.message);
      }
    }
  };
  map.on("style.load", () => {
    map.addImage("airport-pin", pin(), { pixelRatio: 2 });
    for (const { source } of FILES) map.addSource(source, { type: "geojson", data: EMPTY });
    for (const [name, source, size] of LAYERS) map.addLayer({
      id: `airports-${name}`, type: "symbol", source, minzoom: AIRPORT_ZOOM[name], filter: ["==", ["get", "size"], size],
      layout: {
        "icon-image": "airport-pin", "icon-anchor": "bottom", "icon-allow-overlap": true, "icon-ignore-placement": true,
        "icon-size": size === 2 ? 0.75 : 1,
        "text-field": ["step", ["zoom"], ["get", "code"], NAME_ZOOM, ["concat", ["get", "code"], "\n", ["get", "name"]]],
        "text-font": ["Noto Sans Regular"], "text-size": 11, "text-anchor": "top", "text-offset": [0, 0.2], "text-max-width": 12, "text-optional": true,
      },
      paint: { "text-color": "#d6d6da", "text-halo-color": "#0f0f10", "text-halo-width": 1.2 },
    });
    load();
  });
  map.on("moveend", load);
}

// A 14 by 18 pin whose tip marks the airport, drawn at twice that size for sharp screens.
function pin() {
  const canvas = document.createElement("canvas");
  canvas.width = 32; canvas.height = 40;
  const context = canvas.getContext("2d");
  context.scale(2, 2);
  context.beginPath();
  context.arc(8, 8, 6, Math.PI * 0.85, Math.PI * 0.15);
  context.lineTo(8, 19);
  context.closePath();
  context.lineJoin = "round"; context.lineWidth = 2; context.strokeStyle = "#0f0f10"; context.stroke();
  context.fillStyle = "#d6d6da"; context.fill();
  context.beginPath(); context.arc(8, 8, 2.25, 0, Math.PI * 2); context.fillStyle = "#0f0f10"; context.fill();
  return context.getImageData(0, 0, 32, 40);
}
