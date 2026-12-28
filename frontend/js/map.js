export function createMap(container, onMoveEnd) {
  const map = new maplibregl.Map({
    container,
    style: "https://tiles.openfreemap.org/styles/dark",
    // Open over western Europe, where receiver coverage is dense.
    center: [6, 50.5],
    zoom: 4.6,
    minZoom: 1,
    maxZoom: 15,
    attributionControl: false,
    cooperativeGestures: true,
    renderWorldCopies: true,
    pitchWithRotate: false,
    dragRotate: false
  });
  map.addControl(new maplibregl.AttributionControl({ compact: false }), "bottom-right");
  // Marker headings assume north is up, and there is no control to reset a rotated map.
  map.touchZoomRotate.disableRotation();
  map.keyboard.disableRotation();
  map.on("moveend", () => onMoveEnd(map));
  map.on("error", (event) => {
    if (event?.error) console.warn("Map resource error:", event.error.message || event.error);
  });
  return map;
}

export function pointRadiusForZoom(zoom) {
  // The provider caps point lookups at 250 nautical miles.
  if (zoom < 3) return 250;
  if (zoom < 5) return 220;
  if (zoom < 7) return 160;
  if (zoom < 9) return 90;
  return 45;
}
