# TEST-SUPPORT plan

Engine tests get a GPU device from one place, and a test that needs a GPU says so and is skipped with a reason
where there is none. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-4-the-code-review-and-the-games-separation)

Read [Mechanisms](DESIGN.md#mechanisms), [the files each work package touches](DESIGN.md#files-each-work-package-touches)
and [Exact baselines](../ARCHITECTURE.md#exact-baselines) before any work package. The work packages are in build order:
WP5 and WP6 were added after WP3 and WP4 and are built before them.

## Open for the human

- Assumption: on Linux and Windows, where nothing is qualified, a machine with no GPU skips GPU tests with a visible reason and still passes. On this Mac a missing GPU fails the run.
- Assumption: test files are not all moved to one layout. New tests follow the adopted layout, and an old file moves when a task already touches it.
- Assumption: nothing runs the tests on Linux or Windows, so WP2 proves from this Mac that they build there, by a type-check, and proves by reading that no CPU test is hidden and no GPU test fails for want of Metal. Linking, the C and C++ build scripts, doc tests and GPU tests on another backend stay unproved. The other choice is a real run, in a Linux container on this Mac or on GitHub's Ubuntu and Windows runners, which builds the whole workspace each time and, on GitHub, spends runner minutes.
- Assumption: that type-check allows warnings. Off macOS the test code has about 139, mostly helpers that only macOS-gated tests use, so a Linux or Windows `./dev check` still stops at Clippy before it runs a test. The other choice clears them and fails the check on a new one, which every module that writes a macOS-gated test then pays for.
- Assumption: the iPhone build and the game's shipped Mac feature set are linted on main every four hours, not before each merge. A break can sit on main for about four and a half hours. The other choice adds two more builds of the renderer to every merge's check.

## WP1 A GPU test in the sea, asset and cooker crates gets its device from one helper, and with no GPU it is skipped with a line anyone running the tests sees, or fails when a GPU is required: done

[review](../../../.orchestrate/evidence/TEST-SUPPORT/WP1-review.md)

## WP2 Every GPU test in the engine goes through the gate, the workspace's tests build for Linux and Windows with no CPU test hidden, and no test shares code by `#[path]`: done

[review](../../../.orchestrate/evidence/TEST-SUPPORT/WP2-review.md)

## WP5 The test kit's readback, device call and wait exist, and the check refuses a new hand-written readback or deadline loop in a test: done

[review](../../../.orchestrate/evidence/TEST-SUPPORT/WP5-review.md)

## WP6 A GPU test draws to the test kit's one small target, and the engineering skill says in one short block how to write a test: done

[review](../../../.orchestrate/evidence/TEST-SUPPORT/WP6-review.md)

## WP3 A GPU test reads back, opens its device and waits through the test kit, not through code copied into its file: done

[review](../../../.orchestrate/evidence/TEST-SUPPORT/WP3-review.md)

## WP4 Each crate's WGSL records are held to its Rust structs by one shared check, and the proving ground's cooked tests build their game through one fixture: done

[review](../../../.orchestrate/evidence/TEST-SUPPORT/WP4-review.md)

## WP7 The game’s GPU tests wait for submitted work and advance the world on demand: done

[review](../../../.orchestrate/evidence/TEST-SUPPORT/WP7-review.md)

## WP8 A runner timeout reclaims its cooked root while another case keeps using its own: done

[review](../../../.orchestrate/evidence/TEST-SUPPORT/WP8-review.md)

## WP9 A change that breaks the iPhone build or the game's shipped Mac feature set is found on main within hours and traced to its commit: done

[review](../../../.orchestrate/evidence/TEST-SUPPORT/WP9-review.md)

## WP10 The renderer's shader record checks run fast across every production shader and record

Measure where the `[profile.test]` wall and processor time go before editing code, following
[Fast shader record reflection](DESIGN.md#fast-shader-record-reflection-wp10). `LIGHTING` WP3 is building in
`crates/thrum-render/src/shaders.rs`, so touch `shaders.rs` only if `composed_sources()` itself is a measured
bottleneck, change no production shader text, and rebase cleanly if `LIGHTING` lands there. Leave
`crates/thrum-asset-gpu/` untouched (`COOKED-DRAW` WP13 already fixed `material::clock_tests` by scene-seam
equivalence classes and `COOKED-DRAW` WP6 is actively building there). Keep `thrum_test_support::records`'s
existing public signatures intact for downstream callers. In `wgsl_single_declaration`, keep execution
single-threaded (`W = 1`, no `.config/nextest.toml` weight override), make top-level declaration projection
comment-aware (renderer `.wgsl` comments contain `"struct "` and `"@group("`, and bound structs use top-level
`const` array lengths), and keep `// thrum-wgsl-end` alongside `// thrum-wgsl-source: `. If
`wgsl_records::all_production_buffer_structs_match_rust_records` uses an explicit bounded worker pool (`W <= 4`),
declare matching `threads-required = W` and `--thrum-merge-weight=W` entries in the exact same override order across
`profile.default`, `profile.merge-first` and `profile.merge-rerun` in `.config/nextest.toml`
(`scripts/test_merge_verify.py`). Register every new `#[test]` in `wgsl_records` or `wgsl_single_declaration` as
`cpu` with `feature:thrum-render:creation-counters, workspace` in `.config/device-tests.tsv` (or `workspace` for a
`thrum-test-support` library test).
