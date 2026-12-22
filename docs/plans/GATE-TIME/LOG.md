# GATE-TIME log

- 2026-11-20 Planned from the owner's request of that day, "We want to do a code cleanup and consolidation for Thrum", and the cleanup review at main `99f8033a0`. This module takes the review's section 1 and the reference tests the 17 November bar may retire. The gale, stepped-hour and foam soaks move to a main-branch check and keep a short run in `./dev check`; the reference tests are deleted or replaced. Each is the owner's call and stands as an assumption in the plan. One test binary for each water model crate (W2-01) is left out: nine open items run those binaries by name.
- 2026-11-20 Revised after the first design review and the owner's decision of that day on the gale: "we can't have tests that run for this long in the regular test suite. We need to think carefully about what risks we're willing to take and when we run everything vs when our tests can be more targeted. I think it has to stay off every merge check." The test tiers are now in `ORCHESTRATE.md`, and the design applies them: a long test is marked ignored, whole, and runs in release on main through `./dev long-tests`; no short run of the gale, the hour or the moored foam stays. The field flythroughs and the shore-blend solve leave the check by the same rule. Review fixes: the twilight guard keeps its written values, the scene-view comparison is between two different observers, M5 may edit `CONTRIBUTING.md`, and the long tests require a GPU.
  Suggestions taken: the gate's toolchain and overflow checks for the long tests (not debug assertions, which would shorten the flythrough), fixed names in M2.2's check, the notes on shared files, the swash route and the nextest pair. Not taken: the note on the build under the `gpu` lock, which changes nothing.
