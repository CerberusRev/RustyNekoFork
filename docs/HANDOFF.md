# RustyNekoFork development handoff

**Start with Phase 1.** Verify the fork’s GitHub Actions setup on the feature branch before merging. The inherited workflow can publish release assets and a container from `main`. The first provider refactor is already on GitHub.

## Recover the exact working state

| Item | Last verified state before this documentation commit |
| --- | --- |
| Working repository | [CerberusRev/RustyNekoFork](https://github.com/CerberusRev/RustyNekoFork) |
| Fork base | [main at 1c69000](https://github.com/CerberusRev/RustyNekoFork/commit/1c6900028d1bf1dda531825a2e55c4094e4e0d94) |
| Working branch | [refactor/provider-registry](https://github.com/CerberusRev/RustyNekoFork/tree/refactor/provider-registry) |
| Last tested code | [c03bce9](https://github.com/CerberusRev/RustyNekoFork/commit/c03bce98cfe217a6e9afed28f6100011dcbd5666) |
| Integration | Branch pushed and verified. No open PR found for this branch. No merge performed. |
| Original project | [Arlangue/RustyNeko](https://github.com/Arlangue/RustyNeko). Only the fork remote `origin` was configured. |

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

## Phase 1 checklist for the next session

1. Inspect [fork Actions](https://github.com/CerberusRev/RustyNekoFork/actions). The push-run query for `c03bce9` returned zero runs. The cause is unconfirmed. Check whether Actions is enabled for the fork and whether action policies or permissions block it. A docs-only push falls outside the workflow path filters.
2. Reuse `rust-native.yml`. Run **RustyNeko native checks** via `workflow_dispatch` on **refactor/provider-registry** or verify the PR checks against the fork. Capture the run URL, exact SHA and results for Windows desktop and Linux headless, including Docker checks. Resolve failures before merging.
3. Review release behavior first. A qualifying push or manual run on `main` can update the rolling `latest` release and publish multi-architecture images to GHCR. Branch checks skip those publication steps and the main-only release builds. If only CI artifacts are wanted, separate publishing from builds before merging. Check repository links, package permissions and release destinations for the fork.
4. Review [the fork diff](https://github.com/CerberusRev/RustyNekoFork/compare/main...refactor/provider-registry). Target **CerberusRev/RustyNekoFork main** for the PR. GitHub may suggest the original repository as the base. After checks and release review, merge into the fork and verify its resulting SHA and workflow. Confirm Windows x64, Linux desktop and Linux headless artifacts before reporting a release.
5. Add `ROADMAP.md`, `CHANGELOG.md` and `DEVELOPMENT.md`. Record actual milestones, compatibility decisions, build instructions and verification results. If absent, add the local remote with `git remote add upstream https://github.com/Arlangue/RustyNeko.git`. Fetch and review divergence before integrating upstream changes. Remotes are local to each clone.
6. Start Phase 2 from the verified fork base. Test, commit and push each completed milestone. Verify the remote SHA and refresh this handoff with the next concrete action.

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
