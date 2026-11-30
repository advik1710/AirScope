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
  count(value) { $("#aircraft-count").textContent = Number(value).toLocaleString(); },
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
    set("#panel-callsign", aircraft.callsign || "Unknown callsign");
    set("#panel-type", aircraft.type || "Aircraft type unavailable");
    set("#panel-hex", aircraft.hex);
    set("#panel-altitude", aircraft.altitude === "ground" ? "On ground" : aircraft.altitude != null ? `${Math.round(aircraft.altitude).toLocaleString()} ft` : "Unavailable");
    set("#panel-speed", aircraft.speed != null ? `${Math.round(aircraft.speed)} kt` : "Unavailable");
    set("#panel-heading", aircraft.heading != null ? `${Math.round(aircraft.heading)}°` : "Unavailable");
    set("#panel-vrate", aircraft.verticalRate != null ? `${aircraft.verticalRate > 0 ? "+" : ""}${Math.round(aircraft.verticalRate)} ft/min` : "Unavailable");
    set("#panel-position", `${aircraft.lat.toFixed(4)}, ${aircraft.lon.toFixed(4)}`);
    set("#panel-squawk", aircraft.squawk);
    set("#panel-registration", aircraft.registration);
    const age = aircraft.seen != null ? formatAge(aircraft.seen) : "Age unavailable";
    $("#panel-age").textContent = age;
    $("#panel-source-age").textContent = age;
  },
  dialog({ eyebrow, title, content }) {
    $("#dialog-eyebrow").textContent = eyebrow;
    $("#dialog-title").textContent = title;
    $("#dialog-content").innerHTML = content;
    $("#info-dialog").showModal();
  }
};

export function formatAge(seconds) {
  if (!Number.isFinite(seconds) || seconds < 0) return "Age unavailable";
  if (seconds < 60) return `${Math.round(seconds)} sec ago`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min ago`;
  return `${Math.floor(seconds / 3600)} hr ago`;
}
