# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Added `context.ip` and `context.country` to every stored event. The collector sets them from what it saw and replaces any value the client sent. By default it stores the socket address and no country. `COLLECTOR_TRUST_PROXY=1` reads the address from `COLLECTOR_CLIENT_IP_HEADER` (default `X-Forwarded-For`, last entry) and the country from `COLLECTOR_COUNTRY_HEADER` (default none). Name only headers that a proxy you control sets, because any caller can send them otherwise. The hosted collector uses `CF-Connecting-IP` and `CF-IPCountry`, and `COLLECTOR_TRUST_PROXY` comes from a CI/CD variable of the same name.
- Added relative imports in report pages: a page in `pages/` can import from its panel repo, for example `import { Visits } from "../components/Visits"`. Imports that leave the repo are not resolved.

### Changed

- Changed `POST /internal/notify` to answer HTTP 202 at once and run one coalesced refresh in the background, so a burst of ingest batches no longer starts a refresh per batch.

### Fixed

- Fixed the panel dropping a refresh notification that arrived as the previous refresh was finishing, which left caches stale until the next ingest batch.
- Fixed the panel dropping its collector attach during a cache refresh, which stopped `/api/infer` and `/api/cache/*` from answering until the panel restarted.
- Fixed `/api/infer` reading one row per event into memory on every page load; it now returns counts aggregated in DuckDB.

[Unreleased]: https://gitlab.techtailors.net/slopkit/analytics/-/commits/main
