# RAY-TRACING log

- 2026-11-17 Owner: "Just do ray tracing and mesh shaders on mac, let's leave PC for now."
- 2026-11-17 Planned from the lead's task, quoted in [the design](DESIGN.md#the-request). Six milestones: the
  structure for entities, the whole valley with edits, hard shadows from the Sun and lamps, soft Sun shadows,
  ambient occlusion, and the paired record with promotion, which waits for `SHOWCASE` M8. Reflections by ray
  and global illumination are left for a later plan. [The planning probe](../../../.orchestrate/evidence/RAY-TRACING/planning-probe/README.md)
  showed that wgpu 30.0.1 traces correctly on this Mac from compute and fragment stages. The design review is
  owed.

- 2026-11-17 Human: "Ok let's lower the bar." The most plausible result as fast as possible, not physical accuracy; references become
  diagnostics. Plan: dropped M4.1 and M5.1, which held the soft-shadow and occlusion estimators to reference fractions; their look
  is judged by inspection. The ray oracle of M1 to M3 stays, because whether a ray is blocked is a fact about geometry. Five cost
  records pass on their check alone.
- 2026-11-18 [The design review](../../../.orchestrate/evidence/RAY-TRACING/design-review.md) asked for changes: seven Must Fix,
  resolved in the design and items. (1) Promotion needs cost no higher and a gain, beside portable runs, a
  difference image and a ten-minute run (M6.1 to M6.5). (2) The window asks for `ray-query` only in a qualified
  configuration, and the portable recipe refuses ray effects (M3.6, M6.4). (3) A centre ray traced each frame
  overrides a settled history, and a soft edge's latency is a stated settle length (M4.4, M4.7, M5.5).
- 2026-11-18 The same review, continued. (4) A ray's origin is lifted 8 float steps, not 256, after
  [a second probe](../../../.orchestrate/evidence/RAY-TRACING/planning-probe/OFFSET.md) (M3.1). (5) Membership is the scene's,
  before any culling (M2.2, M2.4, M3.4). (6) Ray demand is the scene's and reaches the arena and cooked
  residency before allocation (M1.5, M2.6). (7) Pipeline creation is counted for each generation (M3.7). The
  suggestion was taken: M1.6 records a still scene and every entity moving beside the 1,500 movers. Items were
  renumbered. The design review is owed.
- 2026-11-18 Human, 17 November: "Ok let's lower the bar." Applied in full. The CPU ray reference no longer
  decides any item (old M1.2, M1.3, M2.1, M2.3, M3.1, M3.4). Tests aim rays whose answer is plain from how the
  scene was built and compare what the structure holds with the scene's records; the valley's structure is
  inspected in a traced view (M2.1). A builder may still write the reference as a diagnostic.
- 2026-11-18 The design review at `eaf682210eab` asked for changes: six Must Fix, no Suggestion. Lead: "the
  traced path is an explicit, recorded opt-in for this Mac, judged by eye against the inspection list, with a
  paired whole-frame timing kept as a tripwire, and a plain fallback to the portable path when its feature is
  missing. Drop adapter-keyed automatic promotion and recipe-difference crediting."
- 2026-11-18 Findings 1, 2, 5 and 6, resolved by that rule. No `Auto`, no qualified list, no host-added
  feature, no gain list and no comparison with the portable recipe. A ray request that cannot be met, or
  whose scene fails to prepare, falls back to the map frame and reports why (M3.6, M5.6). A launch gives a
  name as required or preferred, and a preferred one is retried once without it (M1.1, M6.2). M6 is now
  this Mac's opt-in record: the final-build inspection and a Maps-against-Traced pair on one recipe, with the
  whole frame measured as a GPU span through the output's consumer (M6.1 to M6.3). Old M6.2, M6.3 and M6.5
  are gone and M6 was renumbered.
- 2026-11-18 Finding 3, on its merits: the one-frame remnant of a soft edge a shadow has left is stated as a
  limit, not hidden. The history's settled state is its value (0 or 1), the pass settles a texel whose
  neighbourhood agrees, and M4.4 inspects a caster that outruns its own edge (M4.4, M4.7). More inline rays
  are the named candidate if the remnant reads as a second edge. Finding 4, on its merits: an instance's
  shadow bit is a fact about the thing and never follows Sun maps, so a lamp-only room is shadowed with Sun
  shadows off, for entities and cooked placements (M2.4, M3.4, M3.8). M3.12 was split from M3.6. The design
  review is owed.
- 2026-11-18 The design review at `66c37436f35a` asked for changes: two Must Fix, one Suggestion. (1) The
  opt-in could not reach tracing by itself, because nothing chose its recipe. The valley's selection now
  prefers Apple tile where the device enabled `ray-query`, under ruling 12, which M6 builds if `MESH-SHADING`
  M3 has not. A named recipe resolves as today, and portable draws maps and says why (M6.2). (2) M6 never
  judged the frame the launch line produces. New M6.3 inspects the opt-in as launched; the combined
  inspection is M6.4 and is labelled by its settings; the attended run covers both (M6.5). M6 renumbered.
