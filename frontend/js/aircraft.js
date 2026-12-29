import { positionAge } from "./api.js";
import { PLANE_SVG } from "./icons.js";

const MOVE_DURATION = 850;
const ARROWS = { ArrowUp: [0, -1], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] };

export function altitudeBand(altitude) {
  if (altitude === "ground") return "ground";
  if (!Number.isFinite(altitude)) return "unknown";
  if (altitude < 10_000) return "low";
  if (altitude < 20_000) return "mid";
  if (altitude < 30_000) return "high";
  return "cruise";
}

export function displayName(aircraft) { return aircraft.callsign || aircraft.registration || aircraft.hex.toUpperCase(); }

// Whether a missing aircraft may simply have flown out of the requested area. Distances are in nautical miles.
export function leftArea(aircraft, center, radius) {
  const MARGIN = 30, EARTH_RADIUS = 3440.065, rad = Math.PI / 180;
  const half = Math.sin((aircraft.lat - center.lat) * rad / 2) ** 2
    + Math.cos(center.lat * rad) * Math.cos(aircraft.lat * rad) * Math.sin((aircraft.lon - center.lng) * rad / 2) ** 2;
  return 2 * EARTH_RADIUS * Math.asin(Math.min(1, Math.sqrt(half))) > radius - MARGIN;
}

export class AircraftLayer {
  constructor(map, { onSelect }) {
    this.map = map;
    this.onSelect = onSelect;
    this.markers = new Map();
    this.selectedHex = null;
    this.frames = new Map();
    this.filter = "all";
    this.tabStop = null;
    const container = map.getContainer();
    const resize = () => {
      const zoom = map.getZoom();
      container.style.setProperty("--plane-size", zoom < 4 ? "12px" : zoom < 6 ? "16px" : zoom < 8 ? "20px" : "24px");
    };
    resize();
    map.on("zoom", resize);
    map.on("moveend", () => this.updateTabStop());
  }

  update(records) {
    const current = new Set();
    for (const aircraft of records) {
      current.add(aircraft.hex);
      const existing = this.markers.get(aircraft.hex);
      if (existing) {
        existing.aircraft = aircraft;
        this.moveMarker(existing, aircraft);
        if (this.label?.hex === aircraft.hex) this.showLabel(aircraft.hex);
      } else this.addMarker(aircraft);
    }
    for (const [hex, marker] of this.markers) {
      if (!current.has(hex)) {
        if (this.label?.hex === hex) this.hideLabel();
        marker.marker.remove();
        this.markers.delete(hex);
        cancelAnimationFrame(this.frames.get(hex));
        this.frames.delete(hex);
      }
    }
    this.applyFilter();
  }

  setFilter(filter) { this.filter = filter; this.applyFilter(); }

  applyFilter() {
    for (const [hex, entry] of this.markers) {
      const onGround = entry.aircraft.altitude === "ground";
      const visible = this.filter === "all" || (this.filter === "ground" && onGround) || (this.filter === "airborne" && !onGround);
      // The selected aircraft stays on the map whatever the filter.
      entry.element.hidden = !visible && hex !== this.selectedHex;
      entry.element.classList.toggle("is-selected", hex === this.selectedHex);
    }
    this.updateAges();
    this.updateTabStop();
  }

  updateAges() {
    for (const { element, aircraft } of this.markers.values()) element.classList.toggle("is-stale", positionAge(aircraft) > 300);
  }

  // Aircraft the filter lets through, from west to east.
  inOrder() {
    return [...this.markers.values()].filter((entry) => !entry.element.hidden).map((entry) => entry.aircraft)
      .sort((a, b) => a.lon - b.lon || (a.hex < b.hex ? -1 : 1));
  }

