# APPLE-TILE log

- 2026-12-21 WP20 fix round 1 resolved all three review findings and suggestions on `build/apple-tile`.
  Replaced `select_default_producers` with `resolve_latest_producers` in `graph.rs`, fixed `simulate`
  ordering against `Opaque`, and wired WP20.1 CPU tests directly through `scene_graph` and `after_opaque`.
  Fixed occlusion-culling `prepass_depth`, added `encode_contributed_with_observation` and `encode_surface_for`
  for MetalFX/native/interface coordination, and upgraded the Metal guard to check WP3 coverage, forward
  groups 0–1, exact disabled HAL counters, unselected Apple Tile day draws, overlap refusal and occlusion+MetalFX.
  [WP20 evidence](../../../.orchestrate/evidence/APPLE-TILE/WP20/README.md).

- 2026-11-17 M12's first implementation checkpoint merged as `47989904d` through the full repository gate.
  Added optional actual light-list readback, omission controls and a cooked simulator lifecycle movie.
  The final cost bench includes the engine present consumer and the existing generation creation ledger.
  Scoped native/Wasm Clippy and structure checks pass; preliminary thermal runs are descriptive, unpromoted.
  Final merged target proofs and the attended D12.3 access requirement remain in the [M12 record](../../../.orchestrate/evidence/APPLE-TILE/M12/README.md).

- 2026-11-17 M12 adds a paired integrated recipe cost bench using the existing GPU gate and game facade.
  The 10,000-entity smoke produces 1,500 movers and unchanged 288,000-byte updates with zero pending frames.
  Both extents, A/A/alternating order, visibility, tap OFF/ON and sustained thermal/load arms are scripted.
  Validation is included in upload/encode, not independently timed; no promotion or observer-writer claim.
  Final target evidence and remaining attended access are tracked in the [M12 record](../../../.orchestrate/evidence/APPLE-TILE/M12/README.md).

- 2026-11-16 M10 attended window proof completed on clean merged source `3d823c638`.
  Both recipes retain matched Sun/night/noon OS/T2 stills, ordinary E/Q response,
  window zoom/restoration and OS-video generation replacement recovery.
  Lease generations advance 2 to 3; subsequent accepted yaw reaches 36 degrees.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/window-3d823c638/README.md) records full sources,
  CUA actions, measured geometry and the fixed-canvas movie limitation.
  D10.1–D10.4 retain their target proofs. No cadence or performance qualification is claimed.

- 2026-11-14 M3 integration closeout confirms official merge `8bf0515a` after the repository gate passed.
  Refreshed both-recipe native and Chrome route/cut/night/stall/resize captures and all 15 focused tests pass.
  The integrated artifacts match SEA M1's actual-target exact oracle run, with reuse explicitly attributed.
  Builder inspected all chronological strips and selected full frames. [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M3-resume/integration/README.md)
  separates these results from unmeasured panel cadence, performance and current OS-window function.

- 2026-11-14 Resumed M3 after the owner moved D3.5 to a later milestone. No engine change was needed.
  Clean source e41686a0 passes 42 native exact comparisons and 1,924 Chrome exact frames; 15 focused input/timing
  tests and fresh both-recipe/native plus Chrome day/night/resize source verification pass. Inspected full frames,
  native detail, complete elapsed-time strips and the composed Chrome letterbox. The disk and observer-export
  refusals are retained separately from successful retries. D3.1–D3.4 builder proofs pass; M3 stays in progress
  for official integration/checks and independent lead review. No cadence or performance promotion.
  [Current evidence](../../../.orchestrate/evidence/APPLE-TILE/M3-resume/README.md).

- 2026-11-11 Resumed after the planner's D0.2 correction and lead unblock. Re-audited the retained `03bc878a` Mac/Chrome proof, all promoted hashes, fixed repeats, omission failures and complete realtime source accounting. Renderer/shaders/capture/cooked inputs are unchanged; the intervening app Config move is verbatim and Creator SkyGame changes use a separate consumer. The current named Metal creation check, actual Chrome moving command and full repository check pass. Re-recorded D0.1–D0.5 as pass and claimed M0 for lead review. The earlier linear-stride metadata erratum remains explicit in [the evidence](../../../.orchestrate/evidence/render/apple-tile-m0/README.md).

