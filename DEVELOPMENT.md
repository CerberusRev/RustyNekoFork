# Developing RustyNekoFork

## Checkout and upstream

Use stable Rust with Cargo, rustfmt and Clippy. Run commands at the workspace root. The native crate is `native/`. Docker with Compose and Buildx is needed for container checks.

```sh
git clone https://github.com/CerberusRev/RustyNekoFork.git
cd RustyNekoFork
git remote add upstream https://github.com/Arlangue/RustyNeko.git
git fetch upstream main
git rev-list --left-right --count origin/main...upstream/main
```

Add upstream once per clone. The counts show fork-only and upstream-only commits respectively. Inspect differences before integrating. Target pull requests at **CerberusRev/RustyNekoFork** and verify the base before submitting.

## Local checks and builds

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -p rustyneko -- -D warnings
cargo clippy --locked --all-targets --no-default-features -p rustyneko -- -D warnings
cargo test --locked -p rustyneko
cargo test --locked -p rustyneko --no-default-features
cargo check --locked -p rustyneko
cargo check --locked --no-default-features -p rustyneko
docker compose config --quiet
docker buildx build --check .
git diff --check
```

Tests use isolated profiles. Keep live downloads opt-in and never point tests at a personal library. See [AGENTS.md](AGENTS.md) for URL validation, request pacing, path safety and archive publication rules.

Build on the intended OS. Separate output directories preserve both binaries.

```sh
cargo build --locked --release -p rustyneko --target-dir target/desktop
cargo build --locked --release -p rustyneko --no-default-features --target-dir target/headless
```

Run `target/desktop/release/rustyneko ui` or `target/headless/release/rustyneko headless --bind 127.0.0.1:8765`. On Windows use the corresponding .exe. See [Docker deployment](docs/DOCKER.md) to build the fork locally.

## CI and publication

Open [Actions on the fork](https://github.com/CerberusRev/RustyNekoFork/actions/workflows/rust-native.yml). The [workflow](.github/workflows/rust-native.yml) filters push and PR events by path. Documentation-only pushes generally skip CI. Confirm the run SHA before recording results.

| Event | Expected result |
| --- | --- |
| Matching PR or feature branch push, manual feature branch run | Windows desktop checks, Linux headless tests and desktop check, container build and smoke tests for health, dashboard and authentication |
| Matching main push or manual main run with publication off | Same checks plus Windows x64, Linux desktop and headless x64, and Docker AMD64 artifacts on the run page |
| Manual main run with publication on | Both checks must pass before the release and container jobs can run. The jobs can succeed or fail independently. |

For a release, review the main SHA, then select **Run workflow** on main and enable **publish** only when public distribution is intended. The release job needs contents write access and updates [the fork’s rolling release](https://github.com/CerberusRev/RustyNekoFork/releases/tag/latest), replacing matching assets. The package job needs packages write access and pushes AMD64 and ARM64 images to `ghcr.io/cerberusrev/rustynekofork`. Verify both jobs and downloadable assets before announcing a release. Upstream binaries do not contain fork changes.
