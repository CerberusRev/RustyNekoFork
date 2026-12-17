# AGENTS.md — AI Agent Handoff Guide

This document describes the architecture, conventions, and key invariants of
**RustyNeko** so any AI agent (or developer) can pick up work immediately and
safely.

---

## 1. Context & Scope

**RustyNeko** is the native Rust port of the **HakuNeko** manga manager and
downloader.

- **Active Rust codebase**: Located in the Cargo workspace (`Cargo.toml` →
  `native/Cargo.toml`, crate `rustyneko`, Rust 2021). Legacy Electron/Polymer
  files (`src/`, `package.json`, `build-*.js`, `res/`, `assets/`, `redist/`)
  have been removed from the repository.
- **Strict scope**: **Manga only** (no anime connectors).
- **Supported native connectors** (26 verified manga sources):
  - **Bespoke (7)**: **WeebCentral** (primary source, HTML + HTMX), **MangaDex** (v5 API + `@Home`), **MangaPill** (`mangapill.rs`), **MangaDot** (`mangadot.rs`), **Flame Comics** (`flamecomics.rs`), **Atsu** (`atsu.rs`), **MangaKatana** (`mangakatana.rs`).
  - **WordPress MangaStream (`mangastream.rs`, 5)**: **Rackus**, **ThunderScans**, **LELManga**, **SushiScans**, **KomikStation**.
  - **WordPress Madara (`madara.rs`, 9)**: **LHTranslation**, **ManhuaHot**, **MangaSushi**, **AquaManga**, **LilyManga**, **GDScans**, **MangaEclipse**, **MangaOwl**, **TarotScans**.
  - **Guya JSON API (`guya.rs`, 2)**: **DankeFursLesen** (`danke.moe`), **Hachirumi** (`hachirumi.com`).
  - **PizzaReader JSON API (`pizzareader.rs`, 3)**: **HniScanTrad** (`hni-scantrad.net`), **FMTeam** (`fmteam.fr`), **LupiTeam** (`lupiteam.net`).
- **Mihon / Tachiyomi compatibility** (`mihon.rs`): Pure-Rust `.tachibk` /
  `.proto.gz` backup import mapped to native RustyNeko providers (no JVM or
  Android APK execution).

---

## 2. Execution Modes

The single `rustyneko` binary exposes multiple modes via `clap`
(`native/src/main.rs`):

| Mode | Command | Cargo Feature | Description |
| :--- | :--- | :--- | :--- |
| **Desktop GUI** | `cargo run -p rustyneko -- ui` | `gui` (default) | Native `eframe` / `egui` 0.29 UI (library, search, discovery, CBZ downloads, built-in reader, themes). |
| **Direct CBZ Reader** | `cargo run -p rustyneko -- read <path.cbz>` | `gui` (default) | Opens a `.cbz` archive or chapter directory directly in the lightweight `egui` reader. |
| **Headless Server** | `cargo run --no-default-features -p rustyneko -- headless --bind 127.0.0.1:8765` | none (`--no-default-features`) | `axum` HTTP server + periodic scheduler + embedded web dashboard and JSON API. |
| **CLI** | `search`, `chapters`, `download [--cbz]`, `import-tachibk` | none | Terminal commands supporting `--provider <id>` for any of the 26 registered providers (`rustyneko search --help` lists all choices). |

---

## 3. Operating RustyNeko from an agent

An agent with terminal access can use the native CLI to search sources, list
chapters, or download a chapter to a chosen directory. Run `rustyneko --help` or
`rustyneko <command> --help` for parameters and provider options.
With `download --cbz`, the CLI stages only the requested chapter's pages
and publishes the verified archive beside the output directory.

An HTTP client can control the headless service started from the binary or
with Docker. Use the JSON responses for agent workflows.

