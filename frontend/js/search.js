import { searchAircraft } from "./api.js";

const CACHE_MS = 30_000;

export class AircraftSearch {
  constructor({ input, results, clearButton, onChoose, toast }) {
    this.input = input; this.results = results; this.clearButton = clearButton; this.onChoose = onChoose; this.toast = toast; this.timer = null; this.controller = null; this.cache = new Map();
    input.addEventListener("input", () => this.schedule());
    input.addEventListener("keydown", (event) => { if (event.key === "Escape") this.clear(); if (event.key === "Enter") { event.preventDefault(); this.run(); } });
    clearButton.addEventListener("click", () => this.clear());
    document.addEventListener("click", (event) => { if (!event.composedPath().includes(input.closest(".search-card"))) this.results.hidden = true; });
  }

  schedule() {
    clearTimeout(this.timer);
    this.clearButton.hidden = !this.input.value;
    const value = this.input.value.trim();
    if (!value) { this.results.hidden = true; return; }
    this.timer = setTimeout(() => this.run(), 500);
  }

  async run() {
    const query = this.input.value.trim();
    if (query.length < 3) return;
    clearTimeout(this.timer);
    this.controller?.abort(); this.controller = new AbortController();
    this.results.hidden = false;
    this.results.innerHTML = '<div class="search-empty">Searching community aircraft data…</div>';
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
      this.results.innerHTML = `<div class="search-empty">${escapeHtml(error.message)}<br><button class="text-button retry-search" type="button">Try again</button></div>`;
      this.results.querySelector(".retry-search")?.addEventListener("click", () => this.run());
    }
  }

  render(items) {
    if (!items.length) {
      this.results.innerHTML = '<div class="search-empty">No aircraft found. Callsign matches need an exact provider match. Try a six-character ICAO24 code or prefix a registration with <strong>reg:</strong>.</div>';
      return;
    }
    this.results.innerHTML = items.slice(0, 8).map((item, index) => `<button class="search-result" type="button" data-index="${index}"><span class="result-icon">${planeSvg()}</span><span class="result-copy"><strong>${escapeHtml(item.callsign || "Unknown callsign")}</strong><small>${escapeHtml(item.hex)}${item.type ? ` · ${escapeHtml(item.type)}` : ""}</small></span><span class="result-meta">${item.altitude === "ground" ? "GROUND" : item.altitude != null ? `${Math.round(item.altitude).toLocaleString()} ft` : "—"}</span></button>`).join("");
    this.results.querySelectorAll(".search-result").forEach((button) => button.addEventListener("click", () => {
      const item = items[Number(button.dataset.index)]; this.results.hidden = true; this.onChoose(item);
    }));
    if (items.length > 8) this.results.insertAdjacentHTML("beforeend", `<div class="search-empty">Showing 8 of ${items.length} matches.</div>`);
  }

  clear() { clearTimeout(this.timer); this.controller?.abort(); this.input.value = ""; this.clearButton.hidden = true; this.results.hidden = true; this.input.focus(); }
}

function planeSvg() { return '<svg viewBox="0 0 32 32" aria-hidden="true"><path d="M16 3.5 18.8 13l9.2 3.5-9.2 1.8L16 28.5l-2.8-10.2L4 16.5l9.2-3.5L16 3.5Z"/></svg>'; }
function escapeHtml(value) { return String(value).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]); }
