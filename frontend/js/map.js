// Open over western Europe, where receiver coverage is dense.
export const HOME = { center: [6, 50.5], zoom: 4.6 };

export function createMap(container, onMoveEnd, onTiles) {
  const map = new maplibregl.Map({
    container,
    style: "https://tiles.openfreemap.org/styles/dark",
    ...HOME,
    minZoom: 1,
    maxZoom: 15,
    attributionControl: false,
    renderWorldCopies: true,
    pitchWithRotate: false,
    dragRotate: false
  });
  map.addControl(new maplibregl.AttributionControl({ compact: false }), "bottom-right");
  // Marker headings assume north is up, and there is no control to reset a rotated map.
  map.touchZoomRotate.disableRotation();
  map.keyboard.disableRotation();
  map.on("style.load", () => repaint(map));
  map.on("moveend", () => onMoveEnd(map));
  map.on("error", (event) => {
    if (event?.error) console.warn("Map resource error:", event.error.message || event.error);
    onTiles(false);
  });
  map.on("data", (event) => { if (event.dataType === "source" && event.tile?.state === "loaded") onTiles(true); });
  return map;
}

// The stock dark style draws land and sea almost the same black. Separate them so coastlines read.
function repaint(map) {
  const land = "#1d1e21"; const wood = "#212326"; const water = "#0d0e10"; const border = "#4a4b51";
  const paint = [
    ["background", "background-color", land], ["water", "fill-color", water],
    ["landuse_park", "fill-color", wood], ["landcover_wood", "fill-color", wood], ["landuse_residential", "fill-color", "#232427"],
    ["boundary_state", "line-color", "#35363b"], ["boundary_country_z0-4", "line-color", border], ["boundary_country_z5-", "line-color", border]
  ];
  for (const [layer, property, value] of paint) if (map.getLayer(layer)) map.setPaintProperty(layer, property, value);
  for (const { id, type } of map.getStyle().layers) {
    if (type !== "symbol" || !/^(place|water_name)/.test(id)) continue;
    map.setPaintProperty(id, "text-color", id.startsWith("place") ? "#96969c" : "#6d747d");
    map.setPaintProperty(id, "text-halo-color", id.startsWith("place") ? land : water);
  }
}

export function pointRadiusForZoom(zoom) {
  // The provider caps point lookups at 250 nautical miles.
  if (zoom < 3) return 250;
  if (zoom < 5) return 220;
  if (zoom < 7) return 160;
  if (zoom < 9) return 90;
  return 45;
}
