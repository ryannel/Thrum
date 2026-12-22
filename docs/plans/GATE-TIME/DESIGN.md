# Gate time: a merge's check takes about five minutes, because it runs the fast tests its change can reach, side by side and each once, and everything else runs on main after the merge

20 November 2026, revised 21 November for [four changes to how tests are written and built](#measured-again-on-21-november),
and again that day for [the guard rules](#the-guard-rules) that hold them. Revised 28 November for
[the feature tests' own processes on main](#feature-tests-in-processes-of-their-own), which WP16 builds, after
the main-branch check `long-tests` failed about every other run. It changes how `./dev long-tests` runs the
tests behind a Cargo feature. [WP17](#merge-timeouts-under-load) goes first to recover merge checks that
hit their time limit while builders and other checks share the Mac. Revised 2 December after the post-WP22
window missed: [WP24](#wp24-select-test-data-and-script-suites-by-what-reads-them) and
[WP25](#wp25-keep-the-test-build-between-checks-and-open-the-next-window) ship before a new
post-WP25 window opens. Revised 4 December after that window missed both bounds.
[WP26](#wp26-overlap-the-workspace-test-build-and-test-execution) qualifies a change to the test runner
before the post-WP26 window opens. The [7 December GPU-free merge decision](#gpu-free-merge-check) sets the next change to these tiers.
Revised 11 December after the merge's check failed about two runs in five on a Mac loaded by compilers:
[WP35](#thread-pools-and-retries-when-the-mac-has-more-work-than-processors) answers it.
Revised 12 December for [the machine time the checks take](#machine-time-for-the-checks), which WP36 to WP42
build after `PLATFORM-RUNTIME-MAC` WP9.
Revised 13 December for [the checks' own must-fix findings](#a-verdict-that-can-be-trusted) (WP43 to WP47), and
14 December after merge checks ran 40 to 54 minutes in profile controls and over-broad SDK reach and let non-Apple
compile breaks through: [WP48](#profile-controls-move-to-main-and-selection-stops-at-what-compiles-wp48) and
[WP49](#a-non-apple-type-check-runs-before-a-merge-that-compiles-rust-wp49) land right after WP46.
Revised 18 December after WP41's review found one long device case that outlasts a thirty-minute GPU hold:
[WP50](#a-long-device-case-fits-inside-one-gpu-hold-wp50) shortens it, and builds before WP41, which now holds
a slot for each device case. Revised again that day after WP50 cut the case into ten and the device-case
ceiling refused them: [the cases of a cut count as one](#the-cases-of-a-cut-count-as-one-device-case-wp50).
Revised 20 December after three faults in the tests of a package its own landing changed reached main in two
days: [WP51](#a-merge-runs-the-doc-tests-and-feature-cases-of-the-packages-it-tests-wp51) gives a merge that
package's doc tests and feature cases.
Revised 22 December after two morning merge checks failed on tests stopped at ten seconds while waiting on
child-program launches: [WP52](#child-programs-in-tests-and-macoss-first-run-scan-wp52) confirms and fixes the
cause in `xtask`'s `retrace::tests`, `since_pass::tests` and `check_schedule::tests`, stops workspace tests
outside `thrum-cli` and `thrum-lightbake` from writing or copying new executables to run directly, and adds the
rule to the engineering tests guidance.
[Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-6-the-cleanup-of-20-november) ·
[test tiers](../../../ORCHESTRATE.md#test-tiers), the policy this module applies ·
[what is proved, and how hard](../../../ORCHESTRATE.md#what-is-proved-and-how-hard)

The findings this module answers are cited by id, such as L1-01. They are in the cleanup review of 20 November,
which is kept in the main checkout at `/Users/ryannel/Workspace/thrum/tmp/cleanup-2026-11-20/`: `REPORT.md` ranks
them, `results.json` holds each finding with its verifier's note, and `verified/` holds the notes in full. Where a
verifier corrected a finding, the verifier is right. `HARDENING.md` beside them is the second read of this plan
that the third revision applied.

## The request

The owner, 20 November 2026: "We want to do a code cleanup and consolidation for Thrum." The lead's task for the
plan: make Thrum cheaper to change, with "a shorter merge gate, no tools, records or code that nothing uses, and
no proof heavier than the fault it guards", and without changing "what the engine draws, simulates or sends".
Gate time comes first, "because every merge pays it".

The owner again that day, on the ten-minute gale: "we can't have tests that run for this long in the regular test
suite. We need to think carefully about what risks we're willing to take and when we run everything vs when our
tests can be more targeted. I think it has to stay off every merge check." The lead's task from it: no long run
in any merge's check, "not even a 60-second slice", unless a short run is shown to catch a kind of fault nothing
else catches, and a written test-tier policy applied to every test over about a minute.

And the owner's decision later that day, as the lead gave it: the merge tier is targeted. "Every merge runs only
the tests for what the change touches, and the full workspace runs on main. Replace the whole-workspace merge
check." The design must say how the selection is computed, what a shared input selects, that a selection it
cannot compute falls back to the whole workspace, and the risk accepted, and the saving is measured before the
switch is turned on.

The owner once more that day, with WP1 landed and a merge's check at 21 to 24 minutes: "A 20min merge check still
sounds crazy. Tests are meant to be fast." The lead's task from it: set the merge check's goal at a few minutes for
a typical landing, start from a measurement of where a check spends its time, and choose the approach that best
gets there. Every test left in the merge tier is fast, a slow behaviour test belongs in the main tier with its
risk written down, and a test that is slow because of how it was written can be made fast.

And on 21 November, of four changes the lead put to the owner to make tests faster: "These all sound really
reasonable." They are: a merge-tier test proves its behaviour on the smallest world that shows it, and full-size
runs belong to the main tier; logic is tested without a device, and a GPU test covers only what a GPU alone can
show, at a small target; the 265 test binaries go towards one a package, to cut link and first-run time; and where
a builder's session goes is measured before any rule about it changes. The lead's task from it: place each in a
work package with items a builder can prove, as a standing rule for new tests where it is a rule, and plan the last
as "a measurement, not a rule". Guard text for the skills and lint rules were being agreed with the owner apart
from that plan.

They were agreed later that day: "Yes, plan it." The lead's task from it: the fast-test habits (small worlds, CPU
first, few binaries, long runs off the merge path) hold "without anyone remembering them". What must hold every
time goes in the merge check, because Codex and Claude builders both pass through it, and not in a hook, which a
Codex builder never runs. Four rules go there, beside the counts that only fall: a test over the limit is stopped
and fails, at sixty seconds now and ten once WP9 lands; the tests exempt from that limit can only shrink; the
main-tier list can only shrink unless a plan says otherwise; and the number of test binaries can only go down.
The check's report gains the summed test time and the GPU tests' seconds, and no gate is put on a check's total
time, which "would fail good work" at the load checks run under. The owner "accepted the 10 s limit and that a
new long test needs a plan decision". The same task gives [TEST-SUPPORT](../TEST-SUPPORT/DESIGN.md) a block in
the engineering skill on writing a test, and the project settings three rules for the tests a plan adds.

## The goal

**The median merge Rust check takes at most 300 seconds on this Mac while builders work, with at most five of
20 over 300 seconds.** This is a closing measurement across ordinary landings. Each individual merge keeps its
correctness verdict. WP15's activation at `b527c1680` on 25 November is now a historical baseline. The first
20 candidate runs had a 439.8 s median and 16 over 300 s. The ledger retained the durations, but only three
selection and step summaries survived. Treat the 17 reconstructed selections as inferred. The thirty-landing
trend and the failed 45-landing sample also stay in the record. [WP5 handoff](../../../.orchestrate/evidence/GATE-TIME/WP5-handoff.md)

**Post-WP21 window.** The activation push was `33782e2c9e8225f43929736ba4fa095daad14414` at
07:23:48 UTC on 30 November. Through `c7d300fb0`, 13 of the first 14 verified landings exceeded 300 s.
Their median was 751.7 s. Even six zero-second landings would leave the final median at 584.15 s.
The completed window had a 779.0 s median and 18 of 20 over 300 s. Its frozen audit records the historical
miss. [Post-WP21 closeout](../../../.orchestrate/evidence/GATE-TIME/WP5/dec02-frozen/post-WP21/closeout.md)

**Post-WP22 window.** The activation push was `5ad6df8c92f65be892770f31bac4011902c19786` at 07:02:34 UTC
on 1 December. Through `8300f8a01`, the 14 bound landings had a 578.4 s median and 12 over 300 s. Six
zero-second landings would still leave a 514.45 s median, so the window is a miss and stays frozen at those
14 rows. Nothing more is collected for it. Thirteen of the 14 ran warm in the detached cache, and three costs
recur in their logs:

- Every check compiled 30 to 44 of the 47 workspace packages before its first test dispatch, whatever it
  selected. The five checks that selected two to six packages compiled 27 to 41 packages outside their
  selection. Each check built 13.9 to 14.4 GB and the 8 GiB cap then evicted the test units, so the next
  check built them again. The test build had a 207.5 s median.
- The guard lane (the exact-baseline guard, the repository guards and the script suites, one after another)
  had a 282.3 s median and ran from 228 to 441 s. No landing could finish before its guard lane did,
  whatever its Rust tests took, and in six of the 14 that lane alone passed 300 s. `test_exact_baselines.py` took 69 to 99 s and
  `test_merge_verify.py` 41 to 49 s in the two logs read suite by suite, on landings that touched neither.
- Five checks ran the whole workspace for a file under `tests/fixtures/` that only a script reads.

[Post-WP22 record](../../../.orchestrate/evidence/GATE-TIME/WP5/dec02-frozen/post-WP22/record.md) · [Landing table](../../../.orchestrate/evidence/GATE-TIME/WP5/dec02-frozen/post-WP22/landing-times.md) · [Reader audit](../../../.orchestrate/evidence/GATE-TIME/WP5/dec02-frozen/post-WP22/audit.json)

**Post-WP25 window.** The push that enabled WP25's cache with WP24's selection was
`87c9ab3525503e437c0e879ffcde0c31a7a3e017` at 01:09:32 UTC on 3 December 2026.
Through `c487c7312`, the reader binds 19 distinct successes. Eleven exceeded 300 s. Push
`63330b8bc` has two possible successes and reserves the remaining slot. Even inserting 0 s puts
320.4 and 347.6 s in the middle, so **334.0 s is a lower bound** on the final median. Both targets
were missed. Keep the marker, the 19 rows and both possible bindings in the
[tracked fixture](../../../tests/fixtures/gate-time/post-WP25/). The reader correctly reports
incomplete. Only original evidence identifying the verification used can settle the last time.

**Post-WP26 window.** The overlap runner reached main at `5f3f3de61` on 5 December at 06:50:15 UTC.
The 7 December audit bound 19 landings. Sixteen exceeded 300 s, so the five-overrun limit was already
missed. Push `8e8a9c5a1` reserves the remaining slot. Preserve the marker, bindings, original streams
and gap at their original boundary. The reader reports incomplete until the gap can be attributed.
[Activation](../../../.orchestrate/evidence/GATE-TIME/WP5/post-WP26/activation.json)

**WP5 was dropped by the owner on 22 December 2026.** The window below is the record of how it would have been scored.

**WP5 acceptance window.** WP32 prepares retention for `WP5/post-WP32` before switching the defaults.
The live collector pins the first main push, singleton or batch, that enables GPU-free verification for both
ordinary entry points. Record its tip, UTC push time and configured command in `post-WP32/activation.json`.
Retain pushes, bindings and original streams through slot 20 and review. Count only later ordinary Rust
landings whose verification started after activation. Qualification replays, the enabling push and the
separate four-day queue report supply no substitute observations. Review fixes and collector restarts
keep the original boundary.

WP5.1 runs `scripts/verify_merge_window.py tests/fixtures/gate-time/post-WP32`. Bundle that
marker's archive through the first 20 slots. Compare it with the live audit using
`--archive .orchestrate/evidence/GATE-TIME/merge-verification` through the same push.
A gap reserves its place. An incomplete audit and a complete miss both exit 1.

Walk actual main pushes in order. Match the pushed non-plan tree and command to its successful pre-push
verification and the unique invocation in the run ledger and WP18 archive. A Rust landing is one whose check
reports a nonempty Rust binary selection. Include package and whole-workspace selections, cache hits, cold
runs, busy or other fallbacks, and overlaps. A batch push is one landing. A memo or retry pointing to an
already counted successful invocation supplies no second time. Retain failed attempts separately. Account for
every plan-only, no-Rust, pre-activation and untimed push, with its reason. A missing or ambiguous verification
of a potential Rust landing is a gap to resolve from the retained evidence. Later runs cannot fill that slot.

Use the orchestrate ledger's elapsed time for the whole configured command, including launcher, admission,
in-command waits and cleanup. Report external queue time separately. For each row give push, subject, module(s),
selection, cache mode, step times, test build, first pass and retries, and measured load or overlap. Give the
GATE-TIME and whole-workspace counts and explain each run over 600 s from its own logs. Keep the number still
needed visible while ordinary builders work. Replays and manufactured landings are qualification only.
At 20, average the two middle wall times and count times strictly above 300 s. Judge that window once. If it
misses, preserve it as a miss and return the dominant remaining cost and a measured candidate remedy to planning.
Only a subsequent shipped change can warrant another acceptance window.

Two rules follow from the goal, and [the test tiers](../../../ORCHESTRATE.md#test-tiers) state both:

- **A test in the merge tier is fast: it takes about ten seconds or less**, run alone on this Mac in the build the
  check uses. A test that takes longer is made fast where the time comes from how it was written or built, and
  otherwise is a long test, which runs on main after merges with the fault it leaves unguarded written beside it.
  The owner accepted ten seconds on 21 November.
- **No number here is a budget for the engine.** The goal is about how long the check takes, and its proof is a
  record of real merges. From WP17 a timed-out test gets one serial retry. Its limit is ten seconds on a
  quiet Mac and up to thirty during [overlapping test runs](#merge-timeouts-under-load). The five-minute goal
  is measured across landings.

## Purpose and who it is for

`./dev check` is the test command, so every merge of every builder waits for it. This module's users are the
builders and the lead: a shorter check means more merges an hour, a shorter wait behind the merge ahead, and
fewer runs lost to a time limit. Nothing a player sees changes.

## Where a merge's check spends its time

Measured on 20 November at main `9b3a90ddb`, after WP1, from the script's saved output of each merge's check
(`.git/orchestrate/checks`), the merge lock's records and the planner's own runs.
[The record](../../../.orchestrate/evidence/GATE-TIME/planning/merge-check-breakdown.md) has every figure, the
scripts and the logs. `./dev check` prints no step times, so the split was rebuilt from what cargo and libtest
print. WP8 makes the check print it.

The ten holds of the merge lock after WP1 ran 21 to 27 minutes, median 23.

| Part of one merge's check | Time |
|---|---|
| Test binaries, 346 of them, run one after another | 19.4 to 21.7 minutes, median 20.2 |
| Building the tests, compile and link | 36 s at the median of 102 checks; 50 to 96 s when every crate is rebuilt |
| Lints, five Clippy runs | 21 s at the median; 60 to 185 s when every crate is rebuilt |
| Script suites, repository guards, profile guards, format check, doc tests | about 65 s, of which the 18 script suites are 46 |
| Rebase, push and records | about a minute |

- **Tests are 20 of the 23 minutes, and the time is in a few of them.** Four binaries take over a minute and are
  7.5 minutes together: the foam scene's 240 s, which waits for WP3, and the game's lent-product, cooked-asset and
  cooked-row binaries at 65 to 75 s each. 24 binaries take over 10 s and are 79% of the run. 257 take a second
  or less, 31 s in all.
- **Building and linting are not the problem.** They take under a minute and a half together on a typical
  landing. The five minutes of lints an earlier revision assumed was wrong.
- **Run twice.** The 14 cooked-asset tests run in the workspace pass and again whole in the draw-probe pass, 70 s
  each time. The cloud crate's four GPU binaries, 105 s, make two distinct runs between them. A merge that fails
  is checked a second time without its branch.
- **Waits.** The check takes no GPU lock. A merge waits for the merge ahead of it: three of the seven merges
  after WP1 took 37 to 43 minutes, because each waited 13 to 20 behind another's check. Inside five test files a
  device mutex makes the tests take turns: the 14 cooked-asset tests take 73 s one at a time, and the longest of
  them alone takes about 22.
- **One test, many cases.** The slowest tests of the lent products (63 and 76 s) and the cooked rows (up to 92 s)
  each loop over 8 to 12 cases inside one test, cooking a store and building a host for each.
- **An unoptimised build.** Workspace crates and every dependency are built at `opt-level` 0 for tests, the
  texture encoders' C and C++ among them. Four model crates already carry an override because their tests were
  too slow without one.

The planner then ran the whole workspace's tests, less the foam's moored run, two other ways, once each, with the
load average at 30 to 40:

| Arrangement | Result |
|---|---|
| Side by side through cargo-nextest 0.9.150, each test in a process of its own, the build as it is | All 1,308 tests pass. The test run takes 3.7 minutes, where one binary after another takes about 16 |
| The same, with dependencies built at `opt-level` 3 and workspace crates at 1 | All pass, in 2.2 minutes. Building everything from nothing takes 141 s against 41, and a rebuild after `thrum-render` changes 63 s against 24 |

So running tests side by side is most of the answer, and no test needed a change to pass that way. The optimised
build takes the cloud crate's 47 s tests to 9 s, `match-proof`'s 45 s test to 5 s and the lent products' to about
20 s. It does not help the wake scene's three tests, the shore basin, three of the sea's or the cooked rows'
slowest, which [the table below](#every-test-over-about-ten-seconds) takes one by one. One run each shows what a
mechanism can do; WP8 times them properly before it switches either on.

Not measured: how often the script's run before Ready for Review finds another merge has landed and so runs the
whole workspace again, and whether the side-by-side run passes every time. WP8 runs it five times.

The first measurement, before WP1, is in [the log](LOG.md): tests alone took 42 to 56 minutes, 31 of them in the
six long tests. [A replay](../../../.orchestrate/evidence/GATE-TIME/planning/selection-replay.md) of the selection
of mechanism 4 over the 177 landings since 13 November put the tests a landing selects at a little over half of
the whole on average: a quarter of landings select no Rust test, half select some packages, and a quarter fall
back to the whole workspace. It is the planner's estimate, and WP7 measures the selection as built before turning
it on.

<a id="measured-again-on-21-november"></a>

**Measured again on 21 November**, after WP8 and WP7. The lead's figures come from the last 24 hours of
`.git/orchestrate/locks.jsonl` and WP8's merge-check records. The planner's come from one saved whole-workspace
check (`.git/orchestrate/checks/c6c57db52a584b5183371f69-97fbad59fed9d769.stderr`, 329.6 s of wall time),
`cargo metadata` and the open items of every module, at main `6cd8545ef`, and are in
[the planning record](../../../.orchestrate/evidence/GATE-TIME/planning/test-speed-2026-11-21.md).

- **The time is still in a few tests.** The lead: a merge check runs 1,309 tests that sum to 1,395 s; 897 take
  under 0.1 s and are 1% of it, and 64 take over 5 s and are 81%. The river model, the water scene and the game
  hold 74%. The planner's check: 1,312 tests sum to 920 s, and the 18 that ran over ten seconds are 58% of it.
  Every one of them is WP9's or WP3's.
- **GPU tests are half the time, and the slow ones are most of that.** The lead: 221 tests with a GPU in their
  name hold 53%. The planner's check: 279 tests with `gpu` or `metal` in their name sum to 549 s, the 14 over ten
  seconds hold 408 s of it, and the other 265 hold 141 s between them.
- **A binary costs time before any test in it runs.** The check ran 263 test binaries, and 106 of them hold one
  test. macOS checks each newly linked binary the first time it runs: the lead puts that at 85 to 105 s a check.
  The planner copied twelve built test binaries of 3 to 12 MB and ran each twice: the first run took 0.26 to
  0.37 s whatever the size, 3.7 s for the twelve, and the second 0.06 s for the twelve. cargo-nextest's
  [macOS notes](https://nexte.st/docs/installation/macos/) and
  [a write-up of Rust builds on the Mac](https://nnethercote.github.io/2025/09/04/faster-rust-builds-on-mac.html)
  give the cause: XProtect scans each new executable once, on one thread, so the cost follows the number of
  binaries, and Cargo makes each integration test file a binary.
- **Most test binaries are free to merge.** The workspace has 277 integration test targets in 25 packages:
  `thrum-render` 59, the game 33, the cloud model 24, the river model 19. Open items name 29 of them with
  `--test`. Open items also name 147 binaries that nobody has written yet, in 17 modules.
- **Not measured: where a builder's session goes.** Builder sessions ran 40 to 210 minutes for each cleanup
  work package, and nothing splits that between the model's own time, test runs and waits. WP10 measures it.

For the guard rules the planner read the 18 whole-workspace checks the script saved in the 30 hours to 09:45
that day, and counted at main `469a28671`, after WP2 landed.
[The second planning record](../../../.orchestrate/evidence/GATE-TIME/planning/test-guards-2026-11-21.md) has
the tables.

- **Load alone takes a short test past ten seconds.** Leaving out the exempt tests, 8 of the 18 checks ran a
  test for over ten seconds that takes under ten at its median. Six of them had one to three such tests, with
  medians of 6 to 9.7 s. The two that ran at the same time had 13 and 22, and 7 and 15 of those take under five
  seconds at their median: one of 0.1 s took 10.6 s.
- **Six tests off the exempt list are over ten seconds in every check**, at 11 to 25 s at their median: five of
  the game's and one of the water scene's. WP8 left them off because each is under ten seconds alone.
- **What the three counts stand at.** Twelve names are exempt from the limit, eight under WP9 and four under WP3.
  The main-tier list has ten entries, and five tests are marked `long:`. Of the 275 integration test targets,
  43 are named by no done-when item's check and not by the main-tier list.
- **The whole run on main takes six to eleven minutes**, of which the tests are about four.

## Every test over about a minute

Until this revision [the test tiers](../../../ORCHESTRATE.md#test-tiers) made a long test one that takes over about a
minute in `./dev check`. This is every such test on 20 November. WP1 moved all but the foam's, which is WP3's.

| Test | In the check | Finding | Where it goes | What the merge tier still runs | Risk accepted |
|---|---|---|---|---|---|
| The gale on Metal: ten minutes with the craft at rest, at 5 m/s and at 15 m/s, 59,400 frames | 13 to 21 min | L1-01 | Main tier, whole | In the same file: 80 frames of the fleet on Metal in calm and in gale, ten minutes of gale on the CPU model at the three speeds, and hulls settling to their draft | A body that loses contact, capsizes or gains energy only on the GPU's surface, and only over minutes |
| The three flythroughs of the game's dense field, culled against direct | 438 s | L1-03 | Main tier, whole. In release they run to tick 1,930, past the first cut; the debug check stopped at tick 460 | The renderer's own culled-against-direct tests | A culling fault that only the game's dense field shows |
| The moored foam scenes, ten minutes on the sea and on the lake | 183 to 254 s | L1-04 | Main tier. The wind sweep in the same test is another behaviour and takes seconds: it stays, as a test of its own | The wind sweep, and the file's trail and beach tests | A foam stock that leaves zero in calm water |
| The exit scene's stepped hour, 216,000 ticks of 10,000 entities | 117 to 213 s | L1-09 | Main tier, whole | The file's replay test | A mover off its authored loop, or a static entity that moves. Positions are a closed form of the tick, so nothing builds up and the risk is small |
| The shore blend against each component's own solve, already built optimised | 64 s | L1-10 | Main tier, whole | The shore model's other tests | A blend that drifts from its solve, which costs `WATERS` alone |

No short run of any of them stays. A 60-second gale at three speeds is 18% of the frames, so it would itself take
two to four minutes in the check, and what it would catch the main tier catches within the hour. One turn of every
authored loop would take about 20 s, by proportion, and a short moored window about as long, but each catches only
what its long test catches, which is the case the owner's rule leaves out.

Three more binaries took 66 to 74 s and stayed under that rule: the lent products, the cooked assets and the
cooked rows. Each holds 3 to 14 tests of cooked formats, leases and recovery, which is the silent and costly kind
the bar keeps before a merge. They stay in the merge tier, and [the next table](#every-test-over-about-ten-seconds)
makes them fast.

## Every test over about ten seconds

The owner's rule of 20 November is that tests are fast, and the test tiers now set a merge-tier test at about ten
seconds or less. This is every test the planner measured over that, at main `9b3a90ddb`, outside the long tests
above. "Alone" is the test's own time with its binary run by itself, in the build as it is. "Side by side" is its
time in the planner's optimised side-by-side run at a load of 40, which is the worst it was seen to do. The route
is what the planner expects from reading the test; [mechanism 9](#mechanisms) says what a builder may do where
the route turns out wrong. WP8 measures again, and its list of exempt tests is the one WP2, WP9 and WP3 work from.

| Test | Alone | Side by side | Why it is slow | Expected route | In |
|---|---|---|---|---|---|
| The game's lent products: `leased_texels_commit_edit_capture_discard_and_recovery`, `overlapping_edits_reuse_the_ready_publication` | 76 s, 63 s | 22 s, 18 s | Each runs 4 to 8 cases in turn, and cooks a 128-cubed volume several times in an unoptimised encoder | The build, then one case to a test | WP9 |
| The game's cooked rows: `visual_rebuilds_preserve_writing_ready_discarded_and_newly_committed_rows`, `edited_rows_equal_fresh_game_in_every_culling_mode`, `supersession_discarded_protected_switch_and_retired_space_reuse` | up to 92 s, 38 s, 25 s | 53 s, 23 s, 15 s | 12, 12 and several cases in turn, each with its own cooked store and host | One case to a test | WP9 |
| The game's cooked assets: `a_newer_publication_supersedes_an_upload_still_being_filled`, `a_publication_larger_than_staging_streams_through_the_bounded_ring`, `a_fetched_generation_draws_like_the_mapped_store` | 22 s, 15 s, 14 s | 4 s, under 4 s, 7 s | The unoptimised encoder; and the binary's 14 tests take turns behind one mutex, 73 s in all | The build. The turns are mechanism 8's | WP9 |
| The game's `frame_alloc`, two tests | 18 s, 21 s | 14 s | Not read. They take turns behind a mutex | The builder finds the cause | WP9 |
| The river model's `no_step_is_taken_beyond_the_budget` | 38 s | 100 s | 43 solves of `valley(0.25)` in one test, 36 of them run to within a dozen steps of convergence, to prove a rule about the step budget. The solve uses a thread pool | The smallest world: the rule holds on any grid whose solve takes more than a few steps; counted as heavy | WP9 |
| The river model's other 70 tests | 71 s for all of them, one binary at a time | about 10 s each, 474 s summed | Fourteen processes each start a thread pool | Counted as heavy, in WP8. None is slow alone | WP8 |
| The water model's `enclosed_water_has_finite_lags_turning_and_fetch_energy` (`shore_basin`), `waves_arrive_round_land_and_exposure_closes_far_downwind` (`shore_island`) | 34 s, 11 s | 51 s, 20 s | Dense f64 shore solves over millions of cells, already built at `opt-level` 2 | A smaller basin if every assertion holds on it; otherwise a long test beside the shore blend. Risk: a lag, turning or fetch error in enclosed water, which costs `WATERS` alone | WP9 |
| The sea's `forward_fields_and_full_lean_pyramids_match_the_model`, `default_webgpu_limits_and_named_profile_refusals`, `frame_script_and_continuous_wind_change`, `metal_ambient_matches_independent_model` | 22 s, 16 s, 16 s, 17 s | 14 s, 18 s, 17 s, 16 s | Not read. The optimised build helps only the first | The builder finds the cause. These hold GPU state to the CPU query a game reads, so they are the last to move | WP9 |
| The cloud crate's four GPU conformance tests | 26 s, 26 s, 26 s, 19 s | 9 s each | A CPU reference at `opt-level` 0 | The build. WP2 cuts the four to two | WP8, WP2 |
| The cloud model's `band_tracks_slant_paths_and_rejects_wrong_substitutes`, `footprint_is_the_pointwise_voxel_integral` | 21 s, 17 s | about 1 s | `opt-level` 0 | The build | WP8 |
| `match-proof`'s `sixteen_bit_controls_keep_five_worlds_equal_on_a_conditioned_link` | 29 s | 5 s | Five worlds of 2,000 bodies for 600 ticks, twice, at `opt-level` 0 | The build | WP8 |
| `thrum-render`'s atmosphere tests `analytic_fields_preserve_direction_colour_and_physical_units`, `near_ground_reads_match_their_own_column`, and two at 11 s; `scene_view_air_shaded_gpu`; `visibility_buckets`' mixed field host; the game's `parallel_movers_match_the_straight_corrected_run_after_churn_and_refusal` | 11 to 26 s | 6 s or less | `opt-level` 0 | The build | WP8 |
| The water scene's wake tests: `moored_craft_keeps_its_draft_and_refuses_reactions_by_capacity`, `moored_craft_keeps_its_draft_when_only_one_level_admits_pressure`, `float_twenty_metres_off_track_responds_to_the_public_query` | 35 s or less each: the binary takes 35 s | 38 s, 39 s, 31 s | Each steps a GPU scene for 1,200 to 1,800 ticks, 20 to 30 simulated seconds | The two moored tests are long tests, whole. Risk: a moored craft that loses its draft only after tens of seconds of wake. The float's test holds the public query to the GPU's wake, so the builder first tries a float nearer the track | WP3 |
| The water scene's foam tests `beach_births_follow_lost_power_and_the_film_leaves_ground_depth` and `craft_trail_outlives_removed_source_and_spreads` | Not known: they wait behind the moored run's mutex | 18 s each | Not read | The builder finds the cause; a run whose length is what it tests is a long test | WP3 |

If WP8's measurement leaves the build as it is, every row marked "the build" is WP9's, by the same routes.

WP8 switched the optimised build on, and its exempt list holds the tests over ten seconds alone. Six tests of the
table are under that alone and over it in every check, beside the others: the lent products' two, the cooked
rows' `edited_rows_equal_fresh_game_in_every_culling_mode` and
`supersession_discarded_protected_switch_and_retired_space_reuse`, `frame_alloc`'s
`late_surface_submit_reports_main_thread_allocation_cost`, and the foam scene's
`beach_births_follow_lost_power_and_the_film_leaves_ground_depth`. They stay WP9's and WP3's, by the routes the
table gives: WP9.1 and WP3.3 hold a test to ten seconds in the check as well as alone, because
[the stop at ten seconds](#the-stop-at-ten-seconds) would otherwise catch each of them in every check.

## Mechanisms

**1. A long test is marked, not shortened.** Each test in the table gets `#[ignore]` with a reason that starts
`long:` and names the command that runs it. Its body and assertions do not change. So `./dev check` skips it,
anyone diagnosing a fault runs it with one flag, and nobody has to show that a shorter run asserts the same thing.
The foam test is the one that is split first, because it holds two behaviours: the ten-minute moored run becomes
the long test, and the wind sweep becomes a test `./dev check` runs. The moored run starts itself again as a
child process by name, and an ignored test's child skips unless it is told to run ignored tests, so WP3 also
changes the child's arguments in the water scene's `with_cooked_island`.

**2. One command runs the main tier's tests from one list, and a main-branch check runs it.** `./dev long-tests`
runs the tests the main-tier list names and nothing else. The list is one tracked file,
`.config/long-tests.txt`. For each long test it gives the package, the test binary and the build; mechanism 3
says what it gives for the tests behind a Cargo feature. The command runs the ignored tests of each long-test
binary, so a binary on the list holds no ignored test that is not a long test: other ignored tests in the
workspace need a cooked store, or are measurements. It uses the toolchain `./dev check` uses and requires a GPU,
so a test that finds no adapter fails where it would have skipped. The list names the foam's binary from WP1: a
binary with no ignored test passes.

The build is release with overflow checks on. Debug assertions stay off, because the flythrough chooses its
length by them and would stop at tick 460. WP1 starts by running the six once in that build, because five of them
have never run in it. A test that fails there is still marked and still leaves the merge check: the list gives it
the debug build, the log gives the release failure and names the module that owns the test, and nobody changes
the test here. Without that rule one release failure would leave WP1 open, with every other landing paying the old
price behind it.

WP1 adds one line to `ORCHESTRATE.md`, in these words:

```
- **Main-branch check long-tests:** `./dev long-tests`; every 1h; lock gpu; timeout 60m  *(owner, 20 Nov 2026: long tests stay off every merge check)*
```

The builder keeps every word but the timeout, which is 60m or twice the time its own first run took, whichever
is longer; WP6 sets it again the same way when the tests behind a feature join. The script runs the check on
main's tip after merges, in its own checkout, at most once an hour. It runs a failure again once, then traces one
that holds to the first commit that fails, and that commit's module fixes it while the others keep merging, as
for [exact images](../ARCHITECTURE.md#exact-baselines). Each step of that trace is a whole run under a `gpu`
lock, so a fault a long test catches is named some hours after its merge. That line and the one of mechanism 4
are the only things in `ORCHESTRATE.md` a builder of this module writes, and after each merges the lead
fast-forwards the main checkout, because the script reads the settings there.

**3. A test behind a Cargo feature is compiled by every merge and run on main.** Three features hide tests from
`cargo test --workspace`: `creation-counters` in `thrum-render` (27 files, among them twelve ray-tracing test
binaries that run zero tests in the check); `draw-probe` and `thrum-asset-gpu/fault-probe` in the game (the
ray-tracing proof, the mesh-stage tests and the cooked fault test); and `thrum-asset-gpu`'s own `draw-probe`,
which gates one test of its error inventory. Until now they ran only in the item checks that name them, so a
sweep that broke one merged green and stopped another module's builder days later.

Only two of the game's test targets say so in a manifest, with `required-features`. Every other one gates inside
the file, with `#[cfg(feature = …)]`: the binary builds without the feature and runs fewer tests, or none. So
the list and its guard work from the test files, not only from the manifests.

- *The list covers a package's feature tests whole or by binary.* An entry names a package and its features.
  With no binary named it covers every test binary of the package, and `./dev long-tests` runs them all with
  the features on, so a new gated file runs with no edit to the list. With binaries named it covers those.
  `thrum-render` is listed whole with `creation-counters`: its gated tests are spread over the library's tests
  and a set of binaries that `RAY-TRACING` adds to each week. The game is listed by binary, because its package
  is a third of the workspace's test time.
- *At every merge*, `./dev check` builds and lints the test targets of each package the list names, with the
  features the list gives it, under the lints the rest of the workspace gets. The build of an unchanged crate is
  reused, so a merge that touches none of them pays seconds.
- *On main*, `./dev long-tests` runs them with their features on and a GPU required, in the debug build, as the
  item checks that run them do. It runs the tests that are not ignored: an ignored test there is a measurement
  that a cost script runs. From WP16 it runs each in a process of its own
  ([mechanism 16](#feature-tests-in-processes-of-their-own)).
- A test that fails at the commit WP6 starts from is listed as not run, with its failure and its owning module,
  and is not changed here. The builder's handoff names each one, so the lead can give it to its owner: until
  then it runs in no tier.
- *Membership is held by a check that reads the tests.* `./dev check-docs` fails when a test target requires a
  Cargo feature, or a `cfg` in a test file names one, and the list does not cover that file's package with that
  feature: whole, or by the binary the file builds into. Where the check cannot tell which binary a file
  builds into, as with a module several binaries share, only a whole-package entry covers it. The message names
  the file, the feature and the list. So a new gated test file either runs on main through a whole-package entry
  or fails the docs check until the list names it, and no feature takes a test out of every tier unnoticed.

**4. A merge runs the tests its change can reach, and main runs them all.** `./dev check` selects test binaries
by package. `./dev check-all` runs everything, whatever changed, and a main-branch check runs it.

- *The change* is every path that differs between the checkout and its merge base with the main branch
  (`origin/main`, as the settings name it), with uncommitted and untracked paths included. The script runs
  `./dev check` with no argument in a builder's worktree, in a merge after its rebase, and on a batch of several
  branches rebased together, and this definition gives the right change in each.
- *The selection* is each workspace package that holds a changed path, and every workspace package that depends
  on one, directly or through others, as a normal, build or dev dependency. The graph is Cargo's own, read from
  `cargo metadata`. The check runs the unit and integration test binaries of the selected packages. The
  draw-probe pass of the cooked-asset tests is one of the game's, and runs when the game's package is selected.
- *A declared edge* covers what Cargo's graph cannot show: a test that reads another package's files when it
  runs. It is a path rule that names a path and the package whose tests a change under that path selects as
  well, kept and tested with the other path rules. It adds that package's own test binaries and nothing that
  depends on it, because only the reader reads the path. One is needed today: `crates/thrum-asset-gpu/src/`
  selects `thrum-render`, whose guard that every cooked pipeline is created through the scene surface scans that
  folder. `thrum-asset-gpu` depends on `thrum-render`, not the reverse, so without the edge the one change the
  guard exists to catch would merge green. The planner's search of test code for a reader outside its own
  package found no other that needs one: the rest reach a dependency of their own package (the river model
  reads the water model's manifest), `docs/evidence`, which selects everything, or scratch under `tmp/`, which
  Git does not hold. A module that adds such a reader adds its edge in the same landing.
- *What is not selected.* The build and the lints cover the whole workspace on every merge, with the compile of
  mechanism 3, the repository guards, the exact-baseline guard and the doc tests. They are what would stop
  every builder, an unchanged crate's build is reused, and the doc tests take 0.1 s in all.
- *Test data under the root `tests/fixtures/`, from WP24.* A changed path there selects the test binaries of
  the packages a declared edge names for it, and no others. With no edge it selects no Rust test, because the
  folder holds what scripts and their suites read. A Rust test that reads a file there declares its edge in the
  same landing, as for any file outside its package.
- *Script suites are selected too, from WP24.* A script suite is a `test_*` file under `scripts/` that the check
  runs. Its inputs are its own file, the files under `scripts/` it reaches, and the paths it is declared to
  read. Reaching is by name. One file under `scripts/` links to another when a Python `import` statement in it
  names the other's module, or when the other's file name appears in its source, and a suite reaches every file
  a chain of such links leads to. The selection reads names and follows no path expression, variable or call,
  so it errs toward running: a suite that spells a script's name in a comment, or writes that name into a
  scratch repository, runs when the script changes. That costs a suite run nobody needed and hides no failure.
  What a name cannot show is declared for the suite: a path outside `scripts/`, and a script reached through a
  name the source never spells, such as a glob over `scripts/`, a name built from parts or a module name passed
  as a string. A declared input may be a workspace package,
  which stands for that package's folder and those of the workspace packages it depends on. The check runs a
  suite when the change touches one of its inputs, and deleting an input touches it. A shared input runs every
  suite, and so does
  `./dev check-all`, so main runs them all each hour. A suite whose inputs are not established runs on every
  merge. `./dev selection` prints the suites it selected on a line that starts `script suites:`, by file name,
  or `all` with the reason.
- *The binaries are the whole workspace's.* The check builds the workspace's test binaries once, with the
  workspace's features, and the selection decides only which packages' tests the runner of mechanism 8 runs, by
  a filter on packages. Building a subset with `-p` is not used, because Cargo resolves features for the packages
  named, so a subset can build a different binary from the one main runs and rebuild shared dependencies.
- *A shared input selects the whole workspace*: the root `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`,
  `clippy.toml`, `.cargo/`, `dev`, `dev.ps1`, `tools/xtask`, and the test runner's own configuration
  (`.config/long-tests.txt` and `.config/nextest.toml`). The lockfile could be followed through its
  own graph, but the replay puts that at 36 s a landing, which does not pay for a reader that has to be right.
- *Paths that reach no Rust test select none*: Markdown outside a shared input, `docs/evidence` and a declared
  edge's path, `docs/` outside `docs/evidence`, the plans,
  `.agents/`, `.github/`, `scripts/`, and the data under `.config/` that only the guards read. No Rust test reads
  a script or that data: a search finds `scripts/` in test code only inside `#[ignore]` reasons and one bench. The
  guards that read them run on every merge, and the script suites that read them are selected as above.
- *Anything else selects the whole workspace*: a path with no rule above, such as `docs/evidence` or a new
  top-level folder; a checkout with no merge base, as in a shallow clone or CI; a
  checkout that does not differ from the main branch, which is what the main tier runs, and the script's run
  before Ready for Review; and a dependency graph the check cannot read. The check prints what it selected and why.
- *On main*, WP7 adds one line to `ORCHESTRATE.md`, in these words:

```
- **Main-branch check workspace-tests:** `./dev check-all`; every 1h; timeout 60m  *(owner, 20 Nov 2026: a merge runs the tests its change touches, and the full workspace runs on main)*
```

  It takes no lock, as `./dev check` never has: it is the load one merge's check puts on the GPU, once an hour.
  The lead asked on 21 November whether it should take `gpu`, since it runs the GPU tests beside builders
  unqueued, and it stays without. A settings line holds its lock for the whole command, so a slot would be kept
  through the build, the lints, the script suites and the CPU tests: six to eleven minutes of each hour, which is
  what the owner cut that day when main-branch checks held the GPU 12.7 hours a day. The lock counts the runs
  that need a slot for their whole length; it does not make the GPU quiet, because every merge's check and every
  builder's own run the same tests with no lock. What the unqueued run costs a builder is time, not a result:
  timings are tripwires taken under load, and captures compare pixels. Moving its GPU tests to the four-hourly
  `long-tests` run was the other choice, and it needs a way to tell a GPU test from a CPU test that nothing has
  but names.
  The builder keeps every word but the timeout, which is 60m or twice the time the check's first run took,
  whichever is longer, because that first run builds the workspace from nothing in a checkout of its own.
- *The risk accepted*, which [the test tiers](../../../ORCHESTRATE.md#test-tiers) state: the whole workspace is
  still built and linted at every merge, so no compile-time edge can be missed. What can be missed is a test
  whose result depends on something Cargo's graph does not show and no edge declares, such as a new test that
  reads a file another package owns at run time. From WP24 the same holds for a Rust test that reads the root
  `tests/fixtures/` with no edge, and for a script suite that reads a path its inputs leave out. Nothing finds
  such a reader when it is added: WP7's reviewer and WP24's each search once, and after that the whole run on
  main is what catches it. The missed edge reaches main and sits
  there until the next whole run, up to an hour and one run, and some hours more to trace. Until it is fixed or
  reverted the script counts main as passing, because the merge that broke it passed its own check, and two
  things fail for a fault they did not cause:
  - a later merge whose selection holds the failing test;
  - every work package's Ready for Review. After a builder merges, the script runs the test command once more on
    main's tip in its own checkout, before it sets Ready for Review. That checkout does not differ from the main
    branch, so the run is the whole workspace. A pass on the same files is reused, so the run costs nothing
    when no other merge has landed since the work package's own, and with several builders one usually has.

  So no merge waits for the whole run, but a work package's Ready for Review does run it, and a fault on main holds
  every module's work packages there, not only the module that caused it. A builder whose merge or Ready for Review
  fails in a test its change cannot reach reads `python3 "$ORCHESTRATE_SCRIPT" main-check workspace-tests`
  before it debugs. Where that shows the test failing on main, the builder leaves the test alone and ends
  `BLOCKED main_broken:` with the test's name, and the lead has the commit fixed or reverted. Selecting the
  Ready for Review run by the work package's own change is the script's to offer, because only the script knows
  that range; it is an assumption in [the plan](PLAN.md) and a change to raise with the orchestrate skill.
- *Finer than a package is not built.* Nothing says which test binary of a package a source file reaches without
  a coverage map, and a wrong map misses edges silently. The game's package is a third of what is left and
  depends on everything; it leaves the engine's check when [GAME-SPLIT](../GAME-SPLIT/DESIGN.md) moves the game.

**5. A slow test cannot enter the merge tier unnoticed.** The gale reached 13 to 21 minutes in the check with
nothing objecting. Four things now notice, and [the guard rules](#the-guard-rules) hold what they rest on:

- The runner of mechanism 8 reports each test that runs for over ten seconds, and stops and fails one that runs
  for over sixty. The failure names the test and says what to do: make it fast, or mark it
  `#[ignore = "long: …"]` and list it. Ten seconds is the test tiers' bound for a merge-tier test. Sixty is six
  times it, because the check runs beside builders: in the planner's side-by-side runs at a load of 30 to 40 a
  test took up to twice its time alone, and a test that starts a thread pool far more, which mechanism 8 answers
  by counting it as heavy. A test that fails the limit from load alone is counted as heavy; the limit is not
  raised for it. The owner accepted the hard stop on 21 November, and ten seconds for it:
  [mechanism 13](#the-stop-at-ten-seconds) lowers it.
- A test is exempt from the sixty seconds only by name, in a list kept with the runner's configuration. WP8 writes
  the list from its own measurement: every test that takes over ten seconds alone at its starting commit, each
  with the work package that removes it, which is WP2 for a test WP2 deletes, WP3 for a test of the water scene and WP9
  for any other. So the list is also the work those work packages have left. It is empty when WP3 is Done, apart
  from a test that mechanism 9 leaves to its own module's planner, and no work package of any module adds a name to
  it: a module with a slow test makes it fast or makes it a long test.
- `./dev check-docs` fails when a test marked `long:` sits in a binary the main-tier list does not name, so a
  test cannot be marked and then run in no tier.
- The feature check of mechanism 3.

**6. A run that proves what another run already proves is deleted, never both kept.** Five pairs:

- `thrum-water`'s swash test is its own test binary and is also compiled into `query_gpu` by a module
  declaration, so it runs twice (E1-07). It stays in one binary.
- `thrum-clouds` has four GPU test binaries that make two distinct conformance runs: two make the same call, and
  a third is the first part of that run (E2-01). Two tests stay, with the names they have:
  `coarse_sun_paths_match_the_cpu_reference` on the native device and
  `weather_and_sun_path_work_with_default_limits` on WebGPU's default limits, with every assertion the four made.
- The game's frustum-only flythrough of the mixed-mesh field repeats a subset of the occlusion flythrough, which
  already builds the direct and frustum hosts and makes the frustum assertions (L1-03). It goes, and the two
  flythroughs left, both long tests, share one binary.
- `clouds_display_time_gpu.rs` is an older copy of the display-phase test, which `CLOUDS` WP2.11 replaced it with
  (G2-02). It goes whole: its one differing assertion encodes the formula WP2.11 rejected.
- `./dev check` runs the 14 cooked-asset tests in the workspace pass and again in its draw-probe pass, where four
  of them assert on the probe (L1-06). The probe pass runs only the tests that read the probe. The workspace pass
  still runs all 14, because it is the only run against the production build. WP8 builds this, in the check's
  test step.

Deleting a duplicate removes no assertion. Each case is shown by naming, for every assertion of the deleted
run, the run that still makes it.

**7. A reference the 17 November bar made a diagnostic leaves the check.** The owner's rule: "A physical or f64
reference is a diagnostic", and no item holds a GPU product to one within a bound. Four tests still do, and each
is the owner's call, carried as an assumption in [the plan](PLAN.md):

| Test | Finding | What goes | What stays or replaces it |
|---|---|---|---|
| The atmosphere's Monte Carlo reference | R4-02 | The f64 path tracer, quadrature and random walks, their 198-case run and the 571 lines that test the reference itself: about 2,200 lines | The night checks and the twilight guard, which [ATMOSPHERE](../ATMOSPHERE/DESIGN.md)'s design names as guards P3, P4 and P11. The twilight guard keeps the three expected values written in it, its 2.5% bound on each channel and its atlas-plane checks. Today it is called only from inside the 198-case run, so it becomes a test of its own |
| The mirror pool's rounding-allowance proof | X1-03 | The assertion that the pool composes within computed half-float bounds, and its air and panel witnesses | A test that the pool prepares and draws. The Chrome equality of a secondary view with the main view stays whole: it is output held to a simple statement of itself |
| The cooked cloud march against an f64 transport sum | A1-04 | The 431-line test that slices the production shader | A short test through the real contribution: zero density keeps the sky and density darkens it. It goes through the cloud-factor shader variant and fails if that variant's text replacement did not match, because this is the only test that reaches it |
| Scene-view shader hashes frozen at a 16 November commit | L5-06 | The test that patches later modules' shader edits back out, and its patch table | The comparison made at one commit, with default features, for each of the four air and shadow variants: the main shader composed with an empty observer equals the one composed with an observer that declares a view slot and leaves it idle, and holds no `secondary_view` text. Today that comparison is behind a feature `./dev check` does not turn on, and covers one variant |

**8. Tests run side by side, on the build a measurement picks, and the check says where its time went.** This is
what brings a merge's check from twenty minutes to a few, and WP8 builds it.

- *The runner.* `./dev check` and `./dev check-all` run tests through cargo-nextest: each test in a process of
  its own, as many at once as the machine has cores, across every test binary, from one build of the workspace's
  tests. It is what large Rust workspaces such as wgpu's and Zed's run their tests with, and Zed's CI selects the
  tests of changed packages and their dependants through its filters, as mechanism 4 does. Doc tests, which it
  does not run, go through `cargo test --doc` as before. A failed test is not run again: a retry would hide a
  test that fails one time in ten. `./dev long-tests` keeps `cargo test`, one binary at a time, for the long
  tests, because a long test is run alone on purpose. WP6 ran the tests behind a Cargo feature the same way,
  and [mechanism 16](#feature-tests-in-processes-of-their-own) moves those to this runner.
- *It is required.* The check names the oldest cargo-nextest it accepts and, where that is not installed, stops
  before any step with the command that installs it. One runner means one behaviour to trust: a fallback to
  `cargo test` would be the slow path nobody runs. The manual CI workflow installs it.
- *A test is alone in its process.* It shares no statics with another test, so a mutex in a test file no longer
  makes tests take turns. Five files hold one today: `cooked_assets_gpu.rs` and `frame_alloc.rs` in the game,
  `foam_scene_gpu.rs` in the water scene, `interaction_fixture.rs` in `thrum-water` and
  `generation_transition/metal.rs` in `thrum-render`. Where tests must still take turns, the runner's
  configuration puts them in a group that runs one at a time, beside everything else. WP8 keeps a file's tests in
  such a group unless they pass five whole runs without it and measure nothing another test could move, such as
  GPU memory in residence. The planner's two runs passed with no group at all, which shows it is possible, not
  that it is safe.
- *A test that fills the machine says so.* A test that starts a thread pool, as every river-model test does, is
  counted as several tests by the runner, so fourteen of them do not start fourteen pools. Without that the river
  model's 71 tests took 474 s summed, against 71 s for the package run alone.
- *The build.* Test builds may optimise dependencies fully and workspace crates lightly. WP8 times the whole
  workspace's tests three ways on one commit, each twice, alternating, each from the same starting state with its
  build counted: as the check ran them, side by side, and side by side on the optimised build. Side by side
  goes on if both its runs are shorter than both runs as it was. The optimised build goes on only if both its runs
  are shorter than both side-by-side runs without it. Only test builds change: what `./dev scene`, the showcase
  and the exact images build is as it was. Debug assertions and overflow checks stay on, and the four model
  crates keep their overrides, so no test's meaning changes. Every test that passed before passes after, compared
  name by name.
- *The check says where its time went.* It ends, pass or fail, with the wall time of each step and the ten
  slowest tests. The measurement above had to be rebuilt from cargo's and libtest's lines; the next one is read
  from the check's own output, and WP7 and WP5 make their records from it.
- *The draw-probe pass runs four tests.* It is a second build of one game binary with a feature on, and it ran
  all 14 cooked-asset tests again, 70 s. It runs only the tests that assert on the probe (mechanism 6).
- *A capture waits for its own readback.* Tests side by side load the machine, and the first fault the load
  found is in the engine, older than WP8. `FrameHost::capture_pixels` waited for its submission, looked once for
  its readback and failed with `capture readback incomplete` when another thread's poll of the same device had
  taken the readback's completion and not yet delivered it. The cooked loader polls that way, and
  `lent_products_gpu` failed so in one merge check. After its submission completes, `capture_pixels` keeps
  polling until its own readback arrives, whichever thread delivers it, and fails only when `GPU_WAIT` has
  passed. No pixel a capture returns changes, and nothing a frame records. WP8 builds it, with a test that fails
  on the code before it: a second thread that only polls does not, and
  [the planner's probe](../../../.orchestrate/evidence/GATE-TIME/planning/capture-race-probe.md) shows what does.
- *Steps that share nothing may run at once.* The Python guards and script suites, about a minute, read the tree
  and build nothing the Rust steps use. WP8 may run them beside the build if its timing shows a gain, with each
  step's output printed whole.

**9. A test over ten seconds is made fast, or leaves for the main tier with its risk written down.** WP2, WP9 and
WP3 empty the exempt list of mechanism 5, a test at a time, by the first of these routes that works. WP9 and WP3
take the same routes to a test that is under ten seconds alone and over it in the check, which
[the table](#every-test-over-about-ten-seconds) names:

- *The build.* If WP8 switched the optimised build on, many tests are already under ten seconds and only lose
  their exemption.
- *One case to a test.* A test that runs several cases in turn becomes one test for each case, with the names
  saying which, so the runner spreads them over the cores. No case is dropped.
- *The smallest world.* A test proves its behaviour on the smallest world that shows it: the grid, valley, cooked
  store, count of entities, ticks or frames it builds to run on. The river model's
  `no_step_is_taken_beyond_the_budget` is the example: it solves `valley(0.25)` 43 times to prove that no step is
  taken past a budget, which the smallest grid whose solve takes more than a few steps also proves. A world, a
  fixture or a run is made smaller only where every assertion still means what it meant: the log gives the old
  and new size and why. Setup that several tests repeat is built once, on disk, and read by each: every test is
  a process of its own, so a static is built again for each test. A run whose length or
  size is what it tests, such as a soak, is not shortened: it is a long test. Where full size shows a fault the
  small world cannot, the full-size run is a long test as well, and the small test stays because it proves the
  behaviour itself. That is not the shortened run mechanism 1 refuses, which proves only part of what its long
  test proves.
- *Without a device.* Logic that a CPU can decide leaves the GPU test for a test that asks for no device: a
  selection, a layout, a state machine, a record's bytes, a refusal. The GPU test that stays covers what a device
  alone can show, at the smallest target and for the fewest frames that show it. Each assertion is still made by
  one of the two, and the log says what the GPU test still shows. GPU state held to the CPU query a game reads is
  what a device alone can show, so those tests get a smaller target and keep their comparison.
- *A long test.* Otherwise the test is marked and listed as mechanisms 1 and 2 say, whole, with its body
  unchanged, and the fault that now reaches main unseen is written beside its line in the main-tier list, where
  the next reader of the list finds it. It runs in release unless it fails there.

Three limits. WP9 and WP3 rename no test binary, because open items of other modules run binaries by name;
[mechanism 10](#one-test-binary-a-package) says which binaries WP11 folds. A test is
not marked as a long test while an open item of another module depends on what it asserts: before marking one,
search the open items of every module for its binary and read each item that runs it. An item that needs only that
the binary passes, as `PUDDLES` WP5.4 does of the foam scene's, does not hold the test. Where an item does, the
test keeps its exemption and the log names it for the planner of that module. WP9.3, WP3.1 and WP3.4 are the
done-when items that ask for these long tests, so from WP12 the landing that marks one raises the version of the
rule `main-tier`, as [mechanism 12](#the-guard-rules) says. And the proofs the bar keeps before
a merge (cooked formats, leases and recovery, transport, determinism, and GPU state held to the CPU query a game
reads) are the last to move: one is marked as a long test only when the log says what was tried to make it fast.

<a id="two-rules-for-new-tests"></a>

Two of mechanism 9's routes, the smallest world and without a device, are also standing rules for every test
written or changed from 21 November 2026, in any module, and [the test tiers](../../../ORCHESTRATE.md#test-tiers)
state them. WP9 and WP3 apply them to the tests over ten
seconds that exist. No work package sweeps the tests under ten seconds: [Not built here](#not-built-here) says why.

<a id="one-test-binary-a-package"></a>

**10. A package's integration tests are one test binary.** WP11 builds it. Cargo makes every file in a package's
`tests/` folder a binary of its own, each linked against the package's whole dependency graph and each checked by
macOS on its first run. So each test file becomes a module of one test target in its package, named `it` in every
package, and a file's tests run as `cargo test -p <package> --test it <file>::`. Cargo's own repository and
rust-analyzer keep their integration tests this way. The files stay where they are wherever Rust's module rules
allow, because a mass move would collide with every builder.

- *What stays a target of its own.* A file whose binary something names, or that has to run apart:
  - a binary an open item's check names with `--test`, in any module, until that item's work package is Done;
  - a binary the main-tier list names, and any file that holds a long test or a test behind a Cargo feature.
    When WP11 was built, `./dev long-tests` ran all of those through `cargo test`, where the tests of one
    binary share a process, and folding them would have made tests share statics, creation counters and
    device mutexes they never shared. It still runs the long tests so. These files stay targets of their own
    after WP16 too, which folds nothing;
  - a target with `required-features` or `harness = false`, and one built for another target, such as the wasm
    tests of `thrum-asset`;
  - a binary a script or a tool runs by name.
- *What the count becomes.* By the planner's count, about 110 test binaries where a whole run has 263: 248 of the
  277 integration test targets are named by no open item, and about 20 of those hold a long test or a test behind
  a feature. WP11's record gives the real figure, and what a freshly linked set costs to link and to run for the
  first time, before and after. If the later timings are not shorter, the builder ends `BLOCKED` with the record.
- *No test is lost.* A file that no target declares is compiled by nothing, and Rust does not say so. So the
  repository guards fail a Rust file under a package's `tests/` folder that no test target compiles, with a
  message that says where to declare it, and WP11 compares the names of every test before and after.
- *Names that move.* A folded test's name gains its file's module, so the groups, heavy counts and exempt names
  of `.config/nextest.toml` are written again to select the same tests, and a test that starts itself again by
  name, as the water scene's cooked-island tests do, passes its new name.
- *A target with no test in it is not a test binary.* A `bin` or `example` target that holds no test sets
  `test = false`, so the runner does not build and start it.
- *From WP11 on.* A new test file is a module of its package's `it`. A planner's new item runs it as
  `cargo test -p <package> --test it <file>::`, and a planner who re-plans a module writes the checks of its
  unstarted work packages the same way. An item approved before WP11 keeps its check: its builder adds the file as a
  target of its own, and the file joins `it` in the first landing that edits it after the item's work package is
  Done. So the count goes towards one a package as the open items are built, and no item is changed for it.

**11. Where a builder's session goes is measured before any rule about it changes.** WP10 makes a record and
changes nothing else. For each builder session of track 6's work packages it splits the wall time into the model's
own time, the commands the builder ran by kind, and waits: for a lock, behind another merge, and in a command
that only sleeps or polls. The sources exist today. Each session's transcript gives the time of every tool call
and of its result (`~/.claude/projects/` for a Claude builder, `~/.codex/sessions/` for a Codex one, with the
session's id in `.git/orchestrate/usage.jsonl`), and the orchestrate script logs the jobs it starts, every lock
asked for, got and released, and each merge's check (`jobs.jsonl`, `locks.jsonl`, `checks/` and `merge-queue/`
under `.git/orchestrate`). The record ends with what it shows and proposes no rule: which rule to change, if
any, is the owner's to decide from it. It is built straight after WP2 and ahead of WP9, where the lead asked for
new work to go last: it touches no tracked file but this module's records, it needs none of the later
work packages, three of which wait for other modules, and the owner asked for it before any rule changes.

WP11 is likewise built ahead of WP3 and WP4, which wait for `WATERS` WP7 and `REVIEW-RENDER` WP2. It needs neither,
the binaries their items name stay targets of their own, and every merge pays the first-run cost until it lands.
It follows WP9, whose tests the runner's exempt list still names by binary.

<a id="the-guard-rules"></a>

**12. Three counts that only fall hold the habits, in the merge check.** WP12 builds them. The owner's purpose is
that the fast-test habits hold "without anyone remembering them", and a merge's check is the one place every
builder passes, on Codex or Claude. Each is a rule in `REPO-RULES`' rule engine, as `test-readback` is: it
enters at the count of the commit it lands on, that count can only fall, and a landing that raises it fails
`./dev check` and `./dev check-docs` with a message that says what to do and links to its entry in
[the engineering patterns](../../../.agents/skills/thrum-engineering/references/patterns.md#tests), which
[TEST-SUPPORT](../TEST-SUPPORT/DESIGN.md#writing-a-test) WP6 writes. The engine itself does not change.

- *`limit-exempt`: the tests exempt from the limit.* It counts the test names in the overrides of
  `.config/nextest.toml` that change the limit on one test: twelve today. An override that changes the limit
  names its tests one by one, exactly; one that names anything wider, such as a binary or a package, fails
  outright, because it cannot be counted. So does a default limit later than the test tiers': sixty seconds,
  and ten from WP13. WP2, WP9 and WP3 lower the count as they empty the list.
- *`main-tier`: what runs only on main.* It counts the entries of `.config/long-tests.txt` and the tests marked
  `#[ignore = "long: …"]`: ten and five today. Both are counted because a new long test in a binary the list
  already names adds no line. The owner accepted that "a new long test needs a plan decision", and the rule
  engine never grants an increase over Git history, so a plan raises the count through the rule's version: the
  engine keeps a low mark for each version of a rule, and a new version starts again from the count it lands
  with. A landing may raise the version only where a done-when item asks for the main-tier test it adds, and
  says what only that test can show, as [the project settings](../../../ORCHESTRATE.md#what-is-proved-and-how-hard)
  ask of a planner. The version is one number in the rule's registration, so the raise shows in the landing's
  diff, and that item's reviewer holds it against the item. Any other landing that adds an entry or a long test
  fails, and its message says to make the test fast, and that a builder with no such item writes the proposal
  in its module's log for a planner. A wrongly added long test costs minutes of a four-hourly run and nothing
  in a merge, which is why a visible raise is enough and no check ties a line of the list to an item.
- *`test-binary`: the test binaries no plan names.* The whole number cannot be frozen: approved open items
  name 147 binaries that nobody has written yet, and each will be a new target when its work package is built. So
  the rule holds the others. A plan names an integration test target, which is a `[[test]]` entry or a file
  Cargo finds under `tests/`, when a done-when item's check runs it with `--test`, in any module, open or Done,
  or when the main-tier list names it. Open and Done items both count, as the rule `script-caller` already
  reads them, so closing a work package changes nothing. The targets no plan names are written once, by package
  and name, in a new tracked list, `.config/unplanned-test-binaries.txt`: 43 of the 275 today. Two things then
  hold. Every target is named by a plan or is on the list, so a new test file that makes a target nobody
  planned fails, with a message that says to add the test to a test file that exists. And the list only
  shrinks: the rule counts its lines, and a line whose target is gone fails until it is removed. A package's one
  test target `it`, which WP11 creates, is the test tiers' own and needs neither a name nor a line. WP11 folds
  what the list names into `it` and takes each folded target's line off: the freeze comes first and the
  consolidation second, as the owner asked. The list, and not a count of unnamed targets, is what the engine counts, because a count
  that a plan's wording can move would fail the next merge in every module whenever a planner named an old
  binary in a new item. One case is left to planners, as with `script-caller`: a re-plan that drops the last
  check naming a binary which exists leaves it unnamed, so a planner keeps that name until the file has joined
  `it`. This reading of "can only go down" is an assumption in [the plan](PLAN.md).

WP12 is built after WP10 and ahead of WP9, so that the counts are frozen before WP9 and WP11 lower them. It waits for
`TEST-SUPPORT` WP6, because each message links to an entry WP6 writes.

<a id="the-stop-at-ten-seconds"></a>

**13. A test is stopped at ten seconds, and one that load alone took there passes on a second run.** WP13 builds
it, straight after WP9: the owner accepted the ten-second limit, to drop "once GATE-TIME WP9 lands". The runner
stops a test at ten seconds where it stopped it at sixty. The test tiers define the bound for a test run alone,
and the check runs beside builders, where 8 of the last 18 whole checks took a test of under ten seconds past
it. So a test the limit stopped is run once more by the same check, alone, after the others, under the same
limit. It fails the check unless it passes within ten seconds, and the closing lines name each test run again
with its time alone. That is the limit the owner accepted, measured the way the tiers state it. A stop with no
second run would fail good work for the reason a gate on a check's total time would. It is an assumption in
[the plan](PLAN.md).

- A test that fails any other way is still not run again, so a test that fails one time in ten still fails the
  check. What the second run can hide is a test that hangs one time in ten: it is named in the closing lines of
  every check in which it was stopped, and nothing fails.
- The exempt tests, which after WP9 are the water scene's until WP3, are reported and not stopped, as before.
- Every test off the exempt list was under ten seconds alone when WP8 wrote the list, so each passes its second
  run. One that is over ten seconds in every check would be stopped and run again in every check, which is why
  WP9.1 and WP3.3 hold a test to ten seconds in the check too, and WP13.2 records three whole runs.
- The bound a test is written to is unchanged: about ten seconds or less alone, and far under it wherever the
  smallest world allows.

**14. The check reports the tests' summed time and the GPU tests' share.** WP12 adds two lines to the closing
lines of `./dev check` and `./dev check-all`: the summed time of every test the run ran, and the summed time of
its GPU tests. A GPU test here is one whose binary or name says `gpu` or `metal`, which is how the measurement
of 21 November counted 221 of them at 53% of the time; a GPU test named otherwise is not counted, and the line
says how it counts. Both are reports. Nothing fails on them, or on a step's time or the whole check's, because
a check's length follows the load it runs under: the same tests summed to 820 s and to 1,471 s in two checks
of 21 November.

<a id="workspace-reruns-under-builder-load"></a>

**15. The workspace check gives a stopped test one bounded serial rerun under builder load.** WP14 builds this
before WP5. The runner already waits for its parallel nextest invocation to exit and runs exact timeout cases
with one test thread. That releases its own test jobs. It leaves the builders, other main checks and `exact-images`
running. On 24 November, at about 40 load on 14 cores with nine builders, both attempts reached ten seconds for
different CPU and GPU cases across the three runs at 02:45:14, 03:54:31 and 04:00:03. The latter two checks even
ran the same commit. The same sea case passed its rerun in 5.5 s in the earlier check and timed out in the later
one. The rain and river CPU cases also passed in other runs.

WP14 kept the normal ten-second stop for the side-by-side pass of both commands. It allowed up to 30 seconds
for each serial rerun in `./dev check-all`, after the parallel invocation exits. Use the same test build,
features and exact test identity. Apply this to the workspace pass and the draw-probe pass. A successful
rerun requires a passing result for that exact case. Assertion failures, repeat timeouts, missing results and
runner errors still fail the check. The report gives the case, both times and the verdict, and calls out reruns
that passed above ten seconds so they remain visible for speed work. At WP14, `./dev check` still used ten
seconds for both attempts, even when its selection ran the whole workspace. WP17 allows up to thirty seconds
for a merge retry when the runner observes another run executing tests during that retry's first ten seconds.
The fast-test target, the empty exemption list and the guard counts stay as in WP12 and WP13.

Allowing more time on the workspace rerun covers both CPU scheduling and GPU contention and costs extra wall time
only for a test that already stopped. A test that now takes more than ten seconds can pass `check-all` within the
rerun cap and is reported as over the ten-second target. WP13 enforced that target on both merge attempts. Taking a
shared `gpu` slot would still allow other GPU holders to run. Taking `gpu.alone` would queue behind other work,
leave uncoordinated GPU work running and leave CPU contention in either case. Moving the serial pass to the end of
the command would release no additional nextest jobs and would leave the same external load. Keep the rerun after
its own parallel pass. The 30-second cap is provisional until the loaded proof passes.

The incident cases are `thrum-rain-model::it conformance::the_harness_passes_rain_bands_against_themselves_and_reports_ignored_exposure`,
`thrum-river-model::it chop::each_sample_of_a_river_file_carries_its_own_gains`,
`thrum-river-model::it wetting::the_hollow_and_the_terrace_rise_from_nothing_with_no_step`,
`thrum-river-model::it wetting::the_rules_the_wetting_replaces_would_fail`,
`water-scene::foam_scene_gpu craft_trail_outlives_removed_source_and_spreads` and
`thrum-sea::it portable_limits_gpu::default_webgpu_limits_match_the_model_a_day_in`.

<a id="feature-tests-in-processes-of-their-own"></a>

**16. On main, a test behind a Cargo feature runs in a process of its own.** WP16 builds this before WP5. The
main-branch check `long-tests` failed in five of its nine runs from 27 November 15:07 to 28 November 00:34,
each time in `thrum-render`'s library tests with `creation-counters`, with
`Timing(TimestampQuerySetsExhausted)` from one or two of the `runtime::tests::device::native::provider` tests.
The same commit failed one run and passed the next, so the trace could name no commit.

What the planner measured on 28 November
([record](../../../.orchestrate/evidence/GATE-TIME/WP16-plan/README.md)):

- Nothing leaks. Run one test at a time, every test's first request for a timestamp query set finds none live
  in the process, and the binary passes. The engine's own holdings are small: a frame host holds two, and five
  with a submitted capture on.
- The fault is what shares the process. Metal gives one process 32 live timestamp query sets
  ([`APPLE-PRESENTATION`'s design](../APPLE-PRESENTATION/DESIGN.md#timestamp-query-sets-and-metals-limit-wp16)).
  Two of the provider tests hold 17 each at their peak, with three capture hosts alive at once, and a third
  holds 12. The library's tests have a cap of their own from 8 November, `timestamp_permit.rs`: three such
  tests at once, on the assumption that the heaviest holds 8. Three can now hold 46, and 11 tests that hold 4
  to 7 take no permit at all. The three provider tests alone in one process failed 20 runs of 20, and the
  whole binary 7 of 20.
- No other tier can see it. `./dev check` runs each test in a process of its own, where it has all 32, and an
  item check runs the one test or the few it names. `./dev long-tests` is the only tier that runs a whole
  binary's tests in one process, and it is the third time in a week that this alone failed it: `APPLE-PRESENTATION` WP16 and WP19 were the first two.
  `MESH-SHADING`'s `mesh_stage_gpu` is listed as not run because it fails run whole and passes one test at a
  time.

So the cause is in this module's runner, and a larger or better-kept cap in one crate would leave the next
process-wide limit to fail the same way. [The test tiers](../../../ORCHESTRATE.md#test-tiers) already say that a
test runs in a process of its own and relies on no static it shares with another. WP6 made the main tier the
one place where that is untrue.

- *The runner.* `./dev long-tests` runs each feature line of the main-tier list through cargo-nextest, as
  mechanism 8 runs a merge's tests: every test in a process of its own, side by side across the line's
  binaries. A line still means what mechanism 3 says: its package, its features, every test binary or the ones
  it names, the tests that are not ignored, the debug build, a GPU required. One line is one run, because
  features differ between lines, and a line that fails does not stop the lines after it. The long tests do
  not change: `cargo test`, one binary at a time, in the build the list gives.
- *The limit is a hang guard.* These runs use a profile of their own in `.config/nextest.toml`, `main-tier`.
  It stops a test at 120 seconds, runs no test again and reports every failure of a line. The ten-second rule
  is the merge tier's and does not move here: these tests run in no merge's check, one of them takes 24 s
  alone, and a wrongly stopped test costs a trace of whole runs over some hours. In the planner's trial the
  ten-second limit stopped 1 to 4 of `thrum-render`'s 601 tests in each run under builder load, and a
  30-second one stopped a game test once, on the first run after its build, that takes 1.9 s alone. The
  script already runs a failed check once more whole, so the profile retries nothing. The groups and heavy
  counts of the default profile apply to these runs as they do to a merge's.
- *It needs the runner installed.* `./dev long-tests` stops before any step when cargo-nextest is missing or
  older than `./dev check` accepts, with the same message.
- *Qualifying the selection.* At the revision under test, list the non-ignored cases for each feature line
  using its package, features and targets with `cargo nextest list --ignore-default-filter`. For each
  qualification run, the set of (binary, full test name) pairs reported as passing must equal that inventory.
  In each of the five renderer runs the library must report PASS for these cases in
  `runtime::tests::device::native::provider`:
  - `native_provider_crop_changes_inside_one_generation_and_owns_timing`
  - `native_provider_native_discard_and_rejection_reset_private_history`
  - `native_provider_twin_history_only_advances_on_submission`
- *No test file changes.* A test that fails only because tests of its binary now run at once in separate
  processes joins a group in `.config/nextest.toml`, by WP8's rule. The planner's trial needed none: with a
  30-second limit all 601 tests of `thrum-render`'s line passed in both of two runs, both lines of
  `thrum-asset-gpu` and `thrum-clouds`' one passed, and the game's 96 passed in two runs of three, the first
  losing the one test to the limit as above. A mutex a test file keeps for `cargo test` stays and is never
  contended.
- *What it leaves alone.* The main-tier list and its format, the `not-run` lines, the settings line of the
  check, and every test file. The owner of a `not-run` binary may find that it passes now, and moving it to a
  feature line is that owner's landing.

The trial also timed the runs: `thrum-render`'s line took 34 to 47 s through cargo-nextest against 91 s one
binary at a time, and the game's 20 to 38 s against 48 s, so the check holds its `gpu` slot for less.

<a id="merge-timeouts-under-load"></a>

**17. A merge gets one bounded serial retry for a timed-out test.** In the 28 November merge logs, the first
run stopped 63 cases and the other stopped 68. On the serial pass, 59 and 64 passed respectively. Each of the
eight remaining results was another ten-second timeout. The two runs overlapped, with about ten builders active
and reported load around 15–70. The serial retry starts after that check's parallel test processes have exited.
The Mac still schedules other checks and builders on the same CPU and Metal device. WP13 introduced the second ten-second
cutoff in `ad044caea`. WP14 (`9385c8558`) changed it for `check-all` only. Its loaded workspace qualification
recorded 15 successful serial retries above ten seconds.

Keep the parallel selection, groups and ten-second first attempt for package, whole-workspace and draw-probe
merge passes, including the configured launcher and its fallback. After the parallel invocation exits, retry
only its timed-out binary/test pairs, once, on one test thread with the same build, features and GPU requirement.

Drain the queue one exact case at a time. Measure the retry from the start of test execution. Stop a case
still running at ten seconds unless the runner has observed a worker from another run executing a test on
this Mac during those first ten seconds. Record the worker's run identity and observation time. That
observation allows the same attempt to continue up to thirty seconds total, even if the worker started
after dispatch or has since finished. Each retry begins with a fresh observation window. The gate's own
workers, an idle launcher, a compiler and observations from earlier cases do not qualify. A clean first
pass finishes without querying other processes, taking a lock or starting another run.
From WP35 a second observation qualifies as well, more runnable work than the Mac has processors, whoever runs
it: [the rule](#thread-pools-and-retries-when-the-mac-has-more-work-than-processors).

The dispatched command must allow the live deadline to take effect. For example, the runner can launch the
exact case with WP14's thirty-second profile and stop the running test at ten seconds if it has observed
no overlap. A pass at the applicable deadline counts. The builder chooses how to enforce the stop.

The fast fixture supplies two first-attempt timeouts, A then B. At the execution boundary it supplies a
clock, the other worker's activity and a script for each test. A passes at two seconds. B would finish at
fifteen in every row. Advance each dispatched command until its scripted result, its actual profile cutoff
or the production runner's stop takes effect. Send that result through the production merge verdict. Each
row dispatches A and B once each.

| Other worker's activity | A's retry | B's retry | Merge verdict |
|---|---|---|---|
| Compiles until one second into A, then runs tests throughout B | Pass at two | Pass at fifteen | Pass |
| Runs tests when the queue forms, finishes one just before B is dispatched, resumes one second into B's execution | Pass at two | Pass at fifteen | Pass |
| As above, with B scripted to fail an assertion at fifteen | Pass at two | Assertion at fifteen | Fail |
| No other run executes tests | Pass at two | Stop at ten | Fail |

Report both attempt durations, the applicable limit and the verdict for each case. An assertion on either
attempt (including one beside a recovered timeout),
a repeated timeout, an over-limit or missing result, or a runner error fails the check. WP5 still measures
whole-check cost on ordinary landings.

The one-time Mac Metal qualification covers the five distinct cases that timed out twice.

| Binary | Full test name |
|---|---|
| `v1-game::cooked_assets_gpu` | `a_fetched_generation_draws_like_the_mapped_store` |
| `v1-game::it` | `cooked_rows_gpu::edited_rows_equal_fresh_game_direct_with_placement` |
| `v1-game::it` | `cooked_rows_gpu::edited_rows_equal_fresh_game_direct_without_placement` |
| `v1-game::it` | `cooked_rows_gpu::visual_rebuild_direct_candidate_prepared_before_the_commit` |
| `thrum-render::visibility_buckets` | `mixed_field_host::mixed_field_host_surface_resize_and_device_publication_keep_occlusion_hidden` |

Time the configured command, `THRUM_MERGE_VERIFY=1 ./dev check`, from launcher entry to exit on WP17's
candidate against its merge base. Its xtask change selects the whole workspace. Run it while another test run
uses Metal and builders or equivalent work load the CPU. The same invocation must exit zero within 1,800 seconds
and drain its own serial retry queue under that load. The two incident queues of 63 and 68 cases spent 227.671
and 280.525 seconds respectively in serial tests (sum of the reported times alone). Use 227 seconds of actual
serial test time as the lower bound for this one qualification. This measures the deadline cost while allowing
the retry count to vary. Save the selection reason, case count, retry count and durations, concurrent jobs and
load through the queue, total wall time and exit status.

Account for all five cases by binary and full name and show at least one real ten-second stop recovered above
ten and within thirty seconds. Identify the other worker observed during that retry's first ten seconds. A
focused replay on the same candidate under comparable contention may supply an individual case or that recovery. Both attempts and the verdict
must come from one invocation of the production merge runner. Only the timed whole-workspace invocation counts
toward the queue and deadline. If it exhausts the deadline or the cap still loses a case, record the timings
and contention for replanning.

For the quiet comparison use a matching Rust selection and warm builds before and after. Record load, coverage,
nextest invocations, concurrency and test-step wall times. Verify each selected build finishes on its first
pass at the same parallelism, with no new wait. Keep both trials in WP17 evidence. The recurring guard exercises the runner's
dispatch, deadline enforcement and verdict with the simulated clock and needs neither a GPU nor a real-time delay.

## Broad verification admission and early guards

The exact-baseline reference guard and repository guards finish before the expensive check lanes start.
Their failure rejects the candidate without compiling or running tests that cannot change that verdict.
Successful checks still run every selected guard, lint, feature build and test with the existing limits.

WP27 admits Mac `./dev check` and `./dev check-all` commands per caller worktree before Cargo bootstrap.
Two such commands on the same worktree queue in arrival order. The hourly `./dev check-all` owns its
main-check worktree, so a merge in another worktree can run its guards and selected tests during that run.
The detached Cargo cache keeps its own exclusive lease. A second eligible merge that finds it busy
runs in its own worktree. Both merge checks draw test capacity from the same
[WP21 scheduler](#wp21-share-test-capacity-between-overlapping-merge-checks).
The launcher, cache wrapper and delegated workers retain the leases for the checkouts they use.
After loss of the driver, reuse or reset waits for the last worker using that checkout to exit.

At request time, bind the queued command to its caller, candidate revision, merge base, selection inputs
and effective check inputs. Use WP15's caller-equivalence rules to identify local inputs on the fallback
route. Fingerprint local input paths and their effective contents, including staged, unstaged and
untracked inputs and ignored caller configuration. Build products excluded by those rules need no content scan.
Revalidate that identity under the worktree lease before starting the check or choosing the cache route.
If the inputs changed, either identity cannot be established, or admission times out, return 75
(unjudged) before starting the check. Matching local inputs take the ordinary caller route when the
detached checkout cannot represent them. Record waiting separately and include it in the configured
command's dispatch-to-exit wall time. Each test's execution allowance starts when it runs.

## Cargo cache for merge verification

The pre-rollout WP5 record found 404.6 seconds median across 45 Rust landings, with 37 over five minutes. In the
slow group the median test build was 142.0 seconds, compared with 12.7 seconds in the group at or under five
minutes. The Nextest run median across all 45 was 59.3 seconds. Package-selected and whole-workspace checks both
missed the wall-time target. The production runner uses a workspace build and filters which of its binaries run.
The lead also removes idle `.git/orchestrate/verify/*/target` directories to protect free disk on the 14-core Mac
shared by ten builders. The timings mix load, changes and cache states, so WP15 measures reuse directly before
switching on the new route. [Baseline](../../../.orchestrate/evidence/GATE-TIME/WP5/record.md).

WP15 configures `THRUM_MERGE_VERIFY=1 ./dev check`. The environment variable opts into the cache on WP15-capable
checkouts. Earlier launchers receive the existing argument list and run their ordinary check. Orchestrate's
broken-main diagnosis uses the current command on earlier revisions, so replay the configured invocation on a
known-good revision before the WP15 launcher was introduced and verify that its ordinary check passes.

On this Mac the cache runs the existing `./dev check` pipeline in one stable, detached checkout and reuses a
Cargo target directory owned by that mode under the common Git directory, outside `orchestrate/verify`. The same
route serves singleton and batch candidate trees. Admit a caller only when its check inputs can be represented by
its committed revision in the shared checkout, with the caller's merge base and selection inputs preserved. Any
staged or unstaged tracked change or non-ignored untracked path takes the ordinary check path in the caller's
worktree. Use that path also when a checkout-local input differs or equivalence cannot be established. A commit
ID alone cannot represent the local changes included by [mechanism 4](#mechanisms).

Cargo owns freshness and invalidation. Keep rustc incremental compilation disabled. Keep the existing test
selection, workspace features, lints, doc tests, draw-probe, GPU requirement and failure handling. Run guards
and selected tests for the candidate normally. The persistent files are build artifacts, and orchestrate still
owns reuse of successful check results. [Cargo build cache](https://doc.rust-lang.org/cargo/reference/build-cache.html).

One process exclusively owns the checkout and target through the full check, including test execution and
maintenance. Ordinary developer commands and the scheduled main-branch checks use their existing directories.
If the cache is disabled, unavailable or busy, or admission declines the shared checkout, the configured
command reports the reason and runs the ordinary check in the caller's worktree with its original inputs.
Only cache setup or admission can choose the fallback. A failure once the check starts returns its verdict.
The shared checkout tracks one candidate at a time. Keep generated per-run state isolated, and check that
changes to source, features, profile and toolchain rebuild what they affect. Recovery after interruption starts
from the next candidate's clean inputs.

Start with an 8 GiB retained build-cache cap and the lead's 30 GB free-space floor. Define a measured headroom
allowance for transient build growth. Before a run that cannot fit, and after an oversized run, reclaim only
this mode's idle or obsolete artifacts under its lock. In low space, release this mode's retained data as needed
and use the ordinary check path if the shared cache cannot be admitted. The floor controls this cache's retention
and admission on a shared volume. Report retained bytes, available space, and cache use, resets and fallbacks.
The contributor guide tells the lead where the cache lives, how disk pressure is handled and how to disable it.

Use three distinct representative candidate transitions on the Mac under ordinary builder contention. Include a
package-selected and a whole-workspace check, and exercise the configured command on singleton and batch inputs.
Compare cold ordinary checks with the warmed route on the same candidate/base pairs, preserving the production
selection and check steps. Use a preceding checkout to warm the cache for each candidate. An unchanged-tree
repeat is a useful diagnostic. For promotion, the three candidate-route checks have a median of at most 300 seconds
end to end and a lower median test build time than the matched cold checks. Record load, disk use, Cargo rebuilds,
test build and run times, verdicts and executed coverage. If reuse falls short, WP15 may also tune the test profile's
debug-info generation, preserving test assertions and diagnostics and repeating the paired proof. Switch the project
test command only after it passes this proof. The real WP15 rollout is recorded in [the historical audit](../../../.orchestrate/evidence/GATE-TIME/WP5/post-rollout-2026-11-28.md).

## Bringing a loaded landing toward five minutes

The 25 November audit's three documented fallbacks spent 127, 136 and 250 s building tests, then 25, 53 and
54 s in their first Nextest passes. One caller had ignored checkout-local evidence and two had Git or Cargo
output overrides. The earlier 45-run sample also spent a median 61.5 s in script suites. The 17 missing logs
cannot establish how often each cost occurred. [Rollout audit](../../../.orchestrate/evidence/GATE-TIME/WP5/post-rollout-2026-11-28.md) · [Earlier timings](../../../.orchestrate/evidence/GATE-TIME/WP5/record.md)

The configured-command logs on 28 November show different costs even on the same Mac. Keys below identify
the check-run ledger entries together with candidate, duration and date. These diagnostic invocations include
failures and supply no WP5 observations.

| Candidate and check key | Wall | What the saved stdout and stderr show |
|---|---:|---|
| SIM-3D `d7dc60288`, `786e9c9f6eb4` | 1,395.1 s, pass | Two packages selected. Cargo built the workspace test artifacts in 1,036 s. Four binaries ran 14 cases in 0.271 s. The nominally warm cache started with 0.74 GB and discarded 11.64 GB at retention. Script suites took 123 s. |
| GAME-SDK `8d5c07c88`, `d55debc15130` | 2,254.8 s, pass | An unclassified fixture path selected the whole workspace. The cold test build took 766 s, the first pass 538.8 s and seven serial retries 15.7 s. The 2D profile guard took 240.8 s, script suites 82.0 s, three Clippy steps 158.1 s and draw-probe 218.0 s, including its build. The cache discarded 12.53 GB with 58.34 GB free. |
| CLOUDS `3504deee2`, `e234063d3ad2` | 2,772.8 s, fail | Cold test build 1,330 s, first pass 308.6 s and serial pass 51.5 s. The three lint steps alone took 494.6 s. |
| WP17 qualification, loaded warm run | 1,626.6 s, pass | 124 first-attempt timeouts. The serial pass took 977.4 s. Both attempts and their verdicts are retained in the [qualification record](../../../.orchestrate/evidence/GATE-TIME/WP17/record.md). |

A faster test body saves little on the SIM-3D check. More compiler workers do little for 124 serial retries.
The following work packages address the build, the recurring cost before tests start, and competition for
CPU and Metal. Run the comparisons on this Mac through the configured command with builders still working.
For each pair keep the same candidate/base, selection, toolchain and starting artifact state in both arms,
apart from the change being tested. Record actual concurrent builders and checks, load samples, command wall
including waits, and the phase breakdown. Alternate the arm order across pairs or use WP21's load comparison
below. Keep failures and interrupted trials with their reasons. A report of phase times alone cannot promote a change.

### WP18 Retain the output at verification time

At the entry to the configured Mac check, give the invocation a unique identity and stream its stdout and
stderr both to orchestrate and into the common working evidence folder, outside disposable worktrees,
Cargo cache resets and the check-log sweep. Cover admission, fallback, the ordinary runner and its closing
lines. Retain the candidate and base, checkout key, configured command, start/end, exit, cache decisions,
selection, full step and Nextest output, timeout verdicts and samples of host load. Mark interrupted records
incomplete. Publish completed records atomically, independently for simultaneous attempts on the same tree.
Orchestrate writes a timed row with invocation-specific log paths after the command exits. While the logs
exist, bind their emitted identity to those paths and the row. Retain the ordered push and merge records and
the success memo's log paths with the time they applied. For example, one recorded memo version spanning
the merge's verification interval identifies the invocation used on a hit. A memo hit creates no timed row.
Trace the push to the original row using the memo in force for that verification, or the sole matching
pass that could have verified the push. A memo sampled after another pass replaced it cannot establish what the merge used.
If two passes qualify and the retained evidence cannot distinguish them, report the push as an unresolved
slot and leave its duration empty. Evidence collection preserves the command's exit status and reports a
recording error explicitly.

Keep compressed logs in the ignored GATE-TIME evidence store. Pin the activation and all candidate records
through WP5 review, including exclusions needed to establish order. Bound routine storage outside the window,
and release temporary captures after closeout under the repository storage policy. In a disposable common
directory replay the WATERS ordering with two overlapping successes on one checkout key and command. The
377.7 s pass verifies the first push. For a second push on the same key, let the 294.3 s row appear before
verification but delay its memo write until after the push. The memo in force still names the 377.7 s run.
After rotation and worktree removal the WP5 reader must attribute both uses to the 377.7 s row and count it
once. In a second replay both passes finish before verification and the evidence of which memo it used is
missing. The reader must name the unresolved push. Keep the failing fallback and interrupted capture as
separate verdict cases. The production orchestrate installation requires no edits.

### WP19 Keep build products useful across different candidates

WP15’s all-or-nothing enforcement of the 8 GiB cap now repeatedly drops the entire workspace build. Keep useful, Cargo-validated artifacts across
distinct ordinary candidate transitions. First reduce verification-only debug information to line tables where
it cuts link work and retained bytes. Preserve source locations, assertions, overflow checks, workspace features,
and incremental-off verification. Measure the working set for workspace tests, draw-probe, Clippy targets and
2D control builds. Retain reusable dependencies and common profiles preferentially when all outputs will not
fit. Start at 8 GiB. If the useful working set still exceeds that cap after reducing debug information,
compare selective eviction with a finite cap sized to the measured working set. Choose the smaller measured
setting that retains the build across candidates and respects the lead's 30 GB floor plus transient build
headroom. Reclaim only idle, cache-owned output. Check actual artifact freshness on the next candidate. A few residual bytes labelled warm prove little.

Trace a real local fallback to its exact ignored path or environment setting. For an equivalent clean
candidate, prove the ordinary and shared checks read the same inputs before admitting it. If the path or
override really affects the check, keep verification in the caller and reduce its build/link cost there.
Demonstrate one of those improvements on the recorded fallback class. Preserve differing caller configuration,
dirty inputs, selection and verdict.
Keep mechanism 4's workspace feature resolution, build and lint coverage, and macOS executable checks.
In particular, a plain Cargo package filter changes feature unification. This work needs no narrower test
contract. Time two transitions from different preceding commits, one small selection such as SIM-3D and one
whole workspace including draw-probe. Include the full-to-small transition that used to reset the cache.
Prove lower median test-build and command wall times under comparable contention and show what Cargo reused.
Retain a failing source change with a file/line diagnostic and its passing fix, plus the busy and low-space paths.

### WP20 Reduce the fixed cost of a landing

After WP19, measure the 2D profile guard, repository guards, script suites, host/Wasm/feature Clippy, doc
tests and draw-probe separately on a narrow and a broad selection. Use the 2D controls' reusable Cargo
products from WP19. Take independent guards and script suites off the serial Rust build path by running
them beside it with bounded concurrency. Establish which commands write the same scratch, build or report
directory before overlapping them. Serialize those writers. Keep one Cargo build against a target directory
at a time and isolate suite output. Use the lower end-to-end setting under contention. A suite's diagnostic
and failure must still reach the caller when another step passes. Stock coverage, including each required
2D control, feature compilation, Wasm lint and the selected draw-probe pass, runs on every applicable merge.
Prove shorter median whole-command time on matched narrow and broad selections and show the fixed-step
critical path before and after. If overlap increases contention, make the dominant repeated setup cheaper
within the same check runner and prove the same saving. Keep the owner modules' guards and assertions intact.

### WP21 Share test capacity between overlapping merge checks

Nextest schedules within one process. xtask can admit work before dispatch by dividing a selected first pass
into disjoint, finite batches and reserving host capacity before each Nextest launch. Cap the batch's thread
count at its reservation and include only cases whose full configured weight fits. When B joins a busy A,
let admitted tests finish, then serve waiting runs before A can refill the budget. Accumulate released slots
for a waiting weight-eight test even when an equal share would be seven. A builder may choose another
scheduler with the same admission point before test execution. Preserve the selected inventory, Nextest
groups and a lone run's usual parallelism. Hold capacity only for admitted first-pass work. Release
reservations on exit or interruption once the admitted workers have stopped. The rule covers package,
workspace and draw-probe first passes on cached and fallback routes. Builders' other work and scheduled
main checks continue on their usual schedule.

For the late join, start A at weight 14 with work still queued. Trace case starts and finishes for both
runs on one clock, sum their configured weights while executing, and check the peak against 14. Show cases
from both runs executing together and B's weight-eight case running before A drains its queue. Include
admission waits in configured-command wall time. Start the ten-second first-attempt limit at test execution.
WP17's exact serial retry, live 10/30-second rule and hard failure on assertions still apply.

Choose the capacity from paired overlapping checks with ordinary builders active (the incident load was
about ten builders). In each arm, overlap one broad GPU-heavy selection with one other real Rust selection.
Use equivalent inputs and warm artifacts under WP20 and WP21. Record the outside load separately for each
arm, excluding the measured checks and their workers. Compare the arms at similar load through the phases
that determine timeouts and final exit. A comparable pair suffices. Where load differs, compare repeats
in similar load bands, interleave WP20 and WP21 runs (ABAB), or use the measurements to bound how much of
the observed gain the load difference could explain.

Both checks must pass the same cases. At similar load, WP21 must shorten the interval from first dispatch
to last exit, including admission waits. If WP20 retries, require fewer first-pass timeouts and less combined
serial retry wall time. If WP20 has zero timeouts and zero retry time, WP21 must keep both at zero.
A lone warm control must keep its former concurrency and verdict. Verify recovery when a participant dies.

Qualify the WP19–WP21 runner code being merged on three predeclared transitions under representative builder
load with overlapping checks. Use two package selections of different breadth and one whole workspace.
Count ordinary cache admission and waits, including at least one cold or fallback transition. The median
of the three full command times must be at most 300 s. If the trial misses, retain the timings and address
the remaining dominant phase. Qualification can run before or after WP21 activation. The historical
post-WP21 audit counts from that original push independently of the qualification date.

### WP22 Restore merge cache reuse after water tests generate river products

All 14 checks in the frozen post-WP21 audit fell back because of `examples/water/target`. The tests step
had a 524.45 s median and test builds had a 188.5 s median. Moving the two generated products under
the workspace target restored eligibility in the admission probe. WP19 previously reduced matched test
builds from 299.50 s to 92.645 s. WP22 qualifies the build work saved by restoring eligibility.
WP5 measures elapsed time for the whole configured command on ordinary landings.
[Admission probe](../../../.orchestrate/evidence/GATE-TIME/WP5/post-WP21/river-store-admission.txt) · [WP19 comparison](../../../.orchestrate/evidence/GATE-TIME/WP19/review-fixes/wp19-2.md)

Route the water tests' default keyed river products to the checkout's workspace-owned target. Cargo can
start a test in the package directory. Preserve the explicit river-store override, the cooked-store sibling
directory, native preparation and the existing product keys. Exercise a real default test consumer from an
empty store and again warm. Check the two products and the following eligible candidate's cache admission.

At cutover, cover both ordinary callers: a singleton merge in a builder worktree and a batch merge in
`_MERGE-BATCH`. When the two legacy products under `examples/water/target` were the caller's only reason
for fallback, its next otherwise eligible configured check must run in the detached cache. Relocate verified
products before admission or switch subsequent merges on that route to a replacement checkout. For each
route, record the previous caller and its fallback reason, the checkout the ordinary route uses after
cutover, and the next configured invocation's candidate and cache mode. With an additional ignored file
under `examples/water/target`, preserve the caller's files and run its check locally with the ordinary
verdict. Keep the existing disk limits and lease.

Use the predeclared Mac sequence for both arms. Start from the matched GAME-SDK predecessor, generate
the two products through the real water test, then advance through the whole-workspace and water-package
candidates in order. Verify the matched trees, river keys and bytes, and the river-store helper in the
cutover candidate. Both transitions must show WP21's legacy-only fallback and WP22's warm detached
admission with the same required guards, workspace features, selected cases and verdict rules.

Qualify reuse by counting the work Cargo actually did. In each original command log, count distinct
package name/version pairs on Cargo's `Compiling` lines up to the start of the first Nextest run.
Count a package again if it rebuilds on the second transition. Report both rows and require a lower
sum on the corrected sequence, including any extra package rebuilds after cache trimming. Use the
archived pair that reached first dispatch in all four commands. A missing build trace can be filled
by replaying through first dispatch from its matched cache state while other builders work.
[Replay inputs](../../../.orchestrate/evidence/GATE-TIME/WP22/qualification-plan.md) · [Paired records](../../../.orchestrate/evidence/GATE-TIME/WP22/retry/qualification-report.md)

Preserve exits, assertions, skipped or unreached steps, retry queues, outside load and full command
times for both trials. A required guard that a failed check never reached remains unexecuted. Verify
the configured selection and failure policy from the runner and the original inventories. Reuse
WP22.1's passing native consumer and override proofs. A failed trial supplies build evidence only
through completed work. The candidate still needs its ordinary successful merge verification.

The running WP18 collector currently pins only `WP5/post-WP21`. Prepare retention for `WP5/post-WP22`
at cutover, including a collector already running on the Mac. Keep the old audit reproducible from its
own activation and preserve the new push history, invocation bindings and original logs through WP5 review.
Exercise both markers across routine expiry in a disposable archive. Keep routine retention bounded.
Where a fetch advances the reflog or an untimed settings push intervenes, retain its Git range and diff.
The reader may exclude a proved non-candidate (for example a status-only range with the same non-plan
tree throughout). A missing or ambiguous check for a possible Rust landing still reserves its slot.

### WP23 First-pass supervision and serial retries under sustained contention

The corrected package run recorded a passing `plunge_gpu` body, a supervisor error
(`Operation not permitted`), a Nextest `FAIL + LEAK` and a missing execution report. The log does
not identify the failing operation. Trace the supervisor through child exit, deadline handling,
cleanup and report delivery. Reproduce the failing boundary with a focused case or injected OS
error and fix it. Return the observed outcome when it can be established. If supervision genuinely
fails, report the operation, case and error and fail the command. A child's printed pass cannot
establish that it met its deadline or that its descendants stopped.

Use the saved exact-case retry queues to distinguish time waiting for resources from time executing
the test. Start with the standing-film optics case from the package run and the waterfall-sheet case
from the workspace run. Reproduce the contention in a small selection with a competing worker, then
correct the demonstrated cause of the repeat timeouts. For example, if other admitted jobs consume
the capacity a retry needs, give the queued retry its configured weight through the shared admission
queue before starting its execution clock. Include admission waits in queue-to-exit time. Preserve
WP17's single exact retry, observed-overlap rule and hard failure on an assertion or repeat timeout.
WP5 collects from WP22's enabling push throughout this work.
[Failed cases and retry costs](../../../.orchestrate/evidence/GATE-TIME/WP22/retry/qualification-report.md) · [Supervisor failure and repeat queues](../../../.orchestrate/evidence/GATE-TIME/WP22/repeat/qualification-report.md)

### WP24 Select test data and script suites by what reads them

The post-WP22 window shows two costs that the selection of [mechanism 4](#mechanisms) causes, and WP24
changes that mechanism for both. The owner's decision of 20 November covers them: a merge runs the tests
its change touches, and everything runs on main.

**Test data.** The root `tests/fixtures/` had no path rule, so a change there ran the whole workspace even
where a declared edge named its readers. Five of the 14 landings paid for it, two of them above 1,500 s.
Scripts alone read the three files concerned: `tests/fixtures/game-sdk/allocations.rs`,
`tests/fixtures/v1-frame-cost/integrated.json.gz` and `tests/fixtures/baseline-guard/quiet-motion.py`. Give the
folder the rule mechanism 4 now states. Search the Rust sources of every workspace package once for readers
of the root `tests/fixtures/`, including paths built from parts, and declare an edge for each reader that
lacks one. A path under a new top-level folder still selects the whole workspace.

**Script suites.** Mechanism 4 ran every script suite on every merge because the Python steps took about a
minute. They no longer do: the guard lane had a 282.3 s median, and two suites that test one module's
scripts held 118 to 141 s of it on landings that touched neither. Select each suite by its inputs, as
mechanism 4 now states. Derive the `scripts/` part of a suite's inputs by name, from import statements and
spelled file names, so that a new import or a new named script needs no second edit, and keep the declared
inputs with the path rules. Work
out the inputs of the six suites that held most of the two script lanes' time in the frozen logs:
`test_exact_baselines.py`, `test_game_rules.py`, `test_merge_verify.py`, `test_capture_unjudged.py`,
`test_repo_check.py` and `test_shape_rules.py`. A suite that reads the tree at large keeps running on every
merge, and the record says which files make it so. The suites belong to their modules, and WP24 edits none
of them. The external game rules suite keeps its own lane when it is selected.

**Why by name, and not by what a suite opens.** WP24 first shipped a derivation that tried to be exact. It
followed path expressions, variables, returned argument lists and imported roots to decide which scripts a
suite really opens, and left out a name it judged to be scratch. Four reviews on 2 December each changed a
suite to read a script through one more expression it could not follow, and each time the selection skipped
a failing suite without saying so: a dotted import, a command returned by a function, a root reached through
an imported module, and a sibling of an imported module's `__file__` named by a loop. No reading of Python
source finds every file a program opens, so an exact derivation has no last case, and each case it misses
hides a failure. The by-name rule replaces it. Remove the path following from the selector; do not keep it
beside the names. The dotted import names the module. The other three expressions spell the script's file name.
Those links select all four. On `4900b9808` the by-name inputs of each of the six suites hold every input the exact derivation
found and at most seven files more, and the 14 frozen landings select the same suites
([comparison](../../../.orchestrate/evidence/GATE-TIME/WP24-plan/README.md)).

Two consequences are the rule working, and a review does not fail them. A suite runs for a script whose
name it spells and never opens: `scripts/test_evidence_store.py` selects five of the six suites this way,
which review 1 counted as a fault under the exact rule. And a suite edited to reach a script by a name it
does not spell is skipped until that script is declared, which is the missed input
[the test tiers](../../../ORCHESTRATE.md#test-tiers) already accept and main's hourly run catches. The audit of
the six suites looks once for scripts reached that way in the suites as they are checked in, and declares
each. The selector's own tests hold one case for each link: a plain import, a dotted import through a
package, a `from` import, a relative import, a file name spelled in the source, and the deletion of a
reached file.

Before the change is switched on, replay the changed paths of the 14 frozen landings through the new
selection and record, for each, the old and new Rust selection and the script suites that would run. This
is the saving the owner asked to see before a selection is enabled.

**The written policy changes in the same landing.** [The test tiers](../../../ORCHESTRATE.md#test-tiers) bind
every builder, and they promise in three places that every script suite runs before a merge: the Merge row,
*The merge tier is targeted* ("the script suites run whole on every merge") and *A shared input selects
everything* ("the guards and suites that read them run on every merge"). Left standing, either sentence lets
a contributor add a suite input outside `scripts/` and declare nothing. Rewrite the Merge row, those two
bullets, *The risk the selection accepts* and the sentence that lists which work package each part binds from,
so that the section gives one rule and says three things:

- *What a merge runs.* The build, the lints, the repository guards and the exact-baseline guard, whole. The
  script suites whose inputs the change touches, every suite when a shared input changes, and on every merge a
  suite whose inputs are not established. The Rust tests of the packages the change can reach, where a file
  under the root `tests/fixtures/` selects only the tests a declared edge names for it.
- *When a contributor declares.* The landing that adds a Rust test reading another package's files or the root
  `tests/fixtures/` declares its edge. The landing that adds a script suite reading a path outside `scripts/`
  declares that input. The `scripts/` part of a suite's inputs is derived from imports and spelled file names
  and needs no declaration. A script a suite reaches any other way is declared in the landing that adds the
  reader. The bullet *The merge tier is targeted* and the guide's paragraph **How it selects** each say so in
  a sentence.
- *When main catches a missed edge.* The main-branch check `workspace-tests` runs `./dev check-all`, which runs
  every fast test and every script suite. Nothing finds a missing declaration when its reader is added, so the
  fault sits on main for up to that check's interval and one run, at the costs the bullet already lists.

Mark the suite rule as the planner's reading of the owner's decision of 20 November until the owner answers,
as [the plan](PLAN.md) lists it. The contributor guide repeats the old promise in the `./dev check` row of its
tiers table and in the paragraph **What `./dev check` runs**. Correct those two statements in the same
landing. The rest of the guide is WP5's.

### WP25 Keep the test build between checks and open the next window

**Retention.** WP19 kept the 8 GiB cap and evicted test units to meet it. One whole-workspace check builds
13.9 to 14.4 GB, so the cap evicted the test units after every check and the next one compiled them again:
30 to 44 workspace packages each time, for a 207.5 s median test build. Size the retained cache to what one
whole-workspace check builds, with room for a changed package's units to replace the old ones, and evict only
what grows beyond that. Choose the smallest size at which a following check finds fresh every test unit whose
inputs its change left alone. The 30 GB free-space floor and the build headroom stay as the disk guard, and a cache that cannot be
admitted still falls back to the caller's checkout. This replaces WP15's starting cap and WP19's eviction of
test units to meet it. Mechanism 4's workspace build and feature resolution stay.

The measure is Cargo's own work, which load does not change, on one qualification pair. Run a
whole-workspace check of one commit through the configured command, then a check of a candidate whose merge
base is that commit and whose change selects a few packages. Choose a candidate whose changed paths are a
build input of no package outside its selection: no such package's build script declares them, and none
includes them. In the second check's log, the workspace packages on Cargo's `Compiling` lines before the
first Nextest dispatch must then all be packages its selection names. Record the second check's step times
beside the frozen row it mirrors. Those times are a report, and the acceptance window judges time.

The candidate is chosen that way because the claim is about retention, and some rebuilds outside a selection
are Cargo's necessary work with every unit retained. `match-proof`'s build script hashes
`examples/crowd-2d-run/src/lib.rs` into the rule-set identity its library embeds, and a change to that file
selects only `crowd-2d-run`. `thrum-derive`'s build script copies `.config/sim2d-profile/clippy.toml`, which
selects no test. A landing that changes such a file rebuilds the reader and what depends on it. That is no
failure of the cache, WP25.1 does not judge it, and WP5's window counts the landing's whole time like any
other.

A checkout that predates WP25 carries the earlier launcher, and builders run their own checks from such
checkouts for some hours after the landing. Such a check must not evict what the corrected cache retains, for
example because the corrected cache lives where the earlier launcher does not look. Say in the handoff how
the lead reclaims whatever the earlier launcher leaves behind.

**The next window.** The collector pins a fixed list of windows. Add `WP5/post-WP25` so that it is retained
from its own activation beside the two earlier windows, each still readable from its own marker through
routine expiry. The reader also left three gaps in the post-WP22 window for pushes that changed one settings
line and ran no check, because it recognises only two planner labels. A window cannot be judged with a gap,
and the lead will push settings again. Exclude a push with no bound verification only when its Git range
changes `ORCHESTRATE.md` and no other path outside the plans folder, and leaves the configured command
unchanged. All three pushes were that, and it takes in the two planner labels. `ORCHESTRATE.md` reaches no
Rust test under mechanism 4, being Markdown under no shared input and no declared edge. Keep the range's diff
as the proof.

A file's type does not make a push administrative. `tests/fixtures/game-ui/status-wide/README.md` selects
`v1-game` through its declared edge, and `tools/xtask/README.md` selects the whole workspace as part of a
shared input, so an unbound push of either could have been a Rust landing. Every unbound push outside the
rule reserves its slot, whatever it changes, and no later landing takes its place among the 20. Read again
with that rule, the [frozen post-WP22 fixture](../../../tests/fixtures/gate-time/post-WP22/) has no
gap and keeps its 14 rows, its 578.4 s median and its 12 overruns.

### WP26 Overlap the workspace test build and test execution

WP25 retained test products, but the runner still waits for Cargo to finish the last workspace
test binary before starting the first selected test. The [post-WP25 archive](../../../tests/fixtures/gate-time/post-WP25/archive/)
shows both sides of that wait. At `c804217b5` (two packages, 452.6 s total) the test build took
219 s and the first pass took 37.3 s. At `3b83061f7` (39 packages, 912.9 s total) the 806.8 s
test step included a 298 s build, a 172.6 s first pass and 163.6 s for 41 serial retries.
The 39-package `8349d097e` took 347.6 s with an already-built inventory, including 93.9 s for
32 retries. Shortening compilation alone cannot recover that landing.

Start the workspace test build early. On the two-package rebuild, the 2D guard and Wasm lint
alone took 20.4 and 42.7 s ahead of it. Run independent controls alongside the build when their
Cargo outputs are isolated. Count retained outputs against WP25's cache cap and free-space floor.
Keep one Cargo workspace test build with its normal features and freshness checks. Feed ready selected
test binaries to Nextest in disjoint batches while the remaining targets build. A binary is ready
when Cargo has confirmed its artifact for this candidate and the executable, runtime inputs and
setup its tests need are ready. Keep a batch with unresolved prerequisites for the completed build.
Bound simultaneous compilation and execution on this Mac. Apply the existing Nextest group limits
and host admission across active batches as a whole. Use measured first-pass weights for the
contending water-scene and game GPU cases if their retries still dominate. Once Cargo has released
the target, overlap independent remaining checks with test execution where their outputs are
isolated. Count setup, discovery, queueing and cleanup inside the command. Report build, first-pass
and retry intervals on one clock so the WP18 reader can attribute overlapping phases from the raw
streams. Keep its existing interpretation for pre-WP26 logs.

Collect one candidate-wide first-pass inventory. Join the full build and the batches before
retrying the exact timed-out cases serially under WP17 and WP23. A late compile error fails the
check even if early tests passed. A first-pass assertion fails it too. Preserve the workspace
feature build, selected suites, guards, doc tests and separate draw-probe pass. The builder can
choose batch size and order from the timings without changing the selection or the main tiers.

Qualify on the Mac before enabling this route. Replay three fixed changes from the archive.
Use `c804217b5` for the two-package rebuild, `8349d097e` for warm GPU contention and `3b83061f7`
for the broad rebuild. For each arm, apply the runner to both sides of the archived candidate/base
diff so the replay selects the original packages. Start both arms with equivalent cache contents
and compare at similar outside builder load. Use the ordinary cache mode and full command in
each pair. A timeline must show a selected case starting before the last workspace test target is
ready on the broad rebuild. At review, match the selected first-pass cases and required checks
in each pair and confirm all six commands passed. Enable when the revised runner saves time over
the three complete commands in total and the broad rebuild finishes sooner than its paired control.
Use the paired logs to attribute the saving. The historical post-WP26 window records the ordinary
Rust landings after this enabling push.

Add `post-WP26` to the collector before cutover. The live collector pins the actual enabling
main push even if it is a batch. Exercise expiry with this fourth marker and verify that the
frozen post-WP25 fixture still reproduces its reserved slot. A collector-only landing can prepare
retention without starting the window.

## GPU-free merge check

The owner approved the change on 7 December 2026. Over four days the merge report attributed 352 of 580 cases
and 91–93% of summed test time to GPU tests. A check took about 15 minutes. About one in six of 391 runs failed,
almost all on GPU cases at the ten-second limit, often again in isolation. Of 176 merge requests, 54 were
rejected. Median queue wait was 37 minutes and p90 about four hours. Builder copies of the check load the same
GPU. Summed case time measures device-test exposure. Wall time from dispatch to exit measures what the builder
waits for.

A separate documentation-only planner run on 7 December passed in 957 s from dispatch in a fresh caller
checkout with zero selected Nextest cases. The 2D profile guard took 400 s and the test build/execution step
took 310 s. Keep this cold run separate from the ordinary Rust landing sample. WP32's paired runs measure
the remaining build and guard cost as well as the GPU time removed.
[Configured check record](../../../.orchestrate/evidence/GATE-TIME/merge-verification/aed08e980b2c4c9d975e343118bdd2fb/record.json)

**Order.** Dispatch WP28 next. It inventories cases and installs the count guard alongside the existing guards,
while the WP27 builder retains its admission code and items. Finish WP27 before changing the runner it
qualifies. WP29 establishes the destination and crate selection, WP30 qualifies the short check, and WP31
supplies CPU contract coverage. WP32 then switches both normal entry points together. WP33 follows up the
incidents using the same evidence rules. WP5 scores the first 20 ordinary Rust landings after the WP32
switch. The 7 December decision governs the earlier mechanisms wherever they describe running GPU work at merge.

**WP28 — classify the work once.** Inventory the workspace's actual harness cases by package, target and fully
qualified name, with the feature/build variants in which they run. Include library tests, mixed integration
targets, ignored long cases, feature-only cases, the separate game draw-probe pass and device work launched by
scripts or doc tests. Distinguish a unique GPU case for the count from the variants its proof needs. Audit
adapter/device requests reached through helpers and subprocesses. For example, `drawn_publication` submits work
despite its name, while parsing WGSL or inspecting a buffer layout is a CPU proof. Compare discovered cases with
classified cases. Reject missing, stale or ambiguous classifications before dispatch. Reuse classification for
selection, reports and a whole-workspace historical-low rule alongside `limit-exempt`, `main-tier` and
`test-binary`. The timing report's name heuristic cannot supply the baseline. A rename or move preserves the
count, a genuine CPU conversion lowers it, editing the baseline cannot restore a previous high. Record inventory
size by tier and baseline collection cost on the Mac.

**WP29 — put displaced tests on main first.** Expose one device runner through `./dev gpu-tests --workspace` for
main, `--changed` for local work, and repeatable `-p <package>` for explicit module proofs. Whole covers every
formerly merge-eligible device case in each required execution variant, including GPU scripts and the extra draw
probe. Long, feature and exact-image proofs already scheduled keep their assertions, configurations and
intervals. When a formerly merge-eligible case also runs at a different feature setting, preserve both. Local
selection takes the union of directly touched packages, including both sides of a move, with an explicit package
argument for a shared fixture or module proof. An empty touched set runs zero GPU tests. Require the device on a
GPU run and report each selected case and verdict.

In one landing, register `./dev gpu-tests --workspace` as an hourly main-branch check under the shared GPU lock
and narrow hourly `./dev check-all` to the complementary CPU selection. This splits the existing hourly work
without running each fast GPU case twice every hour. Exercise the actual check command in a candidate checkout
before activation. Keep merge GPU coverage until the real scheduler records a passing tip run under
the hourly check's registered name and exact command, on a main ancestor of the cutover. Match the
run's passing case verdicts to every displaced WP28 case and execution variant, including the draw probe.
This supplies the passing ancestor the scheduler looks up for a later bisection. With empty history,
publish the first failure, retry and route a confirmed failure with its case and logs to the owner.
Record that attribution is pending for lack of a passing ancestor. Keep the existing merge coverage
and run the hourly command again on repaired main to establish the baseline before switching.
After that pass, the lead's dispatcher confirms a failure and bisects from the last passing ancestor. Prove the transition
across the enabling revision, so a missing old command cannot be blamed on an earlier commit. The first failing
run must be visible while attribution proceeds. Record merge time, scheduled revision, admission delay, run
duration and age at detection. The budget of about two hours includes cadence, queue and execution. If a slot is
missed or no device is available, retain the last good revision, leave the run due and report the gap to the
lead. A missed window supplies no passing verdict. Release still requires every applicable tier on one revision.

**WP30 — short shared-crate check before review.** A shared render or GPU crate is an engine library
that supplies rendering, frame presentation or GPU execution to another workspace package. Use production
source and Cargo consumer edges to identify it. The current set is `thrum-render`, `thrum-asset-gpu`,
`thrum-sea`, `thrum-water`, `thrum-clouds`, `thrum-app` (frame hosts), `thrum-ui` (paint lists) and
`thrum-engine` (SDK play host in `crates/thrum`). Map changes to these crates and their shared GPU inputs,
including shader sources and the device helpers in `thrum-test-support`, to small existing device cases
that exercise the affected implementation. Keep the mapping with the workspace inventory as crates change.
For example, a change confined to `crates/thrum-sea/src/flow.wgsl` must select a case that actually runs
the sea flow pipeline and checks its result. The water scene already exercises submitted flow output in
`examples/water/tests/flow_bands_gpu.rs`. A change spanning crates selects the deduplicated union.

Qualify the combined short check on the Mac in under 60 s with artifacts built, from setup through the
last device assertion. Report build and queue time separately. Run it in the builder's worktree outside
merge admission. An empty selection or skipped case cannot qualify a matching change. At WP30 prove the
explicit `./dev gpu-tests --changed` selection and the pre-review proof for the module. Record revision,
touched crates, named cases, verdicts and required item proofs. Reuse an identical candidate proof while
its effective inputs match. The ordinary `./dev check` continues its existing coverage until WP32.

**WP31 — exercise both sides of shared contracts on CPU.** Use production data and the synthetic renderer's
device-independent paths in existing test targets. For C02/C07, drive extraction into
`SyntheticScene::apply_render_columns` with a two-slot world. Exercise adjacent ticks, retirement and a slot
reused by a new generation. Observe changed slots, current/previous transforms and inactive rows as the
consuming scene sees them. For the shared GPU record layout, compare the actual Rust packing and WGSL consumer
layout on CPU, including field offsets. Extend the existing extraction suite in `tests/extract.rs` and the
shader reflection checks in `tests/wgsl_records.rs` under `crates/thrum-render`. Reuse existing assertions where
they already cross the boundary. In `examples/v1-game/src/scene.rs`,
`published_deltas_match_full_visual_extraction_through_churn_and_skips` compares publication with full
extraction, and `physical_slot_is_used_instead_of_stable_identity_as_gpu_slot` checks retirement and reuse
in the consumed rows. Cite their existing CPU selections alongside the two-slot assertion.
Prove the selection for a change on each side and demonstrate a failing
semantic mutation for each contract. Pixels, device limits and shader execution still require the device tier.
This package changes tests and selection edges within GATE-TIME's remit and preserves the existing C4 contracts.

**WP32 — switch the merge and builder defaults.** Intersect the existing changed-package selection with the CPU
cases. Apply the same partition to whole-workspace fallback, ordinary builder `./dev check`, the configured
merge command, and its cache and overlap routes. Use the same CPU partition already qualified for hourly `./dev
check-all`. Include retries, setup scripts, doc tests, and the extra draw-probe step in the accounting. Compile
GPU targets and feature variants where already required. Run formatting, workspace/native and Wasm lint, build,
architecture and test-count ratchets, exact-baseline guard, selected CPU scripts and the docs check (including
compiled SDK guide examples). A CPU-only lane must fail visibly on attempted device acquisition, including
through helpers, rather than silently skipping the proof. Neither GPU lock acquisition nor completion of GPU
work is in the merge path. Trace requests at GPU admission for scoped and whole-workspace fallback runs
of both normal commands, including cache and caller execution. Require zero GPU admission requests, even if a slot is
free. Independently inject a device attempt and require the CPU lane to fail visibly. On a
`thrum-core`-only edit trace the ordinary builder check through Ready for Review with zero device work.
On a shared sea edit trace the same CPU check, the targeted short check, and the module GPU proof
recorded before review. Check for accidental serialization through a shared checkout as well as a named
lock. Preserve WP27 input identity, checkout leases and capacity.

Compare a representative scoped and a broad Rust landing against equivalent pre-switch runs at comparable cache
state and load. Retain the selected case lists, actual device attempts, CPU and guard verdicts, wall and queue
times, and per-step timings. Qualify cutover on a reduction in total wall time across the paired scoped and
broad runs. If a pair regresses, attribute the difference before enabling the new default. Use the existing archive to report the median, tail, timeout failures and rejection
rate for the first four days against the owner's baseline. Report sample sizes and explain any remaining
dominant cost. WP32 qualifies the post-WP32 marker and retention across expiry in the collector fixtures before
cutover. The lead verifies the live marker at the enabling push. WP5 judges the five-minute target
on the resulting ordinary landings. Elapsed time under load does not refuse an
individual merge. Qualify the four-day readout by replay through the existing merge-window fixtures, including
an incomplete window and a delayed verdict. The lead reads the live result after cutover without holding a
builder.

**WP33 — distinguish contention from a failing test.** Start with the exact archived cases under water-scene's
`river_gpu`, `foam_scene_gpu`, `wet_shore_gpu` and `lens_gpu`, the game's `cooked_material_gpu`, and failures
involving `examples/water/tests/support/island.rs`, `thrum-transport`'s `ticket_address` and the `thrum-matches`
fixture. Resolve helper or fixture names to the actual case and assertion. Match the loaded attempt with an
isolated run on the same revision, inputs, features and limits. Use archived exact reruns when available. Group
identical causes. A loaded failure with an isolated pass moves to scheduled main coverage with the exposed fault
recorded and a fix package requested from its owner. Keep its assertion, preserve CPU/GPU identity and verify
where it now runs. Use the existing planned main-tier exception if a CPU case needs listing. An isolated failure
is a defect to reproduce and route, regardless of timeout versus assertion. An unpaired observation stays
unclassified with evidence still needed. For each confirmed load-only failure, deliver a fix package to the lead
naming the owning module, exact reproducer and loaded/isolated acceptance check. The lead assigns it to the
owning planner and tracks its ID. Triage can close while the repair proceeds. GATE-TIME owns classification and
selection, while the owning modules repair their fixtures or code.

## Module build cache for builder checkouts

Owner, 11 December 2026: "Yes, plan it." Each builder run starts in a new worktree at a new path, and its own
`target/` grows to 20 to 40 GB. Five builders held about 165 GB, the disk fell about 20 GB an hour, and each run
compiled from nothing at load averages of 70 to 100 on 14 cores. WP34 gives each module one bounded build cache
that its builder runs reuse. Orchestrate's `Build output:` settings line names the root and hands each agent turn
`ORCHESTRATE_BUILD_OUTPUT`, one subfolder for each module.

**What Cargo allows.** Measured on the pinned Cargo 1.100 with two checkouts of a toy workspace sharing one
target directory, the second with different sources and older modification times: the second ran the first's
test binary, the first's build-script output and the first's `CARGO_MANIFEST_DIR`, and Cargo compiled nothing.
Cargo judges a path package fresh by modification time, and a compiled path package carries the path of the
checkout it was built in. A path package is one Cargo builds from a folder of the checkout: each workspace
member, and each crate `Cargo.toml` patches to a folder under `vendor/`, today `wgpu-core` and `wgpu-hal`. So
two checkouts never use one target directory at the same time, and no output of a path package passes from one
checkout to another. Cargo rebuilds a package whenever one it depends on is rebuilt, so a registry or Git
package that depends on a path package, directly or through others, is compiled again as well: today `wgpu`
and `wgpu-core-deps-apple`. Output of every other registry and Git package holds no checkout path, and Cargo's
own fingerprints keep it right, so that is what passes between checkouts.

**The cache is the checkout's `target`.** In a builder's checkout, `target` is a link to the module's cache.
Plain `cargo`, `cargo nextest`, every `./dev` command and every tool that builds under `target/` (among them
`target/v1-game-proving`, `target/rules-check`, `target/sdk-rustdoc` and `target/wp28-fixture`) then build
into the cache without a change to any of them. About half the open item checks call `cargo` directly, and a
design that asked each tool to read a variable would miss them. A tool that fails through the link is repaired
where it resolves the path, and a tool that sets its own target directory outside `target/` keeps it.

**Who attaches.** Only a builder's turn: `ORCHESTRATE_ROLE=build` with `ORCHESTRATE_BUILD_OUTPUT` set, in a
checkout that is not the repository's main checkout, not the merge cache's and not a main-branch check's.
A builder's turn that resumes in the main checkout builds in its plain `target/`. `./dev` attaches before it runs any
command, and one named `./dev` command attaches, reports and releases by hand. A plain `target/` directory
found in the builder's checkout is build output and is dropped for the link. Every other caller is as it was:
a person's checkout, a reviewer's or planner's turn, `THRUM_MERGE_VERIFY=1 ./dev check` with
[its own cache](#cargo-cache-for-merge-verification), merged batches and the main-branch checks all keep their
own target directories, whether or not the variable is set. The link is ignored by Git, so an attached
checkout with no other change is still clean to merge verification's admission.

**One reader of the variable.** Only the build-cache helper reads `ORCHESTRATE_BUILD_OUTPUT`. Orchestrate sets
it in reviewers' and merge verification's checkouts of a module as well as the builder's, all naming the same
folder, so a tool that built under it directly would put workspace output in the cache from a checkout that
does not own it. Every other tool builds under its checkout's `target/` and reaches the cache only through the
link. One tool read the variable before WP34, `scripts/match_hosting_linux.py`, which built `match-proof` under
it: WP34 points it at `target/match-hosting-wp2` in its checkout. The helper's suite fails a tracked file that
names the variable, apart from the helper, its suite, Markdown files and the plans folder.

**One checkout owns a module's cache.** The cache records the checkout that owns it. The owner builds with
Cargo's ordinary freshness and reuses everything. A builder's turn in another checkout of the module takes the
cache over, which is the usual case: the next run's new worktree. A takeover removes the old checkout's link,
so the old checkout builds in a plain `target/` if it is used again, and it leaves no path-package output
from the old checkout usable in any output folder of the cache: each profile's folder and each separate target
directory under `target/`, such as `target/v1-game-proving`. A saved worktree that orchestrate resumes has
files older than the cache's last build, so output left in any one folder would be run as fresh. Output of
registry and Git packages that depend on no path package stays. A takeover never
happens while Cargo holds a build lock in the cache or a process started from a file in it is still running:
the second checkout then builds in its own `target/`, as today, and says so. Nothing waits.

**The bound.** Each module's cache has a cap, 24 GiB to start, and a cache nobody has used for 48 hours is
removed. Both are checked when a checkout attaches and when `./dev` starts in an attached checkout, and never
while the cache is in use as above. Over the cap, whole output folders go, least recently used first, and the
whole cache if that is not enough. When the volume has less than the lead's 30 GB free, idle caches of other
modules go first, oldest first. Each reclaim prints what it removed, the bytes kept and the free space. The
cache root is `.git/orchestrate/build-output`, beside the merge cache and outside every checkout, so removing
a worktree leaves the cache and `git clean` cannot reach it. The lead may delete any module's folder there
while no builder of that module is running: the next attach starts cold.

**What a run reuses.** A turn in the same checkout reuses everything, as it did. A run that starts in a new
worktree reuses the output of registry and Git packages that depend on no path package, and compiles the path
packages and their dependents once. Path packages cannot pass between paths safely, and sccache keys them by
path for the same reason.

## Thread pools and retries when the Mac has more work than processors

On 11 December 16 of the 38 runs of the configured command whose logs were kept (10:29 to 17:40) failed on
a test stopped at ten seconds twice, each a test that passes alone in one to five seconds. The one-minute load average at each run's start was 13 to 109 on
14 processors, most of it compilers: builders' builds, main-branch checks and the check's own overlapped
build. No commit caused it. `thrum-river-model` last changed on 30 November, and the same cases passed and
failed on one commit as the load moved. Two things turn that load into failures, and WP35 changes both.

**A default thread pool is as wide as the machine.** A river solve builds a Rayon pool of the default width, 14
threads here, and joins it once for every step of its march. With more runnable threads than processors, each
join waits for workers the scheduler has not run yet. Measured on this Mac at a load average of about 40, the
same binary and case each time (`gauge::the_waterline_moves_at_most_a_cell_for_each_centimetre_of_gauge`, about
1.4 s of processor time at every width):

| `RAYON_NUM_THREADS` | Wall time of four runs |
|---|---|
| unset (14) | 14.3 s, 15.5 s, 21.2 s, 25.0 s |
| 4 | 9.9 s, 10.0 s, 10.4 s, 11.4 s |
| 1 | 1.65 s, 1.66 s, 1.70 s, 1.93 s |

`closed_forms::a_fast_flow_with_friction_holds_its_made_depth_and_converges` took 1.0 s to 13.3 s unset and
0.8 s at four and at one. The declared weight of four reserves capacity inside the check and does nothing about
load outside it, and a pool of four still ran at the limit.

From WP35, `./dev check` starts every test process with Rayon's default width set to one, from a builder's
checkout and as the merge's check, on the first pass and on the serial retry. A test that proves a route
across threads asks for its width itself and declares that weight, as `v1-game`'s forced mover route and
`match-proof`'s pools of four already do. The packages that use Rayon are `thrum-cook`, `thrum-core`,
`thrum-river-model`, `match-proof` and `v1-game`; WP35 finds each of their tests in the merge tier that relied
on the default width to reach a many-thread route and gives it its own width. `./dev check-all`,
`./dev long-tests` and `./dev gpu-tests` keep the machine's width, so the default pool is still exercised on
main after each merge. The tests that size plain threads from the processor count (`thrum-water-model`'s cut,
`thrum-core`'s scoped workers) are not changed by this and rely on the retry below.

**The serial retry counts only another run's tests as load.** WP17 lets a retry run to thirty seconds when
another run was seen executing a test, and says a compiler does not qualify. Today's load was compilers. The
`match-proof` steady case takes 1.8 s alone with about 3 s of processor time on two threads, and
`thrum-rain-model`'s conformance case is one busy thread; both were stopped at ten seconds on the retry in
runs where they later passed in 6.5 s and 9.0 s, and retries that were allowed thirty seconds passed at 11.7 s
to 20.8 s.

From WP35 a retry still running at ten seconds also continues to thirty when, during its first ten seconds,
the runner measured more runnable work than the Mac has processors, whatever runs it: a compiler, another
checkout's build, the check's own overlapped build or another run's tests. The builder chooses the measure and
its threshold from the 11 December logs and a quiet control, and the retry's report records the value that
allowed the longer limit. WP17's own observation still qualifies. Everything else stands: the ten-second first
pass, one exact retry, a stop at thirty seconds in every case, failure on an assertion or a second timeout,
and a first pass that passes clean without measuring anything. A quiet Mac keeps the ten-second retry, so a
test that is slow alone still fails, and the check's closing lines still name every pass above ten seconds.

Proof is a fast fixture that supplies the clock and both observations, and one loaded replay on the Mac of the
cases that failed on 11 December, with a quiet control.

## Machine time for the checks

The owner, 12 December 2026: "make the delivery, build and orchestration process as efficient as possible; its
performance is the project's bottleneck." The lead's task from it: plan the parts that belong to Thrum's own
tooling, tests and settings "so the merge check and the main-branch checks cost far less machine time and fail
only for real faults, freeing the Mac for more builders", keeping "fast merge-tier tests, long and device tests
on main, failures caught within the detection budget the owner set unless you show a better trade". Changes to
the orchestrate script and skills are planned elsewhere. WP36 to WP42 build this, in that order, after
`PLATFORM-RUNTIME-MAC` WP9. From 13 December WP43 to WP47, which make
[a verdict that can be trusted](#a-verdict-that-can-be-trusted), are built between WP38 and WP39. From
18 December [WP50](#a-long-device-case-fits-inside-one-gpu-hold-wp50) is built between WP40 and WP41.

### What the week's records show

The lead's study is `tmp/delivery-efficiency/bottlenecks.md` in the main checkout. This plan read the same
ledgers again for the seven days to 12 December 08:00 UTC (`.git/orchestrate/main-checks/*/runs`,
`check-runs.jsonl` and the logs still kept). The study's ranking holds. Four of its statements are corrected
here, and the plan follows the corrected ones.

| Check | Hours, tip runs | Hours, runs that trace a failure | Tip runs | Failed | Unjudged |
|---|---|---|---|---|---|
| `workspace-tests` | 77.4 | 13.1 | 125 | 11 | 4 |
| `long-tests` | 41.7 | 35.6 | 33 | 7 | 7 |
| `gpu-tests` | 30.8 | 19.5 | 81 | 27 | 9 |
| `exact-images` | 9.6 | 1.0 | 38 | 3 | 0 |
| `cross-target` | 6.4 | 1.6 | 127 | 14 | 1 |

The main-branch checks took 236 hours of the week, 71 of them tracing failures. The test command ran 718 times
and took 165 hours.

- **A third of `gpu-tests` runs failed, and the failures with logs are the load.** The three failures whose
  logs remain (11 and 12 December, load averages 42 to 94) are cases stopped by the 60-second hang guard: two
  `thrum-clouds` cases each time and three water cases once. `./dev gpu-tests` and the feature lines of
  `./dev long-tests` never run a stopped case again, so the run fails, the script's confirming run fails under
  the same load, and a trace starts. Three of the week's `workspace-tests` traces ended on a commit named
  `orchestrate: update STATUS.md`, which changes no code.
- **About three hourly runs in ten had nothing new to judge.** Between consecutive tip runs, 37 of 124
  `workspace-tests` pairs and 23 of 80 `gpu-tests` pairs differed only under `docs/` or in a root Markdown file.
- **`./dev check-all` spends its time building and in guards, not in tests.** A passing run takes 30 minutes at
  the median. In the run read step by step (`5154c5c89`, 1,259 s) the 2,212 tests summed to 293 s. The test
  step took 611 s, the 2D profile guard 432 s, the script suites 429 s and the external game rules suite 236 s.
- **`long-tests` holds a GPU slot for 65 minutes, whatever it is doing.** In one log the ignored long tests
  took about 2,370 s, of which three binaries took 2,266 s (the water scene's floating and foam runs and the
  game's field flythroughs). The rest of the hold is the feature lines and compiling. The week's failures with logs were `thrum-engine` with
  `multiplayer,dev`, `thrum-matches` (an address in use) and `thrum-transport`. *Correction:* no failing run
  kept from this week names the five `thrum-render` device tests the study gives as the cause of its traces.
- **A merge check that runs no Rust test still takes five minutes.** Nine logged runs that selected no test
  binary had a median of 328 s. The quietest took 160 s: the script suites 119 s, the repository guards 39 s,
  the 2D profile guard 32 s, doc tests 19 s and wasm Clippy 15 s. Thirty script suites run on every merge
  because their inputs are not established.
- **One test-command run in six tests the whole workspace because its checkout equals main.** Thirteen of 78
  logged runs said "this checkout does not differ from origin/main" and had a median of 598 s. These are the
  script's runs on main's tip after a merge and a builder's check on a fresh checkout. A commit that changes
  only the plans or the status page gives the tip a tree no check has seen, so the script's own reuse of the
  merge's pass does not apply.
- **Formatting fails late.** The study counts rustfmt in 27 of 58 failed merge checks in 24 hours. rustfmt takes
  6 to 26 s, and its failure is reported only when every other lane has finished, 8 to 17 minutes later.
- *Correction:* the study proposes `gpu-tests` every four hours. That breaks the owner's two-hour detection
  budget of 7 December, and most of its cost is the failures and the runs with nothing to judge. It stays hourly.
- *Correction:* the study proposes the repository guards in a lane of their own. They stay first, so that a
  candidate the guards refuse starts nothing ([WP27](#broad-verification-admission-and-early-guards)).
- *Correction:* a compiler cache shared across worktrees is not planned. WP34 already keeps a module's output
  between its builder's runs, and whether sccache can serve workspace crates at another path is unmeasured.

### A merge check stops at its first failed step (WP36)

Under `THRUM_MERGE_VERIFY=1`, the first step of `./dev check` to fail ends the check: the steps still running
are stopped with everything they started, no later step begins, and the error names that step. rustfmt starts
no later than any step that compiles. A builder's own `./dev check` keeps running every lane and reports every
failure, because a builder wants the whole list from one run. The merge wants a verdict, and the script runs a
failed merge's check up to twice more, so each second saved is saved three times.

No process the check started may outlive it, and Cargo, Nextest and the Python suites each start children
of their own. Eight merges in the week were left unjudged because a check that
had survived still held the checkout.

`.config/device-tests.tsv` changed in 57 commits in the week and is one of the files merges conflict in. Each
line stands alone, so Git merges it by union. The inventory guard matches source files and function names, not
the cases compiled, so a stale or missing line is caught only from [WP45](#every-cpu-test-the-workspace-compiles-runs-in-a-cpu-tier-wp45). Whether the guard also needs the file's order relaxed
is the builder's.

### A main-branch check tells load from a fault (WP37)

A main-branch check has three verdicts: pass, fail and unjudged (exit 75). From WP37 they mean this in
`./dev gpu-tests`, in the feature lines of `./dev long-tests` and in `./dev check-all`:

- A case stopped by its time limit is run once more, alone, after the others, under the same limit
  (`check-all` keeps its thirty seconds). A pass there passes the run, and the closing lines name the case and
  both times.
- A case stopped again while the Mac was busy, by [WP35's measure](#thread-pools-and-retries-when-the-mac-has-more-work-than-processors)
  taken during that retry, is unjudged. The command exits 75 and names the case and the measured value.
- A case stopped again on a quiet Mac fails. So does any assertion or runner error, whatever else was
  unjudged: one real failure makes the run a failure.

The script runs an unjudged check again and blames no commit, so a trace starts only for a fault. The risk
accepted: a real hang introduced while the Mac stays busy reads as unjudged until a quiet run. The run stays
due and names the same case each time, and the lead already follows up overdue and unjudged runs
([hourly `gpu-tests` incidents](../../../ORCHESTRATE.md#test-tiers)). The ignored long tests, which `cargo test`
runs with no limit, are not changed. Nor is a script suite that fails on its own wait under load: that is its
owner's, and WP37's record lists the ones the week's logs show.

### A check runs only the steps its change can affect (WP38)

Today the build, the lints, every guard and every suite without established inputs run on every merge. From
WP38 each step of `./dev check` has inputs, as the Rust tests and the script suites have from WP7 and WP24:

| Step | Runs when the change |
|---|---|
| Exact-baseline guard, repository guards, docs checks | Always |
| rustfmt | Touches a Rust file or a shared input |
| Clippy (workspace, wasm, feature tests), Windows type-check on macOS (from WP49), the test build, doc tests | Reaches any package or a shared input. They then run whole, as now. From [WP51](#a-merge-runs-the-doc-tests-and-feature-cases-of-the-packages-it-tests-wp51) the doc tests run for the packages the merge tests |
| 2D profile guard and the game SDK surface and guide guards: the check itself | Reaches a package the guard reads (within the Cargo features it enables, from WP48), the guard's script or the files that script reaches, or its configuration |
| The same guards' controls, which prove the guard still refuses | Touches the guard's script or the files it reaches, its fixtures, its configuration or a shared input (in `./dev check` in WP38; moved to `./dev check-all` on main in [WP48](#profile-controls-move-to-main-and-selection-stops-at-what-compiles-wp48)) |
| A script suite | Touches its inputs (WP24). WP38 establishes inputs for the thirty suites that have none |

A shared input, a path with no rule and a change that cannot be computed still run everything. The rule is
sound for the reason the merge selection is: main's tip passed these steps when its last change reached them,
and a step whose inputs are untouched would judge the same bytes. An input nobody declared is the risk, and
`./dev check-all` on main still runs every step. The landing that gives a guard a new read declares it where
the selection keeps its rules, as for a suite. `./dev selection` prints the steps a change runs.

`test_apple_tile_matrix_selection.py` takes 235 to 433 s for ten tests and is `APPLE-TILE`'s. Once its inputs are
established it runs only for a change that touches them. Making it fast is its owner's.

### The pass record, and a checkout that equals main (WP39)

**The pass record** is a store that every worktree of the repository shares and that outlives any of them. A
command writes one entry when it exits 0 on a clean committed tree: the command, the commit and its tree.
Nothing else writes it: a failed, stopped or unjudged run, a run on a tree with uncommitted or untracked
changes, and a run narrowed by a flag or by [WP42](#tracing-a-failure-runs-only-what-failed-wp42) leave none.
An entry that cannot be read is treated as absent. Where the store lives and its layout are the builder's.

From WP39, when `./dev check` runs on a checkout that does not differ from main, its change is what differs
from the nearest ancestor commit that has an entry for the test command, and the ordinary selection applies to
that change. A tip whose own tree has an entry runs nothing and says which entry it relied on. With no entry
among the ancestors it searches, the check runs the whole workspace as today and says so. A checkout that
differs from main is unchanged: its change is still what differs from the merge base.

This removes the whole-workspace run from a check on main's tip. The tiers never asked for it: the whole run
belongs to `workspace-tests`. Two things change with it, and the test tiers' paragraph on the risk the selection
accepts is rewritten to say so. A test that fails on main outside a merge's selection no longer fails every
module's Ready for Review. And the script's run on main after a failed merge no longer finds such a test, so
the failure is the branch's to explain until `workspace-tests` reports it. A builder whose merge fails in a
test its change cannot reach reads `main-check workspace-tests` first, as now.

### A main-branch check with nothing new to judge ends at once (WP40)

`./dev gpu-tests --workspace`, `./dev long-tests` and `./dev check-all` use the pass record for their own
command. Each takes what differs from its nearest passing ancestor and puts it through the selection's rules:

- **`gpu-tests --workspace` and `long-tests`:** when the change reaches no package, no shared input and no
  declared input of a case they run, the command exits 0 in seconds, builds nothing and names the ancestor.
  Otherwise it runs everything, as now.
- **`check-all`:** when the change reaches no package and no shared input, it runs what `./dev check` would run
  for that change, plus any main-tier guard controls ([WP48](#profile-controls-move-to-main-and-selection-stops-at-what-compiles-wp48))
  whose inputs the change touches, and no Rust test. Otherwise it runs every test and every step, because
  finding what the selection missed is its job.

No main-branch check selects by package. The device cases and the long tests ran in no merge, and a selection
there would need a second whole run to cover what it missed.

**A failure is recorded too.** A pass entry says the commit passed on the machine as it was then. A macOS,
Xcode or tool update can make a case fail on every commit, and the script finds that by running the command
again on the last passing commit before it traces: a failure there ends the trace with no commit blamed. That
commit has a pass entry, so the record alone would answer for it without running anything, and the first code
commit after it would be blamed. So a run of the three commands that exits 1 records **the failure record**
beside the pass record: the command and the commit. While a failure record is in force, a run of that command
on its commit or on any ancestor of it takes nothing from the pass record. It runs everything the command runs
today, whether or not the ancestor has an entry of its own, and exits by what it ran. A failure there leaves
the ancestor's pass entry as it was. A run that exits 75 records nothing. A run on a commit that is neither
the failing commit nor its ancestor ignores the record, so main's later tips are judged as above. The record
stays in force at least until a later run of the command passes on its commit or on a descendant of it. A
record can only make a run do real work. When records are dropped is the builder's, within that rule. A
failing run on a builder's branch leaves one too, and whether to keep records for main's commits only is
the builder's.

**The schedule.** `gpu-tests` stays hourly: the owner's budget of 7 December is about two hours from merge to
detection of a GPU-only regression, and nothing here widens it. `workspace-tests` moves to every four hours.
It finds one kind of fault, a test the merge selection missed, and hourly runs spent 90 hours in the week
looking for it. At four hours such a fault can sit on main for about four and a half hours where it could sit
for one and a half. This is an assumption in [the plan](PLAN.md). `scripts/test_gpu_tests_schedule.py` holds
the two lines to those two bounds and no longer to each other. `long-tests`, `exact-images` and `cross-target`
keep their lines.

### A long device case fits inside one GPU hold (WP50)

The script's `lock` command stops a command that has held a lock for the settings' `Lock hold limit`, thirty
minutes, so from WP41 no device case of `./dev long-tests` may need a slot for longer. One does. On 18 December
`mixed_mesh_occlusion_matches_bucket_direct_through_first_cut`, in `v1-game`'s `field_occlusion_gpu` binary, ran
alone under a `gpu` slot at load averages of 1.8 to 9.5 and was at tick 1,919 of 1,930 when the limit stopped it
at 1,801 s. The binary's other case, the same flythrough over the sprite field, took 125 s for the same number
of frames. Main's last ten `long-tests` runs took 1,282 to 2,612 s for the binary, a spread of two to one for
the same work ([the handoff](../../../.orchestrate/evidence/GATE-TIME/WP41-handoff.md) has the logs). WP50's
builder measured where the time goes: retiring Direct's frame takes about a second, against a tenth for Frustum
or Occlusion, so Direct is 78 % of the case, and claim 1 below needs Direct on every tick
([WP50's handoff](../../../.orchestrate/evidence/GATE-TIME/WP50-handoff.md)).

WP50 makes every ignored case of that binary pass within ten minutes under a shared `gpu` slot while builders
work. Ten minutes is a third of the hold limit, so a run twice as slow as the one measured still ends judged.
The lead prefers this to a longer hold limit, which would let every builder's lock run that long too.

The binary keeps proving what the one case proved, on the game's mixed-mesh field as the game prepares it:

1. Direct, Frustum and Occlusion each submit and retire a frame on every tick from 1 to 1,930, which takes in
   the three snap turns and the first cut.
2. At every scheduled view, Frustum's image and Occlusion's equal Direct's byte for byte. The schedule is each
   tick that leaves 1 when divided by 30, and the tick before, at and after ticks 301, 421, 901, 1,021, 1,501,
   1,621 and 1,801. Each case fails when it compared fewer views than a floor, and the floors add up to at
   least the 75 the one case required.
3. On every tick where both are counted, Occlusion draws no more than Frustum. On at least one it draws half of
   Frustum's list or less, and Frustum draws under half of the active slots at its fewest.
4. `THRUM_FIELD_FULL_PATH=1` compares every tick, `THRUM_FIELD_SEQUENCE` writes the frames near each event, and
   a failure keeps its pixels and frame context.

How it gets there is the builder's: frames that cost less on the same field, or the path cut into cases that
each run under a slot of their own. Where the path is cut, a case that starts after tick 1 reaches its first
tick with the world the uninterrupted flythrough has there. Each event's three views stay in one case, at least
thirty driven ticks after that case's first frame, so Occlusion meets each turn and the cut with history behind
it. The work does not take a smaller field, fewer ticks, fewer scheduled views or a wider comparison: the
renderer's own tests cover small worlds, and this test exists for a culling fault that only the game's dense
field shows. The sprite-field case, the binary's name, its line in the main-tier list and the Done items that
name it are unchanged. A case added by a cut is a main-tier test that WP50.1 asks for, so its landing raises the
`main-tier` rule's version and adds its inventory rows.

The builder cut the path into ten cases of up to 200 ticks, at `305a007a7`, because no test-file change makes
Direct's frames cheaper. Each case held its slot for 112 to 211 s while other builders worked. Ten cases where
there was one are nine more registered device cases, which the `device-tests` rule refused.
[The next section](#the-cases-of-a-cut-count-as-one-device-case-wp50) lets that cut land as it is.

### The cases of a cut count as one device case (WP50)

The `device-tests` rule holds the workspace's registered device cases at their lowest count on main, 903 on
18 December, and unlike every other shape rule its low survives a version change, so nothing raises it. It is
there to stop device work being added: a new test proves logic on the CPU. A case cut reshapes device work
and adds none. WP50's ten cases retire the frames the one case retired, yet they count 912.

WP50's handoff gave two ways out, and the lead leaned to the second: "splitting a case doesn't add device work,
and the ratchet exists to stop new GPU tests, not reshaped ones; but keep it narrow so it can't become a
loophole." The plan takes it. The first, turning nine unrelated device cases into CPU cases, would spend other
modules' work to pay for a reshaped test, and again at every later cut.

**What changes is the count, not the ceiling.** The count guard, in `scripts/device_tests.py`, counts the cases
of a recorded cut as the one device case they replaced. The ratchet in `scripts/shape_rules.py`, which
`REPO-RULES` owns, is unchanged: the low stays where it is, still survives a version change, and no version is
raised for this. A ceiling raised by nine would have to be carried beside the low from then on, and would hand
back nine cases of room as later conversions lowered the count. Counted once, there is still one number, and
it only falls.

**The cut list.** A cut is recorded in a list beside the device-case inventory under `.config/`. Its place and
layout are the builder's. Each record names the binary, the case that was cut, the cases that replace it, and
the done-when item that asked for the cut. The inventory keeps a `device` row for every case of the cut, so
`./dev long-tests` still holds a slot for each from WP41. The guard refuses a record outright, whatever the
counts, when:

1. a case it lists is not a registered device case of the binary it names;
2. a case it lists is not a long test of a binary the main-tier list names, so no cut adds a device case to a
   merge or to `./dev gpu-tests`;
3. it lists fewer than two cases;
4. the case it says was cut is still registered in that binary;
5. a case it lists is in another record too;
6. the item it names is in no done-when file under the plans folder, or has no `ask`.

A record that invents the case it replaced gains nothing: the workspace then counts one device case more than
before, and the ratchet refuses that as it refuses any new device case. The `main-tier` rule still counts every case a cut adds, so the
landing raises that rule's version as before.

**What the script cannot judge is the reviewer's.** No script can tell whether the cases do only the device
work of the case they replaced. So a cut is planned: a planner writes the item that asks for it, with an `ask`
that has a reviewer compare the cases with the case they replaced, as WP50.1 does. A builder with no such item
writes the proposal in its module's log. A planner keeps the named item in its done-when file while the record
stands, as a planner keeps the last check that names a test binary: with the item gone, the next merge in any
module fails on the sixth refusal.

### A GPU slot is held only while device cases run (WP41)

The settings lines for `gpu-tests` and `long-tests` took `lock gpu` around the whole command, so the slot was
held while Cargo compiled and while a run with nothing to judge exited. From WP41 the two commands compile
first and take the slot themselves, through the orchestrate script's `lock` command as the capture tools do,
and the two settings lines carry no lock. `./dev gpu-tests` holds it for its device pass. `./dev long-tests`
holds one slot for each device case of a listed binary, and one for each feature line with a device case, and
gives it back before the next request. A listed binary's cases that need no device run together with no slot.
The cases of one binary run side by side, and together they can outlast the thirty-minute hold limit when no
one of them does: `water-scene`'s `floating_gpu` took up to 1,384 s on main, most of it in three CPU cases. A
hold for each device case keeps every hold as short as its case, frees the GPU while CPU cases run, and lets a
builder's device check run between two cases. A binary or feature line that the device-case inventory shows
needs no device takes no slot, and a binary the inventory does not cover runs whole under one. A binary run by
named cases fails when the test harness reports fewer cases run than were named, so a case the inventory
misnames cannot pass unrun. [WP50](#a-long-device-case-fits-inside-one-gpu-hold-wp50) builds first, because
no division of the holds keeps a case judged that outlasts the limit alone.

A run that is not granted a slot within the wait the command allows exits 75, as an unavailable device does. That wait
now counts against the settings line's timeout, so the builder chooses the two together.
A command that cannot reach the script's `lock` command exits 75 too and never runs device cases unlocked. A
builder's own `./dev gpu-tests` under an item's `lock` or the `lock` command is unchanged: the command takes a
slot itself only when it is run as the main-branch check, and how it knows is the builder's.

### Tracing a failure runs only what failed (WP42)

The script confirms a failure by running the command again on the same commit, then traces it by running the
command on earlier commits. Each of those runs is the whole command today: an hour under the GPU for
`long-tests`. From WP42 [the failure record](#a-main-branch-check-with-nothing-new-to-judge-ends-at-once-wp40)
also holds what failed: the cases, the long binaries or feature lines, and the steps. A later run on the
failing commit, or on any ancestor of it, runs only those and says so, where from WP40 it ran everything. That
includes an ancestor with a pass entry of its own, which is the last passing commit the script tests again
before it traces: the recorded cases really run there, so a fault that came from the machine still fails
there and no commit is blamed. A recorded case that does not exist at an ancestor counts as passing there, so
a trace ends on the commit that added it. On the failing commit itself, a narrowed run that passes completes
the first run, and the two together write the pass entry. On an ancestor a narrowed run writes no entry and
changes none. `--whole` runs everything whatever is recorded. A run on a commit that is neither the failing
commit nor its ancestor ignores the record.

## A verdict that can be trusted

The lead's task of 13 December 2026, from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december):
plan the fixes for its must-fix findings about Thrum's own checks, which "decide whether any builder's proof can
be trusted, so they come first". Five work packages, WP43 to WP47, are built after WP38 and before WP39, in that
order. WP46 has to precede WP40: WP40 lets `./dev check-all` skip its whole run for a change the selection says
reaches no test, and WP46 is what makes that statement true for test data. The findings this module does not
own are in the track's table. Two of the review's findings need nothing new here: GR5-1 is
[WP37](#a-main-branch-check-tells-load-from-a-fault-wp37), and GR4-1 is the sum of WP36, WP38 to WP42 and WP43,
measured by WP5.

### A merge's retry is judged on the test's own processor time (WP43)

Since WP13, WP17 and WP35 a case still running at ten seconds side by side runs once more, alone, and that
retry has ten seconds, or thirty when another run's test or a busy Mac was seen in its first ten. Finding T1-1:
the verdict then follows what other agents are doing and not the change. A case that needs 10 to 17 s alone
passes whenever the Mac is busy. A case that needs 2 s alone fails when the Mac is loaded and the observation
missed it. In the 86 merge-check logs of 11 and 12 December, 79 retries failed at the ten-second limit and 53
passed only at thirty, and `match-proof`'s steady case failed in 9 logs and passed in 15 with its code
unchanged.

From WP43 the retry's verdict comes from the case's own work:

- The retry runs alone for up to thirty seconds, whatever the Mac is doing.
- The runner measures the **processor time** the case used: the user and system time of the test process and
  of every process it started and waited for.
- The case passes when its assertions pass and it used no more than ten seconds of processor time for each
  thread it declares (`threads-required` in `.config/nextest.toml`; one where it declares none).
- Above that it fails as slow, on a busy Mac as on a quiet one, and the report gives the processor time and the
  bound.
- A case still running at thirty seconds is stopped with everything it started, and fails.

The sight of another run and the busy measure no longer decide a merge's verdict. They stay in the report, and
WP37's verdicts for the main-branch checks still use the busy measure. The first pass is unchanged: side by
side, one Rayon thread wide, stopped at ten seconds. `./dev check-all` keeps its thirty-second retry.

Wall time alone cannot be measured on a Mac that ten builders share. Processor time is the part of it that
other processes do not move: in WP35's measurements one case used about 1.4 s of processor time at every pool
width under a load average of 40, while its wall time ran from 1.7 s to 25 s.

Two things it does not judge, both accepted:

- **A case that waits.** Time in a sleep, on a child process or on a socket is not processor time, so a case
  that waits more than ten seconds alone passes its retry. It is still stopped on every first pass, costs each
  merge that selects it a serial retry, and is named in the closing lines. A reviewer's two questions of a new
  test are where one is refused. This is an assumption in [the plan](PLAN.md).
- **A case with threads it did not declare.** It fails as slow if a first-pass stop ever sends it to the retry.
  Declaring the threads is already the rule (WP8), and WP43 declares the cases the kept logs show reaching the
  retry.

The measure is tried before it decides anything. WP43.2 replays the four cases T1-1 names and a control that
computes past its bound, loaded and quiet. If load moves a passing case's processor time across its bound, the
mechanism is wrong: the builder stops with the record and it comes back to planning.

### The SDK's Chrome code is linted before a merge (WP44)

Finding GR1-1: the wasm lint step of `./dev check` covers the V1 game, the app shell, the starter and the
transport. Nothing compiles `thrum-engine` for the browser, which has 102 `wasm32` sites and its own host,
sound output and save code, or `thrum-audio`'s AudioWorklet module, about 880 lines behind the `mix-module`
feature with exported C functions. From WP44 the same step lints, for `wasm32-unknown-unknown` with warnings
denied, `thrum-engine`'s library with its default features, the same with `multiplayer` and `dev` added, and
`thrum-audio`'s library with `mix-module`. It stays inside the wasm Clippy step, so
[WP38's rule](#a-check-runs-only-the-steps-its-change-can-affect-wp38) for that step covers it. Tried on
`93c996a17`: the first has ten warnings to clear and the module is clean.

The iPhone build and the game's shipped Mac feature set (GR1-2, GAP5-1) are compiled by the scheduled
`cross-target` check and not by the merge: [`TEST-SUPPORT` WP9](../TEST-SUPPORT/DESIGN.md#other-platforms).

### Every CPU test the workspace compiles runs in a CPU tier (WP45)

`./dev check` and `./dev check-all` run exact case names from the device-case inventory, and only cases whose
configuration is `workspace`. Two holes follow.

**A CPU case behind a Cargo feature runs in neither** (GR2-1). The 67 `cpu` cases of `thrum-engine` that exist
only with `multiplayer,dev` run in `./dev long-tests`, every four hours inside a run that holds a GPU slot. One
broke on main on 9 December and stayed broken for about 31 hours. From WP45, when the merge selection holds a
package that has a feature line in the main-tier list, the check also builds that line's test binaries and
runs their `cpu` cases, a process each under the same limit and retry, and `./dev check-all` runs every
line's. A `cpu` case that the workspace build already holds, because another package's dependency turns the
feature on, runs once. `./dev long-tests` keeps each line's `device` cases and stops running its `cpu` ones.
The test tiers' rule that a test behind a feature is "compiled in the merge tier and run in the main tier"
then holds for device cases only, and WP45 rewrites it. The 16 December landing took the merge half of this
away, and [WP51](#a-merge-runs-the-doc-tests-and-feature-cases-of-the-packages-it-tests-wp51) returns it for the
packages a merge tests.

**Nothing compares the inventory with the tests that were compiled** (GR2-4). The merge-time guard matches a
source file and a function name. A test-generating macro used once more adds cases under names it has already
seen, and a renamed inline module leaves rows whose full names select nothing: the first runs nowhere and the
second passes silently. From WP45 the check lists the cases of the test binaries it built, which runs no
test, and fails on a listed case with no row and on a selected row that no binary lists, naming each.
`./dev check-all` does so for every binary. WP36's paragraph above said the guard already compared the file
with the cases discovered; it did not, and union merges of the inventory make this comparison the thing that
catches a line merged in for a case that is gone.

### A change to data selects the tests that read it (WP46)

The selection sends every Markdown file, and everything under `docs/` and `tests/fixtures/`, to "no Rust
test" unless a declared edge names a reader. The edges are written by hand and nothing holds them to the code
(T1-2). On 12 December five reads had none: `docs/MATCH-HOSTING.md` (`thrum-matches`' guide tests),
`tests/fixtures/fauna/strip.thanim` (`thrum-cook` and `thrum-asset-gpu`), `examples/clearing/` (`thrum-cook`,
which does not depend on that package), `docs/SPRITE-SHEETS.md` (`thrum-cli`) and
`tools/thrum-cli/templates/AGENTS.md`, which `thrum-cli` compiles in and the Markdown rule still sent
nowhere. `./dev gpu-tests --check-proof`, which tells a builder that a recorded GPU proof still stands, has
the same blindness (T1-4): its fingerprint is the cases' dependency closure, less every Markdown file, plus
seven configuration files, with no declared edge, no root fixture and not the runner. From WP46:

- **One function gives the inputs of a test binary:** its package's files, Markdown included; the packages it
  depends on; and each path outside them that a declared edge gives its package. The merge selection and the
  proof fingerprint both ask it, and the fingerprint adds `tools/xtask`.
- **A Markdown file inside a package belongs to the package.** Outside every package the Markdown rule stands.
- **The edges are held to the code.** A guard in `./dev check` reads the Rust sources of every workspace
  package for a path literal that leaves the package: one joined to `CARGO_MANIFEST_DIR` that climbs out with
  `..`, one joined to a workspace root the code derived, and an `include_str!` or `include_bytes!` whose path
  climbs out. Each must lie under a declared edge for that package, or the check fails with the file, the line
  and the edge to add. Whether the edges stay written by hand or are derived from the same scan is the
  builder's.

A read assembled at run time from pieces is beyond the guard. `./dev check-all` still runs every test for a
change that reaches a package or a declared input, so such a read is found there when the data and the code
change together, and not when the data changes alone. That is the risk the selection accepted before, now
narrowed to reads no literal shows.

### A test held out of its tier names the work that returns it (WP47)

`.config/long-tests.txt` has two kinds of line that keep a test out of the tier its speed puts it in, for a
failure and not for its length: a `not-run` line, and a long-test line for tests that are fast but failed
under load. Each was added with a promise that its owner would fix the test. No plan carried the promise
(GR2-6): the game's `mesh_stage_gpu` has run in no tier since 20 November, and fifteen `thrum-matches` cases
that take 3.3 s in all sit in the long tier and still fail there.

From WP47 each such line names an open work package, `owner=<MODULE>:WP<n>`, and the docs check fails a line
that names none, names one its module's done-when file does not hold, or names one that is Done. A long test
that is long keeps its plain line; how the file tells the two kinds apart is the builder's. The landing that
holds a test out adds the line with the ID of a work package a planner has already written. A builder who
has none writes the proposal in its module's log, as for a new main-tier test, so the quick way out of a
failing test is gone on purpose. This is an assumption in [the plan](PLAN.md).

Today's two are planned: [`MESH-SHADING` WP4](../MESH-SHADING/PLAN.md) and
[`MATCH-HOSTING` WP8](../MATCH-HOSTING/PLAN.md), and each removes its own line. The load-only GPU families
WP33 listed for `RIVERS`, `WATERS`, `PUDDLES` and `COOKED-DRAW` are held out of nothing: they run in the
hourly `gpu-tests`, where WP37 now reads a stop under load as unjudged.

### Profile controls move to main, and selection stops at what compiles (WP48)

On 14 December 2026 merge verification (`THRUM_MERGE_VERIFY=1 ./dev check`, 78 runs, 45 passes) repeatedly held
the merge lock for 30 to 54 minutes with 3 to 6 merges queued up to 70 minutes. Two shapes dominated the logs
under 8-builder load:

- **Guard refusal controls and whole-workspace `.config/` triggers.** At 08:21 UTC a `GAME-SDK` batch
  (`ef0d1ecb37e54900be4f54337a16f50c`, `3,238.8 s`) touched `.config/long-tests.txt` and
  `scripts/sim2d_profile.py`. Because `.config/long-tests.txt` sat in `SHARED_INPUTS`, the check selected the
  whole workspace, every script suite and every step; low free space (`34.1 GB` against the `30 GB` floor and
  `14 GiB` headroom) sent `_MERGE-BATCH` to a cold worktree build without overlap, where `2D profile guard` ran
  `1,767.8 s` (`29.5 m`) — over 17 minutes in `scripts/sim2d_profile.py controls` alone, writing 25 standalone
  Cargo workspaces under `tmp/sim2d/profile-controls/` and running 27 `cargo clippy` invocations across three
  targets and two profiles — before Nextest `merge-first` started. Across 14 December, `.config/long-tests.txt`
  caused 5 of the 13 whole-workspace merge checks, `sim2d_profile.py controls` and `sdk_surface.py controls`
  (7 scratch `cargo rustdoc` runs, up to `242.4 s`) ran in all 13 (`908.7` to `1,447.6 s` in the 2D guard), and
  retaining `tmp/sim2d/profile-controls/*/target/` inside `merge-cargo-v3` pushed 13 of 45 passing runs into
  free-space cache resets.
- **Transitive `dev-dependencies` and optional `thrum-engine` dependencies.** An `ATMOSPHERE` merge in
  `crates/thrum-render/src/atmosphere/` took `2,956.7 s` (`49.3 m`) at 11:50 UTC and over 40 minutes in
  `_MERGE-BATCH` at 13:33 UTC: it selected 52 of 55 workspace packages, spent `605.9 s` in `2D profile guard`
  (`sim2d_profile.py check`, 78 `cargo clippy` runs) and spent `739.7 s` in `external game rules suite`
  (`test_game_rules.py`, about 180 Cargo, rustc and rustdoc subprocesses). Across 14 December, `2D profile guard`
  summed to `19,130 s` and `external game rules suite` summed to `16,001 s`. Two bugs in `xtask`'s graph walk
  caused both: `Graph::from_metadata` merged `[dev-dependencies]` with normal and build dependencies and walked
  them across arbitrary hops (`thrum-cook` ->dev `thrum-render` -> `thrum-test-support` <-dev `thrum-core`,
  reaching 52 packages from `thrum-render` or `thrum-cook`), and `steps.rs` and `suites.rs` walked every
  optional dependency of `thrum-engine` (`play`, `ui`, `sound`, `multiplayer`) even though `sim2d_profile.py`
  and `test_game_rules.py` compile against `thrum-engine` with `default-features = false` and
  `test_sdk_guides.py --compile` enables only `multiplayer,sound`.
- **Duplicate shape suites.** `scripts/test_repo_check.py`'s `load_tests` hook loads and runs every case of
  `test_shape_rules.py` (39 cases) and `test_shape_ratchet.py` (9 cases), yet `script_suites()` ran both files
  again whenever `docs/plans/` changed, adding about 36 s on almost every merge.

WP46 is already in progress in `tools/xtask/src/selection.rs`, `tools/xtask/src/device_tests/proof.rs`,
`ORCHESTRATE.md` and `CONTRIBUTING.md`, so WP48 sits immediately after WP46 — building on WP46's unified
`package_inputs` without interrupting its builder — and ahead of WP47 and WP39 to WP42 so the merge check shrinks
before WP47 unblocks four waiting modules. From WP48:

1. **Guard refusal controls run on main in `./dev check-all`, never in `./dev check`.** `steps::select` continues to
   record `Part::Profile2dControls` and `Part::SdkSurfaceControls` when their script, reachable scripts, fixtures or
   configuration change so main-tier callers know when those inputs changed, while `./dev check` never dispatches
   `scripts/sim2d_profile.py controls` or `scripts/sdk_surface.py controls` under any selection — including
   `Selection::Whole` / `steps::Selection::All` and edits to the guard scripts or `.config/sim2d-profile/`.
   `./dev check-all` (`workspace-tests`) dispatches both controls alongside their checks. `scripts/merge_verify.py`
   removes `PROFILE_CONTROLS` (`tmp/sim2d/profile-controls/*/target/`), so checkout cleanup deletes that tree and cache
   accounting measures only `target/`. This supersedes WP38's merge-tier rule for guard controls. Every merge still
   verifies `.config/sim2d-profile/clippy.toml` byte-identity across all rule packages and packaged SDK profiles in
   `scripts/repo_check.py`, and still runs `sim2d_profile.py check` and `sdk_surface.py check` on workspace packages
   when selected; a fault in a refusal fixture itself is caught on main by `workspace-tests`, an assumption in
   [the plan](PLAN.md).
2. **`package_inputs` crosses at most one `dev-dependency` hop.** Cargo compiles `[dev-dependencies]` only for the
   package whose tests are being built, never for its dependencies. `Graph` keeps normal and build dependencies apart
   from `dev-dependencies`, and `package_inputs(graph, P)` — shared by `selection::select` and `--check-proof` (WP46) —
   includes `P`, `P`'s direct `dev-dependencies`, and transitive normal and build dependencies from those, keeping
   optional normal and build dependencies unified across features (matching `--workspace` feature unification and
   subprocess feature closures such as `thrum-cli`). On the 14 December workspace graph, `thrum-cook` drops from 52
   selected packages to 10 and `thrum-asset-gpu` from 52 to 24 (neither selecting `thrum-core`, `thrum-sim2d`,
   `thrum-audio` or `thrum-transport`), `thrum-test-support` drops from 52 to 21, and `thrum-render` drops from 52 to
   34 (no longer selecting `thrum-network`, `thrum-matches`, `thrum-nav`, `thrum-npc` or `thrum-sim3d`, while
   `thrum-core`, `thrum-sim2d`, `thrum-audio` and `thrum-transport` stay selected through their direct
   `dev-dependency` on `thrum-test-support`).
3. **Guards and suites follow normal/build dependencies and the Cargo features they enable.** `steps.rs` and
   `suites.rs` follow normal and build dependencies only, reading `"optional"` and `features` from `cargo metadata`
   where a package input disables default features. `sim2d_profile.py check` and `test_game_rules.py` follow
   `thrum-engine` with `default-features = false` (its headless closure, enforced on every merge by `repo_check.py`:
   `thrum-engine`, `thrum-build-id`, `thrum-controls`, `thrum-core`, `thrum-derive`, `thrum-sim2d`), and
   `sim2d_profile.py check` also walks every registered `rule_package` in `.config/architecture.toml` with
   `default-features = false` (matching `sim2d_profile.py`, which checks SDK rules modules such as `skylark` and
   `crowd-sdk` through `game_rules.check` against `thrum-engine`'s headless closure and forbids `[features]` on
   non-SDK rule packages, while `ClippyWorkspace` already checks `skylark`'s default `play` compilation).
   `test_sdk_guides.py` follows `thrum-engine` with `default-features = false` and `multiplayer,sound`. Rendering,
   asset, cooker, water, cloud, app and UI changes no longer trigger `sim2d_profile.py check`, `test_game_rules.py` or
   `test_sdk_guides.py`; audio, network and transport changes still trigger `test_sdk_guides.py` without triggering the
   headless rules checks, and a change inside any registered rule package itself still triggers
   `sim2d_profile.py check`.
4. **Tier lists under `.config/` select their readers instead of `SHARED_INPUTS`.** `.config/long-tests.txt`,
   `.config/draw-probe-tests.txt` and `.config/shared-gpu-checks.tsv` leave `SHARED_INPUTS` while remaining in
   `--check-proof`'s GPU configuration inputs alongside `.config/device-tests.tsv`. Changing
   `.config/draw-probe-tests.txt` or `.config/shared-gpu-checks.tsv` selects `xtask` and
   `test_gpu_tests_schedule.py`. Changing `.config/long-tests.txt` selects `xtask`, every package with a
   `features=` line in `.config/long-tests.txt` (so `Compile`, `ClippyFeatureTests` and WP45's feature CPU pass
   run), `test_gpu_tests_schedule.py` and `test_repo_check.py`.
5. **Shape suites run once per pass.** When `test_repo_check.py` is selected in `script_suites()`,
   `test_shape_rules.py` and `test_shape_ratchet.py` are not invoked a second time in the same pass, while each
   still runs standalone when selected without `test_repo_check.py`. An `xtask` test verifies that
   `scripts/test_repo_check.py` still loads both suites so neither can be silently dropped.

Trimming `scripts/sim2d_profile.py`'s own 78-invocation target-and-profile matrix or its `--target` host flag on
native builds belongs to `SIM-2D`, which owns that script, and is not edited here.

### A non-Apple type-check runs before a merge that compiles Rust (WP49)

Added 14 December 2026 after main's `cross-target` check failed on `3ecba15d9a60` with two `x86_64-pc-windows-msvc`
(and `x86_64-unknown-linux-gnu`) compile errors that merged green through `THRUM_MERGE_VERIFY=1 ./dev check`:
`ATMOSPHERE` WP25 (`08ccb2ec6`, `e38d90a8e`) imported `thrum_app` at the top of `examples/v1-game/examples/ridge.rs`
where `examples/v1-game/Cargo.toml` links `thrum-app` only on macOS, iOS and `wasm32`, and `APPLE-PRESENTATION` WP27
(`9903a54e5`) called `crate::synthetic::native_witness::test_support::native_records` from un-gated
`crates/thrum-render/src/runtime/tests/device/native.rs` while gating `native_records` to macOS and iOS. Three
earlier landings in the same week (`FAUNA` WP2 on 9 December, `GAME-SDK` WP18 on 10 December and `GATE-TIME` WP36's
`std::os::unix` test import on 13 December) broke `cross-target` the same way.

**Why `./dev check` let them through:**

- **Host-only `--all-targets` compilation.** Every `--workspace --all-targets` Cargo step in `./dev check`
  (`ClippyWorkspace`, `ClippyFeatureTests`, `WorkspaceTests`, `DocTests`) compiles only for the Mac host
  (`aarch64-apple-darwin`).
- **Library-only Wasm lint on Apple/Wasm dependencies.** The one non-host step, `ClippyWasm` (`check_web`), compiles
  `--lib` only on five library configurations (plus `thrum-starter --all-targets`) for `wasm32-unknown-unknown`. It
  compiles neither `examples/v1-game`'s examples and integration tests — and `examples/v1-game` links `thrum-app` on
  `wasm32` (`Cargo.toml`), just as `crates/thrum` links `thrum-asset` on `wasm32` — nor `thrum-render`'s unit tests
  (`--lib` without `--tests`).
- **Un-gated test modules with four-hourly main detection.** `whole-file-gpu-gate` forbids OS conditions on test
  modules so non-GPU logic compiles everywhere, while `TEST-SUPPORT` mechanism 7 (`scripts/check_cross_target.sh`)
  was placed on main on 20 November and widened from hourly to four-hourly on 11 December. A text rule in
  `scripts/repo_check.py` cannot see cross-module symbol or method `cfg` mismatches (`FAUNA` WP2,
  `APPLE-PRESENTATION` WP27) or Unix-only standard-library imports (`GATE-TIME` WP36), whereas one `cargo check` for
  `x86_64-pc-windows-msvc` catches both Apple-only and Unix-only breaks.

**Why a Windows workspace type-check is cheap — and what made warm `cross-target` runs recompile C/C++ crates:**

- In the `cross-target` run logs, 210 s of the 381 s cold run (`3ecba15d9a60`, load 77.5) is the four `TEST-SUPPORT`
  WP9 Apple Clippy invocations; a warm `cargo check --workspace --all-targets --target x86_64-pc-windows-msvc` took
  11.6 s even at load 173.9 (`ce1f5e9336d6`), and an `.rmeta`-only target folder uses ~150–350 MB
  (`target/wasm32-unknown-unknown` is 149 MB and `target/aarch64-apple-ios-sim` is 199 MB, against 14+ GiB for
  linked host test binaries).
- `scripts/check_cross_target.sh` created a fresh `mktemp -d "${TMPDIR:-/tmp}/thrum-cross-target.XXXXXX"` path on
  every run and exported it in `CC_*`, `CXX_*`, `AR_*` and `BINDGEN_EXTRA_CLANG_ARGS`. Because `cc` and `bindgen`
  emit `cargo:rerun-if-env-changed` on those variables, every warm run invalidated and rebuilt `bindgen`, `meshopt`,
  `ring`, `zstd-sys` and `astcenc-sys` and re-checked their dependents (`zstd`, `rustls`, `quinn`, `astcenc-rs`,
  `thrum-cook`, `thrum-transport`, `v1-game`).

From WP49 (placed right after WP48 so WP46 and WP48 shrink merge checks without waiting, and depending on
`ATMOSPHERE` WP29 and `APPLE-PRESENTATION` WP30 so main compiles cleanly before the guard turns on):

1. **Stable cross-target shims outside the checkout.** `xtask` and `scripts/check_cross_target.sh` prepare their
   stand-in compiler, archiver, tool symlinks and availability-stripped `libcxx/__config_site` in a deterministic
   per-user folder under `${TMPDIR:-/tmp}` (keyed so an Xcode SDK change updates `libcxx/__config_site`). A missing or
   changed entry is written to a temporary path in that folder and atomically renamed into place so concurrent cold runs
   never see a partial file or `ETXTBSY`, while an unchanged entry is left untouched. The checkout stays clean, and
   `CC_*`, `CXX_*`, `AR_*` and `BINDGEN_EXTRA_CLANG_ARGS` stay identical across warm runs, checkouts and module
   build-cache takeovers, so an unchanged warm check executes zero `cc` or `bindgen` build scripts.
2. **One Windows type-check step in `./dev check` on macOS when `Part::Compile` is selected.** On macOS
   (`cfg!(target_os = "macos")`; Linux and Windows hosts already compile `--workspace --all-targets` natively off
   Apple/Unix), `./dev check` and `./dev check-all` run `Step::CheckWindows` (`type-check, windows`):
   `cargo check --locked --offline --workspace --all-targets --target x86_64-pc-windows-msvc` with warnings allowed
   and the stable shim environment. Running `--workspace --all-targets` matches the workspace feature unification so
   nothing thrashes `merge-cargo-v3`. The step sits in `RUST` and `AFTER_TEST_BUILD` with the other Cargo metadata
   writers, fails fast with the `rustup target add --toolchain stable x86_64-pc-windows-msvc` remedy if the target
   standard library is missing, and does not run on docs-only, plans-only or script-only changes where `Part::Compile`
   is not selected.
3. **Cache eviction and tier split.** `scripts/merge_verify.py` adds `target/x86_64-pc-windows-msvc` beside
   `target/wasm32-unknown-unknown` in `trim()`, reclaiming linked test binaries first and cross-target `.rmeta`
   trees before resetting `target/`. `x86_64-unknown-linux-gnu` and the four warnings-denied iPhone and shipped-Mac
   Clippy configurations remain in four-hourly `cross-target` (`scripts/check_cross_target.sh`, with `--list` and
   all six configurations preserved), an assumption in [the plan](PLAN.md). `.github/workflows/ci.yml`,
   `ORCHESTRATE.md` and `CONTRIBUTING.md` record the target prerequisite and the split.

### A merge runs the doc tests and feature cases of the packages it tests (WP51)

The lead's task of 20 December 2026: "Plan the smallest change to the merge check's test selection so a merge
runs the doc tests, and the feature-gated tests, of what it touched, keeping merges fast per the tiered-test
rule (long suites stay on main)."

**What a merge runs today.** A landing of 16 December (`306ea2dd6`) narrowed a merge's Rust tests to the
packages its change touches: each package that owns a changed file, and each package a declared edge names as a
reader of one. It moved four things to `workspace-tests` on main: the packages that depend on those, the SDK
setup cases, the CPU cases of every feature line, and every doc test.
[The test tiers](../../../ORCHESTRATE.md#test-tiers) state that rule. The paragraphs on
[WP38](#a-check-runs-only-the-steps-its-change-can-affect-wp38) and
[WP45](#every-cpu-test-the-workspace-compiles-runs-in-a-cpu-tier-wp45) above describe the rule before it, under
which a merge ran the doc tests whole and the feature cases of every package its change reached.

**What reached main.** Three faults in two days, each in a test of the package its own landing changed:

| Landing | The fault, in `thrum-engine` (`crates/thrum`) | Why its merge passed |
|---|---|---|
| `RENDER-2D` WP9, `e5aade265` | The doc example of `TestScreen::sprite_look` is refused with T0301. Main failed at `b2d76f9f1` | No merge runs a doc test |
| `RENDER-2D` WP13, `949ae4cc8` | The doc example of `TestScreen::lights` is refused the same way. Main failed at `99fd123ce` | The same, a day after the first was repaired |
| `GAME-SDK` WP103, `930c39fd6` | `input_trace_rules::the_camera_keeps_a_cut_until_the_first_submission_after_a_dropped_picture` reads 280 pixels where it asserts 320. Main failed at `ea706ce3b` | The case exists only with `multiplayer,dev`, and no merge runs a feature line's CPU cases |

None is a fault in a dependant, which is the risk the 16 December rule accepts. Each cost a failed check on
main, a planner's diagnosis and a repair work package (`RENDER-2D` WP11 and WP18, `GAME-SDK` WP117).
`RENDER-2D`'s design asked its builders to run the package's doc tests by hand before a merge, and the second
fault landed past that sentence.

**From WP51 a merge runs every build of the tests of the packages it tests.** One set of packages decides three
things: the fast CPU cases of the workspace build, as now, the doc tests and the feature lines.

- *The set is the one the tests step uses, unchanged.* The packages that own a changed file and the declared
  readers of one; the whole workspace for a path with no rule or a change that cannot be computed; and for a
  shared input whatever the tests step runs for it. A package that only depends on a touched package is not in
  the set, so its cases, doc tests and feature cases stay with `workspace-tests`.
- *Doc tests.* The `doc tests` step runs in `./dev check` whenever the set holds a package, for the packages of
  the set, each with the Cargo features the workspace build gives it and with GPU acquisition forbidden. An
  example then passes or fails in a merge as it does in `workspace-tests`. A doc test is not a Nextest case, so
  the ten-second stop and the retry do not apply to it, and the step's time is in the check's closing lines.
- *Feature cases.* For each feature line of the main-tier list whose package is in the set, the merge builds the
  line's test binaries that hold a CPU case the workspace build lacks, compares what they list with the
  inventory, and runs those cases, a process each, under the merge's ten-second stop and retry. A case the
  workspace build also holds runs once. A line with no such case builds nothing. The line's device cases stay
  with `./dev long-tests`, and an SDK setup case stays with `workspace-tests`, as for the workspace build.
- *The whole runs are unchanged.* `./dev check-all` runs every package's doc tests and every line's CPU cases
  whatever changed, and `./dev long-tests` every line's device cases.
- *The report.* `./dev selection` and the check's selection lines name the packages whose doc tests run and the
  feature lines whose CPU cases run. Where the set is empty the check says that neither ran and why, and the
  line that calls doc tests `main only` goes.

A failed doc test or feature case fails a merge's check and stops it as any failed step does (WP36). How the two
are placed beside the test build and the test run is the builder's.

**What it costs.** From the `workspace-tests` logs on main of 18 to 20 December, beside builders:

- The doc tests of the whole workspace took 15.5 s at least, 28.3 s at the median and 139.2 s at most over 60
  runs, the libraries' builds included. `thrum-engine`'s 1,470 examples are the only large set: compiled and
  run, they took 10 s at least, 13 s at the median and 50 s at most over 66 runs. Every other package's take
  about half a second.
- A feature line's build, over 31 runs each, of which the ones where nothing the line builds had changed took
  about a second:

| Feature line | CPU cases the workspace build lacks | Build, median | Build, nine runs in ten |
|---|---|---|---|
| `thrum-engine`, `multiplayer,dev` | 153 | 76 s | 183 s |
| `v1-game`, `draw-probe,creation-counters,thrum-render/creation-counters` | 1 | 41 s | 125 s |
| `thrum-asset-gpu`, `draw-probe` | 4 | 24 s | 66 s |
| `thrum-transport`, `native,conditioner` | 3 | 9 s | 18 s |

So a merge that touches `crates/thrum` gains about a minute and a half of work at the median, and less wall
time where the work overlaps the test run. A merge that touches a package with no feature line and a few examples gains about
a second, and one that touches no package gains nothing. These are the fast cases of the package under change,
each under the ten-second rule, so they are merge-tier tests by [the test tiers](../../../ORCHESTRATE.md#test-tiers),
and the long tests stay on main. The time is reported and never gated. Running every listed line, the game's
one-case line included, is an assumption in [the plan](PLAN.md).

**The risk left.** A change in one package that breaks a doc example or a feature case of a package that
depends on it still reaches main, and `workspace-tests` finds it within about four and a half hours. It is the
risk the selection already accepts for a dependant's ordinary cases.

WP51 changes no test case, example, manifest, feature line or line of the main-tier list. It does not narrow
`./dev check-all`, run a device case or take a GPU slot in a merge, or run a doc test with features other than
the workspace build's, which would give a merge a different verdict from main's. It waits for `RENDER-2D` WP18,
because until that repair lands the example of `TestScreen::lights` fails, and this step would fail every merge
that touches `crates/thrum`.

### Child programs in tests and macOS's first-run scan (WP52)

The lead's task of 22 December 2026: "Plan one small work package, ahead of `GATE-TIME`'s parked work, so that
tests which start child programs no longer wait on macOS's scan of new executables. It is failing merges: on the
morning of 22 December the merge checks that began at 04:12 and 04:50 CET each failed on tests stopped at 10 s,
and the one at 04:50 took 26 minutes."

**What was measured on this Mac (22 December 2026).** macOS (`syspolicyd`) scans each unseen executable inode
the first time it is executed directly (`execve`), one at a time across the whole machine:

- A newly written two-line script takes about 0.25 s to start alone and about 3.1 to 3.6 s when 12 start at
  once; its second run takes 0.01 s.
- A newly compiled Mach-O binary behaves the same (including a binary Cargo uplifts from `target/debug/deps/` to
  `target/debug/` with a new inode during `cargo test --no-run`).
- Started 12 at once: `/bin/sh <new script>` took 0.014 s (the kernel executes the already-scanned interpreter
  and opens the script as data), a symlink to an already-scanned file 0.017 s, a hard link 0.024 s, and a copy
  of an already-scanned file 1.7 s (a copy has a new inode and is scanned again).

`GAME-SDK` WP148 confirmed and fixed this cause for `thrum-cli`'s tests
(`.orchestrate/evidence/GAME-SDK/WP148/README.md`), and `LIGHT-BAKING` WP1 owns `thrum-lightbake`'s tests.

**What WP52 covers.** One small work package ahead of parked WP5, leaving `tools/thrum-cli/` to `GAME-SDK` WP148
and `crates/thrum-lightbake/` to `LIGHT-BAKING` WP1:

1. **`tools/xtask`'s `retrace::tests`, `since_pass::tests` and `check_schedule::tests` — confirm the cause
   before fixing.** In the 22 December merge checks (`811516c2` at 04:12 CET and `105d23b6` / `d259c4f0` around
   04:50 CET), cases in these three modules were stopped at 10 s side by side (`check_schedule::tests::first_failure_*`
   ran 10.2–11.0 s side by side and 0.16–0.39 s alone; `retrace::tests` and `since_pass::tests` ran 5.4–9.9 s
   even idle and 10.0–27.0 s under load). Because macOS's first-run executable scan is a suspected cause for
   them rather than a proven one — neither `retrace::tests` nor `since_pass::tests` writes an executable script,
   while single cases spawn hundreds of sequential `git` child processes across repeated `Scratch::new`
   repositories and `CleanTree::read` checks, and `check_schedule::tests` starts first on a newly linked `xtask`
   binary and sweeps all processes with `ps -A` — the builder measures and confirms what actually delays each of
   the three before editing them, separating first-run scan waits (on `xtask` itself or machine-wide backlog)
   from per-case child-process volume or process-table waits. The builder fixes the confirmed cause(s) so every
   case of all three modules finishes under 5 s side by side on this Mac even while 12 fresh executables start
   concurrently, keeping every case and every proved behaviour of WP36.1 `(1)`–`(7)`, WP40.1 `(1)`–`(10)` and
   WP42.1 `(1)`–`(8)`. Raising time limits, adding `.config/nextest.toml` exemptions or retrying is not a fix.
2. **Workspace tests that write or copy an executable and run it directly.** In `./dev check` (where
   `Step::ScriptSuites` runs alongside `Step::WorkspaceTests`) and `./dev check-all`, nine Python suites write
   or copy fresh executable files into temporary directories and execute them directly, feeding dozens of new
   inodes per run into macOS's serialized scan queue:
   - `scripts/test_apple_tile_matrix_selection.py` (`root / 'engine'`),
   - `scripts/test_background_launch.py` (`_lease_build_rig`'s `toolchain/rustc` and `toolchain/cargo` and its
     per-case `cargo` overrides),
   - `scripts/test_capture_unjudged.py` (`CaptureExit.setUp`'s `self.root / 'engine'`, written per test method),
   - `scripts/test_gpu_tests_schedule.py` (`test_incident_drill`'s `repo / 'dev'`),
   - `scripts/test_merge_verify.py` (`setUp`'s and `check_cargo_debug_inheritance`'s `self.root / 'dev'`),
   - `scripts/test_module_build_cache.py` (`Fixture`'s copied `repo / 'dev'` and `running_from`'s copied
     `folder / 'hold'`),
   - `scripts/test_repo_check.py` (`DevLauncher`'s `tools / 'rustup'`),
   - `scripts/test_session_match.py` (`GameSelection`'s written and rewritten `directory / 'game-match'`), and
   - `scripts/test_verification_admission.py` (`program`'s `self.root / 'dev'` and
     `test_queued_env_runner_binds_utility_not_its_arguments`'s direct execution of `target/local-runner`).

   WP52 converts all nine, together with any other test in `crates/`, `examples/`, `tools/` or `scripts/`
   outside `tools/thrum-cli/` and `crates/thrum-lightbake/` that writes or copies an executable to run directly
   (such as `examples/match-proof/tests/simulator-lifecycle/check_outer.py`'s copied `shims`), to pass newly
   written scripts as arguments to an already-scanned interpreter (`/bin/sh`, `bash`, `python3`) or to symlink
   or hard-link directly executed paths to a tracked executable script or an executable built/warmed once before
   the cases run, parameterized through environment variables or non-executable files. Any shared script added
   under `scripts/` is imported or named by a live suite so `script-caller` and `tools/xtask/src/selection/suites.rs`
   see it (or declared in `suites.rs` if kept under `tests/fixtures/gate-time/`). In
   `test_verification_admission.py`'s `test_queued_env_runner_binds_utility_not_its_arguments`,
   `target/local-runner` stays executable on disk so `verification_admission.py`'s `shutil.which` lookup still
   hashes it, while the fixture's `dev` runs `/bin/sh ./target/local-runner` (or reads it) instead of executing
   the rewritten inode directly.
3. **Short rule in `thrum-engineering`.** Add one bullet under `**Writing a test.**` in
   `.agents/skills/thrum-engineering/SKILL.md` linking to a new `#starting-child-programs` entry in
   `.agents/skills/thrum-engineering/references/patterns.md` (keeping all five existing anchors intact) so new
   tests do not write or copy per-test executables to run directly and warm Cargo-built binaries once in Nextest
   setup when parallel cases launch them.

## Interfaces

| Interface | For |
|---|---|
| A long test: marked `#[ignore]` with a reason that starts `long:`, in a binary the main-tier list names; the main-branch check `long-tests` runs it | Any module with a test that takes over about ten seconds and cannot be made fast. Its builder adds the binary to the list, with the fault the test leaves unguarded before a merge |
| The main-tier list, `.config/long-tests.txt`: each long-test binary with its package and build, and each package with tests behind a Cargo feature, with those features, whole or by test binary. The docs check fails a test file or target that names a feature the list does not cover | Any module that adds a long test, or a test behind a Cargo feature in a package the list does not cover whole |
| From WP28 the device-case inventory feeds the count guard. From WP29 `./dev gpu-tests` selects device cases for main and builders. WP32 uses the same inventory for the CPU-only merge | Builders, verification, the lead and the module receiving a failing GPU case |
| A case cut, from WP50: a long device case replaced by several that each fit one GPU hold. [Its record in the cut list](#the-cases-of-a-cut-count-as-one-device-case-wp50) makes the count guard count those cases once. The record names a done-when item with an `ask` that compares the cases with the case they replaced | Any module whose long device case outlasts a hold. Its planner writes the item, and its builder adds the record and raises `main-tier`'s version in the same landing |
| The merge selection: `./dev check` runs the tests of the packages a change can reach, by Cargo's graph and the path rules and declared edges of mechanism 4, and from WP24 the script suites whose inputs the change touches; `./dev check-all` runs the whole workspace and every script suite in its tier (CPU from WP29) | Every builder. A module that adds a folder outside a package gets the whole workspace on every change there until it adds a path rule. A module that adds a test reading another package's files or the root `tests/fixtures/` at run time declares the edge in the same landing. A module that adds a script suite reading a path outside `scripts/`, or reaching a script by a name its source does not spell, declares that input in the same landing |
| The runner runs each case in its own Nextest process, side by side across binaries. A merge stops a case after ten seconds and retries it once alone. On the Mac the retry gets thirty seconds of wall time and passes if its assertions pass and its user and system processor time stays within ten seconds per declared thread (one by default), including processes the case started and waited for. The runner stops the case and its process group at the wall deadline. Load and overlap are reported as observations. Off the Mac, the merge retry has a ten-second wall limit. `./dev check-all` uses a thirty-second serial retry with the main-branch verdict rule. `./dev long-tests` runs feature tests in their own processes under the 120-second `main-tier` hang guard | Every module that writes a test. A case relies on no other case of its binary having run or sharing its statics. Declare a many-thread case and any device group in `.config/nextest.toml` in the same landing |
| Two rules for a test written or changed from 21 November 2026, which [the test tiers](../../../ORCHESTRATE.md#test-tiers) state: it uses the smallest world that shows its behaviour, and it tests logic without a device, leaving a GPU test only what a device alone can show | Every module that writes a test, and every planner and reviewer |
| The guard rules, from WP12: `limit-exempt`, `main-tier` and `test-binary`, each a count that can only fall. `main-tier` rises only through its version, in a landing that a done-when item asks for. `test-binary` counts the lines of `.config/unplanned-test-binaries.txt`, and fails a test target that is neither on that list nor named by a plan | Every builder: no new exemption from the limit, no main-tier test without an item that asks for it, and a new test in a test file that exists. A landing in any module that deletes, renames or folds a target on that list takes its line off the list, whatever files the module's plan gives it. Every planner: an item that adds a main-tier test says what only it can show; a binary a builder is to create is named by an item's check; and the last check naming a binary that exists is not dropped |
| The check's closing lines, from WP8 and WP12: the time of each step, the ten slowest tests, the summed time of the tests and of the GPU tests. Reports, never a gate | The lead and every builder, and WP5's record |
| The orchestrate test command, from WP15: `THRUM_MERGE_VERIFY=1 ./dev check`, with a bounded local Cargo cache for equivalent committed inputs and the ordinary check verdict in the caller's worktree otherwise. Pre-M15 launchers run their ordinary `./dev check`. | Orchestrate singleton and batch verification, builder checks, broken-main diagnosis, `REPO-RULES`, the lead who manages free disk, and WP5's record |
| One test binary a package, from WP11: a test file under a package's `tests/` folder is a module of the package's `it` target, and runs as `cargo test -p <package> --test it <file>::`. The repository guards fail a file there that no target compiles. A file is a target of its own only while something [mechanism 10](#one-test-binary-a-package) lists holds it | Every module that adds a test file, and every planner who writes a check that runs one |
| The check's thread width, from WP35: `./dev check` runs each test with Rayon's default pool one thread wide on both passes ([design](#thread-pools-and-retries-when-the-mac-has-more-work-than-processors)) | Every module with a test that uses a thread pool: one that proves a many-thread route asks for its width itself and declares that weight |
| The module build cache: in a builder's turn the checkout's `target` is a link to the module's folder under the settings' `Build output:` root. One checkout owns it at a time, workspace-package output never passes between checkouts, and the cap and idle removal bound it. Only the build-cache helper reads `ORCHESTRATE_BUILD_OUTPUT` ([design](#module-build-cache-for-builder-checkouts)) | Every builder, and any module whose tool builds under `target/`. A tool builds under its checkout's `target/` and never under the variable. A tool that needs a real directory at `target`, or resolves the link and walks out of it, is repaired by its owner. The lead sets the settings line and may delete a module's folder while that module has no builder |
| A step's inputs, from WP38 and WP48: a guard step of `./dev check` runs its check when the change touches what it reads (within the Cargo features it enables, from WP48), while guard refusal controls (`sim2d_profile.py controls`, `sdk_surface.py controls`) run on main in `./dev check-all` ([design](#profile-controls-move-to-main-and-selection-stops-at-what-compiles-wp48)) | The module that owns a guard or a script suite. The landing that gives one a new read outside what the selection derives declares it where the selection keeps its rules. `./dev selection` prints the steps a change runs |
| The three verdicts of a main-branch check, from WP37: exit 0, exit 1 and exit 75 for a case stopped twice on a busy Mac, an unavailable device or a slot not granted ([design](#a-main-branch-check-tells-load-from-a-fault-wp37)) | The lead, who follows up a run that stays unjudged, and the module that receives a failing case: a failure on main is an assertion, a runner error or a case that is slow on a quiet Mac |
| The pass record, from WP39: one entry for each command that exited 0 on a clean committed tree. `./dev check` on a checkout equal to main, and the three main-branch commands from WP40, judge only what differs from their nearest passing ancestor. From WP40 a run of those three that exits 1 leaves a failure record, and a run on that commit or an ancestor of it really runs, whatever the pass record holds ([design](#the-pass-record-and-a-checkout-that-equals-main-wp39)) | Every builder, the script's runs of the test command on main, and the lead, who may delete the store: every command then runs whole once |
| The GPU slot of a main-branch check, from WP41: `./dev gpu-tests` and `./dev long-tests` take `gpu` themselves around device execution, and their settings lines name no lock. `long-tests` holds one slot for each device case of a listed binary and one for each feature line with a device case, and the script ends a hold at the settings' `Lock hold limit`, which leaves the run unjudged ([design](#a-gpu-slot-is-held-only-while-device-cases-run-wp41)) | The lead, who tunes the `gpu` capacity, and every builder waiting for a slot. Every module with a long device case: one that nears the hold limit under a shared slot is made shorter or cut into cases by a planned work package, as [WP50](#a-long-device-case-fits-inside-one-gpu-hold-wp50) does for the mixed-mesh flythrough |
| The merge retry's verdict, from WP43: a case stopped at ten seconds side by side runs again alone for up to thirty, and passes when its assertions pass and it used no more than ten seconds of processor time for each thread it declares ([design](#a-merges-retry-is-judged-on-the-tests-own-processor-time-wp43)). This replaces the WP13, WP17 and WP35 merge retry policy | Every module that writes a test. One that runs several threads declares them in `.config/nextest.toml`, or fails as slow when load sends it to the retry |
| The CPU tiers' reach, from WP44 and WP45: the merge lints the SDK's Chrome code and the AudioWorklet module, runs the `cpu` cases of a selected package's feature lines, and fails on a compiled case with no inventory row or a selected row with no compiled case ([design](#every-cpu-test-the-workspace-compiles-runs-in-a-cpu-tier-wp45)) | `GAME-SDK` and `AUDIO`, whose browser code must lint clean; every module that adds a test by a macro or renames a test module: its inventory rows move in the same landing |
| The inputs of a test, from WP46 and WP48: one function (`package_inputs`) that the merge selection and the GPU proof fingerprint share, crossing at most one `dev-dependency` hop and transitive normal/build dependencies ([design](#profile-controls-move-to-main-and-selection-stops-at-what-compiles-wp48)); a Markdown file inside a package selects the package; and `./dev check` fails on a path literal that leaves its package with no declared edge ([design](#a-change-to-data-selects-the-tests-that-read-it-wp46)) | Every module that adds a test reading another package's files, `docs/` or the root `tests/fixtures/`: the check now names the edge it must declare. A reviewer who relies on `--check-proof` |
| The builds of a touched package's tests, from WP51: for each package a merge runs fast CPU tests for, it also runs that package's doc tests and the CPU cases of its feature lines, and a dependant's stay with `workspace-tests`. This replaces the merge half of the WP45 row above and the doc-test cell of WP38's table ([design](#a-merge-runs-the-doc-tests-and-feature-cases-of-the-packages-it-tests-wp51)) | Every module that writes a doc example or a test behind a Cargo feature: a landing that touches the package runs them before it merges, so a doc example has to pass when run and not only compile. A planner no longer plans a hand run of a package's doc tests before a merge. An item's own check that runs a test behind a feature still has to name the feature |
| A held-out line, from WP47: a `not-run` line or a line that keeps a fast test in the long tier for a failure names an open work package as `owner=<MODULE>:WP<n>`, and the docs check fails it otherwise ([design](#a-test-held-out-of-its-tier-names-the-work-that-returns-it-wp47)) | Every planner, who writes that work package before the line can land, with an item that removes the line; every builder, who can no longer move a failing test out of the merge tier alone |
| The merge Windows type-check, from WP49: on macOS, when `Part::Compile` is selected, `./dev check` runs `cargo check --locked --offline --workspace --all-targets --target x86_64-pc-windows-msvc` (warnings allowed) with stable C/C++ and `bindgen` shims outside the checkout; four-hourly `cross-target` keeps Linux and the four warnings-denied shipped/iPhone Clippy configurations ([design](#a-non-apple-type-check-runs-before-a-merge-that-compiles-rust-wp49)) | Every module that edits `Cargo.toml` target dependencies, platform `cfg` gates or un-gated tests and examples: an Apple-only or Unix-only symbol in un-gated code now fails `./dev check` before merge |
| Child programs in tests, from WP52: a test passes a newly written script to an already-scanned interpreter (`/bin/sh`, `bash`, `python3`) or symlinks / hard-links any directly executed path to a tracked executable script or a binary built/warmed once before cases run, and warms Cargo-built binaries once in Nextest setup when parallel cases launch them ([design](#child-programs-in-tests-and-macoss-first-run-scan-wp52)) | Every module that writes a test starting a child program: never write or copy a fresh executable file per test to execute directly |

## Whose code this is built in

Every file belongs to another module, as with [track 4](../ARCHITECTURE.md#seam-rulings-for-track-4): `WATERS`'
water scene and shore tests, `SHOWCASE`'s exit scene test, `CULLING`'s field flythroughs, `CLOUDS`' conformance
tests, `ATMOSPHERE`'s reference tests, `SCENE-VIEWS`' pool and scene-view tests, `CONTENT-LOOP`'s cooked tests,
`RIVERS`' and `SEA`'s model and conformance tests, and `REPO-RULES`' check command and repository guards.
WP52 also edits child-launching fixtures in Python suites owned by `APPLE-TILE`, `PLATFORM-RUNTIME-MAC`,
`T2-CAPTURE`, `REPO-RULES` and `SESSION`, none of which has an active builder, and adds one rule to
`TEST-SUPPORT`'s finished tests block in `thrum-engineering`, leaving `tools/thrum-cli/` to `GAME-SDK` WP148
and `crates/thrum-lightbake/` to `LIGHT-BAKING` WP1.
Ownership does not move. WP11 changes how every package's test files are built into binaries, and nothing a test
asserts. The Done items that name these tests keep their text, because
[a Done item's check is its record](../../../ORCHESTRATE.md#targets).

One change is to the engine and not to a test: the wait in `FrameHost::capture_pixels` (mechanism 8), in
`APPLE-TILE`'s frame host. The lead gave it to WP8 on 21 November, because it is about ten lines that change
nothing drawn or timed, no builder was at work in `thrum-render`'s runtime, and starting a finished module for it
would cost more. `APPLE-TILE`'s log records the hand-over, its design stays the authority for the frame host, and
the test belongs to it once landed. Any other engine fault a work package here finds is still a proposal to its
owner.

WP50 changes `CULLING`'s mixed-mesh field flythrough, as WP1 and WP2 changed the same files. The lead's task of
18 December allowed the work here because this module owns the test tiers, and every `CULLING` work package is
Done, so no builder is at work in those files. [`CULLING`'s design](../CULLING/DESIGN.md#the-oracle) stays the
authority for what the oracle compares and for [the field wait](../CULLING/DESIGN.md#waiting-for-a-field-frame-wp4),
and the test is `CULLING`'s once landed. In the game WP50 edits test files only. If the mixed-mesh field's
frame time turns out to be an engine cost, that is a proposal in the log for the module that owns the code.

## Files each work package touches

The lead confirms these against the builders at work before it starts a work package. A work package touches nothing
outside its row; a builder that finds it must writes the proposal in the log and ends `BLOCKED`. Four files are
everyone's: `.config/shape-baseline.json`, `.config/unplanned-test-binaries.txt`, `docs/design/maturity.json` and
`Cargo.lock`. Change them when your landing moves them, whatever your row says. The rows are in build order.

| Work package | Files | Waits for | Who else is near |
|---|---|---|---|
| WP1 | `examples/water/tests/floating_gpu.rs`; `examples/v1-game/tests/exit_scene.rs`; `examples/v1-game/tests/support/field_gpu.rs` and `field_occlusion_gpu.rs`; `crates/thrum-water-model/tests/shore_blend.rs`; the new command and the help text in `tools/xtask/src/main.rs` and its line in `dev`; the new `.config/long-tests.txt`; the listed-binary check in `scripts/repo_check.py` with its suite; the one settings line in `ORCHESTRATE.md` | Nothing. It merges first in wave 1 | No open item runs any of these tests. `DEAD-TOOLS` WP1 and WP2 edit other arms of `tools/xtask/src/main.rs` and the same help text. `scripts/repo_check.py` is imported by a pinned comparison file: it keeps its name and what that file uses. The check keeps a checkout and a release build of its own, so the lead checks free disk first: builders stall below about 16 GiB |
| WP6 | The lint step and the long-test command in `tools/xtask/src/main.rs`; `.config/long-tests.txt`; the feature check in `scripts/repo_check.py`, which already tells a test file from production code, with its suite; the timeout of the settings line | Nothing | `DEAD-CODE` WP2 and WP6 and `TEST-SUPPORT` WP3 wait for it. `DEAD-TOOLS` WP1 edits the script-suite step of the same `main.rs` |
| WP8 | The check command in `tools/xtask/src/` (how it runs tests and the draw-probe pass, the step times, the cargo-nextest version it asks for) and its tests; the new `.config/nextest.toml`; the `[profile]` tables of the root `Cargo.toml`; the install step of `.github/workflows/ci.yml`; the line of `CONTRIBUTING.md` that says what `./dev check` needs installed. Where a test fails only because it now has a process to itself, that test file. The wait in `FrameHost::capture_pixels`, in `crates/thrum-render/src/runtime.rs`, and its test under `crates/thrum-render/src/runtime/tests/`: no other line of the engine's source | Nothing | `REVIEW-RENDER` and `HOST` build in `thrum-render`'s runtime too, so the lead starts neither beside this. `DEAD-TOOLS` WP2 edits the `baseline-inventory` command and the help text of the same `main.rs`, and other rows of `CONTRIBUTING.md`. `DEAD-CODE` WP5 edits the workspace list of the root `Cargo.toml`, a different table. A changed test profile rebuilds the test artifacts of every worktree once, so the lead checks free disk first. `TEST-SUPPORT`'s design says `GATE-TIME` WP5 narrows the draw-probe pass: that is this work package now, in the check command only |
| WP7 | The check command in `tools/xtask/src/` (the selection with its path rules and declared edges, `check-all`) and its tests; one settings line in `ORCHESTRATE.md` | Nothing | `DEAD-TOOLS` WP2 edits the `baseline-inventory` command and the help text of the same `main.rs`. The main-branch check keeps a fourth checkout with a debug build of the whole workspace, 8 to 16 GiB in the checkouts that hold one today, so the lead checks free disk first |
| WP2 | `crates/thrum-water/tests/query_gpu.rs`, `swash_gpu.rs` and `crates/thrum-water/Cargo.toml`; the four conformance files, `support.rs` and `Cargo.toml` of `crates/thrum-clouds/tests`; `examples/v1-game/tests/support/field_gpu.rs` and `field_occlusion_gpu.rs`, `examples/v1-game/tests/clouds_display_time_gpu.rs`, and the `[[test]]` tables of `examples/v1-game/Cargo.toml`; `.config/long-tests.txt`; the names of deleted tests in `.config/nextest.toml`; `crates/thrum-render/src/atmosphere/gpu/tests.rs` and `tests/reference*` | `TEST-SUPPORT` WP2, which rewrote these test files | `CLOUDS` builds in `thrum-clouds`. No open item names any of these test binaries. `DEAD-TOOLS` WP2 edits the `[[bench]]` tables of the same `Cargo.toml`, and its WP3 edits `atmosphere/gpu/tests/aerial_ground.rs`, which `atmosphere/gpu/tests.rs` declares |
| WP10 | No tracked file but this module's log and done-when file: the record and its script are this work package's evidence. It reads, and changes nothing in, the builders' transcripts under `~/.claude/projects/` and `~/.codex/sessions/` and the orchestrate script's logs under `.git/orchestrate` | Nothing | It can run beside any work package |
| WP12 | The three rules in `scripts/shape_matchers.py` and `scripts/shape_rules.py`, with their fixtures in `scripts/test_shape_rules.py`; the new list `.config/unplanned-test-binaries.txt`, with a path rule in the selection if it needs one to select no Rust test; `scripts/repo_check.py` only where the limit's own value is checked; the rules' sentences in the Tests section of the engineering patterns; the closing lines of the check command in `tools/xtask/src/` and its tests. It changes no test, no manifest, and neither the exempt list nor the main-tier list: the counts enter as they stand | `TEST-SUPPORT` WP6, whose pattern entries the messages link to | `TEST-SUPPORT` WP3 edits the exemptions of `test-readback` in `scripts/shape_matchers.py`: whichever lands second rebases. Both rule scripts are imported through a pinned comparison file, so each keeps its name and what that file uses. Every landing that lowers a count rewrites `.config/shape-baseline.json`, and from this work package a module that deletes a test file, a long test or an exempt name does too |
| WP9 | The test files that hold a test on the exempt list outside `examples/water`, or one that [the table](#every-test-over-about-ten-seconds) names as over ten seconds in the check, with the support files those tests use. By the planner's measurement: `lent_products_gpu.rs`, `cooked_rows_gpu.rs`, `cooked_assets_gpu.rs` and `frame_alloc.rs` under `examples/v1-game/tests`; `report.rs` under `crates/thrum-river-model/tests`; `shore_basin.rs` and `shore_island.rs` under `crates/thrum-water-model/tests`; `forward_cache_gpu.rs`, `portable_limits_gpu.rs`, `frames_gpu.rs` and `ambient_gpu.rs` under `crates/thrum-sea/tests`. Also `.config/nextest.toml` and `.config/long-tests.txt` | Nothing | Open items run four of these binaries by name and need them to keep passing: `DEAD-CODE` WP5.2 (`cooked_rows_gpu`), `HOST` WP3.2 and `REVIEW-RENDER` WP5.1 (`frame_alloc`), `TEST-SUPPORT` WP4.2 (`cooked_assets_gpu`). `DEAD-CODE` WP5 edits `cooked_rows_gpu.rs` and `TEST-SUPPORT` WP4 `cooked_assets_gpu.rs`. `TEST-SUPPORT` WP3 converts the test files of every crate under `crates/`, so the lead does not run it beside this where it can choose |
| WP13 | The check command in `tools/xtask/src/` (the second run of a stopped test, the closing lines, the help text) and its tests; the default limit in `.config/nextest.toml`, and a group or a heavy count there for a test the record finds stopped in every run; the limit's value in the rule `limit-exempt` | Nothing | `.config/nextest.toml` is a shared input, so this landing's own check runs the whole workspace. WP11 writes the same file's filters again, after it |
| WP11 | The `[[test]]` tables, the `autotests` line and the `test` keys of each workspace package's manifest; one new root file in each package's `tests/` folder; in each test file it folds, the lines that declare or import shared helpers, and a test's own name where the test starts itself again by name; the root file of a folder-style target, where it has to be renamed to stay a module; `.config/nextest.toml` and `.config/long-tests.txt`, for the names that moved; the lines of `.config/unplanned-test-binaries.txt` for the targets it folds; the new guard in the repository guards under `scripts/`, with its suite; the check command in `tools/xtask/src/` only where it names a test binary | Nothing | The widest set in this module. Every module that adds a test adds a file or a `[[test]]` table in these folders and manifests, so the lead starts it when few builders are in test files, and whichever lands second rebases. `TEST-SUPPORT` WP3 converts the test files of every crate and WP4 edits the cooked tests: the lead does not run either beside this where it can choose. `REVIEW-RENDER` and `HOST` build in the renderer's tests, and `DEAD-CODE` WP5 edits `cooked_rows_gpu.rs`. The binaries this module's own open items name stay targets of their own: `foam_scene_gpu` (WP3.1), `pool_gpu` (WP4.1) and `scene_view_absent_gpu` (WP4.4). A changed set of test targets links every worktree's tests again once, so the lead checks free disk first |
| WP3 | `examples/water/tests/foam_scene_gpu.rs`, `wake_scene_gpu.rs` and any other test file of the water scene that holds a test on the exempt list; the child's arguments in `examples/water/tests/support/island.rs`; `.config/long-tests.txt` and `.config/nextest.toml` | `WATERS` WP7, whose open items run the foam test for its ten minutes and which is building in these files | `PUDDLES` WP5.4 runs the foam scene's binary and WP3.2 `stage_gpu`, and each needs only that the binary passes. `stage_gpu`, `inland_floating_gpu` and `bodies_gpu` also start a child through `island.rs`, each with a test that is not ignored, so running ignored tests in the child changes nothing for them |
| WP4 | `examples/mirror/tests/pool_gpu/` and the result parsing of `scripts/check_mirror_browser.mjs`; `crates/thrum-asset-gpu/src/draw/tests.rs`; `crates/thrum-render/tests/scene_view_absent_gpu.rs` and `tests/pre_record_source/` | `REVIEW-RENDER` WP2, which is extending `pre_record_source` | `CLOUDS` and `RAY-TRACING` edit `thrum-asset-gpu`'s `draw.rs`, not its tests |
| WP14 | The check runner, its tests and help in `tools/xtask/src/`, `.config/nextest.toml`, and the corresponding timeout text in `ORCHESTRATE.md` and `CONTRIBUTING.md`. Load evidence in the working folder | The landed WP13 runner | `REPO-RULES` owns the check command outside the test runner. WP5 uses the contributor guide's merge timing |
| WP15 | `dev` and its merge-verification helper and tests under `scripts/`, the check entry point and selection inputs in `tools/xtask/src/` if needed, the test-command line in `ORCHESTRATE.md`, the cache operation notes in `CONTRIBUTING.md`, and the test-profile debug-info setting in `Cargo.toml` only if the paired proof needs it | The landed WP14 check runner | `REPO-RULES` owns the check command. Its guards and callers keep their contracts. The lead coordinates the test-command cutover and verifier cleanup |
| WP17 | Merge test runner, its help and tests in `tools/xtask/src/`, retry profile comments in `.config/nextest.toml`, timeout guidance in `ORCHESTRATE.md` and `CONTRIBUTING.md`, and qualification records in the working folder | The landed WP14 retry policy | Built before WP16, whose saved changes touch the same runner and profile file. The configured merge command and cache fallback both use the ordinary runner |
| WP16 | The long-test command, its help text and its tests in `tools/xtask/src/`; the new profile and the comments that say which command runs what in `.config/nextest.toml`; the `./dev long-tests` row of the commands table in `CONTRIBUTING.md`. No test file | Nothing | `.config/nextest.toml` is a shared input, so this landing's own check runs the whole workspace. `REPO-RULES` owns the check command outside the test runner. WP5 edits the same table of `CONTRIBUTING.md`, after it |
| WP18 | Configured launcher and its Python fixture suite, a repository-owned retention/ledger reader and window evidence in the shared working folder | WP17 and WP16 landed | The WP5 collector and reviewer read the archive; orchestrate remains the wall-time authority |
| WP19 | Merge cache helper and its tests, verification build profile and cache guidance in the contributor guide | WP18 | Shares the WP15 lease, measured retention cap and disk floor across singleton and batch checks |
| WP20 | Check-step scheduling and its tests in xtask, plus verification-owned build/scratch setup | WP19 | Script suites and profile/lint guards retain their owners and candidate inputs |
| WP21 | Test concurrency in the xtask runner, its fixtures and runner guidance | WP20 | Shares this Mac with main checks and builders; existing test groups and timeout verdicts still apply |
| WP22 | Water test support and its existing test targets in `examples/water/tests/`, the configured merge launcher for caller cutover, the WP18 collector, window reader and their tests under `scripts/`, and qualification and cutover records in the working folder | WP21 | Water scene tests use the shared helper. RIVERS owns product preparation, keys and runtime store selection |
| WP23 | First-pass supervision, exact serial retry handling and their tests under `tools/xtask/src/`, plus focused Mac records in the working folder | WP22 | The runner owns execution and verdicts. The water tests supply the incident cases |
| WP24 | The selection and the script-suite step of the check in `tools/xtask/src/`, with their tests and the `selection` help line; in the test tiers of `ORCHESTRATE.md`, the Merge row, the sentence that lists which work package each part binds from, and the bullets *The merge tier is targeted*, *A shared input selects everything* and *The risk the selection accepts*; in `CONTRIBUTING.md`, the `./dev check` row of the tiers table, the paragraph **What `./dev check` runs** and the sentences of **How it selects** about script suites; the replay record in the working folder | WP23 | `tools/xtask` is a shared input, so this landing's own check runs the whole workspace. The script suites and `tests/fixtures/` belong to their modules: this work package reads them and edits none. `REPO-RULES` owns the check command outside the selection and the test runner. WP5's unmerged guide at `16c167f35f50` edits the same row of `CONTRIBUTING.md` and rebases over this landing |
| WP25 | `scripts/merge_verify.py`, `scripts/merge_check_archive.py` and `scripts/verify_merge_window.py` with their suites, the cache's size and location, and the Mac records and `WP5/post-WP25/activation.json` in the working folder | WP24 | The retained cache grows from 8 GiB to about what one whole-workspace check builds, 14 GB in the frozen window, so the lead checks free disk first. Checkouts that predate the landing keep the earlier launcher until they rebase. The running collector must pin the new window at this landing's push |
| WP26 | The merge test runner, scheduling, reports and tests in `tools/xtask/src/`, merge-first weights in `.config/nextest.toml` if needed, and the WP18 collector, reader and window tests in `scripts/` | WP25 | The configured command, package selection, whole-workspace build and main checks retain their contracts. The collector records the enabling push |
| WP28 | Device case inventory and tier metadata in `.config/`, discovery and its fixtures in the repository guard/xtask selection code, shape rule and ratchet tests | WP26 | Read harnesses across the workspace. WP27 keeps its launcher, lease code and qualification inputs |
| WP27 | Mac admission in `dev`, the admission, merge-cache and archive helpers and their tests in `scripts/`, checkout lease propagation in the xtask test supervisor, and the admission paragraph in `CONTRIBUTING.md` | WP26 | The hourly and merge entry points exercise the existing WP15 cache and WP21 test capacity |
| WP29 | Device runner and selection in `dev`, xtask and Nextest configuration, scheduling entry and incident instructions in `ORCHESTRATE.md`, local scheduler fixtures | WP28 and WP27 | The lead operates the existing main-check scheduler. Use repository-side dispatch across the activation boundary |
| WP30 | Shared-crate path and case selection in the device runner, its selection fixtures and builder instructions in `CONTRIBUTING.md` and the engineering test block | WP29 | Use the shared render and GPU crates and device inputs listed above, with their owners' assertions |
| WP31 | `crates/thrum-render/tests/extract.rs`, `wgsl_records.rs` beside it, their existing test support, and affected test-selection edges in xtask | WP30 | Exercise C02/C07 and the renderer's host/shader ABI through existing APIs |
| WP32 | `dev`, xtask check scheduling, admission, selection and reports, their verification fixtures, test-kit device admission, check/guard scripts and their selectors, the WP18 collector and window tests, and the proof rules and contributor guide | WP31 | WP27 checkout and capacity rules apply. Change device-running script dispatch at the tier boundary |
| WP33 | Tier metadata, affected case annotations and main-tier list, local reproducers and fixtures, merge archive/window reader and tests, incident and measurement records in the evidence folder | WP32 | The lead assigns repair packages to the owning modules |
| WP35 | The check's test runner, its retry policy, reports, help and tests in `tools/xtask/src/`; the retry and weight comments and weights in `.config/nextest.toml`; the timeout guidance in `ORCHESTRATE.md` and `CONTRIBUTING.md`; a test's own pool width in `thrum-cook`, `thrum-core`, `thrum-river-model`, `match-proof` or `v1-game` where it relied on the default; the replay record in the working folder | Nothing; built before WP34 | `.config/nextest.toml` is a shared input, so this landing's own check runs the whole workspace. A test keeps its assertions: only the width it asks for changes. `RIVERS`, `GAME-SDK` and `COOK` builders see no change to their crates' code |
| WP34 | `dev` and a new build-cache helper with its suite under `scripts/`, the named command and help text in `tools/xtask/src/` if it is given there, the ignore rule for the link in `.gitignore`, the `Build output:` line in `ORCHESTRATE.md`, the build-products paragraph of `CONTRIBUTING.md`, `MATCH-HOSTING`'s `scripts/match_hosting_linux.py` where it chooses its Mac build folder, and any tool that fails through the link, where it resolves the path | Nothing. It is first in the queue | `dev` and `tools/xtask` are shared inputs, so this landing's own check runs the whole workspace. Merge verification, the main-branch checks and `scripts/merge_verify.py` keep their target directories and admission rules. The lead fast-forwards the main checkout after the settings line lands, and removes old worktrees' plain `target/` folders as before |
| WP36 | The step schedule of the check and how it stops its children, with their tests, in `tools/xtask/src/`; the merge attribute for `.config/device-tests.tsv` in `.gitattributes`, and the inventory guard and its suite under `scripts/` only where the order of lines is checked; the fail-fast sentence in `CONTRIBUTING.md` | `PLATFORM-RUNTIME-MAC` WP9 | `tools/xtask` is a shared input, so this landing's own check runs the whole workspace, as does each of WP37 to WP42. `REPO-RULES` owns the check command outside the schedule and the runner. Every module adds lines to the inventory |
| WP37 | The device runner, the long-test command, the workspace rerun and their tests in `tools/xtask/src/`; the `gpu-tests`, `main-tier` and `workspace-rerun` profiles and their comments in `.config/nextest.toml`; the incident paragraphs of the test tiers in `ORCHESTRATE.md` and the matching rows of `CONTRIBUTING.md`; the replay record in the working folder | WP36 | The device cases are their modules'. No case changes. `CLOUDS` and `WATERS` own the cases the replay runs |
| WP38 | The selection and the step dispatch of the check in `tools/xtask/src/`, with their tests and the `selection` output; the declared inputs of suites and guards there; in `ORCHESTRATE.md`, the Merge row and the bullets *The merge tier is targeted* and *A shared input selects everything*; the matching paragraphs of `CONTRIBUTING.md`; the audit and the timing record in the working folder | WP37 | The guards and the thirty suites belong to their modules: this work package reads them and edits none. `SIM-2D` owns the 2D profile guard, `GAME-SDK` the SDK guards |
| WP43 | The serial retry and its report in `tools/xtask/src/` (`merge_retry.rs`, the closing lines), with tests; `threads-required` entries in `.config/nextest.toml` for the cases WP43.2 finds; the bullet *The limit on one test* in `ORCHESTRATE.md`, the matching paragraph of `CONTRIBUTING.md` and the runner row of this design | WP38 | Every module with a test that runs more than one thread: its declaration may be added here |
| WP44 | The wasm lint step in `tools/xtask/src/main.rs` and its help text; the lint fixes it needs in `crates/thrum/src/` (`game/play/hosted.rs`, `game/play/web.rs`, `save.rs`, `save/browser.rs`, `player.rs` on 13 December) and any in `crates/thrum-audio/src/` | WP43 | `GAME-SDK` and `AUDIO` own those files and have no builder in them. `TEST-SUPPORT` WP9 clears iPhone lint warnings in `hosted.rs` too: the second to land rebases |
| WP45 | The CPU case selection, the feature-line build and the listing step in `tools/xtask/src/`, with tests; the long-test command where it stops running `cpu` cases; `scripts/device_tests.py` and its suite only where the guard's messages point to the new comparison; `.config/device-tests.tsv` rows the comparison finds stale or missing; the bullet *A test behind a Cargo feature* in `ORCHESTRATE.md` and the matching text of `CONTRIBUTING.md` | WP44 | `GAME-SDK`, whose `multiplayer,dev` tests now run in its merges |
| WP46 | The path rules, the declared edges, the inputs function and the new guard in `tools/xtask/src/selection.rs` and beside it; the proof fingerprint in `tools/xtask/src/device_tests/proof.rs`; their tests; the bullets *The merge tier is targeted* and *The risk the selection accepts* in `ORCHESTRATE.md`, the matching paragraphs of `CONTRIBUTING.md`, and the line of the engineering skill that names `--check-proof` | WP45 | WP38 edited the same selection: build on what it landed. Every module with a test that reads another package's files or root test data: its edge may be added here |
| WP48 | Guard control dispatch, shape-suite deduplication, one-hop `dev-dependency` graph reach, feature-scoped guard and suite package inputs, and `.config/` reader rules in `tools/xtask/src/` (`main.rs`, `selection.rs`, `selection/steps.rs`, `selection/steps/tests.rs`, `selection/suites.rs`, `device_tests/proof.rs`) with tests; removal of `PROFILE_CONTROLS` retention in `scripts/merge_verify.py` and its tests in `scripts/test_merge_verify.py`; the step-selection, shared-input and risk paragraphs of `ORCHESTRATE.md` and `CONTRIBUTING.md`; the before-and-after merge-check timing record in the working folder | WP46 | Placed ahead of WP47 and WP39 to WP42 so merge checks shrink without interrupting WP46's active builder. `SIM-2D` owns `scripts/sim2d_profile.py` and `GAME-SDK` owns `scripts/sdk_surface.py` and `scripts/test_game_rules.py`: this work package edits none of those scripts |
| WP49 | `Step::CheckWindows` (`type-check, windows`), macOS `Part::Compile` dispatch and stable cross-target shim setup in `tools/xtask/src/` (`main.rs`, `check_schedule.rs`, `selection/steps.rs`) with tests; shared stable shim directory in `scripts/check_cross_target.sh`; `target/x86_64-pc-windows-msvc` cap eviction in `scripts/merge_verify.py` and `scripts/test_merge_verify.py`; `x86_64-pc-windows-msvc` target installation in `.github/workflows/ci.yml` and `CONTRIBUTING.md`; the Merge, Main and `cross-target` descriptions in `ORCHESTRATE.md` and `CONTRIBUTING.md`; the warm timing and negative-control record in the working folder | WP48, `ATMOSPHERE` WP29 and `APPLE-PRESENTATION` WP30 | Placed after WP48 so WP46 and WP48 land while `ATMOSPHERE` WP29 and `APPLE-PRESENTATION` WP30 repair `main`, and ahead of WP47 and WP39 to WP42. `TEST-SUPPORT` owns `scripts/check_cross_target.sh` and has no active builder; `--list` and all six configurations stay intact |
| WP47 | The main-tier list check in `scripts/repo_check.py` with its suite; the header comments and the held-out lines of `.config/long-tests.txt`; the 7 December rule in `ORCHESTRATE.md` and the long-test paragraph of `CONTRIBUTING.md` | WP49 | `MESH-SHADING` WP4 and `MATCH-HOSTING` WP8 each delete a line of the same file |
| WP39 | The pass record and the change of a checkout equal to main in `tools/xtask/src/`, with their tests; `scripts/merge_verify.py` and its suite only where the launcher must hand the record's place to the check; in `ORCHESTRATE.md`, the bullet *The risk the selection accepts*; the matching paragraph of `CONTRIBUTING.md` | WP47 | The script's own reuse of a merge's pass is unchanged. Merge verification, batches and the main-branch checks each run in a checkout of their own and share the one store |
| WP40 | The three main-branch commands' use of the pass record, and the failure record, in `tools/xtask/src/`, with tests; `scripts/test_gpu_tests_schedule.py`; the `workspace-tests` line, the Main row and the `gpu-tests` incident paragraph in `ORCHESTRATE.md`; the cadence cells of `CONTRIBUTING.md` | WP39 | The lead fast-forwards the main checkout after the settings line lands, because the scheduler reads it there |
| WP50 | `examples/v1-game/tests/support/field_occlusion_gpu.rs`, `field_fly.rs` and `field_fly/`; the rows of `.config/device-tests.tsv` for that binary; the fault written beside the binary's line in `.config/long-tests.txt`; the `main-tier` rule's version in `scripts/shape_matchers.py` when a case is added; the count of a recorded cut in `scripts/device_tests.py`, the new cut list under `.config/` with the header comment of `.config/device-tests.tsv`, the fixtures in `scripts/test_shape_ratchet.py` or `test_shape_rules.py`, and the paragraph on the `device-tests` rule in the engineering patterns; the shape suites' declared inputs in `tools/xtask/src/selection/` if the new list needs one; the timing record in the working folder | WP40 | `CULLING` owns these test files and has no open work package. No item of another module that is still open names the binary. WP41's unmerged branch touches other rows of `.config/device-tests.tsv`. `REPO-RULES` owns the ratchet in `scripts/shape_rules.py`, which this work package leaves as it is. `tools/xtask` and `.config/` are shared inputs, so this landing's own check runs the whole workspace |
| WP41 | The device runner and the long-test command in `tools/xtask/src/`, with tests; a helper under `scripts/` if the lock command is reached through one; `scripts/test_gpu_tests_schedule.py`; the `gpu-tests` and `long-tests` lines and the bullet *A lock is about capacity* in `ORCHESTRATE.md`; the matching rows of `CONTRIBUTING.md`; the run records in the working folder | WP50 | The quiet motion batch counts an hourly runner by its run lock, not by the `gpu` lock, and is unchanged. The lead fast-forwards the main checkout after the lines land |
| WP42 | What failed, added to the failure record, and the narrowed run of the three commands in `tools/xtask/src/`, with tests and help text; the tracing sentences of `CONTRIBUTING.md` | WP41 | The script's confirming run and its trace call the commands unchanged |
| WP51 | The doc-test step, the feature pass, the package set they are given and the selection's printed lines in `tools/xtask/src/` (`main.rs`, `check_schedule.rs`, `scoped.rs`, `harness.rs`, `selection.rs`, `selection/steps.rs`, and `since_pass.rs` where it names the doc tests), with tests and the `check` help line; in `ORCHESTRATE.md`, the Merge and Main rows of the tiers table and the bullets *Each step runs when the change reaches its inputs*, *CPU coverage on main* and *The risk the selection accepts*; the matching rows and paragraphs of `CONTRIBUTING.md`; the scratch-fault and timing record in the working folder | `RENDER-2D` WP18, which repairs the doc example that fails on main | `tools/xtask` is a shared input, so this landing's own check runs every lint and the runner's own tests. `GAME-SDK` and `RENDER-2D` build in `crates/thrum`, and their merges gain the two steps from this landing on. It edits no test, example, manifest or list line |
| WP52 | `tools/xtask/src/` (`retrace/`, `since_pass/`, `check_schedule/`, `pass_record.rs` and `selection/suites.rs` only as the confirmed fix and any shared stand-in input require, plus `.config/nextest.toml` only if warming `xtask` in setup answers a confirmed first-run scan); `scripts/test_apple_tile_matrix_selection.py`, `scripts/test_background_launch.py`, `scripts/test_capture_unjudged.py`, `scripts/test_gpu_tests_schedule.py`, `scripts/test_merge_verify.py`, `scripts/test_module_build_cache.py`, `scripts/test_repo_check.py`, `scripts/test_session_match.py`, `scripts/test_verification_admission.py`, any shared tracked stand-in script under `scripts/` or `tests/fixtures/gate-time/`, and `examples/match-proof/tests/simulator-lifecycle/check_outer.py` (with `fake_command.py` mode if linked) plus any other test outside `tools/thrum-cli/` and `crates/thrum-lightbake/` that writes or copies an executable to run directly; `.agents/skills/thrum-engineering/SKILL.md` and `.agents/skills/thrum-engineering/references/patterns.md`; the diagnosis and before-and-after timing record in `.orchestrate/evidence/GATE-TIME/WP52/` | Nothing; built ahead of parked WP5 | `GAME-SDK` WP148 owns `tools/thrum-cli/` (and its Nextest setup entry) and `LIGHT-BAKING` WP1 owns `crates/thrum-lightbake/`: touch neither, and rebase cleanly if `GAME-SDK` WP148 lands `.config/nextest.toml` first. None of `APPLE-TILE`, `PLATFORM-RUNTIME-MAC`, `T2-CAPTURE`, `REPO-RULES`, `SESSION` or `TEST-SUPPORT` has a running builder |
| WP5 | The commands table and test-command text of `CONTRIBUTING.md`, the window fixture under `tests/fixtures/gate-time/`, and the closing record in the working folder | After WP33 in the queue, with `DEAD-TOOLS` WP2 | Collection starts at WP32's enabling push. `DEAD-TOOLS` WP3 edits other text of `CONTRIBUTING.md`. `REPO-RULES` WP3, the one rename, waits for this work package |

## Not built here

- **A sweep of the tests under ten seconds** for the two rules. WP9 and WP3 take the 18 tests that hold 58% of the
  time. The 265 GPU-named tests under ten seconds hold 141 s between them, summed over 14 cores, and each is
  another module's proof to read and rewrite. The rules bind one when it is next changed. This is an assumption
  in [the plan](PLAN.md).
- **A lint that tells a GPU test should have been a CPU test, or a world a smaller one.** Nothing in a test's
  text says so. The guard rules hold what can be counted, the limit on one test catches the worst case, and the
  judgement is the reviewer's, by [the project settings](../../../ORCHESTRATE.md#what-is-proved-and-how-hard).
  The block in the engineering skill on writing a test is `TEST-SUPPORT` WP6's.
- **A gate on a check's total time, or on the tests' summed time.** Checks run at load averages of 19 to 23, and
  the same tests summed to 820 s in one check and 1,471 s in another. The figures are reported.
- **A hook in a builder's host.** A Codex builder never runs a Claude hook, so what must hold is in the check.
- **A GPU lock for the CPU workspace check.** WP29 reserves GPU capacity for the scheduled device check.
- **A check that ties each line of the main-tier list to the item that asked for it.** The version's raise is
  seen in a diff, and a wrong long test costs minutes on main.
- **Changing other modules' open items so their binaries fold at once.** Open items name 176 binaries in 17
  modules, and changing a check sends its module's design back for review. Mechanism 10 lets each fold after it
  is built. This is an assumption in [the plan](PLAN.md).
- **Folding the long tests and the tests behind a Cargo feature.** `./dev long-tests` would first have to run
  each test in a process of its own. WP16 does that for the tests behind a feature and stops there: folding
  them renames binaries that open items and the main-tier list name, and no work package here does it.
- **Repairing or removing the cap in `thrum-render`'s library tests** (`crates/thrum-render/src/timestamp_permit.rs`).
  Its numbers are out of date ([mechanism 16](#feature-tests-in-processes-of-their-own)). After WP16 no tier
  runs two of those tests in one process, so nothing rests on it, and item checks that run a few of the
  library's tests through `cargo test` still pass through it. It is the frame runtime's to keep or delete.
- **Exempting the builders' apps from macOS's first-run check.** Listing an app under Developer Tools in System
  Settings, as cargo-nextest's notes describe, removes the first-run cost for any number of binaries. It turns
  off an OS security check for everything that app starts, on the owner's Mac, so it is the owner's to choose,
  and [the plan](PLAN.md) lists it.
- **The grid-parity and CIEDE2000 gates in `run_v1_showcase.py`** (P1-10). They compare the engine with itself
  across targets, open `SHOWCASE` items are built on them, and the CIEDE2000 bound is `APPLE-PRESENTATION`'s
  recorded choice.
- **A shared test world for the water tests** (the rest of E1-07) and **the test kit**, which are
  [TEST-SUPPORT](../TEST-SUPPORT/DESIGN.md)'s.
- **Changed-path impact analysis finer than a package** (WP28–32 partition the cases within each selected package by execution tier). A pass reused when a landing touches nothing the check reads is built from WP39,
  for a checkout equal to main and for the main-branch commands. Reuse for a branch that differs from main is
  still the script's to offer.
- **Anything in the orchestrate script or skills** that the 12 December study names: the 600-second default
  of its `check` command, which run of a failed merge is repeated, a check before the merge queue, restarting a
  turn when its cause clears, quiet-window records, builders that poll, and a retried `git fetch`. They are
  planned elsewhere. Nothing in WP36 to WP42 needs one of them.
- **A selection by package for the main-branch checks, and `gpu-tests` less often than hourly.** The first
  needs a second whole run to cover what it misses, and would shorten only the runs whose change touches leaf
  crates alone, about a quarter of them. The second breaks the
  owner's two-hour budget.
- **Splitting `docs/design/maturity.json` or other modules' record files**, which merges also conflict in.
  They are not this module's.
- **A larger or shared sccache.** Its size is a machine setting the lead holds. Sharing workspace crates across
  worktree paths is unmeasured, and WP34 covers a module's own runs.
- **Making a slow script suite fast** (`test_apple_tile_matrix_selection.py`, or a suite that misses its own
  wait under load). Each is its owner's. WP37's record and WP38's audit name them for the lead.
- **A standing guard that finds a new run-time reader of another package's files.** A search by text misses a
  reader that reaches the path through a helper, and the whole run on main catches what it misses. The declared
  edge and WP7's one search are what is built.
- **A shorter main tier.** The long tests take about 26 minutes in release and run every four hours, by the
  owner's decision of 21 November. Nobody waits for them.
- **Reuse of workspace crates between worktrees at different paths.** A compiled crate carries its checkout's
  path, and Cargo's freshness is by modification time. If orchestrate gave a module's builder one stable
  worktree path, sccache would serve those crates to a new run with nothing changed here. That is the script's
  to offer, and the lead can raise it.
- **A shared cache for reviewers' and planners' checkouts, or a second cache for a module.** They build in their
  own `target/` as before. WP34's record says how much they hold, and a second cache is planned only if that is
  large.
- **Two changes to the orchestrate script**, which the lead can raise with the skill: the Ready for Review run
  selected by the work package's own change, and a "was main already broken" run that does not reuse a selected
  pass, so that a failure outside a merge's selection is not blamed on the incoming branch.

## What it must not do

Change what the engine draws, simulates or sends. Change a long test's body or assertions when marking it, or a
test behind a feature when listing it. Remove an assertion without naming where it still runs, except the four
references of mechanism 7. Drop a case when one test becomes several. Rename a test binary in WP9 or WP3, or in WP11 one that an open item, the
main-tier list or a script names. Drop a test, or leave one in a file nothing compiles, when files become modules
of one binary. Change a rule, a setting or a skill on the strength of WP10's record. Fail a check on its total time. Add a name to
the exempt list, or raise a guard rule's count or version in WP12 or WP13. Edit a Done item.
Change a registered exact baseline, its comparison or its references. Turn a test that ran on this Mac into one
that skips. Run a failed test again to get a pass, but for the one second run of a test the limit stopped. Narrow the package set below the whole workspace where the selection cannot be computed. From WP32 the CPU tier applies to that whole set. Change how anything but a test is built: WP34 changes where a builder's output lands and nothing about how it is compiled. Let a checkout run or link output that Cargo built from another checkout's workspace sources. Write a pass entry for a run that failed, was stopped, was unjudged, was narrowed or ran on a tree with uncommitted changes. Call a run unjudged when a case failed an assertion. Skip a step, in any command, for a change that touches a shared input or a path with no rule. Run a device case without a GPU slot. Widen the two hours from a merge to the detection of a GPU-only regression. Change, skip or drop a test case, a suite or a guard in WP36 to WP42: they change when a step runs and what its verdict is called, never what it asserts. Raise a time limit, add a `.config/nextest.toml` timeout exemption or add a retry in WP52, or edit `tools/thrum-cli/` or `crates/thrum-lightbake/` there.

## Proof

A long test is proved by its absence from what `./dev check` runs, by its presence as an ignored test with an
unchanged body, which a reviewer reads, and by the main-branch check `long-tests` passing on main. A test behind
a feature is proved by a scratch fault that fails the merge check, by a scratch gated test file that the list
covers or the docs check refuses, and by the same main-branch check. The runner is proved by its record: the
timings of each arrangement with the load, the test names and results before and after, and five whole runs in a
row that pass. The capture's wait is proved by its test, which fails on the code before the change. The limit
is proved by a scratch test that sleeps past it. The selection is proved by its own
tests, which a reviewer reads, by scratch changes whose selection the reviewer predicts from the rules and the
declared edge, and by the record of what it saves, made before it is switched on. A test made fast is proved by
the reviewer's comparison of what it asserted with what it asserts, case by case, and by its time in the record.
A deleted duplicate is proved by the reviewer's list of where each of its assertions still runs. A retired
reference is proved by the test that replaces it, which the reviewer reads. WP15 uses matched cold and warm
candidate runs, a committed candidate with a failing test and its passing revert, and cache-pressure and
concurrent-use cases. With the cache warm, it also runs the configured command on a passing commit with a failing
assertion edited locally, then restores the file and checks that it passes. A replay of the configured command on
a known-good pre-M15 revision proves the invocation works across activation. WP16 keeps the fast xtask test of
feature-line command construction in the merge check. Its one-time Mac qualification compares five consecutive
renderer runs and one run of each other feature line against the inventories described in mechanism 16.
After qualification, the scheduled `long-tests` check runs the device tests on main. WP24's selection is proved
as WP7's was: by `./dev selection` on named paths, by scratch changes a reviewer predicts, and by the replay of
the frozen window's landings, and its written policy by a reviewer who reads the test tiers as a contributor
adding a suite input would. WP25's retention is proved by the packages Cargo compiles in a package-selected
check that follows a whole-workspace check, for a candidate no package outside its selection takes as a build
input. Its reader is proved by the frozen post-WP22 window read with no gap, and by fixtures of unbound pushes
that keep their slots.
WP5 uses the saved wall times in [the window that opens at WP32's enabling push](#the-goal).

One test binary a package is proved by the names of every test before and after, which a reviewer lists again; by
the count of test targets; by a check that no open item lost the binary it names; by a scratch test file that the
guard refuses until it is declared; and by the record of what a freshly linked set costs, before and after. The
record of a builder's session is proved by a reviewer who runs its script on sessions of the reviewer's choice
and reads a stretch of one transcript beside it.

Each guard rule is proved by its fixtures in the rule engine's suite, which a reviewer reads, and by scratch
changes the reviewer makes: the thing the rule refuses, added, fails with the message, and the plan's way through
passes. The closing lines are proved by a reviewer who adds up one saved check's own test lines. The stop at ten
seconds is proved by three scratch tests in one run of the check: one always over the limit, one over it only the
first time it runs, and one that fails an assertion; and by the record of three whole runs beside builders.

The workspace rerun is proved by fast runner tests and a passing full `./dev check-all` on the fixed revision
under contention comparable to the incident. Each of the six incident cases must pass under comparable load,
either on a serial rerun in the full check or during a focused replay. Either run can supply the recovery of a real
test stopped on its first attempt whose serial rerun passes in more than ten and at most thirty seconds.
A focused replay limits the test selection on that same revision and uses the production workspace runner's
initial ten-second stop, exact-case serial retry and final verdict. Only output from that runner counts as
recovery evidence.

WP36 to WP42 are proved by fast fixtures in the tools' own tests, which stay in `./dev check`: stand-in steps
for the schedule, a supplied clock and load measure for the verdicts, scratch repositories for the pass record
and the narrowed run, and a stand-in lock command for the GPU slot. Three things need the Mac once and are
records: WP37's loaded replay of the cases stopped on 11 and 12 December with a quiet control, WP38's times of
a plans-only check and a one-package check before and after, and WP41's one run each of `./dev gpu-tests
--workspace` and `./dev long-tests` through the installed script, read against the lock ledger. WP50 is proved
by the reviewer's comparison of what the one case asserted with what the binary's cases assert now, and by each
case's hold in the lock ledger, with one case run again by the reviewer. Its count of a cut is proved by
fixtures in the shape suites: a recorded cut that leaves the count where it was, the same cases refused with no
record, and each of the six refusals. A reviewer reads the code for two
questions the design rests on: whether any step can be skipped for a change that reaches it (WP38), and whether
any run but a clean pass can write a pass entry (WP39). Fixtures show the last passing commit really run again once a descendant has failed (WP40, WP42). No item waits for a scheduled run on main, and the
week after WP42 is compared with this one by the lead, from the same ledgers.

WP43 to WP49 are proved the same way, by fixtures that stay in `./dev check`: a supplied clock, exit and
processor time for the retry, stand-in path lists and the workspace's own `cargo metadata` graph for the
selection, feature-scoped guard reach and proof fingerprint, stand-in binary listings for the inventory,
stand-in list lines and done-when files for the held-out rule, and stable cross-target shim, Windows step
dispatch and `merge_verify.py` eviction fixtures. Five records need the Mac once: WP43's loaded replay with a
quiet control, WP45's scratch faults with the time the merge gains, WP46's audit of every read it found, WP48's
paired before-and-after `THRUM_MERGE_VERIFY=1 ./dev check` wall and step times on the two 14 December incident
shapes (`crates/thrum-render/src/atmosphere/` and `scripts/sim2d_profile.py` with `.config/long-tests.txt`) plus
a committed-candidate cache cleanup check, and WP49's warm second Windows type-check executing zero build
scripts alongside an Apple-only negative control that fails `type-check, windows`. A reviewer reads the code for
two questions: whether any observation of load can still change a merge retry's verdict (WP43), and whether the
selection and the proof fingerprint take a test's inputs from one function (WP46, WP48).

WP51 is proved by selection fixtures that stay in `./dev check`, and by one record made on the Mac: a scratch
doc example and a scratch feature-only assertion in `crates/thrum` that each fail `./dev check` at their own
step, the selection of a change in a package `thrum-engine` depends on, the times of a check before and with
the work, and the whole workspace's doc tests and feature cases passing on the candidate.

WP52 is proved by its recorded diagnosis and paired before-and-after timings of `xtask`'s `check_schedule::tests`,
`since_pass::tests` and `retrace::tests` (idle and under 12-way concurrent first-run executable scan contention),
by every case of those three modules finishing under 5 s under that contention with all WP36.1, WP40.1 and WP42.1
behaviours preserved and no time limit or retry added, by the nine Python suites' child-launching tests passing
without writing or copying per-test executables to run directly (checked by a reviewer across the workspace
outside `thrum-cli` and `thrum-lightbake`), and by `scripts/repo_check.py` and the `#starting-child-programs`
rule in `thrum-engineering`.
