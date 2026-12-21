# SIM-2D log

- 2026-11-17 M3 review repair adds `TickGame::profile_resources`, defaulting to no profile.
  This supplies the existing whole-candidate finite contract for game resources without changing non-profile games.
  Crowd exposes its complete staged resource aggregate; its finite check visits fields without digest hashing.
  Native tests reject nested NaN and both infinities after parallel merges with queued and tentative edits.
  Refusal preserves the endpoint, digest, resources, publication and prior delta; finite retry succeeds.
  Clean Mac, Chrome and simulator runs reproduce both unchanged retained traces and profile vectors.
  The local full gate timed out late in V1 GPU tests; canonical integration reruns the whole gate.
  [Repair evidence](../../../.orchestrate/evidence/SIM-2D/M3-resource-repair.md) records verification and target limits.

- 2026-11-17 M2 second-review repair: fresh full two-run release campaigns at `768636def`.
  Both cost validators and the documentation gate pass; no applicability check was relaxed.
  Mac retains all 24 serial/parallel rows and Chrome all 12 rows, with original clean-build provenance.
  M1 regressions and scaling flags remain explained; warmed Mac calls measure zero allocations.
  Timing and replay variation remain shared-host observations, with no isolated causal claim.
  [Current records, source identities and limits](../../../.orchestrate/evidence/SIM-2D/M2.md).

- 2026-11-17 M2 Chrome queue repair: nine conformance requests share one browser and queue turn.
  Full Chrome vectors and eight trace routes pass; unused returned timelines are omitted.
  Debugger disconnects now fail instead of retaining the resource while waiting forever.
  Eleven harness tests and JavaScript syntax pass; the full gate passed before rebase.
  Integrated two-run Mac and Chrome costs at `119bd20ab` pass both source validators.
  Zero warmed allocations; all tripwires retained; legacy CULLING links repaired; docs gate passes.
  [Proof, failed attempt and limits](../../../.orchestrate/evidence/SIM-2D/M2/chrome-queue-repair.md).
  [Current measurements](../../../.orchestrate/evidence/SIM-2D/M2/performance.md) and [recovery note](../../../.orchestrate/evidence/SIM-2D/M2-handoff.md).

- 2026-11-16 M2 review repair: fresh two-run Mac and Chrome costs at `d24658b33`.
  Both source/completeness validators pass with the integrated clock/presentation sources.
  Original records and profiles retain their historical provenance; no measurements were relabeled.
  Current rows retain load, serial/parallel outcomes, M1/repeat comparators and every tripwire.
  Native warmed calls allocate zero; timing figures remain shared-host baselines.
  [Fresh evidence, regressions and limits](../../../.orchestrate/evidence/SIM-2D/M2.md).

- 2026-11-16 M2 added ordered circle, box, capsule and nearest queries with bounded wide scans.
  The oracle, hand geometry, domain refusal and live swept-hit checks pass on the Mac.
  Final Mac serial/parallel, Chrome and simulator runs reproduce Crowd and Mixed, including wire routes.
  Crowd's retained file is unchanged; Mixed was retained independently by a straight corrected run.
  Two full release repeats per cost target retain load and comparator rows; warmed calls allocate zero.
  Mac and Chrome CPU profiles locate hot paths behind the recorded regressions; no causal share is claimed.
  Full and documentation gates pass. [Evidence and limits](../../../.orchestrate/evidence/SIM-2D/M2.md); images use the main check.

- 2026-11-15 M1 integration resumed with all twelve retained builder results passing.
  Stopped the inherited, idle two-hour custom merge job without source changes.
  M1.11 now cites the shared main-branch exact-images check required by current policy;
  the earlier exact receipt remains historical evidence. The supported merge command
  runs the integration gate; the lead checks the merged work before review.

- 2026-11-15 M1 resumed qualification at `371450716`: fresh Mac, Chrome and simulator
  conformance, the sine control and all six focused test commands passed after the
  engine-owned publication API adaptation. Refreshed both two-repeat cost records.
  The first Mac 5,000-body row regressed 44.7%; the second regressed 5.6%, with
  concurrent target runs and recorded load supporting contention as a likely cause.
  [Evidence](../../../.orchestrate/evidence/SIM-2D/M1.md) retains every repeat and the unchanged digests.

- 2026-11-15 M1 clean-checkout recovery: the reported gate failure came from
  APPLE-PRESENTATION M3 links to evidence absent from the merged checkout. Main's
  `b247eda7b` repair identifies those builder-branch paths explicitly. All twelve
  M1 builder results are pass. Integration refreshes exact-baseline evidence after
  rebase and runs the repository gate on the combined tree.
  At `d1837acac`, documentation, Mac/Chrome/simulator conformance, the sine control
  and both cost-source checks pass. All 28 repaired-log links resolve to tracked files.

- 2026-11-14 M1 implementation. Added the binary32 profile number and vector, Philox2x32-10,
  portable state encoding, registered-component finite validation, and the committed world digest.
  The reference crowd uses registered edits and eight-tick engine history. Straight corrected Mac
  traces retain the timeline folds and checkpoints for 2,000, 5,000 and 10,000 bodies. The runner
  uses the production input codec and separate Mac, Chrome Wasm and simulator executables.
- 2026-11-14 Verified before the first checkpoint. Core and crowd target tests, exhaustive input
  conversion boundaries, metadata mutation coverage, Clippy and documentation checks passed.
  Chrome's platform-sine control diverged at tick 1. Full target qualification, costs and exact
  image verification follow at the source checkpoint.
- 2026-11-14 The documentation gate exposed ten dangling links in older CREATOR, CULLING and
  CLOUDS handoffs. Replaced the absent working-tree links with historical checkpoint/path references,
  preserving their evidence claims. This repair lets the repository documentation gate run.
- 2026-11-15 M1 API audit fixed default composite finite validation and canonicalized NaN
  encoding, preventing a diagnostic digest from observing a NaN payload. The registered-rule
  refusal test uses a nested component and the arithmetic tests exercise distinct NaN encodings.
- 2026-11-15 Full target qualification and two full-trace cost runs passed at `aa8dd9cb`.
  [M1 evidence](../../../.orchestrate/evidence/SIM-2D/M1.md) retains receipts, tests and costs. The retained folds
  stay `87496bd96b8c5be4`, `290bd104cb7a0409`, `8f66295acaf3bd0c`. Table-size growth explains
  the 5,000-body neighbour-scaling tripwires. Shared-host load is recorded with both repeats.
  Eight-tick replay at 10,000 costs 69 ms on the Mac and 73–86 ms in Chrome.