| Request | Purpose |
| --- | --- |
| `GET /api/health` | Read health and active settings. The `connector` field lists the supported connectors; it is not the active selection. |
| `GET /api/settings`, `PUT /api/settings` | Read or update persisted runtime settings such as automatic downloads, CBZ export, MangaDex chapter language, and connector delays |
| `GET /api/search?q=One%20Piece&provider=weebcentral` | Search a connector by title |
| `GET /api/bookmarks` | List followed series |
| `POST /api/bookmarks` | Follow a series with JSON fields `title`, `url`, and `provider` |
| `PUT /api/bookmarks/:provider/:id/destination` | Set or clear a series destination (`{"destination": "/path"}` or `{"destination": null}`) |
| `GET /api/destinations`, `POST /api/destinations` | List allowed download destinations / register an existing folder (`{"path": "/path"}`) |
| `POST /api/bookmarks/import`, `POST /api/bookmarks/import-rustyneko` | Import a HakuNeko `hakuneko.bookmarks` file or a RustyNeko `bookmarks.json` |
| `POST /api/bookmarks/import-tachibk` | Import a Mihon `.tachibk` backup |
| `GET /api/covers/:provider/:id` | Fetch a cached cover image |
| `DELETE /api/bookmarks/:provider/:id` | Remove a followed series by provider and series ID |
| `PUT /api/settings/scheduler` | Persist the check interval (`{"poll_interval_seconds": N}`; `0` disables, otherwise 60 s to one year) |
| `POST /api/check`, `GET /api/check/progress` | Check followed titles and poll the running check. The optional JSON field `download` overrides the server setting for this run. Add `"bookmark":{"provider":"weebcentral","id":"<series-id>"}` to check one followed series. |
| `GET /api/downloads` | List chapter downloads in progress with page progress |
| `GET /api/downloads/history` | List the last 20 completed chapter downloads |
| `GET /api/activity` | Read recent check and download activity |
| `GET /api/library` | List downloaded CBZ archives under the default download directory |
| `GET /api/library/pages`, `GET /api/library/page` | Inspect an archive's pages using the series and chapter filenames |
| `POST /api/auth/logout` | Clear the authentication cookie |

A check starts asynchronously with HTTP 202. A targeted check returns 404
if the series is absent. A conflicting request returns 409 when either check
targets a single series. Match `check_id` when polling progress for a specific
run. The dashboard's per-series refresh button uses this same API.

Set `RUSTYNEKO_AUTH_TOKEN` (or `RUSTYNEKO_AUTH_TOKEN_FILE` for Docker secrets)
to require authentication on the dashboard and every route above. Accepted
forms: `Authorization: Bearer <token>`, `X-Auth-Token`, the `rustyneko_token`
cookie, or a `?token=<token>` link; when no valid cookie is present, opening
the link exchanges the token for an `HttpOnly; SameSite=Strict` cookie and
redirects to the same URL without it. With an existing cookie, the page is
served directly and the token can remain in the URL. Without a token the API is
open, so only bind it to loopback; the server prints a warning when bound
elsewhere.

`GET /api/library` only scans `RUSTYNEKO_DOWNLOAD_DIR`. Archives stored in
per-manga destinations are not listed yet.

The server accepts only loopback `Host` values by default; add a reverse-proxy
hostname with `RUSTYNEKO_ALLOWED_HOSTS` (comma-separated). Mutating routes
require `Content-Type: application/json` (or a binary type for `.tachibk`
imports) so a cross-site form cannot drive them. Set
`RUSTYNEKO_COOKIE_SECURE=true` when the dashboard is served over HTTPS.
`GET /healthz` is public and intended for container health checks.

See the [Docker guide](docs/DOCKER.md) for deployment and API access.

---

## 4. Rust Source Map (`native/src/`)

