# Data sources and third-party terms

AirScope's MIT license covers its own code only. Everything below keeps its own terms. Services can change or become unavailable, so review their current terms before running AirScope at scale.

## What the browser contacts

| Service | What it receives |
| --- | --- |
| AirScope's Cloudflare Worker, which queries adsb.lol | The map center and radius, and search terms. For a route search, the callsigns listed for the route and the two airports |
| OpenFreeMap | Requests for the map area on screen |
| Planespotters.net | The registration or ICAO24 code of an aircraft when it is opened |
| adsb.lol's route files | The callsign of an aircraft when it is opened, if it looks like an airline flight |
| unpkg | A request for the MapLibre library |
| Discord | A request for the server panel on the home page, when the visitor scrolls near it. Discord may set its own cookies |
| GitHub Pages | Requests for the site itself, including the route list for the departure airport's region |

As with any website, each service also sees the visitor's IP address. For aircraft requests, adsb.lol sees the Worker's address instead, but route lookups go to it directly. For timetables, the Worker sends AeroDataBox only the departure airport, so AeroDataBox does not see the visitor's address.

## What the apps contact

The Windows and Android apps contact adsb.lol, OpenFreeMap, and Planespotters.net directly, with the same information as above, so all three see the user's IP address. If the user enters a Worker address in Settings, aircraft requests go to that Worker instead of adsb.lol. Route lookups still go to adsb.lol.

A route search also loads the route list for the departure airport's region from GitHub Pages, and sends the two airports to the Worker entered in Settings, or to AirScope's own Worker if there is none. Both see the user's IP address.

Requests name the app; those to Planespotters.net also link to this repository, because that service requires a contact link.

When the user chooses **Check for updates** in Settings, the app asks the [GitHub API](https://docs.github.com/en/rest/releases/releases) for the latest AirScope release, and GitHub sees the user's IP address and the app's name and version. The app never checks by itself, and it does not download or install anything.

## Location

AirScope asks the browser, Windows, or Android for the user's location only when they choose **Go to my location**. It then moves the map there, so the services above receive that area like any other. The Android app asks for approximate location only. The location is not saved.

## Aircraft positions

Positions come from the public [adsb.lol API](https://www.adsb.lol/docs/open-data/api), a community receiver network. They can include ADS-B, Mode S, and multilateration data. Coverage, available fields, and freshness vary. The aircraft count is the number received for the area searched, not a worldwide total.

The provider licenses its API and public data under [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/), and AirScope credits it in the app. If you redistribute the data or a database built from it, review the ODbL's share-alike and notice requirements.

Anonymous access is limited to 500 requests per day per IP address, according to the provider. AirScope shows a rate-limit message when it receives a `429` response.

## Map

The map uses the public [OpenFreeMap](https://openfreemap.org/) service and its dark style, with some colors adjusted. OpenFreeMap describes the service as free to use without an API key or request limits. The map credits OpenFreeMap, OpenMapTiles, and OpenStreetMap. OpenStreetMap data is available under the ODbL; see its [copyright page](https://www.openstreetmap.org/copyright).

## Photos of the exact aircraft

These come from the [Planespotters.net](https://www.planespotters.net/) [photo API](https://www.planespotters.net/photo/api) and belong to their photographers. Each photo is credited, links to its Planespotters page, and loads directly from their servers. AirScope does not store or proxy the images. Lookup results stay in memory for up to 12 hours, and lookups pause for a minute after a `429` response.

## Routes

Aircraft do not broadcast where they are going. AirScope looks up the callsign in the [Virtual Radar Server standing data](https://github.com/vradarserver/standing-data), a volunteer-kept list released under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) and served by adsb.lol. The list can be out of date or lack a flight, so the app says the route may be wrong and hides one that does not fit the aircraft's position. Results stay in memory for up to 12 hours, and lookups pause for a minute after a `429` response.

## Route search

**Live aircraft.** The files in `assets/routes/` list the callsigns for each pair of airports, taken from the same standing data. AirScope asks adsb.lol which of those callsigns are being received, and leaves out aircraft that are over 100 nautical miles off the path or flying the other way. To update the files, run `node scripts/export-routes.mjs`.

**Scheduled flights.** Timetables come from [AeroDataBox](https://aerodatabox.com/) through the Worker, which holds the key. The Worker keeps an airport's departures for six hours and returns only the flights between the two airports. AirScope credits AeroDataBox under every timetable with a link, as its [terms](https://aerodatabox.com/terms/) require. Those terms also limit caching to seven days, forbid passing the data on to third parties, and do not allow commercial use on the free plan. Review them before running your own Worker with a key.

## Airports

Airport pins and names come from [OurAirports](https://ourairports.com/data/), which is in the public domain. Heliports, seaplane bases, and closed airports are left out. To update them, run `node scripts/export-airports.mjs`, which rewrites the files in `assets/airports/`.

## Bundled photos

When there is no photo of the exact aircraft, AirScope shows one from `assets/aircraft/`: the same type, or the closest variant, in its manufacturer's livery. The caption says it is not the actual aircraft. The photos come from Wikimedia Commons and were resized and converted to WebP. [CREDITS.md](../assets/aircraft/CREDITS.md) lists each author, license, and original.

### Adding a bundled photo

1. Choose an openly licensed photo in manufacturer livery, with no airline titles.
2. Resize it to 640 pixels wide and save it as WebP in `assets/aircraft/`.
3. Add its author, license, and source to `assets/aircraft/CREDITS.md` and `frontend/js/type-photos.js`.
4. Run `node scripts/export-type-photos.mjs` to update the list used by the Windows and Android apps.

## Fonts, icons, and libraries

- **IBM Plex Sans and Mono** are bundled in `assets/fonts/` and `desktop/assets/` under the [SIL Open Font License 1.1](../assets/fonts/OFL.txt).
- **Lucide** icons are used under the [ISC license](https://lucide.dev/license).
- **MapLibre Native** draws the Android app's map under its [BSD 2-Clause license](https://github.com/maplibre/maplibre-native/blob/main/LICENSE.md).
- **MapLibre GL JS** is loaded from unpkg under its [BSD 3-Clause license](https://github.com/maplibre/maplibre-gl-js/blob/main/LICENSE.txt).
