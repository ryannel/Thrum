# Contributing to Thrum

Use stable Rust and Python 3.11+. `./dev` (or `./dev.ps1` on PowerShell) selects the stable rustup toolchain,
clears `RUSTC_WRAPPER` unless set explicitly, and sets `CARGO_INCREMENTAL=0` on checks.

**Run Cargo as `./dev cargo <command>`**, for example `./dev cargo test -p thrum-render`. It uses the compiler the checks
use, so nothing is built twice, and it builds incrementally: an edit to the renderer takes a seventh of the work. Each
`./dev` start keeps that state under 8 GiB a checkout (`THRUM_INCREMENTAL_CAP`).

**One-time setup on a clean clone:**
```sh
rustup target add --toolchain stable wasm32-unknown-unknown aarch64-apple-ios-sim x86_64-pc-windows-msvc
cargo install --locked cargo-nextest   # requires 0.9.150+
rustup run stable cargo fetch --locked
```
*(For `./dev check-mobile-core` also add `aarch64-apple-ios` and `aarch64-linux-android`; for `scripts/check_cross_target.sh` add `x86_64-unknown-linux-gnu`.)*

## Commands

| Command | What it does |
| --- | --- |
| `./dev help` | List contributor commands, one line each; `./dev help <command>` gives its forms, options and exit codes |
| `./dev check` | Pre-merge gate: repo guards, docs, rustfmt, selected Clippy/Windows type-check, selected CPU script suites, and fast CPU tests + doc tests + extra feature-line CPU cases for changed packages and declared readers (GPU forbidden) |
| `./dev check-all` | Full workspace CPU suite (all packages, doc tests, feature-line CPU cases, refusal controls, and CPU script suites) |
| `./dev gpu-tests` | Run displaced device tests from `.config/device-tests.tsv` (`--workspace`, `--changed`, `-p <pkg>`) or shared render/GPU quick check (`--short`); supports `--record` / `--check-proof` |
| `./dev long-tests` | Run `.config/long-tests.txt` ignored long tests and feature-line device tests (GPU required) |
| `./dev selection` | Show what `./dev check` selects for the current diff (or `--paths` from stdin) |
| `./dev check-docs` | Markdown links/anchors, skill metadata, maturity ledger shape, crate policy, and the SDK book, whose examples compile only when the change reaches them |
| `./dev check-web` | Lint SDK, AudioWorklet, transport, V1 game, app, and starter for `wasm32-unknown-unknown` |
| `./dev check-windows` | Type-check all workspace targets for `x86_64-pc-windows-msvc` (macOS) |
| `./dev check-mobile-core` | Compile `thrum-core` for iOS, iOS sim, and Android, plus starter facade for iOS sim |
| `./dev fmt` | Apply `rustfmt` |
| `./dev starter` / `./dev scene <dir>` | Cook, watch, and launch the [starter](examples/starter/README.md) or a scene package (macOS) |
| `./dev build-cache [attach\|report\|release]` | Manage per-module Cargo build caches (`.git/orchestrate/build-output/<MODULE>`) |

**Targeted verification scripts:**
- **Browser check (Chrome):** `sh examples/v1-game/web/build.sh` (or `--dev` for material reload), then `node scripts/check_v1_browser.mjs --case all --output tmp/browser-check`.
- **External game rules check:** `python3 scripts/game_rules.py /path/to/game`.
- **SDK release name sync:** after editing the package name in `crates/thrum/Cargo.toml`, run `python3 scripts/sdk_release_name.py`.
- **SDK proofs:** `python3 scripts/sdk_mcp.py <offscreen|mac-metal|chrome-webgpu>` (MCP target proof), `python3 scripts/sdk_match_build_identity.py` (Mac two-build admission), and [sdk_recording.py](scripts/sdk_recording.py) (solo save/replay).
- **Offline shadow diagnostic:** `python3 scripts/atmosphere_finite_disk.py`.

## Code, crate, and lint standards

Start from [the roadmap](docs/plans/ROADMAP.md), [where things live](docs/plans/ARCHITECTURE.md), the owning design and
[CONTRACTS.md](docs/design/CONTRACTS.md). Follow [thrum-engineering](.agents/skills/thrum-engineering/references/building.md).