| File | Responsibility |
| :--- | :--- |
| `main.rs` | CLI entrypoint (`clap`), `reqwest` client setup, dispatches `ui`, `read`, `headless`, `search`, `chapters`, `download`, `import-tachibk`. |
| `provider.rs` | Registry of built-in sources, shared operation dispatch and HTTPS validation. Defines homepage search, cover policy, pacing, desktop preference keys and headless settings keys. |
| `search.rs` | `SearchHit` conversions and desktop HTTP error handling for shared provider search. |
| `chapters.rs` | Validated series and chapter listing, shared IDs, dates and MangaDex metadata. |
| `pages.rs` | Validated chapter references, page URL resolution and transfer options for the CLI and desktop. |
| `connector.rs` | Side-effect-free HTML parsers (`scraper`) for **WeebCentral** (`parse_search_results`, `parse_homepage_results`, `parse_chapters`, `parse_image_urls`), anti-bot interstitial detection (`validate_site_response`), magic-byte image extension detection (`image_extension_from_content`). |
| `mangadex.rs` | MangaDex v5 API client (`search`, `list_chapters`, `chapter_pages` via `@Home`), `429 Retry-After` handling, strict `@Home` host validation (`uploads.mangadex.org`, `*.mangadex.network`), scanlation group preservation. |
| `mangapill.rs` | **MangaPill** HTML connector (`search`, `list_chapters`, `page_urls`), off-site redirect blocking, anti-bot detection. |
| `flamecomics.rs` | Flame Comics Next.js homepage and catalog data, release dates and numerically indexed CDN pages. |
| `atsu.rs` | Atsu title search, chapter editions and static CDN page manifests. Its media requests use a descriptive RustyNeko User-Agent. |
| `mangadot.rs` | **MangaDot** connector (`search`, `list_chapters`, `page_urls`), URL validation and chapter parsing. |
| `mangakatana.rs` | **MangaKatana** HTML connector (`search` including exact-match series redirects, `chapters` with update dates, static `thzq` array page extraction with zero JS execution and `coming_soon.jpg` placeholder filtering). |
| `mangastream.rs` | Reusable config-driven **WordPress MangaStream** HTML template engine (`Rackus`, `ThunderScans`, `LELManga`, `SushiScans`, `KomikStation`), supporting `/?s=` and list-mode search, locked-chapter skipping, static images, `<noscript>` fallback, and static `ts_reader.run` JSON (no JS execution). |
| `madara.rs` | Reusable config-driven **WordPress Madara** template engine (`LHTranslation`, `ManhuaHot`, `MangaSushi`, `AquaManga`, `LilyManga`, `GDScans`, `MangaEclipse`, `MangaOwl`, `TarotScans`), supporting `/?s=&post_type=wp-manga` search, HTML / AJAX v2 / AJAX v1 chapter lists, `?style=list` single-pager handling, strict HTTPS/host validation, and anti-bot stops. |
| `guya.rs` | Reusable config-driven **Guya / Cubari** pure-JSON REST template engine (`DankeFursLesen`, `Hachirumi`) supporting catalog search, homepage browsing, chapter release dates, preferred scanlation group selection, and strict `/media/` path validation. |
| `pizzareader.rs` | Reusable config-driven **PizzaReader** pure-JSON REST template engine (`HniScanTrad`, `FMTeam`, `LupiTeam`) supporting catalog search, homepage browsing, hidden/licensed chapter filtering, and strict HTTPS image validation. |
| `archive.rs` | Atomic `.cbz` creation (`publish_cbz` via temporary file + `validate_generated_pages`, `ComicInfo.xml` generation), Windows/POSIX path sanitization (`safe_path_component`), existing download detection (RustyNeko + legacy HakuNeko `Series/Chapter X.cbz` layout). |
| `downloader.rs` | Shared sequential page downloader for the CLI and desktop, with per-page pacing, transient HTTP retries, and HTML/empty-page validation. JPEG XL pages are converted to WebP when decoding succeeds. |
| `media.rs` | Image format policy shared by downloader, reader, PDF export and headless page serving: decodable/transcodable extension lists, `jxl-oxide` decoder registration, `transcode_page` (lossless WebP, 40 MP limit). |
| `anilist.rs` | AniList connection: token-first credentials in `anilist.json`, implicit-grant token capture, authorization-code flow, `state` check on callbacks, loopback listener, `ShellExecuteW` URL opening. *(Gated by `#[cfg(feature = "gui")]`)* |
| `logger.rs` | Optional file logging (`RUSTYNEKO_LOG_ENABLED`), size-capped log rotation. |
| `test_support.rs` | Unit-test only: isolated data/config root under `%TEMP%\rustyneko-tests-<pid>` so tests never touch the real bookmarks, preferences or theme. |
| `locale.rs` | French/English UI strings and localized formatting helpers. |
| `bookmark_import.rs` | Legacy `hakuneko.bookmarks` JSON import (10 MiB / 10,000-entry limits, deduplication, unsupported connector reporting). |
| `mihon.rs` | Pure-Rust Protobuf wire decoder for `.tachibk` (`.proto.gz`) backup import. |
| `reader.rs` | Native reader state (`ReaderState` for folders and `.cbz` with current-page memory cache, `Contain`/`Width`/`Original` fit modes), on-demand JPEG XL transcoding, and reading progress persistence (`ProgressStore`). *(Gated by `#[cfg(feature = "gui")]`)* |
| `theme.rs` | 13 presets and a custom palette persisted in `theme.json`. RustyNeko is the default preset. *(Gated by `#[cfg(feature = "gui")]`)* |
| `storage.rs` | Resolves the system data and configuration roots together, selects portable `userdata`, and copies profile files during fallback. |
| `gui.rs` | Native `eframe`/`egui` desktop app: UI state, request workers, chapter/discovery caches, notifications, library/search/settings/reader views. *(Gated by `#[cfg(feature = "gui")]`)* |
| `headless.rs` | Headless `axum` server and the HTTP routes above. Owns runtime settings, the scheduler, downloads, the CBZ library, and optional token authentication. |
| `headless.html` | Embedded web dashboard for library, search, activity, and administration. |

