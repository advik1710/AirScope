import { photoForType } from "./type-photos.js";

const API = "https://api.planespotters.net/pub/photos";
const CACHE_MS = 12 * 60 * 60 * 1000;
const PAUSE_MS = 60_000;
const TIMEOUT_MS = 8000;
const cache = new Map();
let pausedUntil = 0;

// Prefer the registration. An ICAO24 address can be reassigned to another airframe, so it is only
// used when the feed has no registration. Addresses starting with "~" are not real ICAO24 codes.
export function lookupPath({ registration, hex } = {}) {
  const reg = String(registration || "").trim().toUpperCase();
  if (/^[A-Z0-9-]{2,12}$/.test(reg)) return `reg/${encodeURIComponent(reg)}`;
  const code = String(hex || "").trim().toUpperCase();
  return /^[0-9A-F]{6}$/.test(code) ? `hex/${code}` : null;
}

export function parsePhoto(data) {
  const photo = data?.photos?.[0];
  const src = safeUrl(photo?.thumbnail_large?.src || photo?.thumbnail?.src, "plnspttrs.net");
  const link = safeUrl(photo?.link, "planespotters.net");
  const author = String(photo?.photographer || "").trim();
  // The photo may only be shown with its credit and its link.
  return src && link && author ? { src, link, author } : null;
}

function safeUrl(value, domain) {
  try {
    const url = new URL(value);
    const known = url.hostname === domain || url.hostname.endsWith(`.${domain}`);
    return url.protocol === "https:" && known ? url.href : null;
  } catch { return null; }
}

export async function findPhoto(aircraft, signal) {
  const path = lookupPath(aircraft);
  if (!path) return null;
  const cached = cache.get(path);
  if (cached && Date.now() - cached.at < CACHE_MS) return cached.photo;
  if (Date.now() < pausedUntil) return null;
  const response = await fetch(`${API}/${path}`, { signal: AbortSignal.any([signal, AbortSignal.timeout(TIMEOUT_MS)]) });
  if (response.status === 429) pausedUntil = Date.now() + PAUSE_MS;
  if (!response.ok) return null;
  const photo = parsePhoto(await response.json());
  cache.set(path, { photo, at: Date.now() });
  if (cache.size > 200) cache.delete(cache.keys().next().value);
  return photo;
}

export class PhotoPanel {
  constructor({ figure, image, link, caption }) {
    this.figure = figure; this.image = image; this.link = link; this.caption = caption;
    this.key = null; this.controller = null;
  }

  // Called on every data refresh, so the same aircraft must not trigger another lookup.
  async show(aircraft) {
    const key = aircraft ? [aircraft.hex, aircraft.registration, aircraft.type].join("|") : null;
    if (key === this.key) return;
    this.key = key;
    this.controller?.abort();
    this.reset(aircraft ? "Looking for a photo" : "");
    if (!aircraft) return;
    this.controller = new AbortController();
    let photo = null;
    try { photo = await findPhoto(aircraft, this.controller.signal); }
    catch (error) { if (this.key === key) console.info("Aircraft photo lookup failed:", error.message); }
    if (this.key !== key) return;
    if (photo && await this.load(photo.src, key)) {
      const label = aircraft.registration || aircraft.callsign || aircraft.hex;
      this.reveal(`Photo of ${label}`, photo.link);
      this.caption.append("Photo: ", anchor(`${photo.author}, Planespotters.net`, photo.link));
      return;
    }
    if (this.key !== key) return;
    const generic = photoForType(aircraft.type);
    if (generic && await this.load(generic.src, key)) {
      const text = generic.exact
        ? `${generic.name} in manufacturer livery, not this aircraft`
        : `Closest match: ${generic.name} in manufacturer livery`;
      this.reveal(text, generic.source);
      const credit = document.createElement("span");
      credit.append("Photo: ", anchor(generic.author, generic.source), ", ", anchor(generic.license, generic.licenseUrl));
      this.caption.append(text, credit);
      return;
    }
    if (this.key === key) this.reset("No photo available");
  }

  load(src, key) {
    return new Promise((resolve) => {
      const probe = new Image();
      probe.onload = () => { if (this.key === key) this.image.src = src; resolve(this.key === key); };
      probe.onerror = () => resolve(false);
      probe.src = src;
    });
  }

  reveal(alt, href) {
    this.image.alt = alt;
    this.link.href = href;
    this.link.hidden = false;
    this.caption.textContent = "";
    this.figure.classList.add("has-photo");
  }

  reset(message) {
    this.figure.classList.remove("has-photo");
    this.link.hidden = true;
    this.link.removeAttribute("href");
    this.image.removeAttribute("src");
    this.image.alt = "";
    this.caption.textContent = message;
  }
}

function anchor(text, href) {
  const link = document.createElement("a");
  link.textContent = text; link.href = href; link.target = "_blank"; link.rel = "noopener";
  return link;
}
