# RustyNekoFork development handoff

**Phase 1 is in progress.** Resume [PR #1](https://github.com/CerberusRev/RustyNekoFork/pull/1) against the fork. Verify hosted checks before merging. The feature branch separates automatic main builds from opt-in release publication. The old workflow on main still has automatic publication until the change lands.

## Recover the exact working state

| Item | Last verified state before this documentation commit |
| --- | --- |
| Working repository | [CerberusRev/RustyNekoFork](https://github.com/CerberusRev/RustyNekoFork) |
| Fork base | [main at 1c69000](https://github.com/CerberusRev/RustyNekoFork/commit/1c6900028d1bf1dda531825a2e55c4094e4e0d94) |
| Working branch | [refactor/provider-registry](https://github.com/CerberusRev/RustyNekoFork/tree/refactor/provider-registry) |
| Provider code | [c03bce9](https://github.com/CerberusRev/RustyNekoFork/commit/c03bce98cfe217a6e9afed28f6100011dcbd5666) |
| Integration | Draft [PR #1](https://github.com/CerberusRev/RustyNekoFork/pull/1) targets the fork. No merge performed. |
| Original project | [Arlangue/RustyNeko](https://github.com/Arlangue/RustyNeko). Fetched as `upstream` locally. Both main branches matched at `1c69000` during setup. |

Use GitHub as the durable record. If a checkout exists, inspect it first. Preserve uncommitted work. For a fresh checkout use the following command.

```sh
git clone --branch refactor/provider-registry https://github.com/CerberusRev/RustyNekoFork.git
cd RustyNekoFork
```

Run these in the repository root. If the branch has since merged, inspect the fork’s current main and PR history before resuming.

```sh
git status -sb
git remote -v
git fetch origin
git log -5 --oneline --decorate
git diff --stat origin/main...origin/refactor/provider-registry
git ls-remote origin refs/heads/main refs/heads/refactor/provider-registry
```

Read [AGENTS.md](../AGENTS.md) for project invariants, [the workflow](../.github/workflows/rust-native.yml) for actual CI behavior and [the registry](../native/src/provider.rs) for the current implementation. A previous GitHub 403 was resolved by granting the connector access to this fork. The subsequent push succeeded.

## Direction and boundaries

Build on RustyNeko. Keep the separate Slint rewrite paused and retain the RustyNeko name for now. Prioritize manga website coverage and low resource use on Windows handhelds. Preserve the native Rust and egui desktop app, CLI, CBZ reader, library, imports, asynchronous downloads, Linux headless service and Docker deployment. Keep headless operation available without GUI dependencies. Avoid mandatory background services, Electron, embedded Chromium and runtime Node.js or TypeScript dependencies. The existing web dashboard uses JavaScript.

## What changed in c03bce9

- `native/src/provider.rs` defines the four built-ins in `providers!`. It supplies stable IDs, saved aliases, display names, CLI choices, base URLs, default delays and iteration order. WeebCentral remains the default, followed by MangaDex, MangaPill and MangaDot. URL detection reuses provider-specific validators.
- `gui.rs` uses the registry for search and bookmark filters. `headless.rs` generates dashboard options, health metadata and provider lookups. `headless.html` reads validated series IDs from the server instead of parsing paths in JavaScript.
- `GET /api/bookmarks` adds a nullable `series_id` to each response entry. The saved bookmark format stays unchanged. Preserve the distinction between canonical route IDs and legacy deserialization aliases.
- `bookmark_import.rs` and `mihon.rs` share provider metadata. Preserve special cases such as MangaDex UUIDs and MangaDot numeric keys, the legacy connector name and both accepted hosts.
- Tests cover registry consistency, aliases, dashboard options and API versus persisted fields. Connector guidance in AGENTS.md was updated.

**Remaining limitation.** Registration covers metadata. Search, chapter listing, page retrieval, download orchestration and delay settings still contain provider-specific branches. No new websites were added. No converter has been built.

## Phase 1 checkpoint

- [0cca547](https://github.com/CerberusRev/RustyNekoFork/commit/0cca547) retains automatic build artifacts on qualifying main pushes. Both publication jobs require successful Windows and Linux checks and a manual main run with the publish input selected. Actionlint and local checks of both job conditions passed.
- [5fb67bc](https://github.com/CerberusRev/RustyNekoFork/commit/5fb67bc) adds [development instructions](../DEVELOPMENT.md), [roadmap](../ROADMAP.md) and [changelog](../CHANGELOG.md). The Docker image source label points to this fork. Upstream downloads are identified separately.
- Repeated the Rust checks below on Linux. Compose validation and Dockerfile lint passed. The local image for `5fb67bc` passed the workflow’s hardened dashboard and health checks plus token enforcement (401 without a token, success with it). The cloud build required a temporary BuildKit secret mount for Cargo to trust the host CA bundle during compilation. The repository Dockerfile contains no environment-specific certificate changes. Hosted Windows and Linux jobs remain unverified.

### Next actions

1. Check [fork Actions](https://github.com/CerberusRev/RustyNekoFork/actions). At PR creation GitHub listed zero workflows and no checks. Dispatch by file name returned 404 and the integration could not read repository Actions permissions (403). Verify the fork owner has enabled Actions. Check workflow policies if it remains unavailable.
2. Run **RustyNeko native checks** on **refactor/provider-registry**. Avoid dispatching the inherited workflow on main. From an authenticated shell use the commands below. Confirm the actual head SHA and capture the run URL, Windows and Linux results, including the container tests.
3. Once checks pass, review the diff, mark PR #1 ready and merge into **CerberusRev/RustyNekoFork main**. Verify the resulting main SHA and artifacts on the run page. Keep public distribution off unless a release is requested.
4. Start Phase 2 from the verified fork base. Test, commit and push completed milestones. Verify the remote SHA and refresh this file with remaining risks and the next action.

```sh
gh workflow list --all -R CerberusRev/RustyNekoFork
gh workflow run rust-native.yml -R CerberusRev/RustyNekoFork --ref refactor/provider-registry
gh run list -R CerberusRev/RustyNekoFork --branch refactor/provider-registry --limit 5
```

## Verification baseline

Linux checks at `c03bce9` passed with Rust 1.100.1. Desktop had **189 passed, 3 ignored**. Headless had **110 passed, 0 ignored**. Both Clippy configurations, formatting and headless check passed. The suites overlap. The ignored cases require live catalogs, a live chapter download or local Galaxias CBZ files. Windows, interactive UI behavior, live downloads, release artifacts and handheld performance remain unverified for this fork.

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

## Phase 2 implementation plan

Start with one small change that can be reviewed independently. Trace search in `native/src/main.rs`, `gui.rs` and `headless.rs`. Compare WeebCentral’s parsing helpers in `connector.rs` with `mangadex.rs`, `mangapill.rs` and `mangadot.rs`. Capture existing behavior in offline fixture tests, then move search dispatch behind one Rust interface used by all three callers. Keep UI formatting and HTTP response policy in the frontends.

Next, migrate metadata, chapter enumeration, cover handling, page resolution and downloads incrementally. Preserve per-source request pacing, retries, language selection, timestamps, chapter markers, cancellation and progress. Keep strict HTTPS and host validation, redirect and private-address protections, challenge detection, and MangaDex cover suppression on the web dashboard. Preserve validated temporary CBZ publication and existing library paths.

A useful completion test is to add a fixture-backed provider through a module and one registry entry, without editing three frontend dispatch tables. Verify existing IDs, defaults, old bookmarks, imports and both feature configurations after each step.

## Subsequent milestones

| Phase | Objective and evidence |
| --- | --- |
| 3. HaruNeko feasibility | Audit licensing, attribution, templates and site-specific scripts before reusing code. Count compatible families from a pinned revision. Prototype one native Rust template with fixtures. Evaluate development-time conversion only where behavior can be verified. |
| 4. Coverage | Grow from 4 to 10 verified sites first. Later targets of 25, 100, 250 and 500+ depend on feasibility. Track parser tests and dated live verification separately. |
| 5. Performance | Baseline a release build before optimization. Record commit, hardware, power mode, library size, cache state and polling settings. Measure repeated cold starts, idle RAM, CPU and GPU, and executable size. Provisional goals are under 1 second startup, 100 MB idle RAM, 0.5% idle CPU and 35 MB for Windows x64. These are targets, not measurements. |
| 6. User experience | Evaluate controller and touch navigation, portable storage, library management, queue controls, provider health, reader improvements and dark themes against existing features. |

At the next stopping point record the tested commit, branch, PR and Actions links, remaining risks and first task for the following session. Keep credentials and personal data out of repository documents.
