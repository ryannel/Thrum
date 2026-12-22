# CONTENT-LOOP log

- 2026-11-17 M2 adds cooked entity rows through residency's loader and shared publication, bounded
  host-owned writes, tentative switches of every row reader and submit-only retirement. The retained
  scene follows committed geometry through resize and device reconstruction. Metal trial tests passed
  exact fresh-scene equality in all three culling modes, refusal/recovery, discard, supersession and reuse.
  The write bound is 1 MiB; contended timings and the reserved capacity are in [the proof](../../../.orchestrate/evidence/CONTENT-LOOP/M2.md).
  Chrome's visible-entity fixture and the merged-build realtime inspection are being verified separately.

- 2026-11-16 M4 review repair removes the added watcher-test logging. The complete integration-test
  file now matches `a7390265` byte for byte; all four native integration tests pass on this Mac.
  The earlier preservation claim was stale after integration and is superseded by this fresh proof.
  Production cooker code is unchanged. The first merge gate hit invalid GPU buffers; a focused rerun
  passed all 13 cases without renderer or assertion changes. Both results are retained in the
  [evidence](../../../.orchestrate/evidence/CONTENT-LOOP/M4.md).

- 2026-11-16 M4 adds adaptive sweeps independent of notice traffic, with a 500 ms floor, ten-times-cost
  wait, recent-write deferral and a silent idle path. The notice fast path is unchanged; the test's
  preservation claim is superseded by the review repair above. Five item checks, 19 unit tests and Clippy passed. A reproduced
  interrupted glTF plan now retries when the same bytes are restored with a changed stamp; bad saves
  remain quiet after one error. Warm sweeps measured 11.031–60.717 ms at 1,000 files and 120.881–269.822 ms
  at 10,000 under recorded heavy load; these are baselines, not qualified performance. The first checkpoint
  merged as `c3342faa9`; the restored-source repair follows through the merge gate.
  [Evidence and limits](../../../.orchestrate/evidence/CONTENT-LOOP/M4.md).