- 2026-11-11 Planner settled the M0 builder's scope question (the `blocked` note at `21ad4609`). D0.2's statement
  claimed the native copy/select witness was exact against its twin, while the approved design, D10.1 and D10.2 give
  that witness to M10. [Full entry](../../../.orchestrate/evidence/APPLE-TILE/log-entries.md#entry-1).

- 2026-11-11 Resumed after owner storage cleanup. Implemented the shared T2 scene-linear tap, actual exposure-word provenance, cooked runtime route, prepared variant case and one-command M0 qualification. The successful command records exact Mac repeats, complete source verification, present/letterbox controls and all omission failures. Actual Chrome retains 481 exact pre-change/current submitted frames. D0.1/D0.5 pass alongside D0.3/D0.4. D0.2’s ordinary proof is complete, while its native witness wording conflicts with D10.1’s first-fixture assignment. The named milestone checks and full repository check pass. Requested scope clarification and kept M0/D0.2 open. See [the M0 record](../../../.orchestrate/evidence/render/apple-tile-m0/README.md). No native provider was added ahead of M10.

- 2026-11-11 Continued M0 implementation despite the capture storage refusal. Added the exact pixel comparator
  for existing PNG/PPM checkpoints and raw RGBA8/RGBA16F exports. All ten retained endpoint repeat comparisons
  passed. A one-byte edited-source control failed with the correct native-coordinate mask/crop. The capture
  suite passed 16 tests, including exact alpha and half-float bit sensitivity. This establishes the comparator's
  pixel behavior; scene-linear tap integration and real renderer omission controls remain pending. Evidence and
  implemented invocation are in [the partial M0 record](../../../.orchestrate/evidence/render/apple-tile-m0/README.md).

- 2026-11-10 M0 builder started from the loop's explicit commission and open JSON state. D0.3's current-revision Metal
  command passed 12 active tests, including pipeline coverage, generation clones, detached attribution and the
  unscoped play guard. D0.4's retained Xcode probe passed inspection with its original limits.
  [Full entry](../../../.orchestrate/evidence/APPLE-TILE/log-entries.md#entry-2).

- 2026-11-09 Lead explicitly recommissioned this scoped re-plan after two failed design reviews. Answered all seven
  second-review findings in the disposition table; cut fused present and M4–M9 instead of adding arithmetic or
  ownership prerequisites. [Full entry](../../../.orchestrate/evidence/APPLE-TILE/log-entries.md#entry-3).

- 2026-11-09 Recorded the lead's park after [design review 2](../../../.orchestrate/evidence/APPLE-TILE/design-review-2.md)
  returned DESIGN CHANGES (7 findings) at `224b58a1`, following the first failed review. Set M0 `state` to
  `parked`; later milestones remain open but cannot start through sequential ordering. Updated only the
  D2.5/D3.5/D12.3 Mac handoff references from M2 to new Mac M3 and incremented M2/M3/M12 `replans` to 2.
  Preserved other definitions/counters and D0.4 evidence: design-review failures are not failed claimed-milestone reviews. No resolution of
  the seven findings is claimed. Restart requires explicit lead recommission of a scoped re-plan and fresh
  independent design approval before build. Decoupled Mac M2 in its owning plan; new Mac M3 alone carries the
  post-G3t dependency, so T2/Mac current-path work can proceed while this module is parked.

- 2026-11-09 Integration read of upstream `8f65fd0d`: the [T2/Mac evidence design review](../../../.orchestrate/evidence/T2-CAPTURE/design-review.md)
  requests changes to capture/windowed-tap and cadence proof. Those findings remain a separate re-plan; this Apple
  tile revision neither approves that prerequisite nor claims to resolve its ten findings. Capture milestones and
  Mac qualification stay open; the dependency order here is unchanged by the review-only upstream commit.

- 2026-11-09 Addressed [all nine findings](../../../.orchestrate/evidence/APPLE-TILE/design-review.md) from the independent `74be9f89`
  review: strengthened Chrome source/dependency/full-resolution baseline proofs; M9 delivers one V2 range authority
  shared with private buckets and preserves two-sided/order semantics; per-slot storage is Apple-only with portable
  upload-byte deltas; replaced global perceptual tolerance with exact mechanism-specific comparisons and
  small-omission controls; mandatory GPU overflow qualification; sustained thermal and validation/admission CPU rows
  for promotion; required M2/M3 functional Mac windows with Mac M2 rerun after M3; explicit resident fallback
  allocation accounting and target-specific capture dependencies for M1; reset D0.3 to open pending actual
  current-revision output. [Full entry](../../../.orchestrate/evidence/APPLE-TILE/log-entries.md#entry-4).

- 2026-11-09 Capture ownership settled in C12/T2-CAPTURE. Added `T2-CAPTURE:M0` to M0 so G3t consumes one
  renderer-owned submitted-output path rather than building a duplicate recorder. M0 stays open with `replans: 1`
  and `fails: 0`; carried item status is unchanged. Scene-linear recipe comparison
  remains G3t work. Independent review of this handoff is owed; no implementation/evidence status changed.

- 2026-11-09 Owner requested the next module while Mac M2 waits for an unlocked display, with no agents. Selected
  G3t from the build order; converted criteria to JSON and reconciled the current consumers. Preserved D0.3/D0.4
  claims and all historical logs; did not inherit milestone completion or scratch-only approvals.
- 2026-11-09 Settled planned producer/consumer contracts before building: retain existing healthy-drop/lost-abandon
  behavior for native work with provider reset; whole raw encoder stays isolated in one submit. Preserve supplied
  normals via private 128-byte transport, scored strongest-32 light overflow and existing V2 determinant authority.
  Removed stale session holds and reverse G4 dependencies by using bounded replacement/fixed-extent proofs; updated
  G4's handoff table. C06/boundary changes need independent design review; no owner-only decision is required.
- 2026-11-09 M0 remains open. Same-native linear-image comparison and complete variants still need implementation;
  existing moving route is retained as smoke proof. Physical traffic rows may stay unmeasured without a screen slot;
  no display or physical-device qualification is promoted. No implementation or other-agent launch in this task.

### Historical reviews (earlier definitions only)

- D0.3 creation-counter seam @ `5550ee34` (landed as `be252c0d`), exact diff and verdicts in
  `tmp/g3t-metal-boundary/NOTES.md`: Thrum Core approved; G5 approved the cooked hunks; G6 agreed the `SceneSurface`
  device type.
- G3t pair @ `86ec3b6b`, brief `tmp/g3t-g4-plans/reviews/g3t-pair.md` (with `common.md`), report
  `tmp/g3t-g4-plans/reviews/g3t-pair-report.md`: changes required (9 required changes). Answered in revision 2;
  see the Log.
- Composed frame across G3t and G4 @ `86ec3b6b`, brief `tmp/g3t-g4-plans/reviews/composed-frame.md`, report
  `tmp/g3t-g4-plans/reviews/composed-frame-report.md`: changes required (14 required changes). Answered in
  revision 2.
- G3t pair re-review @ `c507ad3d`, same brief, report section *Revision 2*: approve with changes (N1–N2 required,
  N3–N7 recommended). All answered in revision 3.
- G4 pair re-review @ `c507ad3d` (interfaces only here): approve with changes; see the G4 plan.
- Composed-frame re-review @ `c507ad3d`: approve with changes; its findings fall on G4 M4 and are answered in the G4
  plan's revision 3.
- Composed frame, exact-revision recheck @ `9938b0d0` (Opus 5.5 medium), brief `tmp/g3t-g4-plans/reviews/composed-frame.md`,
  report `tmp/g3t-g4-plans/reviews/composed-frame-report.md` ("Revision 4 recheck"): approve with changes (one leftover
  always-submitted rule, three small gaps). All applied in revision 4a.
- Archive review of revision 5 @ `16c5d8f7` (Opus 5.5 medium), report `tmp/g3t-g4-plans/reviews/composed-frame-report.md`
  ("Revision 5 archive review"): changes required (sizes buffer for all runtime-sized arrays, per-pipeline cook keys,
  cache patch scope, per-device archives, sizing). All applied in revision 5a.


### Earlier plan log


- 2026-11-07 Revision 1 drafted for Thrum Core's G3t/G4 commission.
- 2026-11-07 Revision 2 answers the G3t pair review and the composed-frame review:.
  [Full entry](../../../.orchestrate/evidence/APPLE-TILE/log-entries.md#entry-5).
- 2026-11-07 Revision 3 answers the G3t re-review:
  - the surface test is rewritten for submit-without-present, with G3b owner review;
  - submit-without-present runs on iOS only in the foreground;
  - the lifetime reason is corrected;
  - the ring preconditions are stated;
  - instance rows are 80 B;
  - the stand-in tolerance is stated;
  - the tone-encode guard test is named.
- 2026-11-07 Revision 4 answers Thrum Core's review of revision 3:.
  [Full entry](../../../.orchestrate/evidence/APPLE-TILE/log-entries.md#entry-6).
- 2026-11-07 Revision 4a applies the composed-frame recheck of `9938b0d0`: the lifetime guarantee is generation
  ownership, not wgpu-hal's retained-references default, and N's completed handler raises device loss.
- 2026-11-07 Revision 5 rewrites seam 5 to the owner's direction: measure first, then offline metallibs through
  passthrough and an upstream Metal `PIPELINE_CACHE` (gfx-rs/wgpu#8526). The rewording option is withdrawn.
- 2026-11-07 Revision 5a applies the archive review of `16c5d8f7` to seam 5: the cook is per pipeline, the patch carries
  `MetalLib` reflection, the validation key, a Metal `adapter_key` and the archive-miss option, and archives come from
  each shipped device.
- 2026-11-07 Revision 5b adds parallel pre-warm, the cook's MSL match check and the measure → metallib plus pre-warm →
  `PIPELINE_CACHE` order to seam 5.
- 2026-11-07 Revision 6 makes seam 5's upstream contribution a later, non-V1-gating item under the owner's rules. The
  pinned patch delivers V1's archives.
- 2026-11-07 Revision 7 cuts seam 5 to outcome level under the owner's direction; details are designed when G4 M10
  starts.

- 2026-11-11 Plan reshaped for orchestrate 1.7.0: status lines removed, `Sequence and dependencies` and `Proof
  and builder handoff` moved to the design, and the second-review dispositions, carried state and design review
  handoff moved to [evidence](../../../.orchestrate/evidence/APPLE-TILE/replan-handoff-2026-11-11.md). No item or scope changed.
- 2026-11-11 M1 implements generation recipes and graph-qualified storage. Native retained bytes, 1,924 Chrome
  frame comparisons and simulator diagnostic/lifecycle checks pass. [Evidence](../../../.orchestrate/evidence/render/apple-tile-m1/README.md)
  records residency/overlap and limits. The initial migration gate failed. Rebase onto repaired main preserved
  the planner updates, and the milestone command plus full `./dev check` now pass. M1 is claimed for lead review.

- 2026-11-11 M2 implements one scene/surface graph with checked pre-/post-acquire execution, preserving the
  existing host loss/refusal/history contract and SDR intermediate. Metal lifecycle, both-recipe graph/resize,
  32 final exact M0 comparisons, complete cut/stall source accounting, final diagnostic simulator lease/replacement
  checks and the full repository gate pass. Full frames/crops/contact and cut-adjacent samples were inspected.
  D2.1/D2.2/D2.4 pass; D2.3 remains open because Computer Use rejected IINA playback access, and D2.5 remains open
  after a denied OS-observer Screen Recording preflight (console unlocked; no grant request/change).
  M2 stays open, with no claim or performance/panel promotion. [Evidence and unblock steps](../../../.orchestrate/evidence/render/apple-tile-m2/README.md).

- 2026-11-11 M2 visible-session closeout completes IINA 1x route/cut/skipped-view inspection and both-recipe
  attended OS-window matched-state, control response, deliberate resize/letterbox/restoration and recovery video.
  The retained final binary is unchanged; original window/replacement records were preserved, with short missing
  recovery movies added. Owner setup and latest direction are cited verbatim from ACCEPTED.json M2 owner_answers.
  The milestone check and full `./dev check` pass. All five items pass; M2 is claimed for lead review. No panel
  cadence, performance or physical-device claim. [Evidence](../../../.orchestrate/evidence/render/apple-tile-m2/README.md).

- 2026-11-11 M2 review MF1 requalification uses a fresh release build with the integrated APPLE-PRESENTATION
  jitter gate ae0cc8fa. Both scripts pass all 42 exact M0 comparisons, and 10 direct paired route comparisons
  pass. Fresh realtime cut/stall source verification and image inspection pass. The required milestone check
  and full repository gate pass. D2.1/D2.2/D2.4/D2.5 and attended playback evidence are retained as directed.
  Only D2.3 status/evidence and M2 state change in DONE.json. M2 is reclaimed for lead review.
  [Fresh evidence and provenance](../../../.orchestrate/evidence/render/apple-tile-m2/MF1-recheck.md).

- 2026-11-11 The claim-time integration brought in ATMOSPHERE M5 (7f020ca1). Rebuilt release at integrated
  9af8664f and reran both complete matrices under the GPU lock. All 42 M0 and 10 direct paired comparisons
  pass again, with complete cut/stall source verification and fresh frame/contact inspection. Updated the
  D2.3 evidence to binary 8b417841 and this integrated source. Retained passed attended evidence.

- 2026-11-11 M3 implementation checkpoint prepares one graph-bound pre-tone colour/motion/exposure input
  and the retained SDR stage; an identity rebind and a distinct copy-produced reconstruction texture retain
  exact diagnostic pixels on Metal. FrameSample now retains graph pass names, with explicit unavailable
  transfer/query counters and named profiler summaries across native, browser and capture consumers. Renderer
  tests, workspace Clippy and the simulator app build pass. Full cooked-target and window proofs follow; M3
  and all its items remain open at this checkpoint. No shader arithmetic, panel or performance claim changes.

- 2026-11-11 M3 claimed for lead review. Clean source 7ffff46f / release be33c9c3 passes 38 retained
  native route/linear/SDR comparisons, four surface-format/letterbox comparisons, ten direct recipe pairs
  and 1,924 exact Chrome day/night SDR/linear frames. Builder inspected full images/details and 1x native,
  Chrome and OS motion. Existing Screen Recording grant and unlocked setup enabled actual-window matched
  paused-state, controls, CUA resize/restore and generation 2→3 replacement/pan proofs under both recipes.
  Simulator diagnostic lifecycle passes; no physical-device or runtime-motion qualification is inferred.
  Required milestone checks pass outside the sandbox after a GPU-lock timeout and sandbox no-adapter refusal. Evidence:
  [M3 record](../../../.orchestrate/evidence/render/apple-tile-m3/README.md). Pass-name counters retain untimed work as unavailable; no traffic, speed, panel cadence or EDR/native-provider promotion. Independent review owed.

- **2026-11-11 — M3 MF1 window follow-up.** Repeated D3.5 on the exact reviewer executable
  (`e2eef29b…`, reviewed commit `e2129272`) with an unlocked console and existing observer grant.
  Verified both recipes' matched paused T2/OS states, ordinary keyboard response, CUA resize/letterbox/restore
  and generation 2→3 recovery with post-replacement pan. [Fresh evidence](../../../.orchestrate/evidence/render/apple-tile-m3/window-rerun/README.md)
  retains tool/PID/window/scale/clocks, original-time OS video packets and lifecycle logs. The required M3
  check passes the moving command and full repository gate. No engine code or grants changed; no panel,
  cadence, photon or performance qualification is inferred. M3 is reclaimed for the lead's review.

- **2026-11-14 — M10 implementation checkpoint.** The small stateful same-submit fixture passes on the Apple M3 Max
  at `cdede389`. Route integration now retains the native provider through completion, invalidates discarded history,
  prepares its WGSL twin and exposes labelled submitted output/history taps and simulator cancellation counters.
  Scoped native/Web/mobile compilation, graph and iOS lease/input/world-policy CPU tests pass. Integrated Metal,
  simulator and T2 proofs plus the exact baseline/repository gate are queued behind the shared GPU; no integrated
  item acceptance is claimed. [Continuation record](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md) names the jobs and limits.
  D10.5 still needs the owner's unlocked active Mac session and existing OS-observer Screen Recording grant.

- **2026-11-14 — M10 resumed target verification.** Source `07282556` passes the exact native/Chrome baseline
  campaign and the official M10 check with full `./dev check` under GPU exclusivity. All four integrated native
  lifecycle tests now pass, including the corrected exact coordinator comparison and five negative controls.
  D10.1 boundary and D10.3 lifetime/reset pass; diagnostic T2 and simulator function remain pending, and D10.5
  still needs attended access. No speed, MetalFX or panel claim. [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md).

- **2026-11-14 — M10 diagnostic and simulator proof.** Clean source `8078205c` / native executable `94718c6c`
  passes all sixteen still/fixed native-twin comparisons (3,856 paired frames) and both complete realtime routes.
  Every half texel passes finite/nonnegative validation; builder inspected full-size endpoints and cut-adjacent
  frames on both recipes. The actual simulator race refuses encoded native work while suspended, preserves
  submission/present/empty-submit counters, resets on same-world resume and passes endpoint inspection.
  D10.1–D10.4 pass; D10.5 remains open for attended OS-window setup. Integration still uses the official gate.
  No speed, MetalFX, panel or physical-device claim. [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md).

- **2026-11-14 — M10 rebased baseline and gate retry.** Official integration rebased to `012668c2`; all 500
  captured source hashes remain unchanged. Fresh native/Chrome baselines pass on `ca8b41f5` in 920.36 seconds.
  The following full gate timed out waiting for watcher generation 2. Its exact test binary then passed all
  four tests and three further consecutive runs. The cause is unconfirmed; no test threshold or source changed.
  The failure is retained and a complete gate retry is required before merge. D10.5 remains open for access.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md).

- **2026-11-15 — M10 merged-source qualification retry.** The official merge rebased to `18a7e426`, then
  failed on eighteen APPLE-PRESENTATION log links to unpublished M3 artifacts. Their descriptions and paths
  are preserved as code references, and documentation checks pass. A fresh audit finds fourteen changed
  core files since the qualified build, so the retry runs the full target campaign. The retained driver now
  keeps merge and proof in one GPU reservation. D10.5 and final qualification remain pending.
  [Handoff](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-14 — M10 second disk refusal.** After 8.66 GB of verified expired M3 bulk release, the retry
  acquired GPU exclusivity but refused capture below the unchanged 16 GiB floor; observed free space was 15.34 GiB.
  Both qualification jobs exited before check/merge. D10.1–D10.4 retain their passes; D10.5 is unrun despite
  successful access preflight. Shared-volume headroom needs lead coordination. The handoff and unrun observer
  are retained; no image tolerance, OS grant or test threshold changed.
  [Handoff](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-14 — M10 third guarded refusal.** Transient free-space recovery permitted another queued retry,
  but it too was refused at the initial 16 GiB floor after acquiring GPU exclusivity. All three jobs exited 1
  before completing qualification or reaching check/merge. Active M10 sources remain intact; lead coordination
  of sustained shared capacity is required. The current handoff and direct refusal logs are committed.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md).

- **2026-11-14 — M10 attended continuation.** Rebased to `cc8f25a5`, resolving the handoff conflict.
  Read-only preflight confirms unlocked Mac and existing Screen Recording access; D10.5 capture remains unrun.
  The prepared observer and source audit are retained; game/renderer/host sources are unchanged.
  Fresh baseline/check/merge job `20261114-131328-10588` queues behind an apparent SEA nested GPU lock.
  D10.1–D10.4 retain their passing proofs. No merge or window pass is claimed.
  [Handoff](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-14 — M10 disk admission and expired M3 storage.** The queued verifier reached Metal but stopped
  at the unchanged 16 GiB guard before night-linear capture, with no image mismatch. The native binary is unchanged.
  Verified 172 committed M3 artifacts and 157 source matches before releasing 6.27 GB of expired bulk spools;
  selected originals and M10 diagnostic sources remain intact. The failure and scoped receipt are retained.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md).
- **2026-11-14 — M10 strict qualification continuation.** Both native matrices and all 1,924 Chrome frames
  pass a fresh strict campaign. A prior one-frame Chrome mismatch and exact retry are retained; its cause is
  unconfirmed. The default official-check budget expired waiting for the GPU before any test binary ran.
  A surviving retry queues outside that timer, then runs official check and merge. D10.5 remains unrun.
  Repaired unavailable upstream handoff links; documentation checks pass. No engine source or threshold changed.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md) · [Handoff](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-15 — M10 merged target evidence preserved.** Promoted the actual `a9ac2a2b` native/twin,
  half-texel and simulator proofs plus official gate/merge records. Verified all 125 selected source hashes.
  Portable OS Sun/noon/night observations match their T2 references; interactive input, resize, recovery and
  Apple-tile window proof remain open after interrupted Computer Use. Rebuilt the missing cooked store with an
  exact route-root match. Verified hard links retain all source bytes while sharing 17.10 GB of duplicate spools.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md) · [Continuation](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-15 — M10 window readiness correction.** The surviving observer reached an initial paused window,
  then OS capture refused it despite an unlocked/granted preflight. Source inspection confirms pause acknowledgement
  can precede the first frame sample; the observer now also requires the profiler tick title. The refusal and exact
  observer/build identity are retained. Syntax and documentation checks pass; a fresh actual-window run and the
  official checked merge remain required. D10.5 stays open; no renderer source or qualification changed.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/window-startup-c7827ff4/README.md).

- **2026-11-15 — M10 cross-module resource cycle.** Process rows and the actual CREATOR wrapper establish
  CLOUDS holding GPU while waiting for merge, and CREATOR holding merge while waiting for GPU. The queued
  corrected observer and checked merge never started and were stopped before handoff; neither foreign worker
  was changed. A 02:46 UTC confirmation then found CREATOR gone and CLOUDS checking, clearing the cycle.
  D10.1–D10.4 retain their passes; D10.5 remains open and fresh target jobs can resume.
  The observer checkpoint is `f3dab046`; documentation checks and retained-proof hash verification pass.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md) · [Handoff](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-15 — M10 activation and rebase continuation.** The first-sample observer timed out before CUA
  selection. Its handshake now activates the created app before waiting for the paused profiler sample.
  The checked merge rebased to `abe1b8b1`, then failed on three REPO-RULES handoff links, which are repaired.
  Runtime/build dependency audits match the qualified native and simulator inputs, and the native rebuild
  retains the qualified executable hash. D10.1–D10.4 retain their proofs. D10.5 and the full gate remain pending.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md).

- **2026-11-15 — M10 checked merge and capture recovery.** The official merge passes at `3042de93`,
  followed by all ordinary baselines and sixteen exact native/twin comparisons. The final Apple-tile
  realtime export has 26 ring omissions, so the complete campaign remains pending. The retry preserves
  failed output and requires identical executable/runtime inputs and zero omissions. Verified spool
  hard links recover 16.86 GB while preserving every original path and byte. Published evidence links
  are restored. Simulator and actual-window qualification remain pending.
  [Handoff](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-15 — M10 inherited retry resource wait.** Revalidated sixteen exact comparisons, runtime inputs
  and the qualified executable on `56619b42e`. Read-only preflight confirms unlocked Mac and existing observer grant.
  Retry job `20261115-151351-41002` remains queued. CREATOR's helper holds GPU and merge reservations at its
  operator-controlled window step, while the loop lists no live CREATOR agent. Recorded the resource evidence
  and preserved the queued retry. D10.5 and the remaining new campaign stages await that reservation.
  [Handoff](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-15 — M10 target retry completed and window access blocked.** The surviving job acquired GPU
  after CREATOR's timeout. Apple-tile realtime completed with zero omissions, queue peak eight and 1.45-second
  writer I/O. Half validation and simulator background/refusal/resume passed. Selected current proof records,
  original media and fresh visual inspection replace the earlier campaign in the evidence index.
  D10.5's observer timed out awaiting app selection. Computer Use remained unanswered for 901 seconds despite
  bounded code/tool settings. The exact apps and full sources are retained for continuation and review.
  Verified retained app hashes before and after cleaning the worktree target, removing 97,042 build files.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/M10/README.md) · [Handoff](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-15 — M10 evidence integration continuation.** The named retry is confirmed terminal at the
  window-selection timeout, and current unlock/Screen Recording preflights still pass. Permission inspection
  did not resolve the native Computer Use entry. Updated the owned merge helper to loop 2.2.5 and the existing
  paired GPU/merge reservation shape, with ordinary exact-baseline verification after a stale-proof refusal.
  The normal checked merge will integrate the completed evidence while D10.5 awaits responsive app access.
  [Handoff](../../../.orchestrate/evidence/APPLE-TILE/M10-handoff.md).

- **2026-11-14 — ATMOSPHERE M9 reference refresh.** The aerial producer continues
  descending columns below the model ground. The before verifier passed before the
  shader change; native and Chrome changed-byte inspection finds distant low terrain
  only. All five registered sets moved; none stayed wholly unchanged. The registry,
  owner capture/comparison scripts and their sampling are unchanged. Final verifier
  and full checks follow this checkpoint. Evidence: [inspection](../../../.orchestrate/evidence/ATMOSPHERE/M9-images.md),
  [audit](../../../.orchestrate/evidence/ATMOSPHERE/M9-baseline-refresh.json), [numerical proof](../../../.orchestrate/evidence/ATMOSPHERE/M9-numerical.md), and
  [paired costs and investigation](../../../.orchestrate/evidence/ATMOSPHERE/M9-cost.md).

  Each moved reference follows, with SHA-256 before and after:

  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/night-linear/checkpoint-0.rgba16f.gz`
    old `eb70fa5ad17acd15bcbacf2377e4879f6c2d6f10caf61024d9c5cddd821db3f5`; new `ea423fbc8c322de0e3dde7ebc87ee085ac094f32f1693fffdc9bb81aab9281c8`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/night-linear-off/checkpoint-0.rgba16f.gz`
    old `196f42feb0a65f8e155bb39546afcc4d6574c71c5fdd661636c67743df19e443`; new `43a548d2078baf54d44b3f83dd0f9772fcbdcbc81fccf22cdee7631baf6b5416`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/night-sdr/checkpoint-0.png`
    old `5725a4c543c47957e66510b0fd16884b51e63ebb3a06d70be301a24d1bead4af`; new `50ed2adf8d1a28b49786c9b5171f03ff6e5f938c20edf4b0cf52d00fcf673271`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/night-sdr-off/checkpoint-0.png`
    old `1d419e4339899cf52ce80a61ef88c5aabd2349f728ed1e69a24383a371442a6f`; new `639605c0a251050b830573cf72fe4179392bba3459e451997104a681d73ec795`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/scene-linear-1/post-cut.rgba16f.gz`
    old `c1cb22dbb95b2c61adb5db2ed7b0aa91bbaa44b9d987376a7ddcc4ccf00c638a`; new `8eae3bd77211422435a354e3d672be4c8b00a9471dd22aee3180e05347351946`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/scene-linear-1/post-cut.surface-bgra8.gz`
    old `82b340daf33420462a6120f22226a7c53124d2d66961641978faca2b26399d55`; new `05460b840dc804370b8301a4ea74c122ddf2793e4793ef277acbda317b7cbe24`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/scene-linear-1/pre-cut.rgba16f.gz`
    old `73133597b4ab1fc397fdbad34d3c64f4b32cd0de95a96d3f456a4d9f55848ae8`; new `638207ee8c632f87e18f689ef49d6facac5b3039de9f252b5adefd4f06434a2b`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/scene-linear-1/pre-cut.surface-bgra8.gz`
    old `25cad579d02c3afc9e6d838bab31278213bdb365d3d4a5a7d61fc5518ed2b87f`; new `a1f20cb5dac2b15f0e89a2d58db0ae2e94d750446deebbb46fa6178085fc5a26`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/sdr-1/post-cut.png`
    old `fd5213dedae57f3d3d05369e1cec6545cf5baced0dd7ba9302ead03a8697e06a`; new `853eebf24e96001d874f69e4ccc1a78ffe368d66fc0811674e7983fb1671c0c7`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/sdr-1/post-cut.surface-bgra8.gz`
    old `82b340daf33420462a6120f22226a7c53124d2d66961641978faca2b26399d55`; new `05460b840dc804370b8301a4ea74c122ddf2793e4793ef277acbda317b7cbe24`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/sdr-1/pre-cut.png`
    old `bd92dc5dde08473ae688d8d15577750960e5fd2bd4fc59528fc58a2122aafb2c`; new `2d552a1f33d3b6759bd438383187ffce43b2e2af84fe30ab3a9c53a3c013829a`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/sdr-1/pre-cut.surface-bgra8.gz`
    old `25cad579d02c3afc9e6d838bab31278213bdb365d3d4a5a7d61fc5518ed2b87f`; new `a1f20cb5dac2b15f0e89a2d58db0ae2e94d750446deebbb46fa6178085fc5a26`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/sun-linear/checkpoint-0.rgba16f.gz`
    old `64724d54cc6c24362f2c3a87e8c893dbdf23c7b0b2fa0fd2678638a1ff5cf09c`; new `91dcea065e7721119e7ad364564017814f547ec0388900e1c9fe54328c9687aa`.
  - `.orchestrate/evidence/render/apple-tile-m0/native-baseline/sun-sdr/checkpoint-0.png`
    old `e80f23e985f393392e6c5e7b3b8c334ea6cebcfea45e2fd0c870bc8bcc092b65`; new `599aa56d52c8ddd0cc3aa4f5fdeb9d9b295b87538ea400c7018e6bb99e6a72cd`.
  - `.orchestrate/evidence/render/apple-tile-m0/chrome-baseline/prechange-chrome-fixed-manifest.json.gz`
    old `1aaad66d4beb26aef9f2c605c92390a4330e5236290ee3673b7a0e9de1a7f296`; new `a271f7fa87ebb84ef7810260a7a0d7a6a99c7caa38ac997cdd24aec962cb2b17`.
  - `.orchestrate/evidence/render/apple-tile-m1/chrome/chrome-prechange-linear-3/manifest.json.gz`
    old `78d95bb28d09d0b4826dc7456a14ba936ef12bc8925bde914656857f4818bc42`; new `d211fb7eef514bf59cfaeb57d7770b021ce20a0980028c9f5e2941a91bbdaa99`.
  - `.orchestrate/evidence/render/apple-tile-m1/chrome/chrome-prechange-night-sdr/manifest.json.gz`
    old `b741ba60d9eb54cf8838f276cc4eee3ba7c02a58c32e21723c0adc05184363da`; new `c116bd12245d58623a169fd6cca98dcd6b07ea8e162e44a75fd4da5d3bf96c89`.
  - `.orchestrate/evidence/render/apple-tile-m1/chrome/chrome-prechange-night-linear/manifest.json.gz`
    old `b67c799c5178e4079de901240618c73a2505aa7fe6734d09218e8c51e7f1138a`; new `b3d2fd039f22fe8a1ada579a18c55445155a26f02be79835392042d682df84ff`.

- **2026-11-15 — ATMOSPHERE M9 final target proof.** Clean source `5b7842ff` passes
  both native baseline matrices (38 and four comparisons) and all 1,924 Chrome
  records in 957.45 seconds, plus the full Metal gate and its unchanged referees,
  the 198-row report, Chrome H1–H5 and showcase. All M9 builder proofs are retained.
  [Final evidence](../../../.orchestrate/evidence/ATMOSPHERE/M9-final-results.md) and
  [paired timing](../../../.orchestrate/evidence/ATMOSPHERE/M9-cost.md) distinguish observed results
  from the independent solar and sea-level look qualifications still owed.
  Canonical integration follows; this entry does not claim a merge.

- 2026-11-16 CULLING M3 regenerates references for the opaque coverage output, preserving ATMOSPHERE M9.
  Only triangle-join derivatives move; native and selected Chrome masks show unchanged sky, stars and bars.
  All five sets moved: apple-tile-native, chrome-day-sdr, chrome-day-scene-linear, chrome-night-sdr and
  chrome-night-scene-linear; none stayed unchanged. [All 34 old/new file SHA-256 pairs and cause](../../../.orchestrate/evidence/CULLING/M3/replan/reference-refresh.json)
  are the shared refresh record. Owner scripts generated the captures; comparisons and sampling are unchanged.
  The complete starting day-linear retry matches every registered digest after one first-run variation;
  its source and web artifact hashes are identical. Refreshed-build verification and the merge remain pending.

- 2026-11-16 CULLING M3's coverage refresh passes the complete verifier on clean `f3e96ad1c`;
  the untouched starting main `8bdd01ae0` also passes native 38 + 4 and all four 481-record Chrome sets.
  [Both verifier records](../../../.orchestrate/evidence/CULLING/M3.md) retain source, artifacts, workload and toolchain.
  The opaque coverage output moves triangle-join derivatives; all five sets moved, none stayed unchanged.
  [Every moved reference's old/new SHA-256 and cause](../../../.orchestrate/evidence/CULLING/M3/replan/reference-refresh.json)
  are the shared refresh record. Coverage, references and pins enter the official merge together.

- 2026-11-17 M11 prepares extent replacements with a ready twin, gates native errors by
  generation and exposes completion-only Metal timing. Natural surface/rejection resets pass.
  [Seven Metal tests and both-recipe game proof](../../../.orchestrate/evidence/APPLE-TILE/M11/README.md)
  pass: 9,620 fixed frames, twelve exact 481-frame comparisons and eight complete realtime arms.
  Sources, 1× movies, reset tiles, event order and explicit missing timing are retained.
  The implementation merge gate passed; final evidence integration follows. Capture-only
  admission/overlay/record-bound fixes change no renderer bytes. No speed or device promotion.

- 2026-11-17 M11 preserves native device loss through the Mac submitted-image observer,
  including tap-first completion and surface replacement. Rebuild abandons the old tap
  without polling its queue and resumes capture on the published generation.
  [Actual Metal observer/reply proof](../../../.orchestrate/evidence/APPLE-TILE/M11/observer-fix/proof.json)
  exercises both completion orders, fresh-device capture/history reset and prepared-twin rejection.
  Existing exact/realtime renderer evidence keeps its original build identities;
  renderer/provider/capture source trees are unchanged. No new speed or physical-device claim.

- 2026-11-17 M12 retains the integrated campaign on merged `aedbe55ede8d`:
  60 ordinary/20 native/20 twin cost arms, ten-minute thermal windows per recipe,
  native exact diagnostics, Chrome exact/motion/omission/light-list proof and cooked
  simulator lifecycle/rotation. [Record](../../../.orchestrate/evidence/APPLE-TILE/M12/README.md).
  D12.1, D12.2, D12.4, D12.5 and D12.6 pass builder inspection; no path is promoted.
  D12.3's final attended Mac window proof needs owner-supplied access;
  [handoff](../../../.orchestrate/evidence/APPLE-TILE/M12-handoff.md) preserves the remaining work.

- 2026-11-17 M12's final Mac window proof runs on merged `530e5546b` with the
  existing observer grant and an awake, unlocked display. Both recipes preserve
  matched Sun/night/noon content, E/Q panning, resize/restoration and generation
  replacement recovery. [Window proof](../../../.orchestrate/evidence/APPLE-TILE/M12/window-530e5546b/README.md).
  A supplementary Apple tile movie covers the restore cycle beyond the first
  movie's interval. The full source archive and all clocks are retained.
  All six builder items pass. Mac M3 owns the separate cadence qualification.

- 2026-11-18 Planner, from the owner's 17 November decision to leave dynamic GI and virtual shadow maps until
  after V1 if nothing forces rework: [Mechanisms](DESIGN.md#mechanisms) gains "Forward shading, held open for a
  prepass". The forward shader keeps a surface step and a light step, and normals and roughness are an optional
  graph output of a thin depth prepass, never a fourth forward target
  ([the decision](../../design/decisions/POST-V1-FOUNDATIONS.md), C07, C08). Nothing is built and no item changes.
  The 11 November M3 entry above was re-wrapped to pass the log check; no word of it changed.
- 2026-11-19 [The ruling on the valley's lookout rim and sunrise stop](../ARCHITECTURE.md#ruling-on-the-valley-fix) lets
  `SHOWCASE` M9 change the valley's terrain, regenerate the five registered sets with this module's scripts and write the
  new cooked root into `moving-v1.json`. `ATMOSPHERE` M6 may refresh them once more for a change to the look. Each landing
  records its old and new hashes here. No item, comparison or script of this module changes.

- 2026-11-20 SHOWCASE M9 refreshed the retained references under the valley fix ruling. [Target evidence](../../../.orchestrate/evidence/SHOWCASE/M9/README.md).
  The resolved lookout rim changes the terrain drawn by the registered sets. All five registered sets moved (apple-tile-native, chrome-day-sdr, chrome-day-scene-linear, chrome-night-sdr, chrome-night-scene-linear).
  SHA-256 before → after, all native paths relative to `examples/v1-game/tests/fixtures/exact-images/native/` and Chrome names from the registry.
  `sdr-1/approach.png` `ac493b87a796e9b173c43ec07b9e70270fccda015758cbc7a677103f70c649e2` → `1946ee6a2ac3a879850c92c0a439fbf830dd18bfdf3f2ba56c5859aef2aa9506` | `sdr-1/approach.surface-bgra8.gz` `566319b358ea4c640c6ea8718c062d5713b5c9a9469309629841d83b7fe05acf` → `0946edc7a5c34c3c38330c546b0438dec699cdc199748f96b2a1f788b98d9a9d` | `sdr-1/mirror-light.png` `f7275907cc93742fd9c07485c3dd4b8ed00e28cf1e3d000c167cabce183ac053` → `9a3f08d8fc169349b1f320f22ea4fff8ee388e2ae1acc205ec5ed2ebffd89199` | `sdr-1/mirror-light.surface-bgra8.gz` `2a800c46df666dfd1164386ca4b74e0d29644b339584fddac917ef838b8aa7e7` → `2a2bef0deb3be8bdcd41b7248b3534e037bb19377b8b89d0ef49e35892b0feb6` | `sdr-1/near-plane.png` `fb029c70df1447968575eb241ea39fe5688f54d94a379d9efd19435233ffb463` → `488266a2532964b67d7d1bf469876d20c49bba7345ec46a1fb7a251f4e57e8ed` | `sdr-1/near-plane.surface-bgra8.gz` `0234b7e577e1aaa1bddeec1475a45830b3c535aaf0662f6d66021e07b3914202` → `f451a7e8e8b9db7f54c21cae8c6f52861ac3841b9c9a3469e44dcd91176facb8` | `sdr-1/post-cut.png` `b20f6a5da46909a84ae6a49856965f424e108aebf95d52de3b6cfe09095bd242` → `956a46f9808acb3a458c11a17c795860047d0fe9f794ff43d06edfc7341d7062` | `sdr-1/post-cut.surface-bgra8.gz` `f42a2f567a4a19cf6090b5840f327da4cd53e467760eaf36d49b822e602e843b` → `6d2992b56f96ac0a188da80c446f2bcf37f9d9cad4a6dafe7e53919a8d61159f` | `sdr-1/pre-cut.png` `db59e7f5a99d9062bc7487f56306995aac1c08d4291d7d0365057b5a348f9fdd` → `8d591edd6eda944dd32b45ce4669200de77b51a3491b2afc2686ad78f79d82fc` | `sdr-1/pre-cut.surface-bgra8.gz` `10d4d20e6170a8c2d9e51bc788e753612cf221a39920971635c0033e8fbe2245` → `59eb99f2d3e91fbc9fabfed2e0c404632b4896e9dfc01e5053ff0147e2229278`
  `scene-linear-1/approach.rgba16f.gz` `5c079907b69b5e9637853a5a449b08a6d4ad23986d007718ce9a7c8d40f2b799` → `ed1453aefb0aace9e0ca0b026455ce8377db9c63dea0e803c774f830dfe133fd` | `scene-linear-1/approach.surface-bgra8.gz` `566319b358ea4c640c6ea8718c062d5713b5c9a9469309629841d83b7fe05acf` → `0946edc7a5c34c3c38330c546b0438dec699cdc199748f96b2a1f788b98d9a9d` | `scene-linear-1/mirror-light.rgba16f.gz` `42070fe46e4a1312847c09b70c2c8c388d0f752264e7c64546608c67c41376cf` → `fe6e2e48d8ecbe6e9d03c3dc2cd51ea2823721aff798f962e9272c9a6f51427f` | `scene-linear-1/mirror-light.surface-bgra8.gz` `2a800c46df666dfd1164386ca4b74e0d29644b339584fddac917ef838b8aa7e7` → `2a2bef0deb3be8bdcd41b7248b3534e037bb19377b8b89d0ef49e35892b0feb6` | `scene-linear-1/near-plane.rgba16f.gz` `6faef9402ca53c537fd4a657fe72051680c5633fd48780efb4f6a54024714544` → `6e8c044b54fc3c254122f56ebf22203559e330c85ff530a8e5cd765df08911a9` | `scene-linear-1/near-plane.surface-bgra8.gz` `0234b7e577e1aaa1bddeec1475a45830b3c535aaf0662f6d66021e07b3914202` → `f451a7e8e8b9db7f54c21cae8c6f52861ac3841b9c9a3469e44dcd91176facb8` | `scene-linear-1/post-cut.rgba16f.gz` `abc53a7e084df3834095c085dd5ac3ee87672e123dbe90901eba5ad9a1cb1b5d` → `f0caf5013bd2ca2e22b292cab16040171feea1465561245da308f4dce6fee43d` | `scene-linear-1/post-cut.surface-bgra8.gz` `f42a2f567a4a19cf6090b5840f327da4cd53e467760eaf36d49b822e602e843b` → `6d2992b56f96ac0a188da80c446f2bcf37f9d9cad4a6dafe7e53919a8d61159f` | `scene-linear-1/pre-cut.rgba16f.gz` `b264ccc9d43e92319e2dcfdea4969fc93238012f99cd93d869b1c745fcf8cc4b` → `29f987dec401a89254cb6233c85db2b0c2eb427f239a91ee7e47cfb6514615d6` | `scene-linear-1/pre-cut.surface-bgra8.gz` `10d4d20e6170a8c2d9e51bc788e753612cf221a39920971635c0033e8fbe2245` → `59eb99f2d3e91fbc9fabfed2e0c404632b4896e9dfc01e5053ff0147e2229278`
  `letterbox-bgra8-1/mirror-light-present.png` `e13fda011faecdef92268782f2ed41a8d4f3f2567a99e135df19950e7b888887` → `9418a8a0b8d942d17670a291b52d0563dbc447bccfb8cc9d699c545c56b531ca` | `letterbox-bgra8-1/mirror-light.surface-bgra8.gz` `7068d9f1d27c5ba9b216b06d06ecd4814d619049ec53b23494093e3fbfd66a16` → `1b7849615dd22c2a16782df833a689e6dbc954728950c8a3df04170c7855256a` | `letterbox-bgra8-srgb-1/mirror-light-present.png` `e13fda011faecdef92268782f2ed41a8d4f3f2567a99e135df19950e7b888887` → `9418a8a0b8d942d17670a291b52d0563dbc447bccfb8cc9d699c545c56b531ca` | `letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz` `7068d9f1d27c5ba9b216b06d06ecd4814d619049ec53b23494093e3fbfd66a16` → `1b7849615dd22c2a16782df833a689e6dbc954728950c8a3df04170c7855256a` | `sun-sdr/checkpoint-0.png` `b5d35fcc175a3ed91820dfbbed32462e7822efca57d2f59df4a7552876e86d73` → `37951182b40582a636fba0db65d1b0a81ac169c38a4cfd91d73331b0153c6d75` | `sun-linear/checkpoint-0.rgba16f.gz` `52ef00a13e3f3d8512505394066a70e017e5105e013a3e8902b0176b191522dc` → `7e4d9e816d32e4c19221235e491222477817e69a70f451278a477f0adfdbb31b` | `night-sdr/checkpoint-0.png` `3b3db86c2447c7b40d76e4346b95bec6d11f4719d81098c874d5ebe5a6f328a4` → `c918b1ce46739396c676484e89ba846276d391d063bf9d6ff6714bc7978ef63c` | `night-linear/checkpoint-0.rgba16f.gz` `6d9adbde29658767039dae0b9103244b2976c30fc01eaf0ba42c8413100f32c2` → `c170503a4e75f023373f0d3747807703015301ba2a4e6a8bd7ccd8a68549f64d` | `night-sdr-off/checkpoint-0.png` `1a6354f4bb21f8172c5c2ea8d30e06ac58cc4d1f84a73e2865d4db6b0ae07cd6` → `310d19d3d7f228722f78634b0803ee5cadd095eeefa33f13774e63ab6cb65b71` | `night-linear-off/checkpoint-0.rgba16f.gz` `3cc0140363e49d21af9884a7bc7a1102d7ad58d8cdea89338576d2874d9ae28b` → `9f25daa08b386cb7307e35143d8ff87dfbb2f121bd2ca7b92f28f58424858dfb`
  `chrome-day-sdr` `242fa83484a8172c7fc3a750066375ef9d2adeb711e479f3d840bc9322796cda` → `19ea9419d8ebf692647702a3d76f4cbe928edbc65446ff8b1d9fc414578aaccc` | `chrome-day-scene-linear` `f8c372012c07f4d9317115308596e446ac2c1aa0684d1d1759943a958217e128` → `e14c7756bc41b6108485ea3e3d05337eb3c14a9d5b59711326e4ad94e55cd8b7` | `chrome-night-sdr` `ac51d478df8d32137a3dc18ec03eff339e6b51e581d5222eb0d4be5f6e357acb` → `ed49185b614138d97531a4d103fd4a7a3aee05087c56b3744c706c17c4100557` | `chrome-night-scene-linear` `f128068eb114b63ae9c5f89fbb6068b46f5176dee5cd87fe3d5c1415dd94404c` → `94f57fabf1be209376074776ca1cfe9db1254109ae0761382aa484c275c01c0a`
- 2026-11-20 The lead moved this module's retained references from `docs/evidence/render/` to
  `examples/v1-game/tests/fixtures/exact-images/` in `SHOWCASE` M9's landing, with every name and byte kept.
  [The module list](../ARCHITECTURE.md#ruling-on-relocated-references) rules on it: only the registry's
  reference paths and `BASELINE` in `scripts/apple_tile_m1.py` follow the files. No item, comparison or
  sampling of this module changed.

- 2026-11-21 Hand-over, by the lead's decision: `GATE-TIME` M8 builds one fix in this module's frame host, as its
  item M8.9. `FrameHost::capture_pixels` (`crates/thrum-render/src/runtime.rs`) waits for its submission, looks
  once for its readback and fails with `capture readback incomplete` when another thread's poll of the same
  device, such as the cooked loader's in `thrum-asset-gpu`'s staging, has taken the map callback and not yet
  delivered it. M8.9 makes it keep polling until its own readback arrives or `GPU_WAIT` has passed, with a test
  in `runtime/tests`. No pixel or frame timing changes, and `begin_capture` and `try_finish_capture` are as
  they were. This design stays the authority for the frame host, and the test is this module's once landed.
  Why and what was measured: [GATE-TIME's log](../GATE-TIME/LOG.md).

- 2026-11-23 APPLE-PRESENTATION M14 refreshed the affected `apple-tile-native` images under the
  [native mip-bias ruling](../ARCHITECTURE.md#ruling-on-native-mip-bias). Commit `32dfd3c14` restored
  a −1 material mip bias for native spatial rendering. On Mac Metal, zero bias recovered the old
  pixels and −1 reproduced the replacement pixels on both recipes for all 30 files below.
  [Matched captures and qualification](../../../.orchestrate/evidence/APPLE-PRESENTATION/M14/README.md).
  Paths are relative to `examples/v1-game/tests/fixtures/exact-images/native/`. The SHA-256 values
  are for the retained files, old → new.

  - `letterbox-bgra8-1/mirror-light-present.png`
    `9418a8a0b8d942d17670a291b52d0563dbc447bccfb8cc9d699c545c56b531ca` → `08b0b381e68cce570a833a9992eea0c05178db243589b3666aacb8840d427e83`
  - `letterbox-bgra8-1/mirror-light.surface-bgra8.gz`
    `1b7849615dd22c2a16782df833a689e6dbc954728950c8a3df04170c7855256a` → `b887390b59751882b5d790c6c0b93e8a67b09c875bf2bfd02a37cc72a1cc9c45`
  - `letterbox-bgra8-srgb-1/mirror-light-present.png`
    `9418a8a0b8d942d17670a291b52d0563dbc447bccfb8cc9d699c545c56b531ca` → `08b0b381e68cce570a833a9992eea0c05178db243589b3666aacb8840d427e83`
  - `letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz`
    `1b7849615dd22c2a16782df833a689e6dbc954728950c8a3df04170c7855256a` → `b887390b59751882b5d790c6c0b93e8a67b09c875bf2bfd02a37cc72a1cc9c45`
  - `night-linear-off/checkpoint-0.rgba16f.gz`
    `9f25daa08b386cb7307e35143d8ff87dfbb2f121bd2ca7b92f28f58424858dfb` → `b6f96a68d0e50416efcdd7e3cef6371065751128e3dd3ed32e1770f1122bd29c`
  - `night-linear/checkpoint-0.rgba16f.gz`
    `c170503a4e75f023373f0d3747807703015301ba2a4e6a8bd7ccd8a68549f64d` → `04cee25b73b1572fab5923e64911f98b5c794868c554586c1a9fc4b9663b4307`
  - `night-sdr-off/checkpoint-0.png`
    `310d19d3d7f228722f78634b0803ee5cadd095eeefa33f13774e63ab6cb65b71` → `7661c2462a5226491caf5575d08f39cde7d0290f66d44ed55cba50477490cae9`
  - `night-sdr/checkpoint-0.png`
    `c918b1ce46739396c676484e89ba846276d391d063bf9d6ff6714bc7978ef63c` → `16fcaaca8141bb5ac48bc63e9450e5ec9c54a972066a75eb3359da1b9fa1cfa9`
  - `scene-linear-1/approach.rgba16f.gz`
    `ed1453aefb0aace9e0ca0b026455ce8377db9c63dea0e803c774f830dfe133fd` → `e6457ff07fab60120d441e0fae3a7e60d98205c267c28487f6cf5359f4db6db5`
  - `scene-linear-1/approach.surface-bgra8.gz`
    `0946edc7a5c34c3c38330c546b0438dec699cdc199748f96b2a1f788b98d9a9d` → `2cd35faec952bdba77acdc888c28aede78898a1a96853652e3710ad1c55e0807`
  - `scene-linear-1/mirror-light.rgba16f.gz`
    `fe6e2e48d8ecbe6e9d03c3dc2cd51ea2823721aff798f962e9272c9a6f51427f` → `51f01a26fd9a10f7c656b3f4cfa451abf783a03bcbc55e18ba5dccb847d8f89b`
  - `scene-linear-1/mirror-light.surface-bgra8.gz`
    `2a2bef0deb3be8bdcd41b7248b3534e037bb19377b8b89d0ef49e35892b0feb6` → `934a6bdbd6e9c09126ccaf6bad03c13ba91d9483fb5e782b490d2981ce46eef5`
  - `scene-linear-1/near-plane.rgba16f.gz`
    `6e8c044b54fc3c254122f56ebf22203559e330c85ff530a8e5cd765df08911a9` → `fbbcdd4378c841f20183e986147e15090bfd712c62fc7821817768ed5597bcc5`
  - `scene-linear-1/near-plane.surface-bgra8.gz`
    `f451a7e8e8b9db7f54c21cae8c6f52861ac3841b9c9a3469e44dcd91176facb8` → `0b2eb247720fccedea511a8ac8418f7f05b56f7f3e71388459b248285abc7857`
  - `scene-linear-1/post-cut.rgba16f.gz`
    `f0caf5013bd2ca2e22b292cab16040171feea1465561245da308f4dce6fee43d` → `b448b7f6efe8b0c793c97d07022ab28f04f077ab2c5ba1e4d11018fd03e2d942`
  - `scene-linear-1/post-cut.surface-bgra8.gz`
    `6d2992b56f96ac0a188da80c446f2bcf37f9d9cad4a6dafe7e53919a8d61159f` → `cd59002d914d1eff1b724dd56658ef6de7409cd15a51cdbacffae73019cd2642`
  - `scene-linear-1/pre-cut.rgba16f.gz`
    `29f987dec401a89254cb6233c85db2b0c2eb427f239a91ee7e47cfb6514615d6` → `5bb15f54aabe4d76cbe0554836a63a8ae9fbcf464e7031071772f625390e0577`
  - `scene-linear-1/pre-cut.surface-bgra8.gz`
    `59eb99f2d3e91fbc9fabfed2e0c404632b4896e9dfc01e5053ff0147e2229278` → `ae18d5691db5b72eb767d80dd2daa395176961a3a3e8715df9b69bc9a7a09244`
  - `sdr-1/approach.png`
    `1946ee6a2ac3a879850c92c0a439fbf830dd18bfdf3f2ba56c5859aef2aa9506` → `809ba76fc94bb1a2b46293c5643e4d860336d44638d182af7dcbbbca989411a1`
  - `sdr-1/approach.surface-bgra8.gz`
    `0946edc7a5c34c3c38330c546b0438dec699cdc199748f96b2a1f788b98d9a9d` → `2cd35faec952bdba77acdc888c28aede78898a1a96853652e3710ad1c55e0807`
  - `sdr-1/mirror-light.png`
    `9a3f08d8fc169349b1f320f22ea4fff8ee388e2ae1acc205ec5ed2ebffd89199` → `74215dfbe907701675d76a0a9fd78bcc62867a5cc558420ba9863ac25163b9eb`
  - `sdr-1/mirror-light.surface-bgra8.gz`
    `2a2bef0deb3be8bdcd41b7248b3534e037bb19377b8b89d0ef49e35892b0feb6` → `934a6bdbd6e9c09126ccaf6bad03c13ba91d9483fb5e782b490d2981ce46eef5`
  - `sdr-1/near-plane.png`
    `488266a2532964b67d7d1bf469876d20c49bba7345ec46a1fb7a251f4e57e8ed` → `0393da6c4ee20e9cfb9921a174712689284620c803a09f0ccbf621db5a0ebfc1`
  - `sdr-1/near-plane.surface-bgra8.gz`
    `f451a7e8e8b9db7f54c21cae8c6f52861ac3841b9c9a3469e44dcd91176facb8` → `0b2eb247720fccedea511a8ac8418f7f05b56f7f3e71388459b248285abc7857`
  - `sdr-1/post-cut.png`
    `956a46f9808acb3a458c11a17c795860047d0fe9f794ff43d06edfc7341d7062` → `8b4b7ae010bec957b64079f98ca5afbfe8a3e02b952a581e2d5d908574a28bca`
  - `sdr-1/post-cut.surface-bgra8.gz`
    `6d2992b56f96ac0a188da80c446f2bcf37f9d9cad4a6dafe7e53919a8d61159f` → `cd59002d914d1eff1b724dd56658ef6de7409cd15a51cdbacffae73019cd2642`
  - `sdr-1/pre-cut.png`
    `8d591edd6eda944dd32b45ce4669200de77b51a3491b2afc2686ad78f79d82fc` → `2b5c8522e79a38c663bcfe3a6da0bbadbe3575d9179ee6e6111c558b808b14c2`
  - `sdr-1/pre-cut.surface-bgra8.gz`
    `59eb99f2d3e91fbc9fabfed2e0c404632b4896e9dfc01e5053ff0147e2229278` → `ae18d5691db5b72eb767d80dd2daa395176961a3a3e8715df9b69bc9a7a09244`
  - `sun-linear/checkpoint-0.rgba16f.gz`
    `7e4d9e816d32e4c19221235e491222477817e69a70f451278a477f0adfdbb31b` → `073c6ac95ed8952597cc97a483e399ed2898b68357dd65782ef6d0e0430e1254`
  - `sun-sdr/checkpoint-0.png`
    `37951182b40582a636fba0db65d1b0a81ac169c38a4cfd91d73331b0153c6d75` → `3a69a89679180afe8d8045b917cbf5408a1c41d9d2b7667bbfd494b263f9e005`

- 2026-11-23 The lead extended the [mip-bias ruling](../ARCHITECTURE.md#ruling-on-native-mip-bias)
  for APPLE-PRESENTATION M14 to all four Chrome WebGPU baselines. In matched captures, the designed −1 bias
  at native width changed every decoded frame. The zero-bias spatial control recovered all
  1,924 retained frames and both arms matched every registered frame identity.
  The SHA-256 pairs below give the old and new compressed manifest bytes.
  [Chrome control and capture record](../../../.orchestrate/evidence/APPLE-PRESENTATION/M14/chrome-bias-diagnostics.json).

  - `chrome-day-sdr`
    `19ea9419d8ebf692647702a3d76f4cbe928edbc65446ff8b1d9fc414578aaccc` → `19f75ffb486246f29554120f8ce8fa5b5abaa4132ff32139d114e8757b2fcbe9`
  - `chrome-day-scene-linear`
    `e14c7756bc41b6108485ea3e3d05337eb3c14a9d5b59711326e4ad94e55cd8b7` → `3d01ea3580e614c5deb4ea0bf3a2cc13e792e7c1b674c5029ad93dae9002d7f0`
  - `chrome-night-sdr`
    `ed49185b614138d97531a4d103fd4a7a3aee05087c56b3744c706c17c4100557` → `3b1acc0b7cd40e190f0df280c24d2a0dc26be84ca628101505f8df8c74959dcb`
  - `chrome-night-scene-linear`
    `94f57fabf1be209376074776ca1cfe9db1254109ae0761382aa484c275c01c0a` → `c71bee067d8607eb65319358f3babf6dff9cd66be6ca73118e40c82354ea3b9b`
- 2026-11-25 Planner: `APPLE-PRESENTATION` WP8 stopped `BLOCKED needs_dependency`. WP10 and WP11 proved the native
  segment's lifecycle only inside the copy/select witness, and no `NativeProvider` exists for MetalFX to implement.
  The module list gives this module the native segment, so WP13 was added to separate the segment from its
  providers, with the witness as the first and a small second provider as the proof that the interface carries
  what MetalFX needs. No Done item changed. [WP8 handoff](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP8-handoff.md)
- 2026-11-25 Planner: revised WP13 after [the design review](../../../.orchestrate/evidence/APPLE-TILE/design-review.md).
  Must Fix 1: a dropped twin candidate keeps its history after a healthy acquisition refusal, a dropped native
  one never does, the witness's twin still follows its native side, and D13.2 proves both discards. Must Fix 2:
  D13.2 requires the second frame's output to hold content only its own rectangle has. Suggestions 3 and 4
  taken in the design and plan file; no Done item changed.
  [Full entry](../../../.orchestrate/evidence/APPLE-TILE/log-entries.md#entry-7).

- 2026-11-25 Builder, WP13. Extracted the Metal segment and moved the copy/select witness onto
  `NativeProvider`. Explicit witness runs still request Metal on either scene recipe. Ordinary
  provider admission follows the generation recipe. The eight witness cases passed on Mac Metal.
  The second provider proved exact rectangle changes, private history resets, twin history through
  a refused acquisition, rejection to the named twin and provider-specific completion timing.
  [D13.1](../../../.orchestrate/evidence/APPLE-TILE/WP13/D13.1.md) ·
  [D13.2](../../../.orchestrate/evidence/APPLE-TILE/WP13/D13.2.md).

- 2026-11-25 Builder, WP13 review fixes. The witness report reads the prepared binding across capture-stage
  rebuilds. The tone stage and tap use the provider output grid, and the presenter fits that grid to the drawable.
  Mac Metal passed the eight existing witness cases, the new report regression and the three provider cases.
  The expanded case compares complete 96×64 native and SDR captures on both recipes, including a marker beyond
  the 64×64 render grid. [D13.1](../../../.orchestrate/evidence/APPLE-TILE/WP13/review-fix/D13.1.md) ·
  [D13.2](../../../.orchestrate/evidence/APPLE-TILE/WP13/review-fix/D13.2.md).

- 2026-11-25 Builder, WP13 capture review fix. The tap checks the byte allowance against the compiled capture
  texture's grid before allocating replacement targets. Mac Metal passed nine witness tests, three provider
  tests and sixteen submitted-capture tests. The 65×37 scene-linear refusal and the 96×64 provider SDR
  refusal both recorded zero starts of replacement target allocation. An admissible retry captured the
  full image in each case.
  [D13.1](../../../.orchestrate/evidence/APPLE-TILE/WP13/capture-preflight/D13.1.md) ·
  [D13.2](../../../.orchestrate/evidence/APPLE-TILE/WP13/capture-preflight/D13.2.md).

- 2026-11-28 ATMOSPHERE WP13 regenerated the native and two Chrome day exact references using
  APPLE-TILE's existing capture code on render commit `1cc1565ad`. Camera-centred Sun
  cascades, casts filtered by width, and texel-scaled contact bias moved the Sun shadows.
  Both Chrome night sets were byte-identical across all 481 captures. The native night stills and
  route sample identities were also byte-identical.

  | Reference under `examples/v1-game/tests/fixtures/exact-images/` | Old SHA-256 | New SHA-256 |
  |---|---|---|
  | `chrome/chrome-prechange-linear-3/manifest.json.gz` | `3d01ea3580e614c5deb4ea0bf3a2cc13e792e7c1b674c5029ad93dae9002d7f0` | `f08cebd8714ab4686e8de3dcdbbc8347d2584a8faff584add7f6858e12ba90ca` |
  | `chrome/prechange-chrome-fixed-manifest.json.gz` | `19f75ffb486246f29554120f8ce8fa5b5abaa4132ff32139d114e8757b2fcbe9` | `8223ecb015aa7af0c4e6587d25bd2f36930da19d84ce838d5448c2038038685e` |
  | `native/letterbox-bgra8-1/mirror-light-present.png` | `08b0b381e68cce570a833a9992eea0c05178db243589b3666aacb8840d427e83` | `b34e875381a11dcb8053416b6c7b2e66c874bd1909df869acde651717d7b595f` |
  | `native/letterbox-bgra8-1/mirror-light.surface-bgra8.gz` | `b887390b59751882b5d790c6c0b93e8a67b09c875bf2bfd02a37cc72a1cc9c45` | `c1f7c4cb4844913d1795326dedb9a884540090ee89bd06d0842c2005c7a52084` |
  | `native/letterbox-bgra8-srgb-1/mirror-light-present.png` | `08b0b381e68cce570a833a9992eea0c05178db243589b3666aacb8840d427e83` | `b34e875381a11dcb8053416b6c7b2e66c874bd1909df869acde651717d7b595f` |
  | `native/letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz` | `b887390b59751882b5d790c6c0b93e8a67b09c875bf2bfd02a37cc72a1cc9c45` | `c1f7c4cb4844913d1795326dedb9a884540090ee89bd06d0842c2005c7a52084` |
  | `native/scene-linear-1/approach.rgba16f.gz` | `e6457ff07fab60120d441e0fae3a7e60d98205c267c28487f6cf5359f4db6db5` | `ec9b0ba7ea35c38941bc0bb97112379115533699926bddb31545dffcff9caf48` |
  | `native/scene-linear-1/approach.surface-bgra8.gz` | `2cd35faec952bdba77acdc888c28aede78898a1a96853652e3710ad1c55e0807` | `411a3f272f7696641b676d1a6c6cebdb15a260e09f02e534ed2b2817d83e13ff` |
  | `native/scene-linear-1/mirror-light.rgba16f.gz` | `51f01a26fd9a10f7c656b3f4cfa451abf783a03bcbc55e18ba5dccb847d8f89b` | `cc9fc9603641b14c113e7da0f6a8d673c944060f82b575df64012750af760e26` |
  | `native/scene-linear-1/mirror-light.surface-bgra8.gz` | `934a6bdbd6e9c09126ccaf6bad03c13ba91d9483fb5e782b490d2981ce46eef5` | `aa3692900f10416d7f8b773f912a78001214f0afeb87ad0e72b10c29b01f97ca` |
  | `native/scene-linear-1/post-cut.rgba16f.gz` | `b448b7f6efe8b0c793c97d07022ab28f04f077ab2c5ba1e4d11018fd03e2d942` | `9c78b36eb52aef5ae1eaefae682495c22e47213657579f115b4ee327aa473877` |
  | `native/scene-linear-1/post-cut.surface-bgra8.gz` | `cd59002d914d1eff1b724dd56658ef6de7409cd15a51cdbacffae73019cd2642` | `99eea50ad8979824d6b7508c8c460925dfc77cf81abac40b46e98ed5dbdff0da` |
  | `native/scene-linear-1/pre-cut.rgba16f.gz` | `5bb15f54aabe4d76cbe0554836a63a8ae9fbcf464e7031071772f625390e0577` | `125ca9b00c536e8297f2cfeba8602646bf6d4ca79faab8d18d345bf81e67fa3b` |
  | `native/scene-linear-1/pre-cut.surface-bgra8.gz` | `ae18d5691db5b72eb767d80dd2daa395176961a3a3e8715df9b69bc9a7a09244` | `f35cb08a483444a169dfee5f3fa09d5400e3188e26a2a92d64d5fa4287d11952` |
  | `native/sdr-1/approach.png` | `809ba76fc94bb1a2b46293c5643e4d860336d44638d182af7dcbbbca989411a1` | `786c8b5a19dec0e8c8ae029f1c3d344d1b01cf93a8dfdb3fbf0177333cf87def` |
  | `native/sdr-1/approach.surface-bgra8.gz` | `2cd35faec952bdba77acdc888c28aede78898a1a96853652e3710ad1c55e0807` | `411a3f272f7696641b676d1a6c6cebdb15a260e09f02e534ed2b2817d83e13ff` |
  | `native/sdr-1/mirror-light.png` | `74215dfbe907701675d76a0a9fd78bcc62867a5cc558420ba9863ac25163b9eb` | `0abc57e719602e3d8f8388e078dde9a85a959fde9be3048fb8ecdd31803caf24` |
  | `native/sdr-1/mirror-light.surface-bgra8.gz` | `934a6bdbd6e9c09126ccaf6bad03c13ba91d9483fb5e782b490d2981ce46eef5` | `aa3692900f10416d7f8b773f912a78001214f0afeb87ad0e72b10c29b01f97ca` |
  | `native/sdr-1/post-cut.png` | `8b4b7ae010bec957b64079f98ca5afbfe8a3e02b952a581e2d5d908574a28bca` | `767d93eeeb04d20acaa36ebfb7bfcf5bc87a21d773b71cce9c478ed60bc33746` |
  | `native/sdr-1/post-cut.surface-bgra8.gz` | `cd59002d914d1eff1b724dd56658ef6de7409cd15a51cdbacffae73019cd2642` | `99eea50ad8979824d6b7508c8c460925dfc77cf81abac40b46e98ed5dbdff0da` |
  | `native/sdr-1/pre-cut.png` | `2b5c8522e79a38c663bcfe3a6da0bbadbe3575d9179ee6e6111c558b808b14c2` | `75a20f8fba0e20a28c0ec87b3732a2b3d6fcd6fd345078eba88eb12d46c1c5c6` |
  | `native/sdr-1/pre-cut.surface-bgra8.gz` | `ae18d5691db5b72eb767d80dd2daa395176961a3a3e8715df9b69bc9a7a09244` | `f35cb08a483444a169dfee5f3fa09d5400e3188e26a2a92d64d5fa4287d11952` |
  | `native/sun-linear/checkpoint-0.rgba16f.gz` | `073c6ac95ed8952597cc97a483e399ed2898b68357dd65782ef6d0e0430e1254` | `3fa34613503d249b7505582da669ca9fc735aa0537e09e04b1bb0483f804cce8` |
  | `native/sun-sdr/checkpoint-0.png` | `3a69a89679180afe8d8045b917cbf5408a1c41d9d2b7667bbfd494b263f9e005` | `d8f049d12c8e4525f6b109ac744cf215b7a3f4d20b14ed3819b8737a955e3cb9` |


- 2026-11-28 ATMOSPHERE WP13 regenerated the following native and Chrome day references after
  [rule 7](../ATMOSPHERE/DESIGN.md#rule-7) split the near-cascade outline across four drawings.
  The native night stills and the route identities matched the starting references. Each Chrome night
  set matched all 481 submitted hashes. The near-plane checkpoint remained byte-identical.

  | Reference under `examples/v1-game/tests/fixtures/exact-images/` | Old SHA-256 | New SHA-256 |
  |---|---|---|
  | `chrome/chrome-prechange-linear-3/manifest.json.gz` | `3d01ea3580e614c5deb4ea0bf3a2cc13e792e7c1b674c5029ad93dae9002d7f0` | `4a56e7e89df014d3ab6341c9e8b2307367a1dd6730be99732db3e6edd107eb35` |
  | `chrome/prechange-chrome-fixed-manifest.json.gz` | `19f75ffb486246f29554120f8ce8fa5b5abaa4132ff32139d114e8757b2fcbe9` | `c153440f0a585f599881362da9252bba0e02992c9e47dd381046b7f7db70b7bf` |
  | `native/letterbox-bgra8-1/mirror-light-present.png` | `08b0b381e68cce570a833a9992eea0c05178db243589b3666aacb8840d427e83` | `c3feb47ef866af81177833f0367ed34a3fdf78bef572d6030844c5e5874e9655` |
  | `native/letterbox-bgra8-1/mirror-light.surface-bgra8.gz` | `b887390b59751882b5d790c6c0b93e8a67b09c875bf2bfd02a37cc72a1cc9c45` | `ccbf5a2579fa2552c87b60e91c2af47593526af9b737d84d318316c72ef49984` |
  | `native/letterbox-bgra8-srgb-1/mirror-light-present.png` | `08b0b381e68cce570a833a9992eea0c05178db243589b3666aacb8840d427e83` | `c3feb47ef866af81177833f0367ed34a3fdf78bef572d6030844c5e5874e9655` |
  | `native/letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz` | `b887390b59751882b5d790c6c0b93e8a67b09c875bf2bfd02a37cc72a1cc9c45` | `ccbf5a2579fa2552c87b60e91c2af47593526af9b737d84d318316c72ef49984` |
  | `native/scene-linear-1/approach.rgba16f.gz` | `e6457ff07fab60120d441e0fae3a7e60d98205c267c28487f6cf5359f4db6db5` | `055b142042a08833505c55a9dc7baf7219d5f1a0ddf833cc6d6adb5618be9d15` |
  | `native/scene-linear-1/approach.surface-bgra8.gz` | `2cd35faec952bdba77acdc888c28aede78898a1a96853652e3710ad1c55e0807` | `9739130d0162976f8b14a4bc9170f433970f407e019023db316cdc8fa07976ef` |
  | `native/scene-linear-1/mirror-light.rgba16f.gz` | `51f01a26fd9a10f7c656b3f4cfa451abf783a03bcbc55e18ba5dccb847d8f89b` | `de6def4d39251582be71002b38d251a6a1f0667994b48f712e255d8e65f1ec6c` |
  | `native/scene-linear-1/mirror-light.surface-bgra8.gz` | `934a6bdbd6e9c09126ccaf6bad03c13ba91d9483fb5e782b490d2981ce46eef5` | `68847b54ffbf1d32622d37b2ce1abf71c2c7d25daae461466e3597f0a7f60738` |
  | `native/scene-linear-1/post-cut.rgba16f.gz` | `b448b7f6efe8b0c793c97d07022ab28f04f077ab2c5ba1e4d11018fd03e2d942` | `098e3b88b1cb85ea836a9017f48dfbf369ab94a3390d0ae55b4e203364870d05` |
  | `native/scene-linear-1/post-cut.surface-bgra8.gz` | `cd59002d914d1eff1b724dd56658ef6de7409cd15a51cdbacffae73019cd2642` | `c82158730c9df38b6bc72b4da3642d5967480d29eb78d7e609006c1e4eb06ceb` |
  | `native/scene-linear-1/pre-cut.rgba16f.gz` | `5bb15f54aabe4d76cbe0554836a63a8ae9fbcf464e7031071772f625390e0577` | `3d6ffa4b03dfb8045bfddd670a6de87f0787ddaaf1539a31f0a18f8fad4e60c4` |
  | `native/scene-linear-1/pre-cut.surface-bgra8.gz` | `ae18d5691db5b72eb767d80dd2daa395176961a3a3e8715df9b69bc9a7a09244` | `1e4ed70e066847cc47dbdeab0ce4662176d6c59a926f03c01e019146fe596c46` |
  | `native/sdr-1/approach.png` | `809ba76fc94bb1a2b46293c5643e4d860336d44638d182af7dcbbbca989411a1` | `06af6b3a119e1f68787135b6d3783932e2b35d7d9e7fa7444ce7ee8606cdafb4` |
  | `native/sdr-1/approach.surface-bgra8.gz` | `2cd35faec952bdba77acdc888c28aede78898a1a96853652e3710ad1c55e0807` | `9739130d0162976f8b14a4bc9170f433970f407e019023db316cdc8fa07976ef` |
  | `native/sdr-1/mirror-light.png` | `74215dfbe907701675d76a0a9fd78bcc62867a5cc558420ba9863ac25163b9eb` | `3c580eb5d03cff9ca5dcc18a3a51156b7e039f4ffe69ef13080560c382f9c8db` |
  | `native/sdr-1/mirror-light.surface-bgra8.gz` | `934a6bdbd6e9c09126ccaf6bad03c13ba91d9483fb5e782b490d2981ce46eef5` | `68847b54ffbf1d32622d37b2ce1abf71c2c7d25daae461466e3597f0a7f60738` |
  | `native/sdr-1/post-cut.png` | `8b4b7ae010bec957b64079f98ca5afbfe8a3e02b952a581e2d5d908574a28bca` | `497401f4e8dfbc8fc5c0ef4f10c0d6da5bec3c1bd018faa0baf50ef7a315d324` |
  | `native/sdr-1/post-cut.surface-bgra8.gz` | `cd59002d914d1eff1b724dd56658ef6de7409cd15a51cdbacffae73019cd2642` | `c82158730c9df38b6bc72b4da3642d5967480d29eb78d7e609006c1e4eb06ceb` |
  | `native/sdr-1/pre-cut.png` | `2b5c8522e79a38c663bcfe3a6da0bbadbe3575d9179ee6e6111c558b808b14c2` | `d8810ec42cc1998030e3db996110a2b1b502356d3ea52f2a16844e57ff402bc2` |
  | `native/sdr-1/pre-cut.surface-bgra8.gz` | `ae18d5691db5b72eb767d80dd2daa395176961a3a3e8715df9b69bc9a7a09244` | `1e4ed70e066847cc47dbdeab0ce4662176d6c59a926f03c01e019146fe596c46` |
  | `native/sun-linear/checkpoint-0.rgba16f.gz` | `073c6ac95ed8952597cc97a483e399ed2898b68357dd65782ef6d0e0430e1254` | `4c0fb8e370a7e9b383fef5ba367874a61bcef8a83acabadd4f87e51832512044` |
  | `native/sun-sdr/checkpoint-0.png` | `3a69a89679180afe8d8045b917cbf5408a1c41d9d2b7667bbfd494b263f9e005` | `0f21144e1ac1d4241a83bef2e2e86a7bedb4a37b8a9f5ef6e26aff22fe966174` |

- ATMOSPHERE WP13 refreshes the three Sun-shadow sets after reserving the full
  guard band in each shifted drawing. The production fit is from `fd0568ae7`.
  The two Chrome night sets and the native night and near-plane samples
  retained their reference bytes.
  [Capture and SHA-256 record](../../../.orchestrate/evidence/ATMOSPHERE/WP13/guard-band/reference-shas.json)

  | Reference under the exact images directory | Old SHA-256 | New SHA-256 |
  |---|---|---|
  | `chrome/chrome-prechange-linear-3/manifest.json.gz` | `4a56e7e89df014d3ab6341c9e8b2307367a1dd6730be99732db3e6edd107eb35` | `49c184a7093a4cdcdc1a654aeb8e03d163cfbf41edd475ff40827750edfe23e8` |
  | `chrome/prechange-chrome-fixed-manifest.json.gz` | `c153440f0a585f599881362da9252bba0e02992c9e47dd381046b7f7db70b7bf` | `4cae7ba415e3b2af33b5518ab675b5908e2d67078984a51a7bd88b7fcd032d6b` |
  | `native/letterbox-bgra8-1/mirror-light-present.png` | `c3feb47ef866af81177833f0367ed34a3fdf78bef572d6030844c5e5874e9655` | `42eb53ef19668006e5a653e11d0ab21f5d26b3c2f625e8fc03cb5a7bbd46f1be` |
  | `native/letterbox-bgra8-1/mirror-light.surface-bgra8.gz` | `ccbf5a2579fa2552c87b60e91c2af47593526af9b737d84d318316c72ef49984` | `052c336663388effe823bcc911ae7aaf953e6a653fbaf404ab6347c3f953198a` |
  | `native/letterbox-bgra8-srgb-1/mirror-light-present.png` | `c3feb47ef866af81177833f0367ed34a3fdf78bef572d6030844c5e5874e9655` | `42eb53ef19668006e5a653e11d0ab21f5d26b3c2f625e8fc03cb5a7bbd46f1be` |
  | `native/letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz` | `ccbf5a2579fa2552c87b60e91c2af47593526af9b737d84d318316c72ef49984` | `052c336663388effe823bcc911ae7aaf953e6a653fbaf404ab6347c3f953198a` |
  | `native/scene-linear-1/approach.rgba16f.gz` | `055b142042a08833505c55a9dc7baf7219d5f1a0ddf833cc6d6adb5618be9d15` | `640142d5399895f233271d3923bfe397568e6670720bf3e656a23ae24d8ea97a` |
  | `native/scene-linear-1/approach.surface-bgra8.gz` | `9739130d0162976f8b14a4bc9170f433970f407e019023db316cdc8fa07976ef` | `816ba76e4206a516e9d3f3c9a232912e32e6dfd01028baea10bdaf3ec5a13c67` |
  | `native/scene-linear-1/mirror-light.rgba16f.gz` | `de6def4d39251582be71002b38d251a6a1f0667994b48f712e255d8e65f1ec6c` | `d0af5ef74b52a86f4784616839796ff4035fede06ea70184ccf6d39540b2d227` |
  | `native/scene-linear-1/mirror-light.surface-bgra8.gz` | `68847b54ffbf1d32622d37b2ce1abf71c2c7d25daae461466e3597f0a7f60738` | `f44f94571880ac55696e561b34e3d8c1b6b49546119394188dddad17f3a597e4` |
  | `native/scene-linear-1/post-cut.rgba16f.gz` | `098e3b88b1cb85ea836a9017f48dfbf369ab94a3390d0ae55b4e203364870d05` | `5747668e061e56a93a4b1409a82e43d1a01be1e67db136e2fa098760d3c7912f` |
  | `native/scene-linear-1/post-cut.surface-bgra8.gz` | `c82158730c9df38b6bc72b4da3642d5967480d29eb78d7e609006c1e4eb06ceb` | `d56e9b5e48a29562d160d37cf5167e27086b9bfd85f2e936e401bd4e524cde65` |
  | `native/scene-linear-1/pre-cut.rgba16f.gz` | `3d6ffa4b03dfb8045bfddd670a6de87f0787ddaaf1539a31f0a18f8fad4e60c4` | `65d2949908d0ef646dc426b202cfd588d588b081b6cb851ed503dbd79744eae9` |
  | `native/scene-linear-1/pre-cut.surface-bgra8.gz` | `1e4ed70e066847cc47dbdeab0ce4662176d6c59a926f03c01e019146fe596c46` | `142af8c1df57c01f83d6186b95a2d4545ea4707b5da095035bd65952b4a137ac` |
  | `native/sdr-1/approach.png` | `06af6b3a119e1f68787135b6d3783932e2b35d7d9e7fa7444ce7ee8606cdafb4` | `4f6cd7b1b5b5fc7f3c1057dfb4feb3cc738f21ee53c9ba5a4b6e0aaa3570d015` |
  | `native/sdr-1/approach.surface-bgra8.gz` | `9739130d0162976f8b14a4bc9170f433970f407e019023db316cdc8fa07976ef` | `816ba76e4206a516e9d3f3c9a232912e32e6dfd01028baea10bdaf3ec5a13c67` |
  | `native/sdr-1/mirror-light.png` | `3c580eb5d03cff9ca5dcc18a3a51156b7e039f4ffe69ef13080560c382f9c8db` | `c32431bb0096c6d0dc3edf99d5a3bca199f7920e2bd8eb39316f18890833a1a5` |
  | `native/sdr-1/mirror-light.surface-bgra8.gz` | `68847b54ffbf1d32622d37b2ce1abf71c2c7d25daae461466e3597f0a7f60738` | `f44f94571880ac55696e561b34e3d8c1b6b49546119394188dddad17f3a597e4` |
  | `native/sdr-1/post-cut.png` | `497401f4e8dfbc8fc5c0ef4f10c0d6da5bec3c1bd018faa0baf50ef7a315d324` | `5c6be1b93238f14de0b5e7f2fb21d6c0638fcd3bd943e07d897016c64317a80c` |
  | `native/sdr-1/post-cut.surface-bgra8.gz` | `c82158730c9df38b6bc72b4da3642d5967480d29eb78d7e609006c1e4eb06ceb` | `d56e9b5e48a29562d160d37cf5167e27086b9bfd85f2e936e401bd4e524cde65` |
  | `native/sdr-1/pre-cut.png` | `d8810ec42cc1998030e3db996110a2b1b502356d3ea52f2a16844e57ff402bc2` | `9804b281c63d4cf86b2d3ba2af0fe0df493abb56e490c529e02d8a97329eb125` |
  | `native/sdr-1/pre-cut.surface-bgra8.gz` | `1e4ed70e066847cc47dbdeab0ce4662176d6c59a926f03c01e019146fe596c46` | `142af8c1df57c01f83d6186b95a2d4545ea4707b5da095035bd65952b4a137ac` |
  | `native/sun-linear/checkpoint-0.rgba16f.gz` | `4c0fb8e370a7e9b383fef5ba367874a61bcef8a83acabadd4f87e51832512044` | `206cbcfc07af0af5efea1b385282b887da844c141d013fe4db3fdb5f5119d12e` |
  | `native/sun-sdr/checkpoint-0.png` | `0f21144e1ac1d4241a83bef2e2e86a7bedb4a37b8a9f5ef6e26aff22fe966174` | `cfb2c367926c304aefbd8c059c83852d13027a7664c877179688703ed50c365d` |

- ATMOSPHERE WP15 corrects the final WP13 native reference refresh in
  `6d7412a2b`. A fresh release build of the committed Sun guard band at
  `fd0568ae7` and a fresh registered valley cook reproduced the submitted
  Metal bytes below. The old refresh came from a different executable.
  The build input responsible for that executable difference is unknown.
  [Metal capture and byte evidence](../../../.orchestrate/evidence/ATMOSPHERE/WP15/README.md)

  | Reference under the exact images directory | Old SHA-256 | New SHA-256 |
  |---|---|---|
  | `native/letterbox-bgra8-1/mirror-light-present.png` | `42eb53ef19668006e5a653e11d0ab21f5d26b3c2f625e8fc03cb5a7bbd46f1be` | `ffd8ef5607b6ac3c2f91b5564d5d2fa57533623a7ba1e9f24065d02b96045fa4` |
  | `native/letterbox-bgra8-1/mirror-light.surface-bgra8.gz` | `052c336663388effe823bcc911ae7aaf953e6a653fbaf404ab6347c3f953198a` | `ecedadb8fe1df0753e586b1cb91fc469ac572112ae39bcf5739d39d2f1b120ae` |
  | `native/letterbox-bgra8-srgb-1/mirror-light-present.png` | `42eb53ef19668006e5a653e11d0ab21f5d26b3c2f625e8fc03cb5a7bbd46f1be` | `ffd8ef5607b6ac3c2f91b5564d5d2fa57533623a7ba1e9f24065d02b96045fa4` |
  | `native/letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz` | `052c336663388effe823bcc911ae7aaf953e6a653fbaf404ab6347c3f953198a` | `ecedadb8fe1df0753e586b1cb91fc469ac572112ae39bcf5739d39d2f1b120ae` |
  | `native/scene-linear-1/approach.rgba16f.gz` | `640142d5399895f233271d3923bfe397568e6670720bf3e656a23ae24d8ea97a` | `67b3064206b4b3f66e0af72ca4d03e4098a912fd2b12d7159c857e0ec2885dc8` |
  | `native/scene-linear-1/approach.surface-bgra8.gz` | `816ba76e4206a516e9d3f3c9a232912e32e6dfd01028baea10bdaf3ec5a13c67` | `8a40f379968c3c9434a0d4e0f7b96f0cf0097699537da953eef9cd9166342537` |
  | `native/scene-linear-1/mirror-light.rgba16f.gz` | `d0af5ef74b52a86f4784616839796ff4035fede06ea70184ccf6d39540b2d227` | `d5143c9f5e51ab7170f6eb1be92851c0c26be916f7c8efe78938eb78570e41e7` |
  | `native/scene-linear-1/mirror-light.surface-bgra8.gz` | `f44f94571880ac55696e561b34e3d8c1b6b49546119394188dddad17f3a597e4` | `3b7c4436ec4a85595db94a3ce72e90831dbdb57e5c7591a458756d39d8fa4f4a` |
  | `native/scene-linear-1/post-cut.rgba16f.gz` | `5747668e061e56a93a4b1409a82e43d1a01be1e67db136e2fa098760d3c7912f` | `333f9aa24710f73480b827a427c2fac517a9f588fbc964613d61ef1b5d1d84be` |
  | `native/scene-linear-1/post-cut.surface-bgra8.gz` | `d56e9b5e48a29562d160d37cf5167e27086b9bfd85f2e936e401bd4e524cde65` | `60145387b5548116f1251f391ae18b9039ed9eeeabda65a5f04dd0f81bd5a7cd` |
  | `native/scene-linear-1/pre-cut.rgba16f.gz` | `65d2949908d0ef646dc426b202cfd588d588b081b6cb851ed503dbd79744eae9` | `46bcf38b9b4624bcfd6a52c7df6561fb302ec50bcd6d1f0f4c1acb8eba7cbc3d` |
  | `native/scene-linear-1/pre-cut.surface-bgra8.gz` | `142af8c1df57c01f83d6186b95a2d4545ea4707b5da095035bd65952b4a137ac` | `8e6b1861dfe505bda4f867a8da74a531e8f77ee6a33747218464c1f88117c60e` |
  | `native/sdr-1/approach.png` | `4f6cd7b1b5b5fc7f3c1057dfb4feb3cc738f21ee53c9ba5a4b6e0aaa3570d015` | `84a846432b7e8dd172671df05cd8d0a8a663e68db3b80031e06a050716487efc` |
  | `native/sdr-1/approach.surface-bgra8.gz` | `816ba76e4206a516e9d3f3c9a232912e32e6dfd01028baea10bdaf3ec5a13c67` | `8a40f379968c3c9434a0d4e0f7b96f0cf0097699537da953eef9cd9166342537` |
  | `native/sdr-1/mirror-light.png` | `c32431bb0096c6d0dc3edf99d5a3bca199f7920e2bd8eb39316f18890833a1a5` | `4c1212be51935ac107c555c000d135cbb197ce4da1a4e68a2cffdade16e4d814` |
  | `native/sdr-1/mirror-light.surface-bgra8.gz` | `f44f94571880ac55696e561b34e3d8c1b6b49546119394188dddad17f3a597e4` | `3b7c4436ec4a85595db94a3ce72e90831dbdb57e5c7591a458756d39d8fa4f4a` |
  | `native/sdr-1/post-cut.png` | `5c6be1b93238f14de0b5e7f2fb21d6c0638fcd3bd943e07d897016c64317a80c` | `a14db813bdf91153fea22db6b180f630ad2c22891c573df286302e4297cf62ba` |
  | `native/sdr-1/post-cut.surface-bgra8.gz` | `d56e9b5e48a29562d160d37cf5167e27086b9bfd85f2e936e401bd4e524cde65` | `60145387b5548116f1251f391ae18b9039ed9eeeabda65a5f04dd0f81bd5a7cd` |
  | `native/sdr-1/pre-cut.png` | `9804b281c63d4cf86b2d3ba2af0fe0df493abb56e490c529e02d8a97329eb125` | `11a43179fd644ac38e00162678a3a3b849aaef885f4057b0c30c55e60e71706c` |
  | `native/sdr-1/pre-cut.surface-bgra8.gz` | `142af8c1df57c01f83d6186b95a2d4545ea4707b5da095035bd65952b4a137ac` | `8e6b1861dfe505bda4f867a8da74a531e8f77ee6a33747218464c1f88117c60e` |
  | `native/sun-linear/checkpoint-0.rgba16f.gz` | `206cbcfc07af0af5efea1b385282b887da844c141d013fe4db3fdb5f5119d12e` | `29aac6ae7a60d7691eb690843623504ecd4222ffaa1918ab2dbe79845a69ffbf` |

- 2026-11-29 WP14 planned to separate fixed comparisons from realtime motion in both native matrices. All existing arms remain available while BASELINE-GUARD WP4 changes their schedule.
- 2026-11-29 WP14 design review, Must Fix 1. The design records where M1 and M2 interleave motion and fixed comparisons. WP14.1 now checks dispatch order and the M2 case where an incomplete Portable capture exits 75 before a later Apple tile mismatch can be judged. Completing that capture exposes the mismatch and exits 1.

- 2026-11-29 WP14 exposes `--selection fixed` and `--selection realtime` in M1 and M2, with the combined order as the default. Fixed children use progress deadlines and report the last observed capture step on a stall. The native comparison scripts were repinned under the tier ruling.
- The Mac item checks passed with CPU stand-ins. The scheduled exact-images run covers the registered native-size captures. [WP14.1 arm inventory](../../../.orchestrate/evidence/APPLE-TILE/WP14/WP14.1.md) · [WP14.2 completion and refusals](../../../.orchestrate/evidence/APPLE-TILE/WP14/WP14.2.md).

- 2026-11-29 ATMOSPHERE WP14 regenerates the registered exact sets for the showcase’s screen-space
  ambient occlusion under [the WP14 ruling](../ARCHITECTURE.md#ruling-on-atmosphere-wp14).
  The capture source is `a3b49aa1c2ac7efca08c0344f83d768d13fef8ed`. Moved sets are `apple-tile-native`, `chrome-day-sdr`, `chrome-day-scene-linear`, `chrome-night-sdr`, `chrome-night-scene-linear`.
  All five sets moved.
  The off controls matched the previous registered samples. The new masks bound occlusion by the
  ordinary forward colour and check the SDR highlight response independently.
  [Capture and signed inspection](../../../.orchestrate/evidence/ATMOSPHERE/WP14/exact-resume.md)

  | Reference under the exact images directory | Old SHA-256 | New SHA-256 |
  |---|---|---|
  | `chrome/chrome-prechange-linear-3/manifest.json.gz` | `49c184a7093a4cdcdc1a654aeb8e03d163cfbf41edd475ff40827750edfe23e8` | `199dff1d53514d129d87fcd7f8a88294b2059ab9af5f3f0fc795fdb38afe30b3` |
  | `chrome/chrome-prechange-night-linear/manifest.json.gz` | `c71bee067d8607eb65319358f3babf6dff9cd66be6ca73118e40c82354ea3b9b` | `1dd4e20baf3f1cd99ee87a3d78917a94a5e5b7713a4479d9c30e8d43200fc79a` |
  | `chrome/chrome-prechange-night-sdr/manifest.json.gz` | `3b1acc0b7cd40e190f0df280c24d2a0dc26be84ca628101505f8df8c74959dcb` | `4e4599b5736b0856e67bc9804b708ea9e54e294734da77f02e58b9c00c98db52` |
  | `chrome/prechange-chrome-fixed-manifest.json.gz` | `4cae7ba415e3b2af33b5518ab675b5908e2d67078984a51a7bd88b7fcd032d6b` | `37efaf95df0e3b9f472e78254fa2eaf7ce0ea7190f4beda4b2fb1e976697b33e` |
  | `native/letterbox-bgra8-1/mirror-light-present.png` | `ffd8ef5607b6ac3c2f91b5564d5d2fa57533623a7ba1e9f24065d02b96045fa4` | `212419f854a9e7bf94c833d8247376a8a4373e2a03bea1c3b5f24849132990a7` |
  | `native/letterbox-bgra8-1/mirror-light.surface-bgra8.gz` | `ecedadb8fe1df0753e586b1cb91fc469ac572112ae39bcf5739d39d2f1b120ae` | `6896e5074f8e98af291c6e9070bdff678258a025f0dab054b11a28b8460377f3` |
  | `native/letterbox-bgra8-srgb-1/mirror-light-present.png` | `ffd8ef5607b6ac3c2f91b5564d5d2fa57533623a7ba1e9f24065d02b96045fa4` | `212419f854a9e7bf94c833d8247376a8a4373e2a03bea1c3b5f24849132990a7` |
  | `native/letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz` | `ecedadb8fe1df0753e586b1cb91fc469ac572112ae39bcf5739d39d2f1b120ae` | `6896e5074f8e98af291c6e9070bdff678258a025f0dab054b11a28b8460377f3` |
  | `native/night-linear-off/checkpoint-0.rgba16f.gz` | `b6f96a68d0e50416efcdd7e3cef6371065751128e3dd3ed32e1770f1122bd29c` | `e79a0a14f5a3663c0018a5979c9181a0760b920437b2174dcb46bfc9b2a71a47` |
  | `native/night-linear/checkpoint-0.rgba16f.gz` | `04cee25b73b1572fab5923e64911f98b5c794868c554586c1a9fc4b9663b4307` | `fae658f42edab3998591e21a242f1581be931cfb8b43ff336cf539e41df645e3` |
  | `native/night-sdr-off/checkpoint-0.png` | `7661c2462a5226491caf5575d08f39cde7d0290f66d44ed55cba50477490cae9` | `e7e8a17cd7359a588ebc6a9aae67969eb6c9381b2466626c91f89ca1b8de5501` |
  | `native/night-sdr/checkpoint-0.png` | `16fcaaca8141bb5ac48bc63e9450e5ec9c54a972066a75eb3359da1b9fa1cfa9` | `410287a783085f705ab536811c426d371fdcdf9e45d0211a0258ba587a590d50` |
  | `native/scene-linear-1/approach.rgba16f.gz` | `67b3064206b4b3f66e0af72ca4d03e4098a912fd2b12d7159c857e0ec2885dc8` | `5cf4e167c6bc4974f06ecba49deabca03e9beebabe9a63dfdf73f449cb18023d` |
  | `native/scene-linear-1/approach.surface-bgra8.gz` | `8a40f379968c3c9434a0d4e0f7b96f0cf0097699537da953eef9cd9166342537` | `220566c736506e73ad8e16d2219aebfc984188105c7d0e72308e745567c2bff2` |
  | `native/scene-linear-1/mirror-light.rgba16f.gz` | `d5143c9f5e51ab7170f6eb1be92851c0c26be916f7c8efe78938eb78570e41e7` | `54e97b8ec38c60deeadf1a793083c26f5e5dbaa4049d9937ab262147e85177fd` |
  | `native/scene-linear-1/mirror-light.surface-bgra8.gz` | `3b7c4436ec4a85595db94a3ce72e90831dbdb57e5c7591a458756d39d8fa4f4a` | `94edd68e99fb53b6d4d3569900d46e95c6e5519486a62f8ba0a1dda84c62d287` |
  | `native/scene-linear-1/near-plane.rgba16f.gz` | `fbbcdd4378c841f20183e986147e15090bfd712c62fc7821817768ed5597bcc5` | `7eef91a5d2e95a511d87ac0e3860bf6a685dc3f824661f51f17bf10512d856be` |
  | `native/scene-linear-1/near-plane.surface-bgra8.gz` | `0b2eb247720fccedea511a8ac8418f7f05b56f7f3e71388459b248285abc7857` | `6929f211caa5907ed3bc5737808aa655c838f3511e3dc850bbaea5b58adc8180` |
  | `native/scene-linear-1/post-cut.rgba16f.gz` | `333f9aa24710f73480b827a427c2fac517a9f588fbc964613d61ef1b5d1d84be` | `9d8e4f4e8241aab30c41a5b57da4ca74cc7b326643364fd7cdd2dc6a17308aae` |
  | `native/scene-linear-1/post-cut.surface-bgra8.gz` | `60145387b5548116f1251f391ae18b9039ed9eeeabda65a5f04dd0f81bd5a7cd` | `5f1d1e9ff6087e379eb35149e90d74cd288db3c298de012f131144c72ade4328` |
  | `native/scene-linear-1/pre-cut.rgba16f.gz` | `46bcf38b9b4624bcfd6a52c7df6561fb302ec50bcd6d1f0f4c1acb8eba7cbc3d` | `5c5bd15478cb5def01227290d8d121fc7886e4eaf376a8691be215f6ee5ece3f` |
  | `native/scene-linear-1/pre-cut.surface-bgra8.gz` | `8e6b1861dfe505bda4f867a8da74a531e8f77ee6a33747218464c1f88117c60e` | `df47ef640a24b7d5ac3b75b1923b0308db9c0042fa17130ea6d9d3ee8456ad3a` |
  | `native/sdr-1/approach.png` | `84a846432b7e8dd172671df05cd8d0a8a663e68db3b80031e06a050716487efc` | `46fa6e14a62a4353110a86d6e421ce0c3b0bae30463372bfa13aafbd2d0c78d7` |
  | `native/sdr-1/approach.surface-bgra8.gz` | `8a40f379968c3c9434a0d4e0f7b96f0cf0097699537da953eef9cd9166342537` | `220566c736506e73ad8e16d2219aebfc984188105c7d0e72308e745567c2bff2` |
  | `native/sdr-1/mirror-light.png` | `4c1212be51935ac107c555c000d135cbb197ce4da1a4e68a2cffdade16e4d814` | `989f973982d5e8c865b9aca01c437c600747f3dda833a473e07aa0327092cdfa` |
  | `native/sdr-1/mirror-light.surface-bgra8.gz` | `3b7c4436ec4a85595db94a3ce72e90831dbdb57e5c7591a458756d39d8fa4f4a` | `94edd68e99fb53b6d4d3569900d46e95c6e5519486a62f8ba0a1dda84c62d287` |
  | `native/sdr-1/near-plane.png` | `0393da6c4ee20e9cfb9921a174712689284620c803a09f0ccbf621db5a0ebfc1` | `c45508e900c56298fec9b52768f83910649dabd6ef836ca35f073ca001b9ea42` |
  | `native/sdr-1/near-plane.surface-bgra8.gz` | `0b2eb247720fccedea511a8ac8418f7f05b56f7f3e71388459b248285abc7857` | `6929f211caa5907ed3bc5737808aa655c838f3511e3dc850bbaea5b58adc8180` |
  | `native/sdr-1/post-cut.png` | `a14db813bdf91153fea22db6b180f630ad2c22891c573df286302e4297cf62ba` | `7177111162460897333cf99306d63882411256e262d216c6d3443390aed9eb0d` |
  | `native/sdr-1/post-cut.surface-bgra8.gz` | `60145387b5548116f1251f391ae18b9039ed9eeeabda65a5f04dd0f81bd5a7cd` | `5f1d1e9ff6087e379eb35149e90d74cd288db3c298de012f131144c72ade4328` |
  | `native/sdr-1/pre-cut.png` | `11a43179fd644ac38e00162678a3a3b849aaef885f4057b0c30c55e60e71706c` | `882de8d061775975b07509b46c9528194d6995139f376eae272dfae0def05a47` |
  | `native/sdr-1/pre-cut.surface-bgra8.gz` | `8e6b1861dfe505bda4f867a8da74a531e8f77ee6a33747218464c1f88117c60e` | `df47ef640a24b7d5ac3b75b1923b0308db9c0042fa17130ea6d9d3ee8456ad3a` |
  | `native/sun-linear/checkpoint-0.rgba16f.gz` | `29aac6ae7a60d7691eb690843623504ecd4222ffaa1918ab2dbe79845a69ffbf` | `f955ee04c1456727f711e80a69a8416234d2b7d8c35682caa9f90e23f0b4bd11` |
  | `native/sun-sdr/checkpoint-0.png` | `cfb2c367926c304aefbd8c059c83852d13027a7664c877179688703ed50c365d` | `9f12a309ea07b89459684286d11893c4867e88001e81614e730d6ad67bf490c5` |

- 2026-11-29 WP14 review follow-up. Fixed routes publish completed ticks from world time zero in a separate progress file. The capture supervisor defers cancellation until it has stopped the fixed child group and reaped its leader. Mac controls passed, including real group cancellation. Metal crossed the former deadline before route origin, and both fixed matrices passed all 42 registered exact comparisons. [WP14.2 review follow-up proof](../../../.orchestrate/evidence/APPLE-TILE/WP14/round-2/WP14.2.md).

- 2026-11-29 ATMOSPHERE WP14 refresh after review. The half-resolution gather preserves
  contact where resolved and fades the effect when a contact falls below raster resolution.
  The capture source is `41d68846b38ec8f34fc5cda66bafd61529f440f0`. All five registered sets moved against both the
  pre-WP14 references and the reviewed landing. The two Sun stills returned to their
  pre-WP14 hashes. The comparison paths, settings and identities held.
  [Reference proof](../../../.orchestrate/evidence/ATMOSPHERE/WP14/review-fix/v6/exact.md)

  | Reference under the exact images directory | Pre-WP14 SHA-256 | Reviewed SHA-256 | New SHA-256 |
  |---|---|---|---|
  | `chrome/chrome-prechange-linear-3/manifest.json.gz` | `49c184a7093a4cdcdc1a654aeb8e03d163cfbf41edd475ff40827750edfe23e8` | `199dff1d53514d129d87fcd7f8a88294b2059ab9af5f3f0fc795fdb38afe30b3` | `70ba757f4bed6e7924e2146c4c1819cdc0fd45cadbb63b416178eb618e1d7296` |
  | `chrome/chrome-prechange-night-linear/manifest.json.gz` | `c71bee067d8607eb65319358f3babf6dff9cd66be6ca73118e40c82354ea3b9b` | `1dd4e20baf3f1cd99ee87a3d78917a94a5e5b7713a4479d9c30e8d43200fc79a` | `226372f007abfdbe88b2958e7a9dcfc1cbbf0159e96fdf8971e37e6af8521902` |
  | `chrome/chrome-prechange-night-sdr/manifest.json.gz` | `3b1acc0b7cd40e190f0df280c24d2a0dc26be84ca628101505f8df8c74959dcb` | `4e4599b5736b0856e67bc9804b708ea9e54e294734da77f02e58b9c00c98db52` | `6e19f7c8fbc0ea363c4d6577bff5d361f17a47ceb62d25fa126b794f92062d40` |
  | `chrome/prechange-chrome-fixed-manifest.json.gz` | `4cae7ba415e3b2af33b5518ab675b5908e2d67078984a51a7bd88b7fcd032d6b` | `37efaf95df0e3b9f472e78254fa2eaf7ce0ea7190f4beda4b2fb1e976697b33e` | `c8fedc69fb965c4f8af8eb982dbe3790559ef07e5b5d906e986e65bc03a8164d` |
  | `native/letterbox-bgra8-1/mirror-light-present.png` | `ffd8ef5607b6ac3c2f91b5564d5d2fa57533623a7ba1e9f24065d02b96045fa4` | `212419f854a9e7bf94c833d8247376a8a4373e2a03bea1c3b5f24849132990a7` | `3b331e59df561a333a1f0e312ecb68211c72843b083cc164ac8d71501938ae4d` |
  | `native/letterbox-bgra8-1/mirror-light.surface-bgra8.gz` | `ecedadb8fe1df0753e586b1cb91fc469ac572112ae39bcf5739d39d2f1b120ae` | `6896e5074f8e98af291c6e9070bdff678258a025f0dab054b11a28b8460377f3` | `7f476ebaafa57b1139e2c06268b073f5aa0664d05f7447f4ba16a36e920bb3d3` |
  | `native/letterbox-bgra8-srgb-1/mirror-light-present.png` | `ffd8ef5607b6ac3c2f91b5564d5d2fa57533623a7ba1e9f24065d02b96045fa4` | `212419f854a9e7bf94c833d8247376a8a4373e2a03bea1c3b5f24849132990a7` | `3b331e59df561a333a1f0e312ecb68211c72843b083cc164ac8d71501938ae4d` |
  | `native/letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz` | `ecedadb8fe1df0753e586b1cb91fc469ac572112ae39bcf5739d39d2f1b120ae` | `6896e5074f8e98af291c6e9070bdff678258a025f0dab054b11a28b8460377f3` | `7f476ebaafa57b1139e2c06268b073f5aa0664d05f7447f4ba16a36e920bb3d3` |
  | `native/night-linear-off/checkpoint-0.rgba16f.gz` | `b6f96a68d0e50416efcdd7e3cef6371065751128e3dd3ed32e1770f1122bd29c` | `e79a0a14f5a3663c0018a5979c9181a0760b920437b2174dcb46bfc9b2a71a47` | `9e8032ae1bf4ddcdf8136b7b319caabb7f398657feda44fe2fe1cefc25569b81` |
  | `native/night-linear/checkpoint-0.rgba16f.gz` | `04cee25b73b1572fab5923e64911f98b5c794868c554586c1a9fc4b9663b4307` | `fae658f42edab3998591e21a242f1581be931cfb8b43ff336cf539e41df645e3` | `50a7d1e66793a66cb3020f0540f954b6d5f8fa9fef71b988e9a1bd841001ce3d` |
  | `native/night-sdr-off/checkpoint-0.png` | `7661c2462a5226491caf5575d08f39cde7d0290f66d44ed55cba50477490cae9` | `e7e8a17cd7359a588ebc6a9aae67969eb6c9381b2466626c91f89ca1b8de5501` | `abac2cc83791665d122ab6046b54a3571ea515e96e2b4a96e62b72a7f61d3795` |
  | `native/night-sdr/checkpoint-0.png` | `16fcaaca8141bb5ac48bc63e9450e5ec9c54a972066a75eb3359da1b9fa1cfa9` | `410287a783085f705ab536811c426d371fdcdf9e45d0211a0258ba587a590d50` | `088cbc535bb2c2973acf82d63ae931beaeb19034dc7a4d8485bf295776b8c327` |
  | `native/scene-linear-1/approach.rgba16f.gz` | `67b3064206b4b3f66e0af72ca4d03e4098a912fd2b12d7159c857e0ec2885dc8` | `5cf4e167c6bc4974f06ecba49deabca03e9beebabe9a63dfdf73f449cb18023d` | `e5683204bf10048a5fe9e1d83cc989cf744eb196c8523e19ef53b84b26797d52` |
  | `native/scene-linear-1/approach.surface-bgra8.gz` | `8a40f379968c3c9434a0d4e0f7b96f0cf0097699537da953eef9cd9166342537` | `220566c736506e73ad8e16d2219aebfc984188105c7d0e72308e745567c2bff2` | `bd580c46e6f8b3c16c8235de4648db549c30f24a0f1a8f1ce97c1dca79f68c14` |
  | `native/scene-linear-1/mirror-light.rgba16f.gz` | `d5143c9f5e51ab7170f6eb1be92851c0c26be916f7c8efe78938eb78570e41e7` | `54e97b8ec38c60deeadf1a793083c26f5e5dbaa4049d9937ab262147e85177fd` | `21d4b5dd63bda14f83709a3d5c2dc4f613904c5f8dc690a95f1a5f73a795e627` |
  | `native/scene-linear-1/mirror-light.surface-bgra8.gz` | `3b7c4436ec4a85595db94a3ce72e90831dbdb57e5c7591a458756d39d8fa4f4a` | `94edd68e99fb53b6d4d3569900d46e95c6e5519486a62f8ba0a1dda84c62d287` | `e5bfc28fd89cd23607077a776e57daeb1b543b1df5a5764776dcfd6578e097ff` |
  | `native/scene-linear-1/near-plane.rgba16f.gz` | `fbbcdd4378c841f20183e986147e15090bfd712c62fc7821817768ed5597bcc5` | `7eef91a5d2e95a511d87ac0e3860bf6a685dc3f824661f51f17bf10512d856be` | `ccfa00f5132c7cfde92e6b3d1c5a8bc250ef2c49bab3c3f4da2ac47201355d9a` |
  | `native/scene-linear-1/near-plane.surface-bgra8.gz` | `0b2eb247720fccedea511a8ac8418f7f05b56f7f3e71388459b248285abc7857` | `6929f211caa5907ed3bc5737808aa655c838f3511e3dc850bbaea5b58adc8180` | `286a6470e30fbc05a53c82ff8459fcf1e951c3c8da90c99c208041017d77e1ac` |
  | `native/scene-linear-1/post-cut.rgba16f.gz` | `333f9aa24710f73480b827a427c2fac517a9f588fbc964613d61ef1b5d1d84be` | `9d8e4f4e8241aab30c41a5b57da4ca74cc7b326643364fd7cdd2dc6a17308aae` | `07098913e7e7645fbb502b9fce88f2d65aa187d9f2621e63b86ccec97fceff1b` |
  | `native/scene-linear-1/post-cut.surface-bgra8.gz` | `60145387b5548116f1251f391ae18b9039ed9eeeabda65a5f04dd0f81bd5a7cd` | `5f1d1e9ff6087e379eb35149e90d74cd288db3c298de012f131144c72ade4328` | `cafe9ed097a7d6b32df3ecbd50facfa007d95374799c219199fa4e0a8d818a7c` |
  | `native/scene-linear-1/pre-cut.rgba16f.gz` | `46bcf38b9b4624bcfd6a52c7df6561fb302ec50bcd6d1f0f4c1acb8eba7cbc3d` | `5c5bd15478cb5def01227290d8d121fc7886e4eaf376a8691be215f6ee5ece3f` | `faf311e5014fff0aa026dcabe6ef298fee443fbd5cd1363a5d129bb336480a9f` |
  | `native/scene-linear-1/pre-cut.surface-bgra8.gz` | `8e6b1861dfe505bda4f867a8da74a531e8f77ee6a33747218464c1f88117c60e` | `df47ef640a24b7d5ac3b75b1923b0308db9c0042fa17130ea6d9d3ee8456ad3a` | `1290434c3e1a74a5b04f2454053063e4eccab22f27dbfa9c224c031c6ba4e14d` |
  | `native/sdr-1/approach.png` | `84a846432b7e8dd172671df05cd8d0a8a663e68db3b80031e06a050716487efc` | `46fa6e14a62a4353110a86d6e421ce0c3b0bae30463372bfa13aafbd2d0c78d7` | `7bf65cf9c0213e21925d0f8596af45439212d1ff7dd87cf2c5c935c86516dd88` |
  | `native/sdr-1/approach.surface-bgra8.gz` | `8a40f379968c3c9434a0d4e0f7b96f0cf0097699537da953eef9cd9166342537` | `220566c736506e73ad8e16d2219aebfc984188105c7d0e72308e745567c2bff2` | `bd580c46e6f8b3c16c8235de4648db549c30f24a0f1a8f1ce97c1dca79f68c14` |
  | `native/sdr-1/mirror-light.png` | `4c1212be51935ac107c555c000d135cbb197ce4da1a4e68a2cffdade16e4d814` | `989f973982d5e8c865b9aca01c437c600747f3dda833a473e07aa0327092cdfa` | `d7d12cfdc1d7aab83caf90c40df39efc8cd58f9cdc630585788c6f973dd65e3a` |
  | `native/sdr-1/mirror-light.surface-bgra8.gz` | `3b7c4436ec4a85595db94a3ce72e90831dbdb57e5c7591a458756d39d8fa4f4a` | `94edd68e99fb53b6d4d3569900d46e95c6e5519486a62f8ba0a1dda84c62d287` | `e5bfc28fd89cd23607077a776e57daeb1b543b1df5a5764776dcfd6578e097ff` |
  | `native/sdr-1/near-plane.png` | `0393da6c4ee20e9cfb9921a174712689284620c803a09f0ccbf621db5a0ebfc1` | `c45508e900c56298fec9b52768f83910649dabd6ef836ca35f073ca001b9ea42` | `4e82e96e6e5a39b164a3681badb17f1bbd8122ee3078fe53359417c6033ddaf9` |
  | `native/sdr-1/near-plane.surface-bgra8.gz` | `0b2eb247720fccedea511a8ac8418f7f05b56f7f3e71388459b248285abc7857` | `6929f211caa5907ed3bc5737808aa655c838f3511e3dc850bbaea5b58adc8180` | `286a6470e30fbc05a53c82ff8459fcf1e951c3c8da90c99c208041017d77e1ac` |
  | `native/sdr-1/post-cut.png` | `a14db813bdf91153fea22db6b180f630ad2c22891c573df286302e4297cf62ba` | `7177111162460897333cf99306d63882411256e262d216c6d3443390aed9eb0d` | `b3e23ac13e71d51398a8675565c50cd1c0d6ec2c870cdb237d3fc7843cf19ae1` |
  | `native/sdr-1/post-cut.surface-bgra8.gz` | `60145387b5548116f1251f391ae18b9039ed9eeeabda65a5f04dd0f81bd5a7cd` | `5f1d1e9ff6087e379eb35149e90d74cd288db3c298de012f131144c72ade4328` | `cafe9ed097a7d6b32df3ecbd50facfa007d95374799c219199fa4e0a8d818a7c` |
  | `native/sdr-1/pre-cut.png` | `11a43179fd644ac38e00162678a3a3b849aaef885f4057b0c30c55e60e71706c` | `882de8d061775975b07509b46c9528194d6995139f376eae272dfae0def05a47` | `89d4463fcb0eeb57cb9c7234965dae4d6de75e756a6d4b7d2a6c7f2f52366da0` |
  | `native/sdr-1/pre-cut.surface-bgra8.gz` | `8e6b1861dfe505bda4f867a8da74a531e8f77ee6a33747218464c1f88117c60e` | `df47ef640a24b7d5ac3b75b1923b0308db9c0042fa17130ea6d9d3ee8456ad3a` | `1290434c3e1a74a5b04f2454053063e4eccab22f27dbfa9c224c031c6ba4e14d` |
  | `native/sun-linear/checkpoint-0.rgba16f.gz` | `29aac6ae7a60d7691eb690843623504ecd4222ffaa1918ab2dbe79845a69ffbf` | `f955ee04c1456727f711e80a69a8416234d2b7d8c35682caa9f90e23f0b4bd11` | `29aac6ae7a60d7691eb690843623504ecd4222ffaa1918ab2dbe79845a69ffbf` |
  | `native/sun-sdr/checkpoint-0.png` | `cfb2c367926c304aefbd8c059c83852d13027a7664c877179688703ed50c365d` | `9f12a309ea07b89459684286d11893c4867e88001e81614e730d6ad67bf490c5` | `cfb2c367926c304aefbd8c059c83852d13027a7664c877179688703ed50c365d` |

- 2026-11-29 WP15 follows WP14. The first workspace-tests attempt at `17eb0a5b0165` reached the fixture’s five-second ready-file assertion with an empty driver log. WP14 commit `9632237a9` introduced that deadline. The second attempt passed the fixture.
  The planner reproduced the route/SIGTERM failure twice. With the probe waiting for readiness or driver exit,
  the worker published its PIDs after 6.926 s and the existing signal and descendant checks passed.
- WP15 gates the CPU fixture's readiness on the parent and waits for the driver to exit after cancellation.
  The Mac suite verified route/SIGTERM, still/SIGTERM, still/SIGINT and the diagnostic from a worker failure before readiness.
  [WP15.1 proof](../../../.orchestrate/evidence/APPLE-TILE/WP15/README.md).

- 2026-11-30 WP16 reduces preparation and command finalization on the Mac render worker, with a measured serial/parallel disposition. Its under-load owner comparison feeds V1-FRAME-COST WP7.

- 2026-11-30 WP16 prepares the Mac Apple tile sky and tone draw bodies for both exposure sides. Metal lifecycle
  checks covered both slots, changing output inputs, cuts, refusal and replacement. Fixed valley and exit
  comparisons matched 22 SDR and drawable images exactly. All twelve governed takes used the same compiled
  pass order on each route and showed fewer recurring draw-recording calls with the prepared path. The helper reduced scheduled
  render-worker CPU while adding elapsed time through its join. The live recipe keeps serial recording.
  [Metal lifecycle and governed receipts](../../../.orchestrate/evidence/APPLE-TILE/WP16/README.md)

- 2026-12-03 ATMOSPHERE WP18 refreshes the native and two Chrome day registrations under
  [the exit light ruling](../ARCHITECTURE.md#ruling-on-the-exit-light). The air shadow-height reader
  interpolates the existing columns instead of choosing one square column. Only pixels that
  see the changed shadowing of single scatter move. The native matched captures preserve
  sample/exposure identities across both recipes and the repeated portable route. The two
  Chrome day sets preserve all 481 sample identities, including the scene-linear exposure words.
  The two Chrome night sets reproduce all 481 samples each without a refresh.
  [Matched frames, masks and audit](../../../.orchestrate/evidence/ATMOSPHERE/WP18/exact-audit/ASSESSMENT.md)

  | Reference under the exact images directory | Old SHA-256 | New SHA-256 |
  |---|---|---|
  | `chrome/chrome-prechange-linear-3/manifest.json.gz` | `70ba757f4bed6e7924e2146c4c1819cdc0fd45cadbb63b416178eb618e1d7296` | `e32fa1610e182dced3ed279af2d400fa90a7d19990a52531deb0335481a1fea1` |
  | `chrome/prechange-chrome-fixed-manifest.json.gz` | `c8fedc69fb965c4f8af8eb982dbe3790559ef07e5b5d906e986e65bc03a8164d` | `e38f2b43f0a9f91654ce6eb50a1a247fd4514fa39fe1f265443249610c649cde` |
  | `native/letterbox-bgra8-1/mirror-light.surface-bgra8.gz` | `7f476ebaafa57b1139e2c06268b073f5aa0664d05f7447f4ba16a36e920bb3d3` | `784c8dcbb64b93fd39de29052ecee26a8819e796f5673efeb03963a605f256be` |
  | `native/letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz` | `7f476ebaafa57b1139e2c06268b073f5aa0664d05f7447f4ba16a36e920bb3d3` | `784c8dcbb64b93fd39de29052ecee26a8819e796f5673efeb03963a605f256be` |
  | `native/scene-linear-1/approach.rgba16f.gz` | `e5683204bf10048a5fe9e1d83cc989cf744eb196c8523e19ef53b84b26797d52` | `1936ebfe519af14276cac099a906ae0580a15d23a76813df522a68324993e070` |
  | `native/scene-linear-1/mirror-light.rgba16f.gz` | `21d4b5dd63bda14f83709a3d5c2dc4f613904c5f8dc690a95f1a5f73a795e627` | `cda34275c79850915f369c285002a4bf467dafab61f5be5d8c14ef3bee018333` |
  | `native/scene-linear-1/near-plane.rgba16f.gz` | `ccfa00f5132c7cfde92e6b3d1c5a8bc250ef2c49bab3c3f4da2ac47201355d9a` | `2dc943ce56f78c81717c20be1642c3c95e50935960b0736631b6f3c04a9aa4f1` |
  | `native/scene-linear-1/pre-cut.rgba16f.gz` | `faf311e5014fff0aa026dcabe6ef298fee443fbd5cd1363a5d129bb336480a9f` | `603ec292a660e1f3862f5cb529f47b7758d9b7f549a68749acf4b83e457ce129` |
  | `native/sdr-1/approach.png` | `7bf65cf9c0213e21925d0f8596af45439212d1ff7dd87cf2c5c935c86516dd88` | `66b5da8d1a79ad78f79eb45e98ec2ade016f162de81208680fe4018f9a490f95` |
  | `native/sdr-1/mirror-light.png` | `d7d12cfdc1d7aab83caf90c40df39efc8cd58f9cdc630585788c6f973dd65e3a` | `89e0416832b4caa76c4f82f5a36634e0803599fc8a0ec41db9580acc2926e1e6` |
  | `native/sdr-1/near-plane.png` | `4e82e96e6e5a39b164a3681badb17f1bbd8122ee3078fe53359417c6033ddaf9` | `b61ef691a7fa8d6c0403d0e8d75dd57bdee9eb63a7b25fc4583a17094e19fb09` |
  | `native/sdr-1/pre-cut.png` | `89d4463fcb0eeb57cb9c7234965dae4d6de75e756a6d4b7d2a6c7f2f52366da0` | `a29aa04ac6b40f6720f724a2db655280cb0e9c3b8ef01043c8bb51ef69e0ccf2` |
  | `native/sun-linear/checkpoint-0.rgba16f.gz` | `29aac6ae7a60d7691eb690843623504ecd4222ffaa1918ab2dbe79845a69ffbf` | `57b6539e0dad82ece2de21993510cf46c028a69c82cdc403427ce4d1cadbe1a1` |
  | `native/sun-sdr/checkpoint-0.png` | `cfb2c367926c304aefbd8c059c83852d13027a7664c877179688703ed50c365d` | `cd9b159f5d9ea33e692edc3257d47382f8292c2b9e35fc6356f23d8f3b9aaf00` |

  The clean fixed verifier at `c6608452e` reproduced both native matrices (38 and 4 exact
  comparisons) and all four hardware Chrome sets (481 submissions each) byte for byte.
  [Verifier record](../../../.orchestrate/evidence/ATMOSPHERE/WP18/exact-full/record.json) ·
  [Guard and registry audit](../../../.orchestrate/evidence/ATMOSPHERE/WP18/registry-audit.txt)

- 2026-12-04 WP17 reviews ATMOSPHERE’s disk and cascade corrections, promotes their default and owns the atomic refresh of affected native and Chrome references. [WP8 handoff](../../../.orchestrate/evidence/SHOWCASE/WP8-handoff.md) · [Ruling](../ARCHITECTURE.md#ruling-on-the-exit-sun)
- 2026-12-04 Design review, Must Fix 1. WP17 and the exit Sun ruling now identify the same submitted
  sample across the refresh and allow its expected storage-scale word to follow WP19 in native checkpoint
  files and Chrome manifests. WP17.1 checks that scale against the same submission’s storage-only result
  and matches the other seven words to the originals. WP17.2 keeps the full verifier’s exact image and
  eight-word exposure comparisons against the approved references.

- 2026-12-04 WP17 promotes ATMOSPHERE's reviewed incident storage range and distant mapped Sun filter.
  Matched storage-only and shadow-only captures remove the registered 121-pixel Sun plateau while
  retaining the shaded, twilight and night controls. Only exposure word 0 changes where the
  storage-only resolve says it should. Refreshed the native and both Chrome day sets under
  [the exit Sun ruling](../ARCHITECTURE.md#ruling-on-the-exit-sun). Both Chrome night sets and
  their pins stay unchanged.
  The full verifier passed both native matrices and four Chrome sets on `5c8d64628914`.
  [Owner verification](../../../.orchestrate/evidence/APPLE-TILE/WP17/VERIFICATION.md) · [Matched controls](../../../.orchestrate/evidence/APPLE-TILE/WP17/ATTRIBUTION.md)

  Old and new SHA-256 values are the manifest bytes for Chrome and the sorted file-digest listing for
  the native set. [Native per-file hashes and manifest hashes](../../../.orchestrate/evidence/APPLE-TILE/WP17/file-hashes.md)

  | Reference set | Old SHA-256 | New SHA-256 |
  |---|---|---|
  | `apple-tile-native` | `3f2051c7b4de0357fe3a4ff92c4f16ae84149c73fc48c5e6dd9ac0452701e35c` | `15aadde1ab5ba29f7617a1efa5e0dd93fbe73b8ddf5c6d3d1a4bf04ac385eb74` |
  | `chrome-day-sdr` | `e38f2b43f0a9f91654ce6eb50a1a247fd4514fa39fe1f265443249610c649cde` | `4e6e2f55dc8f815c5e4b13525db1d1121b0e4696bdba8bb69153dfd61c39a0ad` |
  | `chrome-day-scene-linear` | `e32fa1610e182dced3ed279af2d400fa90a7d19990a52531deb0335481a1fea1` | `335a771e61c7a8983e3604dbb6ebf5902b6e5eb2bcdfae00e5f88a8d0720ce1a` |
  | `chrome-night-sdr` | `6e19f7c8fbc0ea363c4d6577bff5d361f17a47ceb62d25fa126b794f92062d40` | `6e19f7c8fbc0ea363c4d6577bff5d361f17a47ceb62d25fa126b794f92062d40` |
  | `chrome-night-scene-linear` | `226372f007abfdbe88b2958e7a9dcfc1cbbf0159e96fdf8971e37e6af8521902` | `226372f007abfdbe88b2958e7a9dcfc1cbbf0159e96fdf8971e37e6af8521902` |

- 2026-12-04 WP18 reviews the four producer candidates and promotes the integrated defaults with a disposition for the native and four Chrome registered sets. [Exit retake ruling](../ARCHITECTURE.md#ruling-on-the-wp8-retake)

- 2026-12-06 WP18 now also waits for APPLE-PRESENTATION WP26. The portable resolve can
  draw a previously visible post through an arriving opaque beam at close depth separation.
  WP26 qualifies that overlap before WP18 activates the reviewed shader for SHOWCASE.
  [Crossing design](../APPLE-PRESENTATION/DESIGN.md#opaque-beam-crossing-a-post-wp26)

- 2026-12-07 WP18 promoted the four reviewed exit repairs to the shipping defaults (`APPLE-PRESENTATION` WP24, WP25 and WP26,
  `ATMOSPHERE` WP21 and WP22), retired their temporary switches and aligned `docs/design/RENDER-SPEC.md`. Six-arm probes on
  Portable Metal, Apple tile and hardware Chrome attributed every changed pixel to its owning tap. Four reference sets were
  refreshed and repinned under [the WP8 retake ruling](../ARCHITECTURE.md#ruling-on-the-wp8-retake); the table below lists them.
  The full verifier passed all five sets on `9a8023f97f61`.
  [Attribution](../../../.orchestrate/evidence/APPLE-TILE/WP18/ATTRIBUTION.md) · [Verification](../../../.orchestrate/evidence/APPLE-TILE/WP18/VERIFICATION.md) · [Per-file hashes](../../../.orchestrate/evidence/APPLE-TILE/WP18/file-hashes.md) ·
  [the entry in full](../../../.orchestrate/evidence/APPLE-TILE/WP18/log-2026-12-07.md)

  | Reference set | Old SHA-256 | New SHA-256 | Disposition |
  |---|---|---|---|
  | `apple-tile-native` | `21835d9364af26d8d22aa28f8ff1f00e43fd580e0e2087e559aa00c2b1c19b25` | `14df3e242ae1d889dc8b43242341fa31d06da240c3f4bad1cee075ba59db5679` | Refreshed (WP18) |
  | `chrome-day-sdr` | `4e6e2f55dc8f815c5e4b13525db1d1121b0e4696bdba8bb69153dfd61c39a0ad` | `bf94dd624c47da09a2872688e8d761a62f7707b8cb9d60da1db2e89cc48dac69` | Refreshed (WP18) |
  | `chrome-day-scene-linear` | `335a771e61c7a8983e3604dbb6ebf5902b6e5eb2bcdfae00e5f88a8d0720ce1a` | `2e58866f75b0ccfa84c417132ead1ea4e60aec235d5f4d0c32c80acd40347c63` | Refreshed (WP18) |
  | `chrome-night-sdr` | `6e19f7c8fbc0ea363c4d6577bff5d361f17a47ceb62d25fa126b794f92062d40` | `94763d9d84ab826a891741b92d56f9e64adbf163d3286ae4b9f3510d720b67bb` | Refreshed (WP18) |
  | `chrome-night-scene-linear` | `226372f007abfdbe88b2958e7a9dcfc1cbbf0159e96fdf8971e37e6af8521902` | `226372f007abfdbe88b2958e7a9dcfc1cbbf0159e96fdf8971e37e6af8521902` | Unchanged (unaffected) |

- 2026-12-07 WP18 follow-up: gated `TaauTarget::update`'s `stationary` flag on `valid` so a reset frame has no stationary predecessor across an extent/generation switch; verified `generation_transition::metal::mac_host_holds_old_frames_and_only_publishes_latest_generation` and related `thrum-render` TAAU/display/EDR/scale GPU tests on Metal (the registered fixed exact sets run with TAAU off and remain unchanged).
- 2026-12-20 Planner, from the owner's words of that day ("Let's get GI in now and just start fleshing out and polishing up Thrum"): the forward shading this design held open for after V1 has its first users. `LIGHTING` reads the indirect-light query's position and pixel and adds a second closure to the light step, with the surface step and the light step still apart (C08). `POST-PROCESS` WP5 composes lens text into the display pass ahead of its tone response under [ruling 5 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14); a display pass with none composed is byte for byte today's. The guide-buffer prepass stays unbuilt. No work package or item of this module changed.
- 2026-12-20 Planner: the 7 December entry for WP18 was cut to a few lines, with its full text kept in [the evidence folder](../../../.orchestrate/evidence/APPLE-TILE/WP18/log-2026-12-07.md). Nothing it recorded changed.
- 2026-12-20 Planner, main regression: `exact-images` failed twice on `3155ad0f2` at `portable-sdr-approach` after passing on `99fd123ce`. Commit `33d0b7320` ("ATMOSPHERE: share receiver and contact light across water, hulls and shores", the owner's crossing session) changed the picture. It moved the end of the opaque forward fragment into the shared function `opaque_radiance`; the WGSL means the same and Metal compiles it to slightly different arithmetic. With its `crates/thrum-render/src` changes reversed on `3155ad0f2` the portable SDR route is exact again, so `369c5c9c4` (filmic response), `5525bd9c6` (mist shadow samples) and the three `WATERS` commits hold the default exact. Both recipes move alike: 43 SDR pixels on the approach checkpoint and one or two on each other checkpoint. The default path has no regression to repair, so [the ruling](../ARCHITECTURE.md#ruling-on-the-shared-receiver-light) keeps the commit and adds WP19, the owner's refresh of the sets that moved. No file of the crossing session changes. [Diagnosis](../../../.orchestrate/evidence/APPLE-TILE/main-regression-2026-12-20/README.md)
  For the lead to take to the crossing session: its commit `33d0b7320` moved `apple-tile-native` with no ruling naming a refresh, which [rule 1](../ARCHITECTURE.md#exact-baselines) asks for before a change to the default path is built. A change in the shape of the opaque forward body moves these bytes even when its meaning is the same. Direct Sun light on dune crests at a grazing angle changed by up to 13% from the compiled shape alone, so that term is ill-conditioned there and the next such change will move the same pixels.
- 2026-12-20 Planner, WP19 design review (Must Fix 1): the scratch build was named three ways, as undoing "the move" in the design, WP19.1's statement and its ask, while the evidence and the ruling name the reversal of all of `33d0b7320`'s `crates/thrum-render/src` changes. The design's [WP19 section](DESIGN.md#following-the-shared-receiver-light-wp19), the plan line, WP19's quality bar, WP19.1's statement and WP19.1's ask now all name the reversed build: the claimed revision with those changes reversed and nothing else changed, including the contact-light return, the open-contact early return and the submerged Sun path. The design adds that only the whole reversal is shown to reproduce the references. From suggestion 3, the design also says to take each replaced set's old pin from the registry at the claimed revision. WP19.2 is unchanged.
- 2026-12-20 WP19 stopped before replacing anything: the reversed build does not reproduce the references. Verified: with `33d0b7320`'s `crates/thrum-render/src` changes reversed, the full verifier fails `apple-tile-native` at `portable-sdr-approach` on `6d07d30da` (twice) and on `a12c7e7d6`, the claimed revision. Measured across both matrices, the approach checkpoint of both recipes moves (14 SDR and 27 scene-linear pixels on crest rows 295 to 307) and the portable night SDR still moves at star points; every other file is equal. With `2a54df887` ("ATMOSPHERE: skip unreachable blocker radii on the last Sun cascade", in the range `3155ad0f2..a12c7e7d6`, `wide_mapped_sun.wgsl`) also reverted, the full verifier passes all five sets on `6d07d30da`. At the claimed revision the native counts equal the diagnosis's counts on `3155ad0f2`, which predates `2a54df887`, and the approach SDR frame is the `3155ad0f2` frame byte for byte: with the new shape in place `2a54df887` moves nothing measured, and only moves pixels next to the old shape. Probably true, not verified: the night stars are from `2a54df887` (one run), and the other claimed frames also equal `3155ad0f2`'s. WP19.1 can't be met as written; a planner decides whether the reversed build also reverts `2a54df887`. [Evidence](../../../.orchestrate/evidence/APPLE-TILE/WP19/README.md)
- 2026-12-20 Planner, WP19.1: reverse `2a54df887` in full in both scratch builds. The [builder's record](../../../.orchestrate/evidence/APPLE-TILE/WP19/README.md) shows that also reversing `33d0b7320`'s renderer changes reproduced all five sets on `6d07d30da`. With shared receiver light in place, only the approach SDR frame was confirmed byte for byte against the earlier diagnosis. The [control](DESIGN.md#following-the-shared-receiver-light-wp19) therefore has to match the claimed revision across all five sets. This keeps the refresh limited to the shared receiver light. WP19.2 stands.
- 2026-12-20 Planner added WP20 after WP19 for [track 15 D1](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages).
  Stored depth and an opt-in continuation let contributors write identity without changing ordinary pipelines.

- 2026-12-20 APPLE-TILE WP19 refreshed all five sets under the [shared receiver light ruling](../ARCHITECTURE.md#ruling-on-the-shared-receiver-light).
  The opaque forward changes in `33d0b7320` moved the registered samples. On `78180c886`, reversing
  `2a54df887` alone reproduced the claimed bytes. Also reversing the renderer changes from
  `33d0b7320` reproduced the old references. The full verifier passed on the refreshed candidate.
  [Comparisons and verifier records](../../../.orchestrate/evidence/APPLE-TILE/WP19/current/README.md)

  | Set | Previous pin | New pin |
  |---|---|---|
  | `apple-tile-native` | `866d95b7a1df1939c7aaa0b574e2bf2a72cc5f83ca00a04defcb5d98bc1cf562` | `155db8484561eb6cef31f869e17fddba4f82f127688fa46cc65201d8ddd5e1ae` |
  | `chrome-day-sdr` | `81a37f0ca25d1177e33c1dae7170cae4e73332efe6c3e5dba2e6ce2083555871` | `9b34062551242f6d628eb2f3eeb0e63d6525adad418ed14834d964e345b577a8` |
  | `chrome-day-scene-linear` | `4b42e6477ba5ea22411531d934f0561ac459e7f5b4fcaf88a6d1c67c38102e5a` | `6a5605f5abcb768162bce1d525b096e8bfc7573ab5b9c0909fd837b4e4132105` |
  | `chrome-night-sdr` | `5b5d0368efadeb84e1f71a3151f83818ae1e56a57023990761ae921c6c17df8f` | `bf8771f06cc0dac7a8bf621c99b0ba3455b8d3dcfc18b9b118c21cc648d6366d` |
  | `chrome-night-scene-linear` | `26faa57d5885ec2ecf817ccb247a1fddd83e3c7be3a26f1e50ef1f8b28fe549c` | `deec2261d8c2adffb7bbd86792df374d2dacc7b92731116af2af1d859b7dd448` |

- 2026-12-21 APPLE-TILE WP20 added the forward depth and winning-primitive identity observation seam in `thrum-render` (`ForwardObservationRequest`/`Selection`/`Refusal`/`Destination`/`Result`, optional `SceneSurface::forward_identity`, `SceneContribution` identity hooks with nested `SceneContributions` forwarding, `PassKey::ForwardIdentity`, and `PassKey::ForwardObservationCopy`).
  Verified: CPU graph (WP20.1), CPU selection/forwarding (WP20.2), and Metal GPU tests on Portable and Apple Tile with `creation-counters` (WP20.3); combined two WP3 `display/tests/input.rs` tests into one to keep the device-test count flat. Held sky/light sources and WP19 references are untouched.
  [Evidence](../../../.orchestrate/evidence/APPLE-TILE/WP20/README.md)
- 2026-12-23 Planner, `exact-images` failed twice at `portable-sdr-approach` on `bbd50d17b` after passing on `5a6af602f`.
  The [ruling](../ARCHITECTURE.md#ruling-on-the-filtered-sun-shadow) excludes the broad filter's false shade
  and incidental rounding. [WP21](DESIGN.md#closing-the-sun-leak-wp21) requires geometry for every moved region
  and equality elsewhere. WP19's intervening shader edit defeated an earlier reversal, so the control must
  recover all five sets on the final repair revision, including Chrome pixels checked against the old digests.
  The lead holds WP21 for the visual battery Codex session to land with the repair or drop if nothing moves.

- 2026-12-23 APPLE-TILE WP21. The Sun filter in `914071927` spread contact shadow onto exposed ground and box faces.
  On `a2078f00c`, near and far comparisons share only covered receivers and resolvable penumbras. The isolated
  control matched all 1,966 old samples. The repair changes only leaked direct Sun on fully shaded terrain
  under the sphere and box 5061. We kept both night references and all identities. The [full verifier](../../../.orchestrate/evidence/APPLE-TILE/WP21/verifier.json)
  passed on `c47747fcf` with two new native images and two new Chrome day manifests.
  [Ruling](../ARCHITECTURE.md#ruling-on-the-filtered-sun-shadow) · [Masks and geometry](../../../.orchestrate/evidence/APPLE-TILE/WP21/README.md)

  | Baseline | Old pin | New pin |
  | --- | --- | --- |
  | `apple-tile-native` | `155db8484561eb6cef31f869e17fddba4f82f127688fa46cc65201d8ddd5e1ae` | `c1c82b235399ff4497b032fe7493e57a0b84351be73f56e9d80ee36dedd5c8b1` |
  | `chrome-day-sdr` | `9b34062551242f6d628eb2f3eeb0e63d6525adad418ed14834d964e345b577a8` | `5059e392d329dda8f9d79c6ad56078db2fd84a2a909095adc38954c9e0b42be1` |
  | `chrome-day-scene-linear` | `6a5605f5abcb768162bce1d525b096e8bfc7573ab5b9c0909fd837b4e4132105` | `017e7a12861091e4fcfd6d1bf50b01e863da641e7c43ff183f57795df9335d63` |
