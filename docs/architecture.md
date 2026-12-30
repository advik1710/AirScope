# Architecture

AirScope is a static web app with no build step, database, or user accounts, plus native apps for [Windows](#windows-app) and [Android](#android-app). The browser talks to five services:

```mermaid
flowchart LR
  B[Browser] -->|site files and route lists| G[GitHub Pages]
  B -->|aircraft requests| W[Cloudflare Worker]
  W --> A[adsb.lol]
  W -->|timetables| T[AeroDataBox]
  B -->|map style and tiles| O[OpenFreeMap]
  B -->|photo lookup| P[Planespotters.net]
  B -->|route lookup| R[adsb.lol route files]
```

MapLibre GL JS is loaded from the unpkg CDN.

## Frontend modules

The site has two pages: `index.html` is the home page and `map.html` is the live map. All modules are in `frontend/js/`. The home page uses only `home.js`; the rest belong to the map.

| Module | Responsibility |
| --- | --- |
| `home.js` | Runs the home page's animations, drawn with [ascii.js](https://github.com/bas3line/ascii) from `assets/vendor/` |
| `app.js` | Connects the modules; handles refreshes, selection, and dialogs |
| `api.js` | Sends aircraft requests and normalizes the responses |
| `map.js` | Creates the map, adjusts its colors, and picks the query radius |
| `aircraft.js` | Draws and moves aircraft markers; handles filters and arrow keys |
| `search.js` | Runs searches and lists the results |
| `route-search.js` | Recognizes a route such as `LHR-JFK`; finds its airports, live aircraft, and scheduled flights |
| `ui.js` | Updates the details panel, status, and messages |
| `fields.js` | Groups, labels, and formats every field of an aircraft record |
| `photos.js` | Finds and shows a photo of the selected aircraft |
| `type-photos.js` | Maps aircraft types to the bundled photos |
| `routes.js` | Looks up the listed route and picks the leg being flown |
| `airports.js` | Adds the airport pins to the map |
| `icons.js` | Holds the shared plane shape |

## Data flow

1. When the map settles after loading or moving, `map.js` picks a radius of 45 to 250 nautical miles from the zoom level.
2. `api.js` requests `/v2/point/{lat}/{lon}/{radius}` through the Worker and normalizes the fields. Missing values stay missing.
3. `aircraft.js` adds, updates, or removes markers and animates position changes. Every aircraft is drawn, without clustering. Positions older than five minutes are dimmed.
4. Selecting an aircraft fills the details panel. `photos.js` then looks for a photo by registration, or by ICAO24 code if there is no registration, and falls back to a bundled photo of the type.
5. `routes.js` looks up the callsign's listed route. It shows the leg that fits the aircraft's position and heading, or none if the aircraft is over 100 nautical miles off the path.
6. The data refreshes every three minutes while the page is visible, and whenever the map moves.

Search uses the `/v2/hex/`, `/v2/callsign/`, and `/v2/reg/` endpoints.

A route search has two independent parts, so one can fail without hiding the other:

- **Live.** The callsigns listed for the airport pair come from `assets/routes/`, split into one file for each two-letter region of the departure airport. They are requested from `/v2/callsign/` in groups of up to 100. Aircraft over 100 nautical miles off the path, or heading away from the destination, are left out.
- **Scheduled.** The Worker's `/api/schedule/{from}/{to}` returns the departures still to come from a 24-hour timetable that is up to six hours old.

Airport pins are bundled in `assets/airports/`. Large airports appear from zoom 6, medium from 8, and small from 10; names join the codes from 11. The small ones are in a separate file that is loaded only when needed.

## Cloudflare Worker

adsb.lol sends no CORS headers, so browsers cannot call it directly. The Worker in `worker/` passes requests on and:

- accepts only the supported endpoints and validates their values
- adds CORS headers, limited to one origin if `ALLOWED_ORIGIN` is set
- caches successful responses for 30 seconds
- allows one uncached request per second from each IP address
- returns timetables from AeroDataBox, if it has an `AERODATABOX_KEY` secret and the `TIMETABLES` storage

Timetables are kept in Workers KV rather than the cache, because each Cloudflare location has its own cache and the provider's monthly allowance is small. One lookup covers every destination from an airport for six hours.

The request limit is held in memory by each Worker instance, so it is best effort. It is not a security boundary, and it does not raise or bypass the provider's quota. The app spaces its requests 1.1 seconds apart to stay within it.

Visitors can enter their own Worker address in Settings. It is kept in the browser's local storage.

## Windows app

The app in `desktop/` is written in Rust with [egui](https://github.com/emilk/egui), which draws the whole window through OpenGL. It contains no webview.

| Module | Responsibility |
| --- | --- |
| `main.rs` | Opens the window |
| `app.rs` | Interface, selection, refreshes, and keyboard |
| `api.rs` | Requests aircraft and runs searches |
| `fields.rs` | Formats every field, matching `fields.js` |
| `map.rs`, `tiles.rs` | Move the map; download, decode, and draw vector tiles |
| `photos.rs` | Finds photos, with the same fallbacks as the site |
| `routes.rs`, `airports.rs` | Look up routes; load the airports drawn on the map |
| `route_search.rs` | Finds live and scheduled flights between two airports |
| `settings.rs` | Saves the optional Worker address |
| `updates.rs` | Asks GitHub for the latest release when the user requests it |
| `location.rs` | Asks Windows for the location when the user requests it |
| `theme.rs` | Colors, fonts, and icons |
| `capture.rs` | Saves screenshots of the running app; only in builds with `--features capture` |

It calls adsb.lol directly, because CORS applies only to browsers, unless the user enters a Worker address in Settings. Timetables always come from a Worker, the project's own by default. The route lists are loaded from the published site, so they stay current without an app update. The Worker address is kept in `%APPDATA%\AirScope\settings.json`. Network requests and tile decoding run on background threads. Nothing is requested while the window is minimized, and tiles and photos are not saved to disk.

## Android app

The app in `android/` is written in Kotlin with Jetpack Compose. [MapLibre Native](https://maplibre.org/) draws the map through OpenGL ES. The files are in `android/app/src/main/kotlin/io/github/advik1710/airscope/`.

| File | Responsibility |
| --- | --- |
| `MainActivity.kt` | Opens the app |
| `AppModel.kt` | State, refreshes, search, selection, and location |
| `Api.kt`, `Http.kt` | Request aircraft and handle errors |
| `Aircraft.kt`, `Fields.kt` | Read aircraft records; format every field, matching `fields.js` |
| `MapData.kt`, `PlaneMap.kt` | Map math and colors; the map and the aircraft on it |
| `Photos.kt` | Finds photos, with the same fallbacks as the site |
| `Routes.kt`, `Airports.kt` | Look up routes; prepare the airport pins |
| `RouteSearch.kt` | Finds live and scheduled flights between two airports |
| `Updates.kt` | Asks GitHub for the latest release when the user requests it |
| `Screen.kt`, `Details.kt` | The main screen; the details panel and dialogs |
| `Theme.kt` | Colors, fonts, and icons |

Like the Windows app, it calls adsb.lol directly unless the user enters a Worker address, which is kept in the app's private storage, and it gets timetables and route lists the same way. After a failed request it tries again in 15 seconds, then waits longer each time, up to three minutes. The build copies the photos, airports, and fonts from `assets/` and `desktop/assets/`, so they are stored once.

Release builds are signed with a key that is not in the repository. Without `android/keystore.properties`, `assembleRelease` produces an unsigned APK.

## Keeping them the same

The apps and the site are meant to behave the same. `tests/parity.test.js` checks that they share their wording, refresh interval, starting view, and airport zoom levels. `tests/fixtures/fields.json` checks that they format aircraft data identically, `tests/fixtures/routes.json` that they pick the same route, and `tests/fixtures/route-search.json` that they read route searches and choose live aircraft the same way. Only the apps check for updates, and `tests/fixtures/updates.json` checks that both recognize a newer release the same way.

The update check reads the latest GitHub release. Its tag must look like `v1.2.3`, and it must include both `airscope.exe` and `airscope.apk`.

## Design decisions

- **MapLibre with OpenFreeMap.** OpenFreeMap serves vector styles made for MapLibre and needs no API key.
- **Markers as HTML buttons.** Aircraft stay reachable by keyboard and still appear if the map tiles fail to load.
- **Area queries.** The public API offers no unrestricted worldwide snapshot to anonymous clients, so each query covers the area around the map center.