---

## 5. Storage, Configuration & Deployment

- **Desktop GUI**:
  - Bookmarks, discovery caches, notifications, and reading progress live under `data_local_dir()/RustyNeko`. `new-chapters.json` keeps the 20 latest released chapters as a history (including downloaded ones), while `pending-chapters.json` tracks undownloaded notifications used by the bell and automatic downloads. Preferences and themes live under `config_dir()/RustyNeko`.
  - AniList credentials and access token live in `config_dir()/RustyNeko/anilist.json`. The default OAuth redirect URL is `http://localhost:53682/anilist/callback` (register it in the AniList developer application); the AniList `auth pin` URL can be used with the manual code/token field instead.
  - An existing `userdata` folder next to the executable is the portable profile for both data and configuration. If either system root is unwritable, RustyNeko uses a writable `userdata` folder and copies known profile files into it without replacing existing copies. A custom bookmarks path remains in effect.
  - English is used until a language is selected. Automatic checks run every 60 minutes by default. Automatic downloads are opt-in. The Linux desktop uses `notify-send` to deliver notifications.
  - Downloads are organized per series: `<download_dir>/<Series>/<Chapter>.cbz` (or `<Chapter>/` folder when CBZ export is disabled).
- **Headless service and Docker**:
  - `RUSTYNEKO_*` environment variables:
    - `RUSTYNEKO_DATA_DIR` (explicit server profile root, `/config` in the container, takes precedence over system and portable storage)
    - `RUSTYNEKO_DOWNLOAD_DIR` (container default `/downloads` on Linux; the platform download folder under `RustyNeko/` elsewhere)
    - `RUSTYNEKO_DESTINATION_ROOTS` (extra absolute download roots inside the container, separated by the platform path separator)
    - `RUSTYNEKO_POLL_SECONDS` (`21600` in `Dockerfile`, `docker-compose.yml` and `HeadlessConfig::from_env`; `0` disables the scheduler, otherwise `60` to `31536000` seconds)
    - `RUSTYNEKO_AUTO_DOWNLOAD` (defaults to `false`)
    - `RUSTYNEKO_EXPORT_CBZ` (`true`/`false`)
    - `RUSTYNEKO_STAGING_DIR` (temporary chapter pages, defaults to `<download_dir>/.staging`)
    - `RUSTYNEKO_REQUEST_DELAY_MS` (optional legacy base delay for every connector without a dedicated value; unset keeps the per-connector defaults, and the generic request delay falls back to `1200`)
    - `RUSTYNEKO_<PROVIDER_ID>_DELAY_MS` for each registered provider (per-connector overrides; defaults match the desktop preferences: 2,500 ms for WeebCentral, 1,600 ms for MangaDex, 1,200 ms for MangaPill and MangaDot, and 1,500 ms for all other connectors. Empty falls back to the base delay or these defaults.)
    - `RUSTYNEKO_AUTH_TOKEN` (optional shared secret; when unset the API is open and should stay on loopback)
    - `RUSTYNEKO_AUTH_TOKEN_FILE` (read the token from a Docker secret; takes precedence over `RUSTYNEKO_AUTH_TOKEN`)
    - `RUSTYNEKO_ALLOWED_HOSTS` (extra comma-separated `Host` values for a reverse proxy)
    - `RUSTYNEKO_COOKIE_SECURE` (`true` adds the `Secure` flag when served over TLS)
    - `RUSTYNEKO_MANGADEX_LANG` (MangaDex chapter language, default `en`; `all` or an empty value includes every language)
    - `RUSTYNEKO_LOG_ENABLED` (`true`/`false`, file logging)
    - `RUSTYNEKO_NAMING_TEMPLATE` (optional download path, e.g. `{series}/Chapitre {number}`; `{number}` extracts the chapter number from its title)
  - Runtime preferences saved in `settings.json` and the interval in `scheduler.json` take precedence over their environment defaults.
  - The headless server checks that the data directory, the download directory and (with CBZ export) the staging directory are writable before binding its port, and exits with `chown`/`PUID`/`PGID` instructions when a bind mount is root-owned or read-only.
  - Containerization: `Dockerfile` (multi-stage pinned `rust:1-bookworm` → `debian:bookworm-slim`, non-root user `10001:10001`, `/healthz` healthcheck), hardened `docker-compose.yml` (`read_only`, `cap_drop: ALL`, `no-new-privileges`, tmpfs `/tmp`), guide in `docs/DOCKER.md`.

