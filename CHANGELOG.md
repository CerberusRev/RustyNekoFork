# RustyNekoFork changelog

## Unreleased

Changes relative to [the upstream base](https://github.com/Arlangue/RustyNeko/commit/1c6900028d1bf1dda531825a2e55c4094e4e0d94).

### Providers and bookmarks

- Added Flame Comics homepage browsing, catalog title search, covers, chapter dates and ordered pages across desktop, CLI and headless modes.

- Centralized the four existing provider registrations, CLI choices, desktop filters, dashboard options and import origins. WeebCentral remains the default.
- Added a nullable `series_id` to each entry returned by `GET /api/bookmarks`. The dashboard uses the server-validated ID. Saved bookmarks retain the existing format, canonical IDs and legacy aliases.
- Moved search dispatch for all four sources into one Rust method. The desktop, CLI and dashboard share results and retain their own presentation and pacing.
- Centralized chapter listing and page resolution. Each frontend now uses a single download path for the four sources. The headless server checks the chapter ID against the source URL before staging.
- Added offline coverage for chapter ordering, dates, gzip responses, source-specific pacing, MangaDex credits, progress events and failed CBZ replacement.
- Added regression tests for registry consistency, dashboard entries and saved bookmark compatibility.

### Builds

- Kept automatic builds on qualifying pushes to main. Publishing the rolling release and multi-architecture container now requires a manual run on main with publication selected.
- Distinguished upstream downloads from fork artifacts in the build and deployment guides.
