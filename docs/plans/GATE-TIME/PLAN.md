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
- Assumption: the whole CPU workspace runs on main every four hours, not hourly. A test the merge selection missed can sit on main for about four and a half hours. The GPU check stays hourly.
- Assumption: a check on main's tip judges only what differs from the nearest commit a check passed on. `workspace-tests` then finds a test that fails on main outside a merge's selection, not the next Ready for Review.
- Assumption: a case a busy Mac stops twice in a main-branch check leaves the run unjudged. A real hang then waits for a quiet run.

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

## WP28 Device tests are identifiable and their workspace count can only fall: done
[review record](RECORD.json)

## WP27 Independent checkouts can verify concurrently and a queued check judges its requested inputs: done
[review record](RECORD.json)

## WP29 An hourly main check covers device tests and builders can select touched crates: done
[review record](RECORD.json)

## WP30 Shared render changes get a GPU check under one minute before review: done
[review record](RECORD.json)

## WP31 Shared render contracts fail on CPU in a small world: done
[review record](RECORD.json)

## WP32 Merge and builder checks finish without acquiring or waiting for the GPU: done
[review record](RECORD.json)

## WP33 Repeat failures reach their owners with evidence and the queue cost is measured: done
[review record](RECORD.json)

## WP35 A merge's check passes on a Mac loaded by compilers: tests that are fast alone are no longer stopped for the time the load took: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP35-review.md)

## WP34 A builder run reuses its module's build cache, and each module's build output stays under a fixed size: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP34-review.md)

## WP36 A merge that will fail on formatting, a guard or a lint is told so at its first failed step, and two modules that add tests to the device inventory no longer conflict

Build after `PLATFORM-RUNTIME-MAC` WP9, then WP37 to WP42 in order, each from its part of
[the design](DESIGN.md#machine-time-for-the-checks).

## WP37 A main-branch check fails only for a fault: a case that a busy Mac stopped twice leaves the run unjudged, and no commit is blamed for it

Reuse WP35's busy measure and fixture. If a case in WP37.2 was renamed, replay its replacement and say so.

## WP38 A change that reaches no package compiles nothing in its check, and each guard and script suite runs only when the change touches what it reads

Edit no guard and no suite. WP24's audit in the evidence folder shows how the first nine suites were established.

## WP39 A check on a checkout that matches main judges only what no passing check has covered, where it ran the whole workspace

Main takes about 200 commits a day, so search far enough back. Merge
verification runs the check through `scripts/merge_verify.py` in its own checkout: its passes must reach the
same store.

## WP40 A main-branch check with nothing new to judge ends in seconds, and the whole CPU workspace runs on main every four hours where it ran every hour

Tell the lead to fast-forward the main checkout when a settings line lands, here and in WP41.

## WP41 The main-branch GPU checks hold a GPU slot only while device tests run, so a builder's device check no longer waits while they compile

The scheduler's environment may not name the orchestrate script: `scripts/test_gpu_tests_schedule.py` shows
one way to find it. If a scheduled run cannot reach the `lock` command by any route, write the proposal in the log and
end `BLOCKED` with the settings lines unchanged.

## WP42 Confirming and tracing a failure on main reruns only what failed, where each step ran the whole check again

Whether failure entries expire is yours.

## WP5 The first 20 Rust landings after the GPU-free default meet the five-minute target

Resume the [contributor guide](../../../.orchestrate/evidence/GATE-TIME/WP5/post-WP25/contributor-guide.md)
from `a17c1f9d3d78` and reconcile it with WP32. Use the [acceptance window](DESIGN.md#the-goal)
to compare the bundled and live audits through slot 20. When all 20 ordinary Rust landings are bound,
update the guide with the measured times. On a miss, preserve the window and return the dominant cost to planning.
