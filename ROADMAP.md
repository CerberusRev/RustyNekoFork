# RustyNekoFork roadmap

The fork focuses on manga website coverage, compatibility with existing libraries and low resource use on Windows handhelds. Keep the desktop app native, the CLI scriptable and the Linux service optional. Twenty-five native sources are currently verified across 6 bespoke connectors and 4 reusable template engines (`mangastream`, `madara`, `guya`, `pizzareader`).

| Phase | Work | Completion evidence |
| --- | --- | --- |
| 1. Fork setup | Verify builds and separate artifact generation from public releases. | Windows desktop and Linux checks pass on the fork. After merge, verify the main commit and inspect desktop, headless and Docker artifacts. |
| 2. Shared provider operations | Move search first, then metadata, chapters, covers and page resolution behind a common Rust interface. | A fixture provider works across the desktop, CLI and server with one registration. Existing bookmarks, rate limits and security checks still pass. |
| 3. Template study | Review a pinned HaruNeko revision, licensing and attribution. Group providers by common behavior and prototype one template. | Publish a compatibility breakdown and parser fixtures. Consider build-time conversion only for reproducible cases. Keep Node.js and TypeScript out of the runtime. |
| 4. Coverage | Aim for 10 verified sources first. Reassess 25, 100, 250 and 500+ after measuring maintenance costs. | Record offline parser coverage and dated live checks separately for each source. |
| 5. Performance | Measure release builds on an Ally X before optimizing. | Compare cold start, idle CPU, RAM and GPU activity and binary size under the same library, power, polling and cache conditions. |
| 6. Usability | Evaluate controller and touch navigation, portable storage, queue management, source health and the CBZ reader. | Record reproducible user tasks and check regressions on a handheld. |

Provisional Windows targets are under one second for cold start, 100 MB idle RAM, 0.5% idle CPU and 35 MB for the executable. An initial ROG Xbox Ally X release baseline is recorded in [the handoff](docs/HANDOFF.md).

See [development](DEVELOPMENT.md) for validation and [the handoff](docs/HANDOFF.md) for the current checkpoint.
