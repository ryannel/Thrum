# GATE-TIME plan

[Goal](DESIGN.md#the-goal) · [Mechanisms](DESIGN.md#mechanisms) · [File ownership](DESIGN.md#files-each-work-package-touches) · [Done-when items](DONE.json) · [Log](LOG.md) · [Test tiers](../../../ORCHESTRATE.md#test-tiers)

Work in the order below and preserve the engine behaviour each test asserts.

## Open for the user

- Assumption: a release point is the V1 exit's closing record or anything published. Every tier runs on one commit there. SHOWCASE's next replan adds the long tests to its closing work package.
- Assumption: macOS keeps checking each new binary. The owner decides any change to the builders' Developer Tools permissions.
- Assumption: the owner's rule of 20 November, that a merge runs the tests its change touches and everything runs on main, covers the script suites too. From WP24 a merge runs the suites that read what it changed, and main runs them all each hour.
- Assumption: a file under `tests/fixtures/` selects only the Rust tests declared to read it. A reader nobody declared is caught by the whole run on main, as for any other missed edge.
- Assumption: the merge cache may keep one whole test build, about 14 GB where it kept 8 GiB, above the 30 GB free-space floor.

## WP1 A merge's check no longer runs the ten-minute gale, the stepped hour, the field flythroughs or the shore-blend solve, and they pass on main after each merge: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP1-review.md)

## WP6 A change that breaks a test behind a Cargo feature fails its merge's check, and those tests run on main after each merge: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP6-review.md)

## WP8 A merge's check runs its tests side by side and takes minutes where it took twenty: it says where its time went, and a test that runs over a minute fails it: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP8-review.md)

## WP7 A merge's check runs only the tests of the packages its change can reach, and the whole workspace's tests run on main after each merge: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP7-review.md)

## WP2 Nothing in a merge's check is built and run twice, and the atmosphere's Monte Carlo reference no longer runs in it: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP2-review.md)

## WP10 A record shows where a builder's session goes: the model's own time, each kind of command and each wait: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP10-review.md)

## WP12 A merge's check refuses a new test-limit exemption, main-tier test or test binary that no plan asked for, and reports the tests' summed time and the GPU tests' share: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP12-review.md)

## WP9 Every test in a merge's check takes about ten seconds or less, outside the water scene: each slower one was made fast, or runs on main after merges with its risk written down: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP9-review.md)

## WP13 A test over ten seconds in a merge's check is stopped, and fails the check unless it passes within ten seconds alone: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP13-review.md)

## WP11 Each package's integration tests build into one test binary, and a merge's check spends less time linking them and running each for the first time: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP11-review.md)

## WP3 The water scene's slow tests leave a merge's check or are made fast: the foam's ten-minute moored run passes on main after each merge, and the check still runs the wind sweep: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP3-review.md)

## WP4 Three tests that held GPU output to a reference are replaced by short tests of the behaviour: the mirror pool, the cooked cloud march and the scene-view shader text: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP4-review.md)

## WP14 The full workspace check passes when a fast test needs more time on a busy Mac: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP14-review.md)

## WP15 Merge verification reuses a bounded local Cargo cache: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP15-review.md)

## WP17 A busy Mac can verify a merge when fast tests time out on their first attempt: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP17-review.md)

## WP16 The long tests on main pass every run: each test behind a Cargo feature runs in a process of its own, as tests do before a merge: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP16-review.md)

## WP18 Merge check logs survive worktree cleanup and check-log rotation: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP18-review.md)

## WP19 Successive Rust landings reuse compiled artifacts within the Mac’s disk budget: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP19-review.md)

## WP20 The required guards, script suites and lints take less of a landing’s wall time: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP20-review.md)

## WP21 Overlapping Rust checks finish sooner under builder load: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP21-review.md)

## WP22 Water tests leave the next merge eligible for cache reuse and Cargo recompiles fewer packages across the two transitions

Resume from `da516e2b0` on `build/gate-time-wp22`. Use the archived Cargo logs for the
[two transitions](DESIGN.md#wp22-restore-merge-cache-reuse-after-water-tests-generate-river-products).
Carry forward the WP22.1 product and caller fixtures and the WP22.3 expiry fixture. At cutover, trace
the next eligible singleton and batch invocations and the live collector's first enabling push.
[WP22 handoff](../../../.orchestrate/evidence/GATE-TIME/WP22-handoff.md)

## WP23 The test supervisor reports the case outcome and exact retries recover under sustained contention

Use the archived `plunge_gpu` failure and the two water cases whose serial retries expired.
Exercise the production runner with focused cases while the post-WP22 window collects ordinary landings.
[Runner work](DESIGN.md#wp23-first-pass-supervision-and-serial-retries-under-sustained-contention)

## WP24 A change to test data or a script runs only the Rust tests and script suites that read it

The selection lives in `tools/xtask/src/selection.rs` and the script-suite step in `tools/xtask/src/main.rs`.
`./dev selection --paths` prints what a list of paths selects, and both items' checks read it. The changed
paths of the 14 frozen landings are in the
[reader audit](../../../.orchestrate/evidence/GATE-TIME/WP5/dec02-frozen/post-WP22/audit.json). The script suites
and `tests/fixtures/` belong to their modules, so read them and edit none.
WP24.1 and WP24.3 are unchanged and passed four reviews on main's code. WP24.2 was replanned after its fourth
failed review: main's `tools/xtask/src/selection/suites/script_inputs.py` follows path expressions, and this pass
replaces that with the by-name derivation, whose reason the design gives.
[Selection work](DESIGN.md#wp24-select-test-data-and-script-suites-by-what-reads-them)

## WP25 A merge check that follows another compiles only the packages its change reaches, and the 20 landings after it ships are collected for the five-minute count

The cache's size and eviction are in `scripts/merge_verify.py`, the collector's window list in
`scripts/merge_check_archive.py` and the reader in `scripts/verify_merge_window.py`. For WP25.1,
compare the package selection with Cargo’s compile lines before first dispatch in the paired run logs.
WP25.2 replays the frozen December 2 window from `tests/fixtures/gate-time/post-WP22/`.
This landing opened the historical `post-WP25` window.
[Cache and window work](DESIGN.md#wp25-keep-the-test-build-between-checks-and-open-the-next-window)

## WP26 Selected tests start while the remaining workspace test binaries build

Use the [three qualification changes](DESIGN.md#wp26-overlap-the-workspace-test-build-and-test-execution)
to compare the existing and revised runner under comparable builder load. Keep the six full command logs
for review. Read the elapsed time and exit status from each, compare the three-run totals, and compare the
broad rebuild with its paired control.
Prepare retention before enabling the qualified runner. Record the enabling main push and UTC time in
`WP5/post-WP26/activation.json` and check them against the live collector.

## WP28 Device tests are identifiable and their workspace count can only fall

Build next. Inventory actual device use and ratchet the count while WP27 finishes its admission repair.

## WP27 Independent checkouts can verify concurrently and a queued check judges its requested inputs

Use the ordinary Mac launcher for the two overlap trials. Keep the command logs on one clock so the
reviewer can compare admission, case execution and exit across worktrees. Exercise checkout reuse and
queued caller inputs in the admission fixtures. Update the contributor guide's FIFO paragraph with the
[checkout and capacity rules](DESIGN.md#broad-verification-admission-and-early-guards).

## WP29 An hourly main check covers device tests and builders can select touched crates

Prove the scheduled command locally. Retain its first main result before WP32.

## WP30 Shared render changes get a GPU check under one minute before review

Time the combined shared-crate check. Record module GPU proof before review.

## WP31 Shared render contracts fail on CPU in a small world

Use production extraction, synthetic scene application and WGSL layout validation.

## WP32 Merge and builder checks finish without acquiring or waiting for the GPU

Switch both entry points together and reconcile the live proof rules with the command logs.

## WP33 Repeat failures reach their owners with evidence and the queue cost is measured

Route confirmed incidents through the lead. Use the existing archives for the four-day follow-up.

## WP5 The first 20 Rust landings after WP26 meet the five-minute target

Resume the contributor guide from `a17c1f9d3d78`.
[Mac guide proof](../../../.orchestrate/evidence/GATE-TIME/WP5/post-WP25/contributor-guide.md).
Keep the completed post-WP21 window, the 14-row post-WP22 miss and the tracked post-WP25 miss.
The latter has 19 bound rows and a reserved slot at `63330b8bc`. Any later attribution belongs
with that historical window.

After WP26's enabling push, run the tracked reader on `WP5/post-WP26` in the evidence folder with
`--archive .orchestrate/evidence/GATE-TIME/merge-verification`. Bundle its marker and original
inputs through slot 20 in `tests/fixtures/gate-time/post-WP26/`. Compare the bundled and live
audits through the same push. Other modules' ordinary landings supply the observations. At 20
with no gaps, update the guide with the measured times. On a miss, retain the figures and the
boundary and return the dominant cost to planning.