---

## 6. Mandatory Rules & Invariants

1. **No anti-bot / CAPTCHA bypassing**: If a site returns an interstitial (Cloudflare, "Verify you are human", etc.), the request **must stop cleanly** with a clear error (`validate_site_response` / `validate_response`).
2. **Request pacing**. The shared request defaults are 2,500 ms for WeebCentral,
   1,600 ms for MangaDex, 1,200 ms for MangaPill and MangaDot, and 1,500 ms for
   Flame Comics, Atsu, and all MangaStream, Madara, Guya, and PizzaReader connectors. The headless
   service floors its per-connector delays at 1,600 ms for MangaDex and 900 ms for all other connectors.
   The desktop's WeebCentral chapter delay and MangaDex page delay can be zero.
   Desktop WeebCentral page transfers have no added delay, while desktop
   MangaDex `@Home` pages default to 500 ms. CLI WeebCentral pages use 1,200 ms,
   and CLI MangaDex pages use 1,600 ms. CLI and desktop page transfers use the
   shared retry logic for HTTP 429 and transient gateway failures. Headless
   chapter page transfers pace independently of the request gate.
3. **URL and path safety**:
   - Accept `https://` only and strictly validate allowed hosts per connector (`Provider::from_series_url`, `ensure_at_home_host`).
   - Always sanitize series/chapter names via `archive::safe_path_component` before touching disk.
   - In the headless CBZ API (`headless.rs`), `resolve_cbz_path` rejects `.`, `..`, `/`, `\`, and non-`.cbz` filenames to prevent path traversal outside `download_dir`.
   - The headless server accepts loopback `Host` values plus `RUSTYNEKO_ALLOWED_HOSTS`, requires JSON/binary content types on mutating routes, and caps chapter pages (`MAX_PAGE_DOWNLOAD_BYTES`, `MAX_PAGES_PER_CHAPTER`) while rejecting non-HTTPS/private image hosts.
4. **Cover policy**. Dashboard search can show validated HTTPS cover URLs
   without credentials. The bookmark cover proxy only fetches from the
   registered hosts and paths, with redirects disabled. MangaDex artwork is
   excluded from both web paths. The desktop retains its local cover cache
   and AniList fallback.
5. **File publication**. Build a CBZ as a temporary sibling of the final archive,
   validate the generated pages, then publish it with `persist`. The headless
   server writes JSON through a synced temporary sibling. Desktop bookmarks,
   preferences, and caches use `theme::write_config_file`, which also provides a
   direct-write fallback if temporary publication fails.
6. **Decodable pages**. `media.rs` converts supported JPEG XL pages to lossless
   WebP. The downloaders retain the original page if conversion fails. Keep
   format lists aligned with the capabilities in `media.rs`.

---

## 7. Verification Commands

Run before any validation or commit (aligned with `.github/workflows/rust-native.yml`):

```powershell
# Formatting
cargo fmt --all -- --check

