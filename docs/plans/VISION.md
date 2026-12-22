# Vision and scope document for Thrum

This is the owner's page: what Thrum is for, the V1 exit and how the owner wants to work. It was folded from
`docs/BUILD-PLAN.md` on 11 November 2026, when the plans took the orchestrate 1.7.0 shape. The build plan's wording is
kept wherever it said what is wanted. Its paragraphs on progress toward each milestone are gone, because
[the status page](STATUS.md) reports that now; `git show 42fdce97:docs/BUILD-PLAN.md` has the last copy.
[The module list](ARCHITECTURE.md) plans the work. [Contracts](../design/CONTRACTS.md) own invariants, and
[maturity](../design/maturity.json) keeps implementation, correctness, visuals and device results apart.

Only the owner changes the purpose or the V1 exit. No word-for-word request from the owner is on file for the
project as a whole, so nothing below is quoted as the owner's unless it names its source.

## The request

<a id="purpose"></a>

> Thrum is a native-first production Rust 3D engine and AI engineering showcase: exceptional performance and
> professional graphics for teaching demos on the owner's website, then games. Single-player fidelity leads;
> shared rules keep multiplayer additive. Native uses each device; Chrome runs portable WebGPU at showcase quality.

That is the build plan's purpose, as it stood on 10 November 2026. Later statements that changed or added to it:

- **6 November 2026.** The owner replaced numeric performance thresholds with three rules: design for speed up front,
  build with tripwires, tune later in a dedicated phase
  ([the decision](../design/decisions/PERFORMANCE-PHILOSOPHY-2026-11-06.md)).