- 2026-11-13 Planned from the lead's task (row 16 of the module list); no words of the owner's were passed on, so
  the design quotes the owner's page of 10 November. Three milestones replace the brief the module list carried,
  whose text is in git (`git show 7a3694b8:docs/plans/ARCHITECTURE.md`). M1 waits on `SHOWCASE:M8`.
- 2026-11-13 Planner's decisions, both left to the planner by that brief. Rules compute in `f32` held to exactly
  rounded operations behind one engine-owned number type, not fixed point: Rust and WebAssembly both promise those
  operations bit for bit apart from a NaN's bits, and Box2D 3.1 and Rapier ship on the same footing. The queries
  go in a new crate, `thrum-sim2d`, beside `thrum-core`.
- 2026-11-13 Planner's probe, in [the evidence folder](../../../.orchestrate/evidence/SIM-2D/planning-probe.md). A throwaway crowd
  of 2,000, 5,000 and 10,000 in those operations gave equal digests over 3,600 ticks on the Mac, the iPhone
  simulator and Wasm in Node and Chrome 157. The platform's `sin` and `powf` diverged between the Mac and Wasm
  but not between the Mac and the simulator, so the Wasm row is the one that discriminates and is where the
  control runs. `f32::max` and `min` never diverged in a run, so that class is refused by the check, not left
  to a trace.
- 2026-11-13 Planner's decision from the probe: query results come back in the grid's order (oversize, then cell
  row, column, slot), not slot order, which cost 25% to 37% more per tick. The cell size therefore becomes a
  constant of the rule set. The probe's tick at 10,000 packed bodies was 5.0 ms on the Mac and 5.6 ms in Chrome,
  so an eight-tick whole-world replay would be about 40 ms; M1 records the engine's own figure for `SESSION`.
- 2026-11-13 Planner's findings in the code. The V1 game's state hash goes through `std::hash`, which hashes
  `usize` at the machine's width and process type identities, so it cannot be compared across targets; the digest
  is a new function with its own encoding. `WorldRead` lets a rule read change ticks, so the digest covers them.
  The guard requires every package to inherit the workspace lints, so the profile is enforced by a per-package
  Clippy configuration, which the probe confirmed can refuse float methods by name.
- 2026-11-13 Researched: Box2D's determinism post (Catto, 2024), Rapier's determinism guide, Rust's `f32`
  documentation and RFC 3514, WebAssembly's nondeterminism page, Photon Quantum's fixed-point manual, Green's
  uniform-grid paper (2010) and the counter-based generators of Salmon et al. (2011). No source was found for how
  Vampire Survivors indexes its crowd.
- 2026-11-13 Checks: the done-when file passes the loop's validator; every check parses as shell and fails, as
  it should before the work exists. The verifier items were not dry-run, because the GPU is shared.
- 2026-11-13 The design has not been reviewed. No builder starts until a design review returns Design Approved.
- 2026-11-13 Design review: Design Changes Requested, two Must Fix findings
  ([review](../../../.orchestrate/evidence/SIM-2D/design-review.md)). The design, plan and done-when file were changed to answer it.
- 2026-11-13 MF1, performance gates removed. The 16.7 ms line no longer fails the cost command or stops a builder,
  and M2.4 no longer requires zero warmed allocations: brief decision 3 and the owner's decision of 6 November make
  such figures baselines. Times and allocation counts are still recorded, tripwires are flagged in the record and
  investigated while building goes on, and the index is still designed to reuse its storage. The plan's
  assumption that proposed the hard line is deleted, having no owner exception behind it.
