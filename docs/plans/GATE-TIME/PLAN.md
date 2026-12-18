# GATE-TIME plan

[Goal](DESIGN.md#the-goal) · [Mechanisms](DESIGN.md#mechanisms) · [File ownership](DESIGN.md#files-each-work-package-touches) · [Done-when items](DONE.json) · [Log](LOG.md) · [Test tiers](../../../ORCHESTRATE.md#test-tiers)

Work in the order below and preserve the engine behaviour each test asserts.

## Open for the user

- Assumption: a release point is the V1 exit's closing record or anything published. Every tier runs on one commit there. SHOWCASE's next replan adds the long tests to its closing work package.
- Assumption: macOS keeps checking each new binary. Changing the builders' Developer Tools permissions is the owner's.
- Assumption: a merge runs only the script suites that read its changed inputs. Main runs them all each hour.
- Assumption: a file under `tests/fixtures/` selects only the Rust tests declared to read it. The whole run on main catches an undeclared reader.
- Assumption: the merge cache may keep one whole test build, about 14 GB, above the 30 GB free-space floor.
- Assumption: a module's build cache is capped at 24 GiB and removed after 48 hours unused. The owner or lead may change either number.
- Assumption: the whole CPU workspace runs on main every four hours, so a test the merge selection missed can sit about four and a half hours. The GPU check stays hourly.
- Assumption: a check on main's tip judges only what differs from the nearest commit a check passed on. `workspace-tests` then finds a test that fails on main outside a merge's selection, not the next Ready for Review.
- Assumption: a case a busy Mac stops twice in a main-branch check leaves the run unjudged. A real hang then waits for a quiet run.
- Assumption: the pass record does not know the machine. After a macOS or tool update, the fault is found at the next commit that reaches a package.
- Assumption: a merge's retry is judged on processor time, so a test that mostly waits can take thirty seconds alone and pass. The other choice is a verdict that moves with the Mac's load.
- Assumption: CPU tests behind a Cargo feature run in every merge that reaches their package, one more test binary for the SDK, not only in the four-hourly long tests.
- Assumption: only a work package a planner wrote can hold a test out of its tier. A builder cannot move a failing test to the long tier alone.
- Assumption: guard refusal controls (2D profile and SDK surface) run on main in `workspace-tests`, not in a merge's check. Each guard's check on workspace packages and the repository guard's profile-file parity check stay in the merge check.
- Assumption: on macOS a merge that compiles Rust type-checks the workspace for Windows (`x86_64-pc-windows-msvc`), warnings allowed. Linux and the four shipped and iPhone Clippy runs stay in four-hourly `cross-target` on main.
- Assumption: a long device case may hold a GPU slot for ten minutes, a third of the thirty-minute hold limit, because the same case ran twice as long in one main-branch run as in another. The lead may change either number.

## WP1 Long water, exit, flythrough and shore-blend tests run on main: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP1-review.md)

## WP6 Feature-gated test breaks fail the merge check: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP6-review.md)

## WP8 Merge tests run side by side with step timings: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP8-review.md)

## WP7 Merge checks run only tests reachable from the change: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP7-review.md)

## WP2 Nothing in a merge's check is built and run twice: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP2-review.md)

## WP10 A record shows where a builder's session goes: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP10-review.md)

## WP12 Merge checks refuse unplanned limit exemptions, main-tier tests or binaries: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP12-review.md)

## WP9 Merge-tier tests take ten seconds or less: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP9-review.md)

## WP13 Merge-tier tests over ten seconds are stopped: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP13-review.md)

## WP11 Package integration tests build into one binary: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP11-review.md)

## WP3 Slow water-scene tests move to main or are made fast: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP3-review.md)

## WP4 Three GPU reference tests become short behaviour tests: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP4-review.md)

## WP14 The full workspace check passes on a busy Mac: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP14-review.md)

## WP15 Merge verification reuses a bounded local Cargo cache: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP15-review.md)

## WP17 A busy Mac can verify a merge when fast tests time out on their first attempt: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP17-review.md)

## WP16 The long tests on main pass every run: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP16-review.md)

## WP18 Merge check logs survive worktree cleanup and check-log rotation: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP18-review.md)

## WP19 Successive Rust landings reuse compiled artifacts within the Mac’s disk budget: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP19-review.md)

## WP20 The required guards, script suites and lints take less of a landing’s wall time: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP20-review.md)

## WP21 Overlapping Rust checks finish sooner under builder load: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP21-review.md)

## WP22 Water tests leave the next merge eligible for cache reuse: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP22-review.md)

## WP23 Exact retries recover under sustained contention: done
[review record](RECORD.json)

## WP24 A change to test data or a script runs only what reads it: done
[review record](RECORD.json)

## WP25 A merge check that follows another compiles only what its change reaches: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP25-review.md)

## WP26 Selected tests start while the remaining workspace test binaries build: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP26-review.md)

## WP28 Device tests are identifiable and their workspace count can only fall: done
[review record](RECORD.json)

## WP27 Independent checkouts can verify concurrently: done
[review record](RECORD.json)

## WP29 An hourly main check covers device tests: done
[review record](RECORD.json)

## WP30 Shared render changes get a GPU check under one minute before review: done
[review record](RECORD.json)

## WP31 Shared render contracts fail on CPU in a small world: done
[review record](RECORD.json)

## WP32 Merge and builder checks finish without acquiring or waiting for the GPU: done
[review record](RECORD.json)

## WP33 Repeat failures reach their owners with evidence: done
[review record](RECORD.json)

## WP35 A merge's check passes on a Mac loaded by compilers: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP35-review.md)

## WP34 A builder run reuses its module's build cache: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP34-review.md)

## WP36 A merge fails fast at its first failed format, guard or lint step: done
[review record](RECORD.json)

## WP37 Main-branch checks distinguish load timeouts from faults: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP37-review.md)

## WP38 Merge steps and suites run only when changes reach their inputs: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP38-review.md)

## WP43 Merge retries judge a test on its own processor time: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP43-review.md)

## WP44 Browser SDK and AudioWorklet lints run in the merge check: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP44-review.md)

## WP45 Every compiled CPU test runs in a CPU tier: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP45-review.md)

## WP46 A change to a document or a fixture runs the tests that read it: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP46-review.md)

## WP48 Guard refusal controls run on main, and merge selection stops at what compiles: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP48-review.md)

## WP49 A change that breaks non-Apple compilation fails its merge's check: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP49-review.md)

## WP47 A test held out of its tier names the work package that will return it: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP47-review.md)

## WP39 A check on a checkout that matches main judges only what no passing check has covered: done
[review](../../../.orchestrate/evidence/GATE-TIME/WP39-review.md)

## WP40 A main-branch check with nothing new to judge ends in seconds: done
[review record](RECORD.json)

## WP50 Each case of the mixed-mesh field flythrough on main finishes within ten minutes on the GPU, and the cases still prove what the one case proved

[The design](DESIGN.md#a-long-device-case-fits-inside-one-gpu-hold-wp50) lists what the cases keep proving and
what the work may not trade away. `build/gate-time-444af146` at `305a007a7` holds the cut into ten cases, with
all eleven of the binary's cases measured passing and the longest hold 375 s ([the handoff](../../../.orchestrate/evidence/GATE-TIME/WP50-handoff.md)).
Keep that commit as it is. Its measurements are WP50.2's evidence while the binary's test files stay as it has
them, so a rebase needs no second timing run.

What is left is WP50.3, on top of it: [the cases of a cut count as one device case](DESIGN.md#the-cases-of-a-cut-count-as-one-device-case-wp50).
Change the count in `scripts/device_tests.py` and leave the ratchet in `scripts/shape_rules.py` alone. Record
the cut against WP50.1, then run `python3 scripts/shape_rules.py tighten`: the `device-tests` total must not
rise. If the count cannot be made without changing the ratchet, end `BLOCKED` with why.

## WP41 The main-branch GPU checks hold a GPU slot only while device tests run, so a builder's device check no longer waits while they compile

`build/gate-time` at `5cd962f4f` holds the unmerged work, and [the handoff](../../../.orchestrate/evidence/GATE-TIME/WP41-handoff.md) says what is
there and what to run next. Rebase it onto WP50. `ORCHESTRATE.md` and `CONTRIBUTING.md` still say one binary at
a time: reword them, and tell the lead to fast-forward the main checkout. Take WP41.3's run after that.

## WP42 Confirming and tracing a failure on main reruns only what failed, where each step ran the whole check again


## WP5 The first 20 Rust landings after the GPU-free default meet the five-minute target

Resume the [contributor guide](../../../.orchestrate/evidence/GATE-TIME/WP5/post-WP25/contributor-guide.md)
from `a17c1f9d3d78` and reconcile it with WP32. Use the [acceptance window](DESIGN.md#the-goal)
to compare the bundled and live audits through slot 20. When all 20 ordinary Rust landings are bound,
update the guide with the measured times. On a miss, preserve the window and return the dominant cost to planning.
