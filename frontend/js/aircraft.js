const SVG_PLANE = '<svg viewBox="0 0 32 32" aria-hidden="true"><path d="M16 3.5 18.8 13l9.2 3.5-9.2 1.8L16 28.5l-2.8-10.2L4 16.5l9.2-3.5L16 3.5Z"/></svg>';
const MOVE_DURATION = 850;

export class AircraftLayer {
  constructor(map, { onSelect }) {
    this.map = map;
    this.onSelect = onSelect;
    this.markers = new Map();
    this.selectedHex = null;
    this.frames = new Map();
    this.filter = "all";
    this.clusters = new Map();
    this.map.on("moveend", () => this.renderClusters());
  }

  update(records) {
    const current = new Set();
    for (const aircraft of records) {
      current.add(aircraft.hex);
      const existing = this.markers.get(aircraft.hex);
      if (existing) {
        existing.aircraft = aircraft;
        this.moveMarker(existing, aircraft);
      } else this.addMarker(aircraft);
    }
    for (const [hex, marker] of this.markers) {
      if (!current.has(hex)) {
        marker.marker.remove();
        this.markers.delete(hex);
        cancelAnimationFrame(this.frames.get(hex));
        this.frames.delete(hex);
      }
    }
    this.applyFilter();
    this.renderClusters();
    this.setSelected(this.selectedHex);
  }

  setFilter(filter) { this.filter = filter; this.applyFilter(); this.renderClusters(); }

  applyFilter() {
    for (const entry of this.markers.values()) {
      const onGround = entry.aircraft.altitude === "ground";
      const visible = this.filter === "all" || (this.filter === "ground" && onGround) || (this.filter === "airborne" && !onGround);
      entry.filterVisible = visible;
      entry.element.hidden = !visible;
      entry.element.classList.toggle("is-stale", entry.aircraft.seen != null && entry.aircraft.seen > 300);
    }
  }

  renderClusters() {
    const active = [...this.markers.values()].filter((entry) => entry.filterVisible && entry.aircraft.hex !== this.selectedHex);
    if (active.length <= 80) {
      for (const [hex, entry] of this.markers) entry.element.hidden = !entry.filterVisible && hex !== this.selectedHex;
      for (const cluster of this.clusters.values()) cluster.marker.remove();
      this.clusters.clear();
      return;
    }
    const groups = new Map();
    for (const entry of active) {
      const point = this.map.project(entry.position);
      const key = `${Math.floor(point.x / 44)}:${Math.floor(point.y / 44)}`;
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key).push(entry);
    }
    const used = new Set();
    for (const [key, entries] of groups) {
      if (entries.length < 2) continue;
      used.add(key);
      for (const entry of entries) entry.element.hidden = true;
      const lng = entries.reduce((sum, entry) => sum + entry.position[0], 0) / entries.length;
      const lat = entries.reduce((sum, entry) => sum + entry.position[1], 0) / entries.length;
      let cluster = this.clusters.get(key);
      if (!cluster) {
        const element = document.createElement("button");
        element.type = "button"; element.className = "cluster-badge";
        const marker = new maplibregl.Marker({ element, anchor: "center" }).setLngLat([lng, lat]).addTo(this.map);
        cluster = { element, marker };
        this.clusters.set(key, cluster);
        element.addEventListener("click", (event) => {
          event.stopPropagation();
          this.map.easeTo({ center: cluster.marker.getLngLat(), zoom: Math.min(15, this.map.getZoom() + 2), duration: 450 });
        });
      }
      cluster.element.textContent = String(entries.length);
      cluster.element.setAttribute("aria-label", `${entries.length} aircraft; zoom in to separate`);
      cluster.marker.setLngLat([lng, lat]);
    }
    for (const [key, cluster] of this.clusters) {
      if (!used.has(key)) { cluster.marker.remove(); this.clusters.delete(key); }
    }
    for (const entry of this.markers.values()) {
      if (entry.aircraft.hex !== this.selectedHex && entry.filterVisible) {
        const point = this.map.project(entry.position);
        const key = `${Math.floor(point.x / 44)}:${Math.floor(point.y / 44)}`;
        entry.element.hidden = groups.get(key)?.length > 1;
      }
    }
    if (this.selectedHex && this.markers.has(this.selectedHex)) this.markers.get(this.selectedHex).element.hidden = false;
  }

  addMarker(aircraft) {
    const element = document.createElement("button");
    element.type = "button";
    element.className = "plane-marker";
    element.innerHTML = SVG_PLANE;
    this.describe(element, aircraft);
    element.addEventListener("click", (event) => {
      event.stopPropagation();
      this.onSelect(aircraft.hex);
    });
    const marker = new maplibregl.Marker({ element, anchor: "center", rotationAlignment: "viewport" }).setLngLat([aircraft.lon, aircraft.lat]).addTo(this.map);
    this.markers.set(aircraft.hex, { marker, element, aircraft, position: [aircraft.lon, aircraft.lat] });
  }

  describe(element, aircraft) {
    element.setAttribute("aria-label", `${aircraft.callsign || aircraft.hex}, aircraft`);
    element.title = aircraft.callsign || aircraft.hex;
    element.style.setProperty("--heading", `${Number.isFinite(aircraft.heading) ? aircraft.heading : 0}deg`);
  }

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

  setSelected(hex) {
    this.selectedHex = hex;
    for (const [id, entry] of this.markers) entry.element.classList.toggle("is-selected", id === hex);
    this.renderClusters();
  }

  get(hex) { return this.markers.get(hex)?.aircraft || null; }
  values() { return [...this.markers.values()].map((entry) => entry.aircraft); }

  focus(hex, zoom = 9) {
    const item = this.get(hex);
    if (item) this.map.flyTo({ center: [item.lon, item.lat], zoom: Math.max(this.map.getZoom(), zoom), duration: 850, essential: false });
  }

  clear() {
    for (const entry of this.markers.values()) entry.marker.remove();
    for (const frame of this.frames.values()) cancelAnimationFrame(frame);
    this.frames.clear(); this.markers.clear(); this.selectedHex = null;
    for (const cluster of this.clusters.values()) cluster.marker.remove();
    this.clusters.clear();
  }
}