- 2026-11-18 The same review's Suggestion was taken: each run of the pair keeps its resolved recipe, Sun
  method and cooked draw path, and the `Maps` arm names Apple tile (M6.1). Also brought into step with
  ruling 7 as `MESH-SHADING`'s third review left it: the GPU figure is the timed-pass span, with the queued
  transfers outside it disclosed (M3.10, M4.9, M5.7, M6.1). The design review is owed.
- 2026-11-18 Built the named device request and scene-owned entity structure. Mesh structures share arena
  geometry and the scene build follows the accepted draw rows at the frame's alpha. Verified M1.1–M1.6
  on Apple tile Metal at `e0fb4a93a`, with an exact no-demand comparison to the pre-change renderer.
  The contended field-count CPU rebuild was 9.804 ms median, with finish and submit the larger share.
  [Proofs and tripwire investigation](../../../.orchestrate/evidence/RAY-TRACING/M1/README.md).
- 2026-11-18 Routed the shared native test gate through registry admission, resolved ray demand before
  resource creation, and restored the sky kit's public error variants. Verified the portable fallback and
  the shared gate's ordinary and named requests on Metal, and compiled the sky kit's exhaustive match.
  [Review fix evidence](../../../.orchestrate/evidence/RAY-TRACING/M1/README.md#review-fixes).
- 2026-11-18 Cooked residency now builds mesh structures from its draw buffers and contributes every
  placement using the raster publication's transform and switch. Verified sampled rays and raster bytes
  across placement and entity edits, discard, refusal and device replacement on Apple tile Metal.
  Inspected four T2 fixed valley pairs and native-size contact crops. The two contended timing runs found
  a cold terrain-build outlier and an estimated 0.737–0.905 ms added GPU cost for the edit.
  [M2 evidence](../../../.orchestrate/evidence/RAY-TRACING/M2/README.md).
- 2026-11-18 Routed the opt-in M2 timing probe's two pipelines through the prepared scene's device
  generation. The probe installation is recorded as a creation transition.
- 2026-11-18 Completed arena builds during startup and device preparation, carried them across
  same-device visual replacement, and gated initial cooked publication on completed mesh builds.
  Verified both Metal generations, the edit builds, and the traced view's instance colors and distance
  cue. [Review fix evidence](../../../.orchestrate/evidence/RAY-TRACING/M2/README.md).
- 2026-11-19 Added opt-in hard Sun and lamp shadows with prepared fallback and map-only secondary views.
  The Metal fixtures verified receiving-surface hits, cooked casters, no-Sun parity, air-shadow bytes, and
  day, night and capture preparation on two device generations. Inspected the fixed route and three movers
  at elapsed speed, and kept the night lamp contact crops. The contended repeat showed higher traced frame
  CPU time and timed-pass span, with both cascade passes absent. [M3 evidence](../../../.orchestrate/evidence/RAY-TRACING/M3/README.md).
- 2026-11-19 Corrected broad self-shadow facets on coarse rounded receivers, the mirrored lamp receiver
  and native traced-pipeline fallback. Metal hit IDs identified the three angular balloon patches as shadows
  from other balloons beyond 600 m. Recaptured the fixed Sun route, four-lamp stop and realtime movers on
  Metal. The lamp fixture excludes its wall from the camera and all three Sun volumes at both poses.
  [Review fix evidence](../../../.orchestrate/evidence/RAY-TRACING/M3/review-fixes.md).
- 2026-11-19 The design review at `77453aab4883` asked for changes: two Must Fix, one Suggestion. (1) M3's
  facet correction skipped nearby hits on the receiving instance by facing, which erased a sheet joined into
  the same mesh. It is now one excused passage: a ray in the terminator band starts inside its triangle, may
  cross its own instance's far face once within the reach the vertex normals give, and is then an ordinary
  ray (new M3.13). (2) The visibility pass applies the same rule from what a ray reports, bounded by a dive
  limit, and a fragment whose passage is refused shows its centre ray (M4.7 rewritten, new M4.11).
- 2026-11-19 The same review. [A third probe](../../../.orchestrate/evidence/RAY-TRACING/planning-probe/PATCH.md)
  checked the rule on three bodies. The Suggestion was taken: an inconclusive pair is reported as runs that
  could not tell the methods apart (M6.1). M1 and M2 shrank to their headings. The design review is owed.
- 2026-11-19 The design review at `cb6efe8a9c80` asked for changes: one Must Fix, no Suggestion. The
  visibility pass excused a dipped ray's first crossing of its own instance at any distance, so past an
  open rim it excused the back of a panel joined into the same mesh metres away, and the panel's soft edge
  went hard. The pass now records such a ray both ways, `passed` and `stopped`, and the fragment reads the
  one its own centre ray's passage bears out: a refused passage reads `stopped` and no longer discards the
  history. A fragment whose plane the disc straddles takes the passage too. A fourth forward target that
  would hand the pass the reach was weighed again and left out: `SceneSurface` gives every contribution
  three colour formats. M4.7 and M4.11 are rewritten, and M4.9 records the history's bytes.
- 2026-11-19 The same review. [A fourth probe](../../../.orchestrate/evidence/RAY-TRACING/planning-probe/SOFT.md)
  ran the review's case: 540 and 480 of 1,024 disc rays blocked in all four arrangements, where the
  reviewed rule blocked none at the open rim under the joined panel. This was the second design review in
  a row to ask for changes, so the script approves this revision without another.
- 2026-11-19 Replaced the Sun's terminator filter with one bounded crossing. Metal forward shading kept
  the band lit beside a sheet and shadowed it behind a joined or separate sheet of either winding.
  A real cooked pipeline fault on device replacement retried with Maps and retained the cooked scene.
  Inspected the fixed valley route, four night lamps and three movers. Recorded the timing under load.
  [M3 Metal evidence](../../../.orchestrate/evidence/RAY-TRACING/M3/passage.md).
- 2026-11-20 Initial attachment, visual publication and device replacement now share the cooked
  trace preparation fallback. On Metal, a real invalid pipeline at each phase resolved the Sun
  to Maps and disabled lamp shadows with `PreparationFailed`. Each complete cooked scene matched
  its no-request control byte for byte. [Metal proof](../../../.orchestrate/evidence/RAY-TRACING/M3/passage.md#preparation-fallback).
- 2026-11-20 Updated the terminator fixture for the shared Metal admission helper. With Metal required,
  the clear receiver and all eight sheet cases passed. [Metal proof](../../../.orchestrate/evidence/RAY-TRACING/M3/passage.md#one-crossing).
- 2026-11-20 Cooked pipeline preparation now validates before replacing live bindings. A same-device
  retry with Maps reuses the resident draw buffers and retires the ray structures. On Metal, the first
  submitted fallback image matched the no-request control with zero upload bytes for a receiver that
  initially required more than one upload budget. [Metal proof](../../../.orchestrate/evidence/RAY-TRACING/M3/passage.md#resident-cooked-fallback).
- 2026-11-23 M3 diagnosis. The reviews followed failures from native pipeline error handling through device
  replacement and attachment to the first submitted frame after a visual change. Per-member validation
  still let an early member evict its Maps residency before a later member failed. M3 now requires one
  commit for the scene and the whole list, so Maps retries from the original accepted state. M3.6 checks
  selection and primary pipeline fallback. M3.14 checks the shared boundary on the CPU and M3.15 compares
  the first submitted bytes and residency on Metal in a small, bounded-upload fixture.
  [Final review and previous finding](../../../.orchestrate/evidence/RAY-TRACING/M3-review.md).
- 2026-11-23 M3 design review. Existing contributions keep their Maps hooks and admit tracing only through
  optional candidate preparation. The boundary includes host construction and stages coupled resize before
  publication. M3.14 and M3.15 remain small merge guards, and M3.16 waits for the registered `long-tests`
  result on main. [Design review](../../../.orchestrate/evidence/RAY-TRACING/design-review.md).
- 2026-11-23 Final design review of `3ce33cc0c`. RAY-TRACING M5 owns candidate preparation for the valley's
  cloud provider. M5.3 now verifies traced ambient occlusion at a prop's base with the production cloud sky
  active under CLOUDS M7's overcast preset. [Design review](../../../.orchestrate/evidence/RAY-TRACING/design-review.md).
- 2026-11-23 Scene preparation now stages the whole contribution list before publication. The CPU guard
  verified admission, ordered commit and rollback. On Apple M3 Max Metal the first same-device fallback
  submission matched the no-request control with its original cooked generation and zero copied bytes.
  Repeated the fixed and realtime route, hard-shadow fixtures and timing. The timing repeat confirmed
  increased forward cost with tracing. Main's workspace check failed independently of this branch.
  M3.11 and M3.16 remain open for the registered checks after integration.
  [Verification and captures](../../../.orchestrate/evidence/RAY-TRACING/M3/transaction/README.md).
- 2026-11-23 The scene preparation checkpoint merged at `f8f2250a5` with the typed renderer errors
  from REVIEW-RENDER M4. The merge gate passed. On the merged Metal build I inspected 44 fixed frames
  and three sets of six consecutive realtime shadow frames. The realtime run retained 1,472
  submissions with zero capture omissions.
  [Merged Metal inspection](../../../.orchestrate/evidence/RAY-TRACING/M3/transaction/merged/README.md).
- 2026-11-23 The registered exact-image check failed at `portable-sdr-approach` on `8eb94b243300` with
  M3 included. The bisect reproduced the same failure on earlier main revision `65e73b3aebc2`.
  M3.11 remains open pending a passing registered run.
  [Main failure](../../../.orchestrate/evidence/RAY-TRACING/M3/transaction/checks/exact-images-merged-failure.json) ·
  [Pre-M3 bisect failure](../../../.orchestrate/evidence/RAY-TRACING/M3/transaction/checks/exact-images-pre-M3-bisect-failure.json).
- 2026-11-23 The first M3-covered long-test run found two ray-membership fixtures using legacy
  attachment and found that same-device attachment replaced the opted-in ray-build observer.
  The fixtures now stage their geometry through the public contribution candidate API. The
  renderer carries the observer with the same-device mesh snapshot, and a replacement device
  prepares its own snapshot. [Focused Metal proof](../../../.orchestrate/evidence/RAY-TRACING/M3/transaction/checks/long-regressions-metal.log).
- 2026-11-23 The registered `exact-images` run passed on `7c0238bf0184` with M3 and the approved
  APPLE-PRESENTATION M14 refresh included. The verifier matched both Metal matrices and all four
  Chrome sets. [M3.11 coverage](../../../.orchestrate/evidence/RAY-TRACING/M3/transaction/checks/M3.11-coverage.log) ·
  [Verifier record](../../../.orchestrate/evidence/RAY-TRACING/M3/transaction/checks/exact-images-main-verifier.json).
- 2026-11-24 The registered `long-tests` run passed on main at `d10ed33175dd`. Apple M3 Max Metal
  passed ray selection, ray membership, the cooked lifecycle and the Attachment, Device and Visual
  cooked fallback cases. The milestone command passed all 14 checks.
  [M3.16 proof](../../../.orchestrate/evidence/RAY-TRACING/M3/transaction/checks/M3.16-registered-proof.md).
- 2026-11-24 Widened the positive terminator gap allowance by 21 on the traced Sun path. The
  fixed Metal route shows the noon rock's lit shoulder with its narrow crease preserved. The
  sheet guards pass. The CPU guard uses the production publication step, including stale-epoch
  refusal. Dropping the prepared contribution there now fails both publication tests.
  [Sun inspection](../../../.orchestrate/evidence/RAY-TRACING/M3/reopened/sun-stills.md) ·
  [Publication proof](../../../.orchestrate/evidence/RAY-TRACING/M3/reopened/publication.md).
- 2026-11-24 M3.13 now tests sheets at 0.25 m and 3.0 m from the receiver, both beyond the
  prism's far face. Apple M3 Max Metal verified occlusion for both windings and both mesh
  arrangements, with the adjacent point lit. Removing the far face in two controls verified that the distances straddle
  the forward shader's passage reach. [Metal readbacks](../../../.orchestrate/evidence/RAY-TRACING/M3/terminator/README.md).

- 2026-11-24 WP4 builder checkpoint. Added opt-in disc rays, two visibility values and submitted soft history.
  The Metal guards checked planted depths and values, camera cut, target and device replacement, and hard-frame
  parity across the live toggle. Proposed design note for review. Metal's reconstructed distant terrain needed a
  short local alignment query before the original lift. The larger-lift diagnostic removed the same patches but
  also altered the close geometry, so the implementation retains the shared shadow lift.
  [History guards](../../../.orchestrate/evidence/RAY-TRACING/WP4/history.md).
- 2026-11-24 WP4 refinement. Moved consensus from tile-aligned ranges to a sliding 17 by 17 neighbourhood
  after the fast caster revealed stepped edges. A new sample that contradicts settled history starts a fresh
  accumulation in the mixed region. The open-rim fixture exposed an excessive far-face reach at grazing
  angles. The soft forward operation also bounds that reach by the scale implied by the difference between
  adjacent shading normals. The hard penumbra-off operation retains its original reach.
- 2026-11-24 WP4 fast-caster refinement. The low moving cube exposed a striped remnant in the previous
  frame's fractional visibility. The design's rim-ray option rechecks those fractions against the current
  disc and restores the centre value where the rays agree. It starts at four rays and preserves disputed
  history values rounded to an endpoint, as WP4.7 requires.
- 2026-11-24 WP4 builder verification. Metal passed the planted history and no-allocation toggle guards.
  The realtime fast cube and balloon route show named receiver patches clearing into shadow or full
  Sun. The three scene-linear sunset probes dimmed over consecutive submissions. Timing recorded both
  arms of the toggle on the shared Mac. The exact-image check runs on main after integration.
  [Motion](../../../.orchestrate/evidence/RAY-TRACING/WP4/moving-casters/README.md) ·
  [Timing](../../../.orchestrate/evidence/RAY-TRACING/WP4/cost-notes.md).
- 2026-11-24 WP4 replan verification. The nine remaining items keep their original criteria.
  A new Metal run passed both history guards, the toggle guard and the paired cost check. I inspected
  refreshed valley, cut, sunset, moving-caster and open-rim captures. The six fixed valley images
  matched the original builder captures byte for byte.
  [Visual proof](../../../.orchestrate/evidence/RAY-TRACING/WP4/replan/inspection.md) ·
  [Motion proof](../../../.orchestrate/evidence/RAY-TRACING/WP4/replan/moving-casters/README.md) ·
  [Checks](../../../.orchestrate/evidence/RAY-TRACING/WP4/replan-items.json).
- 2026-11-25 WP4 review repair. Both reprojection lookups use the renderer's motion convention. A
  nonuniform Metal fixture proves the new predecessor in forward and accumulation. A camera-ray
  alignment test covers a receiver below an 8 mm caster, and the maturity ledger gives the 720p
  measured extent. Held-disc sequences repeat over the history window. The continuous solar sweep
  retains history and weights more recent votes during light motion. The new 481-frame trace,
  held balloon, motion and paired cost are in the [review proof](../../../.orchestrate/evidence/RAY-TRACING/WP4/review-fix/README.md).
- 2026-11-25 WP4 held penumbra repair. Dense, variance-guided taps pool disc votes across
  neighbouring receivers and keep the existing depth and settled checks. On Apple M3 Max Metal,
  the reviewed shelf shoulder's spatial roughness fell from 10.16 to 2.07 red-channel levels
  and its native crop stayed byte-identical across 32 held submissions. The seven-stop capture,
  motion and fixed-view controls, and timing investigation are in the
  [penumbra proof](../../../.orchestrate/evidence/RAY-TRACING/WP4/penumbra-filter/README.md).
- 2026-11-25 Added WP7 before WP5. The main-branch check `cross-target` has failed on both targets since
  `GAME-SPLIT` WP3's `e08dfd68e` gave `v1-game` a dev-dependency on `thrum-render` with `creation-counters`.
  A workspace-wide build then compiles `ray_structure_lifecycle_gpu`'s `mod metal` on Linux and Windows,
  where the `ray_support` module it imports is not declared. The mismatch dates from WP1 and no other test
  file has it: the check's log at `939c2a566` shows this one error for each target. WP7.1 type-checks the
  package for both targets with the feature on, and WP7.2 keeps the Metal test running.
- 2026-11-25 Plan file trimmed: WP3 and WP4 are Done, so their builder notes left `PLAN.md` for their
  reviews and git history (`0930746ab` holds the last copy).
- 2026-11-25 WP7 gated the lifecycle test's `ray_support` import on macOS, matching its declaration and
  keeping the test in the harness on other targets. With `creation-counters` enabled, all `thrum-render`
  targets type-checked for Linux and Windows on this Mac ([WP7.1](../../../.orchestrate/evidence/RAY-TRACING/WP7/WP7.1-cross-target.log)).
  The one lifecycle test passed with Metal required ([WP7.2](../../../.orchestrate/evidence/RAY-TRACING/WP7/WP7.2-metal-lifecycle.log)).

- 2026-11-25 WP5 adds radius-bounded ambient visibility, submitted history and live extent controls on Apple tile.
  Cooked geometry and cloud Shade prepare through the same host transition. Metal tests verified direct-light bytes,
  radius, allocation-free quality changes and fallback. Fixed and realtime inspections showed contact under daylight,
  dusk and the overcast sky, including occlusion from an offscreen caster and clearing within the settle window.
  [Metal proof and captures](../../../.orchestrate/evidence/RAY-TRACING/WP5/README.md) ·
  [Contended route cost](../../../.orchestrate/evidence/RAY-TRACING/WP5/cost-notes.md).
- 2026-11-25 WP5 review repair. The shared trace writes Sun and ambient samples in one dispatch.
  Metal verified the common origin against a 5 mm caster at 100 m, identical Sun samples, live extent
  and exact portable fallback WGSL. Revised native captures show a smooth held face, visible contact
  with Shade active and clearance within 16 submissions plus one both in view and off screen.
  [Metal evidence](../../../.orchestrate/evidence/RAY-TRACING/WP5/README.md) ·
  [Paired route timings](../../../.orchestrate/evidence/RAY-TRACING/WP5/cost-notes.md).
- 2026-11-25 WP5 receiver repair. The ambient trace reads the depth-tested world position and
  uses one hemisphere query bounded by the visible receiver's radius. Metal verified thin receivers
  and rear sheets at 100 m, plus raised sheets on either side of a 6 mm radius. Fresh valley and
  motion pairs verified contact, open ground, grain and expiry. The paired route records include
  the prepared receiver attachment's size and the shared dispatch timings.
  [Metal proof](../../../.orchestrate/evidence/RAY-TRACING/WP5/README.md) ·
  [Route timings](../../../.orchestrate/evidence/RAY-TRACING/WP5/cost-notes.md).
- 2026-11-25 WP5 forward contract repair. The receiver raster replays opaque geometry against retained depth with
  three targets in the forward pass. Apple M3 Max Metal verified a candidate using the existing three-format
  pipeline, the thin-receiver radius, one ambient traversal, byte-identical off frames and stable allocations.
  Fourteen fixed valley stills matched the previous receiver build byte for byte. The new consecutive submission
  windows confirmed contact clearing both in view and offscreen. Paired timings account for receiver raster
  cost and the higher CPU time under rising host load.
  [Metal proof](../../../.orchestrate/evidence/RAY-TRACING/WP5/forward-contract/README.md) ·
  [Route timings](../../../.orchestrate/evidence/RAY-TRACING/WP5/forward-contract/cost.md).
- 2026-11-27 Owner, amending decision 34: "Yes, add screen-space ambient occlusion to the default path".
  `ATMOSPHERE` WP14 builds it and takes the scene's ambient occlusion as its own; this module keeps the traced
  method, which replaces the screen-space one and never stacks. A traced request that cannot be met now falls
  back to screen-space. WP6.1, WP6.3, WP6.4 and WP6.5 follow, and WP6 waits for `ATMOSPHERE` WP14. No Done
  work package changed. [The record](../../../.orchestrate/evidence/ATMOSPHERE/WP14-plan/README.md)
- 2026-11-28 Design review, Must Fix 1: WP6.4 no longer compares a contact's darkness between the traced frame
  and WP6.3's screen-space frame, and its statement drops "no contact is darkened by both". A correctly lit
  contact can be much darker when traced, from an occluder outside the frame or a lamp's shadow. The capture's
  report and the frame's pass names prove the replacement, and WP5's lists judge the contact.
  [The design](DESIGN.md#selection-fallback-and-the-opt-in) says the same. No Done work package changed.
- 2026-12-09 WP6 checkpoint on `e2df3ab888`. WP6.1, WP6.3, WP6.4, WP6.6, WP6.7 and WP6.8 verified on Apple
  M3 Max Metal. WP6.5 and WP6.2 remain open: both need the awake built-in display.
  [WP6.1 record](../../../.orchestrate/evidence/RAY-TRACING/WP6/WP6.1-opt-in-record.md) ·
  [WP6.3 & WP6.4 captures](../../../.orchestrate/evidence/RAY-TRACING/WP6/captures/README.md) ·
  [WP6.6 log](../../../.orchestrate/evidence/RAY-TRACING/WP6/WP6.6-knobs.log).
- 2026-12-12 User, as the lead's task gives it: "Ray-traced reflections on water: yes, try them, under the same quality-settings rule." This reverses decisions 23 and 31 of the module list.
- 2026-12-12 Plan: WP8 added before WP6, the radiance at a hit. A hit is shaded from one reflection colour for
  its instance and its triangle's normal, lit by this frame's Sun with a shadow ray and by the sky; water
  (`WATERS` WP39) sends the rays and takes the screen's colour where the hit is on screen. Rulings 14 and 15 of
  track 5. No Done work package and no item of WP6 changed. [Design](DESIGN.md#radiance-at-a-hit-wp8)
- 2026-12-12 Design review Must Fix 1: water, the first caller of the radiance at a hit, lacked candidate
  preparation, so a scene with water resolved every ray request to off. WP9 is added after WP8 and before
  WP6: it opts `Water` and the water scene's craft-and-floats draw in and puts the craft and floats in the
  structure (ruling 16 of track 5). `PARTICLES` WP1 opts its own contribution in, and `WATERS` WP39 waits
  for WP9 and names the condition. The admission rule is unchanged. Suggestions taken: the lamp assumption
  says what reflects dark at night, WP8.4's dusk line drops the set Sun, and the glossary gains hit table,
  traced reflection view and candidate preparation. No Done work package and no item of WP6 changed.
  [Review](../../../.orchestrate/evidence/RAY-TRACING/design-review.md) · [Design](DESIGN.md#water-scenes-admit-ray-demand-wp9)
- 2026-12-13 User, as the lead gave it for the code review of 12 December (taken at `038917660`): "The owner
  wants the fixes from the code review planned", as "work packages that fix the must-fix tier, in the modules
  that own the code, placed ahead of those modules' unfinished feature work", with a medium finding brought in
  only "where it shares the fix or the root cause with a must-fix". This module owns one must-fix, R4a-2: the
  ray effects are outside the frame-time governor. Read against main at `a24cb27b9`, 157 commits on, it
  stands: all seven ray quality values still declare no governor step.
- 2026-12-13 Plan: WP10 added before WP8: the governor turns traced occlusion off at its second tier and the
  penumbra off at its third, and the first tier is today's defaults. Lamp shadows and the fragment's centre
  ray are left as they are, and no medium finding is brought in. No Done work package and no item of WP6,
  WP8 or WP9 changed. [Design](DESIGN.md#the-ray-effects-under-the-governor-wp10) ·
  [findings read and reasons](../../../.orchestrate/evidence/RAY-TRACING/WP10-planning.md)
- 2026-12-15 WP10 built and verified on Apple M3 Max Metal. Declared governor steps on `Ambient occlusion extent`
  (`[1, 0, 0]`), `Sun penumbra` (`[1, 1, 0]`), and `Sun penumbra rim rays` (`[4, 2, 2]`, invalidation `None`);
  `governor.rs` and `runtime/governor.rs` are untouched. Metal verified `ray_governor_gpu`, `ray_quality_knobs_gpu`,
  all four tier transitions, fast caster at tier 1 (`rim_rays = 2`), identical night lamp shadows, and 6 interleaved
  720p route timing runs; updated `docs/RAY-TRACING.md` and `docs/design/maturity.json`.
  [WP10.1](../../../.orchestrate/evidence/RAY-TRACING/WP10/WP10.1-ray-governor.log) ·
  [WP10.2](../../../.orchestrate/evidence/RAY-TRACING/WP10/captures/README.md) ·
  [WP10.3](../../../.orchestrate/evidence/RAY-TRACING/WP10/tier-timing.md)
- 2026-12-16 WP8 built and verified on Apple M3 Max Metal: added `HitRadianceProducts`, `RayNormals`,
  `ray_hit_radiance` WGSL, `HitTable`, `PassKey::RayReflectionView` (`THRUM_TRACED_VIEW=reflection`),
  and cooked base-colour mean extraction. Verified `ray_hit_radiance_gpu`, `ray_hit_radiance_selection_gpu`,
  `scripts/ray_tracing_cost.py radiance`, paired noon/low-Sun/dusk valley stills + crops + realtime movers,
  and docs/maturity/decision updates.
  [WP8 evidence](../../../.orchestrate/evidence/RAY-TRACING/WP8/README.md) ·
  [WP8.4 captures](../../../.orchestrate/evidence/RAY-TRACING/WP8/captures/README.md)
- 2026-12-16 WP8 review fix: updated `docs/RAY-TRACING.md` and `HitRadianceProducts` / `SceneSurface` /
  `SceneContribution` rustdoc to pair `ray_hit_radiance()` with cloud-aware `environment_products_with_cloud()`
  (or `environment_products_for_receiver`), fixed the broken `HitRadianceProducts::group` doc link and `## Limits`
  scope line, rolled back `scene.ray_hit_radiance` on failed/replaced attachment in `runtime.rs`, and added a
  cloud-enabled `sun_optical_depth` Metal case to `ray_hit_radiance_gpu` (verified on Apple M3 Max Metal).
  [WP8.5 review fix](../../../.orchestrate/evidence/RAY-TRACING/WP8/WP8.5-review-fix.md)
- 2026-12-16 WP9 built and verified on Apple M3 Max Metal: added candidate preparation to `thrum_water::Water`
  and `examples/water/src/floating/draw.rs` (`Draw`), with hull BLAS builds on ray demand and craft/float
  `ray_instances`. Verified `ray_admission_gpu`, `ray_instances_gpu`, and `ray_instances_seam` on Metal.
  [WP9 evidence](../../../.orchestrate/evidence/RAY-TRACING/WP9/README.md)
- 2026-12-16 WP9 review fix: deferred `QueryMailbox::reset_readback()` out of `Readback::new` into
  `Water::install_prepared` (gated on `!carried.has_query()` so preset re-preparation keeps its mailbox).
  Extended `ray_admission_gpu` with `QueryLimits` and a dropped candidate (`resize_scene_surface_if(..., || false)`)
  preserving accepted GPU query answers, and added a `float1` probe ray to `ray_instances_gpu`; both passed on Metal.
  [WP9 evidence](../../../.orchestrate/evidence/RAY-TRACING/WP9/README.md#review-fix)
- 2026-12-17 WP6 on the final build `e8ed2a3145`, Apple M3 Max Metal. Verified: the cross-target fix for
  `ray_lamp_shadow_gpu` (`6157e1ddb`); WP6.2's six window launches, after `resolve_ray_structure` was changed to
  name `MissingRayQuery` before the recipe; WP6.1's retaken record; WP6.3 and WP6.4 recaptured in one session;
  WP6.6. Found and fixed: bright speckles at contact pixels under traced occlusion at the half extent. Probably
  true, not proven: the penumbra carries every paired difference, and its span grew from the `e2df3ab888` record;
  the cause needs a Metal system trace. WP6.5 still needed the awake built-in display.
  [The entry in full, with its links](../../../.orchestrate/evidence/RAY-TRACING/WP6-log-entries.md) ·
  [handoff](../../../.orchestrate/evidence/RAY-TRACING/WP6-handoff.md)
- **2026-12-18 — WP6 exact image and the panel sitting.** `e8ed2a314`'s silhouette search broke main's
  `apple_tile_m1` `portable-sdr-approach` exact image; `986db5f72` scopes the search to traced occlusion and
  `8a00212cd` updates the shared-source test. Both native exact matrices pass, and the retaken WP6.3/WP6.4 stills
  pass inspection. WP6.5 ran in a lead-granted sitting on the built-in panel: neither the opt-in (28 Hz mean) nor
  every effect (31 Hz mean) holds 120 Hz at 1920×1080 with the governor off, and about 85% of misses wait for a
  frame slot. A Metal system trace puts the penumbra's cost in the forward opaque pass (about 8 ms per frame).
  Probably true, not proven: part of the span's growth since `e2df3ab888` is shared-GPU contention.
  [The entry in full, with its links](../../../.orchestrate/evidence/RAY-TRACING/WP6-log-entries.md)
- 2026-12-18 WP6.4 second round. Every list WP6.4 names was captured with every effect on, on `3361f36d0`. That
  build stands the ambient proof block 0.9 m tall, so its darkening shows while it is out of view. WP3.2, WP3.5,
  WP4.2, WP4.3, WP4.5, WP4.6, WP5.3, WP5.4 and WP5.5 pass. WP5.4 is measured by an exact rotation map. WP5.5 uses
  tick-matched takes without the block, in view and off screen. WP4.4 fails: the fast caster's soft shadow trails
  the hard Traced and Maps shadows by a median of 1.4 frames, and the opt-in shows the same. The cause is open; it
  lies in WP4's soft Sun path. Traced occlusion is ruled out, and so is the forward pass's endpoint rule.
  [WP6.4 record](../../../.orchestrate/evidence/RAY-TRACING/WP6/lists/README.md)
- 2026-12-18 WP6.4 third round. The fast caster's whole thin shadow is penumbra, so the forward pass's rim rays
  disagreed across it and it was drawn from the 16-frame window. The engine now sets a moved bit (mask bit 3) on
  an entity whose transform changed. Where today's disc rays meet one and disagree with the history by more than
  a quarter of the disc, the fragment shows today's share. A first form without the bit stepped the sunset by 17
  levels, because five rays are too coarse for a still edge. The [design](DESIGN.md) records the rule. On
  `6d6fe4fb2` every list passes with every effect on: the soft shadow is a median 0.06 frames from the hard
  Traced one (Maps 0.06; 1.4 before), and the sunset dims by at most 3.1 levels a frame.
  [WP6.4 record](../../../.orchestrate/evidence/RAY-TRACING/WP6/lists/README.md)
- 2026-12-18 WP6 fourth round. The moved bit let every drifting balloon replace its wide penumbra with today's
  five-ray share, a flickering ring at native size (review Must Fixes 1 and 2). The engine now sets motion classes
  (mask bits 3–7, 1 to 16 cm per tick), and the override runs only where a disc ray meets a caster whose shadow
  outran its edge. On `f49dffb80` the balloons stop's per-tick spike count matches the `47a8c6398` baseline (107
  against 105; the ringed build 441), the fast caster is a median 0.14 frames behind (Maps 0.12) and every list
  passes in one session. The opt-in record was retaken on `424cd4c563`, and its check now refuses a record older
  than the sources it times. [WP6.3](../../../.orchestrate/evidence/RAY-TRACING/WP6/captures/README.md),
  [WP6.4](../../../.orchestrate/evidence/RAY-TRACING/WP6/lists/README.md)
- 2026-12-19 WP6 fifth round. At the opt-in's real rate (about 30 Hz, two ticks a frame) the fast caster's soft
  shadow faded to 0.62 of the hard one (review Must Fix 1), because with several ticks between frames the mover
  test under-reached. The engine now classes each instance by the larger of its tick step and its step since the
  previous recorded frame, and the forward pass judges each class at its upper reach. On `cf5ec57d0` captures
  paced to 30 and 20 Hz read 0.88 and 0.89 of hard (Maps 0.89 and 0.88). Every list passes in one session, and the
  opt-in record was retaken on `29c7ff095`. Proposal for the planner: the [design](DESIGN.md)'s motion classes
  still read "since the previous tick" and should say the larger step, reached at its upper bound.
  [The entry in full, with its links](../../../.orchestrate/evidence/RAY-TRACING/WP6-log-entries.md)
- 2026-12-19 WP6 fifth round, WP6.3 record. The review found WP6.3's record missing for the `cf5ec57d0` session.
  Written from that session's frames and reports with no code change or recapture: every report reads Apple tile,
  `Traced` with the penumbra, lamps off and screen-space occlusion from the launch line alone, and WP3.2, WP4.2,
  WP4.3 and WP4.4 (balloon) pass by eye on native frames. Rest-frame differences of 1–8 levels are suspected, not
  measured, to be screen-space occlusion noise.
  [WP6.3](../../../.orchestrate/evidence/RAY-TRACING/WP6/captures/README.md)
- 2026-12-19 `ray_quality_knobs_gpu` flake on main (bind groups 79 against a baseline of 75 at "Sun penumbra" 0).
  Established (probe, [log](../../../.orchestrate/evidence/RAY-TRACING/WP6/knobs-flake/probe3.log)): the test's
  first use of frame slot 1 adds four bind groups, its target's ray light groups built on first render. Warm-up
  frame 2 reached slot 1 only while slot 0's timing readback was unresolved, so a quick readback moved that first
  use into the knob loop. The test now drives its first two warm frames back to back, asserts both slots rendered,
  and polls until both are free before its baseline; six locked runs pass. No engine code changed.
- 2026-12-19 Owner via the lead, in the lead's words: "The owner wants the maturity ledger, docs/design/maturity.json, brought up to date with what has shipped ... Compare the ledger with the records of Done work packages and the code on main ... claim nothing that a record does not prove. Where a capability's status can only be settled by a measurement or a sitting, plan that as a work package in the owning module instead of guessing."
  - WP7 and WP9 had no entry and are now under `work_package_records`. `RAY_TRACING_WP4` no longer says the exact-image gate awaits integration: WP4 passed review on 25 November. WP1 to WP6, WP8 and WP10 were already described by their landings and are unchanged. No work package or item of this module changed.
- 2026-12-20 User, in chat: "I think we're post V1 already. Let's get GI in now and just start fleshing out and polishing up Thrum." Planner: `LIGHTING`'s probe volume is lit by rays, so this module gains WP11, a compute tracer that answers a module's batch of rays where the device has no ray queries, Chrome included, with the same radiance at a hit and tests that hold both providers equal. No per-pixel effect resolves to it. Under [ruling 2 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14) `LIGHTING` WP2 changes the hit's indirect term to the scene's composed query by position; in a scene without probes a hit returns the bytes it did. No Done work package or item changed. [Design](DESIGN.md#the-compute-tracer-wp11)
- 2026-12-20 Planner: the plan was over its length, so the Done WP10, WP8, WP9 and WP6 shrink to a heading and a review link, as the others have; their builder notes stay in the design, the reviews and `WP6-handoff.md`. The assumption "Global illumination is not planned" is answered by the owner's words above and now points at `LIGHTING`.
