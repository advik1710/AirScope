import { searchAircraft } from "./api.js";
import { PLANE_SVG } from "./icons.js";
import { findAirports, findLive, findScheduled, routeQuery } from "./route-search.js";

const CACHE_MS = 30_000;

export class AircraftSearch {
  constructor({ input, results, clearButton, onChoose, toast }) {
    this.input = input; this.results = results; this.clearButton = clearButton; this.onChoose = onChoose; this.toast = toast; this.timer = null; this.controller = null; this.cache = new Map();
    input.addEventListener("input", () => this.schedule());
    input.addEventListener("keydown", (event) => {
      if (event.key === "Escape") this.clear();
      else if (event.key === "Enter") { event.preventDefault(); this.choice() ? this.choice().click() : this.run(); }
      else if (event.key === "ArrowDown" || event.key === "ArrowUp") { event.preventDefault(); this.highlight(event.key === "ArrowDown" ? 1 : -1); }
    });
    clearButton.addEventListener("click", () => this.clear());
    document.addEventListener("click", (event) => { if (!event.composedPath().includes(input.closest(".search-card"))) this.open(false); });
  }

  open(open) { this.results.hidden = !open; this.input.setAttribute("aria-expanded", String(open)); }

  choice() { return this.results.hidden ? null : this.results.querySelector(".search-result.is-highlighted"); }

  highlight(step) {
    const buttons = [...this.results.querySelectorAll(".search-result")];
    if (!buttons.length) return;
    this.open(true);
    const current = buttons.findIndex((button) => button.classList.contains("is-highlighted"));
    const next = current < 0 ? (step > 0 ? 0 : buttons.length - 1) : Math.max(0, Math.min(buttons.length - 1, current + step));
    buttons.forEach((button, index) => { button.classList.toggle("is-highlighted", index === next); button.setAttribute("aria-selected", String(index === next)); });
    buttons[next].scrollIntoView({ block: "nearest" });
    this.input.setAttribute("aria-activedescendant", buttons[next].id);
  }

  schedule() {
    clearTimeout(this.timer);
    // The old results no longer belong to what is typed, so Enter must not pick one of them.
    const old = this.choice();
    if (old) { old.classList.remove("is-highlighted"); old.setAttribute("aria-selected", "false"); }
    this.input.removeAttribute("aria-activedescendant");
    this.clearButton.hidden = !this.input.value;
    const value = this.input.value.trim();
    if (!value) { this.open(false); return; }
    this.timer = setTimeout(() => this.run(), 500);
  }

  async run() {
    const query = this.input.value.trim();
    if (query.length < 3) return;
    clearTimeout(this.timer);
    this.controller?.abort(); this.controller = new AbortController();
    this.open(true);
    this.results.innerHTML = '<div class="search-empty">Searching</div>';
    const codes = routeQuery(query);
    if (codes) { this.runRoute(codes, this.controller.signal); return; }
    try {
      const key = query.toUpperCase();
      const cached = this.cache.get(key);
      let items = cached && Date.now() - cached.at < CACHE_MS ? cached.items : null;
      if (!items) {
        const response = await searchAircraft(query, this.controller.signal);
        items = response.aircraft;
        this.cache.set(key, { items, at: Date.now() });
        if (this.cache.size > 30) this.cache.delete(this.cache.keys().next().value);
      }
      if (this.input.value.trim() !== query) return;
      this.render(items);
    } catch (error) {
      if (error.name === "AbortError") return;
      this.fail(this.results, error);
    }
  }

  fail(target, error) {
    target.innerHTML = `<div class="search-empty">${escapeHtml(error.message)}<button class="text-button retry-search" type="button">Try again</button></div>`;
    target.querySelector(".retry-search").addEventListener("click", () => this.run());
  }

