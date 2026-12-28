# AirScope architecture

AirScope v0.1 is a static web application. GitHub Pages serves `index.html` and the files in `frontend/` and `assets/`. The browser loads MapLibre GL JS from unpkg, the dark vector style from OpenFreeMap, and live aircraft observations from adsb.lol through a Cloudflare Worker. No build step or database is required.

## Data flow

1. The map settles after the initial load or a pan/zoom.
2. `frontend/js/map.js` selects a nearby-query radius from the current zoom (45–250 nautical miles).
3. `frontend/js/api.js` requests `/v2/point/{lat}/{lon}/{radius}` and normalizes provider fields.
4. `frontend/js/aircraft.js` creates markers once, updates their heading and altitude color, and interpolates position changes with `requestAnimationFrame`. Every aircraft is drawn; there are no clusters.
5. `frontend/js/ui.js` presents selection details and current data age. Missing values remain unavailable.
6. `frontend/js/photos.js` looks up a photo of the selected aircraft on Planespotters.net and falls back to a manufacturer-livery photo of its type from `frontend/js/type-photos.js`.
7. Search calls the provider's `/v2/hex/{hex}`, `/v2/callsign/{callsign}`, or `/v2/reg/{registration}` endpoint.

Data is refreshed on map movement and every three minutes while the page is visible. The provider's unauthenticated quota is 500 requests per day per IP. Panning and searches also make requests. This is intended for modest early use, not high-traffic global aggregation. Coverage follows receiver availability and is not complete.

## Cloudflare Worker

The Worker in `worker/` is a same-origin-independent proxy. It only forwards the supported adsb.lol endpoints, validates path values, adds CORS, caches successful queries briefly, and applies a best-effort per-IP request guard within each Worker isolate. Its in-memory rate guard is not globally coordinated; the edge cache reduces duplicate upstream fetches but is not a quota guarantee. Do not treat it as a security boundary or provider quota bypass.

adsb.lol sends no CORS headers, so the browser cannot contact it directly. Requests use the default AirScope Worker unless the user sets their own Worker URL in Settings; that value stays in local browser storage. The client spaces requests 1.1 seconds apart to stay within the Worker's per-IP guard.

## Deliberate v0.1 limits

- The public API does not give ordinary anonymous clients an unrestricted complete worldwide snapshot. Each map query covers a point-centered radius up to 250 nautical miles.
- Callsign lookup uses the provider's exact-match endpoint; partial matching is not included. Registration search accepts a `reg:` prefix or a hyphenated registration.
- Positions may be missing, stale, or suppressed. AirScope dims stale markers and shows the reported position age. It is not a navigation or safety system.
- MapLibre GL JS is used with OpenFreeMap because OpenFreeMap's current public map service exposes vector styles for MapLibre. This replaces the requested Leaflet map library while avoiding a keyed tile service.
- There is no user account, persistent history, database, or server-side aircraft aggregation.
