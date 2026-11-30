# GATE-TIME plan

A merge's check takes about five minutes: it runs the fast tests its change can reach, side by side, and
everything else runs on main after the merge. [Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-6-the-cleanup-of-20-november) ·
[test tiers](../../../ORCHESTRATE.md#test-tiers)

Read [the goal](DESIGN.md#the-goal), [Mechanisms](DESIGN.md#mechanisms) and
[the files each work package touches](DESIGN.md#files-each-work-package-touches) before any work package. Every file here is
another module's: change nothing those tests assert about the engine. The work packages are in build order.

## Open for the user

- Assumption: WP19 starts at WP15’s 8 GiB cache cap. If the useful build still exceeds it after reducing debug information, WP19 may resize the cap to the measured working set while preserving the 30 GB free-space floor and transient headroom.
- Assumption: the 30-second serial retry qualified for the workspace check is long enough for a merge under overlapping CPU and Metal work. WP17 tests that assumption against the 28 November failures. The merge runner enforces ten seconds on a quiet Mac and accepts a longer pass only with observed overlap from another test run during that retry.
- Assumption: "the number of test binaries can only go down" counts the binaries no plan names, 43 of 275 today, because approved open items name 147 not yet written; WP11 takes the whole number from 263 to about 110. The other choice rewrites the 176 binary names in 17 modules' open items now, and freezes the whole number.
- Assumption: the stepped hour, the foam's ten-minute moored run, the three field flythroughs and the shore-blend solve run whole on main after merges, like the gale. The other choice keeps a short run of any in every merge's check.
- Assumption: the whole workspace's tests run on main at most once an hour, with no `gpu` lock, which would hold a GPU slot through the build. The other choice is every four hours under the lock, like the long tests and exact images.
- Assumption: a work package's Ready for Review still runs the whole workspace's tests, so a missed edge on main holds every module's until it is fixed or reverted. The other choice selects that run by the work package's own change, a change to the orchestrate script.
- Assumption: the tests behind a Cargo feature run on main with the long tests, and every merge compiles them. The other choice runs them only in the item checks that name them.
- Assumption: a release point is the V1 exit's closing record or anything published, and every tier runs there on one commit; `SHOWCASE`'s next re-plan adds the long tests to its closing work package. The other choice names other release points.
- Assumption: the atmosphere's Monte Carlo reference is deleted, about 2,200 lines; the night checks and the twilight guard stay in the check. The other choice keeps it as an ignored diagnostic.
- Assumption: three more tests that hold GPU output to a reference are replaced by short tests of the behaviour, about 1,400 lines: the mirror pool's rounding-allowance proof, the cooked cloud march's f64 reference and the scene-view shader hashes. The other choice keeps any of the three.
- Assumption: the smallest world and no device for logic bind tests written or changed from 21 November, and WP9 and WP3 apply them to the tests over ten seconds. The other choice also sweeps the 1,290 faster tests, for at most 141 s summed.
- Assumption: on main, the tests behind a Cargo feature run each in a process of its own, as a merge's tests do, and are stopped only as a hang, at 120 seconds. The other choice keeps a binary's tests in one process and repairs the cap in `thrum-render`'s library tests, which the next process-wide limit would pass again.
- Assumption: macOS's check of each new binary stays on. The other choice is yours alone: listing the builders' apps under Developer Tools in System Settings removes that cost, and an OS security check with it.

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

## WP18 Merge check logs survive worktree cleanup and check-log rotation

Capture from the configured entry through cache admission or fallback. Deliver the repeatable window reader as `.orchestrate/evidence/GATE-TIME/WP18/verify_window.py <window-directory>`. It checks provenance, ordered membership and both bounds, exits nonzero on gaps or a miss, and reports how many observations are still needed. Exercise it on a complete sample, a missing early log, a duplicate invocation and a six-over sample with a passing median.

## WP19 Successive Rust landings reuse compiled artifacts within the Mac’s disk budget

Start with the full-to-small cache transition and the real caller fallbacks in the rollout audit. Measure retained useful artifacts, cold links and command wall time after a different commit. Keep guards, compiler diagnostics and the Mac’s free-space floor.

## WP20 The required guards, script suites and lints take less of a landing’s wall time

Measure the fixed costs on top of WP19. Qualify the chosen step schedule with builders working, including a narrow selection for which the test bodies cost almost nothing.

## WP21 Overlapping Rust checks finish sooner under builder load

Compare WP20 and WP21 at similar outside load and keep WP17’s timeout verdicts. The three-transition trial qualifies the runner on either side of WP21 activation.

## WP22 Water tests leave the next merge eligible for cache reuse and the configured check finishes sooner

Start with the [river-store fallback](../../../.orchestrate/evidence/GATE-TIME/WP5-handoff.md).
Qualify the [matched transitions](DESIGN.md#wp22-restore-merge-cache-reuse-after-water-tests-generate-river-products)
before enabling the change on main. At cutover, verify cache admission on the singleton builder and batch
merge routes that held the legacy products. Record the enabling push and confirm the live collector protects
the new window.

## WP5 The first 20 Rust landings after the speedups meet the five-minute target

Recover the contributor-guide edits from the unmerged `ee1a0e1110dd` on `build/gate-time-wp5-resume`
and reuse [WP5.2’s Mac proof](../../../.orchestrate/evidence/GATE-TIME/WP5/contributor-guide-2026-11-30.md).
Check the guide against the shipped runner and update its timing from the [post-WP22 window](DESIGN.md#the-goal).
Preserve the 30- and 45-landing histories, the WP15 audit with 17 inferred selections, and the frozen
14-row post-WP21 snapshot. Finish the original post-WP21 table with evidence for each exclusion.
Score `WP5/post-WP22` independently. Report the remaining count while collecting, or the remaining
costs if the completed window misses.
