# AirScope

[![Deploy](https://github.com/advik1710/AirScope/actions/workflows/deploy.yml/badge.svg)](https://github.com/advik1710/AirScope/actions/workflows/deploy.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**See the skies differently.** AirScope is a free, open-source map of live aircraft, built on community ADS-B data and open maps. No account, no ads, no tracking.

**[Open the live map](https://advik1710.github.io/AirScope/map.html)** · **[Download for Windows](https://github.com/advik1710/AirScope/releases/latest/download/airscope.exe)** · **[Download for Android](https://github.com/advik1710/AirScope/releases/latest/download/airscope.apk)** · [Home page](https://advik1710.github.io/AirScope/)

![AirScope showing live aircraft over Western Europe, with one aircraft's details open](docs/images/airscope-desktop.webp)

> [!IMPORTANT]
> AirScope is not for navigation or safety decisions. Coverage depends on volunteer receivers, so aircraft and details can be missing, delayed, or wrong.

## Features

- **Live map.** Each aircraft received is drawn as a plane pointing along its heading and colored by altitude.
- **Every field received.** Speeds, headings, autopilot settings, weather, signal, accuracy, and more, grouped and labeled with units. Fields the aircraft did not send are listed, and the raw record can be copied.
- **Photos.** A credited photo of the exact aircraft when one is available. Otherwise its type, or the closest variant, in manufacturer livery and labeled as such.
- **Routes.** The departure and arrival airports listed for the aircraft's callsign, when they fit its position.
- **Airports.** Pins for large airports appear as you zoom in, then medium ones, then small airfields, with names up close.
- **Search.** Find an aircraft by callsign, registration, or ICAO24 code.
- **Route search.** Enter two airports to see the aircraft flying between them now and the departures scheduled in the next day.
- **Honest status.** Data age, rate limits, empty areas, and connection problems are always shown.
- **Windows app.** The same map as a native program written in Rust, with no browser or webview inside.
- **Android app.** The same map as a native app written in Kotlin, for Android 8.0 and later.
- **Accessible.** Keyboard control of the map and aircraft, reduced-motion support, and a layout for phones.

## Screenshots

### Android app

| Live map | Closer view | Aircraft details |
| --- | --- | --- |
| <img src="docs/images/airscope-android.webp" alt="The Android app showing live aircraft over Western Europe" width="260"> | <img src="docs/images/airscope-android-area.webp" alt="The Android app zoomed in on aircraft around Frankfurt" width="260"> | <img src="docs/images/airscope-android-details.webp" alt="The Android app showing the altitude and speed of a selected aircraft" width="260"> |

### Windows app

![The Windows app showing live aircraft over Western Europe](docs/images/airscope-windows.webp)

### Website

| Home page | Live map on a phone |
| --- | --- |
| <img src="docs/images/airscope-home.webp" alt="The AirScope home page with download buttons and a link to the live map" width="560"> | <img src="docs/images/airscope-phone.webp" alt="The live map on a phone, with aircraft details in a bottom sheet" width="220"> |

## Using AirScope

| To search by | Enter | Example |
| --- | --- | --- |
| Callsign | The exact callsign | `BAW593` |
| Registration | A US registration, one with a hyphen, or `reg:` before any other | `N123AB`, `G-NEOW`, `reg:JA801A` |
| ICAO24 code | The six-character hex code | `4077e0` |
| Route | Two airport codes, IATA or ICAO | `LHR-JFK`, `EGLL KJFK`, `LHR to JFK` |

| Key | Action |
| --- | --- |
| <kbd>/</kbd> | Search |
| Arrow keys, <kbd>+</kbd>, <kbd>-</kbd> | Move and zoom the map |
| <kbd>Home</kbd> | Reset the view |
| <kbd>Page Up</kbd>, <kbd>Page Down</kbd> | Step through the aircraft |
| <kbd>Enter</kbd> | Center the selected aircraft |
| <kbd>Esc</kbd> | Clear the search or close the details |

These work on the website and in the Windows app. On the website, <kbd>Tab</kbd> also reaches the aircraft on the map. The arrow keys then move between them, and <kbd>Enter</kbd> opens one.

## Run it locally

You need a modern browser and a current LTS release of [Node.js](https://nodejs.org/). There is nothing to install or build.

```sh
git clone https://github.com/advik1710/AirScope.git
cd AirScope
npm run serve
```

Then open <http://localhost:8000>. Opening the pages directly as files will not work, because JavaScript modules need an HTTP server.

Before submitting a change, run:

```sh
npm run check   # syntax check
npm test        # unit tests
```

## Windows app

The app in `desktop/` has the same features as the website and draws its own window and map. It is a single `.exe` that needs no installer. [Download it](https://github.com/advik1710/AirScope/releases/latest/download/airscope.exe), or build it yourself: install [Rust](https://rustup.rs/) and run:

```sh
cd desktop
cargo build --release
```

The program is then at `desktop/target/release/airscope.exe`. It is not code-signed, so Windows may show a warning on other computers. To look for a newer version, open Settings and choose **Check for updates**.

## Android app

The app in `android/` has the same features as the website, apart from keyboard control. It needs Android 8.0 or later. [Download the APK](https://github.com/advik1710/AirScope/releases/latest/download/airscope.apk), open it on your phone, and allow installs from your browser or file manager when Android asks. It is not on Google Play and does not update itself. To look for a newer version, open Settings and choose **Check for updates**.

To build it yourself, install JDK 21 and the Android SDK with platform 37.2, set `ANDROID_HOME` to the SDK folder, and run:

```sh
cd android
./gradlew assembleDebug
```

The app is then at `android/app/build/outputs/apk/debug/app-debug.apk`.

## How it works

AirScope is a static site written in plain HTML, CSS, and JavaScript modules, with [MapLibre GL JS](https://maplibre.org/) for the map. GitHub Pages hosts it, and a small Cloudflare Worker relays aircraft requests to adsb.lol.

| Path | Contents |
| --- | --- |
| `index.html` | The home page |
| `map.html` | The live map |
| `frontend/` | Styles and scripts for both pages |
| `assets/` | Fonts, icon, airport and route lists, manufacturer-livery photos, and the ascii.js library |
| `desktop/` | The Windows app |
| `android/` | The Android app |
| `worker/` | The Cloudflare Worker |
| `scripts/` | The local development server and the photo, airport, and route list exports |
| `tests/` | Unit tests |
| `docs/` | [Architecture](docs/architecture.md) and [data sources](docs/data-sources.md) |

## Deploy your own

**Site.** Fork the repository, choose **GitHub Actions** as the source under **Settings > Pages**, and push to `main`. The included workflow publishes the site. It needs no secrets or build settings.

**Worker (optional).** AirScope uses the project's hosted Worker by default. To run your own:

```sh
cd worker
npx wrangler deploy
```

Enter the resulting `https://...workers.dev` address in AirScope's settings to use it in your browser or the apps, or change `DEFAULT_WORKER` in `frontend/js/api.js` to use it for every visitor. To accept browser requests from your site only, set `ALLOWED_ORIGIN` in `worker/wrangler.toml` to its origin, such as `https://your-name.github.io`, without a path. Cloudflare's own limits and terms apply. The first deploy creates a storage namespace for timetables and writes its id to `worker/wrangler.toml`.

**Timetables (optional).** Route search lists scheduled flights only if the Worker has a key for [AeroDataBox](https://aerodatabox.com/pricing/). Subscribe to a plan on RapidAPI, then store the key as a secret. Never put it in a file in the repository.

```sh
cd worker
npx wrangler secret put AERODATABOX_KEY
```

Looking up a departure airport uses 4 units, and the Worker keeps the answer for six hours. The free plan has 400 units a month, enough for about 100 lookups, and does not allow commercial use. Without a key, route search still shows live aircraft.

## Known limitations

- Each request covers up to 250 nautical miles around the map center, not the whole world.
- adsb.lol allows 500 anonymous requests per day per IP address. Automatic refreshes, map movement, and searches all count toward it.
- Callsigns must match exactly.
- An empty map does not mean an empty sky. Aircraft appear only if they broadcast a position and a receiver picks it up.
- Not every aircraft or type has a photo. AirScope then shows a silhouette.
- Routes are looked up by callsign, not sent by the aircraft, so they can be missing or wrong. Most private and military flights have none.
- Route search finds a live aircraft only if its callsign is listed for that route and a receiver picks it up. Some airlines change callsigns daily, so flights can be missing.
- Scheduled flights cover the next 18 to 24 hours, can be up to six hours out of date, and need a Worker with a timetable key.
- Flight history is not available.

## Contributing

Bug reports and pull requests are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## Credits and license

| Source | Used for | Terms |
| --- | --- | --- |
| [adsb.lol](https://www.adsb.lol/docs/open-data/api) | Aircraft data | [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/) |
| [OpenFreeMap](https://openfreemap.org/), [OpenMapTiles](https://www.openmaptiles.org/), [OpenStreetMap](https://www.openstreetmap.org/copyright) | Map | Provider terms; map data © OpenStreetMap contributors, ODbL |
| [Planespotters.net](https://www.planespotters.net/) | Photos of exact aircraft | Copyright of each credited photographer |
| [Wikimedia Commons](https://commons.wikimedia.org/) | Manufacturer-livery photos | [Listed per photo](assets/aircraft/CREDITS.md) |
| [Virtual Radar Server standing data](https://github.com/vradarserver/standing-data), served by adsb.lol | Routes and route search | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) |
| [OurAirports](https://ourairports.com/data/) | Airport pins and names | Public domain |
| [AeroDataBox](https://aerodatabox.com/) | Scheduled flights | [Provider terms](https://aerodatabox.com/terms/) |
| [IBM Plex](https://github.com/IBM/plex) | Fonts | [SIL OFL 1.1](assets/fonts/OFL.txt) |
| [Lucide](https://lucide.dev/) | Icons | [ISC](https://lucide.dev/license) |
| [ascii.rest](https://github.com/bas3line/ascii) | Character art on the home page | MIT, notice in `assets/vendor/ascii.js` |

AirScope's own code is released under the [MIT License](LICENSE). That license does not cover the third-party data, maps, photos, fonts, icons, or libraries above. The screenshots include manufacturer-livery photos, credited in the image. See [data sources](docs/data-sources.md) for details.
