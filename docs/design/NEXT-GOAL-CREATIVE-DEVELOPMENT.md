# Making and testing games with Thrum

**Planning brief, 20 December 2026.** [Owner's request and decisions](../plans/VISION.md#creative-development-after-v1) · [Existing modules](../plans/ARCHITECTURE.md) · [Current delivery](../plans/STATUS.md)

**Planned 20 December 2026** as [track 15 of the module list](../plans/ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics).
Its [coverage table](../plans/ARCHITECTURE.md#where-each-candidate-goes-track-15) gives every draft label
below its module and work package. This brief stays as the proposal the plan was made from: where the two
differ, the module list and the done-when files are the plan.

A designer tries a ship, marks where it overshoots and pastes the marker into their conversation.
An agent measures three changes, hands back the alternatives and shows the one wind condition where
the favourite still fails. The designer takes the helm just before the turn. The same tools should
work when the problem is a floating root, a sliding foot, a leaking lamp or a stalled browser frame.

**Start with** [3D physics](../plans/VISION.md#first-class-3d-physics).
The owner has brought the complete physics scope forward. Start the workshop and ragdoll work now.
Use an engine-owned fixture for each early proof so neither the game schedule nor an external tool
release controls when physics can begin.

**Delivery scope under [decision 13](../plans/VISION.md#bringing-the-creation-tools-together).**
Plan engine work only. Characters continues in its own repository under the owner. Leave
Environments, its adapters and the asset library untouched. Reserve all ten CREATION-TOOLS rows
for a later change. Do not issue them, reserve a builder, or add them as prerequisites. Prove the
engine on local fixtures with no external creation tools, repositories, credentials or releases required.
Thrum's ENVIRONMENT module owns runtime weather and daylight and continues as planned.

## What to build first

| When | What can proceed together | What the designer can try |
|---|---|---|
| First physics work | H3 solver trial, H12 ragdoll rig, H15 vehicle rig, H18 deformable constraints and H23 breakable assets. | Examine a falling crate, a jointed test rig and the input fixtures independently. |
| First playable physics | H4–H6, H10 and H11. Add the jointed fall H13 as soon as H8 is ready. | Push and topple a stack, inspect impulses, repeat the impact and drop a character down steps. |
| First creative tools | R1 retained takes, P1 seeded trials, B1 timings, C1 local content inspection, F1 face import and F7 native rig check. Continue the existing terrain, lighting, animation and effects work. | Change steering in the 2D starter and compare the same six ticks. Examine a face, a moving rig and a world patch separately. |
| Lighting in parallel | I1 contribution tests, I2 worker isolation and I3 authoring data. The existing dynamic lighting work proceeds on its own. | Move a wall with the baker stalled. The next playable edit still arrives at normal speed. |
| First useful release | R2–R4, P2–P3, B2. C4 and F2 can run alongside this. | Copy a marker at tick 12, resolve it after a failed edit, play two alternatives and take over a failing run. Time the entire correction. |
| Engine forest trial | G1–G2 and W1. Add G3 and R5 when their parked dependencies are released. Use W4–W5 for path edits and streaming. | Make a playable, lit patch through the public SDK. Change a path, walk it in Chrome and inspect the same feature on the Mac. |
| Broader use | Finish the five proving scenes below as their own prerequisites arrive. Run delivery and comparative trials against working builds. | Play five distinctly different scenarios without editing engine source. Inspect what each costs and where each falls short. |

These are demonstrations, not global barriers. For example, headless runs need neither a browser nor
a character. The forest showcase still precedes the racer. No proposal reopens a completed item, lifts
a hold, publishes content or changes [the V1 exit](../plans/VISION.md#the-milestones).

## Reading the work packages

Each row proposes one observable outcome. **After** lists draft prerequisites and existing work to
consume, using `MODULE:WPn` for current definitions. Local labels such as R1 identify
draft work without reserving live WP numbers.
A heading with no items yet is called out separately. Split multi-target checks when device access or
independent code ownership requires it. Confirm the full dependency graph against the current tip
before allocating numbers. Preserve the existing review and [evidence rules](../../ORCHESTRATE.md).

Six proposed engine modules have distinct owners. **DYNAMICS-3D** resolves body motion, contacts and
joints against the existing SIM-3D collision representation. **DEFORMABLES** owns deforming shapes
and their constraints. Both follow the same committed tick. **LIGHT-BAKING** builds optional lighting
products offline. LIGHTING owns the runtime result. **PLAY-REVIEW** retains and shows experiments.
**PLAYTEST** runs scenarios against game rules. **BENCHMARKS** compares repeated runs and reports cost.
**CREATION-TOOLS** is a future integration proposal. The module names describe planning boundaries. The game SDK owns public calls, command discovery, MCP and the dev link.
Agree those interfaces with the consuming modules. Keep builders out of one another's files.
Start public API changes with small external programs and feed their failures back into design review.
Only the SDK owner changes shared command registration. Keep the first R2 and C1 trials on the
existing tool, extending it through the agreed registration point. If that requires an SDK change,
schedule the small enabling package first. Never make these trials wait for all the 3D SDK work.

### Which work can start independently

The **After** column is the dependency list for each candidate. The following table groups related
packages for review. In the formal plan, add a short stretch of ready work at a time to an existing
module. Ordering one module's whole wish list in advance would make a missing device, asset or held
item block unrelated work. Keep each active builder's file ownership and existing package order intact.

| Module | First useful outcome | Independent follow-ons when ready |
|---|---|---|
| DYNAMICS-3D | H3 → H4 → H5 → H6, with SDK access H10 and a playable stack H11 | Continuous collision H7, joints H8, body interaction H9, vehicles H16–H17 and destruction H24 |
| DEFORMABLES | H18 local constraints and a repeatable comparison | Coupled ropes H19, cloth H20, soft bodies H21 and SDK delivery H22 |
| PLAY-REVIEW | R1 → R2 → R3 → R4 | Shareable build R6, balance results P9 and later 3D diagnosis R5 |
| PLAYTEST | P1 → P2 → P3 | Input exploration P4–P5, strategy search P6, network P7 and visual P8 |
| BENCHMARKS | B1 → B2 | Device trial U6 proceeds independently of external comparisons B3–B4 |
| GAME-SDK | Start the 3D body API H10 as soon as the solver trial supplies its contract. Keep C1, G1 and W1 moving independently | W4, I14, other starters, K1–K3 cameras, A4 traversal, E5 events, S5 speech, H1 contacts and U2/U3/U7 delivery. Add each Q trial separately when its own inputs exist |
| ANIMATION | H12 rig mapping, F1 → F2 for faces and F7 native rig on independent inputs | H13–H14 fall and recovery. F6 hair, F8 swappable parts, A1–A2 motion and A3 compression proceed on their own fixtures |
| LIGHT-BAKING | I2 job isolation, I4 offline transport and I5 probes | I6 selective rebuilding, I9 contention tests and I10 agent controls. Keep the baker out of the game and ordinary cook |
| LIGHTING and COOKED-DRAW | Keep track 14 moving. L1 portable lamps and M1 surfaces have separate inputs | L2/L4 lights and reflections, M2–M4 material samples, F4/F5 face shading |
| CONTENT-LOOP, PARTICLES and AUDIO | Continue world streaming. C4 stages local content. E1 emitters and S1 mixing can start on their own inputs | U4 and W5 separate content trials, effects E2–E4 and acoustic tests S2–S4 |
| Other producers | H9 character interaction, U1 text, U5 diagnostics and L3 mist each stay with their owning module | The D packages below supply missing observations to the SDK |

**For every new capability**, name the game that uses it, expose its inputs and an observable result
to an agent, supply a repeatable success and failure case, show a person the result and measure the
expensive path. Preserve [C01–C13](CONTRACTS.md) and the [performance policy](AI-PERFORMANCE.md).
An effect can be visual only. It cannot change a gameplay result when disabled.

## Play review and sharing

Extend the [SDK experiment](../sdk/agent.md#repeat-a-turn-from-the-same-tick) and tools page. Preserve
the distinction between a submitted image, a committed world read and the state the player controlled.
An agent works through public commands even when its chat has no MCP support.

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| R1 | PLAY-REVIEW | GAME-SDK:WP13, GAME-SDK:WP92, CONTENT-LOOP:WP6 | Retain one solo turn with build, rules, content, settings, start state, seed, timed actions, events, readings and capture references. Close the tool and recover it. Refuse an altered recording. Pin two turns and expire a third under a storage budget without losing the pinned ones. |
| R2 | PLAY-REVIEW | R1, GAME-SDK:WP32 | Copy a short plain-text marker. Resolve a frame from another session using the tool or MCP. Return capture session, submission, tick pair, interpolation, drawn publication, view, extent and optional point. Test a resized view, a point over sky, a missing take and a mismatched project. No chat, upload, comments database or credentials in markers. |
| R3 | PLAY-REVIEW | R2, T2-CAPTURE:WP0, T2-CAPTURE:WP1 | Play, pause, scrub, compare matched stills and download a recorded sequence in the browser. At tick 12 of the course below recover the overshoot after reconnecting with no screenshot or object pick. Distinguish fixed playback from realtime capture. Keep mismatched cameras visibly unpaired. |
| R4 | PLAY-REVIEW | R3, GAME-SDK:WP30, GAME-SDK:WP90 | Save three steering variants. Replay history only under its original rules. Rerun the same input plan from compatible starts, keeping each new digest and first divergence. Recover after a broken save, return to yesterday's playable version without overwriting source and verify the winner after a fresh start. |
| R5 | PLAY-REVIEW | R3, GAME-SDK:WP62, GAME-SDK:WP94, GAME-SDK:WP95, GAME-SDK:WP96 | Explore in a free camera, then return to the recorded player view. Resolve a selected pixel to the material, object and source when available. Expose hierarchy, transform, light contribution, collision, navigation and frame costs as optional diagnostics. Check an occluded hit, unloaded region and a stale ID. Inspection must leave rules, primary listener and retained view intact. |
| R6 | PLAY-REVIEW | R3, GAME-SDK:WP27 | Produce a portable local browser playtest with a copyable local link and a separate clean export. Start both without a checkout. Offline assets and notices travel with the export. Prove a release cannot open the dev link, retrieve private evidence or invoke authoring tools. Hosting or public sharing is a separate action. |

Existing input traces, recordings and camera work (GAME-SDK:WP91, GAME-SDK:WP104, GAME-SDK:WP117)
remain the owners of those records. Reuse 2D picking in GAME-SDK:WP79 and GAME-SDK:WP80 when available.
R2 needs only the captured frame. R5 enriches the marker without changing the copy-and-paste workflow.
Keep [rewind restrictions](../sdk/agent.md) intact. File recording and speculative rewind use separate runs.

### Supply the missing 3D observations

The [SDK dependency table](../plans/GAME-SDK/DESIGN.md#what-the-3d-observations-wait-for-wp94-to-wp96)
names missing producers. The draft splits those changes by writer. Keep readback opt-in, bound it
to the selected submission and measure the instrumentation overhead. A missing sample has a reason.

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| D1 | T2-CAPTURE | T2-CAPTURE:WP0, T2-CAPTURE:WP1 | Retain depth and identity for the submitted view. Resize, discard and lose a device. Reject a layer from a different frame. |
| D2 | COOKED-DRAW | D1 | Relate a submitted primitive to its cooked placement, surface and normal. Distinguish two placements of the same mesh and report shared geometry bytes once. |
| D3 | TERRAIN | D1, TERRAIN:WP5 | Return the selected tile, level, triangle, surface, normal and resident bytes on both sides of a seam. Check a detail switch. |
| D4 | VEGETATION | D1, D3 | Pin a windblown instance. Expose actual primitive, surface, normal, detail choice and instance allocation. Check occlusion, overlap and eviction. |
| D5 | WATERS | D1 | Expose wet coverage and water reflection contribution for a dry bank, shallow water and a covered point. Verify the selected view and time. |
| D6 | SCENE-VIEWS | D1, SCENE-VIEWS:WP5 | Identify a reflected-only object and mirror contribution. Reject a swapped main and mirror view. |
| D7 | ATMOSPHERE | D1 | Identify Sun depth and caster on the main submission. Move one caster across two lit probes and verify which changed. |
| D8 | APPLE-PRESENTATION | D1, APPLE-PRESENTATION:WP2 | Expose motion validity. Distinguish a stationary object from missing history after a cut. |
| D9 | CREATOR | GAME-SDK:WP85 | Attribute timed passes to the owning system, including fused or unmeasured spans. Show shared and exclusive costs without summing overlap. Check the same pass names against the renderer's timing feed. |
| D10 | CULLING | D2 | Return per-kind visible and rejected counts on a fixed view. Compare against direct draws and record the selected culling path. |
| D11 | CONTENT-LOOP | CONTENT-LOOP:WP13 | Report unique live allocations by product and owner through staging and eviction. Reconcile one mesh shared across two views with the allocation totals. |

For a whole-project change planner, connect D1–D8 to GAME-SDK:WP94, D4 and D7 plus that result
to GAME-SDK:WP95, and D2–D4 and D9–D11 to GAME-SDK:WP96. Recheck the existing walk, replay and
texture dependencies (GAME-SDK:WP73, GAME-SDK:WP77 and COOKED-DRAW:WP7). Keep these parked until
the full producer contracts are covered. Have the SDK report actual pass owners, exclusive cost
and any missing measurements using D9 and D11. Likewise preserve the holds on GAME-SDK:WP81 and GAME-SDK:WP82.
C4 switches staged content outside a running simulation. The latter SDK work owns reversible committed
changes after eviction. Neither is needed to paste a marker or test a fixed glade.

## Balance and autonomous playtests

**First fixture.** The [stock ship](../../tools/thrum-cli/templates/2d/rules.rs.in) moves directly
with input. Keep it as a displacement control. In a separate game fixture add inertia, drag and
a lateral gust. Start at x = 0, steer right for six ticks, release and observe through tick 120.
Mark tick 12. Choose a baseline that visibly crosses a target at x = 1 by tick 12, and include a
no-wind case and signed gusts on ticks 7–10 keyed by seed. Define overshoot as the positive part
of peak x minus 1. Settling starts at the first of ten consecutive ticks within 0.05 of target.
A run that never settles is an outcome. A worker timeout is an infrastructure failure, excluded
from outcome statistics and reported separately. These are sample-game values only.

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| P1 | PLAYTEST | GAME-SDK:WP12, SIM-2D:WP5 | Run a scenario headlessly with seed, start, actions, parameters and a stop condition. Run in reverse order and across different worker counts. Match per-seed game digests, including a completed run that never settles. Report a killed worker separately. Keep rendering, device audio and network hosts out of the headless dependency tree. |
| P2 | PLAYTEST | P1 | Sweep three steering settings on paired seeds. Report overshoot, settling time, distribution, paired differences, sample count, uncertainty and failures. Test with known outcomes and one deliberately impossible course. Keep a compact result per trial and full traces for selected runs. |
| P3 | PLAYTEST | P2, R2 | Open one representative seed and the worst failure in a playable build. Check the digest just before failure, take control on a new branch and turn the original into a regression test. Incompatible rules must identify the mismatch. |
| P4 | PLAYTEST | P1 | Run scripted, random and deliberately hesitant players on a platformer. Reproduce a missed jump, reduce the input sequence while preserving the failure and report coverage by checkpoint. Label assumptions about inexperienced play. |
| P5 | PLAYTEST | P4, NAVIGATION:WP7 | Let a goal-directed walker explore neglected routes and game states. Show reachable, visited, attempted and blocked areas separately. Place a known dead end and a narrow opening. Count a visit only after the actual controller reaches it. |
| P6 | PLAYTEST | P2 | Search for a dominant strategy or exploit under a fixed trial budget. Test the best strategy against held-out seeds and swapped sides. Record policy versions and actions. Separate adaptive play from identical-input comparisons. |
| P7 | PLAYTEST | P3, SESSION:WP2, SESSION:WP3, GAME-SDK:WP31 | Repeat a two-seat encounter with seat swaps, latency, jitter, loss and reconnect. Record spawn advantage, corrections and confirmed outcomes. Replay the first divergence from the host trace. |
| P8 | PLAYTEST | R3, GAME-SDK:WP32 | Give a visual player only submitted images and ordinary controls. Hide the objective label in one trial and obscure a prompt in another. Compare success, hesitation and wrong turns with an instrumented run. Verify no world queries leak to the visual player. Keep inference outside the runtime and a recorded action path usable offline. |
| P9 | PLAY-REVIEW | P3, R4 | Show a balance report with links to the median case, a failure and an outlier. Change the selected variant and confirm the numbers, footage and playable revision move together. Leave judgement of fun with the designer. |

Use [portable rules](../sdk/multiplayer.md) and [game tests](../sdk/testing.md). Keep win conditions
and metrics in the game. Use small additional fixtures to establish reuse, including a resource economy
(inflation and shortages), a puzzle (unintended solutions), a loadout choice (dominance and progression)
and a lap (time and overtakes). A second end-to-end trial compares three sailing models under matched
winds on a small archipelago, using WATERS:WP5 for the craft. Retain playable links and include a collision
or failed route. These are exercises for P2, P5 and P6, without adding genre rules to Thrum.

## Local content and world edits through the engine

Use the engine's own small meshes, rigs, terrain and instance lists. An agent can inspect a
file, try a placement rule, stage a local change and restore it from public operations. A game
owns its intent, seeds, deliberate edits, budgets and selected versions. Keep runtime consumers
independent of providers, tool installations and sibling repositories.

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| C1 | GAME-SDK | GAME-SDK:WP32 | Report what Thrum can cook and inspect through the tool and MCP. Try a local static model, a rig and a patch of instances with no generator installed. Identify unsupported formats and missing inputs, report versions and leave valid local files usable. Reuse SDK discovery and check device limits against GAME-SDK:WP75 when available. |
| C4 | CONTENT-LOOP | C1, CONTENT-LOOP:WP12 | Use a tiny local pack to stage two editions, fail a third cook, then switch and roll back without losing local edits. Report input and output revisions, notices and invalidated work. Resolve a marker to the original content when R2 is available. Keep live simulation changes under the SDK authority. |
| W1 | GAME-SDK | GAME-SDK:WP57, GAME-SDK:WP58, GAME-SDK:WP59, GAME-SDK:WP71 | Try a local patch from a fixed instance list, a custom placement rule and raw geometry. A fresh agent changes one constraint without generator internals. Verify stable identities, height, collision and exclusion queries. Feed API omissions to design review before building further adapters. |
| W4 | GAME-SDK | W1, GAME-SDK:WP87, TERRAIN:WP5 | Cut a path and a spur from a spline across a tile border. Repaint a bank and vary slope, moisture and vegetation spacing. Read back material, walkable width, support and collision. Undo one change without moving a held specimen. The game owns spline policy and biome rules. |
| W5 | CONTENT-LOOP | W4, CONTENT-LOOP:WP19, CONTENT-LOOP:WP10, NAVIGATION:WP5, GAME-SDK:WP89 | On a long out-and-back walk change biomes, cross a location far from origin and return after eviction. Budget asynchronous loads, residency and upload work. Check coordinate precision, coarse-to-fine transitions, edit persistence, navigation and collision under a failed load. Reuse shared requests and test two observers. |

The [streaming work](../plans/CONTENT-LOOP/PLAN.md) already covers admission, eviction, edited
collision and bounded delivery in WP14–WP19 and two movers in WP10. W5 tests how these compose.
Measure error and distant drawing cost before proposing origin changes or hierarchical level of detail.
Keep [cluster LOD and virtual shadow maps](decisions/POST-V1-FOUNDATIONS.md) deferred. The game can use
ordinary cooked products without shipping a generator. Contributions back to the library are opt-in and
need their own provenance review, including artwork, captured observations and third-party data.

## Faces, characters and movement

Use engine-owned rigs and clips for all current work. The existing [animation design](../plans/ANIMATION/DESIGN.md)
covers grounded gaits, foot planting, stance, gestures, motion matching, reach and event marks.
Facial deformation extends that scope. Keep one runtime pose authority with ANIMATION.
The [mesh importer](../../crates/thrum-cook/src/mesh.rs) flattens a static scene. Use the existing
[animation](../../crates/thrum-cook/src/animation.rs) and [locomotion](../../crates/thrum-cook/src/locomotion.rs)
inputs for the first native rig. Check the current APIs before proposing extensions. Keep evidence for
skeleton, facial deformation and secondary motion separate. F3 and F9 are future comparisons only.

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| F1 | ANIMATION | ANIMATION:WP11 | Cook a minimal licensed animated head with joints, named shape weights, correctives and clip channels. Override one weight during a head turn. Compare neutral, intermediate, combined and jaw samples against an independent source evaluation. Reject malformed or unsupported channels explicitly. No private portrait inputs in engine tests. |
| F2 | ANIMATION | F1 | Draw the animated head in motion. Compare eyelids, lip closure, jaw and silhouette at matched times on Mac and Chrome, over pause, seek and detail changes. Check deformation cost, bounds, normals and motion vectors. |
| F4 | LIGHTING | F2 | Develop the existing skin scattering heading, WP7, against a face in studio light and forest backlight. Inspect ears, cheeks and shadow boundaries through a turn. Compare cost and fallback to ordinary skin shading. Keep wax and snow as reuse checks. |
| F5 | COOKED-DRAW | F2 | Consume optional wrinkle and eye data. Have two actors sharing a material blink independently. Seek and return to neutral. Verify the eye reflection follows the view and wrinkles relax without leaking values between actors. Without companions, preserve the base GLB appearance and identify missing detail. |
| F6 | ANIMATION | F2 | Bind optional hair guides to a moving scalp. Inspect roots, ear clearance and response to wind during a turn. Recheck collision after a changed clip, test missing guides and measure cost by detail level. Keep Blender grooming external. |
| F7 | ANIMATION | ANIMATION:WP11, ANIMATION:WP8 | Cook a small human rig from matching `.thanim` and `.thloco` sources. Compare bind pose, chair rise, two planted steps and gaze against source samples. Report weight pruning and axis errors. Preserve pelvis lift and apply horizontal travel once. Run before facial or full-body production assets are ready. |
| F8 | ANIMATION | F7 | Bind a removable sleeve and hair to the actor's evaluated pose. Swap a part while paused, turn the head, seek and change detail. Compare cuff and hairline contacts and reject a mismatched bind without restarting the clip. Record any API gap and retain a fitted outfit with simulation off. |
| A1 | ANIMATION | ANIMATION:WP9, ANIMATION:WP6 | Retarget a licensed walk and stop to two different proportions. Expose a joint map, inspect a planted foot and report a missing joint. Extract root motion as a requested displacement. Against a wall the committed move still owns the body and no step applies twice. |
| A2 | ANIMATION | A1, ANIMATION:WP10, ANIMATION:WP7 | Move, turn, aim, reach and interrupt a gesture on a slope. Inspect upper-body masking, planted legs and one event per contact across replay. Compare a diagonal move with the current one-gait solution before considering blend spaces or a larger IK solver. |
| A3 | ANIMATION | ANIMATION:WP3, ANIMATION:WP4 | Measure clip compression and streaming on the near and far tiers. Evict a clip mid-transition. Compare joint and foot error with the full clip, bound working memory and preserve event order as the actor approaches. |
| A4 | GAME-SDK | A2, SIM-3D:WP4, NAVIGATION:WP4 | Drive an adventurer up a ladder, into a swim and back to a ledge. Show support changes, hand targets and a blocked exit. Use a fixture body so the exercise can run before Characters ships full bodies. Game rules select abilities and transitions. |

Follow [track 10](../plans/ARCHITECTURE.md#track-10-game-ai) for motion matching, stances and
game-written state transitions. Consider full-body IK or multidimensional blends only where the
achieved-motion approach demonstrably fails. Keep weapon rules and authored gesture sequences in games.
ANIMATION:WP7 needs the SDK mark interface currently described in the GAME-SDK WP35 heading.
Define that interface and its items before scheduling A2 or E5. The banked, guided racer in SIM-3D:WP6 depends on parked SHOWCASE:WP17. The physical vehicle starter
uses its own course and can run before that showcase.
Compare a body and sleeve shape change together after F1 and F8. Check optional cloth and groom
motion with H20 and F6 after the fitted version works. Compare the same close-up after a seek,
including the view, pose, clip time and asset revision from a copied marker when R2 is available.

## Rendering, materials and cameras

Use [lighting and the camera](decisions/LIGHTING-AND-CAMERA.md) with the baking exclusion
superseded by [decision 12](../plans/VISION.md#lighting-without-waiting).
LIGHTING:WP1 through LIGHTING:WP6 own bounced light, probe GI, leaf transmission, glossy reflection
and quality settings. RAY-TRACING:WP11 supplies portable scene rays. POST-PROCESS:WP1 through
POST-PROCESS:WP3 cover bloom, depth of field and motion blur. Preserve the hold on the exposure,
colour grading LUT and full camera sequence in POST-PROCESS:WP4 through POST-PROCESS:WP6.
The following rows add distinct tests or flesh out headings from [track 14](../plans/ARCHITECTURE.md#left-for-a-later-planner-track-14).

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| L1 | LIGHTING | LIGHTING:WP2, LIGHTING:WP5 | Develop the portable lamp shadow heading, WP8. Move a lamp behind a closed wall and open a door. Check direct light, indirect spill and shadow stability with and without hardware rays. |
| L2 | LIGHTING | L1 | Vary a crowded row of local lights, a rectangular emitter and a bright sign independently. Verify contribution at fixed samples, count capped work, show overload behaviour and ensure an emissive surface does not light a wall twice. |
| L3 | ATMOSPHERE | L1 | Develop the indoor mist heading, WP32. Sweep a lamp shaft through smoke and fog at an open and closed door. Check leakage, fog continuity, temporal stability, local-light cost and an unlit fallback. |
| L4 | LIGHTING | LIGHTING:WP4, RAY-TRACING:WP8 | Develop the ray reflection heading, WP9. Pan a wet floor past an off-screen object. Compare screen, ray and fallback responses across roughness and disocclusion. Measure residual gaps before adding local reflection probes. |
| M1 | COOKED-DRAW | COOKED-DRAW:WP4, COOKED-DRAW:WP5, GAME-SDK:WP76 | Author a procedural layered material through typed parameters and hooks. Add wetness, a scuff decal and weathering to one instance, reload, undo and inspect the actual submitted layers. An invalid edit leaves the previous appearance intact. |
| M2 | LIGHTING | M1 | Compare coated wood and brushed metal at normal and grazing angles while rotating the tangent. Check highlight direction, energy, material cost and ordinary metallic-roughness fallback. |
| M3 | LIGHTING | M1 | Compare cloth sheen, velvet and hair on rotating samples, then the worn material. Test backlight, silhouette, missing tangents and an ordinary material with the feature disabled. |
| M4 | LIGHTING | LIGHTING:WP3, M1 | Compare a thin leaf, glass and an iridescent sample. Inspect overlapping glass, refraction at a screen edge and grazing colours. Report unsupported transparent ordering and measure overdraw. Keep the thin leaf path intact. |
| K1 | GAME-SDK | GAME-SDK:WP17, SIM-3D:WP4 | A follow camera sweeps through a doorway, shortens against a wall and recovers smoothly. Inspect the character from both shoulders on slopes. Replay a cut and prove shake does not steer the player or obscure the collision result. |
| K2 | GAME-SDK | GAME-SDK:WP62, K1 | Sequence a camera rail, target, focus change, cut and return to player control. Seek forward and backward to matched views. A cut resets history. Offer programmatic shot controls and preview, with no timeline editor. |
| K3 | GAME-SDK | POST-PROCESS:WP6, LIGHTING:WP6 | Develop the SDK settings heading, WP118, once the hold lifts. Preview and restore per-view presets on SDR and EDR, expose exposure and grade, reduce motion effects and inspect selected methods and resource costs. |

Film grain, lens distortion, lens dirt and stylistic filters are game choices through effect
hooks. An agent should be able to program a material, isolate a lamp or compare a lens change through
the same documented interface used by a game.

## Dynamic, baked and hybrid lighting

**A developer can always reach the first playable frame and see every edit without running the baker.**
The default describes how lighting is produced. It preserves explicit GI-off scenes and the existing
choice of screen-space or live probe GI. It does not force expensive effects on. A project with no
baked lighting has no bake dependency scan, lightmap unwrap, background process, atlas, probe file,
shader variant or download on its normal path. Builds, tests, exports and headless simulation do
not start a bake. A game can ship using dynamic lighting alone.

| Mode | What supplies the light | First use |
|---|---|---|
| Dynamic, default | Existing live direct lighting, shadows and the scene's chosen indirect lighting. No precomputation required. | Every edit, moving Sun, weather, procedural changes and unsupported configurations |
| Baked | Precompute stable diffuse illumination for static receivers, including fixed direct diffuse where explicitly safe. Moving receivers can sample baked irradiance probes. View-dependent response stays live. | Gallery with fixed architecture and lighting |
| Hybrid | Keep direct lights and shadows live. Precompute only the stable part of indirect diffuse lighting. The Sun, torch, moving casters, changing emissions and their affected light paths stay dynamic. | Tavern with permanent lamps and moving occupants |

### The agent's decision

1. **Play first.** Profile the dynamic scene on the intended device. Identify a reason to try baking,
   such as expensive stable bounce, unstable shading or a sustained energy cost. Allow an explicit
   bake experiment. Never infer that a motionless object is permanent from a single frame.
2. **Choose a safe subset.** Read declared mobility, scripted and procedural changes, destruction,
   emissive materials, lights, environment and geometry dependencies. Explain exclusions and expected
   storage. Unknown dependencies stay dynamic. A closed door that can open is a changing occluder.
3. **Work off the edit path.** Queue an immutable scene snapshot. Use bounded chunks, separate scratch
   storage and a low-priority worker. No bake lock, queue, readback or cleanup may hold the game,
   normal cooker or next agent command. Only run locally when idle with measured spare resources.
   Yield on input, save, compilation, cook, simulation, capture or resource pressure. Cancel obsolete
   jobs and coalesce repeated requests. Never wait for cancellation to finish before accepting an edit.
   If a device cannot isolate the work, keep local baking off during development. A separately
   provisioned worker is optional. No automatic uploads or paid jobs.
4. **Compare and select.** Retain the dynamic reference. Compare the candidate at identical views,
   ticks and exposure, plus motion and lighting changes. Measure frame cost, memory, download, energy
   where available and quality per target. Include bake cost and invalidation frequency. Select only a
   demonstrated benefit within the game's limits. A worse or inconclusive result stays dynamic.
   Keep the selection reversible. Ordinary edits never switch to a candidate just because it finished.

### One answer for each contribution

Extend [C04, C05, C07 and C08](CONTRACTS.md) with the affected producers before implementing the
runtime path. Record which source, receiver, direct or indirect term and transport paths each product
covers. Lightmaps and baked probes are alternative samples for a covered term. Never add a complete
bake to a complete live gather. Account for occlusion, visibility, emission and material response
once. Keep live screen-space bounce and probe updates from feeding the same energy back in through
a lit pixel or ray hit. If a disjoint split cannot be established, use the complete dynamic answer
for that receiver. Test with each lamp alone, both together, a moving occluder and all lights off.
Keep the same rule for secondary views, reflections and thin surfaces.

Prepare the dynamic fallback before admitting a baked product. Bind products to the scene and
lighting revisions, including geometry, transforms, UVs, materials, lights, environment, settings and
solver version. An edit invalidates every affected dependency, including indirect transport through
neighbouring rooms. If the bound is uncertain, discard a larger set or the entire bake. Use dynamic
lighting for affected receivers on the first frame of the changed publication, clearing their temporal history. Never
show the old bake while the next one cooks. Validate again at activation. Switch complete compatible
products at a submission boundary, respecting memory headroom. Delay the switch if it would hitch.
A missing or invalid product in a shipped scene uses its prepared live fallback. No runtime baker.

### Work packages

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| I1 | LIGHTING | CONTENT-LOOP:WP6 | Specify source and receiver eligibility and a reference split of diffuse contributions. Compare fixed, moving, disabled and overlapping lights in a small room. Prove an explicit dynamic-only scene retains its original requests and allocates no baking resources. |
| I2 | LIGHT-BAKING | CONTENT-LOOP:WP12 | Run a cancellable offline job against an immutable snapshot. Stall, crash and exhaust its scratch allowance while editing. Verify play, reload, ordinary cook, capture and shutdown progress without joining the worker. Reject late completions and bound queued revisions. |
| I3 | CONTENT-LOOP | CONTENT-LOOP:WP12 | Prepare optional non-overlapping UVs, per-surface texel density, padded atlases and filtered mipmaps outside the normal cook. Test reused meshes under different transforms, UV overlap, small charts and texture limits. Preserve original material UVs and cache keys for unbaked games. |
| I4 | LIGHT-BAKING | I1, I2, I3 | Produce directional lightmaps with multibounce diffuse transport, fixed emitters, controllable sampling and denoising. Compare a coloured corner and glowing panel against a high-sample reference. Inspect seams, leaks, lost contact detail and repeated builds. |
| I5 | LIGHT-BAKING | I1, I2 | Place and refine baked irradiance probes in walkable space. Validate gradients and visibility on both sides of a wall. Move a neutral sphere through a doorway, then outside probe coverage. Inspect leakage and fallback. |
| I6 | LIGHT-BAKING | I4, I5 | Rebuild changed charts and probes from a dependency graph. Add a wall that blocks bounce into a second room, remove an emitter and edit a distant isolated room. Compare incremental and cold results, report actual reuse and test conservative full invalidation. |
| I7 | LIGHTING | I4, I5, LIGHTING:WP1 | Sample the baked mode on static surfaces and moving actors in the Gallery. Check normal detail, moving highlights, shadows and transitions. Reject corrupted or mismatched products and compare the fallback with the original dynamic scene. |
| I8 | LIGHTING | I6, I7, LIGHTING:WP2, LIGHTING:WP5 | Compose hybrid indirect light in the Tavern on Mac and Chrome. Swing a door, carry a torch, turn off a fixed lamp and change daylight. Inspect the first changed frame, reflection and subsequent motion for residual glow, double bounce, leaks and missing direct shadows. |
| I9 | BENCHMARKS | I2, B1 | Compare baking disabled, queued, active, interrupted and stuck under identical edit bursts. Measure command response, first playable, save-to-visible, capture delay, input-to-frame latency, frame tails, memory, disk and GPU pressure. Include a deliberately competing worker to prove detection and automatic suspension. |
| I10 | GAME-SDK | I1, I2, I9 | Expose eligibility, reasons, plan, request, status, cancel and inspection via the tool and MCP. Return a job reference immediately. Show the effective mode and why a bake was skipped. Support staged comparison, activation and rollback of approved products. Verify no bake starts during ordinary creation, save, play, test, export or agent simulation. |
| I11 | CONTENT-LOOP | I6, I7 | Compress and stream maps and probes with versioned region products. Test eviction, return, a missing neighbour, a superseded upload and memory pressure. Verify first-frame fallback, atomic publication and retirement. Bound upload work and report decoded residency separately from transfer size. |
| I12 | PLAY-REVIEW | I8, I10, R3 | Compare dynamic, baked and hybrid takes, visualise chart density, probe leaks and invalid regions, and resolve a marker to its exact lighting product and mode. Retain the original for rollback. A missing candidate never blocks the live view. |
| I13 | BENCHMARKS | I9, I11, I12 | Repeat the iteration tests with real baking and product activation on Mac and Chrome. On each target compare quality, timings, startup, download, sustained power where measurable and memory. Prove selection with one useful case and one rejected candidate. Revert the choice without changing authored lights. |
| I14 | GAME-SDK | I10, I13, W1 | Select stable parts of a small engine-owned settlement and keep moving vegetation, sky and weather live. Move a group of instances during baking. Check immediate play, affected neighbours and rejection of the old job. Keep products game-local. |
| I15 | LIGHTING | I8, I11 | Prepare optional lighting scenarios for fixed day, night and power-loss states. Verify compatible transitions, peak memory and changed geometry. Refuse an incompatible blend and fall back to live lighting between unsupported states. A moving Sun requires no scenario library. |
| I16 | GAME-SDK | I13, H24, CONTENT-LOOP:WP17 | In a streamed Village break a wall while a bake is pending, move away and return. Confirm the new opening admits light immediately, stale shadows never reappear and rollback restores the matching lighting revision. Run with a tiny fixture independent of the full world generator. |

**Iteration test.** Alternate baseline and candidate runs with the same edits and device load, including
an idle bake interrupted by active play, rapid agent saves and a first launch with an empty cache.
Count frames missed and report median and tail latency against repeated baseline variation. Any wait
on a bake is a failure. Any reproducible regression disables the competing path until corrected.
Where measurements cannot establish isolation, prefer no local bake. Run I9 with a controlled worker
before allowing automatic scheduling. Repeat with the actual worker in I13 before enabling local
automatic baking on a device. A job that never finishes must still leave development fully usable.

## Effects that games can reuse

[Particle spray](../plans/PARTICLES/PLAN.md) already has GPU births, lighting and thinning in its plan.
WATERS:WP38 and WATERS:WP40 own splash and breaking-wave use. Keep the existing cheap analytical
particles. A reactive effect needs separate state and cost, with no simulation authority.

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| E1 | PARTICLES | PARTICLES:WP1, PARTICLES:WP2 | Expose seeded bursts, rates and lifetime curves for size, colour, opacity and light response. Compare the same held tick with sparks, smoke and a fire plume. Show birth counts and dropped work under the budget. |
| E2 | PARTICLES | E1 | Add optional bounded turbulence and vector fields. Compare a leaf, dust and glowing insects in still air and a gust. Test pause and resume, camera changes, clipping against scenery and a lower-cost preset. |
| E3 | PARTICLES | E1 | Let an impact spawn bounded mesh debris and secondary sparks. Test a floor hit, a miss and a forced overflow. Cap child depth and count. Disabling reactive collisions leaves game impacts unchanged. |
| E4 | PARTICLES | E1 | Render projectile trails, ribbons and beams. Inspect a fast turn, teleport, view cut and termination. Demonstrate a spell and a weapon trail with different settings, without game-specific simulation code in the renderer. |
| E5 | GAME-SDK | E3, E4, ANIMATION:WP7 | Connect a footfall, hit and explosion to authored effects and sound. Match event identities across a correction, replay and a skipped frame. No duplicate burst, hit damage or sound. Inspect dust and a splash against the underlying surface. |

## Sound in space

Build on [placed voices, distance attenuation, compressed music and synchronised layers](../plans/AUDIO/PLAN.md).
C11 keeps queries outside the sound callback and defines listener and interruption policy. Use offline
buffers for reproducible measurements and actual output for listening judgements.

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| S1 | AUDIO | AUDIO:WP1, AUDIO:WP5 | Route speech, effects and adaptive music through named buses with gain, ducking and one filter. Compare a reference mix during overlapping dialogue and a music transition. Bypass retains existing levels and phase. |
| S2 | AUDIO | S1, SIM-3D:WP3 | Move between rooms and close a door. Compare direct sound, diffraction via the opening, reverb tail and occlusion. Test unloaded geometry separately from a clear path. Listen for clicks while crossing and verify no scene query runs on the mixer thread. |
| S3 | AUDIO | S1 | Pass a moving source in front of and behind the listener. Compare stereo and optional headphone HRTF spatialisation, distance and Doppler. Check stationary pitch, teleport, listener switch and unsupported-device fallback. |
| S4 | AUDIO | S1, AUDIO:WP6 | Stress priority and virtual voices during a crowded encounter. Resume a distant loop at its expected phase, keep speech intelligible and start long music before full download. Test interruption, bounded buffering and starvation without blocking a frame. |
| S5 | GAME-SDK | S1, U1 | Select a localised line, voice and timed captions. Switch language with a missing recording, seek through a line and resume after interruption. Check fallback text and one playback per event. Story, writing and recorded performances stay in the game. |

## 3D games through the public SDK

Build small external programs against the proposed calls before committing the interface. Use the existing
[starter](../plans/CREATOR/PLAN.md), [terrain and river sequence](../plans/GAME-SDK/PLAN.md) and
[forest goal](NEXT-GOAL-FOREST-SHOWCASE.md). Keep templates as working examples. Add a reusable
engine primitive only where a second consumer needs it or the engine alone can provide it.

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| G1 | GAME-SDK | GAME-SDK:WP4, GAME-SDK:WP16, GAME-SDK:WP17 | A public-docs-only agent starts a first-person walk with input, ground, interaction and a headless checkpoint. Run on Mac and Chrome without an engine checkout. Offer third-person framing once K1 lands. |
| G2 | GAME-SDK | G1, GAME-SDK:WP70, ENVIRONMENT:WP1, ENVIRONMENT:WP2 | Default outdoor example combines physical sky, Sun, moving cloud, river, rain and wetness. Inspect shadows, reflections and exposure at dawn, noon, sunset and night in motion. A fresh game can change weather without hand-wiring render passes. Repeat with K3 when available. |
| G3 | GAME-SDK | G1, W1, GAME-SDK:WP78, GAME-SDK:WP81, GAME-SDK:WP82 | Turn the engine patch into an explorable open-world starter. Reverse a cut tree, change a path and show collision and navigation overlays explaining a failed walk. Reuse an existing region edit and public placement queries. Extend to eviction through W5. |
| G4 | GAME-SDK | K1, G1, A2 | Build a third-person starter with a climb, a reach and an obstructed turn. Swap a rig and change one action using only the book. Verify contacts, camera recovery and gesture timing with a minimal test. |
| G5 | GAME-SDK | G1, LIGHTING:WP2, LIGHTING:WP5 | Supply an architecture starter with exterior daylight, an interior and selectable materials. Compare a window, reflective display and dark corner. Ensure switching a material affects only the intended object. |
| G6 | GAME-SDK | H11, H17 | Drive a physical vehicle on a short course using two game-owned steering laws. Compare braking, suspension travel, traction and lap results. Repeat on the guided course when SIM-3D:WP6 is available. Preserve the [racer's](NEXT-GOAL-RACER-GAME.md) ownership of handling. |
| G7 | GAME-SDK | GAME-SDK:WP4, NAVIGATION:WP7, NPC:WP2 | A strategy starter selects a group, sends it around an obstacle and reports a blocked order. Render the same selections from above and replay them without graphics. Test ownership and selection under two competing orders. |

## First-class 3D physics

[Decision 11](../plans/VISION.md#first-class-3d-physics) brings this entire section into current scope.
The order below reflects technical dependencies. No further scope decision is needed for ragdolls,
vehicles, deformables or destruction. The [2D solver](../plans/SIM-2D/PLAN.md) proceeds independently.

### Who owns motion

- Keep [SIM-3D](../plans/SIM-3D/DESIGN.md) responsible for collision shapes, filters, spatial queries,
  terrain and kinematic movement. Preserve the existing query-only path and its results. Register
  dynamic bodies once so rays, movement and the solver see the same shapes at a named tick.
- Follow [C03](CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6) and the
  [play systems design](modules/PLAY-SYSTEMS.md#p3-physical-representation-queries-and-environmental-exchange).
  Rules submit forces, impulses and requested motion. Physics solves once. Animation reads the
  result. Transfer control at a tick boundary. Never advance a body again for a camera, render
  frame or replay inspection. The game owns controls, damage thresholds and responses.
- Keep gameplay contacts, constraints, sleeping bodies and fragments on the portable rules path.
  Preserve complete state needed for the next tick, including persistent solver state or its
  deterministic reconstruction. Compare state and ordered events on Mac, Chrome and the iPhone
  simulator for the same build and inputs. The simulator proves function only. Rendering may add
  detail that no rule, collision query or network result reads.
- Partition independent groups of bodies that touch or share joints. Measure active pairs, constraints,
  iterations, memory, CPU time and replay cost with idle, dense and fast-moving scenes. Compare any
  parallel or accelerated recipe to the portable result. A lower visual setting cannot silently change
  gameplay contacts. Report capacity failures without committing partial state.

### A playable workshop first

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| H3 | DYNAMICS-3D | SIM-3D:WP2 | Run the same drop, offset impulse and two-body collision headlessly against a reference calculation. Compare viable solver options, including the existing design's Jolt and Rapier candidates, for numeric agreement, restore, native and WebAssembly support, licensing and step cost. Select a path or implement the missing portable kernel. Deliver a running trial and a decision. |
| H4 | DYNAMICS-3D | H3, SIM-3D:WP3 | Simulate static, kinematic and dynamic bodies with gravity, force, torque, impulses, mass, centre of mass and inertia. Check free fall, angular response, rotated compound shapes and invalid mass properties. Match a ray query before and after the move. |
| H5 | DYNAMICS-3D | H4 | Resolve sliding, rolling, bouncing and resting contacts on boxes, slopes and terrain. Vary friction and restitution. Compare a head-on impact with its analytic result, reverse insertion order and prove a sensor reports entry and exit without pushing. |
| H6 | DYNAMICS-3D | H5 | Stack crates, settle, sleep, wake one connected group with an impact and remove a support. Measure drift, penetration and energy over a long hold. Restore during contact and compare every subsequent tick, including event IDs. |
| H7 | DYNAMICS-3D | H5 | Use continuous collision detection for fast translation and rotation. Fire a ball at a thin panel, swing a blade past it and cross two moving bodies. Check a near miss, a short sensor crossing, earliest impact and bounded work on repeated impacts. |
| H8 | DYNAMICS-3D | H5 | Build fixed, ball, hinge, slider and limited swing-and-twist joints with drives and break thresholds. Test a door stop, a suspended load, a motor stall and a broken link. Check anchor error, forbidden rotation and one break event after restore. |
| H9 | SIM-3D | H5, SIM-3D:WP4 | Walk into a movable crate, ride a moving support and step off. Pass requested motion and contact constraints to the same physics step. Compare the stopped, sliding and freely pushed cases. Existing kinematic-only callers retain their old results. |
| H10 | GAME-SDK | H3 | Try the proposed 3D body API in two small Rust programs, a dropped crate and a pendulum. Cover creation, force at a point, joint limits, contact reads and removal. Review the call sites before freezing them. The trial may use a joint fixture until H8. |
| H11 | GAME-SDK | H6, H10 | Open a minimal 3D workshop through the public SDK and play the same stack headlessly, on Mac and in Chrome. Push a top crate off-centre, inspect velocities, normals, impulses and sleep, pause and reproduce the first fallen crate. Use primitive geometry and a fixed camera. No forest or character assets required. |
| H2 | GAME-SDK | H9, H11 | Grab a dynamic crate, carry it through a doorway and release it with momentum. Refuse an obstructed handoff without losing the crate. Compare swept contacts with the overlay and verify the character and the grab never both write the same pose. |
| H1 | GAME-SDK | SIM-2D:WP13, R2 | Retain the 2D stack and fast contact regression. Replay a marked failure with changed friction. This offers an independent comparison for the SDK and does not gate 3D. |

### Characters and vehicles

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| H12 | ANIMATION | ANIMATION:WP11 | Cook a reusable ragdoll rig for an existing test skeleton. Map bones to shapes, mass distribution, local joint frames, angular limits and self-collision exclusions. Show the overlay in two poses and diagnose an invalid axis or missing bone. Use no external body generator. |
| H13 | ANIMATION | H12, H8 | Transfer an animated runner to a full or partial ragdoll on impact. Initialise pose and velocities, retire overlapping character collision and map solved bodies back to bones. Drop down steps, hit a rail and sustain a second impact. Check continuity, joint limits, bounds and absence of duplicate impulses. |
| H14 | GAME-SDK | H13, H9, H11 | Recover face-up and face-down. Check support and clearance before restoring the capsule, block recovery under a low beam and retry after it moves. Resume locomotion, camera and navigation once. Save and replay during the fall and midway through recovery. |
| H15 | GAME-SDK | SIM-3D:WP3 | Supply a physical vehicle fixture with centre of mass, wheel positions, spring travel, controls and surfaces. Record a bump, split-grip stop, banked corner and airborne landing on a small independent course. Verify contact probes and units before coupling. |
| H16 | DYNAMICS-3D | H15, H5 | Apply suspension and damping forces at wheel contact points. Compare static sag to a reference load and measure settling after a bump. Unloaded wheels exert no road force. Test an uneven moving platform. |
| H17 | DYNAMICS-3D | H16, H7 | Resolve acceleration, steering, braking, lateral slip and combined traction. Compare grip and stopping distance on two surfaces, recover after a slide and check a high-speed barrier impact. Record wheel loads and slip so agents can tune handling. |

### Deformable bodies and destruction

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| H18 | DEFORMABLES | SIM-3D:WP2 | Run a pinned strand, a hanging patch and a compressed volume against fixed obstacles. Bound stretch, bending and volume error across solver settings. Reject degenerate elements. Check stable IDs, pause, restore and cost before coupling to moving bodies. |
| H19 | DEFORMABLES | H18, H8 | Suspend a rigid load on a rope over a support. Transfer tension to both ends once, check slack, stretch and collision, then cut the rope and replay the release. Preserve momentum and independent motion of each remaining segment. |
| H20 | DEFORMABLES | H18, H5 | Drape cloth over a moving body, attach a cape to a rig and drive it with the world's wind. Inspect folds, self-contact and penetration during turns. Compare attachment motion and cost at two detail levels. Check the collision surface again on an outfit change. |
| H21 | DEFORMABLES | H18, H5 | Compress, drop and release a deformable volume against a rigid object. Check recovery, volume loss, inverted elements and two-way impulses under a heavy load. Show the deformed surface, normals and bounds without changing authoritative motion at lower visual quality. |
| H22 | GAME-SDK | H19, H20, H21, H11 | Expose rope anchors, cloth pins and soft-body material settings to game code and inspection. Play three fixture scenes, change stiffness and compare constraint error and frame cost. Restore a coupled load from a snapshot. |
| H23 | CONTENT-LOOP | SIM-3D:WP3 | Cook a breakable wall and a bridge with stable fragment IDs, collision shapes, mass and bonds. Check intact versus aggregate mass and centre of mass, invalid bonds and reproducible recooking. Start with pre-fractured fixtures. |
| H24 | DYNAMICS-3D | H23, H7, H8 | Break bonds under a measured impact and recalculate which pieces remain supported. Test a weak hit, a local hole and progressive collapse. Replace intact collision atomically, conserve momentum through the split and keep cosmetic debris outside gameplay. |
| H25 | GAME-SDK | H24, H11 | Break a wall, walk through the opening and route a character around fallen debris. Inspect one event per break, dust and sound trigger. Reopen a save and verify that the same pieces still block passage. |

### Shared proofs

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| H26 | PLAYTEST | H11, H7, H8, P1, R2 | Generate seeded workshop trials varying impact, mass ratio, friction and joint limits. Flag tunnelling, unstable rest and invalid states. Replay a reduced failure in the playable build and copy a marker that resolves the exact contact and constraint. Compare per-tick results across targets. |
| H27 | SESSION | H6, H8, SESSION:WP3 | Correct a delayed two-player push on a jointed stack. Rejoin while a body sleeps. Compare confirmed contacts, warm-start state and the next tick after restore. Reject an incompatible physical scene. Keep prediction off for any unqualified coupled state. |
| H28 | CONTENT-LOOP | H14, H24, CONTENT-LOOP:WP17 | Carry a falling character and broken fragments across a region boundary. Delay neighbour admission and try to evict the supporting floor. Retain support or stop at the boundary, then return after eviction and verify pose, broken bonds and collision. |
| H29 | WATERS | H5, WATERS:WP5 | Float and tip a rigid crate using the existing physical water query. Apply buoyancy, drag and the identified disturbance once. Compare a calm-water equilibrium and a moving current, including a missing water domain. No duplicate integration or force from a rendered wave. |
| H30 | BENCHMARKS | H26, H27 | Measure the same empty, sleeping, active pile and dense joint scenes at increasing loads. Report timing distributions, pair counts, solver memory, snapshot bytes and replay throughput on Mac and Chrome, with functional simulator results. Retain headroom and failure cases separately from physical correctness. |

Each advanced fixture repeats the step, pause, save, reload and replay checks when it lands. Add its
worst interaction to the H26 trial set and H30 measurements as those tools become available. Verify
that a change to visual detail leaves game-visible state unchanged. Keep replay identity separate
from physical plausibility, which also needs reference solutions and independent motion review.

## Production and hardware

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| U1 | GAME-UI | GAME-UI:WP2, GAME-UI:WP4 | Resolve language, font fallback and scalable text through one semantic layout. Change a short prompt to a long translation and right-to-left text. Check focus order, clipping, contrast, labels, safe areas and keyboard traversal. |
| U2 | GAME-SDK | U1, GAME-SDK:WP15, GAME-SDK:WP49 | Rebind a controller, disconnect during a modal and reconnect on a different seat. Confirm prompts, focus, touch and keyboard fallbacks, persisted bindings and reduced motion. Report actual controller and accessibility bridge coverage per platform. |
| U3 | GAME-SDK | GAME-SDK:WP13, GAME-SDK:WP48 | Migrate one prior save across an asset rename. Interrupt the write and retry. A corrupt or newer save keeps its original bytes and gives an actionable explanation. Keep replay compatibility distinct from save migration. |
| U4 | CONTENT-LOOP | CONTENT-LOOP:WP12, C4 | Resolve a versioned optional content pack, compute changed downloads and stage a differential update. Test interrupted transfer, incompatible schema, tampering and rollback. The previous edition remains playable. Entitlements and store publishing stay outside the engine. |
| U5 | HOST | R1 | Produce a local crash or device-loss report with revision, last committed tick, frame and diagnostic codes. Kill a fixture during a write. Recover a readable prior record with no secret, private source asset or automatic upload. |
| U6 | BENCHMARKS | G2, APPLE-PRESENTATION:WP11 | Compare Apple tile with MetalFX and EDR, portable Metal and Chrome WebGPU on the same route. Stress constrained memory, texture fallback, quality transitions and sustained heat. Keep cold launch, thermal drift and actual display cadence separate. Record missing sensors. |
| U7 | GAME-SDK | U6, GAME-SDK:WP27 | Select an affordable graphics preset from device capabilities. Show the choice, change it and recover from an unsupported saved choice. Test a lower memory budget and record selected recipe, visible loss, hitches and residency. |

[Device qualification](../plans/VISION.md#where-it-runs) stays explicit. A simulator and a build check
cannot qualify hardware. Candidate follow-ons for the platform runtime owners, when targets and devices
are available, each repeat boot, input, suspend or device loss, memory pressure and the same playable
route. Start with **physical iPhone and iPad** (touch, rotation, thermals), then **Windows/DirectX and
Linux desktop** (AMD, NVIDIA and Intel samples, drivers and controllers), then **Android** (touch,
lifecycle and memory tiers). Record missing combinations. A storefront adapter needs a named distribution
target and separate release approval. No purchases, hosted deployments or device claims are implied.

## Measure speed and quality fairly

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| B1 | BENCHMARKS | GAME-SDK:WP45, GAME-SDK:WP90 | Time cold idea-to-playable and warm edits for a parameter, material, rule, shader and asset. Trace save, watch, compile, cook, publish and first changed submission. Include time to experiment, compare, diagnose, recover after rejection and present a playable result. Record model time, engine wait and human time separately. |
| B2 | BENCHMARKS | B1, R3, P1 | Measure restore, capture and simulation throughput. Report median, long tail, workers, resident bytes and repeated work. Identify the largest avoidable wait and give its owning module a bounded change. Repeat baseline and candidate in alternating order. Reject a speedup that changes outcomes, omits frames or lowers quality. |
| B3 | BENCHMARKS | G1, R6 | Define one portable scene, lighting intent, route, capture points, quality settings and target device. First reproduce in Thrum and one available peer. Measure startup, compressed download, CPU and GPU cost, frame times, memory, energy where available and independent visual judgement at comparable frame budgets. Record missing features and setup effort. |
| B4 | BENCHMARKS | B3, R4 | Ask fresh agents to make the steering correction and one scene edit from public docs. Use the same model, effort, context, task budget and acceptance criteria. Record attempts, first success, regressions, corrections, elapsed time and unfinished runs. Blind the playable comparisons where practical. |

Treat the original timing ideas as **questions**. Can a parameter change appear within 100 ms, a
comparison image within 250 ms, a restore within 50 ms, a rule within one second and a shader or
incremental asset within two? Can a specified simple headless case run at 1,000 times realtime?
Name hardware, work per tick, run count and whether throughput is aggregate. These figures are neither
results nor release gates. Use the [performance decision](decisions/PERFORMANCE-PHILOSOPHY-2026-11-06.md)
and [hardware decision](decisions/HARDWARE-NATIVE-ENGINE.md) for promotion. Reuse existing frame timings
and [V1 cost work](../plans/V1-FRAME-COST/PLAN.md). Compare ProMotion presentation, submitted frames,
browser callbacks and fixed-rate films only within their own measurement class.

B3–B4 form a repeatable comparison for Godot, Bevy, Three.js, Unity and Unreal where supported.
For Three.js identify the supporting game code. Compare native with native and browser with browser.
Keep unsupported cells empty and report versions, source assets, quality compromises, run spread and
manual intervention. Restrict results to the tested task. No rankings without equivalent measurements.

## Five proving scenes

Each row closes with a fresh agent using the public SDK and a reviewer playing the result.
Use small owned fixtures in the proving ground or the owning crate. Keep game rules local to each
fixture. Record exact inputs and a failing variant before the fix. The integration trials below
collect proofs across modules. They do not require one builder to implement the contributing features.

| ID | Owner | After | What would convince a reviewer |
|---|---|---|---|
| Q1 | GAME-SDK | G2, G3, W5, R5 | **The Journey.** Walk from a forest river to an exposed ridge and back through changed weather. Mark an obstructed path, retain one fir, edit local placements, leave and return. Verify identity, ground support, route and residency. Inspect shadow, reflection and detail transitions in motion. Repeat with a floating crate and a broken bridge after H29 and H28. |
| Q2 | GAME-SDK | G5, L1, L3, M1, M3, M4, S2, E1 | **The Tavern.** Enter from rain, shut a door and turn past fire, cloth, wet wood and glass. Check indirect light, smoke, the lamp behind the wall and the sound round the corner. Compare time and cost with each effect isolated. Repeat with the exposure chain when released. Add the H20 hanging cloth to the door test when ready. |
| Q3 | GAME-SDK | G4, A4, K2, R5, H14 | **The Adventurer.** Approach a ledge, climb, reach, swim, fall into a ragdoll on steps and stand up in a tight doorway. Check foot slip, hand contact, camera clipping and shot recovery. Repeat the matched facial close-up separately with the F2 and F4–F6 fixtures outside this body test. Combining rigs is a later trial. |
| Q4 | GAME-SDK | H2, H8, H19, H25, H26 | **The Workshop.** Carry a crate onto a suspended platform, swing the load through a breakable wall and fire a fast ball at the remaining stack. Reopen the last intact tick from a marker. Change one joint limit, retry and explain the different break from contact records. |
| Q5 | GAME-SDK | G7, P7, E5, S4, NPC:WP6, GAME-SDK:WP14, H13, H25, H27 | **The Battlefield.** Send hundreds of agents through a choke point under projectiles and join a delayed peer. Identify a blocked route, compare two spawn rules and replay a correction. Knock a character through a barricade. Inspect ragdoll poses, debris, trails, crowd costs, voice priority and confirmed state after correction. |

For each visual change, review the whole scene first against a named shipped reference at the
[project quality bar](../../ORCHESTRATE.md). Inspect ordinary movement, close-ups, difficult light
and transitions in Mac Metal and hardware Chrome. Use T2 still or fixed output for matched views and
realtime output for pacing. Report correctness, looks and device evidence separately under the
[maturity rules](MATURITY.md). A clean check alone proves none of the visual or hardware claims.

## Handoff to the change planner

1. Apply decision 11 to architecture rulings 38 and 44, the SIM-3D scope and assumption, the 3D
   exclusion in SIM-2D, SDK O4/O8/O14 and the ANIMATION exclusions for cloth and ragdolls. Keep
   historical quotes and completed query proofs intact. The early physics work needs its own ready
   stretch before the parked racer dependency. Reconcile the remaining map through the change planner.
2. Apply decision 12 to track 14, architecture decisions 87 and 89, the LIGHTING plan and design,
   and the baking exclusion in the lighting decision record. Keep decision 86's explicit feature
   opt-ins and the current dynamic GI sequence. Establish the contribution split and publication
   rules before a baked receiver ships. No existing dynamic package depends on the baker.
3. Agree ownership of solved poses, contact IDs, snapshots, animation handoffs, recorded frame identity,
   retained experiments and asset versions with producers and consumers. Keep one authority for each.
4. Give the playable workshop, ragdoll fall, creative tools, native rig and local import trials
   small checked items and reviewer inspections. Run design review before building. Add later
   stretches from measured gaps. Keep the larger outcomes visible when splitting the work.
5. Apply decision 13 across the graph. Every current engine trial must work without the future rows
   below. Preserve existing holds. If a concrete engine requirement would need an Environments change,
   document the missing operation against a minimal local example and continue unaffected work.
   Leave the external change for a separate decision.

## Future creation tools consolidation

**Outside current delivery.** The ten rows here are a later integration plan. Their prerequisites
describe ordering only if that effort resumes. Keep them out of the active module list, done-when
files, review queue and engine release criteria. No change to another repository is requested.

| Stage | Work and ownership | Evidence before progressing |
|---|---|---|
| Engine first | Thrum owns public SDK operations, cooking, simulation and presentation. Characters develops its humanoid and reconstruction work separately. Environments stays on its existing release. Thrum Assets remains independent. | All current engine checks run without the other repositories. No external milestone delays them. |
| Exchange files when integration resumes | Start with permitted, versioned exports. Compare the existing character and environment releases before changing any tool. Expose available single-asset, actor and world operations through the same Thrum tool and MCP, with standalone commands intact. | Record exact versions, supported operations and omissions. Check a static file when an optional tool is missing or incompatible. Prove each specialist install on its own. |
| Prove common work | Test a speaking actor and a stone bust from one source, a nonhuman object and a procedural fir. Compare cost, quality and rebuild scope with the existing paths. | Share an operation only once two consumers exercise it. A negative reconstruction result narrows its supported inputs while procedural generation stays usable. |
| Consolidate in `thrum-creation` | Bring over one component at a time with its history, tests, skills, exporter and notices. Keep the character, environment and single-asset commands independently installable. Extract common reconstruction, processing, evaluation and replay where proven. | Compare old and new builds on frozen inputs. Check changes of units, identity, animation, materials, contacts, cost and notices. Retain the old installers, commands, version locks and caches until clients can switch and roll back. |
| Switch clients deliberately | After parity and separate release approval, change a pinned client and repeat the standalone trials before wider adoption. | Revert the pin and reproduce the old build without moving private inputs. Preserve old entry points until clients migrate. Keep `thrum-assets` independently versioned and usable without either tool or the engine. |

### Shared asset creation

The [Characters roadmap](https://github.com/ryannel/thrum-characters/blob/aea0fa80320b2b00acdca3e7dacca23521936e15/docs/roadmap.md)
puts humanoids first. Its [seven-head study](https://github.com/ryannel/thrum-characters/blob/aea0fa80320b2b00acdca3e7dacca23521936e15/proof/80-surface/README.md)
fits static surfaces starting from a human mesh. Its [next experiment](https://github.com/ryannel/thrum-characters/blob/aea0fa80320b2b00acdca3e7dacca23521936e15/docs/sculpt-pipeline.md#first-engineering-brief)
asks which steps work on other shapes. [Environments](https://github.com/ryannel/thrum-environments/blob/e4c15f08f6a26645066175e9f93b6056c20e5931/docs/development.md)
already prepares families, materials and levels of detail. Its Blender operation joins supplied
volumes. Reconstructing a surface from observations solves a different problem. Keep both available.

| Work | What we can share | What needs specialist knowledge |
|---|---|---|
| Reconstruct a surface | Registered views, camera and scale estimates, visibility, outlines, depth and normals, geometry checks and error reports | Characters supplies anatomy, landmarks and the initial head or body. A prop can have a hole, several parts or unknown scale. Declare constraints per job. |
| Make a usable asset | Reuse proven mesh and map processing, previews, export checks and cost reports where the outputs agree | Characters fits animation topology, expressions, skin, hair and clothes. Environments grows plants, varies families, assigns support and wind response, and places them according to terrain and habitat. |
| Deliver and inspect | Versioned files, source relationships, permitted uses, dependency digests, measured cost and matched views | Each target prepares its own runtime products. Thrum owns cooking, simulation and rendering. The game selects versions. Only explicitly contributed and reviewed material enters Thrum Assets. |

A stump can use a reconstructed torn surface. A living fir needs branches, growing tips, foliage
distribution and wind response. A hybrid tree can reuse a sculpted root flare if its attachment
points survive growth and changes in detail. A ready asset can bypass both processes.

Start with files and a small versioned manifest. Record units, axes, origin, part IDs, bounds,
materials, source revision and which regions were observed, inferred or remain unknown where relevant.
Keep editable source separate from an optimised mesh with collision and detail levels. Preserve
specialist recipes and attachments alongside it. Keep raw observations and review records private
by default. A marker can resolve the placed instance back to the exact asset and derivation locally.

**Evidence from the external tools.** Characters owns the proposed asymmetric test piece with a
recess, hole and thin projection. Vary scale and camera count, reserve an oblique view from both
calibration and fitting, and count missing surfaces as well as errors. Compare a starting mesh with
the hole to one without it. Record recovery of a previously unknown opening separately from retaining
a supplied one. Repeat Orla and Arun as controls. A negative result limits the supported inputs.
Humanoid work, procedural growth and imports of existing files continue regardless.

### Later integration trials

The first comparison uses the [existing head](https://github.com/ryannel/thrum-characters#where-thrum-fits-in).
Use the [moving sample](https://github.com/ryannel/thrum-characters/blob/aea0fa80320b2b00acdca3e7dacca23521936e15/docs/character-portability.md)
when compatible native sources and the corresponding GLB are available. Repeat A1–A2 on a clothed
actor and test a second walk in Godot. Keep Unity and Unreal editor support untested until demonstrated.
The current study of static heads and the existing animated exports are separate baselines.

| ID | Owner | After | Outcome and acceptance test |
|---|---|---|---|
| C2 | CREATION-TOOLS | C1 | Search families by use, habitat, scale and cost where known. Distinguish dense source sculpt, ready GLB, recipe and composition, even when two use the same file extension. Resolve a local pack by digest and reject a tampered file. Open a finished asset in Blender without either builder. Test one source-only family that still needs generation. |
| C3 | CREATION-TOOLS | C2 | Generate seeded variants with materials, collision, bounds and detail levels. Compare silhouettes, roots and transition distances at the game's viewing scale. Inspect triangle, texture and memory costs. Produce an export with dependency notices and verify no private inputs or caches are included. |
| C5 | CREATION-TOOLS | C1 | Read a build plan and replay two approved recipes offline, one from saved views and one from a procedural seed. Verify zero new model, provider or agent review calls. Remove a required input, report the exact gap and finish independent work. Compare cold and resumed time, cache reuse, peak memory and cost per accepted result. Leave unknown costs explicit. |
| C6 | CREATION-TOOLS | C4, C5 | Stage a static object from a documented source without installing a character rig or a world builder. Compare the exported geometry and a held view after import. Reject ambiguous units and incompatible revisions. Preserve reported holes, unsupported regions and uncertainty. Open the portable product outside Thrum. |
| C7 | CREATION-TOOLS | C6, C3, R2 | Use one approved head sculpt as the source for a stone bust in a small procedurally planted clearing. Resolve a marker to the source revision. Move the bust, regrow the ferns, then change the stone finish. Check which work reran each time. Reuse the sculpt throughout, preserve the held tree and keep the last playable edition during failure or cancellation. Compare the actor only when its rig records the same source revision. Report transfer losses separately. |
| C8 | CREATION-TOOLS | C6, C3 | Compare an optional reconstructed stump to the existing procedural source under the same camera, scale and runtime budget. Inspect torn wood, openings, root contact, collision, distant silhouette and transition in motion. Record processing cost and losses from source to game. Keep the existing route if the candidate fails. Rebuild a live fir with reconstruction unavailable. |
| W2 | CREATION-TOOLS | C3, C4, W1, GAME-SDK:WP78, GAME-SDK:WP73 | Replace lower-level adapter calls with public authoring operations. Stage the River Bend glade, hold the chosen fir and boulders, change canopy and ferns. Compare a cold build, reused and changed pages, transforms and look from the same view. In Cinder Reach retain a thermal collector and basalt columns, thin the canopy and add glass rosettes. Historical page counts are a comparison point only. |
| W3 | CREATION-TOOLS | W2 | For each ecology generate without Thrum installed. Deliver the same staged revision through each adapter and walk it with each actual controller. Import a static glTF patch in another viewer. Check landmark coordinates, controller access and collisions. Record water, wind and detail differences. Keep evidence of actual play distinct from headless import. |
| F3 | CREATION-TOOLS | F2, C4, R2 | Stage, roll back and rebuild a permitted head offline from saved observations. On a pinned face.glb check metres, four joints, 52 public controls, fitted correctives, 12 clips and PBR textures against its manifest. Play smile and speech in Thrum, the source viewer and standalone Godot. A marker reopens the same actor, clip, time and view. Report losses independently by adapter. |
| F9 | CREATION-TOOLS | F2, F8, C4, R2 | Compare one rise, walk and spoken close-up from a single revision in native Thrum, plain Three.js and standalone Godot. Mark foot contact, lip closure and smile. Swap a sleeve and groom, replay and record per-target losses. Compare enhanced playback separately. Repeat on a contrasting build and a held-out actor as available. |

Use the [existing stump conversion](https://github.com/ryannel/thrum-environments/blob/e4c15f08f6a26645066175e9f93b6056c20e5931/factory/scripts/grove/windbreak.mjs)
as a baseline. It expects a specific mesh layout. Check a portable conversion before claiming that
arbitrary sculpts work. Keep expensive generation out of save, cook and play. Test repeated edits
against the B1 baseline. Suspend competing work, reject stale results and preserve the previous
version. A ready model and a procedural family must work with no reconstruction tools installed.