- 2026-11-13 MF2, input conversion specified and proved. A rule gets an axis as the value the input wire's
  receiver decodes (A5's rounding rule), through one conversion in `thrum-core`. Planner's check: all 65,535 wire
  integers re-encode to themselves, so a local frame and its decoded copy convert to the same bits. New item
  M1.12 compares the conversion with `thrum-network`'s real encode and decode in `./dev check`, and the
  conformance run gains a wire route on every target (M1.1–M1.3). The codec is not edited; the test lives in the
  crowd's runner package, `crowd-2d-run`.
- 2026-11-13 Suggestions, both taken. S1: the fold is defined over the corrected timeline, one digest per tick as
  last committed, and the run counts rewinds whose replay changed a digest. S2: "any finite radius" is replaced by
  a query domain of 2²⁴ units with a cell size of at least 2⁻⁴, refusal outside it, and query work bounded by the
  body count (new item M2.12). Both were edges a milestone reviewer would otherwise have tried.
- 2026-11-13 The plan's ticked step lists became short notes, as the plan-module skill now asks. The changed and
  new checks parse and fail, as they should before the work exists. The revised design has not been reviewed.
- 2026-11-14 Owner: "Let's move the 2d engine side of things to before v1 and decouple them. But we don't want to start working on the swarm game till v1 lands." M1 no longer waits for `SHOWCASE:M8` and waits for
  nothing. The assumption that held it is deleted. No item and no word of the design changed, so its approval
  stands.

## M1 verification

M1.11 passed on `b7fd7d5301bf3ea3bffed9084cc0d508acb12ed6` on this Mac and in Chrome.
The verifier passed 38 native M1 comparisons, four native M2 comparisons and all 481 records
in each of Chrome's day SDR, day scene-linear, night SDR and night scene-linear sets.
Every build, cook and comparison command exited zero. The run took 922.214 seconds.
The covered-content key was `9e786b91d631ad087e813df1b346739747da9a26e0f7cadc558145a5d2bbce2b`.
The native binary SHA-256 was `25b90d1de2473c2dab2af2626b02c93fca3adca7d04eb9a5722a1b98e13c1e85`,
the Wasm SHA-256 was `7d3419e2de3271340331d1342f5a8b9a17f10f295bfff19227acc58f0ad8ad68`,
and the fresh cooked root was `70d2baf823d09d85574f7cdfce7102648754544dd7d68659e9bd92dd5f30e21d`.
The source checkout was clean, using Rust 1.99.1 and macOS 26.6.2 (25G83).

Item-check job `20261115-002057-18054` exited zero with all 11 commands passed and zero
failures, errors or timeouts. Full milestone job `20261115-014512-10680` also passed
`./dev check`, including the V1 simulation tests, before its merge encountered conflicts.

The canonical rebase conflicted only in duplicate historical handoff-link repairs. Kept
the upstream versions of CREATOR's and CULLING's M3 handoffs and the CLOUDS log, preserving
their newer entries. The rebased source at `37134ad8` contains six upstream cloud-model
source/test changes. Both retained simulation cost records still pass their measured-source
identity checks. The simulation sources are byte-identical to the qualified M1 source.

The selected [exact-baseline receipt](../../../.orchestrate/evidence/SIM-2D/M1/exact-baselines.json) records
each proof's actual revision, covered-content key, comparisons and build identities.
Canonical integration requires the verifier on rebased covered content and `./dev check`
on the combined tree. The proof-and-merge runner refreshes that receipt before merging.

The water-model workspace addition required another manifest rebase. The workspace list
keeps the upstream water-model package and all three SIM-2D packages. Refreshed both full-trace
cost records at `bf07e76e`, with two release runs per target and recorded shared-host load.
Both records use source key `e58efdcdc45f183bcc2f6455d04dddc9d6e7d56ffd62c5aef05c3031f8ab835e`.
The Mac and Chrome artifact hashes equal their retained conformance receipts. The rebuilt
simulator binary also matches, at SHA-256 `fd393785c4318ee309ac5f0f5ed0e8dc28fef6570e8a54d54a6db2bc959c3bd1`.
The 5,000-body neighbour-scaling flags remain explained by the grid table growing fourfold;
measured index growth is 2.8–2.9 times. Clock and chronological quarter-regression flags are false.

## M1 review fixes, 16 November 2026

Expanded retained profile vectors cover all wire values and rounding boundaries on all three targets.
Preserved the previous cost record across both repeats; a regression test covers the review's slower row.
Mac, Chrome and simulator conformance reproduce the unchanged folds and expanded vectors; the sine control diverges.
Two release cost runs per target at `6ce949c39` pass source and completeness checks, with named prior comparators.
Clock and quarter-regression flags are false; the 5,000-body scaling flags remain explained by grid growth.
The six focused Rust checks pass. [Evidence and measured limits](../../../.orchestrate/evidence/SIM-2D/M1.md).

## M1 cost identity after merge, 16 November 2026

An unlinked rain-model addition changed the whole-workspace hash and invalidated both cost records.
The key now follows the runner's normal/build dependencies on all targets and their build settings.
Five focused tests and the historical merge regression pass; runtime changes still invalidate the key.
Fresh two-run release records at `42fe7d0fd` pass both cost validators and retain identical artifact hashes.
Clock and quarter-regression flags are false. The evidence records the scaling flags and replay outlier.
[Evidence, regression receipt and measured limits](../../../.orchestrate/evidence/SIM-2D/M1.md).

## M1 package feature graph, 16 November 2026

Workspace-wide metadata and lockfile dependency unions still included transport's unused futures features.
The key now hashes the package-scoped Cargo tree's active features/edges and selected package checksums.
Records retain input manifests. Seven tests and the actual clean-checkout comparison pass.
Both historical workspace/lockfile changes preserve the key; runtime source changes invalidate it.
Fresh two-run records at `8d59950fc` pass both cost validators, with unchanged native/Wasm hashes.
[Evidence and current measurements](../../../.orchestrate/evidence/SIM-2D/M1.md) retain the known scaling flags.

## M3 portable rule authoring, 17 November 2026

Added the registered rule-package guard, canonical Clippy configuration and single-violation fixtures.
The guard pins configuration, forbids lowering profile lints and runs with its controls in `./dev check`.
One passing fixture, eleven refusals and fifteen conformance adapter tests pass on the Mac.
Crowd and Mixed reproduce retained digests and profile vectors on Mac, Chrome and iPhone simulator.
The guide's straight recording matches Crowd; the registered sine control diverges at tick 1 in Chrome.
[Evidence and limits](../../../.orchestrate/evidence/SIM-2D/M3.md) record unchanged references and simulator function only.

## M3 target-specific rule guard, 18 November 2026

Every registered rule package is linted in development and release on native, Wasm and ARM64 simulator builds.
The two target-specific controls are refused where compiled, including a release-only simulator call.
Crowd and Mixed match all retained folds, checkpoints and profile vectors on Mac, Chrome and iPhone simulator.
[Evidence](../../../.orchestrate/evidence/SIM-2D/M3-target-guard.md) includes the six build configurations and all 26 trace rows.

## M3 full Philox draw, 18 November 2026

Exposed the full keyed 64-bit draw and its top-24-bit conversion to a profile number.
The native public API test and all three published two-word known answers pass.
All 26 Mac, Chrome Wasm and iPhone simulator rows match the retained folds and checkpoints.
The guide recording matches 603 Crowd data rows, and the sine control diverges at tick 1.
[Evidence and target limits](../../../.orchestrate/evidence/SIM-2D/M3-random-draw.md).
- 2026-12-13 From the lead, 13 December 2026, on the code review of 12 December: "The outcome is work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those modules' unfinished feature work." Planned WP4 for finding S1-2 and the engine's half of T2-2 ([track 12](../ARCHITECTURE.md#track-12-the-code-review-of-12-december)): the profile guard checks
  `thrum-sim2d`, and the profile refuses `RandomState`, `hash_one`, atomics, locks, lazily initialised cells,
  `thread_local!` and unsafe code. No rule package uses any of them today. `GAME-SDK` WP46 follows and copies the
  profile. Not planned here: C1b-1 (the keyed random function returns the same draw for different keys), which
  is this module's and moves every recorded digest; it is in the track's second round for this module's planner.
  One assumption added.
- 2026-12-13 Revised WP4 after [the design review](../../../.orchestrate/evidence/SIM-2D/design-review.md) asked for changes with one Must Fix.
  The design now says which guard checks `thrum-sim2d` takes: the Clippy lints in all six builds, and every
  manifest and source check except its build identity and its test allocator, four named things recorded in the
  registry. Tests are held to the new refusals, so the builder changes one counter in a `thrum-npc` test. WP4.1
  and WP4.2 are rewritten to these claims. [What changed for each finding](../../../.orchestrate/evidence/SIM-2D/design-revision-2026-12-13.md).
- 2026-12-13 From the lead, on round two of the code review of 12 December: "Plan work packages that fix this module's must-fix findings, placed ahead of its unfinished feature work. Bring in a medium finding only where it shares the fix or the root cause with a must-fix." Planned WP5 to WP9 for C1b-1, after WP4, which is the module's only other open work. Read against main at `a24cb27b9`: the fold is unchanged, and the seeded 3D corpus is one case, not two (all 1,000 hold one distance, no overlap, a ray miss and a sweep miss).
  The keyed draw becomes Philox4x64-10 with every key bit in its own place; the SDK's `Random` keeps its numbers through the two-word generator, so no SDK game's digest moves. The track's "one landing" is cut into five: the function (WP5), then each owner's callers with their retained values (the reference crowd WP6, `SIM-3D` WP7, `NPC` WP8, `NAVIGATION` WP9), with the old function kept as `folded_random` until WP9 deletes it. No medium finding shares the fix. [What was read and measured](../../../.orchestrate/evidence/SIM-2D/keyed-draw-planning-probe.md).
- 2026-12-13 Revised WP5 after [the design review](../../../.orchestrate/evidence/SIM-2D/design-review.md) asked for changes with one Must Fix.
  MF1: WP5.2's check named a test target `crowd-sdk` does not have. It now selects the `retained` module inside the crate's one test target, `it`, as WP8.1 selects `npc-run`'s modules; the item's claim is unchanged.
  Suggestions taken: the design's rule on cost records now says they are tracked fixtures, that only a work package that moves a value a record holds retakes it, and that WP5 changes none, which agrees with WP5.6's `ask` (S3); WP5's notes tell the builder to keep the maturity ledger's profile row true (S4); "keyed draw" and "two-word generator" are in the glossary as proposed names (S5). Not taken: S1 and S2 would reset Done or unrelated work packages, and S6 widens the vectors beyond what the finding needs.

- 2026-12-13 Built WP4. The deterministic profile now checks the base crate with four registry-backed exemptions
  for build identity and the test allocator. The profile forbids process-local state in code and tests, and the NPC
  edge-source test counts queries through a channel. Workspace rule builds use the new profile. Compiled SDK
  fingerprints still use the packaged profile pending GAME-SDK WP46.
  Verified on the Mac at `1ba1165eb`: 78 package/build rows, four refusals in the base crate, and 41 control rows
  including the six passing baseline builds. [WP4.1 evidence](../../../.orchestrate/evidence/SIM-2D/WP4/WP4.1.md)
  and [WP4.2 evidence](../../../.orchestrate/evidence/SIM-2D/WP4/WP4.2.md).

- 2026-12-13 Built WP5. The Philox4x64-10 keyed draw uses the whole seed, tick, entity and stream.
  Existing callers use the folded draw during migration, and SDK `Random` uses Philox2x32-10 directly.
  The Mac release runner regenerated only the profile vectors, keeping the full output word and profile fraction for each of the twelve keys.
  Both generators matched the published known answers, and the SDK crowd reproduced its retained trace.
  The Mac, Chrome Wasm and iPhone simulator reproduced the profile vectors and both retained Crowd and Mixed timelines.
  [WP5 evidence](../../../.orchestrate/evidence/SIM-2D/WP5).

- 2026-12-13 WP5.3 timed out after release compilation on the merged Mac check. The Mac conformance
  runner now schedules independent processes for the longest traces first and overlaps the debug build.
  Each case still runs its full timeline and comparisons follow registry order.

- 2026-12-14 WP6. The corrected keyed draw now supplies both enemy spawn coordinates.
  At `3953878dc`, `python3 scripts/sim2d_conformance.py retain` and `retain-mixed` ran straight
  Mac timelines with corrected inputs from tick one. Both started clean. Mixed's header reports a dirty
  tree because Crowd finished writing first. Only the two retained files changed.
  [Retain log](../../../.orchestrate/evidence/SIM-2D/WP6/straight-2.log).

  | Trace | Bodies | Previous fold | Corrected fold |
  | --- | ---: | --- | --- |
  | Crowd | 2,000 | `87496bd96b8c5be4` | `b981af34705f9bee` |
  | Crowd | 5,000 | `290bd104cb7a0409` | `6bcd9afe57d38ff7` |
  | Crowd | 10,000 | `8f66295acaf3bd0c` | `fb091c2435193d8a` |
  | Mixed | 2,000 | `86a267a9eb4c94b0` | `22f41609227eb9de` |
  | Mixed | 5,000 | `bdea7fa4ffe86340` | `ec5840a370fb641a` |
  | Mixed | 10,000 | `3ffa722894720b3e` | `c7206097504eb715` |

  On `adcf35001`, all eight Mac release rows matched Chrome Wasm and the iPhone simulator,
  including both 2,000-body wire runs. Every rewind changed a replayed digest. All registered
  witnesses were positive at every size. The 240-tick slice and workspace check passed.
  [Mac witnesses and target reports](../../../.orchestrate/evidence/SIM-2D/WP6/WP6.1.md)
  and [WP6 checks](../../../.orchestrate/evidence/SIM-2D/WP6/recheck.json).

- 2026-12-14 WP7. The corrected keyed draw uses each case number once as the entity at tick zero.
  On Mac, `python3 scripts/sim3d_conformance.py retain` regenerated the seeded rows of
  `pair-vectors.txt`, plus `index-inputs.txt` and `index-vectors.txt` for the corrected index draw.
  All 10,499 other pair rows stayed identical. With unchanged ranges the 1,000 distinct inputs
  gave 169 overlaps, 91 ray hits and 371 sweep hits. At `7cfb067bd` all 15,691 vectors matched
  on Mac, Chrome Wasm and the iPhone simulator. [Corpus review](../../../.orchestrate/evidence/SIM-2D/WP7/WP7.1.md)
  and [item checks](../../../.orchestrate/evidence/SIM-2D/WP7/final.json).

- 2026-12-14 WP8. Moved every `folded_random` call in `crates/thrum-npc`, `examples/herd-3d`, `examples/npc-run` and `examples/v1-game/src/wildlife` to `random` on top of `NPC` WP13 (`CALLED = 7` in `examples/herd-3d/src/bank_trace.rs`), changing no rule, tuning constant or assertion.
  On Mac, `python3 scripts/npc_conformance.py retain --scene` regenerated `herd-digests.txt`, `crowd-digests.txt` and `bank-digests.txt` under `examples/npc-run/tests/fixtures/`.
  Verified all 73 `thrum-npc`/`herd-3d` tests, all 9 `npc-run::it` tests, and `herd`, `crowd` and `bank` conformance on Mac (release and debug), Chrome Wasm and the iPhone simulator (function only), with `changed_rewinds: 1` and `dropped_claims: 1` on `bank`.
  Exact baselines rely on the scheduled `exact-images` main-branch check. [WP8.1 evidence](../../../.orchestrate/evidence/SIM-2D/WP8/WP8.1.md).
- 2026-12-15 Replanned WP8.5 after orchestrate 3.14.8 refused `python3 scripts/exact_baselines.py verify` for calling `main-check` inside an item check ([handoff](../../../.orchestrate/evidence/SIM-2D/WP8-handoff.md)).
  WP8.5 now proves on the checkout that every registered Mac and Chrome exact baseline matches its recorded pin with no refresh or retirement by `SIM-2D` (`python3 scripts/exact_baselines.py guard`), leaving rendered comparison on `main` to the scheduled `exact-images` main-branch check.
- 2026-12-15 WP8 follow-up after replanning WP8.5 and taking `NPC` WP10 from `main`.
  Moved the new `folded_random` call in `crates/thrum-npc/src/routine/types.rs` (`StepView::random`) to `random`; all 108 `thrum-npc`/`herd-3d` tests, all 13 `npc-run::it` tests (`visit`, `bank`, `herd`, `crowd`), and the replanned WP8.5 exact-baseline guard check pass, with no refresh or retirement by `SIM-2D` in `.config/exact-baselines.json`. [WP8.5 guard log](../../../.orchestrate/evidence/SIM-2D/WP8/WP8.5-guard.log).
- 2026-12-16 WP9. Moved `thrum-nav`'s random reachable point (`crates/thrum-nav/src/query.rs`) from `folded_random` to `random`, deleted `folded_random_u64` and `folded_random` from `crates/thrum-core/src/profile.rs`, and removed the migration note from `docs/SIM2D-RULES.md`.
  Verified on the Mac that all `thrum-nav` tests, the retained navigation vectors, the recorded trek (release and debug, straight, rewind and parallel), and `thrum-core`'s keyed draw and two-word generator tests pass without changing any retained navigation vector or trek digest.
  [WP9.1 evidence](../../../.orchestrate/evidence/SIM-2D/WP9/WP9.1.md) and [WP9.2 evidence](../../../.orchestrate/evidence/SIM-2D/WP9/WP9.2.md).
- 2026-12-20 Owner, of the demo games' engine requests, as the lead gave it: "be careful to assess each feature request and test to see if it belongs in the Thrum engine. Test this against whether it belongs in the game or in the engine, use leading game engines as your reference for how to decide and lean on a planner to help you make the call." The systems game's entry 1, 2D rigid bodies with contact events, is this module's. Judged by Godot, Unity, Unreal and Bevy it is engine work: three ship it and the fourth's games take a crate, and only an engine solver can be held to the profile.
  The owner's O4 and O8 keep rigid bodies out of the first release, so WP10 to WP13 are planned and parked for the owner. Chosen: the module's own solver on the profile number, after Box2D 3's soft step; contacts as world state; sleep by islands; a turn kept as a unit pair, so no trigonometry enters the profile. Not taken: `rapier2d`, whose state sits outside the world's journal and digest. No Done item changed.
- 2026-12-20 Planned WP13, the SDK's rigid bodies, and parked it with WP10 to WP12, so the module reads as parked for the owner and no longer as waiting for a planner. Its seven items were written before WP10's trial, against the calls `GAME-SDK`'s design proposed on 27 November: tests against the public API, a match of two peers with a late joiner, a game `bodies-sdk` on the three targets, a look at it in real time against Angry Birds' block towers, and a chapter of the book. WP13 stays parked until WP10 is Done; [the planner who reopens it](DESIGN.md#through-the-sdk-wp13) settles the names in `GAME-SDK`'s reference and rewrites what the trial changes.
  Removed the `lock` from WP11.3, WP11.4, WP12.3, WP12.4 and WP12.6: `scripts/sim2d_conformance.py` takes Chrome and the simulator itself, so an item that named the lock would hold it while its own runner waited for it. No statement or proof of WP10 to WP12 changed.
  Shrank WP4 to WP9 in `PLAN.md` to a heading and a review link, as Done work packages are kept. Their builder notes named files and limits for work that has landed; the design's sections on the profile and the keyed draw, and the entries above, hold what they said.
- 2026-12-20 Revised WP12 after [the design review](../../../.orchestrate/evidence/SIM-2D/design-review.md) asked for changes, with two Must Fix. No Done item and no item of WP10, WP11 or WP13 changed.
  MF1, WP12.1 asked a pile to wake only near a dropped ball, which island sleep cannot do: kept the mechanism and changed the item. [7f](DESIGN.md#how-bodies-work) now says a static body joins no island, that an island wakes whole, what wakes it, and that waking only the bodies near a touch is not built. WP12.1 (2) keeps the 2,000-circle pile that settles and sleeps, and a new (3) takes two sleeping piles that do not touch: a dropped ball wakes every body joined to the one it lands on and no body of the other pile. The claims after it are renumbered (4) to (8), unchanged.
  MF2, WP12.2 to WP12.4 ran WP11's commands and passed without the second trace: `run` steps every trace a package registers and reads `--trace` only for `record`, so naming the trace on the command would not have failed either. The second trace is now registered as `piles`, and each of the three checks reads its run's record for a `piles` row with four witnesses above nothing: `capsule_contacts`, `polygon_contacts`, `fast_contacts` (begun above 100 units a second) and `slept`. [Range and proof](DESIGN.md#range-and-proof) defines them, from the step's contact events and what sleeps. The trace's fast ball is now "at 500 units a second".
- 2026-12-20 Owner, in chat, asked whether to bring 2D rigid bodies into scope now: "Yes, build them". That answers the assumption that the owner's scope (`GAME-SDK`'s O4 and O8) still kept them out, which is deleted from `PLAN.md`.
  WP10, WP11 and WP12 are back in the build queue, with no statement or proof changed. WP13 stays parked on the one thing it still waits for, WP10's trial: its items were written before it and name calls `GAME-SDK`'s reference does not hold yet, so when WP10 is Done the lead starts a planner for `SIM-2D` and `GAME-SDK` together to settle the names and reopen it. The design's scope, its section on rigid bodies, the glossary's entry and this module's row of the module table now say 2D rigid bodies are in the first release; 3D ones stay out, since the answer was about 2D.
  The same change amended the scope lines outside this module: `GAME-SDK`'s O4 and O8 and the lines that follow from them, with the answer as its new [decision O14](../GAME-SDK/DESIGN.md#decisions), and in the module list row W1 and seam ruling 5 of [the second batch](../ARCHITECTURE.md#the-second-batch-from-all-three-games), its interface row and owner decisions 38 and 44. The vision and scope document does not speak of rigid bodies, so it needs no change.
- 2026-12-20 WP10. Two small programs, the systems game's rocks (300 circles, gravity, two wells that pull, a rule that shatters a rock when a pressed contact's impulse passes 6) and a yard of crates (a stack, a crate the player's character body pushes, a kinematic lift, a crate that sleeps and is woken), compile and step against a signature sketch of the proposed calls under `use thrum::prelude::*`, with no engine change. The sketch is a crate named `thrum` that re-exports `thrum-engine` and adds `Body2d`, `Physics2d`, `Contact2d`, `ContactKind`, `Polygon2d` and `physics::step`; each program writes forces, then `physics::step`, then rules that read `Events<Contact2d>`. A game with no body builds and steps unchanged against the engine and the sketch.
  Verified on the Mac: both programs and the control build and pass their stepping tests; the rocks' pull, applied before the step, acts in its tick; neither program names an engine crate or a solver type. Not verified: any physics, since the sketch's step only integrates gravity and forces.
  Friction for the planner who reopens WP13, with the call I would choose for each: the step needs `Physics2d` inserted, because `Option<Res<_>>` is not a rule parameter (choose `scene.physics2d(..)` with a default); gravity sits in that one resource; `static` is a keyword (`Body2d::fixed()`); the polygon needs `Collider2d::polygon`; mass from density must be known at spawn, and a well wants a mass-free `accelerate`; a character body needs `upright()`, which design 7a lacks; a rule's write to a body's `Transform2d` is undefined; an island must wake on a call, never on a mutable borrow, or nothing sleeps; contacts come in pair order, so `Contact2d::other(me)` helps; one report threshold per scene may not serve a mixed scene.
  [Friction notes, programs and sketch](../../../.orchestrate/evidence/SIM-2D/WP10/friction.md) and [WP10.1 evidence](../../../.orchestrate/evidence/SIM-2D/WP10/WP10.1.md).
- 2026-12-20 WP11. `thrum_sim2d::bodies`: circles and boxes (static, kinematic, dynamic) under a soft-constraint step with four sub-steps after Box2D 3, on the profile number only; a turn is a unit pair advanced by multiplication and renormalised by a square root. Pairs come from the rebuilt index and are solved in stable-identity order; `Contacts` (feature ids, impulses, touching) is encodable world state the game keeps in its authority resources; `ContactEvent`s report begin, press (with the tick's normal impulse) and end in pair order. `examples/bodies-2d` registers the reference trace (300 circles and boxes poured, pushed by a kinematic paddle, struck) and `bodies-2d-run` runs it.
  Verified at `ebf68ede8`: WP11.1's twelve tests; the profile check holds `thrum-sim2d` and `bodies-2d` in all six builds; the trace's fold `0996facc1b597fb8` with 16 changed rewinds on Mac (release and debug), Chrome Wasm and the iPhone simulator. [WP11.1](../../../.orchestrate/evidence/SIM-2D/WP11/WP11.1.md), [WP11.2–4](../../../.orchestrate/evidence/SIM-2D/WP11/WP11.2-4.md).
  A choice beyond Box2D 3: bounce keeps the impact speed (start speed quickened by gravity across the gap) plus one sub-step of pull, so a ball with a bounce of 1 keeps its height; Box2D's start-of-step speed lost about 2% a bounce. Not yet built (WP12): sleep, capsules and polygons, and stacks proved to stand. Probably true, not measured: a settled pile still jitters slightly without sleep.
- 2026-12-20 WP12. `thrum_sim2d::bodies` gains capsules and convex polygons of up to eight points (`BodyShape::polygon` and `Body::try_new` refuse others by name), one hull routine for every pair after Box2D 3's polygon clipping, and island sleep: islands join through every contact between dynamic bodies, speculative ones included, sleep after half a second still, and wake whole on an impulse, a force, `Body::wake`, a removed partner or an awake or moving body's contact. Sleep is part of `Body`, so the digest and rewind cover it; `BodyStep::stats` counts awake, asleep, slept, woke and points solved. `bodies-2d` registers the `piles` trace (a pyramid hit by a ball at 500 units a second, capsules and polygons poured, all asleep by about tick 1,000), and `bodies-2d-run` times ticks for the cost record.
  Verified at `3483fe155`: WP12.1's 14 merge-tier tests and its main-tier test (the 2,000-circle pile settles, sleeps and rewinds as the straight run; `main-tier` rule version 17, as WP12.1 (2) asks); the `piles` row on Mac (release and debug), Chrome Wasm and the iPhone simulator with capsule 5061, polygon 4808, fast 10 and slept 357 contacts and bodies; the Mac and Chrome cost records (5,000 awake circles 6.1 and 6.7 ms a tick; the settled pile 0.45 and 0.66 ms, solving nothing), taken at a load near 37 because the quiet window was held. [WP12.1](../../../.orchestrate/evidence/SIM-2D/WP12/WP12.1.md), [WP12.2–4](../../../.orchestrate/evidence/SIM-2D/WP12/WP12.2-4.md), [WP12.5–6](../../../.orchestrate/evidence/SIM-2D/WP12/WP12.5-6.md).
  Choices beyond Box2D 3, found by measuring the stack of 10: contact stiffness at its cap of a quarter of the sub-step rate (60 Hz) and a damping ratio of 20; the solve order of a manifold's two points alternates each sub-step, which removes a stack's lean; a contact's feature id no longer records which body gave the reference face, so warm starting survives a face flip. The stack moved 0.032 at 30 Hz and 0.0095 now. WP11's `bodies.txt` was re-retained, since sleep and these constants change its timeline, and WP11's press test now expects the resting balls to sleep and press nothing.
  Probably true, not measured: the settled pile's remaining 0.45 ms is the per-body validate, sort and write-back pass; waking a single huge island costs a tick of its full solve.
- 2026-12-20 User, as the lead gave it: "Ok fold this all into the orchestrator plan". The owner brought rigid bodies in 3D into scope that day (decision 11 of the vision and scope document). Two sentences of the design that said they stay out now point at `DYNAMICS-3D`. Nothing of the 2D bodies, WP13 or its items changed.
- 2026-12-20 Reopened WP13 on the lead's task: "Return SIM-2D WP13 to the build queue: its reason for parking is settled." WP10's trial is Done (review pass 2026-12-20T05:22Z) and WP11 and WP12 are Done. Planned with `GAME-SDK` and the module list together, as the park reason asked, after a planner limited to this module stopped ([handoff](../../../.orchestrate/evidence/SIM-2D/WP13-reopen-handoff.md)).
  Settled from [the trial's friction](../../../.orchestrate/evidence/SIM-2D/WP10/friction.md) and [its review](../../../.orchestrate/evidence/SIM-2D/WP10-review.md), and written into [`GAME-SDK`'s entry](../GAME-SDK/DESIGN.md#rigid-bodies-in-2d): `scene.physics2d(..)` and one `Physics2d` resource, with a default; `Body2d::fixed()` for a static body; `Collider2d::polygon(..)`; `.density(..)` or `.mass(..)`, with the mass readable at the spawn; `accelerate` beside the force and the impulse; `.upright()`; a write to a body's `Transform2d` as a teleport for a dynamic body and a carried move for a kinematic one; waking on a call and never on a borrow; one `Contact2d` with a `ContactKind`. The sketch's `hardness()` is not taken, because the engine's event carries the impulse on all three kinds.
  Settled what the design left to this planner: a control function that takes its character's `Body2d` is not run ahead and says `.unpredicted()` in a match, and a character that must answer at once is a kinematic body moved by the kinematic move, whose transform the step leaves bit for bit as written.
  Settled what the trial could not reach, because its step solved nothing: a contact with the level names one entity; every body meets every other and the level, with no filter by layer; a one-way piece is a thin solid shelf to a body; a scene that sets no threshold gets no pressed contact; the step's index keeps the engine's cell size; and `Space2d` finds a turned rect or capsule as if not turned and a polygon by its bounding circle. The last four limits are in `PLAN.md` as assumptions and in the chapter's list of what is not built.
  New engine work inside WP13, in `thrum-sim2d`: a body that holds its turn, and the step meeting a level's fixed collision. WP13.1, WP13.2, WP13.3 and WP13.7 are rewritten; WP13.4 and WP13.5 keep their claim and, with WP13.3, now read the run's record for eight named witnesses, as WP12's items do; WP13.6 is unchanged. No Done item changed. WP10 to WP12 shrink to a heading in `PLAN.md`.
- 2026-12-20 WP13. Rigid bodies through the SDK: `Body2d` beside the entity's `Collider2d` (`Collider2d::polygon` for a body's shape only), `Physics2d` set by `scene.physics2d(..)` with a default, `physics::step` a rule the scene names once, and `Contact2d` with a `ContactKind`. In `thrum-sim2d`, a body that holds its turn (`upright`) and a per-entry acceleration; the step meets the level's fixed collision as static bodies. `examples/bodies-sdk` is the systems game's rocks and yard written with the SDK, with its runner `bodies-sdk-run` and the `bodies` trace; `docs/sdk/bodies.md` is the book's chapter 9.
  Verified on the Mac: WP13.1's 14 tests and WP13.2's three match tests; the `bodies` trace's fold `aef5f3d10d443339` with 16 changed rewinds and every witness above nothing on the Mac (release and debug), Chrome Wasm and the iPhone simulator (contacts begun 6,861, pressed 11,212, shattered 100, push ticks 124, lift ticks 1,648, slept 13, woken 11); the book's guard and the surface check; a 34-second realtime capture at 1920×1080 (1,966 pictures, no omission) judged against WP13.6's seven points. [WP13 evidence](../../../.orchestrate/evidence/SIM-2D/WP13/), [the look](../../../.orchestrate/evidence/SIM-2D/WP13/wp13.6/README.md).
  Answers to WP13.1's questions, from reading `crates/thrum/src/physics.rs`. (1) Yes: a body's place, turn, velocities, sleep, density, mass and pending acceleration are in `Body2d`'s `Data`, and every pair's contact, the level's included, is the `PhysicsContacts` resource; the step's `thread_local` scratch holds only buffers it clears each tick. (2) Yes: `step` builds `BodyEntry`s and calls `BodyStep::step`; it has no solver, index or contact code. (3) No: body work happens only inside `physics::step`, and claim (1)'s `no-step` case shows a body that does not fall. (4) Yes, with the spellings below; a game names no `thrum-sim2d` type, and `PhysicsContacts` is hidden. (5) No: only the calls wake (`set_velocity`, `set_spin`, `push`, `push_at`, `impulse`, `impulse_at`, `accelerate`, `wake`) and a write to the transform, which the step sees by comparing with the place it last wrote; claim (11) holds a pile asleep for 120 ticks under a mutable borrow.
  Spelling, also in [`GAME-SDK`'s entry](../GAME-SDK/DESIGN.md#rigid-bodies-in-2d): `spin()`, `set_spin(..)` and `.spinning(..)` take a `Num` in turns a second, not an `Angle`; `Physics2d`'s readers are `gravity_now()`, `report_above_now()` and `substeps_now()`, since `gravity(..)`, `report_above(..)` and `substeps(..)` are its builder; `Body2d` adds `is_dynamic()` and `is_kinematic()`.
  Found while building, for the planner. `Entities::insert` on an entity spawned earlier in the same rule does not take, so `bodies-sdk` spawns the pile's marker in the tuple. The test harness keeps a guest's digests only from the tick the guest is seated (`my_player()` is `Ok`), so WP13.2's late joiner is held from that tick; a game with no body shows the same. The test screen reports no sprite place for an entity with no sprite, so claim (8) reads the place through `Family::world2d`. `bodies-sdk` releases its rocks at tick 1,230 so the real-time look shows the yard first; its retained test's 240-tick slice therefore checks begun contacts, the push and the lift, and the full run's record holds the rest. Only a large rock shatters, into three that do not shatter again: when every rock of the middle size broke too, the 300 rocks became 900 small ones that read as sand. A child's `Shape2d` or `Sprite` is drawn at its local `Transform2d`, not composed through its parent (`game/play/hosted/extraction.rs` reads the stored transform), so `bodies-sdk` keeps each rock's bar as its own entity placed by a rule; the planner may want this for `RENDER-2D` or `GAME-SDK`. The maturity ledger has no row for 2D rigid bodies, and WP11 and WP12 added none; a row is the planner's to add. `Shape2d` circles come from a 16-pixel sheet and show stepped edges at 1080p.
  Engine changes outside the SDK's bodies, both small: the SDK's Mac realtime capture (`game/play/mac/capture.rs`) now keeps six readbacks in flight, as the engine's other Mac realtime captures do, after five 34-second captures under a load near 55 each lost one to three pictures to the default three; and `frame_edits` in `game/play/hosted.rs` expects `needless_update` when built without `ui`, which `bodies-sdk`'s `play` feature does. A debug build of `bodies-sdk` could not keep up in a realtime capture and its hosted world stopped at tick 509 while the capture ran on; the optimised build reached tick 2,040. Not investigated. The toolchain's clippy (1.99.1) flags `needless_range_loop` in two other modules' code, identical on `main`, which `./dev check` reads across the workspace: `thrum-cloud-model`'s `front/parcels/margin.rs` and a test in `thrum-clouds`' `layer/front/grid.rs` now iterate their arrays instead of a range (the lint fires in some of the check's builds and not others, so an expectation fails in one of them), with the arithmetic unchanged; `bodies-2d` and `thrum-sim2d`'s body tests drop a path `unused_qualifications` flags.
  Probably true, not measured: the step's cost at 500 rocks is well inside a tick on the Mac, since the optimised realtime capture's median gap between pictures was 16.7 ms under that load.
- 2026-12-20 WP13 follow-up at `aeb1f3d21`. Preserved the sprite shader exports when integrating the SDK. An explicit turn on teleport now stays on an upright body. The earlier solver pose changed while the sprite returned to its old turn. The [regression test](../../../.orchestrate/evidence/SIM-2D/WP13/teleport.log) now keeps 37 degrees through the next tick.
  [WP13.1](../../../.orchestrate/evidence/SIM-2D/WP13/current-1.log) passed including both retained bodies traces and the crowd. Mac release and debug, Chrome and the iPhone simulator repeated the fold and all eight counts above. For WP13.1 question 3, spawn still validates a body and assigns its mass even without the step. No simulation runs in such a scene.
- 2026-12-20 WP13 lift correction. A new realtime capture showed the crate briefly airborne when the lift reversed at full speed. The lift now brakes at 3 units per second squared under gravity of 4. Replaced only the new yard's trace from the straight run at `b095d7e4f`. The Mac replay matched fold `e7677ff21b30c47f` with 16 changed rewinds, 6,857 contacts begun and the crate riding all 2,000 ticks. The other five counts were unchanged. This supersedes the earlier fold and lift inspection. [Final checks](../../../.orchestrate/evidence/SIM-2D/WP13/final-items.log) and [realtime inspection](../../../.orchestrate/evidence/SIM-2D/WP13/wp13.6/README.md).
- 2026-12-21 WP13 review fixes. Addressed all 11 Must Fix findings from [WP13-review.md](../../../.orchestrate/evidence/SIM-2D/WP13-review.md): (1) `thrum-sim2d` wakes a sleeping island when an active body breaks a kept contact, tracks stationary supports in `Contacts::editable()` so added or relocated supports wake only touched sleeping islands, and preserves last contact point/normal on `ContactEventKind::End` without changing `Contacts::new()` or `bodies-2d` digests; (2) `Level2d` assigns stable piece-based IDs to solid spans so removing a level piece never aliases another piece's ID; (3) `Entities` and `Query` component edits (`Body2d`, `Collider2d`) validate the centred-collider invariant (refusing violations with T0251 naming the rule) and immediately reshape `Body2d`, including when spawning with a copied shaped `Body2d`; (4) `ResMut<Physics2d>` preserves the scene's `substeps` on whole-resource replacement while allowing gravity and report threshold updates; (5) added `TestScreen::sprite_pose` (taught in `docs/sdk/testing.md`, `llms-full.txt` regenerated, doctest passing) and updated `bodies2d::a_rolling_ball_turns_the_way_it_rolls_on_screen` to assert actual picture position and turn; (6) `bodies-sdk` now shatters all three starting rock sizes (distinguishing originals from fragments via `Rock::fragment`) and places each rock's diameter turn bar 0.001 units below the rock's centre so y-sorting keeps it visible throughout rolling. Re-recorded `examples/bodies-sdk/retained/bodies.txt` from the straight corrected run at `f94b55354` (old fold `e7677ff21b30c47f` -> new fold `11d64dd78114edd1`; `shattered: 300`, `rocks: 700`, `contacts_begun: 9814`, `contacts_pressed: 12293`, `push_ticks: 124`, `lift_ticks: 2000`, `slept: 13`, `woken: 11`, `changed_rewinds: 16`). Verified: WP13.1 (`bodies2d` 19/19 including new regression tests, `upright`, `crowd-sdk`, `bodies-2d`), WP13.2 (`bodies2d_match` 3/3), WP13.3–WP13.5 (Mac, Chrome WebGPU, and iPhone simulator all match `11d64dd78114edd1`), WP13.6 (new T2 realtime capture at `529ee082f`, [wp13.6/README.md](../../../.orchestrate/evidence/SIM-2D/WP13/wp13.6/README.md)), and WP13.7 (book guard 13/13 and surface check).
- 2026-12-21 WP13 second-review fixes. Addressed both Must Fixes from the second review ([WP13-review.md](../../../.orchestrate/evidence/SIM-2D/WP13-review.md)): (1) kept `level::Built` purely geometric (`piece_span_counts` instead of cached `solid_ids`) and derived span IDs in `Level2d::fixed_shapes` from the authoritative world `Recipe`'s `LevelPiece` IDs, so replacing a level piece with identical geometry shares `FixedCollision` in `LevelCache` while keeping host and late-joining guest digests identical from tick 1; (2) unified `Body2d`/`Collider2d` validation and shaping across `Entities`, `Query`, and character control `&mut T` parameters (`check_collider_write`/`check_body_write`), added `Body2d::reshaped_by` (preserving `placed`, `turned`, and pending `force`/`torque` while marking `Kind::Fixed` support changes via `acceleration` so `physics::step` calls `moved_support` without altering `Body2d`'s encoding), detected copied shaped `Body2d` writes across poses/kinds via `needs_shaping`, and validated `Body::try_new` in `physics::fault`. Verified: `bodies2d` (22/22 including new regression tests for control params, fixed-body collider edits, combined `Transform2d`+`Collider2d` edits, copied-body query writes, and same-tick `push`+resize), `level_identity`, `bodies2d_match` (4/4 including `bodies2d_match_late_joiner_agrees_after_level_piece_replacement`), and `bodies-sdk` retained tests (unchanged fold `11d64dd78114edd1`).
