# AirScope

[![Deploy](https://github.com/advik1710/AirScope/actions/workflows/deploy.yml/badge.svg)](https://github.com/advik1710/AirScope/actions/workflows/deploy.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**See the skies differently.** AirScope is a free, open-source map of live aircraft, built on community ADS-B data and open maps. No account, no ads, no tracking.

**[Open AirScope](https://advik1710.github.io/AirScope/)**

![AirScope showing live aircraft over Western Europe, with one aircraft's details open](docs/images/airscope-desktop.webp)

> [!IMPORTANT]
> AirScope is not for navigation or safety decisions. Coverage depends on volunteer receivers, so aircraft and details can be missing, delayed, or wrong.

## Features

- **Live map.** Each aircraft received is drawn as a plane pointing along its heading and colored by altitude.
- **Aircraft details.** Callsign, registration, type, squawk, altitude, speed, heading, vertical rate, position, and the age of that position.
- **Photos.** A credited photo of the exact aircraft when one is available. Otherwise its type, or the closest variant, in manufacturer livery and labeled as such.
- **Search.** Find an aircraft by callsign, registration, or ICAO24 code.
- **Honest status.** Data age, rate limits, empty areas, and connection problems are always shown.
- **Accessible.** Keyboard control of the map and aircraft, reduced-motion support, and a layout for phones.

<img src="docs/images/airscope-phone.webp" alt="AirScope on a phone, with aircraft details in a bottom sheet" width="300">

## Using AirScope

| To search by | Enter | Example |
| --- | --- | --- |
| Callsign | The exact callsign | `BAW593` |
| Registration | A US registration, one with a hyphen, or `reg:` before any other | `N123AB`, `G-NEOW`, `reg:JA801A` |
| ICAO24 code | The six-character hex code | `4077e0` |

| Key | Action |
| --- | --- |
| <kbd>Tab</kbd> | Move to the aircraft on the map |
| Arrow keys | Move between aircraft |
| <kbd>Enter</kbd> | Open the aircraft's details |
| <kbd>Esc</kbd> | Close the details |

## Run it locally

You need a modern browser and a current LTS release of [Node.js](https://nodejs.org/). There is nothing to install or build.

```sh
git clone https://github.com/advik1710/AirScope.git
cd AirScope
npm run serve
```

Then open <http://localhost:8000>. Opening `index.html` directly as a file will not work, because JavaScript modules need an HTTP server.

Before submitting a change, run:

```sh
npm run check   # syntax check
npm test        # unit tests
```

## How it works

AirScope is a static site written in plain HTML, CSS, and JavaScript modules, with [MapLibre GL JS](https://maplibre.org/) for the map. GitHub Pages hosts it, and a small Cloudflare Worker relays aircraft requests to adsb.lol.

| Path | Contents |
| --- | --- |
| `index.html`, `frontend/` | The web app |
| `assets/` | Fonts, icon, and manufacturer-livery photos |
| `worker/` | The Cloudflare Worker |
| `scripts/` | The local development server |
| `tests/` | Unit tests |
| `docs/` | [Architecture](docs/architecture.md) and [data sources](docs/data-sources.md) |

## Deploy your own

**Site.** Fork the repository, choose **GitHub Actions** as the source under **Settings > Pages**, and push to `main`. The included workflow publishes the site. It needs no secrets or build settings.

**Worker (optional).** AirScope uses the project's hosted Worker by default. To run your own:

```sh
cd worker
npx wrangler deploy
```

Enter the resulting `https://...workers.dev` address in AirScope's settings to use it in your browser, or change `DEFAULT_WORKER` in `frontend/js/api.js` to use it for every visitor. To accept browser requests from your site only, set `ALLOWED_ORIGIN` in `worker/wrangler.toml` to its origin, such as `https://your-name.github.io`, without a path. Cloudflare's own limits and terms apply.

## Known limitations

- Each request covers up to 250 nautical miles around the map center, not the whole world.
- adsb.lol allows 500 anonymous requests per day per IP address. Automatic refreshes, map movement, and searches all count toward it.
- Callsigns must match exactly.
- An empty map does not mean an empty sky. Aircraft appear only if they broadcast a position and a receiver picks it up.
- Not every aircraft or type has a photo. AirScope then shows a silhouette.
- Flight routes and history are not available.

## Contributing

Bug reports and pull requests are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## Credits and license

| Source | Used for | Terms |
| --- | --- | --- |
| [adsb.lol](https://www.adsb.lol/docs/open-data/api) | Aircraft data | [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/) |
| [OpenFreeMap](https://openfreemap.org/), [OpenMapTiles](https://www.openmaptiles.org/), [OpenStreetMap](https://www.openstreetmap.org/copyright) | Map | Provider terms; map data © OpenStreetMap contributors, ODbL |
| [Planespotters.net](https://www.planespotters.net/) | Photos of exact aircraft | Copyright of each credited photographer |
| [Wikimedia Commons](https://commons.wikimedia.org/) | Manufacturer-livery photos | [Listed per photo](assets/aircraft/CREDITS.md) |
| [IBM Plex](https://github.com/IBM/plex) | Fonts | [SIL OFL 1.1](assets/fonts/OFL.txt) |
| [Lucide](https://lucide.dev/) | Icons | [ISC](https://lucide.dev/license) |

AirScope's own code is released under the [MIT License](LICENSE). That license does not cover the third-party data, maps, photos, fonts, icons, or libraries above. The screenshots include manufacturer-livery photos, credited in the image. See [data sources](docs/data-sources.md) for details.
