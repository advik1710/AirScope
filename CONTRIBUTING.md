# Contributing to AirScope

Thanks for helping improve AirScope. Changes should stay lightweight, accessible, and clear about the limits of the data.

## Report a problem

[Open an issue](https://github.com/advik1710/AirScope/issues/new/choose) with your browser, screen size, what you expected, and the status shown at the top of the page, such as "Live data" or "Rate limited". Leave out your location unless it matters to the problem.

## Set up

1. Fork the repository and create a branch for one focused change.
2. Run `npm run serve` and open <http://localhost:8000>. There are no packages to install.
3. Run `npm run check` and `npm test` before you open a pull request. If you add a JavaScript file, add it to the `check` script in `package.json`.

For the Windows app, install [Rust](https://rustup.rs/) and run `cargo test` and `cargo run` in `desktop/`.

For the Android app, install JDK 21 and the Android SDK, then run `./gradlew testDebugUnitTest assembleDebug` in `android/`. The emulator's `swiftshader_indirect` graphics mode does not draw place names on the map; use `-gpu host`.

The site and the apps must describe aircraft data identically. If you change `frontend/js/fields.js`, change `desktop/src/fields.rs` and `Fields.kt` in `android/` too, and update `tests/fixtures/fields.json`, which all three test suites check. The same goes for `routes.js`, `routes.rs`, `Routes.kt`, and `tests/fixtures/routes.json`, for `route-search.js`, `route_search.rs`, `RouteSearch.kt`, and `tests/fixtures/route-search.json`, and in the apps for `updates.rs`, `Updates.kt`, and `tests/fixtures/updates.json`. Make other changes to features or wording in all three as well; `tests/parity.test.js` checks the shared text.

adsb.lol allows 500 anonymous requests per day per IP address, so avoid rapid polling and automated load tests.

## Guidelines

- **Data.** Never invent aircraft or present old positions as live. Show missing values as missing.
- **Attribution.** Keep every data, map, and photo credit visible in the app and up to date in the docs.
- **Privacy.** Do not add tracking, ads, or secrets. Document any new service that visitors' browsers contact.
- **Dependencies.** Avoid new ones unless there is a clear need.
- **Accessibility.** Check keyboard use, small screens, and `prefers-reduced-motion`.
- **Photos.** Bundled photos must be openly licensed and show a manufacturer livery with no airline titles. Follow [the steps for adding one](docs/data-sources.md#adding-a-bundled-photo).

## Pull requests

Describe what changes for the user and how you checked it. Add a screenshot for visual changes.

By contributing, you agree to release your work under the repository's [MIT License](LICENSE), unless you state otherwise. Third-party material keeps its own license.