  addMarker(aircraft) {
    const element = document.createElement("button");
    element.type = "button";
    element.className = "plane-marker";
    element.tabIndex = -1;
    element.innerHTML = PLANE_SVG;
    this.describe(element, aircraft);
    element.addEventListener("click", (event) => {
      event.stopPropagation();
      this.onSelect(aircraft.hex);
    });
    element.addEventListener("focus", () => { this.setTabStop(aircraft.hex); if (element.matches(":focus-visible")) this.showLabel(aircraft.hex); });
    element.addEventListener("blur", () => this.hideLabel());
    element.addEventListener("pointerenter", (event) => { if (event.pointerType === "mouse") this.showLabel(aircraft.hex); });
    element.addEventListener("pointerleave", () => this.hideLabel());
    element.addEventListener("keydown", (event) => {
      const direction = ARROWS[event.key];
      if (!direction || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      // Move between aircraft instead of panning the map.
      event.preventDefault(); event.stopPropagation();
      this.focusNeighbour(aircraft.hex, direction);
    });
    const marker = new maplibregl.Marker({ element, anchor: "center", rotationAlignment: "viewport" }).setLngLat([aircraft.lon, aircraft.lat]).addTo(this.map);
    // MapLibre gives every marker a tab stop when it is added; only one of them should have it.
    element.tabIndex = -1;
    this.markers.set(aircraft.hex, { marker, element, aircraft, position: [aircraft.lon, aircraft.lat] });
  }

  describe(element, aircraft) {
    const altitude = aircraft.altitude === "ground" ? "on ground"
      : Number.isFinite(aircraft.altitude) ? `${Math.round(aircraft.altitude).toLocaleString("en-US")} ft` : "altitude unknown";
    element.setAttribute("aria-label", `${displayName(aircraft)}, ${altitude}`);
    element.dataset.band = altitudeBand(aircraft.altitude);
    element.style.setProperty("--heading", `${Number.isFinite(aircraft.heading) ? aircraft.heading : 0}deg`);
  }

  // The label sits inside the marker, so it follows the aircraft while the map moves.
  showLabel(hex) {
    const entry = this.markers.get(hex);
    if (!entry) return;
    const { element, aircraft } = entry;
    this.hideLabel();
    const label = document.createElement("span"), name = document.createElement("strong"), detail = document.createElement("span");
    label.className = "plane-label";
    name.textContent = displayName(aircraft);
    const altitude = aircraft.altitude === "ground" ? "On ground"
      : Number.isFinite(aircraft.altitude) ? `${Math.round(aircraft.altitude).toLocaleString("en-US")} ft` : "Unknown";
    detail.textContent = aircraft.type ? `${aircraft.type} · ${altitude}` : altitude;
    label.append(name, detail); element.append(label);
    this.label = { hex, element: label };
    const map = this.map.getContainer().getBoundingClientRect();
    label.classList.toggle("is-left", label.getBoundingClientRect().right > map.right - 8);
  }

  hideLabel() { this.label?.element.remove(); this.label = null; }

  moveMarker(entry, aircraft) {
    const from = entry.position;
    const to = [aircraft.lon, aircraft.lat];
    const deltaLon = ((to[0] - from[0] + 540) % 360) - 180;
    const start = performance.now();
    cancelAnimationFrame(this.frames.get(aircraft.hex));
    this.describe(entry.element, aircraft);
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      entry.position = to;
      entry.marker.setLngLat(to);
      this.frames.delete(aircraft.hex);
      return;
    }
    const animate = (time) => {
      const progress = Math.max(0, Math.min(1, (time - start) / MOVE_DURATION));
      const eased = 1 - Math.pow(1 - progress, 3);
      const lng = from[0] + deltaLon * eased;
      const lat = from[1] + (to[1] - from[1]) * eased;
      // Keep the current position so an interrupted move continues from where it is drawn.
      entry.position = [lng, lat];
      entry.marker.setLngLat(entry.position);
      if (progress < 1) this.frames.set(aircraft.hex, requestAnimationFrame(animate));
      else { entry.position = to; this.frames.delete(aircraft.hex); }
    };
    this.frames.set(aircraft.hex, requestAnimationFrame(animate));
  }

  setSelected(hex) { this.selectedHex = hex; this.applyFilter(); }

  // Screen positions of the aircraft that can be focused right now.
  onScreen() {
    const { clientWidth, clientHeight } = this.map.getContainer();
    const visible = [];
    for (const [hex, entry] of this.markers) {
      if (entry.element.hidden) continue;
      const { x, y } = this.map.project(entry.marker.getLngLat());
      if (x >= 0 && y >= 0 && x <= clientWidth && y <= clientHeight) visible.push({ hex, x, y });
    }
    return visible;
  }

  // Hundreds of aircraft share one tab stop; the arrow keys move between them.
  updateTabStop() {
    const visible = this.onScreen();
    if (visible.some((item) => item.hex === this.tabStop)) return this.setTabStop(this.tabStop);
    const { clientWidth, clientHeight } = this.map.getContainer();
    const distance = (item) => Math.hypot(item.x - clientWidth / 2, item.y - clientHeight / 2);
    this.setTabStop(visible.reduce((best, item) => !best || distance(item) < distance(best) ? item : best, null)?.hex ?? null);
  }

  setTabStop(hex) {
    const previous = this.markers.get(this.tabStop);
    if (previous) previous.element.tabIndex = -1;
    this.tabStop = hex;
    const next = this.markers.get(hex);
    if (next) next.element.tabIndex = 0;
  }

  focusNeighbour(hex, [dx, dy]) {
    const origin = this.map.project(this.markers.get(hex).marker.getLngLat());
    let best = null; let bestScore = Infinity;
    for (const item of this.onScreen()) {
      const x = item.x - origin.x; const y = item.y - origin.y;
      const ahead = x * dx + y * dy; const aside = Math.abs(x * dy) + Math.abs(y * dx);
      if (item.hex === hex || ahead <= 0 || aside > ahead * 2) continue;
      const score = ahead + aside * 2;
      if (score < bestScore) { best = item; bestScore = score; }
    }
    if (best) this.focusMarker(best.hex);
  }

  focusMarker(hex) { this.markers.get(hex)?.element.focus({ preventScroll: true }); }
  get(hex) { return this.markers.get(hex)?.aircraft || null; }

  focus(hex, zoom = 9, offset = [0, 0]) {
    const item = this.get(hex);
    if (!item) return;
    // With reduced motion, flyTo becomes a jump that ignores the offset; easeTo jumps but keeps it.
    const move = window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "easeTo" : "flyTo";
    this.map[move]({ center: [item.lon, item.lat], zoom: Math.max(this.map.getZoom(), zoom), offset, duration: 850, essential: false });
  }
}