- 2026-11-13 M1 resumed at `4f47db28`. Builder inspection confirmed the lease-only consumer, the per-mip
  comparisons, the coupled-reader test, the staging probe and the public guide. The item check passed there
  (job `20261113-170643-440`), and the full milestone check, `./dev check` included, passed at `23f3cf2f`
  (job `20261113-172340-10345`). All ten items are marked passed; M1 stays `in_progress` for the lead's
  checks and review. [Detail](../../../.orchestrate/evidence/CONTENT-LOOP/M1.md#resume-at-4f47db28-13-november).

- 2026-11-13 M1 built and target-proved. The native lease and coupled-reader tests pass, including both
  profiles, all portable mips, BC4 quality, discarded recordings, capture invalidation, device loss and shared
  switches. The fault test passes through the production error branch; Chrome verifies 28,766,400 bytes after
  load, edit and recovery with one product fetched. The unique-volume bench and existing tripwires pass;
  cold first-load CPU costs remain visible. Both native exact matrices and four Chrome sets passed at
  `eceb4c9a`. [Compact evidence and limits](../../../.orchestrate/evidence/CONTENT-LOOP/M1.md). Final script checks and merge follow;
  the milestone state stays `in_progress` for the lead.

- 2026-11-13 M1 implementation checkpoint: residency now offers configured sampled products through a public
  lease, with one shared switch after the last-copy submission, retained views and per-product serials. Added
  the opt-in game diagnostic, native lifecycle/coupled-reader/fault tests, generated Chrome fetched-feed case,
  leased upload benchmark scenario and [consumer documentation](../../COOKED-LEASES.md). Native and Wasm lint
  checks and documentation checks pass. Target proofs are still running or queued under the shared GPU lock;
  no item is marked passed from compilation alone.

- 2026-11-06 Before the loop: the content-addressed loop was built and run in the V1 game (`thrum-asset`,
  `thrum-cook`, `thrum-asset-gpu`), with bounded staging, tripwires and the Chrome client added by 8 November.
  [G5 decision](../../design/decisions/G5-CONTENT-ADDRESSED-LOOP.md);
  [evidence](../../../.orchestrate/evidence/integration/G5-CONTENT-ADDRESSED-LOOP-2026-11-06.md). The direct draw path is
  [COOKED-DRAW](../COOKED-DRAW/PLAN.md) M1.
- 2026-11-13 Planned from the lead's task, quoted in the design, and the brief in the module list. Three
  milestones: leases for other modules with the staging failure test (after `APPLE-PRESENTATION:M2`), cooked
  mesh rows with live replacement (after `CULLING:M3`), and the close of G5 in the running valley (after
  `APPLE-PRESENTATION:M3`).
- 2026-11-13 Planner's decisions. A lease offers a set only after the frame that recorded its last copy is
  submitted, so consumers need no order inside a frame. One residency uploads for every consumer. Row replacement
  is built in `CULLING`'s route by this module's builder under a seam ruling in the module list, with a fresh
  scene as its exact oracle and a history-reset frame at the switch. Sprite-sheet and font products, a cook-time
  volume atlas and an iPhone volume encoding are named as later asks and not built.
- 2026-11-13 Researched: Unreal's per-frame streaming caps and RDG external textures, Bevy's mesh allocator,
  Chrome 139's sliced-3D compressed textures. Read the Broadsides cloud asset contract at `b4d8250e6` for what
  `CLOUDS` will hold (twelve 128³ R8 volumes); nothing was lifted.
- 2026-11-13 Checks. The done-when file passed the loop's validator. Each new test and Chrome check was run by
  hand and fails as written, before the work exists. The loop's own items-only dry run waited on the `gpu` lock a
  builder held and was stopped. The verifier, the tripwire benches and the shipping-link scan are existing
  commands that pass today; they were parsed as shell and not run, because they need release builds, the shared
  GPU and Chrome.
- 2026-11-13 The design still needs its review; the planner could not start one.
- 2026-11-13 [Design review](../../../.orchestrate/evidence/CONTENT-LOOP/design-review.md) of `8d09e6b4`: changes requested, two
  Must Fix findings and three suggestions. Both findings were checked against the code and are right.
- 2026-11-13 MF1 resolved by narrowing the claim, not by building source admission. M3.7 promised that a "partial
  change set keeps the previous set"; the watcher and cooker cannot know where an external save ends, and the G5
  decision already records that. The design now says what a publication promises and what it does not; M3.7
  claims presentation-only reading and that an incomplete save converges on a fresh cook of the finished sources,
  with a new `thrum-cook` test. M3.8 and M3.9 name the limit. C05 is unchanged; the reading is an assumption for
  the owner.
- 2026-11-13 MF2 resolved by matching the proof to the host. M2.3 asked for a frame encoded before a row switch
  and submitted after it, which the exclusive encoded-frame token makes impossible. The item now proves a
  discarded switch frame and a newer edit superseding an unswitched replacement, and asks that every write and
  switch go through the host. The design drops "the case the builder must fence".
- 2026-11-13 Suggestions, all three taken. S1: the lease's change signal became a serial the consumer compares
  and commits in `submitted`, so a discarded or capture frame cannot lose a change (design rule 5, M1.3, M1.7,
  M1.8, the module list's lease line). S2: M3.3 says a stall this module causes at the claimed sizes fails; the
  larger-size figure is a record. S3: the design says each reader switches whole in a frame of its own, with the
  coupled cases named and a second assumption for the owner.
- 2026-11-13 The changed design needs a second review; the planner could not start one.
- 2026-11-13 [Second design review](../../../.orchestrate/evidence/CONTENT-LOOP/design-review.md) of `a0620453`: changes
  requested, one Must Fix finding (MF3) and one suggestion (S4). MF1, MF2 and S1 to S3 were found resolved. MF3
  is right: the revision let placements, leases and rows switch in frames of their own and deferred C05's one
  switch to source admission.
- 2026-11-13 MF3 resolved by meeting C05 as written, with no contract change and no owner decision. Residency now
  owns one publication per generation. Each reader prepares under its own bound without showing; the publication
  is ready when the slowest reader is; one frame then switches placements, leases and rows together, tentatively,
  and commits for all at submit. A ready publication is not superseded, which fixes the frame's generation
  before any reader records and so needs no order between contributions. A publication one reader cannot take is
  refused for every reader. Cost: one frame of latency for placements beside a lease, and the row write's frames
  for a mesh entities draw. A scene with only placements is unchanged, so no retained image moves.
- 2026-11-13 Items changed for MF3. New coupled-reader proofs M1.10 (a texture on a placement and in a lease) and
  M2.9 (a mesh placed and as a row, with a write of several frames and an arena refusal). M1.2 reworded for the
  shared switch frame; M1.5 refuses a publication for placements and leases alike. M2.3 was rewritten because a
  ready replacement can no longer be superseded: it now proves a newer edit behind a discarded switch frame, and
  supersession while the replacement is still being written. M3.1 to M3.4 run three edits, two of them to a
  product read through two paths, and M3.1 and M3.3 assert one generation per frame across readers.
- 2026-11-13 S4 taken: the design says which layer keeps the last good content, the manifest for a fault the
  cooker finds and residency's resident generation for one the running game finds. Also fixed while there: a
  lease's CPU reader takes the product the lease names, not `HEAD`; a row switch committed by a capture frame
  keeps its history reset for the next frame that advances history.
- 2026-11-13 Module list: a content-publication interface was added, the lease and entity-visibility lines and
  the M2 seam ruling now name the shared switch frame. `CULLING`'s items do not change.
- 2026-11-13 Researched for MF3: Unreal's reimport recreates the render state of every component using a mesh
  under one scope; Bevy extracts changed assets at one point per frame and defers what exceeds a byte budget.
  Checks: the done-when file passed the loop's validator, `./dev check-docs` passed, and the two test commands
  the new items use fail as written. No number was added to any item.
- 2026-11-13 The changed design needs a third review; the planner could not start one.
- 2026-11-13 Fixed M1.3's overlapping-edit reuse defect from the [M1 review](../../../.orchestrate/evidence/CONTENT-LOOP/M1-review.md)
  in `f3099f6d`. Upload plans retain their resident HEAD; plans prepared behind a protected ready publication
  are replanned after its switch, before recording copies. Native and fetched preparation share the rule.
  Verified on this Mac's Metal device: all three lease tests passed, including both profiles, both contribution
  orders and native/fetched overlapping edits; Clippy passed. The full exact verifier passed both native
  matrices and all four Chrome sets (977.48 seconds). [Compact proof](../../../.orchestrate/evidence/CONTENT-LOOP/M1.md#overlapping-edit-repair).
- 2026-11-13 The repository gate exposed 27 historical evidence links left pointing to `ACCEPTED.json`
  after the plan migration. Retargeted only those links to `RECORD.json`, which owns the cited briefs and
  human feedback. `./dev check-docs` passed (774 Markdown files, 4,955 links); review prose and verdicts are unchanged.
- 2026-11-13 The overlap repair and migration links merged as `ea58db51`, after the repository gate passed.
  Reviewing M1.5's full refusal statement then found that cached textures skipped use-dimension validation.
  `011521f8` centralizes that validation for both cached and newly mapped textures. The stronger Metal fault
  test passed: a manifest assertion proves the invalid volume request reuses the placement's resident 2D
  product, and the whole publication is refused. Clippy passed. [Proof](../../../.orchestrate/evidence/CONTENT-LOOP/M1.md#overlapping-edit-repair).
- 2026-11-13 Complete candidate `fa1077748324f157223291c3c0ae7f1e7db07796`: the script's M1 items-only
  check passed all nine automated items on Metal and hardware Chrome WebGPU. Native lease, cached-product
  refusal, device replacement, coupled-reader and fetched-store checks passed. Both native baseline matrices
  and all four Chrome sets passed in 908.23 seconds, with covered-content key
  `044f2d2a852963ef343c302e9e1087434b43755e7e829186c861390f13affbc3`.
  The public guide and generic lease surface still satisfy M1.8; no interface or retained image changed.
- 2026-11-16 M4 planned, ahead of M2: the watcher scans its source tree on its own clock. The lead's task:
  "Find whether it is a real defect in the cooker's watcher or a timing-dependent test, and get it fixed fast
  ... Do not weaken what the test proves." It is a defect. With `fseventsd` at a full core, 12 of 240 runs
  missed the test's ten seconds and 8 of those saves were unreported after 60, with no notice of loss; a 500 ms
  scan missed none in 240 ([diagnosis](../../../.orchestrate/evidence/CONTENT-LOOP/M4-diagnosis.md)). No test-only fix was
  made: a longer deadline leaves the store wrong. M1's checklist left the plan for its review link. The design
  has not been reviewed since this change, and no builder starts M4 until a review returns Design Approved.
- 2026-11-17 M2 joins bounded cooked-row writes to residency's submitted publication, including repeated
  products, discarded switches and store epochs. Native fresh-scene equalities and hardware Chrome passed;
  their target records and the measured 1 MiB row-write bound are in the [M2 evidence](../../../.orchestrate/evidence/CONTENT-LOOP/M2.md).
  A rebuilt merged `ec02ebff3` supplied 382 complete realtime Metal images of both edits during a pan.
  Inspected consecutive whole frames and native crops show each visible rock and its shadow switching
  together, without missing or mixed meshes. Bulk preview/source recovery was hash-verified locally.
  No display cadence or TAAU qualification is claimed; exact images use the shared main-branch check.
- 2026-11-17 M2 review repair in `8a5fcd792`: visual publication now retains the live arena together
  with its writer, allocator and offered switch, and refreshes the replacement's bindings and culling tables.
  A replacement-device candidate whose row snapshot predates a commit is refused without replacing the host.
  Verified on Metal: all eight game tests passed, including twelve exact fresh-scene rebuild cases across
  Direct, Frustum and Occlusion, later shrink edits, and stale-device refusal/recovery. The detached-extent
  regression and scoped Clippy passed. The varied-normal conversion oracle was strengthened as suggested.
  [Repair evidence and logs](../../../.orchestrate/evidence/CONTENT-LOOP/M2/repair/README.md); no reference or comparison was loosened.
  The merge size gate required moving the unchanged host methods into the mesh-row module; repo checks and Clippy passed.
- 2026-11-18 Planner, from the owner's 17 November decision to leave Nanite-class geometry until after V1 if
  nothing forces rework: the design gains three promises under
  [what later modules will ask](DESIGN.md#what-later-modules-will-ask). Products always carry their meshlet
  sections, a row keeps its product's order and hash, and cluster facts arrive by a container and cooker bump.
  A version field in `MeshletBounds` was rejected: the container already versions it
  ([the decision](../../design/decisions/POST-V1-FOUNDATIONS.md)). No item, code or product byte changes. The
  design review is owed.
- 2026-11-19 M3. The watched valley uses the same publication for placements, cooked mesh rows and two lease readers.
  Metal and hardware Chrome frame records and eight-frame T2 excerpts show the three whole switches under TAAU.
  The ordinary Chrome windows stayed within the steady callback maximum. A larger R8 volume first missed a callback
  at 256³ in the size probe. Five failure cases retained the previous pixels through mapped and fetched readers.
  The preview convergence test and shipping scan passed. G5 scope, the maturity ledger and creator instructions
  record the preview boundary and measurement limits. [Evidence](../../../.orchestrate/evidence/CONTENT-LOOP/M3.md)
- 2026-11-19 M3 check repair. A sample of the failing watcher test caught the Mac blocked in native notice
  registration before its first cook. The watcher now registers and tears down native notices on a worker.
  The initial cook and periodic sweep keep publishing while registration is pending. A regression test holds
  registration open through startup, a saved edit and shutdown, and compares the edit with a fresh cook.
  [Diagnosis and verification](../../../.orchestrate/evidence/CONTENT-LOOP/M3.md#watcher-startup-repair)
- 2026-11-19 M3.8 review repair. Reconciled the G5 decision with the cooked index upload, automatic indexed
  selection and the opt-in Apple tile mesh stages. The decision now distinguishes the portable Metal and Chrome
  edit proof from earlier simulator function and mesh-stage proof. Fixed the maturity ledger's M3 evidence link.
  [Source audit and target coverage](../../../.orchestrate/evidence/CONTENT-LOOP/M3.md#g5-decision-repair)

- 2026-11-23 M4 planning archive. The watcher diagnosis reproduced lost notices while `fseventsd` was busy.
  The regression checks use `missed_notices`, `notice_alone`, `quiet_tree` and `settling_save` filters, and
  M4.3 runs the existing edited-source test. [Diagnosis](../../../.orchestrate/evidence/CONTENT-LOOP/M4-diagnosis.md)
  and [diagnostic](../../../.orchestrate/evidence/CONTENT-LOOP/M4/watch-diagnostic.rs).

## M5 workspace timing baseline

- 2026-11-23 These are the cases from the passing `747909d1c` workspace check, with seconds from that run.

| Seconds | Test |
|---:|---|
| 8.991 | `v1-game::it cooked_rows_gpu::supersession_discarded_protected_switch_and_retired_space_reuse` |
| 8.104 | `v1-game::cooked_assets_gpu a_newer_publication_supersedes_an_upload_still_being_filled` |

- 2026-11-23 M5 keeps both regressions in the fast tier with smaller cooked products and 64×64 targets.
  The row test retained exact submitted-frame checks through supersession, a discarded protected switch
  and retired-space reuse. The volume test observed the full staging ring before supersession on both
  indexed draw paths. The first Metal batch passed in 3.947 s for rows and 0.934 s for volume. Individual
  runs took 5.490 s and 1.911 s under builder load.
  [Timing and coverage](../../../.orchestrate/evidence/CONTENT-LOOP/M5/README.md)

- 2026-11-26 Planner, unblocking `SHOWCASE` WP7 (Blocked, needs a dependency;
  [its handoff](../../../.orchestrate/evidence/SHOWCASE/WP7-handoff.md)). Took `SHOWCASE`'s proposal of the same
  day: residency reports the manifest hash of the publication it is drawing beside the generation, written at
  the switch's commit. New WP6 with one item; `SHOWCASE` WP7 depends on it. The game's reports that carry the
  hash stay `SHOWCASE`'s. WP1 to WP5 are Done and unchanged.
  [The design section](DESIGN.md#the-drawn-publications-identity-wp6)

## WP6 drawn publication identity

- 2026-11-26 Residency publishes the generation and manifest hash from the prepared `Head` under one stats
  lock at the switch submission. The existing rebuild clears both together.
- WP6.1 passed on Metal. Two stores reported distinct hashes at generation 1. An edit and discarded switch
  preserved the old pair until submission, and a fetched publication reported the pair from its verified head.
  [Metal test output and source audit](../../../.orchestrate/evidence/CONTENT-LOOP/WP6/README.md)

- 2026-12-01 Planned WP7 after the discard test passed at 15:29 and failed at 15:42 on `920af08721e1`
  at “part of the edit was committed”. The revision changed only the status page. The native loader
  reports the generation before posting and filling it, so a submitted frame can legally copy zero bytes.
  WP7 synchronizes both fixtures on filled staging before comparing the discard and control hosts.

- 2026-12-01 WP7 design review, Must Fix 1. The design and WP7.1 now compare each host's sum of
  `last_frame_copy_bytes` over submitted frames from the first compared submission through the switch.
  This exposes extra bytes submitted on retry even when both swaps report the same planned size.

## WP7 discard comparison

- 2026-12-01 The fixture waits for both mapped-store loaders to fully queue the same edit based on the
  drawn generation. The completion observation is enabled through the game's test dependency. A small
  initial publication and the test kit's 64×64 target keep the comparison in the fast tier under load.
- WP7.1 passed on Apple M3 Max Metal. Both hosts switched on paired submission four on the direct and
  indirect paths. Each path witnessed the final-copy discard and produced equal submitted copy-byte
  totals, equal upload frame counts and byte-identical final pixels.
  [Metal output and source audit](../../../.orchestrate/evidence/CONTENT-LOOP/WP7/README.md)
- 2026-12-02 The isolated merge candidate passed WP7.1, but the neighboring fetched/mapped parity
  guard exceeded the gate's ten-second cutoff twice. The parity fixture now uses the kit's small
  target and steps the same world clock without rendering until a common eight-frame tail. Both indexed
  paths still check the portable texture selection and compare full-target pixels. The focused Metal
  parity run passed in 1.201 s. [Evidence](../../../.orchestrate/evidence/CONTENT-LOOP/WP7/metal-parity-tail-dec02.log)

## WP8 test folders

- 2026-12-03 Planned WP8 at the lead's request: 153 `thrum-lent-*` folders (19 GB) had piled up in the
  system temporary folder in two days. The cases remove their folder only in their last statement, so each
  failed or killed case left one. The retained logs of 2 and 3 December hold 20 failed lent-product cases
  in merge checks and 45 stopped at the ten-second timeout in main checks. WP8 covers the failures. A
  killed process cannot clean up, so the timeouts were reported to the lead for `TEST-SUPPORT`, with the
  1,965 other `thrum-*` folders (23.6 GB) that kit scratch folders and other tests had left the same way.

- 2026-12-03 Revised WP8 for [design review Must Fix 1](../../../.orchestrate/evidence/CONTENT-LOOP/design-review.md).
  The four guard conversions can land first. TEST-SUPPORT WP8.1 now owns and proves cleanup when the runner kills a case.
  Took the review suggestion to check guard lifetime and preservation of the 14 cases' assertions directly.
  The kit already exercises recursive removal on unwind.

- 2026-12-03 Built WP8.1: Scratch owns the four roots. A test-only drain joins retired store loaders
  before Scratch drops, without making retirement wait in the host or changing any cooked-content assertion.
  Verified all 14 cases and an empty temporary folder on Mac Metal, plus the kit's unwind check.
  Runner termination remains TEST-SUPPORT WP8.1. [Evidence](../../../.orchestrate/evidence/CONTENT-LOOP/WP8/README.md)

- 2026-12-03 Planned WP9 for the two close SHOWCASE rocks. One optional base-colour view participates in the cooked row publication. The shared renderer and content ownership is recorded in the [ruling](../ARCHITECTURE.md#row-base-colour).

- 2026-12-03 WP9 design review, Must Fix 1. The shared ruling and both designs assign row binding
  selection in the main and secondary bucket draws to WP9. WP9.1 compares one row from the same
  camera before a texture edit and on its submitted switch frame. Took the filtering suggestion so
  the SHOWCASE builder has a specific sampling reference for the rocks, linear within and between mips
  as on cooked placements. [Review](../../../.orchestrate/evidence/CONTENT-LOOP/design-review.md)
- 2026-12-03 WP9 design review, Must Fix 2. Device preparation resolves the row binding from the
  committed manifest for the new device. Takeover validates that snapshot even when geometry is
  unchanged. WP9.1 distinguishes the two patterns and checks the drawn identity after stale-candidate
  refusal and on the first row drawn by the fresh replacement.

- 2026-12-03 Built WP9.1. The bucket draws share a device-local row material prepared from residency's
  publication, and recovery restages the committed manifest before following HEAD. On portable Metal the
  mapped and fetched fixtures verified expected UV colours in both views, no geometry writes on a texture-only
  edit, stale-device refusal, first visible frame recovery, and exact old/new pixels through a discarded switch.
  Production art and other device routes remain unqualified here. [Evidence](../../../.orchestrate/evidence/CONTENT-LOOP/WP9/README.md)

- 2026-12-03 WP9 review fix. A committed restore keeps priority until it draws or is refused.
  A refusal releases the mapped and fetched loaders to follow the live source without retrying the
  failed publication. On Metal, both sources drew the first correction after device texture-limit
  refusal and an injected staging-fill failure. Both views matched a fresh host on that device,
  with the correction's drawn identity, and the original switch and recovery cases still pass.
  [Metal evidence](../../../.orchestrate/evidence/CONTENT-LOOP/WP9/fix-1/README.md)

- 2026-12-03 WP9 second review fix. When a same-device route starts with empty residency, the bound row
  no longer draws inherited material while its identity is absent. Returning to Maps keeps both when
  residency retains them. If a geometry edit wins while a new ray arena is prepared, takeover
  refreshes that arena from committed geometry. Metal verified both delivery routes and matched the
  first visible edited frame on the ray route to a fresh host in both views.
  [Metal evidence](../../../.orchestrate/evidence/CONTENT-LOOP/WP9/fix-2/README.md)

- 2026-12-04 “terrain and scenery streaming at racing speed” (planning request). WP10 adds region demand and safe activation over the existing cook and upload paths after SHOWCASE WP8.

- 2026-12-04 WP10 design review, Must Fix 1. WP10.1 now follows a rival beyond the solo camera's demand.
  Its approach must request missing fixed collision before entry, and its crossing must find the new
  region's ground within the declared budgets.
- 2026-12-04 WP10 design review, Must Fix 2. WP10.1 now rewinds across a delayed fetch with collision
  already cached. The replay must match the live opening tick and the mover's committed state on each
  held tick through the crossing.

- 2026-12-05 The [forest goal](../../design/NEXT-GOAL-FOREST-SHOWCASE.md) puts the racer after forest delivery. Added the SHOWCASE WP17 dependency.
- 2026-12-05 FAUNA design review 2, Must Fix 1. The whole-publication refusal rule now names the invalid cooked skin replacement exercised by FAUNA WP1.3.

- 2026-12-05 Added WP11 ahead of racer streaming. It binds a shared linear detail texture to the cooked placement publication for COOKED-DRAW WP2 and the forest walk.

- 2026-12-05 WP11 design review, Must Fix 1. Placement detail requires the mip chain through 1×1.
  WP11.1 pairs a valid base-colour edit with a linear 8×8 detail texture containing only its base level.
  WP11.2 traces both loaders to verify that refusal keeps the previous publication and base colour drawn.

- 2026-12-05 Built WP11. The placement's optional detail normal resolves with its mesh and base colour
  and shares one resident image by hash. On Metal, Apple ASTC and portable each staged one complete mip
  chain for two placements. Both sources kept the old pixels after missing, sRGB and incomplete
  detail. After a discarded switch they submitted the mesh, base colour and detail together.
  COOKED-DRAW WP2 owns the authored visual witness. [Evidence](../../../.orchestrate/evidence/CONTENT-LOOP/WP11/README.md)
- 2026-12-13 From the lead, 13 December 2026, on the code review of 12 December: "The outcome is work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those modules' unfinished feature work." Planned WP12 ahead of WP10 for findings AS3-2 and AS3-1 ([track 12](../ARCHITECTURE.md#track-12-the-code-review-of-12-december)): `thrum-cook cook` exits
  nonzero when an asset fails, and the action key takes its library versions from the lockfile, with the
  container format and a recipe version for each product kind held by golden tests. Not planned here: R3-1 (the
  live mesh arena reserves about 8 GiB on the default Mac profile), the review's top finding, which is in the
  track's second round for this module's planner. One assumption added.
- 2026-12-13 From the lead, round two of the code review of 12 December: "Plan work packages that fix this module's must-fix findings, placed ahead of its unfinished feature work." Planned WP13 after WP12 and ahead of WP10 for R3-1, which stands on main at `a24cb27b9`.
  [The design](DESIGN.md#the-live-arenas-reservation-wp13) holds the rule and why growing the arena live was
  ruled out. No medium finding shares the fix: R3-5, R3-3 and AS2-4 wait for the medium round. One assumption added.
- 2026-12-13 Owner: “Re-plan WP10 so that it serves that consumer, as well as the racer case it was written for, with dependencies that can run without SHOWCASE. Split it where one builder session couldn't prove it.”
  “Don't place this ahead of round one's guardrail work packages.” After WP12 and WP13, WP14–WP19 deliver
  the shared loader and valley V09/V10 walk. WP10 retains the racer proof and downstream dependency ID.
  The [design](DESIGN.md#follow-up-for-the-owning-planners) names the other modules' work.

- 2026-12-13 Moved completed G5 scheduling notes out of the plan. WP1 provided leases ahead of
  the sea and cloud passes. WP2 included live edits to entity rows. WP3 judged edits after TAAU.
  G5 left CAS garbage collection, layered EAC volumes, parameter products and iPhone volume encoding
  outside its gate. WP5–WP9 and WP11 now link directly to their recorded reviews.

- 2026-12-13 Built WP12. One-shot cooks report failed assets and exit 1 after publishing the
  successful products. The cloud and environment proof scripts rerun the incremental cook before
  using a scratch store. Action keys use the locked library versions, container format and kind
  version. On the Mac, the CLI and all 11 kind goldens passed, and a pre-WP12 store recooked once
  before reusing its new actions. [Evidence](../../../.orchestrate/evidence/CONTENT-LOOP/WP12/README.md)

- 2026-12-13 External valley report at `dac9f35f4`. “Plan the fixes ahead of other unstarted feature work, behind round one.”
  “A Khronos-valid, application-specific vertex attribute (a leading underscore, `_WIND`) made the glTF import reject the whole mesh as an invalid semantic.”
  “`sword.cutout.png` and `sword.linear.png` collided on one logical name.” WP20 follows the review repairs.
  After VEGETATION WP6, WP21 supplies wind for WP7 and WP22 supplies signed tangents and normals for WP8.
- 2026-12-13 “Check that WP12's items cover a partial publish, with a machine-readable result that tells full success from a partial publish, because the valley's SDK automation will read it.”
  WP12.1 covers the exit and good product. Added only WP12.3 for the missing structured result.

- 2026-12-13 WP12.3 added version 1 of the one-shot JSON result and documented success and
  partial examples in the cooker README. All three [Mac checks](../../../.orchestrate/evidence/CONTENT-LOOP/WP12/all-items.json)
  passed. The CLI test reopened the store after success, unchanged success, partial publication
  and repeated failure, checking the edit and the broken texture's last good product.

- 2026-12-13 WP12 review repair. Ray launch and showcase cost recheck the cook. Sweep and
  lifecycle require successful preparation tied to the stores. The Mac probe stopped retries
  before drawing. Mesh and font failed with replacement pins alone and passed with matching
  recipe versions derived from those pins. All three [Mac item checks](../../../.orchestrate/evidence/CONTENT-LOOP/WP12/repair.md)
  passed. The separate branch check timed out after compiling workspace tests.

- 2026-12-14 User via the lead, “The goal: a developer authoring a valley gets ground that holds up both at 50 cm and across the whole valley, within the same residency budget.” “Put it ahead of other unstarted feature work, behind round one.”
  [Shared order](../ARCHITECTURE.md#walking-scale-terrain-materials). WP23 Tiles share filtered maps and repeating layers within one texture budget.

- 2026-12-14 User via the lead, “The SDK exposes the texture profiles the live device will actually sample, early enough to choose a download.” “The game can opt into native compression where it is supported.” “A device replacement, after loss or recovery, may change that choice, and the game finds out.” “A failure names the logical product that was unavailable and the profiles that were tried.” “Put it ahead of other unstarted feature work, behind round one.”
  WP24 follows WP12 and the remaining round-one gates. [Integration requests](DESIGN.md#browser-texture-selection-wp24) go to GAME-SDK and PLATFORM-RUNTIME-WEB. Use engine fixtures only.
  Occupied slots show backpressure. Ask PLATFORM-RUNTIME-WEB to compare submission, completion and slot release with diagnostics off before proposing a pacing change. Route empty direct Sun draws to COOKED-DRAW for a separate warning fix. Preserve cascade clears, other casters and indirect draws.

- 2026-12-14 WP23.2 design review, Must Fix 1. A separate model could hide early credit for an old chain.
  The CPU replay now requires WP11’s production admission and retirement accounting. It checks exact overlap
  fit and refusal one byte over with the submitted set and charges intact. The model supplies expected totals only.

- 2026-12-18 WP24 built. Verified on Metal and hardware Chrome ([proof record](../../../.orchestrate/evidence/CONTENT-LOOP/WP24/summary.md)):
  one `ProfileChoice` per device generation feeds download and loader, ASTC-only and BC-only placements draw
  their fetched hash in their own format, and misses name reader, product and ordered attempts. The WP24
  Metal checks share one device case to hold the device-test count. Not shown: other browsers and GPUs.

- 2026-12-18 WP24 review repair, Must Fix 1. Established: a row or skin made the new device restore the old
  device's fetch, which its choice refused, so the feed was never read. The restore now takes the feed's fetch of
  the same publication for this choice, or yields once the client has moved on. Recovery runs on a placement, a
  row and a skin, with an edit landing during loss; with the fix disabled the row and skin stall
  ([repair](../../../.orchestrate/evidence/CONTENT-LOOP/WP24/repair/summary.md)).
- 2026-12-19 Owner via the lead, in the lead's words: "The owner wants the maturity ledger, docs/design/maturity.json, brought up to date with what has shipped ... Compare the ledger with the records of Done work packages and the code on main ... claim nothing that a record does not prove. Where a capability's status can only be settled by a measurement or a sitting, plan that as a work package in the owning module instead of guessing."
  - WP1, WP2, WP4 to WP8, WP12 and WP24 (the texture choice) had no entry and are now under `work_package_records`. Row F4 reads partial with a `status_record`, and its `i2a_*` entries are marked as history: their crates left main on 5 November. No work package or item of this module changed.
- 2026-12-20 User, as the lead gave it: "Ok fold this all into the orchestrator plan". [Track 15](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) adds WP25 (breakable models, the brief's H23) and WP26 (lightmap layout, I3), both with items and ahead of WP23, which waits for `GAME-SDK` WP86. WP27 to WP32 are headings. The ordinary cook's bytes and keys do not change, and the layout step runs only on request, from the owner's words: "I don't want baking to slow down the development experience at all." No existing item changed.
- 2026-12-20 WP26 design review, Must Fix 1. The explicit layout key now binds each instance to its mesh
  content and world transform. WP26.2 checks replacement and scaling separately, with the original cache
  and a fresh one. Both layouts must allocate distinct regions and meet the density bound for the edited scene.
- 2026-12-20 WP26 design review, Must Fix 2. WP26.1 requires a half-resolution mip on a large square chart.
  A checkerboard distinguishes filtering from point sampling. A second fill checks that neighbouring values
  stay out through every declared level. Small charts can still stop earlier.

- 2026-12-20 WP25 adds an explicit cook for named, axis-aligned solid cuboids and a neighbouring bond
  file. The caller keeps the content address and opens it through thrum-asset. WP25.1 passed on Mac CPU
  for a six-block wall and four planks on two supports, including intact mass and centre, byte stability
  and named refusals. WP25.2 matched all seven ordinary product hashes captured before the change.
  Proof is in [.orchestrate/evidence/CONTENT-LOOP/WP25](../../../.orchestrate/evidence/CONTENT-LOOP/WP25/).
  DYNAMICS-3D WP12 owns breaking at runtime.

- 2026-12-21 WP26 adds an explicit lightmap layout product (`thrum_asset::lightmap_layout::LightmapLayout`)
  and cooker entry point (`thrum_cook::lightmap::request_layout` and `mip_chain`), cached under
  `lightmap-layout/` outside the ordinary cook. Verified on Mac CPU: WP26.1 passed across all five
  fixtures (room, two transformed instances, overlapping material UVs, 40 small pieces and an oversized
  multi-atlas scene), unchanged material UV bytes, at most one chart per texel including padding,
  minimum 2×2 interiors, 25% density bound, and level-1 checkerboard averaging plus multi-level chart
  isolation. WP26.2 passed key invalidation for identity replacement and edge doubling (cached vs empty

  cache), identical ordinary cook bytes/action keys/input scans before, after and after deleting the
  layout product, and repo-wide audit confirming no ordinary cook, watcher, dev server or tool command
  calls the layout step. Proof is in
  [.orchestrate/evidence/CONTENT-LOOP/WP26](../../../.orchestrate/evidence/CONTENT-LOOP/WP26/).
  LIGHT-BAKING reads the layout; no baking or GPU work runs here.

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP13 moves ahead of WP23, which waits for GAME-SDK WP86. The release needs WP13 in a visitor's browser. No item changed.

- 2026-12-22 WP13 sizes a live arena's two buffers from the scene's rows: twice their bytes plus 16 MiB, or the declared
  capacity, within the device's binding limit. Verified on Mac Metal: the exit scene on the default profile reported
  8,589,934,572 reserved bytes before and 33,777,856 after; the report is the size of the buffers created on both
  profiles; every `cooked_rows_gpu` case passes. `CookedRows` keeps its signatures. A refused or retired range at the
  arena's end now joins the unused space after it, because a tight arena could otherwise refuse an edit that fits. To
  hold the device-test count, two existing device tests carry the new cases under `live_reservation` names. Not run:
  Chrome. Probable: a browser game that prepares its host on loading rows and then fetches more than about 16 MiB of
  vertices or indices is refused until it declares a capacity on the loading reader
  ([summary](../../../.orchestrate/evidence/CONTENT-LOOP/WP13/summary.md)).