- **Boundaries:** keep simulation rules independent of rendering, transport, and platform I/O. Local and remote inputs
  share one validation and authority path.
- **Crates and dependencies:** add a crate only for a clear boundary or platform need and register every `Cargo.toml`
  under `crates/`, `tools/`, or `examples/` in [.config/architecture.toml](.config/architecture.toml). Pin direct
  third-party crates with `=version` plus a policy entry (licence, purpose, target cost). Never vendor third-party
  engine code without provenance, licence/notices, and rationale.
- **Rust and Clippy:** `./dev check` enforces `rustfmt` and Clippy `all` + `pedantic` + workspace restriction lints
  (`Cargo.toml`, `clippy.toml`) with warnings denied. Use `#[expect(lint, reason = "...")]` on the narrowest item
  (`#[allow]` is refused). Production code forbids `unsafe` (unless an approved exception documents every safety
  invariant), avoids `unwrap` and stdout printing, and keeps `pub` for exports only.
- **Guard backstops:** keep `#[cfg(test)]` to test modules, put a reason on every `#[ignore]`, and keep functions
  ≤ 200 lines, production files ≤ 2,500 code lines (note at 1,000), and test files ≤ 4,000 (note at 2,000). Split by
  responsibility, not to game a count.
- **Performance:** use the owning design's [cost account](docs/design/AI-PERFORMANCE.md#the-cost-account-in-each-owning-design)
  before choosing data layouts. Document invariants and regeneration steps for specialised internal paths, and keep the
  public API small. Never make timing claims from unit tests.

## Tests and the check

