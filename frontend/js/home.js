// The home page's motion. Everything here is optional: without the class "js" on <html> the page stands still.
const $ = id => document.getElementById(id), root = document.documentElement;
const clamp = x => Math.min(1, Math.max(0, x));
const still = !root.classList.contains("js"), toggle = $("motion");

toggle.textContent = still ? "Play animations" : "Stop animations";
toggle.hidden = false;
toggle.onclick = () => {
  try { localStorage.setItem("airscope-motion", still ? "on" : "off"); } catch {}
  location.reload();
};

let loading;
const loadAscii = () => loading ??= new Promise((done, failed) => {
  const script = document.createElement("script");
  script.src = new URL("../../assets/vendor/ascii.js", import.meta.url).href;
  script.onload = () => done(window.ascii);
  script.onerror = failed;
  document.head.append(script);
});

// The hero's radar scope. Each plane crosses it in a straight line; the ringed one is selected, as on the map.
const PLANE = "M12 2c.9 0 1.5 1.2 1.5 3v4.2l8 4.8v2l-8-2.4v4.6l2.5 1.9V22L12 20.9 8 22v-1.9l2.5-1.9v-4.6l-8 2.4v-2l8-4.8V5c0-1.8.6-3 1.5-3Z";
const COLS = 120, ROWS = 60, SIZE = 200, LOOP = 240;
const FLIGHTS = [ // heading in degrees, distance from the center, seconds per crossing, start, scale, color
  { heading: 62, aside: 6, time: 60, start: .5, scale: 2.1, color: "#f0a83c", ring: true },
  { heading: 205, aside: 52, time: 48, start: .3, scale: 1.25, color: "#a1a1a6" },
  { heading: 318, aside: 48, time: 80, start: .62, scale: 1.25, color: "#a1a1a6" },
  { heading: 118, aside: 58, time: 60, start: .4, scale: 1.25, color: "#a1a1a6" }
];
function scope(ascii) {
  const planes = FLIGHTS.map((f, i) => `<g id="p${i}" transform="translate(100 100) scale(${f.scale}) translate(-12 -12)">${f.ring ? `<circle cx="12" cy="12" r="14.5" fill="none" stroke="${f.color}" stroke-width="1"/>` : ""}<path d="${PLANE}" fill="${f.color}"/></g>`).join("");
  const rings = [98, 66, 34].map(r => `<circle cx="100" cy="100" r="${r}" fill="none" stroke="#55555a" stroke-width="1.4"/>`).join("");
  const art = ascii.parseSvg(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${SIZE} ${SIZE}">${rings}<path d="M100 2v196M2 100h196" fill="none" stroke="#55555a" stroke-width="1.4"/>${planes}</svg>`);
  const look = { fit: "viewBox" };
  FLIGHTS.forEach((f, i) => {
    const angle = f.heading * Math.PI / 180, sin = Math.sin(angle), cos = Math.cos(angle);
    look[`#p${i}`] = {
      period: LOOP,
      motion: t => {
        const along = (((t / f.time + f.start) % 1) * 2 - 1) * 135;
        return { x: (sin * along + cos * f.aside) * COLS / SIZE, y: (sin * f.aside - cos * along) * ROWS / SIZE, rotate: angle };
      }
    };
  });
  const piece = ascii.piece({ name: "scope", cols: COLS, rows: ROWS, fps: 24, palette: ascii.svgPalette(art, look) }, (t, s) => ascii.drawSvg(s, art, t % LOOP, look));
  ascii.mount($("scope"), piece, still ? { fps: 0 } : { motion: true });
}
loadAscii().then(scope).catch(error => console.warn("The scope could not be drawn.", error));

// The coin: the receiver, its characters, a flip to the plane's characters, then the plane.
// Scrolling through its section turns it, and scrolling back turns it back.
const place = $("signal"), disc = $("disc"), HALF = 7;
const ease = (t, a, b) => { const x = clamp((t - a) / (b - a)); return x * x * (3 - 2 * x); };
const angle = t => { const n = Math.floor(t / HALF); return Math.PI * (n + ease(t - n * HALF, 3.1, 4.5)); };
let typed = false, rolling = false, before = 0, now = 0;
function coin(ascii) {
  const [front, back] = [...disc.querySelectorAll("svg")].map(x => x.innerHTML);
  const side = sign => t => ({ scale: [Math.max(sign * Math.cos(angle(t)), 0), 1] });
  const art = ascii.parseSvg(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g id="a">${front}</g><g id="b">${back}</g></svg>`);
  const look = { fit: "viewBox", "#a": { motion: side(1), period: HALF * 2 }, "#b": { motion: side(-1), period: HALF * 2 } };
  ascii.mount(disc.querySelector("canvas"), ascii.piece({ name: "coin", cols: 80, rows: 40, fps: 60, palette: ascii.svgPalette(art, look) }, (_, s) => ascii.drawSvg(s, art, now, look)), { motion: true });
  typed = true;
  roll();
}
function turn(ms) {
  const r = place.getBoundingClientRect(), want = clamp(-r.top / (r.height - innerHeight)) * HALF;
  now += (want - now) * (1 - Math.exp(-Math.min(ms - before, 50) / 90));
  before = ms;
  if (Math.abs(want - now) < .002) now = want;
  const k = typed ? ease(now, 1.3, 2.4) - ease(now, 5.2, 6.3) : 0;
  disc.style.setProperty("--k", k.toFixed(4));
  disc.classList.toggle("typed", k > 0);
  disc.classList.toggle("turned", Math.cos(angle(now)) < 0);
  rolling = now !== want;
  if (rolling) requestAnimationFrame(turn);
}
function roll() { if (!still && !rolling) { rolling = true; before = performance.now() - 16; requestAnimationFrame(turn); } }

// Words stay whole when a line wraps. Screen readers get the sentence, not its pieces.
function split(el, letters) {
  let n = 0;
  if (el.matches("h1,h2")) el.setAttribute("aria-label", el.textContent);
  const parts = [...el.childNodes].flatMap(c => c.textContent.trim().split(/\s+/).filter(Boolean).flatMap(t => {
    const w = document.createElement("span");
    w.className = `w ${c.className || ""}`.trim();
    w.style.setProperty("--i", n);
    if (letters) w.replaceChildren(...[...t].map(x => { const s = document.createElement("span"); s.className = "l"; s.textContent = x; s.style.setProperty("--i", n++); return s; }));
    else { w.textContent = t; n++; }
    if (el.matches("h1,h2")) w.setAttribute("aria-hidden", "true");
    return [w, " "];
  }));
  el.replaceChildren(...parts);
}

const verses = still ? [] : [...document.querySelectorAll(".verse")], wides = [...document.querySelectorAll(".wide")];
if (!still) {
  split($("title"), true);
  const seen = new IntersectionObserver(all => { for (const e of all) if (e.isIntersecting) { e.target.classList.add("in"); seen.unobserve(e.target); } }, { rootMargin: "0px 0px -12% 0px" });
  for (const head of document.querySelectorAll(".head")) { split(head); seen.observe(head); }
  for (const verse of verses) {
    const box = verse.firstElementChild, a = box.firstElementChild;
    split(a.querySelector("p"));
    const b = a.cloneNode(true);
    b.setAttribute("aria-hidden", "true");
    b.classList.toggle("day"); b.classList.toggle("night");
    b.style.setProperty("--from", verse.dataset.from);
    box.append(b);
    verse.sides = [a, b].map(side => [...side.querySelectorAll(".w")]);
  }
  const near = new IntersectionObserver(all => {
    if (!all.some(e => e.isIntersecting)) return;
    near.disconnect();
    loadAscii().then(coin).catch(error => console.warn("The characters could not be drawn.", error));
  }, { rootMargin: "600px" });
  near.observe(disc);
}

let queued = false;
function scrolled() {
  queued = false;
  const h = innerHeight;
  $("bar").classList.toggle("on", scrollY > 40);
  if (still) return;
  roll();
  for (const verse of verses) {
    const r = verse.getBoundingClientRect();
    if (r.bottom < 0 || r.top > h) continue;
    const t = clamp((h * .5 - r.top) / (r.height - h * .75)), open = clamp((t - .42) / .5);
    for (const side of verse.sides) side.forEach((w, i) => w.style.setProperty("--on", clamp(t * 1.25 * (side.length + 1) - i).toFixed(3)));
    // The circle's size is a share of the box's diagonal / √2, so 160% reaches every corner.
    verse.firstElementChild.lastElementChild.style.setProperty("--open", (open * open * (3 - 2 * open) * 160).toFixed(2));
  }
  for (const wide of wides) wide.style.setProperty("--near", clamp((h - wide.getBoundingClientRect().top) / h).toFixed(3));
}
addEventListener("scroll", () => { if (!queued) { queued = true; requestAnimationFrame(scrolled); } }, { passive: true });
addEventListener("resize", scrolled);
scrolled();

for (const get of document.querySelectorAll(".get")) {
  const label = get.querySelector(".label"), says = label.textContent;
  const ready = () => { get.classList.remove("gone", "down"); label.textContent = says; get.style.minWidth = ""; };
  get.addEventListener("click", () => {
    get.style.minWidth = `${get.offsetWidth}px`;
    get.classList.add("gone", "down");
    label.textContent = "Starting download";
    setTimeout(() => get.classList.remove("down"), 160);
    setTimeout(ready, 4000);
  });
  addEventListener("pageshow", ready);
}
