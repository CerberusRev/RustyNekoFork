# RustyNekoFork development handoff

**PRs #8, #9, and #10 are all merged into `main` (`32b5aa8`, 26 verified native sources across 7 bespoke connectors and 4 reusable engines), and the internal test build artifacts are published on Actions run `50086345853`.** The standalone Slint rewrite remains paused. [Phase 2 PR](https://github.com/CerberusRev/RustyNekoFork/pull/5) · [Atsu PR](https://github.com/CerberusRev/RustyNekoFork/pull/7) · [Phase 3 PR](https://github.com/CerberusRev/RustyNekoFork/pull/6) · [10-site PR](https://github.com/CerberusRev/RustyNekoFork/pull/8) · [25-site PR](https://github.com/CerberusRev/RustyNekoFork/pull/9) · [MangaKatana PR](https://github.com/CerberusRev/RustyNekoFork/pull/10)

## Recover the exact working state

| Item | Last verified state (26-source internal test build) |
| --- | --- |
| Working repository | [CerberusRev/RustyNekoFork](https://github.com/CerberusRev/RustyNekoFork) |
| Initial fork base | [upstream at 1c69000](https://github.com/CerberusRev/RustyNekoFork/commit/1c6900028d1bf1dda531825a2e55c4094e4e0d94) |
| Default branch (`main`) | [32b5aa8](https://github.com/CerberusRev/RustyNekoFork/commit/32b5aa8) ([main internal build run 50086345853](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50086345853)) |
| Active PR branch | None — `main` is clean and up to date with `origin/main` |
| Integration | PRs #1–#3 & #5: shared provider registry & metadata dispatch. PR #4: Flame Comics. PR #6: HaruNeko audit & prototype. PR #7: Atsu. PR #8: reusable `mangastream` & `madara` engines (10 sources) + Ally X baseline. PR #9: reusable `guya` & `pizzareader` engines (25 sources). PR #10: MangaKatana (26 built-in sources on `main`). |
| Original project | [Arlangue/RustyNeko](https://github.com/Arlangue/RustyNeko). Fetched as `upstream` locally. Both main branches matched at `1c69000` during setup. |

Use GitHub as the durable record. If a checkout exists, inspect it first. Preserve uncommitted work. For a fresh checkout use the following command.

```sh
git clone --branch main https://github.com/CerberusRev/RustyNekoFork.git
cd RustyNekoFork
```

Run these in the repository root. Read this handoff from the latest main branch.

```sh
git status -sb
git remote -v
git fetch origin
git log -5 --oneline --decorate
git diff --stat origin/main...HEAD
git ls-remote origin refs/heads/main
```

Read [AGENTS.md](../AGENTS.md) for project invariants, [the workflow](../.github/workflows/rust-native.yml) for actual CI behavior and [the registry](../native/src/provider.rs) for the current implementation. A previous GitHub 403 was resolved by granting the connector access to this fork. The subsequent push succeeded.

## Direction and boundaries

Build on RustyNeko. Keep the separate Slint rewrite paused and retain the RustyNeko name for now. Prioritize manga website coverage and low resource use on Windows handhelds. Preserve the native Rust and egui desktop app, CLI, CBZ reader, library, imports, asynchronous downloads, Linux headless service and Docker deployment. Keep headless operation available without GUI dependencies. Avoid mandatory background services, Electron, embedded Chromium and runtime Node.js or TypeScript dependencies. The existing web dashboard uses JavaScript.

## Provider registry and compatibility

- `native/src/provider.rs` defines the six built-ins in `providers!`. It supplies stable IDs, saved aliases, display names, CLI choices, base URLs, default delays and iteration order. WeebCentral remains the default, followed by MangaDex, MangaPill, MangaDot, Flame Comics and Atsu. URL detection reuses provider-specific validators.
- `gui.rs` uses the registry for search and bookmark filters. `headless.rs` generates dashboard options, health metadata and provider lookups. `headless.html` reads validated series IDs from the server instead of parsing paths in JavaScript.
- `GET /api/bookmarks` adds a nullable `series_id` to each response entry. The saved bookmark format stays unchanged. Preserve the distinction between canonical route IDs and legacy deserialization aliases.
- `bookmark_import.rs` and `mihon.rs` share provider metadata. Preserve special cases such as MangaDex UUIDs and MangaDot numeric keys, the legacy connector name and both accepted hosts.
- Tests cover registry consistency, aliases, dashboard options and API versus persisted fields. Connector guidance in AGENTS.md was updated.

The registry contains six sources. No TypeScript converter has been built.

## Phase 1 checkpoint

- [0cca547](https://github.com/CerberusRev/RustyNekoFork/commit/0cca547) retains automatic build artifacts on qualifying main pushes. Both publication jobs require successful Windows and Linux checks and a manual main run with the publish input selected. Actionlint and local checks of both job conditions passed.
- [5fb67bc](https://github.com/CerberusRev/RustyNekoFork/commit/5fb67bc) adds [development instructions](../DEVELOPMENT.md), [roadmap](../ROADMAP.md) and [changelog](../CHANGELOG.md). The Docker image source label points to this fork. Upstream downloads are identified separately.
- Repeated the Rust checks below on Linux. Compose validation and Dockerfile lint passed. The local image for `5fb67bc` passed the workflow’s hardened dashboard and health checks plus token enforcement (401 without a token, success with it). The cloud build required a temporary BuildKit secret mount for Cargo to trust the host CA bundle during compilation. The repository Dockerfile contains no environment-specific certificate changes.

### Hosted verification

- [The PR branch run](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49954328303) passed at `68626a2`. Windows desktop passed 189 tests with 3 ignored. Linux headless passed 110. The dashboard and token smoke checks passed.
- [The first main run](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49955119587) exposed an intermittent curl exit 23 under Bash pipefail. The dashboard matched before curl finished writing. The fix saves responses before running grep. It passed 20 local iterations and [branch CI](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49956225929).
- [The corrected main build](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49956956340) at `3b1c1f2` produced Windows x64, Linux desktop and headless x64, and Docker AMD64 artifacts. Publication was skipped. These are temporary Actions artifacts. See [development](../DEVELOPMENT.md) for rebuilding. The Windows executable is unsigned. The Windows and both Linux ZIPs passed SHA-256 and architecture checks. The Docker ZIP exceeded the local transfer limit. Its GitHub metadata matched the upload log digest, and the hosted container passed both smoke checks.

## Verification baseline

Linux checks at `c03bce9` passed with Rust 1.100.1. Desktop had **189 passed, 3 ignored**. Headless had **110 passed, 0 ignored**. Both Clippy configurations, formatting and headless check passed. The suites overlap. The ignored cases require live catalogs, a live chapter download or local Galaxias CBZ files. Interactive UI behavior, live downloads and handheld performance remain unverified.

Use stable Rust with Clippy and rustfmt. In the previous cloud workspace the checkout was at `/workspace/RustyNekoFork`. If the same toolchain cache exists, activate it in the current shell.

```sh
if [ -x /workspace/work/cargo/bin/cargo ]; then
  export CARGO_HOME=/workspace/work/cargo
  export RUSTUP_HOME=/workspace/work/rustup
  export PATH="$CARGO_HOME/bin:$PATH"
fi
rustc --version
cargo fmt --all -- --check
cargo clippy --locked --all-targets -p rustyneko -- -D warnings
cargo clippy --locked --all-targets --no-default-features -p rustyneko -- -D warnings
cargo test --locked -p rustyneko
cargo test --locked -p rustyneko --no-default-features
cargo check --locked --no-default-features -p rustyneko
git diff --check
```

Keep test profiles isolated. Desktop initialization can persist bookmarks. Never run tests against a real library or profile. Keep live tests opt-in and use temporary download destinations.

## Phase 2 checkpoint

- [PR #2](https://github.com/CerberusRev/RustyNekoFork/pull/2) merged as `b5fac3d`. [Search checks](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49958785081) passed. [search.rs](../native/src/search.rs) normalizes results. The frontends retain pacing and presentation.
- [PR #3](https://github.com/CerberusRev/RustyNekoFork/pull/3) merged as `ade8e41`. [PR checks](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49959750905) passed with 201 Windows desktop tests, 3 ignored and 119 Linux headless tests. Local Linux desktop and headless tests matched those counts. The [main build](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49960218394) holds the build artifacts.
- [chapters.rs](../native/src/chapters.rs) ties series IDs to validated URLs. Preserve chapter order, MangaDot addition dates, MangaDex language filtering, scanlation credits and the desktop readable-date fallback.
- [pages.rs](../native/src/pages.rs) validates chapter URLs, resolves images and supplies desktop and CLI transfer settings. The server checks chapter IDs before staging, enforces address and size restrictions, and tracks shutdown and progress. Keep its fetch protections intact.
- Offline tests cover HTML parsing, gzip, page order, source pacing, credits, progress, completion markers and preserving an existing CBZ after failure. No live provider or handheld verification was performed during this milestone.

### Flame Comics

[PR #4](https://github.com/CerberusRev/RustyNekoFork/pull/4) added [flamecomics.rs](../native/src/flamecomics.rs). [PR checks](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49962352593) and [main builds](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49963131243) passed. Local desktop tests had 206 passes and 4 ignored, headless had 124 passes and 1 ignored.

- The unsigned [Windows x64 artifact](https://github.com/CerberusRev/RustyNekoFork/actions/runs/49963131243/artifacts/17073873989) contains a 24,113,152-byte executable. Windows and both Linux ZIPs passed checksum and architecture checks. For Docker, the hosted smoke checks passed and the upload digest matched GitHub metadata. The Docker ZIP was not rehashed locally.

- Pasting `https://flamecomics.xyz/` into desktop or dashboard search selects FlameComics and combines Latest, Popular and Staff Picks. Title searches filter the comics in `/browse`. Keep the Next.js data and numeric page order covered by offline tests.
- The 2026-12-17 live test returned 27 unique homepage hits, 321 chapters for Omniscient Reader’s Viewpoint, 14 pages for chapter 319 and one verified WebP response. The catalog snapshot contained 155 comics and 13 novels. Page URL order matched the reader HTML on three sampled chapters. Full downloads and Ally X behavior remain untested.
- Run `cargo test --locked -p rustyneko --no-default-features live_flamecomics -- --ignored --nocapture` for a manual check. The cloud proxy required setting `RUSTYNEKO_TEST_CA_BUNDLE` to the trusted system CA bundle for this test only. Production TLS behavior is unchanged.
- The initial integration needed frontend edits for homepage recognition and pacing. PR #5 moves those rules into the provider registry.

### Provider metadata checkpoint

- [PR #5](https://github.com/CerberusRev/RustyNekoFork/pull/5) targets main from `refactor/provider-metadata`. The last tested application commit is [87bf4a9](https://github.com/CerberusRev/RustyNekoFork/commit/87bf4a9d95ff98dda92ebbc20b50680171eae645). Follow the [Windows and Linux workflow](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50035537810) for the hosted result.
- The registry dispatches search, chapters and pages to each source module. It also supplies homepage recognition, dashboard cover policy, CLI and desktop transfer pacing, and the desktop and dashboard delay controls. Existing saved preference keys, flat headless settings keys, environment variable precedence and first-page timing are preserved.
- The desktop continues to use local cover files and AniList fallback. The dashboard uses HTTPS previews without credentials and a provider-scoped proxy for bookmarked covers. MangaDex artwork is excluded from the dashboard. Tests cover allowed and blocked URLs, including Flame Comics CDN paths.
- The test-only fixture covers shared search, chapter and page dispatch, the CLI, desktop search and `GET /api/search`. The five production sources remain the only sources exposed in the CLI and dashboard selectors.
- Linux local verification with Rust 1.100.1 passed formatting, both Clippy configurations and the headless check and build. Desktop tests had 212 passes and 4 ignored. Headless tests had 129 passes and 1 ignored. Compose validation, Dockerfile lint and a loopback Chromium smoke test passed. The browser verified the settings round-trip and Flame Comics homepage selection with a mocked search response. Live downloads, Windows handheld behavior and performance remain unverified at this commit.

- PR #5 merged into `main` at `a92db79`. The main workflow passed on Windows and Linux, including the dashboard and token enforcement smoke checks. Windows desktop and both Linux ZIPs matched GitHub's SHA-256 digests and contained x86-64 executables. The Docker ZIP digest matched the upload log and artifact metadata. The 38,236,112-byte ZIP exceeded the local attachment transfer limit, so the Docker bytes were not rehashed locally. [Main build and artifacts](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50038024382)

## Phase 3 checkpoint

- The feasibility branch `research/haruneko-feasibility` pins HaruNeko at `835ca75` and records license provenance and the family inventory. The offline Rust prototype exercises default MangaStream catalog, chapter and reader markup with original fixtures. [Audit and prototype](HARUNEKO.md) · [PR #6](https://github.com/CerberusRev/RustyNekoFork/pull/6)
- The tested application commit is `65a68c7`. Formatting, both Clippy configurations and the headless check passed locally. Desktop tests had 214 passes and 4 ignored. Headless tests had 131 passes and 1 ignored. [Commit](https://github.com/CerberusRev/RustyNekoFork/commit/65a68c73a41f214d4f646cc81e619f97be514aa7) · [Hosted checks](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50040440020)
- The 2026-12-17 LianScans check verified 731 catalog titles, 16 chapters in order and reader image links after adding a `noscript` fallback. The published image proxy returned identical unavailable-thumbnail JPEGs for the three links sampled across chapters 1 and 16. The first original Imgbox URL also returned a placeholder. The site’s homepage confirms a site-wide image outage since July 24, 2026 and gives no restoration date. Keep LianScans at feasibility until a real chapter image transfer succeeds. This update passed 215 desktop and 132 headless tests locally. [Live check](HARUNEKO.md#lianscans-live-check-2026-12-17-utc) · [Operator notice](https://www.lianscans.com/)

- Atsu is the selected source after LianScans. Its public search, chapter list and reader manifest worked, while the initial Python probe hit HTTP 403 / Cloudflare 1010 on the image CDN. [PR #7](https://github.com/CerberusRev/RustyNekoFork/pull/7) (merged into `main` at `139f590`, commit `9196288`) resolved the CDN rejection by sending the app-identifying `RustyNeko` User-Agent (`RustyNeko/0.1.0`) and promoted the superseded prototype to the production provider in [atsu.rs](../native/src/atsu.rs) with offline fixtures in [native/fixtures/atsu](../native/fixtures/atsu). A live CLI smoke download verified all 17 AVIF pages of chapter 99 into a valid CBZ archive (AVIF pages require an AVIF-capable reader; the built-in desktop reader currently lacks AVIF decoding). [Atsu check](HARUNEKO.md#atsu-live-check-2026-12-17-utc)

- PR #6 was rebased onto `main` (`139f590`), dropping the superseded `native/src/atsu_prototype.rs` and duplicate `native/fixtures/atsu/*` files and updating [HARUNEKO.md](HARUNEKO.md) and this handoff. Both Windows desktop and Linux headless/container checks passed on `faf6570`. [PR #6 CI](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50059022288) · [main CI](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50056560296)

## Phase 4 PoC & Phase 5 Ally X baseline checkpoint

- **Merged base**: PR #6 merged into `main` at `4a55f40`. Work continues on branch `phase4/mangastream-madara-providers`.
- **Reusable template engines**:
  - Promoted `mangastream_prototype.rs` to [mangastream.rs](../native/src/mangastream.rs) (config-driven `SiteConfig` + `MangaStream<S>` `Source` adapter, `/?s=` search with covers, list-mode catalog support, configurable chapter selectors for locked-chapter skipping, static images, `<noscript>` fallback, and static `ts_reader.run` JSON parsing with zero JS execution).
  - Built [madara.rs](../native/src/madara.rs) (config-driven `SiteConfig` + `Madara<S>` `Source` adapter, `/?s=&post_type=wp-manga` search, `ChapterMode::Html` / `AjaxV2` / `AjaxV1`, `select#single-pager` -> `?style=list` fallback, strict HTTPS/host validation, and anti-bot stops).
  - Offline fixtures live in [native/fixtures/mangastream](../native/fixtures/mangastream) and [native/fixtures/madara](../native/fixtures/madara).
- **10 verified native sources (Phase 4 PoC milestone)**:
  - Live-verified 4 additional sources from pinned HaruNeko `835ca75c378c1ffb7230f098c2b65199e51c105b` via native CLI `search`, `chapters`, and full `download --cbz` on 2026-12-17 UTC: **Rackus** (`rackusreads.com`, 9 WebP pages / 3.27 MB CBZ), **ThunderScans** (`en-thunderscans.com`, 13 WebP pages / 2.33 MB CBZ), **LHTranslation** (`lhtranslation.net`, 27 JPEG pages / 28.46 MB CBZ), and **ManhuaHot** (`manhuahot.com`, 4 JPEG pages / 2.66 MB CBZ). Details in [HARUNEKO.md](HARUNEKO.md).
  - Local Windows verification with Rust 1.100.1 passed `cargo fmt --all -- --check`, both Clippy configurations (`-D warnings`), desktop tests (**226 passed, 0 failed, 4 ignored**), headless tests (**143 passed, 0 failed, 1 ignored**), and headless check.
- **AVIF decoding evaluation ([media.rs](../native/src/media.rs))**:
  - `zenavif` / `rav1d-safe`: rejected due to license incompatibility (`AGPL-3.0-only OR LicenseRef-Imazen-Commercial` vs RustyNeko's `Unlicense`).
  - `image` (`avif-native` / `dav1d`) and `avif-decode` 2.x (`aom-decode`): require C libraries (`libdav1d` / `libaom`) and native C/CMake/NASM build tooling not present in CI or `Dockerfile`.
  - `avif-decode` 3.0.0 (`BSD-3-Clause` + `rav1d` 1.1.0 `BSD-2-Clause` + `avif-parse` `MPL-2.0`): unconditionally enables `rav1d`'s default `asm` feature on `x86`/`x86_64`, requiring `nasm` at build time (and MSRV 1.98).
  - Direct `rav1d` (`default-features = false`): only exposes an `unsafe` C-FFI `dav1d_*` interface, requiring custom unsafe FFI + ISOBMFF/grid/alpha/YUV handling.
  - **Decision**: Keep `media.rs` pure-Rust, zero-C/NASM, and Unlicense-compatible for now; Atsu AVIF CBZ archives remain valid for external AVIF readers and headless browsers, and can be enabled once a permissive pure-Rust no-NASM AVIF decoder is available.
- **Phase 5 release baseline (ROG Xbox Ally X, measured 2026-12-17 before optimization)**:
  - **Hardware / environment**: ASUSTeK `ROG Xbox Ally X RC73XA`, AMD Ryzen AI Z2 Extreme (8C/16T), AMD Radeon 890M Graphics (driver `32.0.32029.2010`), 16 GB RAM, Windows 11 Home Single Language (Build 26300), Performance power scheme on battery (71%).
  - **Test conditions**: Release build (`cargo build --locked --release -p rustyneko`), isolated portable `userdata/` profile (0 bookmarks, empty cache, default 60-minute auto-check, auto-download off), 5 launches + 10 s settle + 20 s idle sampling.
  - **Executable size**: `24,475,136` bytes (**23.34 MiB / 24.48 MB**) — **passes** 35 MB target (+362 KB over the 5-source build while adding Atsu + MangaStream + Madara + 4 sites).
  - **Startup time** (`Process.Start` to `MainWindowHandle` + `WaitForInputIdle`, 5 runs): `[1879.6, 452.3, 452.6, 486.0, 435.8]` ms — **median 452.6 ms**, **avg 741.3 ms** (first cold OS load 1.88 s; warm OS cache launches ~0.45 s, **passes** <1 s target).
  - **Idle GPU**: **0.047% avg** (max 0.331%) — near zero.
  - **Idle CPU**: **0.572% total system** (9.155% single-core equiv, 3.766 CPU-s over 41.13 s across 16 logical threads) — slightly above the 0.5% target; primary Phase 5 optimization target (inspect `egui` repaint scheduling / background timer wakeups in `gui.rs`).
  - **Idle RAM**: **117.91 MiB avg Working Set** (max 124.64 MiB), **178.40 MiB avg Private Bytes** — slightly above the 100 MB target; secondary Phase 5 optimization target (inspect `wgpu`/`glow` dual-backend overhead and startup caches).

## Phase 4 25-site expansion checkpoint

- **Merged base**: PR #8 passed Windows desktop + Linux headless + Docker smoke CI (`runs/50072201571`, `runs/50071367881`) and merged into `main` at `81930b6`. Work continues on branch `phase4/coverage-25-sites`.
- **Four reusable pure-Rust template engines**:
  - [mangastream.rs](../native/src/mangastream.rs): Extended with `SearchStrategy::ListMode` (for sites where `/?s=` hits challenges while `/manga/?list` is public), sharded CDN suffix allowlisting, and preferring richer `<noscript>` / `ts_reader.run` page lists over single-page SSR previews (catching LELManga's 13-page layout).
  - [madara.rs](../native/src/madara.rs): Extended with sharded CDN suffix allowlisting and 6 additional live-verified Madara sites across `/manga/`, `/comic/`, and `/read-1/` prefixes (both `Html` and `AjaxV2` modes).
  - [guya.rs](../native/src/guya.rs): New config-driven pure-JSON Guya/Cubari engine (`/api/get_all_series`, `/api/series/<slug>`, `/media/manga/...`) with homepage browsing, preferred group selection, and offline fixtures in [native/fixtures/guya](../native/fixtures/guya).
  - [pizzareader.rs](../native/src/pizzareader.rs): New config-driven pure-JSON PizzaReader engine (`/api/comics`, `/api/comics/<slug>`, `/api/read/...`) with Laravel `0`/`1` boolean tolerance, hidden/licensed filtering, and offline fixtures in [native/fixtures/pizzareader](../native/fixtures/pizzareader).
- **25 verified native sources**: All 15 newly registered sources (`LELManga`, `SushiScans`, `KomikStation`, `MangaSushi`, `AquaManga`, `LilyManga`, `GDScans`, `MangaEclipse`, `MangaOwl`, `TarotScans`, `DankeFursLesen`, `Hachirumi`, `HniScanTrad`, `FMTeam`, `LupiTeam`) passed end-to-end live CLI `search`, `chapters`, and full `download --cbz` checks on 2026-12-17 UTC. `MagicalTranslators` (`mahoushoujobu.com`) timed out reading page bytes on two independent series and was excluded in favor of `TarotScans`. Full verification table in [HARUNEKO.md](HARUNEKO.md).

- **MangaKatana (26th verified native source, [PR #10](https://github.com/CerberusRev/RustyNekoFork/pull/10), merged at `32b5aa8`)**:
  - Implemented [mangakatana.rs](../native/src/mangakatana.rs) with offline fixtures in [native/fixtures/mangakatana](../native/fixtures/mangakatana): handles both `div#book_list` search cards and exact-match direct redirects to `/manga/<slug>`, table chapter listings with update dates, static `thzq` JS array parsing (zero JS execution, `*.mangakatana.com` HTTPS allowlist, `coming_soon.jpg` placeholder filtering), and anti-bot interstitial stops.
  - Live-verified 2026-12-17 UTC: multi-result search (`one piece`), single-result redirect (`shokugeki no sanji`), chapter listings (`one-piece.49`, `tomo-chan-wa-onnanoko.463`), multi-page extraction (`one-piece.49/c1201`, 18 pages on `i1.mangakatana.com`, note CDN throttles large scans to ~65 KB/s), and full CBZ download (`tomo-chan-wa-onnanoko.463/c953`, 192,553 bytes, valid JPEG).
  - PR #10 CI passed on Windows desktop (`233 passed, 0 failed, 4 ignored`) and Linux headless (`150 passed, 0 failed, 1 ignored`) + Docker smoke checks ([run 50085440676](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50085440676), [run 50085535626](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50085535626)).

## Internal test build (`main` at `32b5aa8`, 26 sources)

Public GitHub Releases and GHCR publication remain skipped (`workflow_dispatch` with `publish: true` is required). Internal test artifacts for `32b5aa8` are available in [Actions run 50086345853](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50086345853):

- **Hosted Actions artifacts**:
  - `rustyneko-windows-x86_64` (unsigned, artifact [`17133020419`](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50086345853/artifacts/17133020419), 10,230,988 bytes zipped, `sha256:9b65beff6e6c94d01b175b226dd678c3ae67a73bc1f8b37442cfbb828f9dbb6d`)
  - `rustyneko-linux-x86_64` (artifact [`17132127605`](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50086345853/artifacts/17132127605), 10,734,890 bytes zipped, `sha256:8db9a9fa8beafadb13b04e4ce923b3592bde34d514c0cfc4027da53b19046c34`)
  - `rustyneko-headless-linux-x86_64` (artifact [`17133320854`](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50086345853/artifacts/17133320854), 4,931,942 bytes zipped, `sha256:2b870c1f4c02968ca29617a1c070119bc1947f3ffb4c227e179612096006648c`)
  - `rustyneko-docker-linux-amd64` (artifact [`17133375286`](https://github.com/CerberusRev/RustyNekoFork/actions/runs/50086345853/artifacts/17133375286), 38,469,665 bytes zipped, `sha256:e659ad09f7beb78443da57c41900363c90e7741aa106592264eeef5e51d1cd22`)
- **Local Ally X release build**:
  - `target/release/rustyneko.exe` — `25,135,616` bytes (**23.97 MiB / 25.14 MB**, well under the 35 MB target with all 26 sources), SHA-256 `515CD1F1A4E7C67DEC40987DB8D18415A19FA8BB343F6BCF7C992FAEBC675DC6`.

### Next session (choose next site/family or Phase 6 handheld UX)

- **Remaining risks**:
  - LianScans (upstream image-host outage) and MagicalTranslators (repeated image-body timeouts) remain excluded.
  - Atsu serves AVIF pages (valid CBZ for external viewers and browsers; built-in desktop reader AVIF decoding remains deferred until a permissive pure-Rust no-NASM decoder is available).
  - MangaKatana's image CDN (`i1.mangakatana.com`) throttles large ~1 MB scans to ~65 KB/s upstream.
  - Phase 5 micro-optimization (idle CPU 0.572%, idle RAM 117.9 MiB working set) is intentionally deprioritized in favor of site coverage and user-facing features while memory stays stable.
- **First task next session**:
  1. Let the user pick the next site(s) or template family from the live-probed challenge-free English/multilingual shortlist (from pinned HaruNeko `835ca75`):
     - **Template families**: `MangaNel` (**MangaKakalot** `mangakakalot.gg`, **Manganato** `manganato.gg`, **MangaBat** `mangabats.com`), `KeyoAppV2` (**Asmodeus Scans**, **GenzToon**, **Mist Scans**, **Timeless Toons**), `MangaPeakBase` (**MangaTaro**, **Rolia Scan**), `EzMangaBase` (**EZManga**, **MagusManga**), `NiaddBase` (**Novel Cool EN**, **Niadd EN**), `FoolSlide` (**DeathTollScans**, **SeinagiFansub EN**).
     - **Popular standalones**: **TCB Scans** (`tcbonepiecechapters.com`), **Dynasty Reader** (`dynasty-scans.com`), **MangaGeko** (`www.mgeko.cc`), **MangaDemon** (`demonicscans.org`), **MangaFire** (`mangafire.to`, needs VRF/descrambling feasibility check), **MangaBall** (`mangaball.net`), **ManhwaBuddy** (`manhwabuddy.com`), **VyManga** (`mangavyvy.com`), **Vortex Scans** (`vortexscans.org`).
     - **Quick `madara.rs` additions**: **Kissmanga (.in)** (`kissmanga.in`, already live-verified earlier), **ZinManga (.net)** (`www.zinmanga.net`), **Fastest Manga** (`www.fastestmanga.com`), **ArthurScan** (`arthurscan.xyz`, PT).
  2. Live-verify selected candidates end-to-end (`search`, `chapters`, `download --cbz`) before registering with offline fixtures, or pivot to Phase 6 handheld UX (controller/touch navigation, library/queue controls, source health).

## Subsequent milestones

| Phase | Objective and evidence |
| --- | --- |
| 3. HaruNeko feasibility | Audit licensing, attribution, templates and site-specific scripts before reusing code. Count compatible families from a pinned revision. Prototype one native Rust template with fixtures. Evaluate development-time conversion only where behavior can be verified. |
| 4. Coverage | Grow from 6 to 10 verified sites first. Later targets of 25, 100, 250 and 500+ depend on feasibility. Track parser tests and dated live verification separately. |
| 5. Performance | Baseline a release build before optimization. Record commit, hardware, power mode, library size, cache state and polling settings. Measure repeated cold starts, idle RAM, CPU and GPU, and executable size. Provisional goals are under 1 second startup, 100 MB idle RAM, 0.5% idle CPU and 35 MB for Windows x64. These are targets, not measurements. |
| 6. User experience | Evaluate controller and touch navigation, portable storage, library management, queue controls, provider health, reader improvements and dark themes against existing features. |

At the next stopping point record the tested commit, branch, PR and Actions links, remaining risks and first task for the following session. Keep credentials and personal data out of repository documents.