[ORCHESTRATE.md](ORCHESTRATE.md#test-tiers) defines the merge, main, and work-package test tiers, the 10-second limit,
the shrink-only ratchets, and the 0/1/75 verdicts. This section covers how to work with them.

- **Adding tests:** put new integration test files under `tests/<file>.rs` and wire them into the package's single
  `tests/it.rs` target (`mod <file>;`). Test CPU-decidable logic without a GPU on the smallest world where every
  assertion can fail. If a test needs exclusive device access or a custom thread pool, declare it in
  `.config/nextest.toml` (merge runs with `RAYON_NUM_THREADS=1`).
- **Device-test inventory:** [.config/device-tests.tsv](.config/device-tests.tsv) classifies every test case's device
  requirement (union-merged via `.gitattributes`). When adding, renaming, or moving tests, update it and verify with:
  ```sh
  python3 scripts/device_tests.py discover tmp/device-inventory
  python3 scripts/device_tests.py verify tmp/device-inventory
  ```
  After lowering the workspace GPU test count, run `python3 scripts/shape_rules.py tighten`. Scripts that launch GPU
  proofs live in [.config/device-test-paths.tsv](.config/device-test-paths.tsv).
- **Declaring cross-package reads:** `./dev check` selects packages from the diff against `origin/main` (shared root
  files like `Cargo.toml`, `dev`, `tools/xtask/`, and `.config/nextest.toml` trigger all merge guards and script
  suites). If a Rust test reads `docs/`, `tests/fixtures/`, or another package's files, declare the edge in
  `tools/xtask/src/selection.rs`; if a guard or script suite reads outside `scripts/`, declare its inputs in
  `tools/xtask/src/selection/steps.rs` or `tools/xtask/src/selection/suites.rs`. Check selection with `./dev selection`.
- **Pass and failure records:** clean committed passes record entries under
  `$(git rev-parse --git-common-dir)/thrum-pass-record/` so unchanged main-branch checks skip cleanly; failed main-branch
  runs record only the failing cases under `thrum-failure-record/` for fast confirm/bisect retracing. Pass `--whole`
  (`./dev check-all --whole`, `./dev gpu-tests --workspace --whole`, `./dev long-tests --whole`) to force a full run.
- **Caches and scheduling:** builders automatically attach `target` to `.git/orchestrate/build-output/<MODULE>` (capped
  at 24 GiB; delete `<root>/<MODULE>` when idle to reset, or run `./dev build-cache report|release`). Configured Mac
  merges (`THRUM_MERGE_VERIFY=1 ./dev check`) reuse a detached Cargo worktree cache (`THRUM_MERGE_CACHE=0` to bypass),
  share 14 test slots across overlapping merges, stop on first failure, and archive logs under
  `.orchestrate/evidence/GATE-TIME/merge-verification/`. Local `./dev check` runs all lanes to completion and prints
  per-step timings plus the ten slowest tests.
- **Long tests and held failures:** mark long tests `#[ignore = "long: ..."]` and list their binary in
  `.config/long-tests.txt` with the unguarded fault (requires a plan item). Tests held out for failure must cite an
  open fix package (`owner=<MODULE>:WP<n>` on `not-run`, or `# held-for-failure owner=<MODULE>:WP<n>` on long lines).
- **Hardware requests (macOS V1 game):** pass `THRUM_HARDWARE` as a comma-separated list (`ray-query` required,
  `ray-query?` preferred); captures require all listed hardware.

**Running tests by hand:**
```sh
# One test file or single test via nextest
cargo nextest run --locked --offline -p thrum-core --test it -E 'test(/^clock::/)'
cargo nextest run --locked --offline -p thrum-core --test it -E 'test(=clock::display_callbacks_do_not_set_simulation_rate)'

# Touched-crate GPU tests, short shared-crate GPU check, or full long-tests tier
./dev gpu-tests --changed          # or -p <package> (add --record / --check-proof for pre-review reuse)
./dev gpu-tests --short
./dev long-tests

# One ignored long test (drop --release for debug binaries in .config/long-tests.txt)
CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true THRUM_REQUIRE_GPU=1 \
  cargo test --locked --offline --release -p v1-game --test exit_scene -- --ignored --exact <test_name>
```

## Review and evidence

- **Where files go:** keep run records, logs, and captures uncommitted in `.orchestrate/evidence/<MODULE>/` with exact
  reproduction metadata (command, revision, tool versions, SHA-256). Keep test data in `tests/fixtures/<module>/` or
  beside crate tests, copied-file provenance in `docs/provenance/<MODULE>.md`, and large scratch in `tmp/<task>/`
  ([ASSET-LIFECYCLE.md](docs/ASSET-LIFECYCLE.md)). Merges refuse tracked files under `docs/evidence/`.
- **Bulk cross-worktree captures:** store large captures in the local evidence store via
  `python3 scripts/evidence_store.py put tmp/<task>/capture.mp4 --path docs/evidence/MODULE/capture.mp4`, commit only
  `.config/evidence-manifest.json`, and restore with `python3 scripts/evidence_store.py restore <path>`.
- **Capture and ledger rules:** use [docs/CAPTURE.md](docs/CAPTURE.md) for unattended Mac/Chrome/iOS captures,
  [building.md](.agents/skills/thrum-engineering/references/building.md#which-claim-needs-which-evidence) for visual
  evidence, and [MATURITY.md](docs/design/MATURITY.md#what-a-landing-writes) before touching `maturity.json`.
  Docs-only edits need `./dev check-docs`.

## Exact image baselines and the reference guard

No exact-image run is required before merging. After merges, `exact-images` runs
`python3 scripts/exact_baselines.py verify --full` on `main` (needs Metal, Chrome, and ≥ 16 GiB free) and traces any
confirmed mismatch to the culprit commit (`main-check exact-images` reports status).

- **Pre-merge guard:** `./dev check` runs `python3 scripts/exact_baselines.py guard` (CPU-only), comparing protected
  references, comparison files, and definitions in [.config/exact-baselines.json](.config/exact-baselines.json) against
  their pinned Git object hashes.
- **Planned refresh (owning module only):**
  1. Record a ruling anchor in [ARCHITECTURE.md](docs/plans/ARCHITECTURE.md#exact-baselines).
  2. Regenerate and commit the references on your branch.
  3. Hold the `gpu` lock to run `python3 scripts/exact_baselines.py verify --full`.
  4. Copy the printed pin hashes into `.config/exact-baselines.json` alongside a refreshed `refresh` block (`anchor`,
     `module`, and `milestone` WP ID), commit, and merge everything in one landing.
- **Retiring a baseline:** move its identity and owner to `retired` in `.config/exact-baselines.json` with a `refresh`
  citing the ruling anchor (deleting without retiring fails the guard).
