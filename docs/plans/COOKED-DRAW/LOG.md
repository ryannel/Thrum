# COOKED-DRAW log

- 2026-11-09 Builder applied planner revision `58c3414e`. Removed every console admission/refusal and manual setup
  wait across all simulator modes. Console observations retain actual raw output or an unavailable reason.
  [Full entry](../../../.orchestrate/evidence/COOKED-DRAW/log-entries.md#entry-1).

- 2026-11-09 Owner corrected console locking from a run precondition to a recorded capability witness. Overnight
  locked runs established that the route could work without desktop capture; requiring that setup on every check
  blocked verification during normal Mac use without strengthening the proof.
  [Full entry](../../../.orchestrate/evidence/COOKED-DRAW/log-entries.md#entry-2).

- 2026-11-09 Replanned dependency after builder checkpoint `b0dae34c` blocked M1.10. Its README and
  `rotation/layout-failure.json` show the source stays 640×360 while surface/presented extents rotate. G3b now owns
  PLATFORM-RUNTIME-IOS M7 for coherent scene, internal target, projection and surface extent changes. Added
  `needs: ["PLATFORM-RUNTIME-IOS:M7"]`, changed blocked to open for dependency sequencing and removed the obsolete
  free-text blocker. All item definitions, including M1.10, are unchanged; fails/replans are unchanged because this
  routes missing owner work, not a four-review failure. No new proof or acceptance claimed. The enclosing loop
  records the definitions and invalidates obsolete proof; fresh design review remains owed. No owner decision.
- 2026-11-09 Resumed from rebased checkpoint `478c17ff` under the revised, reviewed M1.3. Added compile-time opt-in reference/omission controls, independent cooked-product coverage validation and command/resource observations. Normal builds omit these controls. M1.3 passes exact D/R and I/D/R repeats in every required view, detects each D-only terrain omission, retains R output/arguments across the defect and restores equality. All-meshlet I controls are exactly I in every view. Whole-frame/native-crop inspection classifies the residuals as partition-dependent shading with matching geometry, materials, lighting, shadows and volume. The low-level cause remains unverified.
  - Direct loading now omits unused meshlet range/bounds buffers. The material GPU suite covers both records. Device replacement covers unchanged paths and capability re-selection in both directions. The qualification feature exposes actual buffer usages and bound commands for the public adapter-less-host assertion, including a child calling the exact game attachment entry point. `./dev check` includes that observed-resource arm and passes 664 Rust test/doc-test results; final feature-enabled all-targets Clippy also passes.
  - M1.9 runs the real XCUITest rotation row on a fresh owned iPhone 18 Pro / iOS 27.2 simulator with both console-lock witnesses true. Process/window/device identities persist and cooked submissions advance at each new extent.
  - M1.10 fails its current-extent fill requirement. Observed presenter viewports are portrait `[0,972,1206,678]` inside `1206×2622` and landscape `[239,0,2144,1206]` inside `2622×1206`. **Owner dependency** is G3b iOS/render runtime support for matching scene/internal render aspect to current oriented extent on the same process, window, lease and generation. `resize_surface` updates the presenter and retains the internal source extent. This builder leaves that owning-runtime work for its owner, as build-milestone requires.
  - M1.4/M1.5 base comparisons, M1.6 cost/tripwires, the rest of M1.10 and M1.11 pan proof remain unfinished. M1.7/M1.8 stand as the owner directed. T2-CAPTURE M2 remains gated on M1 acceptance. Acceptance definitions remain unchanged. No reviewer launched.

- 2026-11-09 Re-planned M1.3 at the owner's request after blocked checkpoint `9c230ff4`. The first valley view's 1,506
  differing pixels / max delta 18 persisted with all meshlets kept; one full-range indirect command matched direct
  exactly. This isolates draw partitioning for that view, not the low-level cause.
  [Full entry](../../../.orchestrate/evidence/COOKED-DRAW/log-entries.md#entry-3).

- 2026-11-09 Builder checkpoint, following the fresh DESIGN OK and building against the proposed additive interfaces as permitted above. The capability record lends known/unknown downlevel flags; unknown selects direct. Direct draws allocate no cull/indirect/count/readback resources; history writes run on both paths. Cooked GPU cases run on adapter-backed and masked records; the bench retains an adapter-backed indirect record. The ordinary iOS selection attaches cooked content and exposes drawn-device generation. The initial simulator feature risk is cleared; no additional unsupported feature surfaced. M1.7/M1.8 pass on the final source: locked-console advancing counters, background hold/resume and a drawn-device witness on generation 2.
  - M1.3 is blocked: 1,506 final submitted pixels differ in the noon valley view, despite exact same-path repeats. Scratch controls disprove a rejected-meshlet explanation and isolate command partitioning. **Proposal to planner:** investigate partition-invariant output, or explicitly reconsider the whole-range strategy or exact oracle. Do not alter the production indirect path or weaken equality within this build.
  - Remaining views, base/Chrome parity, cost/tripwire work, rotation/pan and full visual qualification are unfinished. The parity command refuses incomplete modes. T2-CAPTURE M2 remains gated on acceptance. See the evidence README for actual checks and simulator records. `./dev check` passes (651 tests, including all 13 cooked GPU cases on both paths); documentation checks pass. No reviewer launched, acceptance definitions unchanged, no milestone claim.

- 2026-11-09 Answered the [design review](../../../.orchestrate/evidence/COOKED-DRAW/design-review.md).
  [Full entry](../../../.orchestrate/evidence/COOKED-DRAW/log-entries.md#entry-4).

  Items were renumbered (stills M1.10, pan M1.11, docs M1.12). No proof existed, `fails` and `replans` stay 0, and a
  fresh design review is owed.

- 2026-11-09 Planned, at the owner's direction through the lead, after T2-CAPTURE M2 was blocked
  ([evidence](../../../.orchestrate/evidence/render/t2-capture-m2/README.md)). The design selects a direct full-range indexed draw,
  chosen from adapter downlevel flags in the capability record. It rejects CPU culling, compaction culling, delayed
  readback, per-meshlet direct draws and a simulator override, on cost and complexity grounds. T2-CAPTURE M2 now
  `needs` `COOKED-DRAW:M1`. The design names an adjacent gap for G3c: synthetic culled modes use indirect draws
  without selection. No implementation, and no agents launched. Independent design review is owed.

- 2026-11-09 Resumed after PLATFORM-RUNTIME-IOS M7 review. M1.10's former fixed-source blocker is resolved by the owning runtime. A fresh locked held-view run covers noon start, 36-degree end, low sun, mirrored diagnostic twins/volume and both orientations. Sixteen pan samples span the start/end holds and moving view; native edge/horizon crops are inspected, with the 1.118-second largest sampling gap explicitly limiting the conclusion. Ordinary lifecycle and the existing rotation row also pass on the integrated host without held controls. The rotation harness now checks the selected authored 46-degree valley FOV instead of assuming the 65-degree diagnostic camera.
  - Production indirect BASE/current output and counts match exactly for five Mac views and four Chrome views, with both-build repeats. BASE is the integrated parent of the first implementation commit. Baseline archives receive caller/fixture/witness overlays only; production encoders/shaders are unchanged. Separate Cargo target roots avoid mixed-revision build-cache reuse.
  - Release Mac costs use four order-alternated I/D pairs, 128 GPU-complete samples per arm, and actual host load records. Direct has no contribution compute sample. These are descriptive costs, with no selection or speed promotion. The first tripwire run reported an unseeded quiet class and was not treated as a qualified comparison; genuine BASE bench runs were collected under their actual load classes before the final gate. No reviewer launched; acceptance definitions and planner needs remain unchanged.

- 2026-11-09 M1 claimed: all twelve items pass with named-target evidence. Final integrated-M7 D/R/I rerun reproduces the retained inspected payloads; Mac/Chrome BASE comparisons and both-build repeats are exact. Fresh locked ordinary simulator lifecycle/recovery/rotation and held/sampled visuals pass. All tripwire metrics pass against same-load history; three actual quiet BASE measurements per history were added without changing the encoder. Final `./dev check` passes 666 tests in 62 groups, zero failures; explicit iOS target Clippy passes. Owned bulk scratch is retired after retained-source/evidence verification. Only M1 state and item status/evidence changed in the done-when file; planner needs and review fields are preserved. No reviewer launched. Integration through land is next.

- 2026-11-09 Fixed the loop's plain Check failure. The original launcher inherited the user Cargo configuration's sccache wrapper and exited 2 with empty output. A non-quiet Cargo diagnostic reported Operation not permitted. Earlier successful checks supplied RUSTC_WRAPPER= externally. The launcher now supplies that default itself and preserves explicit caller values. The regression fixture covers unset, empty and explicit wrappers, and rejects the original launcher in the unset case. Plain ./dev check passes 666 Rust tests and all twelve repository Python tests under the GPU lock with the caller environment unmodified. Renderer and target proof remain valid. Only M1 item evidence changes in the done-when record. The correction goes through the required land gate.

- 2026-11-09 Requalified the exact M1.7 and M1.8 commands after the owner manually locked the Mac. The loop failure was the real unlocked-host precondition, confirmed by IOConsoleLocked=No. The harness now allows a bounded 120-second manual setup wait at startup and records lock observations, while missing lock evidence still fails. Seven capture tests cover immediate locked admission, a manual-lock transition and timeout refusal. Exact fresh function proof records twelve advancing observations over 22.1 seconds. Exact fresh lifecycle proof holds background counters and redraws Direct on device generation 2. Both runs have true before/after lock witnesses and deleted their owned simulators. The owner retains manual console setup through loop verification. Acceptance definitions and reviewer fields are preserved.

- 2026-11-11 Plan reshaped for orchestrate 1.7.0: status lines and M1's finished work list removed (git keeps
  them), `Ownership and agreements` moved to the design, and the console witness handoff moved to
  [evidence](../../../.orchestrate/evidence/COOKED-DRAW/console-witness-handoff.md). No item or scope changed.

- 2026-12-05 Added WP2 for slope-aligned, footprint-filtered lighting detail on cooked placements and an authored cliff witness on both forest targets. TERRAIN WP1 consumes it on the saved valley walks.

- 2026-12-05 Revised WP2 after its [design review](../../../.orchestrate/evidence/COOKED-DRAW/design-review.md).
  - Must Fix 1. The design connects placement-authored metres per repeat to projection coordinates and strength to the normal perturbation. WP2.1 and WP2.2 compare the original binding with two single-value edits in one fixed near view. The known face span establishes ridge spacing in metres, and the weaker positive strength shows reduced relief at the original ridge positions.
  - Must Fix 2. WP2.3 traces the selected shader for one hooked placement with detail enabled. Its base colour, roughness and perturbed normal must reach shared lighting together. The neutral hook and unbound neighbour remain compatibility controls.
  - Took the reference suggestion. PDF page 122 shows lit rock faces against trees for judging scale. Page 96 illustrates cliff tiling.

- 2026-12-05 The independent design review of `812f5d293a53` returned `DESIGN OK` and closed both Must Fix findings. The WP2 plan now puts the three authored bindings beside their expected ridge spacing and relief, and identifies the enabled placement used to trace hook composition. Runtime appearance, neutral pixel equivalence and cost are still due in the build. [Review](../../../.orchestrate/evidence/COOKED-DRAW/design-review.md)

- 2026-12-05 WP2 adds world-projected shading relief on the cooked forward paths with the G6
  factors and original shadow geometry. Two-target fixed captures measured repeat and strength
  independently and matched the pre-change neutral pixels. The selected scan-and-shelf witness
  stays attached through the native and hardware Chrome reconstructed walks. Loaded capture-off
  pairs are diagnostic rather than a device budget. [Builder evidence](../../../.orchestrate/evidence/COOKED-DRAW/WP2/index.md)

- 2026-12-06 The checked merge exposed a static normal-texture reference in neutral secondary
  shaders. The cooked pipeline now adds the detail code only when an authored binding enables
  it. Ordinary shaders stay byte-for-byte unchanged. The edited cooked source is shared by
  built-in, hooked, dry and secondary cooked draws. [Integration evidence](../../../.orchestrate/evidence/COOKED-DRAW/WP2/resume-verification.md)

- 2026-12-06 Moved the cooked-only variant to explicit forward and secondary fragment entries
  after the shader-text guard refused source rewrites. Both paths use one material reader and
  light step, while receiver inputs, coverage and motion still come from the original geometry.

- 2026-12-06 Built the WP2 review repair by replacing the normal map's repeated grooves
  and rebuilding the joined witness from uneven, fractured beds. Independent asset swaps
  separated the normal-map streaks from the rounded mesh shelves. Submitted Metal and
  hardware Chrome walks covered both grazing Suns. With the new assets held fixed, all
  eight pre-WP2 neutral comparisons remained exact. [Review repair evidence](../../../.orchestrate/evidence/COOKED-DRAW/WP2/review-fix/report.md)

- 2026-12-07 User: “Keep it separate from WP2's lighting work and order it to build next.”
  Nine retained workspace-tests logs since 2 Dec report the same assertion. Its reconstructed
  draw instant uses an earlier request origin than the duration's producer. WP3 checks the
  first swap and promotion on the same submission and precedes WP2 in the build order.
  Trying its exact test selector on the current code hit the ten-second limit once, then
  reproduced line 499 with a reported request-to-promotion time of 4.042891334 s.

- 2026-12-07 Design review Must Fix 1. WP3.1 now selects the ready-before-content case in
  `v1-game::it` through the workspace replay command. A ten-second timeout gets one serial
  retry capped at thirty seconds. An early or late promotion fails on the first observation.

- 2026-12-07 WP3.1 replaces the reconstructed draw instant with observations of the submitted
  contribution, before advancing another frame. The exact replay passed on Apple M3 Max Metal
  for Indirect and Direct. No runtime code, visual output or performance claim changed.
  [Replay and ordering audit](../../../.orchestrate/evidence/COOKED-DRAW/WP3/index.md)

- 2026-12-07 WP3 review Must Fix: the first-swap drain bypassed the capture-mode recorder. Every
  outcome drain in the material GPU tests now records through one helper, and capture mode requires
  one installation record per path. Verified on M3 Max Metal: both records and per-path images
  written; reverting the drain fails the self-check. Ordering assertions unchanged.
  [Repair evidence](../../../.orchestrate/evidence/COOKED-DRAW/WP3/capture-fix/report.md)

- 2026-12-07 Rebased the WP2 Chrome capture budget fix onto current main after WP3 landed.
  The tracked driver budgets the route's allowed submissions at the full gzip bound for each
  frame and reports upload failures directly. No rendering, assets or capture cadence changed.
  [Repair and target evidence](../../../.orchestrate/evidence/COOKED-DRAW/WP2/capture-repair/report.md)

- 2026-12-14 User via the lead, “The goal: a developer authoring a valley gets ground that holds up both at 50 cm and across the whole valley, within the same residency budget.” “Put it ahead of other unstarted feature work, behind round one.”
  [Shared order](../ARCHITECTURE.md#walking-scale-terrain-materials). WP4 A shader samples the layers of the surface being drawn.

- 2026-12-14 Design review Must Fix 1. WP4.2 and WP4.3 now isolate colour, roughness and
  shading normal on both draw paths. Each lit pixel must match the independent C08 result
  and differ from the default blend, so a colour change cannot hide lost relief.

- 2026-12-14 User via the lead, “Outcome: a supported simulation-time input for cooked material hooks. It follows world time, not wall time: it freezes on pause and replays exactly.”
  “The VEGETATION material fix planned today, which makes hooks apply to foliage batches, should get the same input.”
  “Put it ahead of other unstarted feature work, behind round one.” WP5 exposes the committed
  world endpoint. WP6 checks the same hook after VEGETATION WP12. The game owns the look.

- 2026-12-14 User via the lead, “Outcome: one figure that includes impostor atlases and wind masks, with no double count when one resource serves more than one role, on native and browser.”
  “Put it ahead of other unstarted feature work, behind round one.” WP7 follows CONTENT-LOOP WP24 for the enabled browser formats.
  “The game's Chrome texture allowance is now 72 MiB per resident generation.” “Keep the 48 and 64 MiB studies as comparison cases.”
  Separate fix referrals for the lead, outside WP24 and WP7, with generated reproducers only:
  1. PLATFORM-RUNTIME-WEB — trace animation callbacks through acquisition, skips and submission on a moving crown scene, fix missed opportunities and compare submitted intervals and p95 under matched load with diagnostics off and on.
  2. CULLING with PLATFORM-RUNTIME-WEB — trace Chrome’s zero-instance Sun warnings from synthetic/shadow.rs to the issuing pass. Skip empty direct draws, retain required clears and valid casters, and check empty and populated cascades for warnings and shadow coverage. Confirm the issuer before assigning the repair.

- 2026-12-15 User via the lead: “1. An ordinary static mesh outside the camera, including a single-level one, costs no main-view work, while its off-screen shadows and reflections stay correct.” “The owner wants convincing free exploration in every direction, judged against shipped high-end games, with motion quality first. Keep the existing work's priorities.” “Prove each outcome on Thrum-owned scenes on Metal and Chrome.”
  Planned WP8 ahead of WP7, WP5, WP6 and WP4 behind round one ([design](DESIGN.md#off-camera-static-meshes-and-single-level-surfaces-wp8)): admit single-level `MeshLod` surfaces, allow `mesh_lods` alongside `CookedDrawPath::Auto` / `Indirect` as well as `Direct` without disabling secondary mirror culling, cull off-camera rigid placements from main-view forward, ambient-receiver and indirect meshlet-cull work using unjittered frustum bounds with sub-pixel jitter margin, and preserve Sun shadows, secondary mirror views, ray-tracing instances and C07 rigid motion history. Also recorded the [CREATOR WP7 material-occlusion seam](DESIGN.md#material-occlusion-on-cooked-surfaces-creator-wp7-seam) (`MeshPlacement::occlusion`, `MeshPlacement::occlusion_texture` and `CookedSurface.occlusion`), serialized after WP8.
- 2026-12-15 Revised after the [COOKED-DRAW design review](../../../.orchestrate/evidence/COOKED-DRAW/design-review.md):
  - Must Fix 1. Defined the occlusion-only `orm_textures` channel contract across the [`CREATOR` WP7 seam](DESIGN.md#material-occlusion-on-cooked-surfaces-creator-wp7-seam) (with [`CREATOR` WP7](../CREATOR/DESIGN.md#ambient-and-material-occlusion-on-skygame-wp7), [`ATMOSPHERE`](../ATMOSPHERE/DESIGN.md#cooked-surface-material-occlusion-seam) and [the module-list seam ruling](../ARCHITECTURE.md#free-exploration-culling-skygame-contact-light-canopy-shadow-continuity-and-medium-rock-contact)): `MeshPlacement::occlusion_texture(name)` accepts ordinary greyscale cooked `*.linear.png` occlusion maps (`R = G = B = ao`), reads `orm.r` as material occlusion, and sets bit 0 of `MaterialRecord.flags[0]` (`(material.flags.x & 1u) != 0u`, preserved by `cooked_hooked_material`), while `material_lighting.wgsl` and `wetness.rs` gate `orm.gb` with `select(orm.gb, vec2(1.0), (material.flags.x & 1u) != 0u)` so surface roughness, metalness, direct Sun and local lights stay unchanged under C08 across dry, wet, secondary, ambient-receiver, hooked and `FoliageBatch` paths. Updated `CREATOR` WP7.1 and WP7.2 to test the flag and prove an ordinary greyscale cooked occlusion map on direct Sun roughness/metalness.
  - Took Suggestion 1 in WP8's design notes (`Bound::draw_counts` and `Bound::meshlets` sum dynamically over visible main-view meshes by actual draw path; `SecondaryCull::admits`, `mesh.secondary`, `Bound::view_path` and `Pipelines::cull_views` filter to `mesh.auxiliary` matching `draw_view`) and Suggestion 2 in `PLAN.md` (registering WP8.1's new `thrum-asset-gpu` unit/integration tests as `cpu` rows in `.config/device-tests.tsv`).
- 2026-12-15 Planner (design only, from [`CREATOR` design review](../../../.orchestrate/evidence/CREATOR/design-review.md) Suggestion 2): noted in [the `CREATOR` WP7 material-occlusion seam](DESIGN.md#material-occlusion-on-cooked-surfaces-creator-wp7-seam) that `CREATOR` WP7 forwards `MeshPlacement::occlusion` and `occlusion_texture` through `SkinnedPlacement` (`ResidentSkin` and `Pipelines::bind_skins`) alongside rigid placements and `FoliageBatch`es. No `COOKED-DRAW` work package or item changed.
- 2026-12-18 WP8 merged (b5f70e81f). Verified on Mac Metal and Chrome, Auto/Indirect and Direct:
  off-camera placements cost no main-view work, stills match the unculled control exactly, walks keep
  motion history, and an off-screen caster still shades. Surfaces follow TERRAIN WP5's ground selection;
  a member keeps history while it stays selected. New API: `SkyGame::with_cooked_scene`, `RigidCulling`,
  four `CookedStats` fields. Not yet established: the quiet capture-off cost tripwire.
  [Summary](../../../.orchestrate/evidence/COOKED-DRAW/WP8/summary.md)
- 2026-12-18 Lead: “The project's performance policy is a tripwire that catches a real regression, not a gate that a busy shared machine's noise can fail. Rewrite WP8.2's cost part so it can pass or fail on a real difference here, and say whether it still needs a quiet window.”
  WP8.2's cost tripwire now compares each arm's best repeat at its 10th-percentile frame, over at least four
  order-balanced repeats, against 1.25 times the control plus 0.1 ms, recorded under load with no quiet
  window. 1.25 is the performance policy's 25%; 0.1 ms is one step of Chrome's timer. The builder's rule was a
  median within 1.10 times plus 0.1 ms, a number no plan gave, and medians of identical arms moved 20–70% under
  load while their 10th percentiles moved 5–18%. On the retained balanced Mac records (two repeats) culled
  and control differ by 7% or less on all six comparisons under the new rule. WP8.2's other claims and the
  design are unchanged. [Handoff](../../../.orchestrate/evidence/COOKED-DRAW/WP8-handoff.md)
- 2026-12-19 WP8 re-recorded on 88d23620b; all four items pass. Verified: `verify.py` passes the new
  order-balanced WP8.2 cost rule under ordinary load, with no quiet window. On all ten timings the
  culled scene is within 0–5% of the control, and below it on six. WP8.1 passes 6 of 6. Lossless walks
  show no one-frame transient. Likely: the Chrome cost hangs came from reusing a profile left by a
  killed browser. [Summary](../../../.orchestrate/evidence/COOKED-DRAW/WP8/summary.md)
- 2026-12-19 WP7 built. `DrawResidency.sampled_textures` also follows the wind masks, crown atlases
  and row colours the draws bind, each distinct texture once, still only at a swap or restoration.
  Verified: hand-derived mip totals and the 48/64/72 MiB cases; on Metal the total matches an
  independent sum across culling, a refused edit and a replacement; in hardware Chrome the Portable,
  ASTC-placement and forced-recovery totals match, with none current while restaging. Observed only:
  mixed Chrome swaps report `texture_profile` portable. [Summary](../../../.orchestrate/evidence/COOKED-DRAW/WP7/summary.md)
- 2026-12-19 WP5 built, proven on 67e1bcb73 (Metal, Chrome). Rigid hook materials may call
  `cooked_simulation_seconds()`: committed tick × tick duration, no alpha, phase or epoch, from a private
  uniform at `@group(2) @binding(12)`. Set the clock with `SkyGame::with_tick_duration`; pause holds it.
  Verified on Metal and hardware Chrome, both draw paths, main and reflected views: exact seconds bits,
  the band at ¼ and ½ of the card at ticks 100 and 200, identical images across paused draws and replay,
  no creations or copies, cost tripwire passed. Likely, not measured: f32 seconds make fast scrolls step
  after hours. [Summary](../../../.orchestrate/evidence/COOKED-DRAW/WP5/summary.md)
- 2026-12-19 Lead: main's `gpu-tests` check bisected two water failures to WP5's landing (866d9617e).
  Diagnosis: WP5's wider rigid group at index 2 is inherited by the water example's float pipeline, which
  binds none; the seam never promised that group, so WP5 broke no contract. Planned WP9 ahead of WP6:
  cooked draw leaves a scene-layout group there. WP5 untouched. [Design](DESIGN.md#group-2-after-a-cooked-draw-wp9) ·
  [diagnosis](../../../.orchestrate/evidence/COOKED-DRAW/WP9-diagnosis.md)
- 2026-12-19 WP9 built (70b55a45d), in `crates/thrum-asset-gpu` only. After its last draw in a main
  forward, ambient-receiver or secondary view pass, cooked draw binds one group of that pass's scene
  material layout at index 2, made in `Pipelines::new`. Verified on Mac Metal: both water cases failed
  with the binding 12 validation error before and pass after; WP5's clock proofs pass unchanged on
  Metal and hardware Chrome; `./dev check` passes. Not measured: the extra bind's cost, expected
  negligible (one `set_bind_group` per pass). [Summary](../../../.orchestrate/evidence/COOKED-DRAW/WP9/summary.md)
- 2026-12-19 Lead: `cooked island did not draw` flakes on main's `gpu-tests`. Diagnosis: not Cooked
  draw's path, so no work package. The water tests' 120-frame wait races the initial material hook
  that CREATOR WP7's 9f62b86d7 made `Drawn` wait for. `examples/water` is the owner's code; a wait
  by deadline is theirs to make or authorise.
  [Diagnosis](../../../.orchestrate/evidence/COOKED-DRAW/cooked-island-flake-diagnosis.md)
- 2026-12-20 Planner, from the owner's words of that day ("Let's get GI in now and just start fleshing out and polishing up Thrum"): [ruling 4 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14) lets `LIGHTING` WP3 add a transmission amount and colour to a cooked placement and to `CookedSurface`, by the route material occlusion took. No work package or item of this module changed. [Design](DESIGN.md#transmission-on-cooked-surfaces-lighting-wp3-seam)

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). D2 → WP10. M1 → WP11. F5 → WP12. Headings only.
- 2026-12-22 Lead: “Plan one small work package in COOKED-DRAW, ahead of WP6, that makes thrum-asset-gpu's `material::clock_tests::the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant` cheap enough for the merge check. WP5 added it.” “Have the builder measure where the time goes before choosing a fix, for example how many of those sources reach the compiler as distinct text for what this test proves. What the test protects must stay protected: the documented scroll and a legacy hook compile in every hooked variant. Raising a limit or moving the test out of the merge check is not a fix. If WP6 would add to this test, say in WP6 how it stays within the time.”
  Planned WP13 ahead of WP6 ([design](DESIGN.md#hooked-variant-compile-check-in-the-merge-tier-wp13)), leaving `crates/thrum-render` to `TEST-SUPPORT`, and noted in WP6 how any `combine_foliage` addition reuses WP13's reduced scene-seam representatives within the same 3.0 s single-thread processor-time bound.
- 2026-12-22 WP13 built in `crates/thrum-asset-gpu/src/material/clock_tests.rs` alone. Measured baseline on 378008b85 (`12.839 s` processor / `3.167 s` wall across worker threads; `10.169 s` single-threaded, 97% in `naga` parse+validate across 2,144 modules) and found all 1,274 distinct hook-bearing composed scene sources collapse to 4 full-seam equivalence classes. Verified: single-threaded check inspects all 1,274 hook-bearing sources for a single hook point, zero colliding declarations and a single `@group(2) @binding(12)`, and `naga`-validates all 4 seam classes × 4 variants (`1.170 s` processor, bound `3.000 s`); `scripts/cooked_material_time.py cpu` passes 8/8 and `./dev check` passes. [Summary](../../../.orchestrate/evidence/COOKED-DRAW/WP13/summary.md)
- 2026-12-22 WP6 built: extended `material::clock_tests` to validate `combine_foliage` (main and secondary) over WP13's 4 seam classes alongside unhooked foliage checks (24 `naga` validations in `1.303 s` single-thread processor time, bound `3.000 s`), exposed foliage draw counts in browser `timing_info()`, and added the `foliage` suite (solid/cutout full/reduced batches beside the stationary rigid control) to `examples/cooked-scroll` and `scripts/cooked_material_time.py`. Verified on Apple M3 Max Metal (`foliage mac`: GPU 4.190 vs 4.006 ms, CPU 1.371 vs 1.381 ms) and hardware Chrome WebGPU (`foliage web`: queue 4.900 vs 4.500 ms, CPU 0.400 vs 0.400 ms) on both Indirect and Direct paths: exact seconds bits, quarter-to-half UV scroll across all four foliage batches and reflections, patterned cutout holes, identical images across paused draws and replay, zero creations/swaps and passing `./dev check`. [Summary](../../../.orchestrate/evidence/COOKED-DRAW/WP6/summary.md)
- 2026-12-22 Planned WP10 (track 15 D2) and WP11 (track 15 M1) with done-when items, leaving WP4's authorised items unchanged. WP10 needs only `T2-CAPTURE` WP6 and neither `CONTENT-LOOP` WP23 nor WP4, so it moves ahead of WP4; WP11 edits a layered surface over WP4's `terrain_surface` order and `GAME-SDK` WP76, so it follows WP4. Refined [submitted placements](DESIGN.md#submitted-placements-wp10) (separating per-code primitive records from sample-specific final world normals and using vertex-pulled/mesh-stage primitive codes without `PRIMITIVE_INDEX`), [layered material edits](DESIGN.md#editing-a-layered-material-wp11) and the [transmission seam](DESIGN.md#transmission-on-cooked-surfaces-lighting-wp3-seam), and marked Done WP2, WP3, WP6, WP7, WP8 and WP13 `: done` in [PLAN.md](PLAN.md).

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP14 (the review's item 4) goes ahead of WP10. WP10, WP4 and WP11 keep their items and are marked later.

- 2026-12-22 Revised WP14 after its [design review](../../../.orchestrate/evidence/COOKED-DRAW/design-review.md) asked for four changes.
  1. Near layers: dropped the skip. Air reads those layers whatever surfaces are near, and nothing reports receivers to the processor. WP14 now only culls, and `crates/thrum-render` keeps drawing every layer.
  2. Trial: it is now the first item, WP14.1, with a no defined as less than a tenth of the Sun passes' triangles rejected on the forest walk. The others pass on a no, and their checks accept `trial-stop.md`.
  3. Picture check: WP14.3 now draws real cooked placements in `thrum-asset-gpu`, with and without the culling.
  4. Terrain: the design says cooked terrain tiles are culled too, the question about unchanged lists names only plants and skinned models, and the valley's 6 to 7% is put down to later meshlet culling.
  Suggestions taken: the CPU cases use `--lib`, the "refreshed on a later frame" case went with the skip, the design says the fitted volume already reaches the Sun, and the unsourced claim about release scenes went. River Bend's ground is built in 16 m plates (`plates.mjs` in the valley project's installed tools), so the culling applies there.

- 2026-12-22 Revised WP14 after its [design review](../../../.orchestrate/evidence/COOKED-DRAW/design-review.md) asked for one change: the forest walk has a single
  rigid caster, so the trial there could only say no. The trial (WP14.1), the expected fall (WP14.4) and the assumption in PLAN.md now name River Bend's
  32-second walk, run from a scratch copy. A [rough count](../../../.orchestrate/evidence/COOKED-DRAW/WP14/planner-count.md) there rejects about a third of the triangles.
  [Full entry](../../../.orchestrate/evidence/COOKED-DRAW/WP14/plan-revision-2.md).
- 2026-12-23 New heading WP15, from [River Gun](../ARCHITECTURE.md#the-fourth-batch-from-river-gun): a cooked model is shaded with its own normal, roughness and metalness maps. `CONTENT-LOOP` WP22 cooks the normals and tangents and
  nobody owned the drawing. Later than the first release. The design is untouched, so its approval stands for WP14.