- 2026-11-20 Third revision, in one pass with `DEAD-TOOLS`, `DEAD-CODE` and `TEST-SUPPORT`. The owner's decision of that day, as the lead gave it: the merge tier is targeted. "Every merge runs only the tests for what the change touches, and the full workspace runs on main. Replace the whole-workspace merge check." M7 builds it: selection by package through Cargo's graph, shared inputs and unknown paths select everything, and `./dev check-all` runs on main. The assumption that the check keeps every fast test is deleted. A [replay](../../../.orchestrate/evidence/GATE-TIME/planning/selection-replay.md) of 177 landings puts the saving at about 8 of 18 minutes of tests.
  Second design review: M3's row gains `support/island.rs`. Suggestions taken: the time to name a commit counts the second run and the trace (2); the lead checks disk (3); M3.2 asks for the child's own result line (4); M1.1 asks that each reason starts `long:` (5). Suggestion 1 is the owner's decision above.
  Hardening pass (`HARDENING.md` in the cleanup review's folder): M1 merges first, after one release run of its tests, and a test that fails in release runs on main in debug (A1). M6 is new: tests behind a Cargo feature are compiled by every merge and run on main, and `DEAD-CODE` M2 and M6 and `TEST-SUPPORT` M3 wait for it (A2). The main-tier list is `.config/long-tests.txt`, a `long:` test in an unlisted binary fails the docs check, and a test binary over three minutes fails the check, in M7 where the check times each binary itself (A3). M5 carries the long tests' main-branch item; the before-and-after record of A2 is replaced by that item, which reads the shared runs' logs.
  Two assumptions wait for the owner: the hard stop at three minutes, and hourly runs of the tests behind a feature.
- 2026-11-20 Fourth revision, after the third design review's three Must Fix findings. (1) The selection gains a declared edge, a path rule that selects the package whose test reads another package's files at run time: `crates/thrum-asset-gpu/src/` selects `thrum-render`, for the guard in `creation_sites.rs`. M7.9 is new and carries the search for other readers; the planner's own search found none that needs an edge. (2) The main-tier list covers a package's feature tests whole or by binary, `thrum-render` whole, the compile at merge reads the list, and M6.3's guard reads `cfg(feature)` in test files as well as `required-features`. The search also found `thrum-asset-gpu`'s own `draw-probe` test, which no tier ran. (3) The accepted risk in the design and in the test tiers now says a missed edge also fails every milestone's Ready for Review, which runs the whole workspace on main's tip, and tells a builder what to do; "No milestone waits for the whole run" is corrected. That run staying whole is a new assumption for the owner.
  Suggestions taken: the limit on one binary is checked against a run that overlapped the hourly long tests, and doubled from that time if it is over 90 seconds (2); the draw-probe pass is selected with the game (3); the handoff names each test listed as not run (5). Not taken: fixed test names in M7.2's check (4), which would name tests of code not yet written. Suggestion 1 and the selected Ready for Review run are changes to the orchestrate script, for the lead to raise.
- 2026-11-20 M1 built. Verified: the six long tests are `#[ignore = "long: …"]` with bodies unchanged; `./dev long-tests` runs the ignored tests of each binary in `.config/long-tests.txt` (release with overflow checks, `THRUM_REQUIRE_GPU=1`, the check's toolchain); `./dev check-docs` refuses a `long:` test outside a listed binary and a non-`long:` ignored test inside one; the `long-tests` main-branch check line is in `ORCHESTRATE.md`. `./dev help` now has one command to a source line.
  Release run at `79b1fcb7f`, before marking, all six pass, none listed for debug: shore blend 75 s, stepped hour 28 s, flythroughs 75 s, 375 s and 496 s, gale 487 s; about 26 minutes, so the timeout is 60m. Logs: `.orchestrate/evidence/GATE-TIME/M1/release-run.log` and `release-run-gpu.log`.
  Not verified: how long the first main-branch run takes in the script's own checkout, which builds release from nothing; it may approach 60m under load.
- 2026-11-20 M6 built. Verified: `.config/long-tests.txt` gains feature lines (`thrum-render` whole with `creation-counters`; the game's draw-probe and fault-probe binaries; `thrum-asset-gpu`'s `error_types`); `./dev check` lints every target of those packages with those features in one Clippy run read from the list, replacing the hard-coded draw-probe lint; `./dev long-tests` runs their tests that are not ignored, debug, GPU required; `./dev check-docs` fails a `required-features` or test-file `cfg` feature the list does not cover. A type error in each of the three named files failed `./dev check`; the step adds about 0 s warm, about 2 s after a `thrum-render` change. The long-tests timeout is 90m.
  Baseline at `8d3180963`: every feature binary passes except the game's `mesh_stage_gpu`, which fails run whole (4 to 6 of 10 tests, a different set each run) and passes with one thread. It is listed as not run, owner `MESH-SHADING`, and unchanged. The new lint found five Clippy errors in `thrum-render`'s gated `mesh_route/tests/aloft.rs`, fixed without changing an assertion.
  Not verified: the first run's cold debug build in the script's own checkout, estimated under 10 minutes. Record: [M6](../../../.orchestrate/evidence/GATE-TIME/M6/record.md).
- 2026-11-20 M6 fix round after the first review. The list may name `lib` (the library's own tests); the game's draw-probe line now includes it, so `g3t_overflow_control_removes_only_the_selected_weak_source` runs on main. `./dev check-docs` now reads test code in every source file (test-only module files, inline test modules, `#[test]` items, cfgs naming `test`), and ignores features under `not(...)`. Verified: the reviewer's inline-module probe now fails the check; a `--list` diff of every package with and without each feature finds no gated test outside the list. Record: [round 2](../../../.orchestrate/evidence/GATE-TIME/M6/record-round2.md).
- 2026-11-20 Fifth revision, for the owner's words of that day with M1 landed and a merge's check at 21 to 24 minutes: "A 20min merge check still sounds crazy. Tests are meant to be fast." The goal is about five minutes for a typical landing, and a merge-tier test takes about ten seconds or less. Both figures are assumptions for the owner.
  Measured first, at `9b3a90ddb` ([breakdown](../../../.orchestrate/evidence/GATE-TIME/planning/merge-check-breakdown.md)): tests are 20 of the 23 minutes, 346 binaries one after another; building and linting take under 90 s together. The planner's side-by-side run through cargo-nextest passed all 1,308 tests in 3.7 minutes, and in 2.2 on an optimised build.
  M8 is new and built next: tests side by side, a measured test build, step times, and a sixty-second limit on one test with an exempt list. M7.7's three-minute limit on a binary and M5.1 to M5.4 moved into it. M9 is new: tests over ten seconds outside the water scene. M3 takes the water scene's, M7 keeps the selection, and M5 is the closing record and the contributor guide.
  Kept from the design it replaces: before M1 the ten latest passes spent 42 to 56 minutes in tests, mean 48, about 31 of them in the six long tests, and the merge lock was held 19 to 21 hours a day on 16 to 19 November.
  Consumers: `DEAD-CODE` (M1, M6), `TEST-SUPPORT` (M2, M6) and `REPO-RULES` (M5) depend on milestones that keep their ids and meaning. `TEST-SUPPORT`'s design says `GATE-TIME` M5 narrows the draw-probe pass: that is M8 now.
- 2026-11-21 M8 built. Measured first, at `48286bcae`, before the runner was switched on in `c6a5fdc48`: the whole workspace's tests, alternated, each run building every workspace crate, under load 3 to 23. One binary after another 1338 and 1384 s; side by side through cargo-nextest 508 and 523 s; side by side on test builds with dependencies at `opt-level` 3 and workspace crates at 1, 379 and 388 s. Both are on. About 90 s of each side-by-side run is macOS checking each newly linked test binary on first run, a setting of the Mac and not changed here.
  Verified: `./dev check` requires cargo-nextest 0.9.150 and stops with the install command without it; each test in its own process, no retry; slow at 10 s, stopped and named at 60 s; ends with each step's time and the slowest tests, pass or fail; the draw-probe pass runs its four tests. Five whole runs in a row passed every test that passed before, 264 to 389 s. Twelve tests over 10 s alone are exempt by name, eight for M9 and four for M3; M2 has none. Four device-mutex files take turns in groups; river tests count as four slots, which cut their summed time from 428 to 520 s to 167 to 208 s.
  Not verified: whether the groups are needed; none of the four group-free runs failed. Record: [M8](../../../.orchestrate/evidence/GATE-TIME/M8/record.md).
- 2026-11-21 M8's own merge check, landing `99ef9aa7b` on 453 upstream files, read from its closing lines in `.git/orchestrate/checks/334005cf9a76907602e9327c-97fbad59fed9d769.stdout`: wall time 475.6 s, tests side by side 331.0 s (doc tests 5.7 s, draw-probe tests 39.8 s, a first build of that feature in the merge's checkout).
- 2026-11-21 M8 re-planned after its builder ended `BLOCKED needs_dependency`: its fix round's merge check failed once in `lent_products_gpu` with `capture readback incomplete`, a race in `FrameHost::capture_pixels` that is older than M8 and that tests side by side widened. The lead decided that M8 fixes it itself and that `APPLE-TILE`, which owns the frame host, gets no new milestone: about ten lines with no pixel or frame-timing change, no builder at work in `thrum-render`, and a milestone in another module would cost a builder run and a review more. New item M8.9; the design's M8 row gains the wait and its test, mechanism 8 says what the wait is, and `APPLE-TILE`'s log and seam ruling 12 record the hand-over. No other item changed.
  Measured on main at `5eaecfb7f`, load about 6: with one to sixteen threads only polling the device, 8,200 captures all passed on the unfixed code, so that test would prove nothing. With sixteen threads that each fire a 500 µs map callback of their own before the capture's, 2 to 11 of 300 captures failed with that error in each of ten runs, 0.8 s a run; with a scratch retry until `GPU_WAIT`, none of 1,200 failed. [Probe](../../../.orchestrate/evidence/GATE-TIME/planning/capture-race-probe.md).
- 2026-11-21 M8 fix round after the first review. With `CARGO_TARGET_DIR` set, `./dev check` read nextest's JUnit report from where nextest does not write it, so a passing tree failed and the slowest tests and the stopped-test guidance were lost. `.config/nextest.toml` now names the store (`target/nextest` under the workspace root), the check reads it there, an xtask test holds the two equal, and a missing report after a passing run is its own error. Also taken: the draw-probe pass's tests are counted apart, and `total` is the whole check's wall time.
  Verified at `ef41e22ff`: with an absolute `CARGO_TARGET_DIR` outside the checkout a clean tree passes with the full summary; with a relative one, and with none, a 70 s test is stopped at 60 s and named with the guidance, and a 15 s test passes and is listed slow. Record: [M8, round 2](../../../.orchestrate/evidence/GATE-TIME/M8/record.md#round-2-after-the-first-review-m8-reviewmd).
- 2026-11-21 Proposal for the render runtime's owner, from M8's fix-round merge check: `FrameHost::capture_pixels` treats its readback as incomplete when another thread's device poll (the cooked loader's, in `thrum-asset-gpu`'s staging) takes the map callback, and `lent_products_gpu` failed once that way side by side. It should keep polling until the readback arrives or `GPU_WAIT` runs out. Outside M8's files; M8 waits for it. [Handoff](../../../.orchestrate/evidence/GATE-TIME/M8-handoff.md).
- 2026-11-21 M8.9 built. `FrameHost::capture_pixels` keeps polling after its submission wait until its own readback arrives, and fails with `capture readback incomplete` only after `GPU_WAIT`; no pixel or frame record changes. Its test captures 300 times while sixteen threads poll the host's device, each firing a 500 µs write-map callback of its own. Before the change it failed in each of ten runs (1 to 13 of 300 captures); after it, it passed in each of ten, 0.85 to 0.91 s. It counts as four threads side by side. Record: [M8, round 3](../../../.orchestrate/evidence/GATE-TIME/M8/record.md#round-3-m89-the-capture-wait).
- 2026-11-21 M7.1 record, made before the selection was switched on: the replay ran at `748db31e4`, where the selection was built and `./dev check` still ran every test, before `d0a5af9eb` switched it on. 393 landings on main in the week to `9fc33c45f` (runs of commits with one committer time, record commits left out) went through `./dev selection --paths`, weighed by the per-test times that commit's `./dev check` printed (1,315 tests, 1,103 s summed). The mean share of test time a landing selects is 0.451: 43.5% select no Rust test, 24.9% some packages, 31.6% the whole workspace. Of those 124, 66 are for the tracked evidence folder, which the merge has refused since 20 November; with those paths dropped the share is 0.327 and the whole workspace 15.8%.
  Timed pair, on `d0a5af9eb` in a scratch clone before it merged, warm, one tree, load 3 to 9: `./dev check` for a change to `thrum-rain-model` took 67.4 s against 308.7 s for `./dev check-all`. Record: `tmp/gate-time-m7/record.md` in the `gate-time` worktree, because the permission guard refused writes into the evidence folder; logs in `.orchestrate/evidence/GATE-TIME/M7/`.
- 2026-11-21 M7 built. `./dev check` lints and builds the whole workspace, then runs the test binaries of the packages its change since the merge base with `origin/main` can reach, by `cargo metadata` (every dependency kind), the path rules and one declared edge (`crates/thrum-asset-gpu/src/` selects `thrum-render`), and prints what it selected and why. It runs everything for a shared input, a path with no rule, no merge base, no difference from main or an unreadable graph. `./dev check-all` runs everything; the main-branch check `workspace-tests` runs it hourly.
  Verified: 10 selection tests pass, including dev and build edges, the edge and uncommitted and untracked paths. In scratch branches the selection matched the design for rain model, core, lockfile, toolchain, a new folder, Markdown and a script, asset-gpu and main's tip. A selected run executes the same binary files as the whole run (path, hash, mtime) and compiles nothing.
  Search: no other test reads another package's files outside a dependency, the edge, a path that runs everything, or `tmp/`. `match-proof`'s build script hashes `crowd-2d-run/src/lib.rs`, but nothing pins that hash, so no edge was added. Not verified: the first `workspace-tests` run on main.
- 2026-11-21 Re-planned a second time that day, after the entry below this one, for the guard rules the owner approved ("Yes, plan it"), so the fast-test habits hold in the merge check without anyone remembering them. The owner also "accepted the 10 s limit and that a new long test needs a plan decision", so the plan's two assumptions on the ten-second bound and the hard stop are gone.
  New: M12, after M10 and waiting for `TEST-SUPPORT` M6 (three counts that only fall, `limit-exempt`, `main-tier` and `test-binary`, and two report lines: mechanisms 12 and 14), and M13, after M9 (the stop at ten seconds with one second run alone: mechanism 13). Changed: M9.1 and M3.3 hold a test to ten seconds in the check as well as alone; M9.3 and M3.4 say they are the items that ask for their long tests. M2 is untouched.
  Decided: a plan raises `main-tier` through the rule's version, in a landing a done-when item asks for; `test-binary` counts only binaries no plan names, because approved open items name 147 not yet written; the hourly whole run on main takes no `gpu` lock (mechanism 4); nothing gates a check's total time. The settings gained three rules for the tests a plan adds.
  Measured while planning: 8 of the last 18 whole checks ran a test of under ten seconds at its median for over ten, 13 and 22 tests in two that ran at once; six tests off the exempt list are over ten in every check; at `469a28671`, 12 exempt names, ten main-tier entries, five long tests, and 43 of 275 test targets named by no plan. [Planning record](../../../.orchestrate/evidence/GATE-TIME/planning/test-guards-2026-11-21.md).
  While reading the main-branch records the planner's `main-check workspace-tests` started the scheduled run at `25eed29af` and its shell stopped it part-way: no result was recorded, and the next due run repeats it.
- 2026-11-21 Re-planned for four test-speed changes the owner approved ("These all sound really reasonable"): the smallest world, logic without a device, fewer test binaries, and a measurement of where a builder's session goes. All four are this module's; `TEST-SUPPORT` must change no assertion and its plan is unchanged.
  New: M10 (the record of a builder's session, straight after M2 because it touches no tracked file and the owner wants it before any rule changes) and M11 (one test binary a package, after M9 and ahead of M3 and M4, which wait for other modules). Changed: mechanism 9 gains the routes "the smallest world" and "without a device", so M9.2 and M3.4 allow an assertion to move to a device-free test; M5.2 names the new rules. M2 and its items are untouched. The plan's notes for M8 and M7, both Done, were cut to their headings.
  The two rules are standing rules in the settings' test tiers for tests written or changed from today; no lint or skill text is planned, because those are being agreed with the owner apart. The tests under ten seconds are not swept: in one whole check the 265 GPU-named ones hold 141 s summed, against 408 s in the 14 over ten seconds, which are M9's and M3's.
  Measured while planning, at `6cd8545ef`: 277 integration test targets in 25 packages, 29 named by open items and 147 more names not yet written; twelve copied test binaries took 0.26 to 0.37 s each on first run and 0.06 s together on the second. The design's table had the river model's step-budget test at six solves; it makes 43.
  Not planned, for the owner: exempting the builders' apps from macOS's first-run check (Developer Tools), and one planner pass over 17 modules' open items so every binary folds now. [Planning record](../../../.orchestrate/evidence/GATE-TIME/planning/test-speed-2026-11-21.md).
- 2026-11-21 M2 built. Verified at `db3a87e71`: `thrum-water`'s swash test runs only inside `query_gpu`; `thrum-clouds` keeps `coarse_sun_paths_match_the_cpu_reference` and `weather_and_sun_path_work_with_default_limits`, because the two deleted calls were the same call as the first and its first part; the frustum-only mixed-mesh flythrough is gone, since the occlusion flythrough builds the same Direct and Frustum hosts and asserts the same, and both flythroughs left are long tests in `field_occlusion_gpu`; `clouds_display_time_gpu.rs` is gone. The atmosphere's f64 path tracer, quadrature, random walks, 198-case run and the reference's own tests are deleted (about 2,700 lines); the night test is unchanged in what it asserts, and the twilight guard is `shipping_spectral_twilight_matches_its_written_radiance`, its body, written values and 2.5% bound copied unchanged.
  Left for others: the Done item `WATERS` M4.10 checks `--test swash_gpu`, now `--test query_gpu swash_gpu::`; `ATMOSPHERE`'s design and plan still name `atmosphere/gpu/tests/reference/`. Record, with each deleted assertion's new home: `tmp/gate-time-m2/record.md` in the `gate-time` worktree, because the permission guard refused writes into the evidence folder.
- 2026-11-21 M10 built: a record of where track 6's 16 builder sessions (23 runs, 1,187 minutes, 20 Nov to `5746cde98`) went, made by a script kept beside it; no setting, plan, skill or check changed. Verified by running it: every run's parts add up to its wall time (the script asserts it), nothing in track 6 is unplaced, and it runs unchanged on later sessions of other modules (`WATERS` M13, `REVIEW-RENDER` M3). I read one 20-minute stretch of GATE-TIME M8's transcript beside the script's intervals, and each interval was in the part I would have chosen.
  What it shows: the merge took 35% of the time, the four check parts 66%, waits 13% and the model's own time 11%. A run's merge took 21 to 55 minutes until 01:41 on 21 Nov and 0.1 to 14 after. The longest sessions were long because of their commands and waits, not the model's time. Probably true, not tested: the share of a merge spent in its test command, as opposed to its rebase and push. [Record](../../../.orchestrate/evidence/GATE-TIME/M10/record.md).
- 2026-11-21 M10 fix round after the first review. I removed the closing sentence on `agent_loop.py check` taking "about 10 to 12 minutes each time", which no table supported. The script now counts a lock wait only for the process the session was waiting on: the awaited job, found by worktree, time and pid, or a foreground command that asked for the lock itself. This moved the reviewer's two cases, 2.8 minutes in DEAD-CODE M1 and 9 seconds in GATE-TIME M6. Lock waits went from 46.7 to 43.7 minutes, and the record's figures were updated to match. The record was regenerated and its tables match a fresh run. I didn't split the merge into its test command and its rebase and push (Suggestion 3).
- 2026-11-21 M10 second fix round. In the record's last paragraph, the three savings sentences said "at most X from the median session". They now say what each figure is: the median, mean and largest, over the sixteen sessions, of what that saving would take off each session. The figures and tables are unchanged, and the tables match a fresh run. I added a note that a line is placed by the heaviest command on it (Suggestion 3). I didn't split the merge (Suggestion 2).
- 2026-11-21 M12 built. The rules `limit-exempt`, `main-tier` and `test-binary` enter at 12, 15 (ten list entries, five `long:` tests) and 43, the last as the lines of the new `.config/unplanned-test-binaries.txt`. A wide override, a default limit over 60 s, an unnamed unlisted test target and a list line whose target is gone are refused outright, beside the counts. `./dev check` and `./dev check-all` close with the tests' summed time and the GPU-named tests' time and share.
  Engine change, small: outright refusals fail `check` and `tighten` before counts are compared, and a count refusal names only the lines the landing added. Targets are read from manifests as Cargo does: 275, the same set `cargo metadata` gives.
  Verified: the rule fixtures and the other script suites pass, and `./dev check-docs` in a scratch copy refused each case the items name and passed the helper module, the module file and an open item's `--test`. [Record](../../../.orchestrate/evidence/GATE-TIME/M12/record.md).
  For planners: a re-plan that drops the last check naming an unlisted target fails every merge until it is listed or named again, as the design accepts. Each landing that lowers a count runs `python3 scripts/shape_rules.py tighten`.
- 2026-11-21 M12 fix round after the first review. `test-binary` now counts a target as named only when the check's command selects its package (`-p`, `--package`, `--manifest-path`, a `cd` into it, or the workspace root). The rule went to version 2, and its list gained `thrum-render visibility` and `v1-game cooked_texture_quality`, so it now has 45 lines. GAME-SPLIT M3.2 names only `thrum-asset-gpu`'s future target of that name, so its landing removes the second line. `limit-exempt` now refuses a missing default `slow-timeout`, which is cargo-nextest's own and stops no test, and gives a sub-table default its own line.
  Also changed: a refusal no longer hides the other rules' errors; a count that falls is reported once; the summed-time line says doc tests aren't counted. I didn't take Suggestion 3 (an exempt name swapped for another), because the design defines the rule as a count.
  Verified: the rule fixtures (30) and the other script suites pass. In a scratch copy, `./dev check-docs` refused a deleted default, a 30 s × 4 sub-table, a new `thrum-core` `visibility.rs` or `conformance.rs` and the removed `thrum-render visibility` line. It passed a new file that an open item runs with `-p thrum-core --test`. [Trials](../../../.orchestrate/evidence/GATE-TIME/M12/fix-round-trials.log).
- 2026-11-21 M9 built, not yet merged. The thirteen tests outside the water scene with a median over 10 s in the 22 whole checks saved the day before `6cbcf8ab1` (the exempt list's eight and five off it) took 2.1 to 51 s alone; their 47 replacements take 0.07 to 6.9 s. Routes: one case to a test (the game's cooked rows and lent products, the sea's ambient, limits and forward cache); the smallest world (river step budget at 1 m cells, 43 solves of 672 cells; half the shore basin; a 600 m strip for the island; half-size edit meshes for the game's rebuild and supersession; 120 frames for the late-surface report); and the sea's duplicate `ambient(false)` run removed. The fetch-energy assertion fails on the half basin, so it keeps the full lake at its one sampled stage, with identical energies. No long test; the exempt list holds only M3's four (`limit-exempt` 12 to 4).
  Verified: every changed binary passes under cargo-nextest and under `cargo test`, where the game's split cases take turns behind a mutex in their file; side by side the game's cases share a group of two (`game-cooked-content`), 0.5 to 3.3 s each. Not done: the three whole runs of the check, stopped by the disk's 16 GiB floor. [Record](../../../.orchestrate/evidence/GATE-TIME/M9/record.md).
- 2026-11-21 M9 merged as `87e326a66` after the lead freed the disk; the first try failed in Clippy (an unused shared helper in `ambient_gpu` and a progress line outside a `#[test]` function), fixed with no assertion changed. Three `./dev check-all` runs on that commit, beside builders, all passed at about 233 s, 167 s of it in the tests: every test M9 changed has a median of 0.05 to 5.95 s, and no test outside the water scene ran over 10 s in any run. The slowest outside the water scene is the game's `a_fetched_generation_draws_like_the_mapped_store`, 8.8 s, which M9 did not touch. [Record](../../../.orchestrate/evidence/GATE-TIME/M9/record.md#three-whole-runs-of-the-check-m91).
- 2026-11-21 M13 built, merged as `09ca32b87`. A test is stopped at ten seconds; `./dev check` and `./dev check-all` run each stopped test once more with the same build, alone (`--test-threads 1`, after the others), and fail unless it passes then; the closing lines give its time side by side and alone. Other failures are not run again. `limit-exempt` refuses a default over ten seconds. The report code moved to `tools/xtask/src/nextest.rs`.
  Verified on `09ca32b87`: the three-test trial (always slow: stopped twice, check failed naming it; slow once: stopped, passed alone in 0.0 s, named; failing assertion: not run again); xtask unit tests and rule fixtures pass. Three `./dev check-all` runs beside builders (load 5 to 10) passed at 244 to 253 s; only the foam scene's `beach_births…` (all three) and `craft_trail…` (one) were run again, passing alone in 4.2 to 6.6 s. Slowest test outside the water scene: 9.5 s.
  Seen once, not in the three runs: `thrum-water-model`'s `surf_cut` test stopped side by side at a load near 10 and passed alone in 7.8 s. [Record](../../../.orchestrate/evidence/GATE-TIME/M13/record.md).
- 2026-11-21 M11 built. Each package's test files are modules of one target `it` (22 packages); 275 integration test targets became 119, and a whole run's test binaries 313 became 146. A fresh set's link and first run took 142 and 168 s at `a4bde1dda` and 80 and 85 s on the branch, the same method, at a higher load; the first-run share was about 1 s in all four, far below the planned third of a second a binary, and I don't know why. Every one of the 1,375 tests maps to one name now, and the eight overrides of `.config/nextest.toml` select the same tests. `./dev check-docs` fails a file under `tests/` that no target compiles. Bins with no test set `test = false`.
  Verified: `./dev check` on the branch; the name map, the overrides and the guard's tests and real-tree probe. [Record](../../../.orchestrate/evidence/GATE-TIME/M11/record.md).
  For the planner: thrum-render is not folded. Its main-tier line `features=creation-counters` names no binary, so `./dev long-tests` runs every thrum-render binary through `cargo test`, and with 39 files in one `it` process five GPU tests failed. Narrowing that line to the feature-gated binaries would let the rest fold. Six files that set `#[global_allocator]` also stay apart, a holder the item does not list.
- 2026-11-22 M11 fix round after the first review. Correction to the M11 entry: the first run is most of a fresh set's cost, not about 1 s. The first record timed `cargo nextest run --no-run` as the link, but nextest starts each new binary once after cargo finishes, so the first run sat inside that figure. Timed apart (`cargo test --no-run` for the link, then the first `nextest list`), on `a4bde1dda` and on the branch: link 23.3 and 25.1 s before, 13.6 and 14.1 s after; first run 198.0 and 210.6 s before (about 0.63 s a binary), 104.9 and 107.7 s after on `f2473ccb2`. Every later part is shorter than every earlier one.
  Also: the water scene's tests that restart themselves by `--exact` name now fail when the child runs no test, since libtest passes an unmatched name; and the three test files held only by `TEST-SUPPORT` M4, now Done, joined `it` (116 test targets, 143 binaries).
  Verified: the four new timings, the record's re-split of the first four from cargo's own times, and the restarted tests under the `gpu` lock. [Record](../../../.orchestrate/evidence/GATE-TIME/M11/record.md#m111-binaries-and-what-a-freshly-linked-set-costs).
- 2026-11-22 M3 built. The foam scene's ten-minute moored run is a long test, `ten_minutes_moored_on_the_sea_and_the_lake`, its body the old test's first loop; the wind sweep is `wind_sweep_raises_the_mean_foam_cover` in the merge tier. The two moored wake tests and the float off track are long tests with bodies unchanged, in `water-scene it`, now on the main-tier list with each fault written beside it. The beach births became three tests of one comparison each (calm, wind, lake share; Trade on the sea runs in two) and the shore film a fourth, every assertion kept. The cooked-island child now runs ignored tests and the parent prints its summary. The exempt list is empty; `main-tier` is at version 2.
  Verified at `7b8d2954a`: the long tests pass in release (moored foam 79.8 s, its child `running 1 test`, 1 passed; wake 21 s); three `./dev check-all` runs passed at loads 9 to 22, every water-scene test's median under 10 s (slowest the unchanged craft trail, 9.5 s) and none stopped.
  The float was made fast first: two ticks a frame kept its GPU answers and took 5 to 6 s alone, but was stopped at 10 s side by side in all three checks; three ticks a frame lost a third of its GPU answers. A nearer float needs the scene's layout in `src/floating/scene.rs`. The island lake wake test still holds query answers to the GPU wake before a merge. [Record](../../../.orchestrate/evidence/GATE-TIME/M3/record.md).
- 2026-11-22 M4 built. The mirror pool's half-float composition proof, its air and panel witnesses and Chrome's run of it are gone; `the_pool_prepares_and_draws` draws a frame filled by the pool with and without it on Metal and fails unless nine tenths of its pixels change. The cooked march's 431-line f64 transport test is replaced by one that draws two cooked 2×2×2 volumes (`tests/cloud-volumes/`) through `CookedAssets` under a Sun optical-depth field: zero density equals the sky's bytes, density under a thick cloud layer darkens it and is darker than with no cloud shade; `cooked_source` now asserts its cloud-factor replacement matched once. The scene-view hash test and `pre_record_source/` are gone; a default-features test compares, for the four air and shadow variants, the main shader under `Observer::new(0)` and `Observer::new(1)`.
  Verified on Metal: each new test passes; the pool test fails when the pool's draw is disabled, the cooked test fails when the Sun term's text no longer matches, with and without the new assertion. Chrome's `view` case passes with every comparison unchanged. [Record](../../../.orchestrate/evidence/GATE-TIME/M4/record.md).
  What `SCENE-VIEWS` checks no longer prove: M2.3's check (`pool_gpu`) no longer holds the pool's colour to `B + T_c · V` within the rounding allowance or the wrong-path misses, only that the pool draws; M3.1's check no longer runs the markers against M2.3's allowance in Chrome; M1.7's check (`scene_view_absent_gpu`, creation counters) no longer compares the no-view shader with its pre-module bytes, only with an idle declared slot, now in all four variants and without the feature.
- 2026-11-22 M5 built in part. `CONTRIBUTING.md` has a section, Tests and the check, with the three commands' tiers and times, the selection, the side-by-side run, the ten-second stop and long tests, the two rules for writing a test, the one `it` binary a package, the main-branch runs, hand runs and how to read the closing times; the commands table gains `./dev long-tests`. Verified: its hand-run lines for one file, one test and one long test each ran what they say.
  M5.1 is open: the 30 merges before the claimed commit, read from the checks the script saved, have a median `./dev check` of 383 s (6.4 minutes), over the five the item asks. The tests step is 272 s of it at the median: 180 s running the tests, 55 s building them and 47 s listing and first starts; the script suites take 48 s and the Clippy steps 20 s. Twelve of the 22 merges since the selection landed ran the whole workspace, nine because this module's own landings changed a shared input, and six of the ten subsets held the game's package, which reaches most tests. The four merges from M11's fix round on took 198 to 263 s. The two over ten minutes were a cold build (456 crates compiled) and a run whose tests took 266 s with 150 s of build. Main-branch checks now: `workspace-tests` 369 s, `long-tests` 1,027 to 1,154 s. The plan says to stop here: whether the span or the target changes is the planner's. [Record](../../../.orchestrate/evidence/GATE-TIME/M5/record.md).
- 2026-11-22 M5.1 rescoped, on the lead's decision about M5's block: "rescope M5.1 to judge only merges since b69c9812f, the point at which the merge check took its current shape, and keep the 30-merge figure in the record as the trend." Of the record's 30 merges, median 383 s, 26 came before the cut: eight ran before the selection, 25 before every package had one test binary, and the last was M11's own landing.
  Changed: M5.1's statement and question, the design's goal and its proof line, M5's note and the first assumption in the plan. M5.2 and the five-minute bar are as they were, and M5 still ends `BLOCKED` if the counted median is over the bar. The plan's notes under the eight milestones Done since M7 shrank to their review links.
  The smallest honest sample is five merges whose check ran tests. If a typical check took over five minutes, five with none over would turn up at most once in 32 times, four once in 16. A landing that runs no test (M5's own, `14a4a7c83`, 75 s) shows nothing of the tests' cost, so it is listed and not counted.
  At `7adb98d98` four are counted, all this module's landings on one day: 224, 198, 263 and 222 s, the last two the whole workspace. M5 waits for one more merge whose check runs tests, which will be another module's. Whatever that one takes, the median of five will be 222 to 224 s; counting M11's own landing before the cut, 554 s, would not move it either.
- 2026-11-22 M5.1's pass rule changed, for the eighth design review's Must Fix: the design gave 1 in 32 as the reason five merges are enough, which holds only when none of the five is over five minutes, while M5.1 passed on a median, which two of five over would pass one time in two. The rule is now a count: of the merges counted, no more took over five minutes than would turn up once in 32 times if a typical check took over five. That is none of five to eight, one of nine to eleven, two of twelve or thirteen. A sample inside its limit has a median of five minutes or less, so the median is still reported and no longer decides.
  Kept: the five-minute bar, the span from `b69c9812f`, the trend, both `BLOCKED` endings and the ban on landing a merge to be counted. New: a sample over its limit whose median is five minutes or less is too small to tell, so M5 ends `BLOCKED` to wait for more landings, where a counted median over five minutes still sends the plan back. The design says the figure is for one count of independent merges: counted after every landing up to the nineteenth, a false pass turns up about once in 15 times. [Script](../../../.orchestrate/evidence/GATE-TIME/planning/sample_limit.py).
  The four merges counted at `78419157d` took 198 to 263 s, so one more landing that runs tests and takes five minutes or less closes M5.1. One over five minutes means four more, none over.
  Suggestions taken: a merge is counted by the check's own `selected:` line (1); the record says how many counted merges are this module's own and how many selected the whole workspace (2); `.config/unplanned-test-binaries.txt` is everyone's file and the guard rules' interface row says who takes a line off it; M5.2 names the `cross-target` check; mechanism 9 says shared setup is on disk (3). Not taken: `TEST-SUPPORT`'s design row that names `GATE-TIME` M5 for the draw-probe pass, because one word in a finished module's design would send it back for review.
- 2026-11-22 M5 against the amended M5.1. `CONTRIBUTING.md` now names the main-branch check `cross-target` in its table and in "After the merge, on main", and its `./dev check` row quotes the trend (6.4 minutes over the 30 merges before `14a4a7c83`) and the merges from `b69c9812f`. M5.2 is `pass` again.
  M5.1 stays open: from `b69c9812f` on, four merges ran tests (`b69c9812f`, `352e84cf2`, `c538155f2`, `d96b41b77`, 198 to 263 s, none over five minutes, median 223 s, all four `GATE-TIME`'s own, two the whole workspace); `14a4a7c83` and this landing selected no Rust test binary and are listed, not counted. M5 waits for at least one more landing that runs tests and takes five minutes or less; none was made to be counted. [Record](../../../.orchestrate/evidence/GATE-TIME/M5/record.md).
- 2026-11-24 Planned M14 before M5. `workspace-tests` logs at `024514` (`df2667cf`), `035431` and `040003` (both `6f6e5eff`) show different CPU and GPU cases timing out on the serial rerun. Both named commits only edit `STATUS.md`. M13 (`ad044caea`) introduced the shared 10-second cutoff. M14 keeps it in the merge check and plans 30 seconds for the workspace rerun, with a loaded proof. The `024514` log also shows a separate assertion failure in `v1-game::it cooked_material_gpu::a_burst_during_a_compile_compiles_only_the_outstanding_and_the_newest_request`.
- 2026-11-24 Design review Must Fix 1. M14.2, the design and the evidence checker instructions now accept a real passing rerun above ten and within thirty seconds from the full `./dev check-all` or a focused replay on the same fixed revision. The replay must exercise the production timeout, exact-case serial retry and verdict. The proof still requires a passing full check, all six incident cases and comparable CPU and Metal contention.
- 2026-11-24 M14 gives only the serial timeout pass of `./dev check-all` a 30-second limit. Both initial passes and both attempts of the merge check keep the 10-second limit. The runner reports serial passes over ten seconds and still fails on assertion failures, missing results, runner errors and repeat timeouts.
  Verified at `31811b719` on the M3 Max. The full workspace check passed under CPU and Metal contention, with 16 serial retries and 15 passes above ten seconds. Five incident cases passed on that run's serial retry. The foam case passed in the focused replay before later failures in other cases. Both item checks and the checker refusal controls passed. [Record](../../../.orchestrate/evidence/GATE-TIME/M14/record.md).
- 2026-11-24 The pre-rollout M5 sample missed the five-minute median at 404.6 seconds, with 37 of 45 over the target. The median test build took 142.0 seconds for slow checks and 12.7 seconds for checks at or under the target. M15 now lands a bounded Cargo cache for the configured merge check before M5 judges the first 20 eligible landings after activation. The earlier samples and the verified contributor-guide work stay in the M5 record. [Handoff](../../../.orchestrate/evidence/GATE-TIME/M5-handoff.md).
- 2026-11-24 M15 design review Must Fix 1. Admit only checkouts whose committed revision represents the caller's check inputs. M15.1 requires the configured command to run a failing local assertion in the caller's worktree with the cache warm and pass after the file is restored.
- 2026-11-24 M15 design review Must Fix 2. Configure `THRUM_MERGE_VERIFY=1 ./dev check` so older launchers receive the ordinary argument list. M15.3 requires a passing pre-M15 replay with the exact configured invocation used by broken-main diagnosis.
- 2026-11-25 WP15 adds an opt-in Cargo cache for the configured merge check on macOS. A leased detached
  checkout preserves the ordinary Cargo layout. Callers with local changes or incompatible inputs run their
  ordinary check in place. The contributor guide records the cache location, disk limits and bypass.
  Verified on the Mac with two singleton replays and one batch. The matched warm and fresh medians were
  107.192 s and 497.641 s end to end, with test builds of 1.04 s and 124 s. The committed and local assertion
  failures propagated, their restorations passed, and the pre-launcher revision `d96b41b77` passed the exact
  rollout command. [Mac qualification and rollout record](../../../.orchestrate/evidence/GATE-TIME/WP15/record.md).
- 2026-11-25 WP15.1 review repair. Cache admission now accounts for inherited rustfmt and Clippy
  configuration and keeps checkout-dependent Cargo tools and flags in the caller's worktree.
  Verified on the Mac with the real launcher. The inherited formatter configuration returns the
  caller's exit 1, the caller-relative linker returns its exit 0, and clean inputs still use the warm
  cache. [Review repair evidence](../../../.orchestrate/evidence/GATE-TIME/WP15/review-fix.md).
- 2026-11-25 WP15 second review repair. The cache fixtures now isolate admission inputs from the
  developer's environment. Mac discovery passed with ambient `RUSTFLAGS=-Cdebuginfo=1`, with several
  combined overrides and with the default environment. An explicit flag still goes to the ordinary
  caller unchanged on fallback. [Mac evidence](../../../.orchestrate/evidence/GATE-TIME/WP15/ambient-flags-repair.md).
- 2026-11-28 Planner: the main-branch check `long-tests` failed in five of nine runs from 27 November 15:07,
  in `thrum-render`'s library tests with `creation-counters`, with `TimestampQuerySetsExhausted` from the
  native provider tests, and passed on the same commits when run again. Nothing leaks and the engine's pool is
  not too small: three provider tests hold 17, 17 and 12 of Metal's 32 for a process, the library tests' own
  cap still assumes 8 for the heaviest, and `./dev long-tests` is the one command that puts a binary's tests
  in one process. New WP16, before WP5, runs the tests behind a Cargo feature each in a process of its own
  (design, mechanism 16). One assumption was added. No other module's item changed.
  [The runs](../../../.orchestrate/evidence/GATE-TIME/WP16-plan/README.md)
- 2026-11-28 Planner: WP14 and WP15 are Done by the record (24 and 25 November), so the plan file keeps their
  headings and reviews only. Their builder notes are gone from it: the mechanisms are in the design
  ([workspace reruns](DESIGN.md#workspace-reruns-under-builder-load),
  [the Cargo cache](DESIGN.md#cargo-cache-for-merge-verification)) and their records are in
  `.orchestrate/evidence/GATE-TIME/WP14/` and `WP15/`.
- 2026-11-28 WP16 design review, Must Fix 1. Mechanism 16 and WP16.1 now compare each qualification run's
  passing test names by binary against the same revision's non-ignored inventory with the profile filter
  disabled. Each renderer run must show passes for all three native provider tests from the incident.
- 2026-11-28 WP16 design review, Must Fix 2. The fast xtask command-construction test is the merge guard.
  The five renderer runs and four other feature-line runs are WP16's one-time Mac qualification record.
  The scheduled `long-tests` check continues device coverage on main. Took the reviewer's suggestion to
  verify in `long_tests()` that a missing or outdated nextest stops execution before the first long binary.
- 2026-11-28 Planned WP17 before WP16. Merge logs `1b74202a8e22401a813258fe-*-1795866564151477000` and
  `21bba2010cede89fda69e944-*-1795866627884064000` in the common Git directory's `orchestrate/checks/`
  show 63 and 68 timeouts, with four still timing out in each serial pass. WP17 applies WP14's 30-second retry
  to merges and qualifies it under overlapping checks. WP16 resumes its caster-dependent work separately.
- 2026-11-28 WP17 design review, Must Fix 1. Mechanism 17 and WP17.1 keep the ten-second serial profile
  on a quiet Mac. The runner may select the longer profile when it observes another run executing tests.
  Each pass above ten seconds needs overlap during its own retry. The fixtures require opposite merge
  verdicts for the quiet and contended fifteen-second cases, including when overlap ends earlier in the queue.
- 2026-11-28 WP17 design review, Must Fix 2. Mechanism 17 and WP17.2 time the configured check on WP17's
  whole-workspace selection from launcher entry to successful exit within 1,800 seconds. Its own retry
  queue must spend at least 227 seconds running serial tests, the smaller incident's 227.671 seconds
  rounded down. Focused replay may still prove an individual case or recovery. The suggested update to
  seam ruling 14 and the shared runner row is deferred to the project planner because the row serves other modules.
- 2026-11-28 WP17 final design review, Must Fix 1. Mechanism 17 selects the timeout before each serial retry.
  WP17.1 exercises a worker that starts testing during A and remains active throughout B. B's single retry
  completes at fifteen seconds under load and stops at ten in the quiet replay. WP17.2 retains the Mac runs.
- 2026-11-28 WP17 Must Fix 1, fixture proof. Mechanism 17 and WP17.1 fix A and B's simulated durations across
  both replays and derive each result from the dispatched command's profile. Reusing A's ten-second profile for
  B now produces a timeout in the loaded replay and fails the item even if the verdict code observes overlap.
- 2026-11-28 WP17 design review, Must Fix 1. Mechanism 17 and WP17.1 let an observation during a running
  retry extend that same attempt to thirty seconds total. The fixture now includes a worker idle at B's
  dispatch that resumes one second later. B reaches its pass or assertion at fifteen under load and stops
  at ten in the quiet replay. Each outcome follows the dispatched profile and the runner's stop. WP17.2
  checks the timestamp of the qualifying observation in the planned Mac qualification.
- 2026-11-28 WP17. The Mac merge retries each stopped case once, allowing up to thirty seconds only after
  observing another test run during that retry's first ten seconds. The live deadline fixture and
  limit-exempt guard passed. The warm Mac Metal merge check passed in 1,626.645 s with 124 exact retries
  and 977.413 s of serial test execution. All five incident cases passed. The 16-case quiet comparison
  used one parallel invocation per arm. The cold deadline miss and the corrected comparison setup are
  recorded with the [WP17 evidence](../../../.orchestrate/evidence/GATE-TIME/WP17/record.md).
- 2026-11-28 WP16. The main tier runs each non-ignored feature test in its own Nextest process with a
  120-second hang guard and zero retries. On Mac Metal, five consecutive renderer runs matched all
  610 inventory entries and included the three native provider cases each time. The V1 game, both
  asset probes and clouds matched their complete inventories. The renderer runs took 24.420 to 38.316 s
  each within Nextest, excluding builds. [WP16 evidence](../../../.orchestrate/evidence/GATE-TIME/WP16/published/record.md)
- 2026-11-28 WP5 replanned after the [handoff](../../../.orchestrate/evidence/GATE-TIME/WP5-handoff.md). The first WP15 window indicated 439.8 s median and 16 of 20 over 300 s, with 17 selections inferred after log rotation. WP18 retains the proving logs, WP19 keeps reusable build products, WP20 shortens the fixed check steps and WP21 reduces contention and serial retries. WP5 scores the first 20 ordinary Rust landings after WP21 activation at the original bounds. WP5.2 retains the guide proof on `b88cff4af`.
- 2026-11-28 Design review, Must Fix 1. WP18.1 uses the WATERS pair of successful checks to prove which
  duration verified a push. Its reuse fixture separates the second timed row from the later memo write.
  Removing the evidence that identifies the memo leaves the push unresolved.
- 2026-11-28 Design review, Must Fix 2. WP21 admits first-pass work before test execution. WP21.1 measures
  both runs' active weight as B joins a full 14-slot run and gets eight slots for its water case. Admission
  waits count toward command wall time and the test gets its ten seconds from execution.
- 2026-11-28 Design review, Must Fix 3. WP21.2 compares retries against the measured WP20 pair. A positive
  baseline must improve in count and seconds. A zero baseline must stay at zero. Both require the same
  cases to pass and a shorter time from first dispatch to last exit.
- 2026-11-28 WP18 archives each configured Mac merge check and binds the retained streams to its orchestrate
  timed row. The WATERS overlap replay recovered the 377.7 s invocation for both pushes and left the reuse
  unresolved when its memo evidence was removed. The configured `thrum-audio` check passed in 570.8 s on the
  busy-cache fallback and reconciled after ordinary log rotation. The four window fixtures passed their expected
  verdicts. WP5 will measure the post-activation population.
  [Mac evidence](../../../.orchestrate/evidence/GATE-TIME/WP18/record.md)
- 2026-11-28 WP18 review fixes. The reader requires a merge lock that covers the possible push interval, treats
  pathless successes as possible memo sources, and checks the launcher and rounded ledger bounds at activation.
  The collector keeps exclusion evidence while the window is pinned and recovers delayed bindings before log
  rotation. The five reviewer probes, public overlap replay, four window fixtures and real Mac archive all
  reconciled. [Review fix evidence](../../../.orchestrate/evidence/GATE-TIME/WP18/review-fixes/record.md)
- 2026-11-28 WP18 second review fixes. The reader considers complete success archives whose timed bindings are
  missing. The WATERS replay leaves the reused push unresolved without its original timing or spanning memo.
  While activation stays pinned, the collector applies routine age and byte limits beyond the fixed window.
  The Mac replay preserved the same 20 observations and their pre-activation exclusion after pruning.
  [Second review fix evidence](../../../.orchestrate/evidence/GATE-TIME/WP18/round-2-fixes/record.md)
- 2026-11-28 WP18 third review fixes. The Mac collector survived removal of its launching worktree, completed
  its first pinned prune and observed the next memo. An unresolved early push kept its scoring slot while
  routine age and byte limits applied after the latest possible window end. The overlap, four reader
  fixtures and rotated Rust archive reconciled again.
  [Third review fix evidence](../../../.orchestrate/evidence/GATE-TIME/WP18/round-3-fixes/record.md)
- 2026-11-29 WP19 retained common Cargo products under the 8 GiB cap and reserved 10 GiB of cold build headroom
  above the 30 GB free-space floor. The paired Mac checks passed identical inventories. Median workspace test
  build fell from 286.50 s to 93.26 s and median command wall time from 1,145.35 s to 831.74 s. The ignored-path
  caller build also improved, and the assertion, low-space and busy-lease proofs preserved the caller verdict.
  The broad pair used four test threads after default-concurrency timeouts.
  [Mac measurements and verdicts](../../../.orchestrate/evidence/GATE-TIME/WP19/record.md)
- 2026-11-29 WP19 review fixes preserve inherited Cargo debug settings and reserve 14 GiB for build
  growth above the 30 GB free-space floor. Both matched broad Mac runs passed the same 2,145 workspace
  cases and four draw-probe cases after ordinary narrow checks at the 8 GiB cap. Across both transitions,
  median test build fell from 299.50 s to 92.645 s, and median command time fell from 1,666.965 s to
  1,045.435 s. The full package check passed.
  [Caller and disk proof](../../../.orchestrate/evidence/GATE-TIME/WP19/review-fixes/wp19-1.md) ·
  [Matched timings](../../../.orchestrate/evidence/GATE-TIME/WP19/review-fixes/wp19-2.md)
- 2026-11-29 WP20 runs the repository and baseline guards and script suites beside the serial
  Cargo steps. Narrow and whole-workspace checks passed on mac-metal, including the applicable
  draw-probe cases and the failure-path fixture. Narrow median wall time fell from
  584.0 s to 457.9 s (21.6% lower) and the matched caller-local broad pair from
  1,143.2 s to 836.4 s (26.8% lower). Cached broad retry failures remain in the record.
  [Coverage](../../../.orchestrate/evidence/GATE-TIME/WP20/coverage.md) ·
  [Timing evidence](../../../.orchestrate/evidence/GATE-TIME/WP20/record.md)
- 2026-11-29 WP20 review follow-up. The detached game keeps both Cargo locations in its
  staging directory. The real override probe and both scheduler fixtures passed on mac-metal.
  Broad matched wall time fell from 1,929.3 s to 1,687.1 s (12.6% lower) at comparable workspace first-pass load.
  The verified narrow median remains 584.0 s to 457.9 s (21.6% lower).
  [Coverage](../../../.orchestrate/evidence/GATE-TIME/WP20/review-fix/coverage.md) · [Timing](../../../.orchestrate/evidence/GATE-TIME/WP20/review-fix/record.md)
- 2026-11-30 WP21 applies shared first-pass admission to the configured Mac merge runner. The Mac proof
  measured a peak of 14 slots, a passing late weight-eight case and capacity recovery after a participant died.
  Four crate-root SDK examples now run standalone so Rustdoc can group the other compatible examples.
  All 762 SDK doctests passed with the same inventory and verdict modes.
  [Admission](../../../.orchestrate/evidence/GATE-TIME/WP21/admission.md) ·
  [Doctest verification](../../../.orchestrate/evidence/GATE-TIME/WP21/doctest-grouping.md)
- 2026-11-30 WP21 measures cache recovery from test artifacts in one pass and verifies the retained total
  before releasing the lease. The Mac fixture reached the same cap and retained the same files with one
  full scan instead of 40. The external game rules suite runs beside the other check steps using its
  private build directory. Scheduler tests verified that each lane starts and propagates its failure.
  [Cache verification](../../../.orchestrate/evidence/GATE-TIME/WP21/cache-trim.md)
- 2026-11-30 WP21's three configured Mac transitions passed the same cases and guards as the first
  integrated trial. The warm shared-cache narrow selection took 209.452 s, the caller-local medium
  selection took 197.543 s and whole-workspace fallback took 564.786 s. The median was 209.452 s.
  [Mac transition coverage and timing](../../../.orchestrate/evidence/GATE-TIME/WP21/integrated-qualification.md)
- 2026-11-30 WP21 found that the archive fixture's synthetic 12 s interruption could put the
  ledger start after the real archive start under builder load. The fixture now records its
  observed start and duration. The Mac fixture passed with and without a 13 s delay at the
  interruption gate. [Standard fixture](../../../.orchestrate/evidence/GATE-TIME/WP21/retained-fixture-standard.log) ·
  [Delayed replay](../../../.orchestrate/evidence/GATE-TIME/WP21/retained-fixture-delay-fixed.log)
- 2026-11-30 WP21 passed the matched Mac Metal V1 game and SDK pair with identical case
  inventories and all four configured exits green. First dispatch to last exit fell from
  196.196 s to 176.879 s. First-pass timeouts fell from seven to five and combined serial
  retry wall time fell from 16.720 s to 14.260 s.
  [Loaded Mac comparison](../../../.orchestrate/evidence/GATE-TIME/WP21/pair-v1-native-warm/record.md)
- 2026-11-30 WP21 review follow-up placed each admitted test in a separate process group and stopped the group
  on the first-pass deadline or cancellation. On the M3 Max, the review reproducer's helper stopped at the
  timeout, a queued weight-14 case acquired capacity after timeout, cancellation and parent exit, and the
  late-join and WP17 fixtures passed at `fe396cd05`.
  [Mac admission and cleanup proof](../../../.orchestrate/evidence/GATE-TIME/WP21/requalification/admission.md)
- 2026-11-30 WP21 repeated the warm V1/SDK Mac pair with the timeout cleanup. Both arms passed the same
  inventories. Pair wall time was 535.570 s with stock scheduling and 433.031 s with admission. Timeouts
  fell from 43 to 25, and exact retry wall time from 173.423 s to 113.395 s. The phase-by-phase load
  record shows comparable load in the retries and higher stock load leading into the first pass.
  [Matched Mac pair](../../../.orchestrate/evidence/GATE-TIME/WP21/requalification/pair/record.md)
- 2026-11-30 WP21's three Mac transition replays passed with matching baseline cases and guards at 255.907 s
  median. The full-workspace fallback passed in 588.565 s after recovering 70 first-pass timeouts. The replay
  recorded four to five other builder worktrees and overlapping outside checks. The stronger load evidence
  follows the original activation, whose boundary still governs WP5.
  [Integrated Mac qualification](../../../.orchestrate/evidence/GATE-TIME/WP21/requalification/integrated.md)
- 2026-11-30 The lead revised WP21.2 and WP21.3 because “the owner wants the fastest suite possible, proof proportional to risk and no invented gates.”
  WP21.2 accepts paired runs with outside load recorded per arm and a gain at similar load, shown directly, with load-binned or interleaved repeats, or by an explicit lower bound.
  The retained pair passed every case and improved from 535.570 to 433.031 s, 43 to 25 first-pass timeouts and 173.423 to 113.395 s of serial retry. It supplies the raw results but leaves the load-adjusted gain open. Of the observed gain, 61.539 s accrued before the V1 first pass, when WP20 faced heavier outside load. Outside work still differed during the first pass that produced most timeouts. The remaining 41.000 s therefore does not establish a lower bound. [Paired runs](../../../.orchestrate/evidence/GATE-TIME/WP21/requalification/pair/record.md) · [Phase audit](../../../.orchestrate/evidence/GATE-TIME/WP21-review/timing-round2.log)
  WP21.3 accepts qualification on either side of activation when it runs the code being merged. All three transitions passed under representative load with a 255.907 s median, qualifying the reviewed runner at `70a34fb8602f`. WP5 counts from the original push `33782e2c9e82` at 07:23:48 UTC. [Loaded replay](../../../.orchestrate/evidence/GATE-TIME/WP21/requalification/integrated.md) · [Activation](../../../.orchestrate/evidence/GATE-TIME/WP5/post-WP21/activation.json)
  WP21.1’s Must Fix stands. The admitted test must still reach its execution deadline and release its lease if its wrapper dies. [WP21 review](../../../.orchestrate/evidence/GATE-TIME/WP21-review.md)
- 2026-11-30 WP21 delegated each admitted case to a separate deadline supervisor. On Mac Metal, killing only
  Nextest's wrapper left the active lease in place until the test and its descendant stopped at the original
  ten-second deadline. A queued 14-slot case then passed without manual cleanup. The same build passed the
  late-join, cancellation, parent-death and WP17 item checks.
  [Mac deadline and lease proof](../../../.orchestrate/evidence/GATE-TIME/WP21/deadline-supervisor/admission.md)
- 2026-11-30 WP21 repeated the three configured Mac transitions with the deadline supervisor and matching baseline
  cases and guards. The narrow and medium commands overlapped for 113.567 s. The workspace fallback passed on
  an unchanged candidate replay after 40 exact serial retries. The three complete clocks had a 296.052 s
  median. The original WP5 activation still governs its observation window.
  [Mac qualification on the supervisor build](../../../.orchestrate/evidence/GATE-TIME/WP21/deadline-supervisor/qualification.md)
- 2026-11-30 WP21 recovered the outside-load comparison by interleaving stock and supervisor replays of
  the 176 renderer GPU/Metal cases and 72 engine-water cases. In the compared load ranges the supervisor
  finished in 24.959 s versus 33.553 s, with zero versus one first-pass timeout and zero versus 3.272 s of
  exact serial retry. Both selections passed with the same inventories. The lone control retained peak
  weight 12. The full V1/SDK comparison and every replay remain in the evidence.
  [Loaded Mac pair](../../../.orchestrate/evidence/GATE-TIME/WP21/deadline-supervisor/pair.md)
- 2026-11-30 WP21.2 repeated the complete V1/iOS and SDK checks on the M3 Max in WP20–WP21 order twice.
  All arms passed the same 398 cases, with pair wall time, first-pass timeouts and exact retry time decreasing
  in both repeats. In repeat 1 the capture fixtures ran at comparable measured outside CPU and test-worker
  counts. Giving stock the fastest observed early Apple Tile fixture and final script tail still leaves
  a 4.931 s gain at the admitted arm's measured exit.
  [Configured Mac proof](../../../.orchestrate/evidence/GATE-TIME/WP21/configured-repeat/interleaved-sdk/record.md)
- 2026-11-30 WP5 replan. The frozen post-WP21 audit at `c7d300fb0` had 13 overruns in 14 landings,
  all on caller-local verification. WP22 qualifies the water tests’ default store change on matched
  Mac checks and prepares retention for a second window. Its first enabled main push sets the new
  WP5.1 boundary. The original miss and the guide work at `ee1a0e1110dd` remain available to WP5.
  [Builder’s handoff](../../../.orchestrate/evidence/GATE-TIME/WP5-handoff.md)
- 2026-11-30 Design review, Must Fix 1. WP22.1 now requires the next eligible configured check to enter
  the detached cache on both the singleton builder and batch merge routes after a legacy-only fallback.
  The proof traces each ordinary caller through cutover and checks file preservation and the caller-local
  verdict with an additional ignored file under `examples/water/target`.
- 2026-12-01 WP22.2 now qualifies cache reuse from Cargo build records on the shared Mac. Stock compiled
  329 then 1 distinct package/version pairs through first dispatch. WP22 compiled 42 then 41
  after counting Cargo messages prefixed by concurrent progress dots. Both trials' failed
  checks remain recorded. WP23 takes the supervisor permission error and sustained retry timeouts.
  WP5 measures whole-command time from the original WP22 cutover boundary.
  [Recount and paired records](../../../.orchestrate/evidence/GATE-TIME/WP22/cargo-qualification.md)
- 2026-12-01 Plan closeout for completed packages. WP18–WP21 delivered the window reader, bounded cache
  reuse, guard scheduling and shared test capacity. Their reviews are linked from the plan. Earlier planning
  assumptions about test tiers, reference tests, binary counts, retry limits and disk headroom are recorded
  with their mechanisms in the [design](DESIGN.md#mechanisms). WP23 follows up on the observed retry exhaustion.
- 2026-11-30 WP22 moved the default water test products to the workspace target. The configured
  launcher preserves the two recognized legacy products under the caller's workspace target as a
  unit and admits a legacy-only caller to the detached cache. Additional caller inputs keep the
  configured invocation local. The Mac fixture checks both caller paths and the local verdict.
  The window collector retains independent activation markers and Git evidence for exclusions
  while routine records expire. [Mac fixtures](../../../.orchestrate/evidence/GATE-TIME/WP22/item-checks.json)
- 2026-12-01 WP22 landed at `5ad6df8c9` after the configured Mac verification passed for the
  GAME-SDK and WP22 group. Both production callers admitted a warm detached check after their
  legacy-only fallback. The singleton also recorded an intervening busy fallback with both
  relocated products intact. The running collector pinned the enabling push and retained the
  original post-WP21 activation. Cargo compiled 330 package/version pairs on stock and 83
  on the correction (review-corrected recount) across the two archived transitions through first dispatch.
  [Caller traces](../../../.orchestrate/evidence/GATE-TIME/WP22/river-proof.md) · [Collector](../../../.orchestrate/evidence/GATE-TIME/WP22/retention-proof.md) · [Cargo comparison](../../../.orchestrate/evidence/GATE-TIME/WP22/cargo-qualification.md)

- 2026-12-01 WP22 review repair. The launcher checks both legacy products against their qualified
  byte digests before relocation. Routine expiry now retains the publication lock and completion
  rows used to bind the final push. Both reviewer probes and the Mac regression checks passed.
  [Caller](../../../.orchestrate/evidence/GATE-TIME/WP22/review-repair/river-proof.md) ·
  [Retention](../../../.orchestrate/evidence/GATE-TIME/WP22/review-repair/retention-proof.md)
- 2026-12-01 WP22 second review repair. Reflog collection now applies the same push retention
  ranges as routine pruning. The Mac regression retains publication order after expiry, restart
  and a same-second backfill, with both protected 20-landing audits unchanged.
  [Mac reflog proof](../../../.orchestrate/evidence/GATE-TIME/WP22/reflog-repair/retention-proof.md)
- 2026-12-01 WP23 reproduced Darwin's deadline signal returning `EPERM` after the child exited. The
  supervisor preserves the waitable child status through process-group cleanup and names the case and
  operation when permission is genuinely denied. The named plunge case and Mac lifecycle fixtures passed.
  [Supervisor proof](../../../.orchestrate/evidence/GATE-TIME/WP23/WP23.1.md)
- 2026-12-01 WP23 sends each configured exact retry through the same weighted admission queue as the
  first pass. The retry clock and fresh WP17 overlap observation begin after admission. In the Mac
  resource-stall replay both stock retries timed out, and the original standing-film and waterfall-sheet
  tests passed after admission. Native-load replays and the assertion and repeat-timeout controls are
  recorded separately from the injected resource stall.
  [Exact retry proof](../../../.orchestrate/evidence/GATE-TIME/WP23/WP23.2.md)
- 2026-12-01 WP23 review repair. Both original water tests exhausted the retry under real concurrent
  Metal test work. Mac process samples found both tests and a competing case in Metal pipeline or
  shader compilation. The exact retry now reserves thirteen of fourteen slots before starting its
  execution clock. In the paired Mac replay both cases passed with a real peer still running, while
  the reviewed runner timed out on standing film. Admission added wall time.
  [Native contention proof](../../../.orchestrate/evidence/GATE-TIME/WP23/review-repair/WP23.2.md)
- 2026-12-02 WP23 merge follow-up. The workspace gate found the same Darwin group-signal error
  after a passing river case. The supervisor now rechecks a denied group signal briefly before
  failing. It preserves the child status after successful cleanup and still fails a persistent denial.
  [Mac case and fixture record](../../../.orchestrate/evidence/GATE-TIME/WP23/WP23.1.md)
- 2026-12-02 WP5 replan after the post-WP22 window missed at 14 rows (578.4 s median, 12 over 300 s). Its logs
  show every check compiling 30 to 44 of 47 workspace packages before first dispatch, because the 8 GiB cap
  evicted each check's test units. The guard lane had a 282.3 s median and passed 300 s alone in six of 14.
  Five checks ran the whole workspace for a fixture that only a script reads. WP24 selects test data and script
  suites by what reads them. WP25 keeps the test build between checks, adds the `post-WP25` window and lets
  the reader exclude a settings-only push. WP5.1 counts from WP25's enabling push, and WP5.2's verified guide
  at `16c167f35f50` is kept. Broad landings that reach the 691 GPU-named tests are not addressed.
  [Handoff](../../../.orchestrate/evidence/GATE-TIME/WP5-handoff.md) · [Post-WP22 record](../../../.orchestrate/evidence/GATE-TIME/WP5/dec02-frozen/post-WP22/record.md)
- 2026-12-02 Design review at `f45d4bb4f671` asked for three changes. WP25.2 excludes an unbound push only
  when it changes `ORCHESTRATE.md` alone. WP25.1 judges one qualification pair whose candidate no outside
  package takes as a build input. WP24 rewrites every statement of the suite rule, held by the new WP24.3.
  [Review](../../../.orchestrate/evidence/GATE-TIME/design-review.md) · [What changed](../../../.orchestrate/evidence/GATE-TIME/design-revision-f45d4bb4f671.md)
- 2026-12-02 WP24 selects Rust tests by declared root fixture readers and script suites by their inputs.
  Shared inputs and `./dev check-all` still select every suite. The Mac item checks and both scoped
  checks passed. The full command launched all 28 eligible suites. Five fixture-triggered whole-workspace
  selections disappeared across the 14 archived landings. The replay measures omitted historical suite work,
  not a wall-time saving.
  [Rust readers](../../../.orchestrate/evidence/GATE-TIME/WP24/WP24.1.md) ·
  [Suite dispatch](../../../.orchestrate/evidence/GATE-TIME/WP24/WP24.2.md) ·
  [Policy](../../../.orchestrate/evidence/GATE-TIME/WP24/WP24.3.md)
- 2026-12-02 WP24 review repairs. Game rules selects on the portable Clippy profile. Script selection
  follows package imports and checkout-backed file references without treating scratch filenames or
  plan text as dependencies. Check again prints the standing exclusions with their reasons.
  Verified the four counterexamples on the Mac and replayed all 14 frozen landings.
  [WP24.2 requalification](../../../.orchestrate/evidence/GATE-TIME/WP24/revision/WP24.2.md)
- 2026-12-02 WP24 follows the external game rules wrapper moved by GAME-SDK WP23. A wrapper-only
  change now selects the suite through its declared input outside `scripts/`.
  [Mac selector checks](../../../.orchestrate/evidence/GATE-TIME/WP24/revision/wrapper-selection-after.log)
- 2026-12-02 WP24 review repair. The selector follows checked-in subprocess operands assembled in
  a command helper. On the Mac, a scratch edit to the real checker selected the game rules suite
  even when its command factory returned a checkout-relative path. The earlier scratch filename
  exclusions held and all 14 frozen landings replayed.
  [WP24.2 evidence](../../../.orchestrate/evidence/GATE-TIME/WP24/review-fix-2/WP24.2.md)
- 2026-12-02 WP24 review repair. Source selection follows imported checkout roots through local path
  bindings, so a deleted script copied into a scratch repository still selects the suite that reads it.
  Verified the isolated deletion against the real Mac contributor CLI, with scratch-only filenames still
  excluded. All three WP24 item checks passed and all 14 frozen landings replayed.
  [WP24.2 Mac evidence](../../../.orchestrate/evidence/GATE-TIME/WP24/imported-root/WP24.2.md)
- 2026-12-02 WP24 diagnosis after four failed reviews, each on a new finding against WP24.2. The plan was at
  fault: the item asked for exactly the scripts a suite "loads or runs", which no reading of Python source
  gives. Mechanism 4 now derives the inputs under `scripts/` by name and errs toward running. WP24.2's
  statement, check and ask were rewritten; WP24.1 and WP24.3 are unchanged.
  [Reason and item history](../../../.orchestrate/evidence/GATE-TIME/WP24-plan/README.md) · [Fourth review](../../../.orchestrate/evidence/GATE-TIME/WP24-review.md)
- 2026-12-03 WP24 replaces path tracing with import and spelled-filename links, plus declarations for
  the two native matrix modules reached by bare names. Verified the collector-copy deletion, the six
  input audits, and actual scoped and full Mac suite dispatch. All three item checks passed. The 14
  frozen landings select the same suites as before, and the five fixture-only broadening cases stay fixed.
  [WP24 Mac proof](../../../.orchestrate/evidence/GATE-TIME/WP24/by-name/WP24.2.md)

- 2026-12-03 WP25 keeps a whole test build under a 15 GiB cap in a separate cache from pre-WP25 callers and
  pins the post-WP25 window beside the earlier two. Verified on the Mac: a whole check followed by a seven-package
  check compiled only thrum, thrum-cli and xtask before dispatch. The older launcher trimmed its own cache without
  changing any of the 299 retained test units. The three-window expiry fixture passed, and the frozen post-WP22
  reread found 14 landings, a 578.4 s median, 12 over 300 s and no gaps. This is not the WP5 timing verdict.
  [Cache proof](../../../.orchestrate/evidence/GATE-TIME/WP25/cache-proof.md) ·
  [Window proof](../../../.orchestrate/evidence/GATE-TIME/WP25/window-proof.md)

- 2026-12-03 WP25 review repair. Each unbound README now has its own one-path Git range, and all four unbound
  controls reserve slots. A separate fetch history restores the prior non-plan tree after a settings edit and
  still leaves a gap. On the Mac all 11 window tests passed, including three-window expiry. In-memory controls
  confirmed that both reviewer regressions fail the repaired suite. The original activation is unchanged.
  [Mac review repair proof](../../../.orchestrate/evidence/GATE-TIME/WP25/review-fix/window-proof.md)

- 2026-12-03 WP25 second review repair. Equal non-plan tree keys no longer prove a push was plan-only.
  The collector retains the full range, including changes restored before publication. On the Mac an unbound
  three-commit batch restoring a shared build input reserved a slot, so only 19 later landings counted. A
  genuine plan-only push did not use a slot. The proof and both outcomes survived routine expiry. Frozen
  post-WP22 retained its existing result.
  [Mac full-range proof](../../../.orchestrate/evidence/GATE-TIME/WP25/range-review-fix/window-proof.md)

- 2026-12-03 WP25 settings review repair. The collector records the configured command at every commit in an
  excludable settings push. The reader rebuilds endpoint-only proofs from Git when possible and leaves a gap
  when it cannot. On the Mac, two batches that restored a changed command reserved slots, leaving 18 counted
  landings after expiry. The original activation and frozen post-WP22 result were unchanged.
  [Mac settings range proof](../../../.orchestrate/evidence/GATE-TIME/WP25/command-range-review-fix/window-proof.md)

- 2026-12-04 WP5 cleanup defect. Replaced the deleted WP18 launcher with the tracked window reader.
  Both WP5 directories survived. WP25.2 used the frozen December 2 archive. WP5 uses those windows for
  historical comparison and replays its post-WP25 marker and inputs from `tests/fixtures/gate-time/post-WP25/`.
  Both audits count 19 landings through `c487c7312` and leave one unresolved push at `63330b8bc`,
  with one timed success and another success lacking a timed binding. WP5 stays parked on the original window.

- 2026-12-04 Design review at `53680402dc0e`, Must Fix 1. Preserved the post-WP25 miss through
  `c487c7312`, including the unresolved push `63330b8bc`. Eleven of 19 bound times exceeded 300 s
  and the lowest possible final median is 334.0 s. WP26 now overlaps the workspace test build and
  selected test execution, with paired Mac qualification on three archived changes before activation.
  WP5.1 judges the first 20 ordinary Rust landings after that enabling push at the original bounds.
  Took the wording suggestion in WP24’s design to distinguish a dotted module import from a spelled filename.

- 2026-12-04 Design review at `a862bf5f742d`, Must Fix 1. WP26.2 qualifies the runner when the
  three paired whole-command replays save time in total and the broad rebuild beats its control
  under comparable builder load. WP5.1 applies both five-minute bounds to the first 20 ordinary
  Rust landings after activation.
- 2026-12-04 Must Fix 2. WP26.2 compares the six elapsed times at review from the full command logs.
  WP14.2, WP22.2 and WP25.1 likewise use reviewer questions for their one-time run comparisons.
  WP25.2 now runs the tracked verifier on the bundled December 2 post-WP22 inputs. The bundle
  reproduces the full frozen audit through `8300f8a01`, with 14 landings, a 578.4 s median,
  12 over 300 s and zero gaps.

- 2026-12-04 WP14 requalification. The Mac runner guard passed on the original landing and on current main.
  The loaded Mac check at `d40cd4e34` exited zero at median load 40.7 with all 15 exact retries passing.
  Five incident cases passed those retries, and the warmed foam replay passed at load 46.9–47.8.
  The six-case replay reported the river chop recovery at 24.290 s after its ten-second stop.
  This requalifies the historical WP14 policy without changing WP17's subsequent merge overlap rule.
  [Runner inspection](../../../.orchestrate/evidence/GATE-TIME/WP14/runner-inspection.md) ·
  [Loaded qualification](../../../.orchestrate/evidence/GATE-TIME/WP14/record.md).

- 2026-12-05 WP22 requalification after the plan reset. The production implementation and its review
  repairs were already on main. Both production caller traces and collector markers were recovered.
  The original Mac logs show 329 + 1 pairs on stock and 42 + 41 with the fix, 247 fewer. The
  corrected count includes Cargo messages prefixed by progress dots. The caller and expiry
  fixtures passed. The failed historical trials supply build evidence only.
  [Caller](../../../.orchestrate/evidence/GATE-TIME/WP22/river-proof.md) ·
  [Cargo](../../../.orchestrate/evidence/GATE-TIME/WP22/cargo-qualification.md) ·
  [Retention](../../../.orchestrate/evidence/GATE-TIME/WP22/retention-proof.md)

- 2026-12-05 WP25.2 requalification after the plan reset. The Mac item check passed all 13 window
  tests. The original enabling push at `87c9ab352` agrees with the collector's marker, and the
  frozen post-WP22 audit reproduces 14 landings, a 578.4 s median, 12 over 300 s and zero gaps.
  [Window evidence](../../../.orchestrate/evidence/GATE-TIME/WP25/requalification/window-proof.md).

- 2026-12-05 WP25.1 Mac requalification. The 15 GiB cap evicted test units after
  a complete 18.83 GB build. The following check compiled ten unselected workspace
  packages. With an 18 GiB cap and rendered docs first for eviction, the passing
  whole-workspace and package-selected pair compiled all seven selected packages
  and zero outside that set before first dispatch. The cache stayed within the cap
  and above the 30 GB free-space floor. The pre-WP25 launcher replay preserved all
  30,358 inventoried files in the new cache.
  [Mac retention evidence](../../../.orchestrate/evidence/GATE-TIME/WP25/requalification/cache-proof.md).

- 2026-12-05 WP25 review repair. The 15 GiB launcher evicted nine test units
  from the shared v2 checkout at admission. The 18 GiB launcher now uses
  a v3 checkout and lease. With 17 GiB of test executables in v3, both older
  launchers trimmed their own caches and preserved every v3 executable and fingerprint.
  In the v3 qualification pair, Cargo compiled seven selected packages and zero
  outside the selection before first dispatch. The historical activation and
  WP25.2 evidence still apply. [Mac evidence](../../../.orchestrate/evidence/GATE-TIME/WP25/cache-generation/cache-proof.md).

- 2026-12-05 WP26 Mac qualification. Selected library tests ran from Cargo's
  ready artifacts while the workspace build continued. The broad replay started
  its first selected case 69.6 s before the last test binary was ready. The six
  configured checks passed with the archived case and check selections. Whole
  command time fell from 912.252 s to 828.992 s in total, and from 431.213 s to
  401.287 s on the broad replay. The live collector was refreshed before cutover.
  [Runner proof](../../../.orchestrate/evidence/GATE-TIME/WP26/runner-proof.md) ·
  [Replay proof](../../../.orchestrate/evidence/GATE-TIME/WP26/qualification.md)

- 2026-12-05 WP26 cutover. The live collector matched the enabling main push
  `5f3f3de61` at 06:50:15 UTC and the configured check command. The new
  window opened at zero counted landings and no gaps. The expiry fixture
  reproduced its fourth-window audit, and the frozen post-WP25 record kept
  19 counted rows, 11 above 300 s and the unresolved slot at `63330b8bc`.
  [Window proof](../../../.orchestrate/evidence/GATE-TIME/WP26/window-proof.md)

- 2026-12-05 WP26 review repair. Reused Nextest batches and their exact retries
  give nested Cargo commands their own cached build and default target
  directory. The Mac probe reproduced the shared lock on the enabling commit,
  then showed the real SDK setup and another Cargo setup build concurrently
  with workspace Clippy and deliver their fixtures. Setup and guard failures
  independently failed the probe. The cache keeps these optional outputs within
  its existing cap and evicts them ahead of native test links.
  [Repair proof](../../../.orchestrate/evidence/GATE-TIME/WP26/review-repair/runner-proof.md)

- 2026-12-06 Design review, Must Fix 1. WP27 gives each caller worktree its own admission queue and
  keeps the detached cache lease through the last worker. WP27.1 requires ordinary Mac command runs
  showing a targeted merge testing during the hourly run and two merges sharing WP21 capacity,
  with admission included in elapsed time. WP27.2 covers checkout reuse after driver loss.
- 2026-12-06 Design review, Must Fix 2. WP27 binds a queued request to the check's effective inputs,
  including ignored caller configuration. WP27.3 distinguishes changed or unverifiable inputs
  (unjudged before execution) from an unchanged configuration that produces the caller's own verdict.

- 2026-12-06 WP27 Mac qualification. A targeted `thrum-audio` case ran before the
  hourly whole-workspace check exited. In a separate passing pair, the busy-cache
  fallback tested concurrently with the detached checkout, peaked at 14 combined
  active units, and started its weight-eight case with 170 A first-pass cases still pending.
  The driver-loss and queued-input fixtures passed on the same implementation.
  [Overlap proof](../../../.orchestrate/evidence/GATE-TIME/WP27/WP27.1.md) ·
  [Checkout leases](../../../.orchestrate/evidence/GATE-TIME/WP27/WP27.2.md) ·
  [Queued inputs](../../../.orchestrate/evidence/GATE-TIME/WP27/WP27.3.md)

- 2026-12-06 WP27 review repair. Admission binds tracked working bytes as well as the Git index,
  and includes explicitly selected Cargo tools even when their paths are beneath ignored build
  roots. Detached reuse also checks for differing tracked working bytes. The native Mac review
  probes now reject both the clean CRLF edit and the replaced linker before check start. The
  Mac fixtures also exercise conversion filters, Cargo includes, tool selection and ordinary
  output churn. [Review repair evidence](../../../.orchestrate/evidence/GATE-TIME/WP27-repair/WP27.3.md)

- 2026-12-07 Owner, asking about merge contention: “We need to think about the tests we do on merge, we have enough problems merging as it is without each one blocking the GPU. Let's think about what risks we're willing to accept and how we mitigate those as much as possible via other means.” Approving the lead’s proposal: “Yes, plan it”.
  WP28 builds next. It inventories device cases and ratchets their count independently of WP27’s active admission repair. WP29–33 establish scheduled and local GPU proofs, CPU contract coverage, the GPU-free merge, and incident follow-up. The [design](DESIGN.md#gpu-free-merge-check) records the four-day baseline and the accepted two-hour detection window.

- 2026-12-07 Design review, Must Fix 1. WP29 covers a confirmed first failure with empty scheduler history.
  WP32 keeps merge GPU coverage until the real hourly check records a complete passing ancestor under the
  name and command its bisector uses.
- 2026-12-07 Must Fix 2. WP30 identifies the shared render and GPU crates by the rendering work they supply
  to consumers. Its short-check proof covers each current crate, the sea flow shader, a shared device helper,
  the combined selection and the empty controls.
- 2026-12-07 Must Fix 3. WP30 qualifies the explicit changed-crate selector and module proof before review.
  WP32 traces the ordinary builder command through review for a core-only edit and a shared sea edit.
- 2026-12-07 Must Fix 4. WP32 measures requests at GPU admission for scoped and whole-workspace CPU checks
  and separately injects a device attempt. An uncontended slot acquisition now fails the proof.
- 2026-12-07 Must Fix 5. The post-WP26 audit binds 19 landings, 16 over 300 s, with a gap at `8e8a9c5a1`.
  Preserve that miss. WP32 pins the push enabling both defaults and WP5 scores the next 20 ordinary Rust
  landings against the existing median and overrun bounds.
- 2026-12-07 Review suggestion accepted. WP31 cites the V1 CPU cases for publication against full extraction
  and physical-slot retirement and reuse so the two-slot proof can build on their existing assertions.
- 2026-12-07 WP28 registered 903 distinct device cases across the workspace, independent of touched
  packages and repeated build variants. The same case classification drives the check's GPU timing
  report and the historical-low guard. The Mac audit matched 3,648 case/configuration entries across
  all 20 builds, and the four count controls passed. A second Mac audit traced the status-switch device
  request and seven CPU cases, and separated the opt-in water-cloud capture from its inert workspace run.
  No test tier changed.
  [Inventory and check evidence](../../../.orchestrate/evidence/GATE-TIME/WP28/audit.md).
- 2026-12-07 WP27 review repair. Admission now follows the utility named by a
  Cargo `env` runner and fingerprints the Clippy configuration search named by
  the caller. On the Mac, changing either input during the wait returned 75
  before execution. Unchanged queued controls preserved Cargo's exit 37 and
  Clippy's exit 101. The fixtures also covered configuration precedence,
  symlink referents, and unrelated output churn. No scheduling or lease
  controls changed. [Mac evidence](../../../.orchestrate/evidence/GATE-TIME/WP27/queued-tools/WP27.3.md)
- 2026-12-07 WP29 built. Added `./dev gpu-tests` (`--workspace`, `--changed`, repeatable `-p <package>`, `--list`) backed by `.config/device-tests.tsv` and `[profile.gpu-tests]` in `.config/nextest.toml`, narrowed hourly `./dev check-all` to the complementary CPU workspace partition (1,866 CPU cases, 0 draw-probe), and registered the hourly `gpu-tests` main-branch check under `lock gpu` in `ORCHESTRATE.md` with pre-enabling revision guard (`exit 75`) and incident rules. Pre-merge `./dev check` retains existing GPU coverage until WP32.
  Verified on `f2f00bf00`: dispatch manifests match `.config/device-tests.tsv` 1:1 for full (854 workspace + 4 draw-probe = 858), two-package (`water-scene` + `thrum-asset-gpu` = 183, 0 draw-probe), and empty/CPU-only selections (0); real full `./dev gpu-tests --workspace` under `lock gpu` passed all 858/858 cases in 883.3 s wall (cold build 508 s + run ~375 s, load 20–54); missing-device control (`THRUM_GPU_AVAILABLE=0`) exited 75 with 0 passing cases; local scheduler drill (`scripts/test_gpu_tests_schedule.py`) passed all 3 tests against the real `agent_loop.py` (pre-enabling exit 75, empty-history confirmed failure with no passing ancestor, complete pass, bisect across intervening good commit to owner `RENDER`, and unavailable/overdue preservation of last pass).
  Not yet verified: the first live scheduled `gpu-tests` pass on `main` after landing (retained by the lead for WP32 cutover). [Record](../../../.orchestrate/evidence/GATE-TIME/WP29/record.md).
- 2026-12-07 WP30 built. Added `.config/shared-gpu-checks.tsv` mapping the 8 shared render/GPU crates (`thrum-render`, `thrum-asset-gpu`, `thrum-sea`, `thrum-water`, `thrum-clouds`, `thrum-app`, `thrum-ui`, `thrum-engine`), `crates/thrum-sea/src/flow.{wgsl,rs}` (`water-scene::flow_bands_gpu submitted_depth_tracks_running_water_in_calm`), and `thrum-test-support` to short existing device cases validated against `.config/device-tests.tsv`, plus `./dev gpu-tests --short`, `--paths`/`--path`, separate admission/build/setup/execution timing, and `--record`/`--check-proof` effective-input proof reuse in `tools/xtask/src/device_tests/{short,proof}.rs`, `CONTRIBUTING.md`, and `.agents/skills/thrum-engineering/SKILL.md`.
  Verified on `27c0f0475`: individual manifests cover all 8 crates, `flow.wgsl`, `thrum-test-support`, and empty docs-only/`thrum-core`-only controls; real Mac Metal run of the deduplicated 8-crate union (using `flow.wgsl` for sea) passed 8/8 in `8.82 s` execution (`0.76 s` setup; `468.76 s` build and `182.69 s` admission wait reported separately); `./dev gpu-tests --changed` selected 17/17 `thrum-sea` device cases (all passed in `6.61 s` execution) and `0` for `thrum-core`; `--check-proof` preserved reuse (`exit 0`, fingerprint `dc6dd3d920c24bf6`) across unrelated `README.md` + `thrum-rain-model` edits and invalidated (`exit 1`) on a `crates/thrum-sea/src/ambient.wgsl` edit. [Record](../../../.orchestrate/evidence/GATE-TIME/WP30/record.md).
- 2026-12-08 WP31 built. Extended `crates/thrum-render/tests/extract.rs` with a two-slot CPU extraction-to-`SyntheticScene::apply_render_columns` proof (`two_slot_extraction_preserves_history_retires_missing_row_and_resets_reused_slot`) observing consumed `scene.instances` rows and `changed_slots` through adjacent-tick history preservation, missing-row retirement, and retired/in-place slot reuse, plus a stale-generation negative control (`stale_generation_on_slot_reuse_fails_consumed_row_contract`). Extended `crates/thrum-render/tests/wgsl_records.rs` with `synthetic_view_record_matches_scene_wgsl_layout_and_offsets` and a changed-offset negative control (`a_changed_view_record_field_offset_fails`, failing `ViewRecord.jitter_phase offset` at equal struct size). Added `device_tests::tests::shared_render_contract_edits_select_cpu_proofs_on_both_sides` in `tools/xtask/src/device_tests.rs` and registered the five new `cpu` cases in `.config/device-tests.tsv`.
  Verified on `8b35bac59`: `extract` (16/16), `wgsl_records` (6/6), the two cited `v1-game` CPU cases (`published_deltas_match_full_visual_extraction_through_churn_and_skips`, `physical_slot_is_used_instead_of_stable_identity_as_gpu_slot`), `thrum-render` lib `continuous_halton_values_and_exact_record_layout`, the new `xtask` both-sides CPU selection test, and `shape_rules.py check` all passed with zero device access. Live reverted semantic mutations on `scene_apply.rs` (stale generation on active slot reuse) and `records/view.wgsl` (`@align(8)` shifting `ViewRecord.jitter_phase` from 228 to 232) each failed with exit 101 on the named assertions. [Record](../../../.orchestrate/evidence/GATE-TIME/WP31/record.md).
- 2026-12-08 WP32 built. Switched both ordinary `./dev check` and configured `THRUM_MERGE_VERIFY=1 ./dev check` to the CPU-only workspace partition from `.config/device-tests.tsv` (`CPU_ONLY_CHECK_DEFAULT = true` in `tools/xtask/src/main.rs`, `THRUM_FORBID_GPU=1` in `dev` and `xtask`), added `Step::SdkGuides` (`scripts/test_sdk_guides.py --compile`) to `./dev check`, added the independent device sentinel and `THRUM_FORBID_GPU=1` panic in `crates/thrum-test-support/src/lib.rs`, added `post-WP32` activation pinning and expiry retention to `scripts/merge_check_archive.py`, and aligned `CONTRIBUTING.md`.
  Verified on `9182426ea`: real hourly scheduler `gpu-tests` passing tip record at ancestor `d50a9ba95d55` (`854` workspace + `4` draw-probe = `858/858` passed, `0` missing, admitted as `last_pass` by bisector); `test_merge_window` (16/16) and `test_verification_admission` (14/14) passed; broad and scoped `thrum-sea` runs across `./dev check` and `THRUM_MERGE_VERIFY=1 ./dev check` dispatched exact CPU cases (`1,884` broad, `185` scoped) with `0` GPU admission requests and `0` sentinel attempts; injected device attempt failed visibly (`exit=101`) and logged to the sentinel; injected CPU assertion (`thrum-rain-model`) and invalid docs link (`CONTRIBUTING.md`) independently failed `./dev check` (`exit=1`); matched warm scoped + broad replays reduced total wall time from `2,030.2 s` (`1,198.2 s` scoped + `832.0 s` broad) to `844.5 s` (`365.8 s` + `478.6 s`, `-58.4%`) and summed case time from `3,304.5 s` to `254.8 s` (`-92.3%`), with remaining costs above 300 s in workspace test-binary compilation/linking and broad script suites; `thrum-core`-only workflow completed with `0` GPU work (`1,631` CPU cases, `0` `gpu-tests --changed`/`--short`) and shared `thrum-sea` workflow completed CPU `./dev check` plus outside-merge `--short` (`1/1`, `5.15 s` execution) and `-p thrum-sea` (`17/17`, `7.01 s` execution) proofs.
  Not yet verified: live `post-WP32` marker pinning on `main` after merge (verified by the lead at push and scored by WP5). [Record](../../../.orchestrate/evidence/GATE-TIME/WP32/record.md).
- 2026-12-08 WP32 review repair (Round 2). Removed `- **Test command lock:** gpu.alone` from `ORCHESTRATE.md` (inserted by `6b8065383` during Round 1) and repaired the split `Licences and paths not to touch` bullet so `agent_loop.py settings --worktree .` reports `"test_command_lock": null`. Updated `discover_gpu_free_activation` in `scripts/merge_check_archive.py` to also require `configured_command_lock(common, commit) is None`, and added regression guards in `scripts/test_merge_window.py` and `scripts/test_verification_admission.py`.
  Verified on `d307614f5`: `test_merge_window` (16/16) and `test_verification_admission` (14/14) passed; live reflog check confirmed `a67565ef3f14` (`gpu.alone` active) is not pinned; isolated bare+worktree `THRUM_MERGE_VERIFY=1 ./dev check` runs executed inside the real detached cache (`merge-cargo-v3` + `MERGE_BUILD_OVERLAP`) with `0` GPU locks and `0` sentinel device attempts across cold broad (`1,885` CPU cases, `exit=0`), warm broad (`374.7 s`, `1,885` CPU cases, `exit=0`), warm scoped `thrum-sea` (`464.3 s`, `186` CPU cases, `exit=0`), and both negative controls (`wp32_2-neg-cpu-assert-merge` `exit=1` on `thrum-rain-model`, `wp32_2-neg-invalid-docs-merge` `exit=1` on broken link); matched warm detached-cache pre-WP32 (`c74d3a8f4`) vs post-WP32 (`d307614f5`) paired replays all passed (`exit=0`) and reduced total wall time from `1,064.5 s` (`608.3 s` scoped + `456.3 s` broad) to `839.1 s` (`464.3 s` + `374.7 s`, `-21.2%`) and summed case time from `3,085.9 s` to `287.4 s` (`-90.7%`); live `agent_loop.py check` ran with `0` GPU lock requests in `.git/orchestrate/locks.jsonl`.
  Not yet verified: live `post-WP32` marker pinning on `main` after this repaired push (lead refreshes the background WP18 collector after merge). [Record](../../../.orchestrate/evidence/GATE-TIME/WP32/record.md).
- 2026-12-08 WP33 built. Triaged all eight named failure families against the Dec 1–8 merge-verification archive and hourly `gpu-tests` run `1796710687982-d50a9ba95d55.json`: confirmed load-only GPU families (`water-scene::river_gpu`, `foam_scene_gpu`, `wet_shore_gpu`, `lens_gpu`, `v1-game::it cooked_material_gpu::*`, and `examples/water/tests/support/island.rs:50` child `Device(Lost)` callers) are excluded from merge and covered by hourly `./dev gpu-tests --workspace` with fix packages delivered to the lead for `RIVERS`, `WATERS`, `PUDDLES`, and `COOKED-DRAW`; `thrum-transport::it ticket_address::same_host_at_another_address_and_port_keeps_its_pin` was already repaired by `TRANSPORT` in `0edf72672` (0 failures since Dec 5, 2/2 pass isolated); moved the 15 confirmed load-only CPU subprocess cases in `thrum-matches::it` (`launcher::*` and `bounds::*`, failing at `fixture.rs:333` under CPU load) to `./dev long-tests` (`thrum-matches it release` in `.config/long-tests.txt`, `main-tier` v14, `.config/device-tests.tsv` updated while keeping `cpu` identity) with a fix package for `MATCH-HOSTING`, and routed the single 56 ms `google_cloud::placement_uses_admitted_client_or_default_and_preserves_pin` (`fixture.rs:427: framing`) observation as a defect to `MATCH-HOSTING`. Added replayable `four_day_readout` and `--four-day` CLI to `scripts/verify_merge_window.py` with tests in `scripts/test_merge_window.py`.
  Verified locally: `thrum-matches::it` passed 15/15 ignored cases in release (`3.30 s`) and 8/8 non-ignored merge cases; `thrum-transport::it ticket_address::` passed 2/2 with `--features native`; `test_merge_window` passed 17/17; `test_shape_rules` passed 36/36; `./dev check-docs` passed; replayed Dec 3–7 archive (`four-day-dec03-07.json`: 264/404 check failures, 58/184 merge rejections, 46.4m median / 4.23h p90 queue wait, 728.4 s median check duration, 153/404 GPU attempts, 75 missing archive logs visible) and Dec 4–8 archive (`four-day-latest.json`: `gpu-tests` age 45,718.6 s, `overdue: true`).
  Not yet verified: live post-WP32 four-day readout (collects for 4 days after WP32's enabling push; lead reruns `verify_merge_window.py --four-day`). [Record](../../../.orchestrate/evidence/GATE-TIME/WP33/record.md).
- 2026-12-11 Owner, as the lead gave it: "Yes, plan it", of a shared build cache per module. WP34 is new and first
  in the queue, ahead of the parked WP5. [Design](DESIGN.md#module-build-cache-for-builder-checkouts).
  The planner tried the plain form first, two checkouts sharing one `CARGO_TARGET_DIR` on Cargo 1.100: the
  second, with different sources and older files, ran the first's binary, OUT_DIR output and manifest path, and
  Cargo compiled nothing. So one checkout owns a module's cache at a time, a takeover keeps only third-party
  output, and the checkout's `target` is a link so that plain `cargo` in item checks follows it. Assumed: a
  24 GiB cap and 48 hours idle. Left to orchestrate: a stable worktree path per module, which would let sccache
  serve workspace crates to a new run.
- 2026-12-11 WP34 design revised after [its review](../../../.orchestrate/evidence/GATE-TIME/design-review.md).
  Must Fix 1: WP34.1 builds in three output folders before the takeover and shows the second checkout's own
  values in each. Must Fix 2: only the build-cache helper reads `ORCHESTRATE_BUILD_OUTPUT`; WP34 repoints
  `scripts/match_hosting_linux.py` under `target/`, and WP34.1(7) fails any other tracked reader. Also taken:
  a builder's turn in the main checkout does not attach.
  [Detail](../../../.orchestrate/evidence/GATE-TIME/design-revision-wp34.md).
- 2026-12-11 WP34 built (Claude Opus 5.5). `scripts/module_build_cache.py` makes a builder turn's `target` a link
  to its module's cache under `.git/orchestrate/build-output`; `./dev` attaches on start. Verified: the suite
  (11 tests, real Cargo), `check-all` through the link, the four named outputs, takeover runs and merge
  admission. A takeover recompiles workspace packages plus the four wgpu crates. Judged: the 24 GiB cap is too
  close, about 40 GiB advised. [Record](../../../.orchestrate/evidence/GATE-TIME/WP34/record.md).
- 2026-12-11 WP34 diagnosed after [review 1](../../../.orchestrate/evidence/GATE-TIME/WP34-review.md): the plan
  was at fault. `wgpu-core` and `wgpu-hal` are path packages under `vendor/`, and Cargo rebuilds their registry
  dependents with them, so no safe takeover could meet WP34.3's line. The design now names path packages.
  WP34.3 history: was "no registry or Git package on Cargo's `Compiling` lines"; now every package there is, by
  `cargo metadata`, a path package or a package that depends on one, and its record line reads "against the
  cap". Left with the lead: the 24 GiB cap.
  [Detail](../../../.orchestrate/evidence/GATE-TIME/WP34-diagnosis.md).
- 2026-12-11 Planner, main branch failing its test command at `efefc00c9d70` (check-failure 722a0ac8b974ee3e): no commit
  broke it. 16 of the day's 38 logged runs failed on tests stopped at ten seconds twice that take one to five seconds alone, with the
  load average 13 to 109 on 14 processors, mostly compilers. Default-width Rayon pools take ten times their
  processor time when the Mac has more work than processors (the gauge case: 14 to 25 s at 14 threads, 10 s at
  4, 1.7 s at 1, measured at load 40), and WP17's thirty-second retry does not count compiler load. Added WP35
  before WP34: `./dev check` runs tests one pool thread wide, and a retry on a measurably busy Mac may run to
  thirty seconds. `test_legacy_capture_cleanup` missed a 15 s wait once in 17 runs; left to `BASELINE-GUARD`.
- 2026-12-11 WP34 rebuilt against the restated WP34.3 (Claude Opus 5.5). Run 9's `Compiling` list, checked
  against `cargo metadata`: 51 packages, all path packages or their dependents (`wgpu`, `wgpu-core-deps-apple`).
  `release` now says the link returns at the next `./dev`. The cap stays 24 GiB for the lead.
  [Record](../../../.orchestrate/evidence/GATE-TIME/WP34/record.md).
- 2026-12-11 WP35 built (Claude Opus 5.5). `./dev check` runs every test process with Rayon one thread wide, and a
  serial retry runs to thirty seconds when the Mac is measured busy. Fourteen `RayonForced` tests ask for their own
  four-wide pool; the river weight stays at four. Three loaded replays passed where the runner before stopped all
  eight cases twice. Not shown: how often a real compiler load reaches the threshold.
  [Record](../../../.orchestrate/evidence/GATE-TIME/WP35/record.md).
- 2026-12-11 WP34 rebuilt after [review 2](../../../.orchestrate/evidence/GATE-TIME/WP34-review.md) (Claude Opus
  5.5). Each cache owner now gets an output folder with a fresh name, so a stale link leads nowhere. Run 11, a real
  takeover from a warm cache, compiled only path packages and `wgpu`. Left to the lead: the script's `check` gave
  this worktree a branch-suffixed cache, review 2's Suggestion 2.
  [Record](../../../.orchestrate/evidence/GATE-TIME/WP34/record.md),
  [stale links](../../../.orchestrate/evidence/GATE-TIME/WP34/stale-links.md).
- 2026-12-12 Owner: "make the delivery, build and orchestration process as efficient as possible; its
  performance is the project's bottleneck." The lead's task: plan Thrum's own tooling, tests and settings "so
  the merge check and the main-branch checks cost far less machine time and fail only for real faults", after
  the display fix. Planned WP36 to WP42 after `PLATFORM-RUNTIME-MAC` WP9. `gpu-tests` stays hourly inside the
  owner's two-hour budget; `workspace-tests` moves to four hours, an assumption for the owner. The week's
  figures and the study's corrections are in [the design](DESIGN.md#what-the-weeks-records-show).
- 2026-12-12 For other owners, from the same read: `test_apple_tile_matrix_selection.py` takes 235 to 433 s for
  ten tests (`APPLE-TILE`); `long-tests` failed four runs in a row on `thrum-engine` `multiplayer,dev`
  (`dev_authority::host_setting_burst…`, `GAME-SDK`) and once on `thrum-matches` with an address in use
  (`MATCH-HOSTING`); merges also conflict in `docs/design/maturity.json`, which this module does not own.
- 2026-12-12 Design review of WP36 to WP42: one Must Fix. A commit with its own pass entry answered from the
  record, so the script's re-test of the last passing commit could never fail, and a machine change would be
  blamed on the first code commit after it. Now a failing run leaves a failure record (WP40), and a run on
  that commit or any ancestor really runs: everything from WP40, only what failed from WP42. WP40.1, WP41.1
  (3) and WP42.1 restated.
  [Detail](../../../.orchestrate/evidence/GATE-TIME/design-revision-2026-12-12.md).
- 2026-12-13 WP36 built (Claude Opus 5.5). A merge's check (`THRUM_MERGE_VERIFY=1`, or the merge verification's
  capacity directory) admits no step after its first failure, freezes and kills every process under the check, and
  names that step alone; rustfmt has its own lane, dispatched before anything compiles. A builder's own check still
  reports every failure. `.config/device-tests.tsv` merges by union; nothing read its order. Verified: the six
  `first_failure` fixture tests, the three `inventory_merges` cases, and a real merge check on a misformatted commit
  that failed on rustfmt 10.5 s after the guards with three steps stopped and none left running. Not shown: the
  saving across real merges. [Record](../../../.orchestrate/evidence/GATE-TIME/WP36/record.md).
- 2026-12-13 WP37 built (Claude Opus 5.5). `gpu-tests`, `long-tests`' feature lines and `check-all` retry a
  stopped case alone under the same limit while measuring the load: busy and stopped again exits 75, quiet or any
  assertion exits 1. `gpu-tests --case` replays exact cases; `long-tests` exits 75 without a device. Verified: 26
  `load_verdict` fixture tests; loaded replays exited 75, 0, 0 and the quiet control 0, first time. The reader-knob
  case was renamed by CLOUDS WP46; its replacement ran. No kept record of 5–12 Dec shows a suite failing on its
  own wait; `sim2d_profile.py` exit 120 is listed for `SIM-2D`. Not shown: how often main now ends unjudged.
  [Record](../../../.orchestrate/evidence/GATE-TIME/WP37/record.md).
- 2026-12-13 From the lead, 13 December 2026, on the code review of 12 December: "The outcome is work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those modules' unfinished feature work." Of the checks: "Those decide whether any builder's proof can be trusted, so they come
  first." Planned WP43 to WP47 between WP38 and WP39, for findings T1-1, GR1-1, GR2-1, GR2-4, T1-2, T1-4 and
  GR2-6 ([track 12](../ARCHITECTURE.md#track-12-the-code-review-of-12-december)). WP46 precedes WP40, which would otherwise skip the whole run for changes to data that the
  selection cannot yet see a reader for. GR5-1 is WP37 as built, and GR4-1 is WP36, WP38 to WP42 and WP43 together,
  measured by WP5. The design's WP36 paragraph claimed the inventory guard compared the file with the cases
  discovered; corrected. Tried on `93c996a17`: the SDK lints for wasm with ten warnings and the AudioWorklet
  module is clean. No item of WP38 to WP42 changed. Three assumptions added.
- 2026-12-13 The plan file was over its 1,500 words. WP36 and WP37 are Done and now show as done, the headings of
  Done work packages are shortened in the plan only (their names in `DONE.json` are unchanged), and the notes under
  WP43 to WP47 keep only what the design does not say.
- 2026-12-13 First fixed main's red `cross-target` check from WP36: the stop tests' `std::os::unix` import and
  `process_group` call are now Unix-only statements (an OS gate on the test module is refused by the whole-file
  gate rule); landed as `d8d106c34`.
- 2026-12-13 WP38 built (Claude Opus 5.5). Each step of `./dev check` runs only when the change reaches what it
  reads, as the design's table gives; a change that reaches no package compiles nothing, and `./dev selection`
  prints the steps. The guards' reads are declared in `tools/xtask/src/selection/steps.rs`; the thirty suites have
  inputs from an audit that read and traced each one, and none stays on every merge. Verified: ten `step_selection`
  tests on the real graph; timed `./dev check`, before → after, plans-only 197 s → 74 s with no compiling step,
  one leaf Rust file 145 s → 77 s with the same compiling steps. Probably true, not shown: the saving across real
  merges (WP5). Accepted, as the table says: the 2D profile controls do not run for a `thrum-core` change.
  [Record](../../../.orchestrate/evidence/GATE-TIME/WP38/record.md).

- 2026-12-13 WP43 built. The Mac merge retry uses the exact test process's user and system time, including waited-for descendants, against ten seconds per declared thread. The runner stops the case and its process group at the thirty-second wall deadline. Load and overlap remain in the report.
  Verified on the M3 Max: nine processor-time fixtures passed. All four named cases passed the quiet control and three controlled loaded retries. The one-thread control used about 10.502 seconds of processor time and failed its 10-second bound in all four. The record includes the retained merge log audit and thread declarations. [Mac proof](../../../.orchestrate/evidence/GATE-TIME/WP43/record.md)

- 2026-12-13 WP44 built. The merge's Wasm Clippy step now lints the SDK defaults, SDK defaults with
  `multiplayer,dev`, and the AudioWorklet with `mix-module`. On the M3 Max, the clean lint passed and each
  scratch unused binding failed at its own source line. [WP44.1 proof](../../../.orchestrate/evidence/GATE-TIME/WP44/record.md).

- 2026-12-14 WP45. The CPU tiers compare compiled listings with the inventory and run selected feature cases
  once. Feature device cases remain on main. On the M3 Max the candidate passed 2,345 workspace and 71 additional
  CPU cases. A broken SDK feature assertion failed the check and a fifth macro invocation exposed all three
  missing rows. Load varied across the four runs, so the timings do not establish a speedup.
  [Mac proof](../../../.orchestrate/evidence/GATE-TIME/WP45/record.md)
- 2026-12-14 Planned WP48 after in-progress WP46 (leaving WP46 untouched) and ahead of WP47 and WP39–WP42, after
  30–54 m merge checks on 14 Dec spent 17+ m in `sim2d_profile.py controls`, selected 52 packages via transitive
  `dev-dependencies`, and ran `sim2d_profile.py check` and `test_game_rules.py` via optional `thrum-engine` features.
  WP48 moves guard controls to `./dev check-all`, bounds `dev` reach and SDK feature reach, trims `.config/` shared
  inputs, deduplicates shape suites, and shortens Done WP38/WP43–WP45 in `PLAN.md`.
  [Planning record](../../../.orchestrate/evidence/GATE-TIME/planning/wp48-merge-trim-2026-12-14.md).
- 2026-12-14 Planner: `./dev check` missed the `3ecba15d9a60` and 9–13 Dec `cross-target` breaks because `--all-targets`
  steps compiled for the Mac host only while `ClippyWasm` compiled `--lib` on five configurations, and
  `check_cross_target.sh`'s `mktemp -d` shim paths invalidated `cc`/`bindgen` build scripts on warm runs (11.6 s warm).
  Planned WP49 after WP48 (depending on `ATMOSPHERE:WP29` and `APPLE-PRESENTATION:WP30`): share stable shims outside
  the checkout, run a macOS Windows workspace type-check under `Part::Compile`, evict `target/x86_64-pc-windows-msvc`
  in `merge_verify.py`, shorten Done headings in `PLAN.md`, and add one assumption.
  [Design](DESIGN.md#a-non-apple-type-check-runs-before-a-merge-that-compiles-rust-wp49) · [Planning record](../../../.orchestrate/evidence/GATE-TIME/planning/wp49-cross-target-guard-2026-12-14.md)
- 2026-12-14 Revised after design review at `fabd56b58b1d` (4 Must Fix, 2 Suggestions). (1) `sim2d_profile.py check`
  walks registered `rule_package` entries with `default-features = false` (WP48.2). (2) Aligned one-hop unified
  `package_inputs` exclusions for `thrum-cook`/`thrum-asset-gpu` and `thrum-render` (WP48.2). (3) Scoped WP48.3's `ask`
  to WP48 and added guard/fixture-only commits to WP40.1(2). (4) Named `scripts/test_merge_verify.py` in WP48/WP49;
  took Suggestions 5 and 6 (WP49 table/proof sync, atomic shim renames, zero executed build scripts).
  [Detail](../../../.orchestrate/evidence/GATE-TIME/design-revision-2026-12-14.md).

- 2026-12-14 WP46 built. `selection::package_inputs` gives the merge selection and the GPU proof fingerprint one
  list of a test binary's inputs. Markdown inside a package selects it, ten declared edges were added, and the
  `undeclared-read guard` runs in `./dev check`. Verified: all 121 `xtask` tests and `./dev check`. Not covered:
  path reads assembled at run time. [Workspace read audit](../../../.orchestrate/evidence/GATE-TIME/WP46/audit.md) ·
  [full entry](../../../.orchestrate/evidence/GATE-TIME/planning/log-detail-2026-12-18.md#wp46-built-14-december).

- 2026-12-16 WP48 built (`c19344a29694`). Guard refusal controls moved to `./dev check-all` on main,
  `package_inputs` stops at one `dev-dependency` hop and at active Cargo features, and three `.config/` lists left
  `SHARED_INPUTS`. Verified: the fixtures, `scripts/test_merge_verify.py` and paired merge-check runs on both
  14 December shapes (4,047.6 s -> 2,392.2 s, later superseded, and 2,868.7 s -> 1,103.5 s).
  [Evidence record](../../../.orchestrate/evidence/GATE-TIME/WP48/record.md) · [full entry](../../../.orchestrate/evidence/GATE-TIME/planning/log-detail-2026-12-18.md#wp48-built-16-december).

- 2026-12-16 WP48 review fix round (`WP48.3`). Re-ran warm `BEFORE` Shape 1 on `9a6792d21` in a standalone scratch clone
  under `tmp/` after a verified `warmup_exit: 0` (`before-warmup.log`): `exit_code: 0`, load `62.77 -> 46.06`,
  `5,981.3 s` check total (`2D profile guard` `1,540.6 s`, `external game rules suite` `1,125.2 s`, `SDK guide examples`
  `85.4 s`, `tests' summed time` `583.6 s` over `2,241` tests across `52` packages) vs warm `AFTER` `2,392.2 s`
  (`0 s` in those three steps, `293.6 s` over `1,630` tests across `34` packages, load `46.92 -> 43.79`).
  [Evidence record](../../../.orchestrate/evidence/GATE-TIME/WP48/record.md#shape-1-one-line-change-in-cratesthrum-rendersrcatmospheremodelrs).

- 2026-12-18 WP48 review 2 fix round (`WP48.3`, Shape 1 timing pair). Both sides re-recorded warm in one scratch
  clone and one `target/`, with `AFTER` held at `c19344a29`: `52` -> `34` packages, no `2D profile guard` or
  `test_game_rules.py`, check total `1,015.4 s` -> `651.9 s` at load about 7–24. The 16 December Shape 1 logs
  moved to `superseded/`, and the earlier Shape 1 numbers in this log no longer count.
  [Evidence record](../../../.orchestrate/evidence/GATE-TIME/WP48/record.md#shape-1-one-line-change-in-cratesthrum-rendersrcatmospheremodelrs) ·
  [full entry](../../../.orchestrate/evidence/GATE-TIME/planning/log-detail-2026-12-18.md#wp48-review-2-fix-round-18-december).

- 2026-12-18 WP49 built. `./dev check` on macOS gains `type-check, windows` (warnings allowed), selected only with
  `Part::Compile`, and `./dev check-windows` runs it alone. The stand-in C/C++ toolchain is shared with
  `scripts/check_cross_target.sh` from one folder under `$TMPDIR`. Verified: the item checks, all six `cross-target`
  configurations, a warm second Windows check in 1.81 s, and a scratch Mac-only helper that failed the new step.
  Not measured: the cold Windows step inside a merge under load.
  [Evidence record](../../../.orchestrate/evidence/GATE-TIME/WP49/record.md) · [full entry](../../../.orchestrate/evidence/GATE-TIME/planning/log-detail-2026-12-18.md#wp49-built-18-december).
- 2026-12-18 WP47: the held-out rule had already landed in `6cabcd1bb` (`check_held_out` in `scripts/repo_check.py`,
  its `held_out` cases, the list's header, ORCHESTRATE.md and CONTRIBUTING.md); this landing states the
  CONTRIBUTING sentence as the design does (missing, unknown or Done work package). Verified: the item check passes;
  on the tip the list holds no `not-run` or `held-for-failure` line, and against the real plans an owner-less,
  unknown or Done owner fails while an open one and a plain long line pass.
  [Evidence record](../../../.orchestrate/evidence/GATE-TIME/WP47/record.md).
- 2026-12-18 WP39 built. The pass record (`tools/xtask/src/pass_record.rs`) holds one entry for each tree a plain
  `./dev check` passed on, clean and committed. A checkout equal to main judges only what differs from the nearest
  ancestor with an entry, within 2,000 commits. Verified: the nine `pass_record` scratch-repository tests and the
  real test command at `eb50e379a`. Not verified: a check on main's tip in the script's main-branch checkout.
  [Evidence record](../../../.orchestrate/evidence/GATE-TIME/WP39/record.md) · [full entry](../../../.orchestrate/evidence/GATE-TIME/planning/log-detail-2026-12-18.md#wp39-built-18-december).
- 2026-12-18 WP40 built. `tools/xtask/src/since_pass.rs` gives the three main-branch commands their own pass
  entries and a judgement of what differs from their nearest passing ancestor. A failure record makes a run on the
  failing commit or an ancestor run whole. `workspace-tests` moves to every 4h and `gpu-tests` stays hourly.
  Verified: the item checks, the nine `since_pass` tests and the real commands in a scratch clone. Not verified:
  runs in the script's main-branch checkout. The lead fast-forwards the main checkout for the 4h line.
  [Evidence record](../../../.orchestrate/evidence/GATE-TIME/WP40/record.md) · [full entry](../../../.orchestrate/evidence/GATE-TIME/planning/log-detail-2026-12-18.md#wp40-built-18-december).
- 2026-12-18 WP41 built. `tools/xtask/src/gpu_slot.rs`: with `THRUM_GPU_SLOT=take` (set only by the two settings
  lines, which now name no lock) `gpu-tests --workspace` and `long-tests` build first, then hold a `gpu` slot through
  the script's `lock` command only for the device pass, or one binary or feature line at a time; 75 on no grant
  within the line's wait, no `lock` command, or a hold the limit ends. Verified: WP41.1's fixtures and two real
  settings-line runs whose ledger holds began after the last build step. Risk for the lead: `v1-game
  field_occlusion_gpu` ran 1,350–2,612 s this week, so its one-binary hold can reach the 30-minute limit (unjudged).
  [Evidence record](../../../.orchestrate/evidence/GATE-TIME/WP41/record.md).
- 2026-12-18 Planner, on WP41's block ([handoff](../../../.orchestrate/evidence/GATE-TIME/WP41-handoff.md)). The lead: "the lead prefers the test made
  shorter or split over raising the limit, so add a CULLING work package (or a GATE-TIME one if it owns test tiers)
  that keeps what the test proves in a shorter run, and make WP41 depend on it." Added WP50 here, ahead of WP41.
  WP41.1(3) now asks for a slot for each device case, and WP41.3 is new, from the failed review's proposed item.
  [Why, and what was left out](../../../.orchestrate/evidence/GATE-TIME/planning/log-detail-2026-12-18.md#planner-on-wp41s-block-18-december).
- 2026-12-18 WP50 blocked, unmerged on `build/gate-time-444af146` at `305a007a7`. The mixed-mesh flythrough is cut
  into ten cases that reach their first tick through `advance_without_rendering`, with a build-time check of
  coverage, event lead and floors (79). Verified: all ten and the sprite case pass alone under `lock gpu` at load
  30–55, holds 112–211 s (sprite 375 s); Direct's frames are ~1 s each, 78 % of the time. Proposal for a planner:
  the `device-tests` ceiling never resets and main is at its low (903), so the nine added device cases fail
  `./dev check`; either offset them with CPU conversions in WP50's row or let a planned cut raise the ceiling.
  [Handoff](../../../.orchestrate/evidence/GATE-TIME/WP50-handoff.md).
- 2026-12-18 Planner, on WP50's block ([handoff](../../../.orchestrate/evidence/GATE-TIME/WP50-handoff.md)). The lead: "The lead leans to the second:
  splitting a case doesn't add device work, and the ratchet exists to stop new GPU tests, not reshaped ones; but
  keep it narrow so it can't become a loophole." The count guard now counts the cases of a recorded cut as one,
  and `REPO-RULES`' ratchet is untouched. Added WP50.3, and WP50.2 takes times measured on the same test files.
  [Why, and what was left out](../../../.orchestrate/evidence/GATE-TIME/planning/log-detail-2026-12-18.md#planner-on-wp50s-block-18-december).
- 2026-12-18 WP50 built. The cut at `305a007a7` lands unchanged; `scripts/device_tests.py` now counts the cases
  of a cut recorded in `.config/device-test-cuts.tsv` as the case they replaced, and refuses a record on the
  design's six grounds. The ratchet in `scripts/shape_rules.py` is untouched. Verified: `device-tests` stays at
  903, `shape_rules.py check` passes, nine `case_cut` fixtures pass; the test files equal the measured commit's,
  and after a clippy fix (`advance_to_span`) all eleven cases were timed again at `655f5b282`: spans 139–220 s, sprite 366 s. Proposed glossary entry *Case cut* kept as the
  planner wrote it. [Evidence](../../../.orchestrate/evidence/GATE-TIME/WP50/wp50.1-comparison.md).
- 2026-12-19 WP41 rebuilt after WP50. The per-case holds landed (`32b1677f7`): `./dev long-tests` runs a listed
  binary's CPU cases together with no slot and each device case alone, in its own process, under its own `gpu`
  slot, and a run by named cases fails when fewer cases ran than were named. This ends main's `field_occlusion_gpu`
  failure at `d8cde4022`. The `long-tests` line now waits up to 3,600 s for its slots and times out at 210m.
  Verified by WP41.1's fixtures and by settings-line `gpu-tests --workspace` and `long-tests` runs, both exit 0:
  [evidence record](../../../.orchestrate/evidence/GATE-TIME/WP41/record.md),
  [the entry in full](../../../.orchestrate/evidence/GATE-TIME/WP41/log-entry-2026-12-19.md).
  The lead fast-forwards the main checkout for the new `long-tests` line.
- 2026-12-19 WP42 built. `tools/xtask/src/retrace.rs`: a failing run of `gpu-tests --workspace`, `long-tests` or
  `check-all` records what failed (device cases; long binaries, their cases and feature lines; steps, the tests
  step by its CPU cases) and whether it ran everything else. A run on that commit or an ancestor takes only those
  and prints a `retrace:` line; on the failing commit a pass writes the entry only when the first run was whole,
  a failure leaves the record unchanged; on an ancestor nothing is written; an absent item counts as passing; a
  record naming nothing keeps WP40's whole run; `--whole` runs everything. Verified: twelve `retrace` scratch
  tests covering WP42.1 (1)–(8) for all three commands through the real narrowing code. Not verified: a real
  narrowed run on main (the script's next failure will be the first). [Evidence](../../../.orchestrate/evidence/GATE-TIME/WP42/record.md).
- 2026-12-19 Owner via the lead, in the lead's words: "The owner wants the maturity ledger, docs/design/maturity.json, brought up to date with what has shipped ... Compare the ledger with the records of Done work packages and the code on main ... claim nothing that a record does not prove. Where a capability's status can only be settled by a measurement or a sitting, plan that as a work package in the owning module instead of guessing."
  - The ledger held nothing of this module. Its 49 Done work packages are now under `work_package_records`; WP5, parked, is listed with the statuses that wait on a measurement. No work package or item of this module changed.
- 2026-12-20 Planner, on the lead's task: "Doc-test breaks are reaching main ... Plan the smallest change to the merge check's test selection so a merge runs the doc tests, and the feature-gated tests, of what it touched, keeping merges fast per the tiered-test rule (long suites stay on main)." Added WP51, before the parked WP5, waiting for `RENDER-2D` WP18.
  - Cause: the 16 December landing `306ea2dd6` moved every doc test and every feature line's CPU cases to `workspace-tests`, with the dependants. The three faults (`RENDER-2D` WP9 and WP13, `GAME-SDK` WP103) were each in `thrum-engine`'s own tests, in a landing that changed `crates/thrum`. [The design](DESIGN.md#a-merge-runs-the-doc-tests-and-feature-cases-of-the-packages-it-tests-wp51) now gives a merge every build of the tests of the packages it tests, and leaves a dependant's on main.
  - Cost, from main's `workspace-tests` logs of 18 to 20 December: about a minute and a half more work for a merge that touches the SDK (feature build 76 s and doc examples 13 s at the median), about a second for a package with no feature line. One assumption in the plan replaces WP45's.
  - Left as it is: this design's sections before 16 December still describe a merge that tests every package its change reaches. Only the WP38 cell, the WP45 paragraph and the interfaces table point to the new rule. No item of another work package changed. WP50, WP41 and WP42 are Done and shrink to their headings in the plan file.
- 2026-12-20 WP51. A merge now runs doc tests and additional feature-line CPU cases for the same packages as
  its fast CPU tests (4e3f87984). Dependants and SDK setup cases stay with workspace-tests, device cases with long-tests.
  The five selection tests passed. Scratch merges caught T0301 in TestScreen::sprite_look and a failed assertion in
  input_trace_rules::every_skip_reason_stays_in_written_order. All 1,516 doc tests and 987 active feature-line CPU
  cases passed, one with separate SDK setup. The SDK doc step took 38.7 s and core's took 1.1 s under shared load.
  [Evidence and timing limits](../../../.orchestrate/evidence/GATE-TIME/WP51/record.md).
- 2026-12-22 Planner, on the lead's task: "Plan one small work package, ahead of GATE-TIME's parked work, so that tests which start child programs no longer wait on macOS's scan of new executables. It is failing merges: on the morning of 22 December the merge checks that began at 04:12 and 04:50 CET each failed on tests stopped at 10 s, and the one at 04:50 took 26 minutes. ... The tests that still time out this way and belong to no running builder are in tools/xtask: retrace::tests, since_pass::tests and check_schedule::tests. The scan is my suspected cause for them, not a proven one, so the builder should confirm it before fixing. The work package covers those tests, any other test in the workspace that writes an executable and runs it directly, and a short rule in the thrum-engineering tests guidance so new tests avoid it. Raising time limits or retrying is not a fix. Leave thrum-cli's tests to GAME-SDK WP148 and thrum-lightbake's to LIGHT-BAKING WP1. Keep it to one work package that a low-effort builder can finish in one session." Added [WP52](DESIGN.md#child-programs-in-tests-and-macoss-first-run-scan-wp52) ahead of parked WP5, and shrunk Done WP51 to its heading in `PLAN.md`.
  - Scope: (1) confirm and fix the >10 s cause(s) in `tools/xtask`'s `retrace::tests`, `since_pass::tests` and `check_schedule::tests` (separating macOS's serialized first-run scan from hundreds of sequential `git` child-process launches per test or process-table sweeps) without raising timeouts or adding exemptions/retries; (2) convert the nine workspace Python suites (`test_apple_tile_matrix_selection.py`, `test_background_launch.py`, `test_capture_unjudged.py`, `test_gpu_tests_schedule.py`, `test_merge_verify.py`, `test_module_build_cache.py`, `test_repo_check.py`, `test_session_match.py`, `test_verification_admission.py`) and any other test outside `tools/thrum-cli/` and `crates/thrum-lightbake/` that writes or copies an executable to run directly so child scripts run via an already-scanned interpreter or a symlink / hard link to a tracked or once-warmed executable; (3) add `#starting-child-programs` to `.agents/skills/thrum-engineering/SKILL.md` and `references/patterns.md`. No active builder overlaps these files.
- 2026-12-22 WP52 built. Confirmed from the 22 Dec merge logs (`811516c2`, `105d23b6`, `d259c4f0`) and paired timings on this Mac that `retrace::tests` and `since_pass::tests` timed out from sequential `git` child-process spawn volume (~400–840 spawns/test at ~42 ms/spawn under load, 3.7–9.4 s CPU time) plus `F_FULLFSYNC` in `pass_record::write` rather than `syspolicyd` scans, while `check_schedule::tests::first_failure_*` suffered from repeated full-machine `ps -A` and per-PID `ps` spawns under load (`xtask` test binary keeps its inode across `--no-run` and is already scanned during Nextest `--list`). Fixed in `tools/xtask/src/{pass_record.rs,retrace.rs,check_schedule/stop.rs,check_schedule/tests.rs,since_pass/tests.rs,retrace/tests.rs}` with no `.config/nextest.toml` or timeout changes: all 33 cases pass under 12-way scan contention in `<= 3.597 s` (down from 9–14 timeouts at 10+ s). Converted all nine workspace Python suites (via tracked `scripts/child_fixture_exec.sh` or symlinks/hard links, keeping `target/local-runner` executable on disk for `shutil.which` in `test_verification_admission.py`) plus `examples/match-proof/tests/simulator-lifecycle/check_outer.py` (`os.symlink` to tracked executable `fake_command.py`), leaving `tools/thrum-cli/` and `crates/thrum-lightbake/` untouched; converted suites dropped from `56.763 s` to `22.328 s`. Added `#starting-child-programs` to `.agents/skills/thrum-engineering/SKILL.md` and `references/patterns.md`. Verified: WP52.1–WP52.3 checks, `pass_record::tests`, `rustfmt`, `clippy -p xtask`, `repo_check.py`, and `shape_rules.py check`. [Evidence record](../../../.orchestrate/evidence/GATE-TIME/WP52/record.md).

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP5, the timing study of 20 landings, is dropped by the owner while parked with one landing bound. Its handoff and the unmerged
  contributor guide at `a17c1f9d3d78` stay on file. REPO-RULES WP3 no longer waits for it.