  // Shows aircraft flying the route now and upcoming departures. Each part appears as soon as it is ready.
  async runRoute(codes, signal) {
    let airports;
    try { airports = await findAirports(codes); }
    catch (error) { if (!signal.aborted) this.fail(this.results, error); return; }
    if (signal.aborted) return;
    const missing = codes.filter((code, index) => !airports[index]);
    if (missing.length || airports[0].icao === airports[1].icao) {
      this.results.innerHTML = `<div class="search-empty">${missing.length ? `No airport found for ${escapeHtml(missing.join(" or "))}` : "Enter two different airports"}</div>`;
      return;
    }
    const [from, to] = airports;
    this.results.innerHTML = `<div class="route-title"><strong>${escapeHtml(from.code)} to ${escapeHtml(to.code)}</strong><small>${escapeHtml(from.name)} to ${escapeHtml(to.name)}</small></div>
      <h2 class="route-heading">Live now</h2><div class="route-live"><div class="search-empty">Searching</div></div>
      <h2 class="route-heading">Scheduled</h2><div class="route-scheduled"><div class="search-empty">Searching</div></div>`;
    const part = async (selector, search, show) => {
      const target = this.results.querySelector(selector);
      try {
        const found = await search(from, to, signal);
        if (!signal.aborted) show(target, found);
      } catch (error) { if (!signal.aborted) this.fail(target, error); }
    };
    await Promise.all([
      part(".route-live", findLive, (target, items) => this.renderAircraft(target, items, "No live aircraft found. Not every flight has a listed route or is in range of a receiver.", items.length)),
      part(".route-scheduled", findScheduled, renderScheduled),
    ]);
  }

  render(items) {
    this.renderAircraft(this.results, items, 'No aircraft found. Callsigns must match exactly. You can also try a six-character ICAO24 code, or put <strong>reg:</strong> before a registration. For a route, enter two airport codes, such as <strong>LHR-JFK</strong>.', 8);
  }

  renderAircraft(target, items, emptyHtml, most) {
    if (!items.length) {
      target.innerHTML = `<div class="search-empty">${emptyHtml}</div>`;
      return;
    }
    target.innerHTML = `<div id="search-options" role="listbox" aria-label="Aircraft found">${items.slice(0, most).map((item, index) => `<button id="search-result-${index}" class="search-result" role="option" aria-selected="false" type="button" data-index="${index}"><span class="result-icon">${PLANE_SVG}</span><span class="result-copy"><strong>${escapeHtml(item.callsign || "No callsign")}</strong><small>${escapeHtml(item.hex.toUpperCase())}${item.type ? ` · ${escapeHtml(item.type)}` : ""}</small></span><span class="result-meta">${item.altitude === "ground" ? "On ground" : item.altitude != null ? `${Math.round(item.altitude).toLocaleString("en-US")} ft` : "Unknown"}</span></button>`).join("")}</div>`;
    target.querySelectorAll(".search-result").forEach((button) => button.addEventListener("click", () => {
      const item = items[Number(button.dataset.index)]; this.open(false); this.onChoose(item);
    }));
    if (items.length > most) target.insertAdjacentHTML("beforeend", `<div class="search-empty">Showing ${most} of ${items.length} matches</div>`);
  }

  clear() { clearTimeout(this.timer); this.controller?.abort(); this.input.value = ""; this.clearButton.hidden = true; this.open(false); this.input.focus(); }
}

function renderScheduled(target, flights) {
  if (!flights) { target.innerHTML = '<div class="search-empty">Timetables are not set up on this Worker</div>'; return; }
  const rows = flights.map((flight) => `<li class="route-flight"><span class="result-copy"><strong>${escapeHtml(flight.number)}</strong><small>${escapeHtml(flight.airline)}</small></span><span class="result-meta">${escapeHtml([flight.departs, flight.arrives].filter(Boolean).join(" – "))}</span></li>`).join("");
  target.innerHTML = `${rows ? `<ul class="route-flights">${rows}</ul>` : '<div class="search-empty">No departures found in the next day</div>'}
    <div class="search-empty">${rows ? "Times are local to each airport. " : ""}Timetable from <a href="https://aerodatabox.com/" target="_blank" rel="noopener">AeroDataBox</a></div>`;
}

function escapeHtml(value) { return String(value).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]); }
