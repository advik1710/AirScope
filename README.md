# AirScope

**See the skies differently.**

AirScope is a free, ad-free, open-source aircraft map built for the web. It uses community-reported ADS-B data and open map data, with no account required.

> Aircraft coverage depends on community receiver availability. Positions and aircraft details can be missing, delayed, or unavailable. AirScope is not for navigation or safety decisions.

## Features

- Interactive dark worldwide map with pan, zoom, and location controls.
- Nearby live-aircraft observations from adsb.lol.
- Every aircraft drawn as a plane pointing along its heading, colored by altitude, with smooth position interpolation.
- Aircraft detail panel with callsign, ICAO24, position, altitude, speed, heading, vertical rate, squawk, registration, and position age when supplied.
- A credited photo of the exact aircraft when Planespotters.net has one, otherwise its type (or the closest variant) in manufacturer livery, labeled as such.
- Keyboard access to aircraft: Tab to the map markers, arrow keys to move between them, Enter to open, Escape to close.
- Exact callsign and ICAO24 search, with registration lookup for hyphenated registrations or `reg:` queries.
- Data freshness, rate-limit, empty-area, and connection error states.
- Responsive layout and reduced-motion support.
- Cloudflare Worker proxy with short-lived response caching.
- GitHub Pages deployment workflow.

## Screenshots

Screenshots will be added after the first deployed preview.

## Technology

- HTML, CSS, and JavaScript modules; no frontend build step.
- MapLibre GL JS for the interactive map, with the OpenFreeMap dark vector style.
- adsb.lol public API for aircraft data.
- Planespotters.net public photo API for aircraft photos.
- JavaScript Cloudflare Worker proxy.

The project uses MapLibre rather than Leaflet because the selected no-key OpenFreeMap vector style is designed for MapLibre. This avoids depending on a keyed commercial map service. The browser loads MapLibre from unpkg; a future deployment can pin or self-host the library if desired.

## Local development

Requirements: a modern browser and Node.js (or another static HTTP server).

```sh
npm run serve
```

Open [http://localhost:8000](http://localhost:8000). Do not open `index.html` as a `file://` URL; JavaScript modules need an HTTP origin.

Run the built-in syntax and data-layer checks with:

```sh
npm run check
npm test
```

The browser loads the map from third-party services and aircraft data through a Cloudflare Worker. If your network blocks them, the app displays a degraded state. Public adsb.lol access is limited to 500 requests/day per IP without a key; refreshes, map movement, and search all consume requests.

## Deploy to GitHub Pages

1. Create a GitHub repository and push this project to its default branch. The AirScope project files are ready; no remote was configured or pushed from this workspace.
2. In the repository, open **Settings → Pages** and choose **GitHub Actions** as the build and deployment source.
3. Push to `main`. The included workflow uploads the repository root and publishes it to Pages.
4. To use your own Cloudflare Worker instead of the default one, deploy it separately (below), then open AirScope **Settings** and save the Worker URL.

The default static deployment needs no secrets or build configuration.

## Cloudflare Worker

adsb.lol does not send CORS headers, so browsers cannot call it directly and aircraft requests always go through a Worker. AirScope uses the project's hosted Worker by default (`DEFAULT_WORKER` in `frontend/js/api.js`); deploying your own is optional. The Worker provides a short edge cache for repeated nearby and search queries, validates requests, and adds CORS. The edge in-memory rate guard is best-effort and cannot guarantee a global quota. It does not bypass provider limits.

Install Wrangler and deploy from the `worker/` directory:

```sh
npm install --global wrangler
cd worker
wrangler deploy
```

Optionally edit `worker/wrangler.toml` to set `ALLOWED_ORIGIN` to your Pages origin (for example `https://your-name.github.io`). For a project site with a repository path, the origin is still just the scheme and host. After deployment, enter the `https://...workers.dev` URL in AirScope Settings. Worker hosting has separate Cloudflare limits and terms; check current plan details before deployment.

## Data sources and licensing

- **Aircraft:** [adsb.lol API](https://www.adsb.lol/docs/open-data/api), licensed by its provider under [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/). Provider attribution and license details are shown in the app.
- **Map:** [OpenFreeMap](https://openfreemap.org/), [OpenMapTiles](https://www.openmaptiles.org/), and © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright). Attribution is shown on the map. Third-party map service terms apply.
- **Photos:** [Planespotters.net](https://www.planespotters.net/) for exact aircraft, copyright of the credited photographers. Manufacturer-livery photos in `assets/aircraft/` come from Wikimedia Commons under the licenses in [CREDITS.md](assets/aircraft/CREDITS.md).
- **Fonts and icons:** IBM Plex ([SIL OFL 1.1](assets/fonts/OFL.txt)) and [Lucide](https://lucide.dev/license) (ISC).
- **Map renderer:** [MapLibre GL JS](https://maplibre.org/), distributed under its own open-source license via unpkg.

The MIT license in this repository applies to AirScope application code only. It does not apply to third-party databases, map tiles, map styles, photos, fonts, icons, or libraries. See [docs/data-sources.md](docs/data-sources.md).

## Known limitations

- The public API does not provide ordinary clients an unrestricted full-world aircraft snapshot. The map requests aircraft within a radius of up to 250 nautical miles around the map center.
- The anonymous provider limit is 500 requests/day per IP. Heavy shared use may receive `429` responses.
- Callsign search is exact-match. Registration search is available with `reg:` or a hyphenated registration; the provider may not have registration metadata for every aircraft.
- ADS-B visibility depends on receiver coverage, aircraft equipment, and what is being broadcast. Missing aircraft do not imply an empty sky.
- Aircraft can have stale positions or withheld/incomplete fields.
- Not every aircraft has a photo, and not every type has a manufacturer-livery photo. AirScope then shows a plain silhouette.
- OpenFreeMap, adsb.lol, Planespotters.net, the CDN, and browser internet access are third-party dependencies; they can change or be unavailable.
- Route history, registration enrichment beyond photos, and server-side aggregation are out of scope for v0.1.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Bug reports that include browser, screen size, and the visible connection state are especially useful. Please do not include private location details unless needed.

## License

Application code is released under the [MIT License](LICENSE). Third-party services and data retain their own terms and licenses.
