# Cooked draw paths and surface materials

9 November 2026. **WP1 claimed; all twelve items pass, independent lead review owed.**
The revised Mac oracle, Mac/Chrome BASE preservation, simulator function/lifecycle/rotation with attributed denied permission preflights and sampled
cooked visual proof are recorded in the [plan](PLAN.md) and
[evidence](../../../.orchestrate/evidence/render/cooked-draw/README.md). PLATFORM-RUNTIME-IOS WP7 supplies oriented scene sizing.
This is a child design of
[the G5 decision](../../design/decisions/G5-CONTENT-ADDRESSED-LOOP.md), owned by G5 (`thrum-asset-gpu`). It sits under
[C04](../../design/CONTRACTS.md#c04-feature-composition-and-quality--f2), [C06](../../design/CONTRACTS.md#c06-gpu-execution-and-lifetime--v1),
[C07](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4),
[C12](../../design/CONTRACTS.md#c12-budgets-evidence-and-acceptance--t2-with-all-owners) and
[the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md). Brief: [brief](BRIEF.md).
Plan: [plan](PLAN.md). Done when: [done-when file](DONE.json).

## WP1 purpose and scope

The cooked scene must draw on every adapter Thrum runs on. The commissioned gap was its requirement for indirect
execution: the iOS simulator's Metal adapter lacks it, blocking T2-CAPTURE WP2
([original evidence](../../../.orchestrate/evidence/render/t2-capture-m2/README.md)). The local builder checkpoint now draws the
cooked valley on the simulator, but WP1 remains unaccepted and T2-CAPTURE WP2 stays gated on it.

The consumers are the V1 game on all three targets, T2-CAPTURE WP2, which needs the cooked valley on the simulator,
and any later downlevel device.

**Commissioned:**
- a direct draw path for cooked meshes;
- selection from the capability record;
- the capability fact that selection reads;
- the iOS route attaching the cooked scene through the game's existing selection;
- proof on mac-metal, chrome-webgpu and ios-sim.

**Not commissioned:**
- changing which path Mac or Chrome selects;
- CPU or compaction culling for the fallback;
- the G3c synthetic renderer's own indirect paths (see [Adjacent gap](#adjacent-gap));
- physical-device or speed claims.

## What must hold

- **Same scene, both paths.** On this Mac, the production direct path's final submitted image is byte-identical
  to a diagnostic full-range indirect reference with the same draw partition, build, store and fixed-time view.
  The selected meshlet-indirect path also renders the same complete, correctly placed, textured, lit and shadowed
  content; cross-partition shading differences are recorded and inspected under WP1.3, not required to be zero.
- **The indirect path is untouched.** Its output on Mac Metal and Chrome WebGPU is byte-identical before and after
  the change, and it records the same per-frame commands.
- **The simulator draws the cooked valley.** It is complete, textured, lit and shadowed. It survives
  background/foreground, device replacement and rotation, and it shows no discontinuity in the sampled frames of a
  camera pan. This is function only. Complete submitted-frame temporal proof belongs to T2-CAPTURE WP2.
- **The record decides.** The path comes from adapter facts in the capability record. No platform, OS, backend or
  adapter-name test is allowed, and no private device query. Unknown facts never enable indirect execution.

Bar: both selected paths render the same correct scene; the direct path has exact parity against a reference
with matching draw partitions (WP1.3). On the simulator, the cooked valley is as complete as on Mac. Shipped engines'
compatibility renderers work this way: Unreal's ES3.1 mobile path and Unity's GLES fallback draw the same content with
less GPU-driven work.

## Mechanism

**Selection.** At capture, `DeviceCapabilities` records the adapter's downlevel flags next to its features and
limits. The flags are known only when they come from an adapter. `SceneSurface` lends that fact the same way it lends
`features` today. At every `rebuild`, `CookedAssets` picks its draw path from the surface:
- **indirect** only when the record holds adapter-read downlevel flags that include `INDIRECT_EXECUTION`;
- **direct** otherwise, including when the flags are unknown.

`rebuild` already runs for every device generation, so a replacement device re-selects. Texture-profile selection
already works this way (G5's "Profile selection" row).

**Adapter-less records are conservative.** `DeviceCapabilities::capture_device` has no adapter to read, and wgpu 30
exposes downlevel flags only on `Adapter`. So its record says the downlevel facts are unknown. It never assumes them
and never invents support. The public route `FrameHost::new` → `capture_device` → `attach_cooked_scene` therefore
selects the direct path on every device. The direct path uses only core indexed drawing, so it is valid on any
adapter, and its whole-range draw is qualified by WP1.3's reference and scene checks. An adapter-less host on a capable
device pays the direct path's extra vertex work. Its stats and evidence name the path and the unknown-facts reason.

Refusing to attach cooked content to an adapter-less host was the alternative. It was rejected: it gains nothing over
an always-valid path, and it would break the existing tests and benches that use `FrameHost::new`.

Code that needs the indirect path has to build its record with the adapter-backed `capture`. That covers the Mac
app, Chrome, the iOS route, the indirect arm of the cooked GPU suite, and the `cooked_edit` tripwire bench. The bench
and the cull-count tests use `FrameHost::new` today, so they move to `new_with_capabilities` with `capture`. Otherwise
they would silently measure or test the direct path.

A diagnostic mask can clear `INDIRECT_EXECUTION` in a captured record. It must be opted into explicitly, it is never
on by default, and evidence records it whenever it is used. The mask lets this Mac exercise the direct path through
the same selection code. The mask acts on the record, never inside `thrum-asset-gpu`.

**Indirect path (unchanged).** It keeps G5's meshlet path:
- a compute pass culls each meshlet's bounding sphere against the frustum and its normal cone against the camera;
- the pass writes `DrawIndexedIndirect` arguments;
- the forward pass calls `multi_draw_indexed_indirect`;
- a visible count is read back without blocking.

**Direct path.** It runs no meshlet cull. For each placed mesh it issues one `draw_indexed` over the mesh's whole
index range, with base vertex 0 and one instance. It uses the same pipeline, vertex buffers, instance record,
material bind group and index buffer as the indirect path. It creates no `INDIRECT`-usage buffer and no cull
uniform. It records no visible counter and no readback. `computes()` returns false, so the declared
`contribution compute` pass is never begun. The seam already allows this.

The draw needs only core indexed drawing. It uses no `BASE_VERTEX`, no `INDIRECT_FIRST_INSTANCE` and no compute.
The simulator reports neither `BASE_VERTEX` nor `INDIRECT_EXECUTION`.

**Scene equivalence and draw partitioning.** The loader writes meshlet indices contiguously, in meshlet order.
A whole-range draw traverses the same primitives in the same order as the per-meshlet draws before culling.
Culling must remain conservative: a frustum-rejected sphere is outside a clip plane; a cone-rejected meshlet is
back-facing under the pipeline's back-face cull; meshoptimizer's cone test is conservative. Depth remains `Greater`.
These are geometry and visibility arguments, not a guarantee of identical shading across draw boundaries.

At checkpoint `9c230ff4`, Apple M3 Max / Metal produced 1,506 differing final pixels (maximum channel delta 18)
along terrain triangle edges. Keeping every meshlet left the selected indirect image unchanged, while one full-range
indirect command per mesh matched direct exactly. Same-path repeats were exact. The
retained controls (the builder's checkpoint `9c230ff4`, `.orchestrate/evidence/render/cooked-draw/README.md`, integrated with WP1) establish partition dependence for that view,
not a culling defect or the low-level cause. Pixel-quad derivatives and draw-boundary ordering remain hypotheses.

Research checked 9 November 2026: [WGSL §§15.6.2 and 15.7.4.1](https://www.w3.org/TR/WGSL/#derivatives) describe
quad-based approximate derivatives and give derivative functions no finite error bound;
[WebGPU §17.2.1](https://www.w3.org/TR/webgpu/#dom-gpurendercommandsmixin-drawindexedindirect) defines indexed
indirect drawing from buffer-supplied arguments. These support matching draw partitions for an execution-path
oracle; they do not establish this Metal discrepancy's cause. Equal primitive order alone is insufficient evidence
for byte equality across different partitions.

**WP1.3 parity oracle (selected).** Keep the whole-range production direct strategy and every existing required view:
valley noon pan at 0°, 18° and 36°, a low-sun valley view, and the diagnostic scene with its volume, mirrored node
and edge-straddling mesh. On one build and cooked store, capture final submitted output through the T2 Mac tap:

- **D — production direct:** select it only through the opt-in indirect-masked capability record. Exercise the actual
  production direct encoder, with one whole-range `draw_indexed` per placed mesh, unchanged shaders and bindings.
- **R — diagnostic full-range indirect reference:** an explicitly enabled, separately labelled probe mode on the
  capable Mac emits one whole-range indexed indirect command per placed mesh, with no visibility rejection. Use the
  same pipelines, shaders, buffers, bindings, placement order and state as D. Build reference arguments independently
  from the cooked mesh ranges and placement records, never by copying D's encoded arguments or image. Record each
  placement's index count/range, base vertex 0 and single instance, and validate coverage against the cooked product.
  R uses indirect commands only as a test oracle; it is neither the selected production indirect path nor a new recipe.
- **I — selected production indirect:** unmasked capability record, ordinary meshlet cull and draws, with no override.
  Retain its image and actual selected-path witness for every view alongside D and R.

Require **D = R byte for byte for every view**, with byte-identical same-arm reruns of D, R and I. Use identical
extent, fixed world/time, camera, lighting, warmup and capture conditions. Record source/binary and store hashes,
adapter facts, capability mask, selected path, diagnostic mode and submitted-frame identity. Equality is a measured
same-device qualification, not a cross-device or cross-driver determinism promise. A D/R mismatch or unstable repeat
fails closed and must be investigated; do not introduce tolerances or fall back to visual-only acceptance.

Prove the oracle detects a real direct-path defect: in an explicitly enabled negative-control run, omit a visibly
covered placed mesh from D only, leaving R and its arguments unchanged. The exact comparison must fail with differing
submitted bytes. Restore D and require exact equality again. Retain the defect, command witness and comparison result;
a harness that compares one arm to itself or derives both arms from faulty D commands must not pass.

For I versus D, retain full images, unthresholded difference maps, differing-pixel counts and maximum channel deltas
for every view. Inspect whole frames and native-resolution crops of terrain triangle edges, silhouettes, entering
geometry, the mirrored and edge-straddling meshes, material/texture detail, Sun shadows and volume. Require the same
complete geometry, placement, materials, lighting and shadows, without visible cracks, holes or objectionable shading
seams. Cross-partition residuals need a recorded assessment and partition-control evidence (retain-all meshlets and
full-range indirect) where attribution is uncertain. Edge location alone does not exonerate a defect. Neither 1,506
pixels nor delta 18 is a tolerance, and no mask may hide edge pixels. A geometry/culling discrepancy, visible quality
failure or unclassified scene discrepancy blocks the claim. No byte-equality gate is imposed between I and D, or
between different meshlet-visibility partitions; diagnostic controls are evidence, not new production behaviour.

The reference and negative controls must be opt-in probe facilities, absent from ordinary selection and per-frame
work. Do not patch production WGSL between arms or leave an override enabled for WP1.4–WP1.6. Review the probe's command
witness and independence from D. The production direct path still allocates no indirect/cull/readback resources.
WP1.4/WP1.5 still compare **production I before versus after**, byte for byte; WP1.6 still audits its unchanged commands,
resources and writes. The reference cannot satisfy any of those items or substitute for simulator qualification.

**Cause investigation and shader decision.** Identifying the exact derivative, scheduling or ordering cause is not
a prerequisite for this re-plan or WP1 acceptance: the retained controls refute the original oracle's premise, and
the replacement checks production direct execution at matching partitions. This is not a declaration that the driver
is correct or that every edge difference is harmless. Investigate further if the replacement oracle fails, if scene
inspection fails or cannot classify a discrepancy, or if validation indicates undefined shader behaviour.

A partition-invariant shared shader change is **not commissioned or worthwhile for WP1**. It would broaden work into
material/derivative semantics, may change filtering, quality and cost, and would threaten WP1.4/WP1.5's unchanged indirect
pixels. A direct-only shader would break the shared-pipeline requirement in WP1.2. Reconsider only for a demonstrated
visible defect or a separately commissioned need for partition invariance, with cause isolation and quality/cost proof;
any change to the preserved indirect output or selection requires a separate scope decision.

**Path-independent state.** Both paths share these in one place:
- the per-placement motion-history flag (C07), which today is written inside the cull step;
- the tentative/submitted protocol;
- residency and staging;
- material reload;
- Sun casters (already a full-range direct draw);
- the volume (already a direct draw).

`CookedStats` gains the selected draw path. `visible_meshlets` stays `None` on the direct path, because no cull ran.

**iOS route.** The simulator route attaches cooked content through the game's existing `attach_cooked_scene`
selection (`THRUM_ASSET_STORE`, `THRUM_SCENE`). With those unset, the route is unchanged. The route reports these in
the state file it already writes:
- the selected path;
- the drawn generation;
- the cooked submitted-frame count;
- the cooked errors.

**Simulator coverage.** The simulator command reuses the route's existing rows, with cooked content attached:
- background/foreground;
- device-generation replacement;
- portrait → landscape → portrait rotation, which is the `rotation` row in `examples/v1-game-ios/ios/route.py`,
  driven by its XCUITest orientation gesture.

After each row, the route must present at the current extent with the cooked set still drawn through the direct
path. The engine-state rows do not depend on the XCUITest gesture. If the gesture needs an unlocked
console, only the rotation row is recorded with that reason.

Console state is recorded before and after every simulator mode as witness metadata. Locked, unlocked and changed
states are accepted, and unavailable observations retain their reason. No manual-lock wait or lock state refusal
belongs in these checks. WP1.7/WP1.8 prove independence from desktop capture with denied read-only Screen Recording
preflights before and after under the identified launcher/harness permission identity. Missing, failed or granted
preflights leave that proof incomplete. The route continues to use engine state and simulator output; no grant is
requested. The builder replaces the lock admission in `scripts/cooked_draw_ios_sim.py` and updates the obsolete
manual-lock regression cases in `scripts/test_t2_capture.py`.

**What the simulator pan can show.** Before T2-CAPTURE WP2, simulator frames come only from `simctl` screenshots or a
`simctl` recording. Both are sampled, and neither is tied to submitted frames. The evidence records the following:
- the route's presented-frame count over the pan;
- the samples taken, with their times;
- the holds;
- the largest gap between samples.

The WP1 conclusion covers only the sampled frames. It can show that content is complete in every sample, that the
frame edges fill as terrain enters, and that no sample is missing geometry. It cannot rule out a defect confined to
unsampled frames. Proof over every submitted frame, with exact frame and time identity, stays with T2-CAPTURE WP2. The
direct path has no delayed visibility, so no mechanism in it predicts one-frame holes.

## Alternatives rejected

| Option | Why not |
|---|---|
| CPU meshlet cull with coalesced direct draws over runs of kept meshlets | It saves vertex work for culled meshlets. But it adds O(meshlets) render-thread work every frame (G5's account keeps the render thread near zero), and a second cull implementation that must match the GPU one. It also needs CPU-side bounds for remote feeds, and one draw per run. The saving matters only on real downlevel GPUs, and none is a V1 target. Promote it only if such a target appears and measurement shows the direct path is vertex-bound. |
| GPU cull, compacted into a per-frame index buffer, then a direct draw of the maximum count | Without indirect execution the count stays CPU-known, so culled meshlets become degenerate triangles that still cost vertex work. It writes about 0.7 MB of indices per frame for the showcase terrain, and needs an index copy per frame in flight. It also adds a compute-to-index hazard. More cost and complexity, and no clear saving. |
| GPU cull with the visibility read back to the CPU and drawn a frame later | Geometry entering the view would be missing for a frame, which shows as popping. It also adds map synchronization. This is incorrect, not merely slower. |
| One direct draw per meshlet | Hundreds of draws per mesh and no culling benefit. Matching the production indirect partition does not justify that fallback cost. |
| Whole-range direct versus selected meshlet indirect, with a pixel-count threshold or ignored edge mask | Conflates command execution with partition-dependent shading; a fitted threshold can conceal a real draw defect. WP1.3 instead uses exact equality at matching partitions plus scene inspection. |
| Change the shared shader to force partition invariance | Low-level cause is unverified, and changing the supported indirect output violates the commissioned invariance. WP1.3 needs a valid oracle, not a new shading model. |
| Making the simulator report indirect support (patching wgpu or overriding by platform) | It breaks capability selection. Apple's DTS describes the simulator device as [Apple-family-2-like](https://developer.apple.com/forums/thread/776140), and Apple's [feature tables](https://developer.apple.com/metal/Metal-Feature-Set-Tables.pdf) put indirect arguments at Apple3. Real downlevel devices would still lack a fallback. |

## Cost account

All counts are per frame. P is the number of placed meshes, M the number of meshlets per mesh, and I the number of
indices per mesh. The showcase valley has three meshes: terrain (58,880 triangles, 176,640 indices, about 480 or more
meshlets at 124 triangles each), sphere (2,208 triangles) and rock (224 triangles).

| Work | Indirect (unchanged) | Direct |
|---|---|---|
| Render-thread writes | One 160-byte cull uniform per mesh; history flag on change | History flag on change only |
| Compute | One cull dispatch per mesh, M threads; visible-count copy and clear | None |
| Encoded draws | One multi-draw per mesh. wgpu-hal 30 Metal expands it into M indirect draw commands; the WebGPU backend also loops | One `draw_indexed` per mesh |
| Vertex work | Indices of kept meshlets | All I indices, about 61k triangles for the valley. At most one extra Sun-cascade caster pass, which already draws full ranges per cascade |
| Fragment work | Visible geometry; partition-dependent helper/shading work | Same visible geometry; helper/shading work may differ |
| Memory | 20 B × M arguments, 160 B uniform, 4 B counter and readback, per placement | None of these |

**Tripwires and measurements:**
- **Indirect path.** It is unchanged by construction. Byte-identical output and a reviewed command diff prove it,
  and the existing G5 tripwires (`scripts/check_g5_tripwires.sh`) watch it.
- **Direct path on this Mac.** WP1 records paired, order-alternated measurements against the indirect path: GPU
  forward and contribution time, and render-thread encode time. Each is labelled with its load class. No speed claim
  follows for either path.
- **Simulator.** Its timing is never recorded as speed.

The diagnostic reference adds O(P) 20-byte indexed-indirect argument records and O(P) commands per captured
reference frame, plus submitted-output readback already used by the harness. Repeats and negative controls multiply
offline proof work only. These controls add no ordinary-frame allocations, writes, dispatches or commands and are
excluded from WP1.6's production-path timings.

Neither path has a cost target. Only the profile tripwires apply: visible hitches, about 25% comparable
regression and unexpected scaling.

**Observation for the owner.** On Metal, the selected indirect path issues one indirect draw command per meshlet,
about 480 for the valley terrain. Nobody has measured whether this beats one direct draw on Apple GPUs. WP1's paired
figures inform that question, but changing the selection needs a measured win and a separate decision.

## Contracts, interfaces and agreements

This work changes no contract semantics. The `SceneContribution` seam keeps its declared passes, recording versus
publication rules and single lighting authority. Contribution graph tokens are imported and virtual: `graph.rs`
allocates no buffers, so the declared `IndirectRead` token creates nothing on a downlevel device. C07 motion history
and C06 lifetime keep their meaning on both paths.

| Change | Producer | Consumers | Agreement needed |
|---|---|---|---|
| `DeviceCapabilities` records adapter downlevel flags. `capture_device` records them as unknown, and unknown never selects indirect. | `thrum-render` `capabilities.rs` (V1 graphics execution; implements F2's C04 registry) | Call sites need no signature change: `thrum-app` device creation, web recovery, sky capture, `v1-game-ios` render, `asset-loop`, benches. Readers: `thrum-asset-gpu` now, and later G3c culling | Render/registry owner (Thrum Core) |
| `SceneSurface` lends the downlevel fact | `thrum-render` contribution seam (V1) | `thrum-asset-gpu` | Render owner |
| C04 wording, proposed: "features, limits and downlevel execution facts" in the registry list | C04 owner (F2) | All registry readers | C04 owner; the text only clarifies the existing rule |
| `CookedStats` gains the draw path. `visible_meshlets` is documented as `None` on the direct path | `thrum-asset-gpu` | V1 cooked tests, the [G6 creator note](../../design/decisions/G6-CREATOR-EXPERIENCE.md), T2 evidence | G5 (this module) |
| The iOS route attaches cooked content via `attach_cooked_scene` | V1 game, iOS route (`examples/v1-game-ios`) | T2-CAPTURE WP2 | V1 game and G3b iOS shell owners |

**Overlap with G4 seam 3.** [APPLE-PRESENTATION-PLAN](../APPLE-PRESENTATION/PLAN.md) seam 3 adds a reactive forward
target and a mip bias to the pipelines in `draw.rs` and `material.rs`. Both cooked paths share one mesh pipeline, so
G4 changes it once. G4's "invalid-history objects" reactive write reads the history flag, which this design keeps
identical on both paths. Neither work blocks the other. The only overlap is the shared file, which needs a merge.
G4 M2 has not started.

**T2-CAPTURE dependency.** T2-CAPTURE WP2 `needs` `COOKED-DRAW:WP1`. WP1 delivers the iOS route with the cooked valley
on the direct path, through background/foreground, device replacement and rotation. M2's capture items then run on
that route unchanged. M2 also adds the submitted-frame temporal proof that WP1's sampled pan cannot give.

## Risks

- **The simulator reveals another unsupported feature.** Its feature set resembles Apple family 2. Early sign: a
  different validation error once indirect is gone. The response: run the simulator route first, before polishing
  (see the plan). A feature this module owns is handled here. Anything owned elsewhere is reported `BLOCKED` to its
  owner.
- **Scene comparison shows direct drawing visible geometry the indirect cull rejected.** That would be an
  existing cull defect in the indirect path. Record it and report `BLOCKED` for a plan decision. Never alter the
  indirect path silently or waive the scene-correctness check. A shading-only byte difference does not establish this.
- **A reference repeats the direct defect.** Copying D's emitted ranges into R, comparing the same capture twice or
  leaving a diagnostic override enabled could manufacture parity. Independent cooked-range validation, arm/command
  witnesses, the D-only missing-mesh negative control and restored equality reject these substitutes.
- **Plausible wrong substitute: a simulator-only switch.** For example, `cfg(target_os = "ios")` or an adapter-name
  match. It would pass the simulator rows. The selection test and review questions reject it, and so does the
  masked-record arm on Mac, which must pick the direct path with no platform change.
- **Plausible wrong substitute: assumed capability.** A record that claims indirect support it never read from an
  adapter would pass every adapter-backed row, then fail on the first adapter-less host on a downlevel device. WP1.1's
  adapter-less test rejects it: that route must select the direct path and create no indirect-usage buffer.
- **A test or bench silently changes path.** A cull-count test or the `cooked_edit` bench still built through
  `FrameHost::new` would quietly measure or test the direct path. WP1.2 and WP1.6 require each arm to record its
  selected path.
- **Plausible wrong substitute: a direct path missing state.** A direct path that draws but skips the history flag,
  discard handling or remote feeds could also look right in stills. Running the whole cooked GPU suite under the
  masked record rejects it.

## Code account and proof limits

**Original design inspection (before checkpoint `9c230ff4`; retained as rationale):**
- The draw-argument buffer and `multi_draw_indexed_indirect` call (`draw.rs`).
- The cull shader writes `first_instance` and `base_vertex` as 0 (`cull.wgsl`).
- Meshlet index ranges are contiguous and ordered (`load.rs`, `MeshletTables`).
- The mesh pipeline culls back faces (`material.rs`).
- Sun casters already draw full ranges directly.
- `computes()` false skips the compute pass, while `encode_after_compute` still runs (`synthetic.rs`).
- Contribution tokens are imported, and `graph.rs` creates no buffers.
- `DeviceCapabilities` records no downlevel flags today.
- `FrameHost::new` (`examples/v1-game/src/host.rs`) is public and calls `capture_device`. Its callers include the
  cooked GPU tests and the `cooked_edit` bench, and `attach_cooked_scene` accepts any host.
- The iOS route's `rotation` row uses an XCUITest orientation gesture through `xcodebuild`.
- The iOS route uses `capture` and does not attach cooked content.
- wgpu 30: `Adapter::get_downlevel_capabilities` is the only downlevel query. The WebGPU backend reports all flags.
  Metal sets `INDIRECT_EXECUTION` from `iOS_GPUFamily3_v1`, `macOS_GPUFamily1_v1` or `tvOS_GPUFamily2_v1`, and
  expands multi-draw into one indirect draw per entry.
- The simulator's recorded flags lack `INDIRECT_EXECUTION` and `BASE_VERTEX`, and include `COMPUTE_SHADERS` and
  `VERTEX_STORAGE`.

**Assumed, and settled by WP1:**
- The M3 Max record reports `INDIRECT_EXECUTION`.
- Production direct matches the full-range indirect reference exactly across all WP1.3 views. The original
  cross-partition exactness assumption is refuted by the checkpoint; the revised oracle is not yet qualified.
- The simulator draws the rest of the cooked pipelines (ASTC or portable textures, 3D volume, casters) without
  further gaps.
- `simctl` screenshots of a headless simulator work without desktop capture, with denied Screen Recording
  preflights and observed console state. Recorded locked runs remain capability witnesses.
- The XCUITest orientation gesture may need an unlocked console. If it does, only the rotation row is attended.

## Adjacent gap

This gap is not in scope, and the lead should route it to G3c. The synthetic renderer's camera culling modes
(`Frustum` and `Occlusion`), its culled shadow casters and its bucket route use `draw_indexed_indirect` with no
capability selection (`camera_culling.rs`, `shadow.rs`, `mesh_route.rs`). The default `CullMode::Direct` keeps the
iOS route working today, but selecting a culled mode on a downlevel adapter would fail the same way. G3c should select
from the same record fact.

## Open questions

- Should Chrome also run a forced-direct arm, to prove the direct path under WebGPU's validation? It is not
  commissioned, because Chrome always selects indirect.
- Should the Mac selection change after WP1's paired figures? That needs a separate decision and a measured win. This
  module does not change it.

## Ownership and agreements

Moved from the module plan on 11 November 2026, when the plans took the orchestrate 1.7.0 shape.

- **G5** owns `thrum-asset-gpu`: path selection, the direct draw, path-independent history, stats, and the cooked
  tests and parity harness.
- **The render owner (Thrum Core, V1 graphics execution; implements F2's C04 registry)** must agree to two additive
  changes, recorded in the design's contracts table:
  - `DeviceCapabilities` records the adapter's downlevel flags;
  - `SceneSurface` lends them.

  Neither changes any signature that call sites use.
- **The V1 game and G3b iOS shell owners** must agree that the iOS route attaches cooked content through
  `attach_cooked_scene`.
- **G3b / PLATFORM-RUNTIME-IOS WP7** owns current-oriented-extent scene sizing, including shared host/prepared-device
  changes. WP1 needs its acceptance. Diagnostic-scene M7 proof does not accept WP1.10; G5 reruns cooked visuals after
  integration. G4 reconstruction/governor work is not needed for this baseline correction.
- **G4 seam 3** shares `draw.rs`. There is no sequencing dependency. Merge with care.

Ask for these agreements before the builder starts. The builder may build against them as proposed. If an owner
objects, the change returns here as a re-plan. The builder never redesigns another owner's interface inside this
work package.

## WP3 Material promotion on the first mesh submission

The ready-before-content GPU test measures the same monotonic clock from two origins. It samples
`Instant::now()` before constructing the hook and calling `MaterialReload::request`. The request
stores its own later instant. At promotion, `ReloadTiming::drawn` is the elapsed time since that
internal instant. Adding it to the test's earlier sample backdates promotion by the gap between
the samples. A preemption there can make the reconstructed instant precede the swap. The panic
prints the entire request-to-promotion duration. [Test](../../../examples/v1-game/tests/cooked_material_gpu.rs) ·
[Timing producer](../../../crates/thrum-asset-gpu/src/material.rs)

The submission path already enforces the order. On the first swap frame, `Live::drawn` selects
the pending set's bindings and the encoder records whether the frame has a held material and a
mesh. In `CookedAssets::submitted`, the swap records the drawn generation and installs the set
before those two flags allow the material to be promoted. [Submission path](../../../crates/thrum-asset-gpu/src/lib.rs)

Confine the repair to the existing test. Keep its empty-store live frames and capture. After
publishing the mesh, drive one frame at a time and inspect the swap, drawn generation and
outcomes before driving another. The request stays ready through staging. On the first
submission with a swap, the drawn generation must match the swap and the outcome must promote
the requested serial on that same submission. This catches both early and late promotion even
when successive frames run seconds apart. A deadline bounds lack of progress only.

WP3.1 runs this single GPU case through `./dev check-all --replay`. If nextest stops the
case at ten seconds, the workspace runner retries it once, serially, with a thirty-second
limit. A promotion assertion fails the check immediately. [Workspace test limits](../../../CONTRIBUTING.md)

## WP2 Shading normals on cooked rock

TERRAIN's near shoulder has a continuous silhouette but reads as smooth, mottled ground. Its G6 hook already varies albedo and roughness. The denser-chart trial added 76,285,952 portable bytes over the same deeper geometry and still failed at walking distance. Ubisoft shows the loss of texel density on steep faces and blends side projections for its close cliffs. Use a shared detail map at a physical scale across placements, with slope-aligned projections and filtered mips. [Terrain trials](../../../.orchestrate/evidence/TERRAIN/WP1/visual-iterations.md) · [Cliff tiling and projection](https://media.gdcvault.com/gdc2018/presentations/TerrainRenderingFarCry5.pdf#page=96) · [Lit cliff faces beside trees](https://media.gdcvault.com/gdc2018/presentations/TerrainRenderingFarCry5.pdf#page=122)

CONTENT-LOOP WP11 supplies the optional linear texture in the cooked placement's normal slot. The author sets metres per repeat and relief strength in the placement's material binding. Divide world-space projection coordinates in metres by the authored metres per repeat, using a common world origin so the pattern meets across tile boundaries and levels. Strength scales the perturbation from the unperturbed normal independently of those coordinates. Project on planes that retain height on a steep face. Orient each decoded tangent-space perturbation in the signed basis of its projection before blending by the unperturbed surface slope. A flat input must reproduce the undetailed normal even where projection weights tie. Filter using the projected pixel footprint in each chart and attenuate unresolved relief toward the mesh normal. Compute gradients before divergent lighting or slope branches. A degenerate perturbation falls back to the unperturbed normal.

The cooked forward surface supplies one unit world-space shading normal to the existing C08 light step before its facing correction. Use it for direct, local and environment lighting. Preserve the geometric inputs for shadow caster and receiver positioning and bias, depth, velocity and coverage. On a placement with detail enabled, shared lighting receives the G6 hook's base colour and roughness together with that placement's detail shading normal. Select detail from the placement in the normal scene launch on both targets. Reuse the shared forward lighting and material layout for the cooked paths. Neutral scenes retain their existing shader path, submitted pixels and sample count. A neutral neighbour keeps its own binding in a mixed draw. No extra pass or per-frame upload is needed.

Author a small bare rock witness with identifiable ledges or fractures, a sloping and a steep face meeting across a tile join. Use a redistributable authored or scan-derived normal source with documented scale and provenance. Hold geometry, factors, colour and camera fixed while switching the normal on and off under each of two grazing light directions. Use a G6 hook that varies both base colour and roughness on the enabled witness. In one fixed near view under one grazing Sun, compare the authored binding with two edits made separately through the ordinary scene launch. Use a near face of known extent along a world projection axis so the reviewer can read metres between repeats of the same ridge. Doubling metres per repeat doubles that spacing. Reducing strength to a smaller positive value weakens the ridge lighting at the same positions. Then walk from near to receding rock at normal speed. Use the same witness on Mac and hardware Chrome. Pair its material sample counts and resource bytes with capture-off frame times, extent, recipe and concurrent load. A missing measurement or a performance collapse fails the tripwire. TERRAIN applies the proven material to its own pinned walk.

## Sampled texture bytes per generation

WP7 lets a game choose detail from the submitted generation's
`DrawResidency.sampled_textures` with `draw-probe` enabled on Mac and Chrome.
The existing field measures unpadded sampled payload. It excludes GPU heap overhead,
upload alignment, staging and other generations. C05 still accounts for overlap during
replacement. The rigid level-of-detail diagnostic keeps its narrower meaning.

In `thrum-asset-gpu`, the current `draw.rs` walk misses the leases that foliage and
crown batches bind. Follow the same resolved indices used at binding. Include wind masks
and both colour and data atlases in the same set of underlying GPU textures as the three
default texels (12 bytes), rigid, foliage and skinned colours and details, volume and
published row colour bindings. Include bound levels even when culled. Exclude unrelated
leases, CPU opacity companions and unselected variants. Count aliases across roles,
views and batches once. Equal-sized independent allocations each cost their full size.
Keep `resident_atlas_bytes` as a breakdown. Adding it to a role subtotal loses masks
and can charge a shared allocation twice.

[CONTENT-LOOP WP24](../CONTENT-LOOP/DESIGN.md#browser-texture-selection-wp24) owns
profile choice and recovery. Use the actual texture for each binding, since a single
generation can mix formats. Reuse `draw_probe::texture_bytes` over all mip levels,
rounding each axis up to format blocks and including layers or shrinking volume depth.
Compute at binding or publication in linear expected time in references plus distinct
mip levels. Publish with the matching drawn generation, including restored bindings.
Leave the previous live value on discard or failed edit. Never present a lost generation
as current. Steady frames need no new traversal, allocation or readback.

For River Bend alone compare one resident generation against 72 MiB of Chrome textures,
64 MiB of Chrome mesh and 4 MiB of uploads per frame. Native textures stay at 64 MiB.
Keep 48 and 64 MiB as Chrome texture comparison cases. These are game inputs.
Engine limits, admission rules and earlier studies stay unchanged.

Prove the sum with small generated products. Derive expected bytes independently from
fixture dimensions, selected formats and known sharing. For example, a 4×4 RGBA8 chain
costs 84 bytes even through two views. A separate copy adds 84. A 4×4 BC7 chain costs
48 bytes because even its last two levels occupy one block each. Compare the public
statistic to those independent sums after real submissions, without relying on private
content or on a timing threshold.

## Sampling the current surface

WP4 extends WP2 for [C05 surface references](../CONTENT-LOOP/DESIGN.md#resident-surface-layers).
Include newly bound surface maps in [the same texture total](#sampled-texture-bytes-per-generation).
Direct and indirect fetch the reference from the actual placed instance in the submitted
generation. Carry a flat selector through compaction. Resolve it inside the engine, keeping
physical indices, bindings and sampler names private. Capture unwrapped world gradients
before divergence. Supply the following version-one WGSL interface through GAME-SDK WP87.

- Optional entry `terrain_surface(value: TerrainValue, at: TerrainPoint) -> TerrainValue`
  receives the default blend in linear RGB `colour`, unit world `normal` and scalar `roughness`.
  The engine supplies `at.world`, `at.surface_key` (u32), linear `at.broad_colour` and filtered
  `at.wetness`. Pass the point unchanged to `terrain_layer(at, key: u32) -> TerrainLayer`.
  Its fields are `present` (bool), normalized `weight`, linear `colour`, oriented world
  `normal` and linear `roughness`. Missing keys return false, zero weight, white, unperturbed
  normal and roughness one without sampling. Unbound draws bypass this entry.
- Use [TERRAIN's blend](../TERRAIN/DESIGN.md#blend-on-one-terrain-extent) and WP2 chart bases.
  Cache samples in the point for reuse in the hook. Apply returned factors and safe unit
  shading normal before live weather and C08. Keep the existing cooked_surface signature
  and ordinary draws unchanged. For a layered draw run that factor hook on the blend before
  terrain_surface. Preserve the last valid pipeline on failed reload.
- Bound periodic reads to four layers × three projections × three maps before packing.
  Skip zero weights in the default path, retaining access to zero-weight layers for a custom
  hook. Use explicit gradients even inside a keyed branch. Count field reads separately.
  Verify the 16 sampled-texture limit with Ground weather, unchanged neutral path and zero
  added reads for depth and casters. Test against the existing WP3 promotion boundary.

On Mac and hardware Chrome, test the handoff to C08 in Direct and indirect on a mixed
placement with neutral weather. Hold the view and geometry fixed. Have `terrain_surface`
replace one field at a time, keeping the other two at the default blend. Use a colour
shift, a roughness change at a specular highlight and a keyed layer's tilted normal under
grazing light. For each case, light the expected material through C08 independently of the
hook, at the same point under the same light. The lit pixel must match that reference
within format precision and differ from the default blend beyond that tolerance.

## World time in cooked material hooks

A locked camera sees a stripe travel down a fixed surface, stop for the whole pause and
return to the same place on replay. The game owns the spillway, foam and art direction.
This is a clock contract for the existing G6 hook. It adds no water effect.

At 45df7305e the [G6 inputs](../../design/decisions/G6-CREATOR-EXPERIENCE.md#shader-edits-the-cooked-material-hook-built)
and `thrum-asset-gpu/src/material.wgsl` give no supported time. The private view record's
camera time starts at zero, atmosphere time can be scrubbed and foliage wind wraps.
None supplies a game hook clock. In the shared hooked forward prelude expose
`fn cooked_simulation_seconds() -> f32`. A helper preserves the three-argument
`CookedSurfacePoint` constructor, the `cooked_surface` signature and the factor-only
return contract. For example, with V increasing down the card, mark a band where
`fract(at.uv.y - 0.25 * cooked_simulation_seconds()) < 0.125`.

WP5 takes the submitted world's committed endpoint from the contribution's
`EffectTime` (C02). Multiply tick by tick duration in seconds in f64, round once to
f32 on the host. Tick zero gives zero. Document decreasing fractional precision on long
runs. Never accumulate deltas, interpolate with alpha, predict from display phase or
include epoch or branch in the value. A skipped frame jumps straight to the next sampled
tick. Discard, capture and repeated submissions cannot advance it. Replay or rewind
immediately uses the selected endpoint even on a new timeline.

Compute once per frame. Share a read-only scalar in submission-safe cooked forward
uniform storage across placements, main and secondary views and active hook variants.
Keep it private to the cooked renderer. Leave shared camera and water inputs alone.
Respect C06 slot reuse and portable stage limits. Keep the unhooked source and cost,
material records, asset generation, depth, shadows and coverage unchanged. Time never
enters a pipeline key, reload request or per-instance update. WP6 runs this same prelude
on [VEGETATION WP12](../VEGETATION/DESIGN.md#batch-materials-wp12) solid and cutout
mesh batches including reduced meshes. Wind remains independent. Atlas impostors stay
outside that hook.

Document the helper and scroll in the public material hook docs with the existing
`SkyGame::with_tick_duration` and `with_meshes_and_material` launch. The default still
world stays at zero. `StillWorld::pause` holds the source tick. This route needs no
GAME-SDK clock API, PLATFORM-RUNTIME-WEB timer or CREATOR reload change. GAME-SDK's
separate rules clock can stand while engine ticks commit. Do not equate that pause
with stopping the sky world or promise support for a ticking host that hides its pause.

### Submitted scroll proof

Use a generated UV card beside a stationary reference, fixed camera, light, exposure,
wind and sampling. Keep the band away from cutout holes at the probes. On Mac Metal
and hardware Chrome WebGPU take T2 fixed submitted sequences through the normal hook
launch. At 10 ms per tick, ticks 100 and 200 put the band's leading edge at V ¼ and ½.
Check covered interior points on both sides of each change against the expected band
mask and the unchanged control. Hold at 100 over several later host times with actual
world pause and fresh draws, resume to 200, then replay from the same start with a
different draw schedule. Match the clock bits and stripe mask exactly per target at
equal endpoints. Record source ticks and submissions so a stale image cannot pass.
Compare equivalent UVs in reflections. Count publications, hook requests, shader and
pipeline creations after warmup. Pair capture-off frame times with recipe, extent,
load and upload bytes. Missing timing or a collapse fails the tripwire.

### Group 2 after a cooked draw (WP9)

WP5 (866d9617e) put the clock at `@group(2) @binding(12)` and moved every rigid material
group from the scene's material layout to `Target::rigid_material`, which has that extra
entry. A rigid cooked draw therefore leaves a group at index 2 that no pipeline on
`SceneSurface::pipeline_layout` accepts. `ContributionList::draw` records its entries into
one pass and rebinds nothing between them, so the next entry inherits that group. The water
example's `floating craft and buoys` pipeline (`examples/water/src/floating/draw.rs`) uses the
scene's pipeline layout and binds no group itself. After the cooked island it fails validation
("Assigned entry with binding 12 not found in expected bind group layout"), the frame's
commands are dropped, and `post_foams_downstream_and_a_float_reaches_the_sea` and
`lens_admission_gpu::river_skips_and_splits` read nothing: both passed on 49a8cb02a and fail
from 866d9617e on.

The seam does not promise that group: `SceneContribution::draw` gives groups 0, 1 and 3 as the
scene's, and `binding::scene_material_entries` lets a contribution extend group 2. So WP5 broke
no contract, and the water draw depended on state nothing guaranteed. A cooked scene whose last
draw was a volume, a foliage batch or an impostor already left a wider group there before WP5;
the island has none of those, which is why the tests passed. Cooked draw still repairs it,
because it is the entry that changes the pass's group 2 and one bind restores what later
entries had:

- **What holds.** When a cooked contribution has bound any group at index 2 while recording
  into a main forward, ambient-receiver or secondary view pass, it ends that recording with a
  group of that pass's scene material layout at index 2 (`SceneSurface::material_layout`, or
  the secondary view's `material_layout`). This covers rigid, skinned, volume, foliage and
  impostor draws on both cooked draw paths and the mesh stages. Shadow passes are unchanged:
  WP5 did not touch their layouts.
- **Cost.** At most one extra `set_bind_group` per such pass per frame. The group it binds is
  made when the generation's pipelines are prepared, never while recording a frame, and
  follows C06 like the other cooked groups. Its contents need only be valid for the layout:
  before WP5 the inherited group held the last rigid mesh's records and textures, and nothing
  that inherited it read them.
- **Unchanged.** The clock's value, binding, storage and every rule under
  [world time](#world-time-in-cooked-material-hooks), the hooked and unhooked sources, and
  WP6's reuse of the same prelude.
- **Out of bounds.** `examples/water` and `crates/thrum-water` are the owner's and are not
  edited, and the seam in `crates/thrum-render` keeps its wording: the change is in
  `crates/thrum-asset-gpu` alone.

The two water cases are the guard. They run in the hourly `gpu-tests` main check, and WP9.1
runs them by name. Whether the seam should promise group 2, or the water example should bind
its own, is for their owners; this design assumes neither.

### Hooked-variant compile check in the merge tier (WP13)

WP5 added `material::clock_tests::the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant`
in `crates/thrum-asset-gpu`. In `./dev check`, any test still running at 10 s of wall time on
the parallel pass is stopped and retried once, alone (`merge-rerun`), with a 30 s wall limit and
a 10 s user-plus-system processor-time bound per declared thread (`1` by default in
`.config/nextest.toml`, with `RAYON_NUM_THREADS=1`). At 536 distinct scene strings from
`thrum_render::composed_sources()`, the test parses and validates `536 × 2 (detail) × 2
(documented scroll and legacy hook) = 2,144` full WGSL modules through `naga` across
`std::thread::available_parallelism()` worker threads. Spawning every core hides >10 s of CPU
work under ~2–6 s of wall time when the Mac is quiet, so the parallel pass can wave it through;
whenever builder load pushes the parallel pass past 10 s of wall time, the serial retry sums
processor time across all worker threads (5.8 s wall time and 13.6 s processor time on
22 December 2026 at 07:00 CET; also failed at 05:58 CET) and refuses the merge regardless of
which branch is merging. Because `composed_sources()` grows multiplicatively as renderer
features land, an O(scenes) `naga` loop only worsens.

- **Measure before choosing the fix.** On the workspace test binary `./dev check` builds,
  measure wall and user-plus-system processor time (both as written and single-threaded with
  `RAYON_NUM_THREADS=1`), breaking down where the time goes (`thrum_render::composed_sources()`
  generation and deduplication, cooked/hooked string assembly, `naga` parsing, `naga`
  validation, and worker-thread overhead) and counting how many hook-bearing composed scene
  sources exist versus how many reach the compiler as distinct text or distinct seam structure
  for what this test proves. Retain the before/after breakdown in
  `.orchestrate/evidence/COOKED-DRAW/WP13/`.
- **What stays protected.** Keep both hooks as written: the live `cooked_simulation_seconds()`
  WGSL example extracted from `material.rs` module docs, and the legacy `cooked_surface` hook
  using the three-argument `CookedSurfacePoint(uv, world, normal)` constructor and omitting
  newer `CookedSurface` fields. Prove through `naga` parsing and validation that both compile
  across every hooked variant (`combine` for primary forward and secondary views, `detail` off
  and on, and both `cooked_vertex_source` branches). Account for every hook-bearing composed
  scene source (`SecondaryScene` and every primary `Scene*` forward source carrying
  `material_hook_point`), never an unverified sample such as the first few scenes: any reduction
  before `naga` validation must check every hook-bearing composed scene source for a single
  `material_hook_point`, a single `@group(2) @binding(12)` in its hooked output and absence of
  colliding declarations, and map every source onto a `naga`-validated equivalence class so a
  fault in any one composed scene variant still fails the test. Keep
  `the_unhooked_source_never_declares_or_reads_the_clock` and `draw::clock_tests::*` intact.
- **Single-thread merge budget and boundaries.** Run single-threaded (matching `./dev check`'s
  default 1-thread weight, with no undeclared worker pool) and finish in at most **3.0 s** of
  user-plus-system processor time in the workspace test binary `./dev check` runs—under a third
  of the 10 s merge-retry bound, leaving room for concurrent builder cache load and WP6. Keep
  the test an un-ignored `cpu` `workspace` case in `.config/device-tests.tsv`. Add no exemption,
  timeout override or thread weight in `.config/nextest.toml`, and move nothing to
  `.config/long-tests.txt`. Leave `crates/thrum-render` (including `composed_sources()`,
  `wgsl_records` and `wgsl_single_declaration`, which `TEST-SUPPORT` owns) untouched; confine
  code changes to `crates/thrum-asset-gpu` (and `scripts/cooked_material_time.py` if extended).
- **How WP6 stays within the budget.** Hooked solid and cutout `FoliageBatch` forward draws
  compile through `combine_foliage(scene, hook)` (one WGSL module for main and one per secondary
  view, shared by solid and cutout via `scene_alpha_cutoff`, with no `cooked_detail_*` variant).
  If WP6 adds foliage hooked variants to
  `the_documented_scroll_and_a_legacy_hook_compile_in_every_hooked_variant` (and unhooked
  foliage to the unhooked clock check), it validates `combine_foliage` over WP13's reduced
  scene-seam representatives rather than per composed scene string, keeping the single-thread
  processor time of the test at or below the same 3.0 s bound.

## Off-camera static meshes and single-level surfaces (WP8)

An ordinary static `MeshPlacement` outside the camera frustum, or a surface with a single
level in `CookedConfig::mesh_lods`, must cost zero main-view GPU draw or meshlet-cull work
while continuing to cast off-screen Sun shadows, appear in secondary mirror views, populate
ray-tracing instances and preserve C07 rigid motion history on frustum re-entry.

Three gaps in `crates/thrum-asset-gpu` caused off-camera static placements to draw every
frame:

1. `MeshLod::valid` (`src/lod.rs`) required `self.levels.len() > 1`, refusing single-level
   surfaces (`levels == vec![(index, 0.0)]`) with `PlacementFault::InvalidLevels`.
2. `CookedAssets::new` (`src/lib.rs`) rejected non-empty `mesh_lods` unless
   `config.draw_path == CookedDrawPath::Direct`, and `CookedPipelines::new` (`src/draw.rs`)
   disabled `secondary_cull` whenever `!config.mesh_lods.is_empty()`, forcing mixed scenes
   onto `Direct` even on Metal and Chrome adapters with `INDIRECT_EXECUTION`.
3. Every ungrouped rigid `BoundMesh` (`level == None`) initialized `visible: Cell::new(true)`
   at `bind` and never updated it per frame, so `draw_meshes` and `draw_ambient_receivers`
   encoded `draw_indexed(0..mesh.index_count, 0, 0..1)` (or indirect cull + `multi_draw`)
   for every off-screen static mesh in the resident publication.

### Mechanism

- **Single-level `MeshLod` and path selection.** Relax `MeshLod::valid` to accept one or
  more levels (`!self.levels.is_empty()`), keeping finest error `0.0`, strictly increasing
  finite errors across multi-level chains, finite ordered bounds `min <= max`, positive
  finite `pixel_error`, and rejection of foliage or duplicate placement indices. Allow
  non-empty `mesh_lods` on `CookedDrawPath::Auto`, `Indirect` and `Direct`, keeping
  `secondary_cull` active on `Indirect` for auxiliary placements (`SecondaryCull::admits`,
  per-mesh `secondary` bindings, `Bound::view_path` and `Pipelines::cull_views` filter to
  `mesh.auxiliary`, i.e. `level.is_none_or(|l| l == 0)`, matching `draw_view` so coarse
  `MeshLod` levels allocate and dispatch no secondary mirror cull work).
- **Per-placement world view bounds and unjittered frustum test.** At `bind`, derive each
  rigid `BoundMesh`'s world-space axis-aligned `view_bounds` from its cooked rest box
  (`mesh.caster_box`) and rigid `placed_model` transform, independently of
  `placement.casts_shadows` and `shadow.is_some()`. Each frame before `cull` and `history`,
  test both `MeshLod` boxes and ungrouped rigid `BoundMesh` boxes against one deterministic
  clip volume derived from `frame.unjittered_view_proj`, widening its four side planes
  `(1 + pad_x) w ± x >= 0` and `(1 + pad_y) w ± y >= 0` by a conservative sub-pixel Halton
  jitter margin (`1.0 / 160.0`, `1.0 / 90.0`, or `1.0 / render_extent` on smaller diagnostic
  targets) so jittered rasterization never clips a visible edge pixel and Halton phase cycling
  never toggles visibility on a stationary camera. Set `mesh.visible` to `false` whenever
  `index_count == 0` or `view_bounds` misses the frustum.
- **Zero main-view GPU work when culled.** When `!mesh.visible.get()`, skip the placement
  in `draw_meshes` (primary forward), `draw_ambient_receivers` (traced AO receiver pass) and
  `cull` (skipping both `write_buffer` on `cull_uniform` and `dispatch_workgroups` on the
  indirect path, and setting `Bound::culls` / `computes()` from whether any visible indirect
  mesh or active secondary indirect view remains). Derive `Bound::draw_counts`
  (`mesh_stage_draws`, `indexed_indirect_draws`, `indexed_direct_draws`) and
  `Bound::meshlets` (the denominator of `CookedStats.visible_meshlets`) dynamically from
  visible main-view meshes (`mesh.visible.get()`) by each visible mesh's actual draw path
  rather than static generation totals or `Direct`-only `MeshLod` counts, and report additive
  main-view counts on `CookedStats` (`submitted_rigid_meshes`, `culled_rigid_meshes` and
  `submitted_rigid_triangles` alongside `mesh_lods`) committed on `submitted()`.
- **Off-screen shadows, reflections, rays and C07 history.** `mesh.auxiliary` remains
  `level.is_none_or(|level| level == 0)`, independent of `mesh.visible`: Sun shadow cascades
  (`draw_casters`, `draw_view_shadow`), secondary mirror views (`draw_view`, `cull_views`)
  and `ray_instances` continue to include off-camera static placements and level-0 `MeshLod`
  variants unchanged. For C07 rigid motion (`cooked.wgsl`), an ordinary static placement or
  single-level `MeshLod` never changes topology while off-camera, and a multi-level `MeshLod`
  changes topology only when its selected level changes (`accepted_level == Some(level)` once
  `continued` is true and `!frame.history_reset`). Keep `history` valid whenever the same
  rigid mesh geometry existed in the previous submitted frame, avoiding instance-buffer writes
  on frustum entry or exit when topology did not swap and emitting exact C07 motion vectors on
  the first entering pixels.

### Cost and proof

Per-frame CPU visibility work is six dot-product plane checks per rigid placement (`O(P)`,
sub-microsecond for hundreds of placements), zero allocations and zero GPU readbacks. Prove
CPU validation, draw-path selection, jitter-margin invariance and C07 history rules in
`thrum-asset-gpu` under `./dev check`, extend an existing `cooked_view_gpu` Metal case
without raising the workspace device-test count, and prove a Thrum-owned cooked scene with
visible foreground meshes, off-camera shadow-casting and mirror-reflected static meshes (both
ordinary placements and single-level `MeshLod`s), a turn in place and unchanged-framing
control comparison showing fewer submitted main-view triangles with no lost casters, and
frustum-crossing pans on Mac Metal and hardware Chrome WebGPU across `Indirect` and `Direct`,
with T2 `fixed` and `realtime` captures and paired capture-off cost records.

## Sun shadow casters by pass (WP14)

Added 22 December 2026 from the [22 December review](../NORTH-STAR.md#where-the-additions-come-from), item 4. Every rigid caster is
drawn whole into every main Sun shadow pass, up to 20 of them, because `Pipelines::draw_shadow` gives rigid casters no volume.
Plants and skinned models are already tested against each pass, and so are rigid casters in secondary views.

- **What is culled.** Every rigid `MeshPlacement`: rocks, walls, logs and cooked ground tiles. A placement with `MeshLod` levels casts with its
  finest level alone, so that level is what a pass draws or leaves out.
- **Culling.** Each pass tests a caster's world bounds against its own fitted volume, on the processor, as secondary views do. The
  volume already reaches toward the Sun, because each cascade's depth is fitted to the bounds of every selected caster. That fit
  keeps using the bounds from before culling, so no matrix moves and a caster outside the view still darkens what is in it.
- **What it saves, and where.** The test rejects whole placements, so the gain is in scenes of many placements. River Bend is the one the
  release needs: 345 rigid placements, its ground among them in 16 m plates. The
  [forest walk and the valley route](../BENCHMARKS/DESIGN.md#6-two-versions-in-turns-wp9) each have one ground mesh under the eye that reaches
  every pass, so expect no saving there, only that neither becomes slower. The review's figure for the valley,
  6 to 7% of the triangles needed, was counted triangle by triangle and needs meshlets culled by pass, which is later work.
- **Trial.** Before the change, count on River Bend's own walk: the 32 seconds that `grove.mjs native river-bend film --duration 32` plays with
  `replay/sunset.json` in golden light. The answer is no if the test would reject less than a tenth of all the triangles
  the Sun passes draw over the walk, plants included. By
  [ruling 6](../ARCHITECTURE.md#rulings-for-the-first-release) a no is a pass: `main` stays as it was and the work package ends. The planner's
  [rough count](../../../.orchestrate/evidence/COOKED-DRAW/WP14/planner-count.md) on that walk rejects about a third, so a yes is likely. It refitted the volumes
  outside the engine and estimated the plants, so it does not replace the trial.
- **How River Bend is run.** From a scratch copy in `tmp/` built on the engine under test, as
  [BENCHMARKS WP10](../BENCHMARKS/DESIGN.md#7-the-release-scenes-on-a-quiet-mac-wp10) will. The project's tools take the engine from a local checkout, so the same copy
  builds with and without the culling. The copy adds the count and WP9's exchange, and otherwise changes only what the engine's
  calls require. Nothing in the valley project changes.
- **Every layer is still drawn.** [Ruling 2](../ARCHITECTURE.md#rulings-for-the-first-release) allows skipping a layer that no receiver reads, and this work
  package doesn't take it up. With a view volume, air samples the near cascades from the eye outwards whatever surfaces are near, and River Bend has that air.
  No contribution reports its receivers to the processor either. So `ATMOSPHERE`'s cascades and
  `crates/thrum-render`'s drawing stay as they are.
- **Proof.** The picture is compared where cooked placements are drawn, in `thrum-asset-gpu`, because `thrum-render` may not depend on it
  and could only draw a stand-in. The new Metal case runs only with the `draw-probe` feature, so the
  workspace device-test count doesn't rise. One pose has the refracted Sun view on, because rigid casters are drawn into it by the same call and
  River Bend has water. If reading a Sun layer's depth needs help from `thrum-render`, that help is compiled only for tests.
- **Rejected:** a GPU culling pass for each shadow layer. The lists are short, and processor tests need no new buffers.

## Material occlusion on cooked surfaces (CREATOR WP7 seam)

Under [the module-list seam ruling](../ARCHITECTURE.md#free-exploration-culling-skygame-contact-light-canopy-shadow-continuity-and-medium-rock-contact),
[`CREATOR` WP7](../CREATOR/DESIGN.md#ambient-and-material-occlusion-on-skygame-wp7) (serialized
after WP8) extends `MeshPlacement` additively with `.occlusion(factor: f32)` (default `1.0`,
validated finite in `0.0..=1.0`, written to `MaterialRecord.surface[0]`) and
`.occlusion_texture(name)` (an optional cooked linear 2D mipmapped texture resolved through
WP2's detail-texture loader, including an ordinary greyscale `*.linear.png` ambient-occlusion
map whose channels expand to `R = G = B = ao`, bound to `@group(2) @binding(3)` `orm_textures`
for rigid placements, `SkinnedPlacement`s via `ResidentSkin` / `Pipelines::bind_skins` and
`FoliageBatch`es, deduplicated and included in `PlacementProducts` and
WP7's `DrawResidency.sampled_textures`). When `occlusion_texture` is present on a placement,
`material_record` sets bit 0 of `MaterialRecord.flags[0]` (`(material.flags.x & 1u) != 0u`,
marking an occlusion-only `orm_textures` binding where only `orm.r` carries occlusion; `0` when
absent), which [`ATMOSPHERE`'s forward light step](../ATMOSPHERE/DESIGN.md#cooked-surface-material-occlusion-seam)
(`material_lighting.wgsl` and `wetness.rs`) uses to replace `orm.gb` with `vec2(1.0)` so
`roughness` (`material.surface.y`), `metalness` (`material.surface.z`), direct Sun and local
lights stay untouched under C08 across dry, wet, secondary, ambient-receiver, hooked, skinned and
`FoliageBatch` draws. WP7 also adds `occlusion: f32` to `CookedSurface` in `src/material.wgsl`
(initialized from `record.surface.x`, finite-checked and clamped to `0.0..=1.0` into
`result.surface.x` while keeping `record.flags` intact), preserving all existing
`CookedMaterial` struct literals and legacy `cooked_surface` hooks.

## Transmission on cooked surfaces (LIGHTING WP3 seam)

Added 20 December 2026. Under [ruling 4 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14),
`LIGHTING` WP3 carries [the thin translucent closure](../LIGHTING/DESIGN.md#the-thin-translucent-closure-wp3)'s
two values through the cooked material by the route material occlusion took: a placement's transmission amount
and colour, and `transmission: vec4<f32>` on `CookedSurface` (colour, then amount) for a `cooked_surface` hook
to set. Both default to none, every existing `CookedMaterial` literal and hook keeps compiling and draws the
bytes it drew, and a cooked scene with no transmission composes no closure text; preparing a `cooked_surface`
hook that writes `transmission` selects the closure even when the placement's authored transmission is zero, and
material batching keys (including far-tier skinning) compare transmission amount and colour alongside occlusion.
`SkinnedPlacement` and `FoliageBatch` draws carry the values as they carry occlusion. This module's work
packages WP6 and WP4 do not change. The plant families take the closure in a `VEGETATION` work package a later
planner writes.

## Submitted placements (WP10)

Track 15 D2 follows [T2-CAPTURE WP6](../T2-CAPTURE/DESIGN.md#submitted-depth-and-identity-wp6) and needs neither
CONTENT-LOOP WP23 nor WP4, so it runs ahead of WP4 across Mac Metal (`AppleTile` and `Portable`, on `Indirect`,
`Direct` and `MeshStages` when enabled) and hardware Chrome WebGPU (`Portable`, on `Indirect` and `Direct`) over
the full supported `MeshPlacement` transform range (`1e-4..=1e4` uniform scale, `1e6` m world extent) and single-
or multi-level `MeshLod` surfaces. Until WP10, cooked opaque draws keep their three-target pipelines and report
identity unavailable by default under [APPLE-TILE WP20](../APPLE-TILE/DESIGN.md#winning-depth-and-identity-wp20).

**Four-target continuation and portable primitive codes.** `CookedAssets` opts into
`SceneContribution::supports_forward_identity` and prepares four-target (`Rgba16Float`, `Rg16Float`, `R8Unorm`,
`R32Uint`) variants whenever `SceneSurface::forward_identity` is present. Ordinary scenes and unselected frames in
an armed generation continue to run `draw` with zero extra attachments, copies, stamps or table allocations. On an
admitted identity frame, `draw_with_identity` executes once in place of `draw`, keeping `Direct`, `Indirect` and
`MeshStages` draw order, `@builtin(sample_mask)` `0xffffffffu` coverage, cutout `discard` and WP9's scene-group
restoration at index 2:

- **Attributed rigid placements** (`MeshPlacement`s, including optional alpha-cutout placements, and selected
  `MeshLod` levels and stitches) request one contiguous range of `triangle_count` nonzero codes per visible
  main-view placement in draw order (`collect_forward_identity_demands`) and consume the matching disjoint
  `ForwardIdentityGrant` slice (`apply_forward_identity_grants`, cleared on refusal, ordinary draw or discard).
  Because portable WebGPU offers no `@builtin(primitive_index)` and WP20 forbids a device feature upgrade, the
  `Direct` and `Indirect` identity variants pull vertex indices, positions and attributes from the resident
  meshlet-ordered buffers in a non-indexed vertex entry (`primitive_index = corner_vertex / 3`, converting kept
  meshlet ranges `(first_index, index_count)` into indirect `(vertex_count, instance_count, first_vertex, 0)`
  commands on `Indirect` with zero duplicated geometry buffers), while `MeshStages` adds the meshlet's triangle
  offset (`meshlet.triangle_offset / 3 + local_triangle`). Surviving opaque fragments write `base_code +
  primitive_index` to `@location(3)` alongside identical lit colour, motion and reactive outputs.
- **Other depth-writing cooked families** (`FoliageBatch` until [VEGETATION WP22](../VEGETATION/DESIGN.md#pinning-a-windblown-plant-wp22),
  `CrownImpostorBatch` and `SkinnedPlacement`) run four-target variants with their exact deformation, tier
  dissolve and alpha-cutout `discard`, masking surviving opaque fragments at `@location(3)` with `0u` (`occupied
  depth + code 0 = unavailable`) so no background placement code leaks through a nearer opaque winner while rear
  rigid primitives win with their own depth and code through cutout holes.
- **Blended volumes** (`VolumePlacement`) keep depth writes off and set `@location(3)` `ColorWrites::empty()`,
  preserving the underlying opaque winner's depth and code.

**Immutable per-submission table versus winning-sample normal.** On `submitted`, `CookedAssets` freezes a bounded
table keyed by `(session, device_generation, submission, view, drawn_publication)` (pairing `head.generation` and
`head.manifest` from CONTENT-LOOP WP6), storing `O(P)` placement code ranges and retaining the submitted
`ResidentSet` and its zero-copy `MeshProduct` views through retirement and generation eviction without reading
newer state at completion. Any lookup with a mismatched session, device generation, submission, view or
publication — including the next submission after two placements swap draw slots or a generation is evicted — is
refused:

- **By compact code alone**, the frozen table resolves the stable primitive record: authored placement identity
  (an optional stable author key/ID on `MeshPlacement`, kept distinct from transient draw-slot order) and placed
  rigid transform; optional authored `source_hash` (`None` when not supplied, leaving `thrum-asset`'s cooked
  manifest bytes untouched) plus resolved `PlacementProducts` (`mesh`, `base_colour`, `detail_normal`,
  `occlusion_texture`) and `manifest_hash`; logical mesh name, `triangle_index` and owning `meshlet_index`;
  representation (`RigidPlacement` or `MeshLod` surface/level/stitch and active draw path), effective tier or
  fallback (`MeshLod` level and `pixel_error`, texture profile and any `draw_fallback` reason); and the bound
  surface descriptor (factors, occlusion, transmission, detail-normal scale/strength, active `MaterialHook`
  identity, and any WP4 surface reference once bound).
- **For a winning sample**, pairing a pixel's `(code, depth)` with that submission's recorded viewport, render
  scale, jitter and jittered inverse view-projection resolves the world hit point, triangle barycentrics and the
  sample's **final world normal** (interpolated across the placed triangle's vertex normals, oriented for
  two-sided facing and perturbed by WP2's slope-projected detail normal at the sample's projected footprint when
  detail is enabled on readable texels, reporting an explicit unperturbed-normal note if a compressed GPU-only
  detail map has no CPU companion). Two pixels on one normal-mapped or smoothly shaded triangle therefore share
  one compact primitive code while resolving their distinct sample normals.

**Shared geometry allocations and per-submission culling decisions.** Follow the
[observation rules](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages). Each submitted observation
enumerates live cooked geometry allocations deduplicated once by underlying `GpuMesh` allocation identity across
placements and across main, Sun-caster and secondary mirror views (`allocation_key`, `product` hash, owner and
buffer byte breakdown for [CONTENT-LOOP WP32](../CONTENT-LOOP/PLAN.md#wp32-a-game-reports-each-live-allocation-once-by-product-and-owner-through-staging-and-eviction)),
keeping WP7's `sampled_textures` separate so two placements of one mesh count its geometry bytes once while two
distinct equal-sized mesh products count twice. Independently of image capture, freeze per-view rigid-placement
CPU decisions (`candidates = kept + rejected`; placements rejected on the CPU contribute zero candidates to a
later meshlet test) and GPU meshlet decisions for [CULLING WP5](../CULLING/DESIGN.md#decisions-by-kind-wp5):
mark `Direct` bypassed (`Inapplicable`), report `0 / 0 / 0` when zero CPU-kept placements remain, and on
`Indirect` (and culled `MeshStages`) copy each view's visible-meshlet counter into a bounded non-blocking
readback ring joined strictly by the same five-part submission key (`kept = visible`, `rejected = candidates -
visible`), reporting explicit `Exhausted`, `MapFailed` or `DeviceLost` reasons without stalling a frame.
Requesting counts or allocations alone never triggers four-target identity rendering or image readbacks.

## Editing a layered material (WP11)

Track 15 M1 follows WP4 (and transitively CONTENT-LOOP WP23), WP5 and [GAME-SDK WP76](../GAME-SDK/DESIGN.md#inspect-replay-and-change-an-external-scene)
on Mac Metal and hardware Chrome WebGPU across `Indirect` and `Direct`, adding no new public `thrum` SDK
spellings ([track 15 interface rule](../ARCHITECTURE.md#left-for-a-later-planner-track-15)). Before freezing the
`thrum-asset-gpu` layered-material interface, try typed parameter schemas and per-placement overrides in two
independent generated scenes: (1) two side-by-side placements sharing one C05 layered rock/masonry base where one
placement edits weathering, a localized masked scuff decal and wetness while its neighbour keeps the base, and
(2) a multi-surface coated/grained sample scene exercising directional surface inputs and WP5's
`cooked_simulation_seconds()` of the shape LIGHTING WP15–WP17 consume.

**Ordered procedural stack and C08 handoff.** A material stack declares an ordered bottom-to-top list of named
layers over a typed parameter schema (validated finite `f32` scalars within declared `[min, max]` bounds, linear
RGB/RGBA colours and `vec2`–`vec4` vectors, booleans/selectors and optional cooked 2D mask textures resolved from
the resident publication) together with sparse per-placement instance overrides that inherit authored defaults
wherever unset. On a placement binding a stack, evaluation runs inside the portable 16-sampled-texture stage
budget (Ground weather included) in strict order:

1. Evaluate WP4's base layered surface (`cooked_surface` factor hook when present, then `terrain_surface` with
   WP4's cached `terrain_layer` samples and explicit unwrapped world gradients captured before divergence).
2. Apply enabled stack layers bottom-to-top using the stack's authored values merged with that placement's
   instance override record:
   - **Weathering**: upward-slope and exposure-weighted diffuse shift/desaturation, roughness shift and relief
     modulation controlled by typed coverage weight, slope threshold/contrast and tint.
   - **Masked scuff decal**: oriented local box/planar projection sampling a bound linear mask texture (with
     smooth grazing-angle and border falloff) to blend scuff colour, roughness and normal perturbation inside the
     mask while leaving uncovered pixels bit-for-bit at the underlying layer state.
   - **Material wetness**: typed scalar `wetness` in `0.0..=1.0` (a pure material parameter needing no water
     simulation or bake) that darkens porous dielectric albedo, lowers roughness toward a smooth water-film floor
     and calms micro-relief normals.
3. Combine authored material wetness with the scene's live `PreparedWetness` field **at most once** before C08
   (taking their single combined wet response rather than darkening porosity or smoothing roughness twice), clamp
   non-finite hook outputs safely, and hand the resulting surface — plus typed closure slots defaulting to zero
   for LIGHTING WP15–WP17 — to the shared C08 light step.

Placements and scenes with no material stack compile the exact unstacked shader source, allocate zero stack
buffers or pipeline variants and pay zero per-frame stack work.

**Off-draw-path preparation, atomic revision swap and undo.** Every stack edit validates and prepares outside
frame recording:

- **Sharing and cost account.** Two placements sharing a base layered surface share its base and mask textures
  (counted once by `wgpu::Texture` identity in WP7's `DrawResidency.sampled_textures`) and share one compiled
  stack pipeline when one placement edits typed parameters or instance overrides. Parameter-only and override
  edits stage only the changed uniform/storage bytes (`changed_bytes`, `compiled_variants == 0`), while edits
  that alter WGSL layer hook code or stack structure compile asynchronously through the single compile owner
  (reusing unchanged textures and cached variants) and promote on the first submitted mesh draw (WP3).
- **Atomic frame-boundary publication and refusal.** A validated revision becomes active only at a frame boundary
  (`encode_upload`) and commits on `submitted`; a discarded encoding commits nothing. An unknown parameter key,
  wrong value type, non-finite or out-of-range number, missing texture product, invalid placement target or
  rejected WGSL hook returns a typed error / `MaterialDiagnostic` naming the layer, parameter or hook location and
  cause, publishes no partial layer state and leaves the last valid appearance and undo history untouched.
- **Undo and submitted-layer inspection.** Accepted complete revisions are retained in a bounded undo ring
  (keeping validated parameter snapshots and live-generation pipeline handles); `undo` restores the prior
  accepted revision atomically at the next frame boundary (`compiled_variants == 0` on the same device
  generation). Each committed submission records `revision`, `changed_bytes`, `compiled_variants` and an
  immutable per-placement **submitted layer snapshot** (ordered active layers, effective typed values after
  override inheritance, bound mask product hashes and pre-C08 surface values) so tests and agents verify the
  submitted layers alongside normal- and grazing-angle T2 `fixed` captures and capture-off cost tripwires.

## Face details (WP12)

Track 15 F5 takes ANIMATION WP15's evaluated shape weights and deformed normals in the same frame.
Sample optional wrinkle maps by those weights per actor and use the current view and light query
for the eye reflection. Keep textures shared and update only changed actor values. Alternate blinks
on two generated heads sharing a material, turn the camera, seek backward and return to neutral.
Inspect the reflection moving with the view, creases relaxing and the untouched face staying still.
With companions absent, report the missing detail and retain the base GLB appearance and cost.
No external character tool, extra pose writer or lighting bake.
