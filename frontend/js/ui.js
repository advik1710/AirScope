import { positionAge } from "./api.js";
import { describeAircraft, isEmergency } from "./fields.js";

const $ = (selector) => document.querySelector(selector);

export const ui = {
  connection(label, state = "live") {
    $("#connection-label").textContent = label;
    const dot = $(".status-dot");
    dot.classList.toggle("is-offline", state === "offline");
    dot.classList.toggle("is-warning", state === "warning");
  },
  status(message, visible = true) {
    $("#map-status-text").textContent = message;
    $("#map-status").classList.toggle("is-hidden", !visible);
  },
  count(value) { $("#aircraft-count").textContent = Number(value).toLocaleString("en-US"); },
  freshness(message, stale = false) {
    $("#freshness-text").textContent = message;
    $(".freshness-mark").classList.toggle("is-stale", stale);
  },
  toast(message) {
    const toast = $("#toast"); toast.textContent = message; toast.hidden = false;
    clearTimeout(this.toastTimer); this.toastTimer = setTimeout(() => { toast.hidden = true; }, 2600);
  },
  details(aircraft) {
    $("#aircraft-panel").hidden = !aircraft;
    if (!aircraft) return;
    const set = (id, value) => { $(id).textContent = value || "Unavailable"; };
    set("#panel-callsign", aircraft.callsign || "No callsign");
    set("#panel-type", aircraft.type || "Unknown");
    set("#panel-hex", aircraft.hex.toUpperCase());
    set("#panel-altitude", aircraft.altitude === "ground" ? "On ground" : aircraft.altitude != null ? `${Math.round(aircraft.altitude).toLocaleString("en-US")} ft` : "Unknown");
    set("#panel-squawk", aircraft.squawk || "Unknown");
    set("#panel-registration", aircraft.registration || "Unknown");
    $("#panel-squawk").classList.toggle("is-emergency", isEmergency(aircraft.raw));
    const { sections, missing } = describeAircraft(aircraft.raw);
    $("#panel-sections").replaceChildren(...sections.map(renderSection));
    $("#panel-missing").hidden = !missing.length;
    $("#panel-missing-count").textContent = `${missing.length} ${missing.length === 1 ? "field" : "fields"} not received`;
    $("#panel-missing-list").textContent = missing.join(", ");
    this.positionAge(aircraft);
  },
  positionAge(aircraft) { $("#panel-source-age").textContent = formatAge(positionAge(aircraft)); },
  dialog({ title, content }) {
    $("#dialog-title").textContent = title;
    $("#dialog-content").innerHTML = content;
    $("#info-dialog").showModal();
  }
};

function renderSection({ title, rows }) {
  const section = document.createElement("section");
  const heading = document.createElement("h3"); heading.textContent = title;
  const list = document.createElement("dl"); list.className = "readings";
  for (const { label, value } of rows) {
    const row = document.createElement("div"), term = document.createElement("dt"), detail = document.createElement("dd");
    term.textContent = label; detail.textContent = value;
    row.append(term, detail); list.append(row);
  }
  section.append(heading, list);
  return section;
}

export function formatAge(seconds) {
  if (!Number.isFinite(seconds) || seconds < 0) return "Age unavailable";
  if (seconds < 60) return `${Math.floor(seconds)} sec ago`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min ago`;
  return `${Math.floor(seconds / 3600)} hr ago`;
}