- **6 November 2026.** Verified checkpoints are pushed to main, as a proof of concept.
- **10 November 2026.** Sea and clouds are to be finished and consolidated as Thrum modules. The V1 exit does not depend on them
  ([the module list](ARCHITECTURE.md#where-sea-and-clouds-are-finished)).
- **10 November 2026.** The next goal after V1 is [a swarm-survival test game](../design/NEXT-GOAL-SWARM-GAME.md),
  with 2D support and online multiplayer built up towards it. From that page: "A swarm survivor", "2D support in
  the engine" and "Multiplayer. Several players play together over the network."
- **15 November 2026.** On transport's timing, the owner: "it can come before V1 if we have space for it, but it's
  not urgent". Decision 1 read "transport stays after V1" until then. Transport is still no part of the V1 exit;
  [the module list](ARCHITECTURE.md#transports-timing) builds it when a builder slot is free.
- **25 November 2026.** The owner asked for a game SDK: "a high end, intuitive, expressive, readable, SDK that game
  developers can use to build new games. this should be what V1 uses ideally and what we will use to build the swarm
  game. It's VITAL that we get this right as it's the entire interface that developers and coding agents will use to
  build a variety of games. It's the front of the product we're building. So it needs to be as intuitive, well
  documented and easy to use as possible." Their decisions: "V1 first, Rust only, I'll approve the design." The V1
  exit does not wait for the SDK; the showcase moves onto it afterwards, and the swarm game is built on it.
- **1 December 2026.** Asked whether holding the display's full 120 Hz at full screen on the built-in display
  should stay a condition of the V1 exit, the owner said: "Move it after V1". The V1 exit no longer waits for
  full-screen 120 Hz (Apple presentation's WP17 and the frame-cost work it rests on); that work carries on straight
  after the exit, and its outstanding run is reported at the exit. The 67% output floor ("Optimise, keep 67%")
  still holds for it.
- **1 December 2026.** The swarm-survival game is built in its own repository, as an outside user of the game SDK
  would build it, from a separate session. Asked whether to retire Thrum's own Swarm module so only the new
  repository builds the game, the owner said: "Yes, retire it". Thrum no longer plans or builds the game; the
  game's findings about the SDK come back to Thrum as engine requests.
- **4 December 2026.** The owner chose an [original anti-gravity racer](../design/NEXT-GOAL-RACER-GAME.md) as
  the next game after the swarm game proved the engine. Building starts after SHOWCASE WP8. The racer is the
  showcase centrepiece, with two Xbox controllers in local split screen and playtests for fun. Its repository
  owns the game and consumes Thrum through the public SDK.
- **5 December 2026.** The owner put the [forest valley showcase](../design/NEXT-GOAL-FOREST-SHOWCASE.md) ahead of the racer and released CLOUDS, WATERS, RIVERS and PUDDLES for it.
- **20 December 2026.** The owner, in chat: "I think we're post V1 already. Let's get GI in now and just start
  fleshing out and polishing up Thrum. Please look at each of these feature requests holistically. Assess what
  fits in a modern powerful game engine, compare it to how unreal and unity or other major engines implement it
  and build in a cohesive design. Rejecting a feature as something the game will need to develop is a viable
  answer." The plans treat V1 as behind us: work no longer waits for the exit, and global illumination, which
  was left until after V1 on 17 November, is planned now with the camera's effects, translucent materials and
  glossy reflections as [one design](../design/decisions/LIGHTING-AND-CAMERA.md). The definition of the V1 exit
  in decision 1 is unchanged, and what the exit still owes is reported on [the status page](STATUS.md).

- **20 December 2026, creative development.** The owner, in chat: "We want to push hard on making this AI
  first and AI native. Trying to get that workflow working as FAST as possible so designers can work with
  their agents and iterate at incredible speed around concepts and ideas. Getting feedback both in a
  playable game but also in terms of balance simulations and simulated play tests, etc." Also: "I think
  this process is most effective when we give the AI agent and the human the same thing to look at when
  they are building." The owner wants "screen shots, recorded video and a visual portal where a human
  can go to explore" and says "we're not going to build a UI level designer for example."
- **20 December 2026, feedback.** The owner: "I think this can be as simple as a copy and paste reference
  to a point in the simulation." The designer talks to their agent in their existing conversation.
  Thrum provides a marker and an optional screenshot. In-engine chat, comment storage and integrations
  for individual agent harnesses are outside this workflow.
- **20 December 2026, open creation tools.** "I want to capture the AI native development experience,
  where the engine is thin and how we bring Thrum Environments into Thrum while keeping the assets
  separate." The owner is developing
  [Thrum Characters](https://github.com/ryannel/thrum-characters) separately and asks where it belongs.
  "I'm also trying to contribute to the community, so I think it's great if our world buider or character
  builder is usable for other game engines." The intent is open source. Repository moves, licence choices
  and publication are separate decisions.
- **20 December 2026, engine breadth.** Returning to the original comparison, engine gaps and AI-native
  workflow, the owner said "You had some real quality features and capabilities that we should build in
  here. Let's make sure this is  folded into modules and work packages in the plan where it aligns with
  out fuller understanding of what we're trying to build." The [delivery outline](#engine-quality-and-creative-tools)
  keeps both the game people experience and the speed at which they can change it in scope.
- **20 December 2026, first-class 3D physics.** The owner, correcting the proposed deferral:
  "3D rigid-body dynamics - no let's get this in. we need to build for 3d as a first class citizen and
  do it now. Same for rag dolls and all the rest." This supersedes the earlier exclusion of rigid
  bodies in 3D. The related work in that proposal includes joints, vehicle suspension and traction,
  ragdoll transitions, soft bodies, cloth, ropes and destruction.
- **20 December 2026, lighting.** The owner: "Yes, let's get baked and hybrid lighting into the plan
  as well. Dynamic by default and let the agents bake where it makes sense. I don't want baking to
  slow down the development experience at all."
- **20 December 2026, creation tools.** On the proposed split between Thrum, Thrum Creation and
  Thrum Assets, the owner said "I'm going to keep the character work going in it's own repo for now.
  Let's just have a plan for how to birng this together. Let's not do any work on environements for
  now if we don't have to. It sounds like we've got more than enough to do in the engine."

- **22 December 2026, the first release.** The owner was shown a draft of the first release and a whole-engine review, and
  answered "Adopt both". The task that followed was to adopt "the north star, including the five points from my earlier
  message, and have a planner add these speed and lighting fixes". The release is River Bend with two small teaching
  demos and a short film, aimed at 22 January 2027. [The north star](NORTH-STAR.md) holds its list, order, date and rule.
  Publishing, hosting, spending and licence terms were not approved with it.

## Why

A reusable engine that shows what AI-driven engineering can do: performance that uses each device's hardware fully,
graphics at the level of shipped high-end games, and a foundation that demos and then games are built on. The
first outlet is teaching demos on the owner's website.

The planner's summary of the build plan's purpose and the project settings' quality bar. Not confirmed by the
owner.

## Who it is for, and what they will be able to do

- **The owner** runs the V1 showcase on this Mac and in Chrome, and publishes teaching demos built on the engine.
- **A creator**, human or agent, starts a small scene from the public docs alone, tunes it with named controls
  and sees where frame time goes.
- **Game makers**, later: the engine holds no game types, and a game links only what it uses.

The planner's reading of the V1 exit and milestone G6. Not confirmed by the owner.

## Decisions

Each is carried from the build plan unless it names another source.

<a id="goal-and-exit-rule"></a>

1. **The goal and the V1 exit.** Make one frame fast and beautiful end to end, then widen. **V1 exit:** one
   reusable engine powers `examples/v1-game`, a single-player showcase on this M3 Max and its built-in 120 Hz
   ProMotion display, and the same scene in Chrome. It has physical sky, Sun and aerial perspective with time
   controls; cooked meshes/textures; live camera, lights and cascaded shadows; GPU culling; MetalFX, EDR and a
   quality governor; display-link interpolation; hot reload, profiler and native/browser demo UI. Keep 10,000
   entities and 1,000–2,000 movers as the representative scene. Headless corrected-run replay proves multiplayer
   fitness; transport is not part of the exit, and "can come before V1 if we have space for it, but it's not
   urgent" (the owner, 15 November 2026). A fresh agent builds a small scene from public docs alone. The initial
   60 Hz game clock is configurable, not an engine ceiling.
2. **When a milestone is reached.** Its outcome runs in the game on the named target, correctness, lifecycle and required
   oracle checks pass, `./dev check` is green, and independent code, evidence and agent visual review pass.
3. **Numeric performance and allocation figures serve as baselines.** The owner, 6 November 2026
   ([the decision](../design/decisions/PERFORMANCE-PHILOSOPHY-2026-11-06.md)). Design for performance up front;
   investigate visible stutter or hitches, about 25% comparable regression or unexpected scaling. Tune whole frames
   later.
4. **Visual work is judged in the running game** against an inspection list whose bar is set by shipped high-end
   games, and closes on a clean-context reviewer's pass. Acceptance never blocks other work.
5. **The order of milestones within the V1 exit is the agents' call.** From the project settings.
6. **Sea and clouds are finished as Thrum modules and are not part of the V1 exit.** The module list's decision,
   10 November 2026, from the owner's request that both be finished and consolidated. Adding them to the exit is
   the owner's call.
7. **After V1 comes the forest valley showcase, followed by the high-speed anti-gravity racer.** The racer is built in its own repository under the owner’s [4 December decision](../design/NEXT-GOAL-RACER-GAME.md). [Track 9](ARCHITECTURE.md#track-9-the-engine-for-the-racer) plans the engine capabilities.
8. **Working constraints.** Choose layouts, ownership, scheduling and hardware seams by best practice; reuse hot
   storage and one publication spine and job graph, with scalar references. Preserve admission validation,
   checked IDs, pipeline closure and history. Measure wins; keep function, visual and device evidence separate,
   one compact page per milestone. Shrink plan, ledger and evidence.
9. **V1 is behind us, and the engine is filled out and polished.** The owner, 20 December 2026: "I think we're
   post V1 already. Let's get GI in now and just start fleshing out and polishing up Thrum." A feature request
   is judged against what a modern, powerful engine ships, compared with Unreal, Unity and the other leading
   engines, and built into one cohesive design; "Rejecting a feature as something the game will need to develop
   is a viable answer." [Lighting and the camera](../design/decisions/LIGHTING-AND-CAMERA.md) is planned
   under it.

10. **Designers and agents iterate on the same game.** Start with a playable change, measure the wait,
    let the designer point back into the result and let the agent reproduce it. Keep the existing game SDK,
    dev link and game rules authoritative. Offer first-party creation through the same developer interface
    with public primitives for custom work. Keep Thrum Assets independently usable. The following delivery
    direction is a planning recommendation in response to the owner. It leaves the V1 exit and the order
    of the forest and racer intact.
11. **Start 3D physics now.** Build it alongside 2D. Keep existing queries and kinematic movement
    available. Make dynamic bodies, contacts, joints and the systems they drive part of the public
    SDK, with the same authoritative simulation in headless tests, play and replay. The 2D body
    packages, forest acceptance, guided racer and a finished human character are independent of
    this start. This changes the physics scope in [decisions 38 and 44](ARCHITECTURE.md#owner-decisions).
    Preserve the existing rules for cross-device agreement, authority and performance.
12. **Dynamic lighting by default.** Support baked and hybrid lighting as optional optimisations.
    Agents may prepare them where they help. Starting, editing, reloading, testing, capturing and
    playing a game must never wait for lighting to bake. Foreground work takes priority over every
    bake. This supersedes the exclusion of baking in [track 14](ARCHITECTURE.md#track-14-lighting-and-the-camera-as-one-design)
    and decisions 87 and 89. Keep existing opt-outs, dynamic GI work and unrelated holds intact.
13. **Build the engine first.** Characters continues independently in its own repository. Leave
    Thrum Environments as it is. Plan for [one future creation repository](#bringing-the-creation-tools-together)
    with independently usable tools and a separate asset library. Keep external adapters, shared
    generation and repository moves out of current delivery. Engine work must run with all three
    external checkouts absent. This leaves Thrum's runtime weather, vegetation, streaming, terrain
    and scene authoring work in scope.

14. **One release first, with a fixed list.** The first release is River Bend, two teaching demos, a lake's light and a boat's
    wake, and a short film of the working loop. The racer is next. It may ship before the 3D game SDK. It aims for a steady 60
    frames a second on this Mac, natively and in Chrome, and never below 30, at a quality the owner accepts. Full-screen
    120 Hz stays a later goal, so the forest milestone stays open. The list has 40 places. Something new comes in only when
    something of the same size moves to later and the owner approves the swap. A crash, or a visual finding of impact 4 or 5
    in a release scene, needs no swap. Release work gets builders, reviews and the graphics lock first. The owner, 22 December 2026;
    [the north star](NORTH-STAR.md) has the list.

### Lighting without waiting

The designer moves a wall and immediately sees the change under dynamic light. The agent can try a
bake of the stable parts of the scene, compare matched views and measure the benefit on each target.
If the designer keeps working, the bake yields. If the scene changes, stale lighting cannot appear.
When there is no spare capacity, leave the lighting dynamic indefinitely. No automatic bake on save.

Prove this by editing a gallery while a bake is stalled, carrying a torch through a hybrid-lit tavern
and breaking a wall in a streamed village. Compare edit latency and frame pacing against baking
disabled. A background job that makes iteration slower must pause or stay off on that device.

### First-class 3D physics

The first playable proof is a 3D workshop. Drop a crate onto a stack, push it off-centre, vary the
floor's friction, fire a fast ball through the scene and replay the impact from a saved tick. Expose
mass, inertia, forces, contacts, joint limits and sleep to game code and inspection. A bare-bones test
rig can fall down steps and recover before a production character is ready.

Start the solver trial, ragdoll rig, vehicle test course, deformable constraints and breakable
asset preparation in parallel. Integrate each as its inputs arrive. Carry the results into the
adventurer, battlefield and journey. Test a suspended load, a sprung vehicle losing traction, a
cloth drape, a compressible object and a breaking structure in motion. Each needs a reproducible
interaction, failure case, cost record and player-visible result. Keep the 2D workshop as a
separate regression test.

### Creative development after V1

Start playable review and headless experiments independently, using today's 2D SDK. Bring the
same workflow to 3D as the public SDK and streaming work land. Use small redistributable fixtures
for every engine check. Real projects belong to later integration trials under decision 13.

1. **Close the feedback loop first.** A fresh agent working from public docs changes a game, saves a
   baseline and gives the designer a playable comparison, stills and recorded motion. Try the
   [six-tick steering example](../sdk/agent.md#repeat-a-turn-from-the-same-tick) in Chrome. Keep the
   original for displacement, then measure overshoot on a course with a target and seeded gusts. Extend the
   tools page so the designer can explore, pause and copy a short plain-text marker for the moment,
   optionally pointing at a spot in the frame. The designer pastes it beside their own words in any
   agent chat and may attach a screenshot. A fresh agent with access to the project can resolve the
   marker through the Thrum tool alone. Keep the details with the retained take, including build and
   content revisions, seed, capture session and submission, drawn publication, tick pair and fraction,
   view, image extent and any selected point. Object identification is optional. Verify the marker
   survives reconnect and a failed edit. If the take is unavailable, say so without substituting a
   newer frame. Report uncertain hits and stale identities.
   Replay a recording under its original rules. Apply the same input plan to a compatible start under
   changed rules in a separate run, report divergence and retain both results. Revisit the view after
   correction. Switching playable versions leaves source edits intact. Keep development controls out
   of shipped games. Defer conventional editor work.
2. **Measure creative speed.** Time first playable, save to first changed frame, checkpoint restore,
   comparable capture and simulation throughput. Separate cold and warm runs, edit types, device and
   scene. Publish distributions and work repeated, then remove the measured bottleneck and repeat with
   equivalent content and correctness. Distinguish recorded playback from live cadence. Establish
   baselines before setting targets.
3. **Run experiments at scale.** Compare balance variants on paired seeds and inputs with the game's
   rules headless. Record outcomes, uncertainty, costs and failures. Explore uncovered routes and game
   states with scripted and goal-directed players. Separate privileged probes from player-visible tests.
   Reproduce a representative result and a failure in the playable build, let the designer take over,
   then keep the failure as a regression case. The designer judges fun.
4. **Make world edits possible through the public SDK.** On a small local patch, inspect geometry,
   terrain, placement, stable identities, ground support and collisions. Replace one placement rule
   through public operations. Keep a tree, edit a path, replay the walk and undo the change. The game
   owns its constraints, seeds, deliberate edits and budgets. Keep authoring tools out of cooked games.
5. **Prepare the engine for moving characters.** Test an animated face and a small native rig
   independently. Exercise expressions, skin, eye reflections, hair and swappable parts in motion.
   Check foot contact, lip closure and a paused outfit change. A copied marker recovers the revision,
   clip, time and view. Record unsupported controls and fallbacks. Use engine fixtures throughout.
6. **Accept portable content.** Inspect local source and product versions, digests and notices.
   Stage two editions, reject a broken cook and roll back without losing edits. The game retains
   control of its content. A finished model must work without any generator or catalogue service.
7. **Prove the engine in different games.** Use the same public interfaces to make a journey, a
   tavern, an adventurer, a workshop and a crowded battle. An agent should be able to inspect,
   change, replay and measure each one. The human can play each result and copy a marker.

### Bringing the creation tools together

This is the destination for a later planning change. No repository move or Environments work is
scheduled by this decision.

| Repository | Responsibility |
|---|---|
| `thrum` | Engine, public SDK, import, cooking, play, simulation, rendering and review. Agents use the tool and MCP, with public operations available to custom generators. |
| `thrum-creation` (future) | Independently installable character and environment tools, single-asset creation and portable exporters. Share proven reconstruction, mesh and material processing, evaluation and offline replay. Preserve specialist commands, recipes, skills and viewers. |
| `thrum-assets` | Independently usable, versioned models, editable sources, materials and recipes with provenance and notices. Contributions require separate review. Keep private inputs and game caches local. |

1. **Now.** The owner continues the [Characters roadmap](https://github.com/ryannel/thrum-characters/blob/aea0fa80320b2b00acdca3e7dacca23521936e15/docs/roadmap.md).
   Thrum develops against its own examples. Keep the existing Environments release usable as it stands.
2. **When integration resumes.** Exchange versioned files first. Compare an animated character in
   Thrum, Three.js and standalone Godot. Try the same sculpt as a stone bust, then test a nonhuman
   object. Check an existing procedural world in Thrum and Godot. Rebuild accepted recipes offline
   without new AI calls. Preserve dedicated procedural growth for trees and habitat rules.
3. **After two consumers demonstrate reuse.** Bring the creation tools together incrementally.
   Preserve existing entry points, pinned releases and separate installs. Verify matched outputs,
   costs, licences and rollback before switching defaults. Keep Thrum Assets separate throughout.

### Engine quality and creative tools

The proposal in `docs/design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md` maps this direction to candidate work
packages, owners, prerequisites and tests. Six proposed engine modules cover 3D dynamics,
deformables, light baking, play review, automated playtests and comparative measurements.
Reserve CREATION-TOOLS for the later integration. Issue no packages for it in this change.
Start the [3D physics work](#first-class-3d-physics) alongside retained turns, seeded trials, edit
timings, local content inspection and animation fixtures. The [module list](ARCHITECTURE.md) and
its done-when files describe the current queue. The following are proposed outcomes for the change planner.

| What the designer gets | Work to extend | First joint test |
|---|---|---|
| A physical 3D world from the first stage | [3D collision](SIM-3D/PLAN.md), dynamics, deformables, [animation](ANIMATION/PLAN.md) and SDK | Throw a crate, swing a load, knock down a character and replay the same contacts |
| A playable alternative in seconds, with a durable reference to a moment | [Game SDK](GAME-SDK/PLAN.md), [capture](T2-CAPTURE/PLAN.md), play review and iteration measurements | Correct overshoot after reconnecting, then share a clean browser build |
| Balance results with playable counterexamples | [Simulation](SIM-2D/PLAN.md), [sessions](SESSION/PLAN.md) and headless playtesting | Recover the precise failing seed and take control before the failure |
| A convincing 3D starting point and a world that survives edits | SDK templates, [content streaming](CONTENT-LOOP/PLAN.md), [navigation](NAVIGATION/PLAN.md) and [weather](ENVIRONMENT/PLAN.md) | Change a path through the forest, leave and return with the same tree, paint and collision |
| A face that performs and a character that moves with weight | [Animation](ANIMATION/PLAN.md), [cooked surfaces](COOKED-DRAW/PLAN.md), [movement](SIM-3D/PLAN.md) and the camera | Compare a facial performance, then test a reach and an obstructed follow camera independently |
| Beautiful interiors and outdoor scenes under changing light | [Lighting](LIGHTING/PLAN.md), materials, [post-processing](POST-PROCESS/PLAN.md), [particles](PARTICLES/PLAN.md) and [sound](AUDIO/PLAN.md) | Walk from rain into firelight and close a door. Inspect reflections, smoke, the light leak and the sound behind it |
| Lighting optimised without delaying edits | [Dynamic, baked and hybrid lighting](#lighting-without-waiting), offline baking, content delivery and agent comparisons | Start a bake, move a wall twice and keep playing. The older bake must never light the new room |
| Games that survive real players and real devices | [Input and access](GAME-UI/PLAN.md), saves, packaging, diagnostics and hardware trials | Reconnect a controller, recover an interrupted update and replay a crowded match under loss |
| Evidence of where Thrum helps | [Performance](../design/AI-PERFORMANCE.md), [native recipes](../design/decisions/HARDWARE-NATIVE-ENGINE.md) and comparative trials | Measure the same scene and the same agent task with costs, visible results and failed attempts intact |

Preserve the [lighting decisions](../design/decisions/LIGHTING-AND-CAMERA.md) as amended by decision 12, unrelated holds and
device limits. Keep creation tools available to agents through public interfaces.
Conventional designer editors, in-engine messaging and changes to other repositories stay outside this draft.

<a id="active-gate-order-and-budgets"></a>

## The milestones

The V1 exit is the release milestone reached through the milestones below. G0, G2S and G3a were reached
before the build began. For the others, [the status page](STATUS.md) reports progress in the modules named.

- **Integrity and baselines** (`milestone/integrity-and-baselines`, was G0). Real Metal regressions fail without a device; no successful skips. One baseline
  command records runnable rows and absent consumers. Shipping trees exclude SQLite and authoring.
  [Evidence](../../.orchestrate/evidence/v1-workload/G0-INTEGRITY-2026-11-05.md).
- **Simulation correctness** (`milestone/simulation-correctness`, was G2S). Typed shared and mutable queries, validated admission,
  trusted in-place rules under sparse undo, engine-owned publication, retained-input amendment and corrected
  replay, with complete authority-state equality against the straight corrected run. Never closed on a partial
  hash or an easier row. [Evidence](../../.orchestrate/evidence/v1-workload/G2S-PARALLEL-RESOLVE-2026-11-07.md);
  [recorded figures](../../.orchestrate/evidence/v1-workload/G2R-CONSOLIDATED-2026-11-05.md) are history.
- **Live scene** (`milestone/live-scene`, was G3a). Render, compute and copy closures execute in dependency order with
  culling, derived attachment ops, live camera, lights and cascades, reversed-Z `Depth32Float`, indexed draws and
  submitted transforms.
- **Frame runtime** (`milestone/frame-runtime`, was G3b). Display-link targets drive Mac, iOS and browser presentation; Mac runs
  world and render work off its main thread; GPU interpolation, late acquisition and a two-frame limit are shared.
  Modules: `PLATFORM-RUNTIME-MAC`, `PLATFORM-RUNTIME-IOS`, and the web shell.
  [Frame history](../../.orchestrate/evidence/render/V1-BOUNDED-FRAMES-2026-11-04.md) and wgpu allocations are baselines.
- **Sky and atmosphere** (`milestone/sky-and-atmosphere`, was G3s). Hillaire (2020) transmittance, multiple scattering, sky-view and aerial
  LUTs and Sun disk; physical illuminance drives lights and shadows; time controls span dawn through night. Follow
  the Broadsides reading map and the PD and CC0 rules. Module: `ATMOSPHERE`.
  The TAAU route proof on Metal and Chrome records sunrise shadows, the lookout depth edge and the aerial glow at
  sunset. The west-lookout crossing and exact disk match remain open. [WP6 builder evidence](../../.orchestrate/evidence/ATMOSPHERE/WP6/README.md)
- **Tile dataflow** (`milestone/tile-dataflow`, was G3t). One registry, graph-derived attachment storage, one split scene and
  output graph, G4's pre-tone colour and exposure input, and a prepared generation-owned native segment with its
  twin, under [the boundary record](../design/decisions/G3T-METAL-BOUNDARY.md). No raw or wgpu encoder splice and
  no rival queue; the complete native recorder stays later. Module: `APPLE-TILE`.
- **GPU culling** (`milestone/gpu-culling`, was G3c). Compute frustum and Hi-Z, GPU-written indirect counts, one indexed indirect draw per
  mesh and pipeline bucket, stable mesh offsets and compute-readable materials. Validate visibility and image
  equivalence; record full and partial-visibility cost and unexpected growth as tripwires. Module: `CULLING`.
- **Apple reconstruction** (`milestone/apple-reconstruction`, was G4). MetalFX, EDR and binary archives through the native boundary; the
  governor reacts to GPU, thermal and present evidence. Compare Apple tile and portable on this Mac with image
  tolerance and counters. No pipeline compilation during play. Module: `APPLE-PRESENTATION`.
- **Content-addressed loop** (`milestone/content-addressed-loop`, was G5). Stat cache, BLAKE3 CAS, aligned mmap products, glTF meshlets, KTX2 ASTC and BC7,
  atomic manifest, watcher and dev server. Keep only the runtime validation the game needs; shipping never links
  authoring. Prove visible asset edits without GPU stalls. Modules: `COOKED-DRAW`, `CONTENT-LOOP`
  ([design](../design/decisions/G5-CONTENT-ADDRESSED-LOOP.md),
  [evidence](../../.orchestrate/evidence/integration/G5-CONTENT-ADDRESSED-LOOP-2026-11-06.md)).
- **Creator experience** (`milestone/creator-experience`, was G6). Native and browser text, sliders, toggles and field overlays bound
  to typed parameters. One command produces a lit scene, sky, cooked mesh, camera and slider; diagnostics and hot
  reload support asset, shader and parameter edits. A fresh agent uses only public docs and the starter, builds a
  small scene without reading internals, and records friction. Keep that scene to about 100 game lines, report
  game lines and zero engine game types. See [the creator guide](../design/ENGINE-EXPERIENCE.md). Module: `CREATOR`.
  [WP1](../../.orchestrate/evidence/CREATOR/WP1.md) proves the shared Mac/Chrome scene route and live assets;
  [WP2](../../.orchestrate/evidence/CREATOR/WP2.md) and its [independent review](../../.orchestrate/evidence/CREATOR/WP2-review.md)
  prove the profiler. [WP3](../../.orchestrate/evidence/CREATOR/WP3.md) records the lead-commissioned fresh scene on Mac and
  Chrome, the documentation check, native mistakes and the attended window journey.
  The clipping and shadow-cascade overlays and parameter files as a cooked product remain unbuilt and outside
  the scope of G6.
- **V1 showcase** (`milestone/v1-showcase`, was G7). Assemble the exit scene on Mac Apple tile and portable and on Chrome portable. The fixed
  route passes correctness and agent visual review; record whole frames and visible stutter, startup and hitches.
  Native and web share scene and controls. Close with the visual digest, functional and platform status and the
  device runs owed. Module: `SHOWCASE`.

- **Forest valley showcase** (`milestone/forest-valley-showcase`, after V1). A misty mountain forest at sunset, a small flowing river and moving animals, built from high-end assets. The viewer controls weather, time of day and time-lapse. The whole running scene meets the shipped-game bar at display refresh on native Mac and Chrome. [Owner’s goal](../design/NEXT-GOAL-FOREST-SHOWCASE.md).

- **First release** (`milestone/first-release`, next). Visitors walk River Bend, change a lake's Sun and mist, steer a boat and watch a short film, in
  Chrome on the website and on the Mac, at a steady 60 frames a second and never below 30. Two release rounds of the visual battery in a
  row, each with two independent reviewers, find nothing of impact 3 or more. The owner approves publishing. [The north star](NORTH-STAR.md).

Engine capture for all of them is `T2-CAPTURE`.

## Not part of this

- **Before the exit:** transport and sockets, which the exit does not need and which may be built before it when
  there is space (the owner, 15 November 2026); sea and clouds; physical iPhone qualification; Android and
  desktop-high recipes; numeric performance tuning, which belongs to a dedicated AI performance phase that profiles
  whole frames, derives targets, and revisits retained commands, mapped uploads and complete native recording.
- **Not in the first release:** the racer, people, crowds, furnished interiors, 3D physics, baked lighting, online play and a finished
  3D game SDK ([what waits, and why](NORTH-STAR.md#appendix-everything-marked-later)).
- **After the first release:** more teaching demos, chosen one at a time: cloud formation, water and others under
  [the port decision](../design/decisions/SEA-AND-CLOUD-PORT.md).

<a id="parked-retained-in-git-history"></a>

Parked work is retained in Git: F3 limits and receipts, T2 retained-root proofs, N1 ledger and credit, publication
accounting, R0 exact predicates, R3 optics, moving shore, cohort cloud lab, and in-memory protocol hardening.
Retained-forward is parked at `a4b9da8`; split pre-submit at `30ae560`; nonlinear M-LUT layout at `11cb21e`
(`codex/g3s-multiple-layout`, mixed oracle accuracy). None is merged; the selected transport remains `e061671`.

## Must not change

- The purpose and the V1 exit, except by the owner.
- [The contracts](../design/CONTRACTS.md), except with their producers and consumers.
- Broadsides: it is read, never modified, and nothing is imported from it wholesale.
- No GPL or share-alike code or data.

## How it will be judged

Decision 2 defines when a milestone is reached. Visual work is judged as decision 4 says: in the running game, in words, against
an inspection list, never against target images. The bar is a shipped high-end game of the kind, such as sea and
wakes as in Sea of Thieves and skies as in Red Dead Redemption 2, smooth at the display's full refresh. At the V1
exit the outstanding physical-device runs are reported. The owner's own judgements are batched: owner review is
one window a day, and reports to the owner are asynchronous.

## Where it runs

- **The Mac is a real target:** this M3 Max, Metal, its built-in 120 Hz ProMotion display.
- **Chrome** runs the portable WebGPU recipe at showcase quality.
- **The iPhone 18 Pro simulator** proves build and link, lifecycle, input, surface and display-link function, never
  speed; a run fails if it cannot boot. No physical iPhone is available: do not ask or wait. Label Mac stand-ins
  **proxy** and never record them as iPhone results.
- CI remains manual-only, so `./dev check` must pass before a merge.

## How the owner wants to work

Work runs as [how work runs](../design/AI-DEVELOPMENT.md#how-work-runs) and [the project settings](../../ORCHESTRATE.md)
describe: one Codex builder unless the owner says otherwise, reviews on the other host, and verified checkpoints
pushed to main. Agents keep building and review visual output themselves. Ask the owner only for changes to the
purpose or the exit, spending, publishing, deploying, licensing or irreversible actions, and continue unblocked
work meanwhile.

## Still open

- **Publishing the first release:** where the pages are hosted, what may be spent and on what licence terms. The north star asks for the terms by
  8 January 2027 ([its open decisions](NORTH-STAR.md#decisions-still-open)).
- **Whether the first release is enough to start the racer's engine work,** which waits for the forest milestone.
- **The licence for code and data lifted from Broadsides.** Not decided yet; nothing is lifted until it is.
- **The purpose line still says "3D engine"**, and the 10 November goal adds 2D. Rewording it is the owner's.
- The rest of the owner's open decisions are listed in [the module list](ARCHITECTURE.md#owner-decisions).