# Linting (desktop and headless)
cargo clippy --locked --all-targets -p rustyneko -- -D warnings
cargo clippy --locked --all-targets --no-default-features -p rustyneko -- -D warnings

# Desktop unit tests and build
cargo test --locked -p rustyneko

# Headless tests and build (no GUI dependencies)
cargo test --locked -p rustyneko --no-default-features
cargo check --locked --no-default-features -p rustyneko
```

`#[ignore]` tests exist for live WeebCentral and Flame Comics verification (run manually only when needed).

Unit tests redirect every default data and configuration path to
`%TEMP%\rustyneko-tests-<pid>` (`test_support.rs`). Do not point test-created
`App` instances back at the real profile: `App::new()` persists bookmarks while
it initialises, and doing so once wiped a developer's favorites.

### Disk usage

Cargo keeps one artifact directory per compiled unit
(`target/<profile>/build/<crate>/<hash>/out`) and never removes old hashes.
Repeatedly running the full matrix (GUI and headless `clippy`, `test`,
`check`, with and without `gui`) can grow `target/debug` past 10 GB. The dev
profile in `Cargo.toml` keeps debug info to line tables for this crate and
disables it for dependencies to limit growth. Reclaim the space with:

```powershell
cargo clean --profile dev
```

---

## 8. Adding a New Manga Connector

1. Implement `provider::Source` in `native/src/<source>.rs` and declare that
   module in `main.rs`. Validate series and chapter IDs, normalize search
   results to `SearchHit` and chapter listings to `RemoteChapter`, and keep
   parser fixtures offline. Stop at verification interstitials.
2. Add one entry in `providers!` in `native/src/provider.rs` with the stable
   ID, saved alias, host, settings field names, pacing, cover policy and any
   homepage-search support. The registry drives search choices and delay
   controls for the desktop and dashboard, CLI choices and health metadata.
3. Preserve chapter order, release dates and available credits. Resolve
   pages from validated chapter references and keep page transfer and
   archive handling in the shared callers.
4. Extend `bookmark_import.rs` or `mihon.rs` if the source has nonstandard
   import aliases or paths. Use `fixture_provider.rs` as an offline example
   of how the same registration reaches the desktop, CLI and headless API.

---

## 9. Known Technical Debt

- **Desktop module size**: `gui.rs` contains UI state, rendering, and worker
  dispatch. Keep behavior covered as those responsibilities are extracted.
