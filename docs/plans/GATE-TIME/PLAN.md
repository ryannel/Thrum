# GATE-TIME plan

[Goal](DESIGN.md#the-goal) · [Mechanisms](DESIGN.md#mechanisms) · [File ownership](DESIGN.md#files-each-work-package-touches) · [Done-when items](DONE.json) · [Log](LOG.md) · [Test tiers](../../../ORCHESTRATE.md#test-tiers)

Work in the order below and preserve the engine behaviour each test asserts.

## Open for the user

- Assumption: a release point is the V1 exit's closing record or anything published. Every tier runs on one commit there. SHOWCASE's next replan adds the long tests to its closing work package.
- Assumption: macOS keeps checking each new binary. The owner decides any change to the builders' Developer Tools permissions.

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

## WP5 The first 20 Rust landings after the speedups meet the five-minute target

Recover the contributor-guide edits from the unmerged `ee1a0e1110dd` on `build/gate-time-wp5-resume`
and reuse [WP5.2’s Mac proof](../../../.orchestrate/evidence/GATE-TIME/WP5/contributor-guide-2026-11-30.md).
Check the guide against the shipped runner and update its timing from the [post-WP22 window](DESIGN.md#the-goal).
Finish the original post-WP21 audit with evidence for each exclusion. Score the post-WP22 window
independently. Report how many landings remain or, if the completed window misses, where the time went.
