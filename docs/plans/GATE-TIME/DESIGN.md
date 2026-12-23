# GATE-TIME design (complete — WP1 through WP51)

All 51 work packages of `GATE-TIME` are Done. This page summarises the delivered verification architecture; full
per-WP history lives in Git (`git log -p -- docs/plans/GATE-TIME/DESIGN.md`). Current operational rules live in
[ORCHESTRATE.md](../../../ORCHESTRATE.md#test-tiers) and [CONTRIBUTING.md](../../../CONTRIBUTING.md#tests-and-the-check).

## Mechanisms

- **Tiered verification:** pre-merge `./dev check` runs CPU-only guards, lints, Windows type-check (on macOS), and
  selected package CPU/doc/feature tests; scheduled `main` checks run hourly `gpu-tests`, 4-hourly `workspace-tests`
  (`./dev check-all`), `long-tests`, `cross-target`, and `exact-images`.
- **Diff-based selection & pass/failure records:** `tools/xtask/src/selection/` selects packages, guards, and script
  suites from the diff against `origin/main` (enforcing declared cross-package reads). Clean committed passes write
  shared pass records so unchanged checks skip; main-branch failures write failure records so confirm/bisect runs
  retrace only failed cases (`--whole` forces a full run).
- **Per-process isolation, 10 s limit, and three verdicts:** cargo-nextest runs tests side by side (`RAYON_NUM_THREADS=1`
  on merge) with one isolated retry on timeout; main-branch commands exit `0` (pass), `1` (fail), or `75` (unjudged on
  unavailable hardware or repeated timeout on a busy Mac).
- **Shared build caches & Mac merge admission:** per-module caches under `.git/orchestrate/build-output/<MODULE>`,
  detached merge Cargo cache, and 14 shared merge test slots keep concurrent builders fast.

## The guard rules

`./dev check` and `./dev check-docs` enforce shrink-only ratchets and repository invariants:
- Distinct workspace GPU test count (`.config/device-tests.tsv`), timeout-exempt list, `.config/long-tests.txt` count,
  and `.config/unplanned-test-binaries.txt` can only fall without an explicit plan version bump.
- Every package's integration tests compile into one `tests/it.rs` binary unless exempted; `#[ignore]` requires a
  reason; undeclared cross-package reads are refused.

<a id="a-test-held-out-of-its-tier-names-the-work-that-returns-it-wp47"></a>

- **Held-for-failure accountability (WP47):** every `not-run` line (`owner=<MODULE>:WP<n>`) and every failure-held
  long line (`# held-for-failure owner=<MODULE>:WP<n>`) in `.config/long-tests.txt` must name an open (non-Done) work
  package in its module's `DONE.json`; `./dev check-docs` refuses missing or Done owners.

<a id="the-sdks-chrome-code-is-linted-before-a-merge-wp44"></a>

- **SDK Chrome linting before merge (WP44):** `./dev check` includes `wasm32-unknown-unknown` Clippy coverage for the
  SDK's browser paths whenever reachable packages change.

<!-- Preserved anchors for GATE-TIME PLAN.md and LOG.md -->
<a id="the-goal"></a>
<a id="files-each-work-package-touches"></a>
<a id="a-merge-runs-the-doc-tests-and-feature-cases-of-the-packages-it-tests-wp51"></a>
<a id="child-programs-in-tests-and-macoss-first-run-scan-wp52"></a>
