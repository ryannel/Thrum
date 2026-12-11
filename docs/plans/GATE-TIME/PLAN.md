# GATE-TIME plan

[Goal](DESIGN.md#the-goal) · [Mechanisms](DESIGN.md#mechanisms) · [File ownership](DESIGN.md#files-each-work-package-touches) · [Done-when items](DONE.json) · [Log](LOG.md) · [Test tiers](../../../ORCHESTRATE.md#test-tiers)

Work in the order below and preserve the engine behaviour each test asserts.

## Open for the user

- Assumption: a release point is the V1 exit's closing record or anything published. Every tier runs on one commit there. SHOWCASE's next replan adds the long tests to its closing work package.
- Assumption: macOS keeps checking each new binary. The owner decides any change to the builders' Developer Tools permissions.
- Assumption: the targeted merge rule covers script suites. A merge runs the suites that read its changed inputs. Main runs them all each hour.
- Assumption: a file under `tests/fixtures/` selects only the Rust tests declared to read it. A reader nobody declared is caught by the whole run on main, as for any other missed edge.
- Assumption: the merge cache may keep one whole test build, about 14 GB, above the 30 GB free-space floor.
- Assumption: a module's build cache is capped at 24 GiB and removed after 48 hours unused. WP34 records the measured working set, and the owner or lead may change either number.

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

## WP22 Water tests leave the next merge eligible for cache reuse and Cargo recompiles fewer packages across the two transitions: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP22-review.md)

## WP23 The test supervisor reports the case outcome and exact retries recover under sustained contention: done
[review record](RECORD.json)

## WP24 A change to test data or a script runs only the Rust tests and script suites that read it: done
[review record](RECORD.json)

## WP25 A merge check that follows another compiles only the packages its change reaches, and the 20 landings after it ships are collected for the five-minute count: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP25-review.md)

## WP26 Selected tests start while the remaining workspace test binaries build: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP26-review.md)

## WP28 Device tests are identifiable and their workspace count can only fall

Build next. Inventory actual device use and ratchet the count while WP27 finishes its admission repair.

## WP27 Independent checkouts can verify concurrently and a queued check judges its requested inputs

Use the ordinary Mac launcher for the two overlap trials. Keep the command logs on one clock so the
reviewer can compare admission, case execution and exit across worktrees. Exercise checkout reuse and
queued caller inputs in the admission fixtures. Update the contributor guide's FIFO paragraph with the
[checkout and capacity rules](DESIGN.md#broad-verification-admission-and-early-guards).

## WP29 An hourly main check covers device tests and builders can select touched crates

Prove the command and empty-history failure handling locally. After landing, the lead retains the first
complete scheduled pass on main for the WP32 cutover.

## WP30 Shared render changes get a GPU check under one minute before review

Qualify the explicit touched-crate selector, the combined short check for shared render and GPU crates,
and the module proof before review. WP32 covers the ordinary builder command.

## WP31 Shared render contracts fail on CPU in a small world

Use production extraction, synthetic scene application and WGSL layout validation. Trace the existing
V1 publication and slot-churn tests alongside the two-slot case.

## WP32 Merge and builder checks finish without acquiring or waiting for the GPU

Verify the hourly scheduler has a complete passing ancestor and prepare retention for the post-WP32 window.
Switch both entry points together. Trace GPU admission requests and device attempts on both CPU routes
and follow the core-only and shared sea edits through the ordinary builder workflow.

## WP33 Repeat failures reach their owners with evidence and the queue cost is measured

Route confirmed incidents through the lead. Use the existing archives for the four-day follow-up.

## WP35 A merge's check passes on a Mac loaded by compilers: tests that are fast alone are no longer stopped for the time the load took

Build first, before WP34: the test command fails about two runs in five on the loaded Mac until this lands.
Read [the design](DESIGN.md#thread-pools-and-retries-when-the-mac-has-more-work-than-processors), which holds
the 11 December measurements. The width of one and the thirty-second stop are settled; how the runner passes
the width, the measure of a busy Mac and its threshold are yours. Once the river cases run one thread wide
their weight of four reserves capacity they no longer use, so lower it if the replay shows the check gains by
it, in both profiles together. `test_exact_baselines.CaptureTiers.test_legacy_capture_cleanup` missed its
15-second wait once in 17 logged runs that day; it is `BASELINE-GUARD`'s suite and is not part of this.

## WP34 A builder run reuses its module's build cache, and each module's build output stays under a fixed size

Build first. Read [the design](DESIGN.md#module-build-cache-for-builder-checkouts): the link, the one owner and
the takeover rule are settled, and the helper's shape, the command's name and how a takeover clears
path-package output are yours. `.gitignore` ignores `**/target/`, which does not match a link, and an
untracked `target` would send every merge check of an attached checkout to the slow fallback. Set the
`Build output:` line only after WP34.1 and WP34.2 pass, and tell the lead to fast-forward the main checkout.
Before that line is set, point `scripts/match_hosting_linux.py` at its checkout's `target/`: it is the one tool
that reads `ORCHESTRATE_BUILD_OUTPUT` itself, and its Mac build and its evidence stay otherwise as they are.
If a tool cannot work through a link, write the proposal in the log before choosing another route.

## WP5 The first 20 Rust landings after the GPU-free default meet the five-minute target

Resume the [contributor guide](../../../.orchestrate/evidence/GATE-TIME/WP5/post-WP25/contributor-guide.md)
from `a17c1f9d3d78` and reconcile it with WP32. Use the [acceptance window](DESIGN.md#the-goal)
to compare the bundled and live audits through slot 20. When all 20 ordinary Rust landings are bound,
update the guide with the measured times. On a miss, preserve the window and return the dominant cost to planning.
