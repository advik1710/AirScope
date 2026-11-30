# Data sources and third-party terms

## Aircraft positions

AirScope v0.1 uses the public API from [adsb.lol](https://www.adsb.lol/docs/open-data/api). Aircraft observations come from a community receiver network and can include ADS-B, Mode S, and multilateration data. Coverage, field availability, and freshness vary. A returned aircraft count is the number received for the currently queried area, not a worldwide count.

The provider states that its API and public data are licensed under [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/). AirScope attributes the provider in the UI and identifies the ODbL. The license for the app's code does not relicense the provider's database. If redistributing a database or adapted database, review the ODbL share-alike and notice requirements for that use.

Unauthenticated API access is limited to 500 requests per day per IP according to the provider's documentation. `429` responses are shown as a rate-limit state. The app polls every 180 seconds when visible, and map movement and search add requests. The provider can adjust service behavior and limits.

Search supports exact callsigns and ICAO24 identifiers. Registration queries can use a `reg:` prefix or a hyphenated registration. A registration may be unavailable in the live data.

## Map

AirScope uses the public [OpenFreeMap](https://openfreemap.org/) vector map service, styled with its dark map, via MapLibre GL JS. OpenFreeMap documents the public service as free to use without keys or view/request limits; this is a third-party hosted service and may change. Visible attribution includes OpenFreeMap, OpenMapTiles, and OpenStreetMap. OpenStreetMap data is available under ODbL; see [OSMF's copyright page](https://www.openstreetmap.org/copyright).

## Libraries

MapLibre GL JS is loaded from unpkg under its open-source license. The project does not bundle third-party code or map data. Review each upstream project's current license and service terms before deploying at scale.
