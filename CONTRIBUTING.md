# Contributing to AirScope

Thanks for helping improve AirScope. Keep changes lightweight, accessible, and clear about data limitations.

## Getting started

1. Fork the repository and create a focused branch.
2. Serve the repository root over HTTP, for example with `python -m http.server 8000`.
3. Open `http://localhost:8000` in a modern browser. A `file://` URL will not load JavaScript modules correctly.
4. Keep API checks modest. The public adsb.lol service documents a 500 request/day unauthenticated limit per IP; avoid rapid polling or automated load checks.

## Pull requests

- Describe the user-visible change and how you checked it.
- Keep API sources and map services attributable in the UI and docs.
- Do not add fabricated aircraft or present stale data as live.
- Do not add secrets, tracking, ads, or unnecessary dependencies.
- Respect `prefers-reduced-motion`, keyboard input, and small screens.
- Do not assume third-party data or map assets use the app's MIT license.

By contributing, you agree that your contribution is provided under the repository's MIT license, unless stated otherwise.
