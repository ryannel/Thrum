# Thrum module list

Active release priority is governed by [the north star](NORTH-STAR.md) (40 places, aimed at 22 January 2027); release
work comes before all other packages. [VISION.md](VISION.md) owns the goal, [STATUS.md](STATUS.md) reports live
progress, [CONTRACTS.md](../design/CONTRACTS.md) owns shared invariants, and each module's `DESIGN.md` and `DONE.json`
are the authorities for its interfaces and `depends_on` edges. Historical track narratives (Tracks 1–13) and the
pre-cleanup change log live in Git history.

| # | Module | What it's for | Needs |
|---|---|---|---|
| 1 | PLATFORM-RUNTIME-IOS | The game runs on the iPhone simulator, through touch, rotation, backgrounding and graphics loss | |
| 2 | PLATFORM-RUNTIME-MAC | The Mac game recovers from graphics loss, qualifies motion on built-in ProMotion and lets agents run windows behind the owner's work on a chosen display | T2-CAPTURE WP0, APPLE-TILE WP3, plus TEST-SUPPORT WP7 for its WP4; APPLE-PRESENTATION WP21 for WP5 |
| 3 | T2-CAPTURE | Agents record exactly what the engine drew, as stills and motion, with nobody at the screen | PLATFORM-RUNTIME-MAC WP1, COOKED-DRAW WP1, then APPLE-TILE WP20, APPLE-PRESENTATION WP5 and WP18 and CONTENT-LOOP WP6 for WP6 |
| 4 | COOKED-DRAW | Cooked scenes draw on devices without GPU-driven draws, skip main-view work for off-camera static meshes, and light rock relief and cooked surface occlusion on Mac and in Chrome | PLATFORM-RUNTIME-IOS WP7 for WP1, CONTENT-LOOP WP11 for WP2, WP24 for WP7 and WP23 for WP4; GATE-TIME WP47, TEST-SUPPORT WP9, PLATFORM-RUNTIME-MAC WP12, REPO-RULES WP6, SIM-2D WP4, GAME-SDK WP46, CONTENT-LOOP WP12, WATERS WP41, CLOUDS WP48, MESH-SHADING WP4 and MATCH-HOSTING WP8 for WP8 and WP5; VEGETATION WP12 for WP6; T2-CAPTURE WP6 for WP10, GAME-SDK WP76 for WP11, ANIMATION WP15 for WP12; BENCHMARKS WP9 for WP14 |
| 5 | APPLE-TILE | Apple devices run their own frame recipe beside the portable one, with a native Metal step inside the frame | T2-CAPTURE WP0 and WP1, PLATFORM-RUNTIME-MAC WP1, COOKED-DRAW WP1; V1-FRAME-COST WP3 for its WP16; ATMOSPHERE WP19 and WP20 for WP17; APPLE-PRESENTATION WP24–WP26 and ATMOSPHERE WP21 and WP22 for WP18; APPLE-PRESENTATION WP2 and CULLING WP3 for WP20 |
| 6 | CREATOR | A newcomer starts a scene with one command, tunes it with controls, requests ambient and material occlusion on SkyGame, and sees where frame time goes, on Mac and in Chrome | APPLE-TILE WP3; ENVIRONMENT WP2 for forest controls in WP6; COOKED-DRAW WP8, GATE-TIME WP47, WATERS WP41 and CLOUDS WP48 for WP7; GAME-SDK WP85 for WP9 |
| 7 | APPLE-PRESENTATION | Sharp, stable images from upscaling, highlights brighter than SDR white, and a governor that holds the frame rate | APPLE-TILE WP0, WP2, WP3, WP11, WP12 and WP13; ATMOSPHERE WP12, SHOWCASE WP7 and V1-FRAME-COST WP4 and WP10 for its post-V1 WP17; V1-FRAME-COST WP3 for its WP20; APPLE-TILE WP17 for WP22; ATMOSPHERE WP22 for WP25; ATMOSPHERE WP31 for WP29; T2-CAPTURE WP6 for WP31 |
| 8 | ATMOSPHERE | One physical sky, Sun, haze, night and stars, which every other part of the engine reads, the air near the camera, where haze, fog and shafts of light are drawn, and the soft darkening where things meet the ground in shade | CONTENT-LOOP WP4 for its WP9 to pass the full check; APPLE-PRESENTATION WP3 and SHOWCASE WP9 for its WP6; APPLE-PRESENTATION WP7 for its WP12; V1-FRAME-COST WP3 for its WP16 and WP6 for its WP17; SHOWCASE WP7 and WP11 for its WP18; SHOWCASE WP10 for WP19, RIVERS WP18 for WP27; nothing for WP24, WP33 and WP28 |
| 9 | BASELINE-GUARD | A change that alters another module's exact reference images is found on main within about two hours and traced to the commit that made it | APPLE-TILE WP14, T2-CAPTURE WP5 and ATMOSPHERE WP17 for its WP4 |
| 10 | CULLING | Only what the camera can see is drawn, decided on the GPU | APPLE-TILE WP2, BASELINE-GUARD WP1, plus TEST-SUPPORT WP7 for its WP4; COOKED-DRAW WP10 for WP5; BENCHMARKS WP9 for WP6 |
| 11 | EFFECT-GRAPH | Sea, clouds and sky run their own simulation and drawing steps inside the one frame, and answer a game's questions every tick even when a frame is skipped | APPLE-TILE WP2 and WP3, APPLE-PRESENTATION WP2, BASELINE-GUARD WP1 |
| 12 | CONTENT-LOOP | Edited meshes, textures and volumes appear in the running game without a stall | Nothing for its WP4; APPLE-PRESENTATION WP2 and WP3, EFFECT-GRAPH WP2, CULLING WP3; APPLE-TILE WP3 and CULLING WP3 for its WP9; SHOWCASE WP8 and WP17 and SIM-3D WP3 for route streaming in WP10 |
| 13 | SHOWCASE | The V1 exit, then the first release's two teaching demos, its film and the licences of what it publishes | CONTENT-LOOP WP2 and CULLING WP3 to start; ATMOSPHERE WP10 for the populated valley's motion review; APPLE-TILE WP12, APPLE-PRESENTATION WP11, ATMOSPHERE WP6 (which closes G3s) and CONTENT-LOOP WP3 and WP6 for the three rows from one command; ATMOSPHERE WP18 for WP10 and the final look, CONTENT-LOOP WP9 for WP10's two close rocks; BASELINE-GUARD WP5 for the main check repair, PLATFORM-RUNTIME-MAC WP3, CREATOR WP3 and APPLE-PRESENTATION WP18 (output-scale reporting) as well to close; ATMOSPHERE WP19 and WP20, APPLE-TILE WP17, APPLE-PRESENTATION WP21 and WP22 and PLATFORM-RUNTIME-MAC WP5 before the WP8 sitting; APPLE-PRESENTATION WP24 and WP25, ATMOSPHERE WP21 and WP22 and APPLE-TILE WP18 before the final visual retake; after the exit PLATFORM-RUNTIME-WEB WP5 for WP19, PLAY-REVIEW WP3 for WP21, APPLE-PRESENTATION WP17 for WP17 |
| 14 | SEA | The wind's waves, from glassy calm to gale: one wave field that every body of water reads | Nothing to start; EFFECT-GRAPH WP2 for the field on the GPU |
| 15 | WATERS | Sea, shore, lakes and ponds as one water: drawn, lit, floated on, stirred and foaming, breaking on its beaches, mirroring the land, seen from beneath and lit there by the Sun's net and shafts, with a place made for rivers and puddles | SEA WP1 to start; SEA WP2, EFFECT-GRAPH WP3, ATMOSPHERE WP5 and WP9 and CREATOR WP1 for its first frame; CONTENT-LOOP WP1 for foam; APPLE-PRESENTATION WP3 for the whole range in motion; SCENE-VIEWS WP3 for mirrored scenery; EFFECT-GRAPH WP6 for floats in the surf with the game running; EFFECT-GRAPH WP7 for the Sun's net and shafts under water; APPLE-PRESENTATION's governor and MetalFX work packages to close; PARTICLES WP1 for hull spray and splashes and WP2 for spray off breaking waves; RAY-TRACING WP8 for reflection by ray, RIVERS WP18 for graded reflections and surveyed surface cost; GATE-TIME WP47 and CLOUDS WP48 for WP53; PUDDLES WP10 for WP55 |
| 16 | SCENE-VIEWS | The scene is drawn a second time from another viewpoint, so water can mirror hills and trees the camera cannot see | CULLING WP1, ATMOSPHERE WP5 and EFFECT-GRAPH WP3; T2-CAPTURE WP6 for WP6 |
| 17 | CLOUDS | Clouds, mist and fog shade and light the world from a clear sky to overcast | Nothing to start; EFFECT-GRAPH WP2 and WP4 and ATMOSPHERE WP5 for its shade; EFFECT-GRAPH WP3 for its first frame; CONTENT-LOOP WP1 for placed volumes, and DEAD-TOOLS WP5 for the record of the library it copies; APPLE-PRESENTATION WP3 and CREATOR WP1 for controls and motion; ATMOSPHERE WP8 for mist and fog; ENVIRONMENT WP3 for the WP42 dusk replay; WATERS WP8 for the sea; BENCHMARKS WP9 for WP56 and WP17; APPLE-PRESENTATION's governor and MetalFX work packages to close |
| 18 | RIVERS | Rivers and streams that run down the land, swell with the lake that feeds them and carry what floats | WATERS WP1 for its flow on the CPU; WATERS WP9 for its first running stream; WATERS WP10 and WP16 to close the original slice, WP49 for River Bend, WATERS WP50, ATMOSPHERE WP24 and WP28 and CLOUDS WP51 for WP19 |
| 19 | PUDDLES | Wind-driven rain slants past shelter, splashes, darkens ground and moving boat decks, runs down slopes into rippling puddles, drips from trees and eaves after a shower, and leaves wet footfalls that change as surfaces wet or dry | WATERS WP1 for its puddles and wet ground on the CPU; WATERS WP8 for its first puddle; SHOWCASE WP5 for the valley; WATERS WP10, WP14, WP16 and WP33 to close the first slice; ENVIRONMENT WP2 for connected weather in WP10; WATERS WP36 and GAME-SDK-3D WP9 for WP15 |
| 20 | SIM-2D | Thousands of 2D bodies step identically on every device, and find neighbours and hits cheaply; 2D rigid bodies fall, collide, stack and rest | NPC WP13 for WP8’s bank replay |
| 21 | TRANSPORT | Two processes exchange messages over real internet protocols, one of them a browser | |
| 22 | RENDER-2D | Thousands of crisp sprites, drawn without paying for anything 3D, a dark 2D scene lit by its lamps, and shapes and particle effects a game draws with one call | EFFECT-GRAPH WP3 and APPLE-PRESENTATION WP3 to start; SIM-2D WP1 for its fifth work package; APPLE-PRESENTATION WP6 for its sixth; GAME-SDK WP3 for its ninth |
| 23 | SESSION | Two to four players share one run and keep seeing the same crowd, and a windowed game is stepped by its match | SIM-2D WP3 to start; TRANSPORT WP1 for its second work package and TRANSPORT WP2 for its socket work packages; RENDER-2D WP5 for its windowed match in WP7; DYNAMICS-3D WP5 and WP8 for WP11 |
| 24 | GAME-UI | Health bars, timers, menus and a join screen drawn in the game's own frame, text in a game's own style and font, and one iPhone shell for every game | RENDER-2D WP6 and APPLE-PRESENTATION WP6; GAME-SDK WP100 for WP8 and WP9, and RENDER-2D WP13 for WP9 |
| 26 | REPO-RULES | `./dev check` refuses the code shapes the code review found, bulk media leaves the checkout, names and layout are put right once, and Thrum's folders outside the checkout sit in one folder | Nothing to start; every other track 4 module's fixes, and track 6's, for the rename and the tidy-up |
| 27 | REVIEW-ENGINE | The review's findings in the simulation, the sea, cooked assets and the cooker are fixed, and the iPhone app gets the textures and buffers its hardware has | Nothing to start; REPO-RULES WP1 for its errors |
| 28 | TEST-SUPPORT | Engine tests share a GPU device opener and fixtures, report a missing GPU, and can wait for submitted work and step a resident world under load | REPO-RULES WP1 to start; HOST WP1, GAME-SPLIT WP2, ATMOSPHERE WP9, APPLE-TILE WP10, APPLE-PRESENTATION WP3, EFFECT-GRAPH WP3 and CULLING WP3 for the renderer's tests; GATE-TIME WP2 and WP6, DEAD-CODE WP2 and REVIEW-RENDER WP2 for adopting the test kit; nothing for the small target and the block on writing a test |
| 29 | REVIEW-RENDER | The review's findings in the renderer are fixed with no pixel changed: one writer for each light buffer, GPU records held by test, typed pass names, typed errors | ATMOSPHERE WP9, APPLE-TILE WP10, APPLE-PRESENTATION WP3, EFFECT-GRAPH WP3 and CULLING WP3 to start; REPO-RULES WP1 for its errors |
| 30 | HOST | The Mac window, the browser page, the iPhone app, captures and tests get their device and their fault, pause and recovery behaviour from one place, and a game is hosted through one contract | CREATOR WP3, APPLE-TILE WP10, APPLE-PRESENTATION WP3, EFFECT-GRAPH WP3, CULLING WP3, REVIEW-ENGINE WP1 and REPO-RULES WP1; PLAY-REVIEW WP1 for WP6 |
| 31 | GAME-SPLIT | The showcase game moves to its own repository and uses only the engine's public API, and the engine proves itself without it | REPO-RULES WP1 and TEST-SUPPORT WP1 to start; REVIEW-ENGINE WP3, CULLING WP3, EFFECT-GRAPH WP3 and APPLE-PRESENTATION WP3 for the boundary; HOST WP4 to cut the game free; SHOWCASE WP8 for the move; CLOUDS WP12, GAME-UI WP6, PUDDLES WP6, RENDER-2D WP5, ATMOSPHERE WP8, CONTENT-LOOP WP2, SESSION WP6 and TRANSPORT WP2 for the rename |
| 32 | RAY-TRACING | On the Mac, the Sun and lamps cast ray-traced shadows that are right at contact and soften with distance, props are grounded by ray-traced ambient occlusion, and a reflected ray sees the lit scene, which water uses for its reflections; a person turns them on with a launch setting, and where rays cannot run the scene draws shadow maps as today; where a device has no ray hardware, a compute tracer answers a lighting system's rays, in Chrome too | CULLING WP3 and CONTENT-LOOP WP2 to start; ATMOSPHERE WP5, APPLE-PRESENTATION WP3 and SHOWCASE WP5 for shadows; EFFECT-GRAPH WP3 and APPLE-PRESENTATION WP2 for soft shadows; SHOWCASE WP8 and ATMOSPHERE WP14 to close; LIGHTING WP2 for the compute tracer in WP11 |
| 33 | MESH-SHADING | On the Mac, cooked meshes are culled and drawn a meshlet at a time by the GPU's object and mesh stages, with no draw call for each meshlet, turned on by a launch setting and never by default | CONTENT-LOOP WP2 and COOKED-DRAW WP1 to start; SHOWCASE WP8 to close |
| 34 | GATE-TIME | A merge's check takes about five minutes where it took fifty: it runs only the fast tests its change can reach, side by side and each once, and the long tests and the whole workspace run on main after the merge | Nothing to start; TEST-SUPPORT WP2 for the runs that happen twice; TEST-SUPPORT WP6 for the guard rules; WATERS WP7 for the water scene's slow tests; REVIEW-RENDER WP2 for the reference tests; RENDER-2D WP18 for the doc tests a merge runs |
| 35 | DEAD-TOOLS | Scripts, benches and records that nothing runs or reads are gone and the check refuses new ones, no tool writes into `docs/evidence`, each module's record of what it copied is tracked in Git, and the maturity ledger is one short row for each capability | Nothing to start; TEST-SUPPORT WP2 for its WP4 |
| 36 | DEAD-CODE | Engine code that nothing calls is gone, and a scene contribution no longer writes empty methods | GATE-TIME WP1 to start; GATE-TIME WP6 for the contribution's defaults; WATERS WP7 for the water scene's settings; HOST WP3 for the game's projection; REVIEW-RENDER WP3 and GATE-TIME WP6 for the two helpers |
| 37 | GAME-SDK | A developer or an agent builds a 2D, a 3D or an online game in plain Rust against one documented crate, with one tool that makes, runs, reloads, traces, checks, exports and hosts it, and the showcase uses the same public SDK | Nothing to start: the owner approved its design on 27 November 2026. RENDER-2D WP7 for frame functions dressing moving sprites in WP3; SESSION WP7, WP9 and WP10 and PLATFORM-RUNTIME-MAC WP7 for a game played online with its declared player limit, local controller prediction and unattended Mac window launches under Screen Sharing; GAME-UI WP4 for menus and status displays and GAME-UI WP6 for the iPhone simulator; APPLE-PRESENTATION WP8 to WP12, RAY-TRACING WP6 and MESH-SHADING WP3 for 3D models that turn between ticks; SIM-3D and DYNAMICS-3D WP6 for 3D space, a 3D character that walks on the ground and `Level3d` collision in `physics3d::step`; AUDIO for sound, with its WP5 for music in layers; MATCH-HOSTING WP1 for a match found by an invite code and WP2 for the host exported for Linux; GAME-SPLIT WP4 for the showcase on the SDK; SIM-2D WP4 for the rules check of WP46, VEGETATION WP18 for WP89, PLATFORM-RUNTIME-MAC WP21 for the watched-window wake record of WP98; RENDER-2D WP13 for the fade and the backdrops of WP101 and WP102 in a lit scene; NAVIGATION WP7, NPC WP2, WP10 and WP11 and ANIMATION WP2 for WP35; further inputs for the parked observations in [track 15](#observations-for-the-parked-sdk-packages) |
| 38 | SIM-3D | A 3D game's characters and shots find what is near them, what a ray meets and where they are stopped, the same on every device, and a character walks over hills, steps and solid models | SIM-2D WP3; SHOWCASE WP8 and WP17 for guided movement in WP6 |
| 39 | AUDIO | A game's sounds and music are heard on the Mac, in Chrome and on the iPhone simulator, mixed in one place and never stalling a frame | SIM-3D WP3 for WP8 |
| 40 | V1-FRAME-COST | The shipped valley and exit cost less to draw at the 67% workload on the Mac and in Chrome | APPLE-PRESENTATION WP18, ATMOSPHERE WP12 and SHOWCASE WP7 to start; APPLE-PRESENTATION WP20, APPLE-TILE WP16 and ATMOSPHERE WP16 for WP7; SHOWCASE WP8 for WP9; BENCHMARKS WP9 for WP11 |
| 41 | MATCH-HOSTING | Friends play one match over the internet from an invite code: a small service starts a host for each match and tells a friend's game where it is | Nothing to start; GAME-SDK's hosted-play and export work packages for an SDK game end to end; the owner, for a rented machine |
| 42 | ENVIRONMENT | Watch the sky, rain, wind and light change together through a day | CLOUDS WP16 and ATMOSPHERE WP22 for the day, CLOUDS WP42 for the low-Sun bank, PUDDLES WP6 and WATERS WP9 for rain |
| 43 | TERRAIN | Walk from a mountain ridge down to a dressed riverbank | SIM-3D WP3, CONTENT-LOOP WP9 and COOKED-DRAW WP2 for the bare walk, then RIVERS WP5, WATERS WP9 and FOREST-ASSETS WP1; track 12 round one for WP5; T2-CAPTURE WP6 for WP6 |
| 44 | VEGETATION | Walk through windblown trees and ground cover and see the forest across the valley | CULLING WP3, CONTENT-LOOP WP9 and FOREST-ASSETS WP4 and WP5 for the walking stand, then FOREST-ASSETS WP2, TERRAIN WP2 and ENVIRONMENT WP1; TERRAIN WP5 for WP16–18; GATE-TIME WP47, TEST-SUPPORT WP9, PLATFORM-RUNTIME-MAC WP12, REPO-RULES WP6, SIM-2D WP4, GAME-SDK WP46, CONTENT-LOOP WP12, WATERS WP41, CLOUDS WP48, MESH-SHADING WP4 and MATCH-HOSTING WP8 for WP9, WP11, WP21, WP19 and WP12; T2-CAPTURE WP6 and TERRAIN WP6 for WP22 |
| 45 | FAUNA | A deer herd visits the river, takes turns to drink and bolts from a visitor, and hawks circle above | COOKED-DRAW WP1 and CONTENT-LOOP WP9, then FOREST-ASSETS WP3, ENVIRONMENT WP2 and TERRAIN WP2 for the first deer and hawk; NAVIGATION WP7, NPC WP5, ANIMATION WP8 and FOREST-ASSETS WP6 for WP3's herd and flock |
| 46 | FOREST-ASSETS | Builders turn selected forest assets into licensed deliveries visible in the engine | CONTENT-LOOP WP9 for the walking crowns and bank kit, FAUNA WP1 for the animal audition; ANIMATION WP8 for WP6's gaits and activities |
| 47 | SPLIT-SCREEN | Two local players steer, see and hear their own craft in one full-screen 3D game on Mac and Chrome | SHOWCASE WP8 and WP17 for every package; GAME-SDK WP15 for input, GAME-SDK WP18 and AUDIO WP4 for sound, GAME-SDK WP4, WP16 and WP17, CONTENT-LOOP WP10 and SIM-3D WP6 for the SDK client, APPLE-PRESENTATION WP17 for full-screen qualification |
| 48 | NAVIGATION | A game's characters find a way across the level, round what is in the way and through a gate that opens, the same on every device | SIM-3D WP5 to start; TERRAIN WP2 for the valley; CONTENT-LOOP WP10 for WP5 |
| 49 | NPC | Animals, enemies and rivals move as herds, flocks and crowds, take turns at the places they use, notice and remember what is near them, choose what to do and carry it out step by step | SIM-3D WP5 to start; NAVIGATION WP2 and WP7 for WP3's herd in the valley; SIM-3D WP6 for WP8's rivals on a course |
| 50 | ANIMATION | A character or animal changes pace, turns and climbs with feet that stay planted and meet the ground, a person moves from captured motion, waves and reaches, and thousands animate at once | FAUNA WP2 to start, SCENE-VIEWS WP5 for WP3 |
| 51 | PARTICLES | One 3D particle system for spray, splashes, directional sparks and lit blast smoke, with a scene flash on impact | EFFECT-GRAPH WP3, ATMOSPHERE WP5, APPLE-PRESENTATION WP3 and RAY-TRACING WP3 to start, DYNAMICS-3D WP3 for the first strike, DYNAMICS-3D WP4 and WP5 for the stack |
| 52 | PLATFORM-RUNTIME-WEB | Chrome submits the next scene frame as soon as a frame slot is safe to reuse, and a visitor's page loads a scene, offers a quality and shows a film where it can't run | WATERS WP41, CLOUDS WP48, CONTENT-LOOP WP12, MESH-SHADING WP4, MATCH-HOSTING WP8, GATE-TIME WP47 and GAME-SDK WP46 for WP2, after [round one](#river-bend-priority); CONTENT-LOOP WP24 for WP4; nothing for WP5 |
| 53 | LIGHTING | Shade takes the colour of what the Sun strikes beside it, a room is lit through its door, walls block lamps, wet ground and smooth metal mirror the scene, and leaves pass light, on the Mac and in Chrome | ATMOSPHERE WP14 and WP23 to start; RAY-TRACING WP3 for lamp shadows and WP8 for the room; RAY-TRACING WP11 for the room in Chrome, COOKED-DRAW WP11 for WP15–WP17; BENCHMARKS WP9 for WP18 |
| 54 | POST-PROCESS | The camera's picture: bright things bloom, the subject is sharp against a soft background, fast things streak, the picture adapts walking into a room, and a game gives it a colour grade | LIGHTING WP1 for the scene it is shown in; LIGHTING WP19 and ATMOSPHERE WP33 for WP7, whose curve WP4 follows; LIGHTING WP2 for WP6 |
| 55 | DYNAMICS-3D | A 3D game's things fall, collide, stack, hang from joints, ride on springs and break apart, the same on every device | SIM-3D WP2 to start; SIM-3D WP7 for vehicles, ANIMATION WP12 for the ragdoll, CONTENT-LOOP WP25 for breaking |
| 56 | DEFORMABLES | Ropes, cloth and soft bodies deform, meet the world and pull on what they are tied to | SIM-3D WP3 to start; DYNAMICS-3D WP4 and WP8 to pull on bodies |
| 57 | LIGHT-BAKING | An agent bakes the lighting that does not change, apart from the game, and nothing a person does waits for it | CONTENT-LOOP WP12 to start; CONTENT-LOOP WP26 and RAY-TRACING WP11 for lightmaps; GAME-SDK WP119 for its commands |
| 58 | PLAY-REVIEW | A designer and an agent look at the same turn of play: kept, pointed into with a pasted marker, compared and shared | GAME-SDK WP119 to start; PLAYTEST WP1 for the course |
| 59 | PLAYTEST | A game is played thousands of times with no window, variants are compared on the same seeds, and any result opens in the playable game | Nothing to start; PLAY-REVIEW WP2 to open a run |
| 60 | BENCHMARKS | The wait between an idea and a playable change, and what a scene costs, is measured so that two runs can be compared, and one command says which of two versions draws faster | Nothing to start; CULLING WP6 and COOKED-DRAW WP14 for WP10; PLAY-REVIEW WP3 and PLAYTEST WP1 for WP2, GAME-SDK-3D WP3 and PLAY-REVIEW WP5 for WP4, GAME-SDK-3D WP9 and APPLE-PRESENTATION WP11 for WP6, PLAYTEST WP9 and SESSION WP11 for WP8 |
| 61 | GAME-SDK-3D | Starters, follow and sequenced cameras, workflow trials and the five proving scenes for 3D games on the public SDK | SIM-2D WP13 and PLAY-REVIEW WP2 to start; GAME-SDK WP13, WP48 and WP50 for WP2; GAME-SDK WP4, WP16 and WP17 for WP3; GAME-SDK WP17 and SIM-3D WP4 for WP4; further inputs per heading in [track 15](#where-each-candidate-goes-track-15) |

Modules are listed in build order. Committed world state and the tick page live in `thrum-core`; input and replay in
`thrum-network` and `thrum-core`; game content stays in `examples/` or external game repositories, never in engine
crates.

## The first release

The owner adopted [the north star](NORTH-STAR.md) on 22 December 2026 (40 places, steady 60 fps on Mac and Chrome).
`BENCHMARKS` WP9 starts first because five release packages prove their gain with it. Active holds stay lifted on
`RIVERS` WP17–WP19, `WATERS` WP36/WP49/WP50/WP53/WP55, `CLOUDS` WP56, and `ATMOSPHERE` WP24/WP28/WP33; `PUDDLES`
WP10–WP14, `PARTICLES` WP1/WP3–WP5, `ANIMATION` WP22, and `LIGHTING` WP8 remain with the visual-battery Codex session.

### Rulings for the first release

1. **The light step.** `LIGHTING` WP18 and WP19 edit the forward light step, Sun path files, and translucent closure
   sequentially; WP19 also updates the material record, wetness application, and `thrum-asset-gpu` placement/hook/crown
   impostor factors. `VEGETATION` WP15 shares the closure. `V1-FRAME-COST` WP11 edits only `wide_mapped_sun.wgsl` and
   `shadow.rs`. Whichever lands second rebases onto `main` and repeats its image comparison.
2. **Sun shadow passes.** `ATMOSPHERE` owns cascades; `COOKED-DRAW` WP14 supplies per-pass caster lists and marks any
   skipped layer as not drawn (never empty).
3. **Display curve.** `POST-PROCESS` owns the display curve from WP7 on; `APPLE-TILE` keeps the display pass and
   `APPLE-PRESENTATION` keeps headroom reporting.
4. **New defaults vs. registered baselines.** `LIGHTING` WP19, `ATMOSPHERE` WP33, and `POST-PROCESS` WP7 change defaults
   for new scenes only; every [registered exact scene](#exact-baselines) keeps its explicit old setting so no reference
   moves unintentionally.
5. **Joint visual judgement.** `POST-PROCESS` WP7 judges the four lighting/tone changes together; any change that spoils
   the set returns to its owner rather than being tuned by WP7.
6. **Trials.** Where a package opens with a trial, a clear "no" passes; `main` stays unchanged and the place becomes a
   kept place.
7. **External River Bend repo.** Thrum changes no file in `/Users/ryannel/Workspace/valley-showcase`; it supplies APIs,
   pins, and release pages only.
8. **Land reflectance in `LIGHTING` WP19.** WP19 may edit grass/soil/sand/litter/leaf reflectance in five
   `examples/water` files (`island.wgsl`, `src/island.rs`, `src/island/rain_yard.rs`, `src/floating/draw/landscape.wgsl`,
   `src/floating/draw.wgsl`) and in `examples/v1-game/src/vegetation`, plus one opt-out launch switch (amending Track 14
   ruling 7 for WP19 only). `PUDDLES` WP10 shares the island files; whichever lands second rebases and keeps both.

## Active seam rulings

### Seam rulings for track 14

Lighting and camera ([LIGHTING-AND-CAMERA.md](../design/decisions/LIGHTING-AND-CAMERA.md)):
- **Screen-space bounce (`LIGHTING` WP1):** shares `ATMOSPHERE`'s occlusion gather (`synthetic/screen_occlusion`);
  `ATMOSPHERE` keeps occlusion value unchanged, `LIGHTING` owns bounce output, history, and light-step read.
- **Ray hit radiance & ray providers (`LIGHTING` WP2, `RAY-TRACING` WP11):** `raytrace/hit_radiance.wgsl` queries
  composed indirect light (probe volume when present, sky diffuse otherwise). Compute passes submit ray batches through
  `RAY-TRACING` (hardware ray queries when enabled, compute tracer elsewhere); per-pixel ray effects never fall back to
  the compute tracer.
- **Translucent cooked surfaces (`LIGHTING` WP3):** transmission amount/colour travel through `thrum-asset-gpu`
  placement/material records (`COOKED-DRAW` keeps ownership; existing hooks stay byte-identical).
- **Camera chain (`POST-PROCESS`):** sits between reconstruction and display pass reading scene-linear colour, depth,
  and motion without modifying frame contracts or history; WP4 adds the scene-luminance exposure meter.

### Seam rulings for track 15

Creative development, 3D physics, and optional non-blocking light baking
([NEXT-GOAL-CREATIVE-DEVELOPMENT.md](../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md)). Each state kind keeps one owner:

| State | Owner | Consumers |
|---|---|---|
| Dynamic body poses, velocities, contacts, joints, sleep | `DYNAMICS-3D` | `ANIMATION`, `SIM-3D` collider index, rules |
| Character kinematic pose | `SIM-3D` | `DYNAMICS-3D` (requested motion in same step), `ANIMATION` |
| Skeleton pose & ragdoll handoff | `ANIMATION` (hands pose/velocities to `DYNAMICS-3D` at tick boundary) | Renderer, `DEFORMABLES`, `GAME-SDK` |
| Contact & break events | `DYNAMICS-3D` | Rules, `GAME-SDK-3D`, `PLAYTEST` |
| Rope, cloth, and soft-body particles | `DEFORMABLES` | `DYNAMICS-3D` (applied once pre-step) |
| Recorded frame identity & drawn publication | `T2-CAPTURE`, `CONTENT-LOOP` WP6 | `PLAY-REVIEW` takes and markers |
| Recordings, saves, input traces | `GAME-SDK` | `PLAY-REVIEW` (points at them; no second format) |
| Retained experiments / headless trial results | `PLAY-REVIEW` / `PLAYTEST` | `BENCHMARKS`, `LIGHTING`, agents |
| Asset versions & bake products | `CONTENT-LOOP` / `LIGHT-BAKING` (`LIGHTING` admits per frame) | Streaming, breakables, takes, live lighting |

`DYNAMICS-3D` extends `thrum-sim3d` additively without altering existing vectors or query order. Capability modules add
their own public SDK surface and `docs/sdk/` chapters through `GAME-SDK`'s agreed extension points. External creation
repos (`thrum-characters`, `thrum-environments`, `thrum-assets`) remain outside active delivery.

## Exact baselines

Exact-image verification runs on `main` via `exact-images`; pre-merge checks run `scripts/exact_baselines.py guard`
against [.config/exact-baselines.json](../../.config/exact-baselines.json). See
[CONTRIBUTING.md](../../CONTRIBUTING.md#exact-image-baselines-and-the-reference-guard) for refresh rules. Active
pinned rulings:

<a id="ruling-on-the-filtered-sun-shadow"></a>

- **Filtered Sun shadow (`APPLE-TILE` WP21, 23 Dec 2026):** `exact-images` failed on `bbd50d17b` after Sun shadow
  filter edits (`914071927`). Only reductions of proven direct-Sun leakage on fully occluded receivers may refresh
  references (sunlit/unoccluded regions stay byte-identical; rounding alone authorises no change). Held exclusively for
  the visual-battery Codex session outside the 40 release places; repair, references, and registry merge together.

<a id="ruling-on-the-shared-receiver-light"></a>

- **Shared receiver light (`APPLE-TILE`, 20 Dec 2026):** commit `33d0b7320` unified opaque shading into `opaque_radiance`
  (minor Metal rounding differences on 43 approach-checkpoint pixels and dune-crest grazing angles). Authorised as a
  planned refresh rather than a revert.

## Owner decisions

Open owner decisions for active delivery live in [NORTH-STAR.md](NORTH-STAR.md#decisions-still-open) (public release
hosting/spend, Broadsides cloud-volume licence terms by 8 January 2027, whether the 60 fps first release starts racer
engine work, and rain-branch merge timing). Resolved historical decisions (1–100+) are preserved in Git history.

<!-- Preserved historical anchors (full pre-cleanup history lives in Git) -->
<a id="a-fixed-capture-that-stalls"></a>
<a id="a-frame-that-varies-under-load"></a>
<a id="build-order-after-the-v1-exit"></a>
<a id="faunas-boundary-revised"></a>
<a id="free-exploration-culling-skygame-contact-light-canopy-shadow-continuity-and-medium-rock-contact"></a>
<a id="ground-contact-for-shared-instances"></a>
<a id="held-open-for-after-v1"></a>
<a id="held-open-for-after-v1-cluster-level-of-detail-dynamic-gi-and-virtual-shadow-maps"></a>
<a id="interfaces"></a>
<a id="interfaces-track-11"></a>
<a id="interfaces-track-3"></a>
<a id="interfaces-track-5"></a>
<a id="interfaces-track-7"></a>
<a id="later-track-11"></a>
<a id="left-for-a-later-planner-track-14"></a>
<a id="left-for-a-later-planner-track-15"></a>
<a id="mechanisms-settled-here"></a>
<a id="module-planning-input-track-7"></a>
<a id="not-planned-in-track-6"></a>
<a id="observations-for-the-parked-sdk-packages"></a>
<a id="off-the-v1-path-track-7"></a>
<a id="proofs-run-once-on-main"></a>
<a id="river-bend-priority"></a>
<a id="rivers-and-puddles"></a>
<a id="row-base-colour"></a>
<a id="ruling-on-a-capture-that-drops-frames"></a>
<a id="ruling-on-atmosphere-m9"></a>
<a id="ruling-on-atmosphere-wp13"></a>
<a id="ruling-on-atmosphere-wp14"></a>
<a id="ruling-on-atmosphere-wp15"></a>
<a id="ruling-on-culling-m3"></a>
<a id="ruling-on-culling-wp6"></a>
<a id="ruling-on-exact-images-and-realtime-motion"></a>
<a id="ruling-on-native-mip-bias"></a>
<a id="ruling-on-relocated-references"></a>
<a id="ruling-on-the-chrome-day-sun-filter"></a>
<a id="ruling-on-the-exit-light"></a>
<a id="ruling-on-the-exit-sun"></a>
<a id="ruling-on-the-valley-fix"></a>
<a id="ruling-on-the-wasm-a-chrome-capture-runs"></a>
<a id="ruling-on-the-wp8-retake"></a>
<a id="scene-views"></a>
<a id="seam-ruling-for-atmosphere-wp12"></a>
<a id="seam-ruling-for-atmosphere-wp13"></a>
<a id="seam-ruling-for-atmosphere-wp14"></a>
<a id="seam-ruling-for-effect-graph-m4"></a>
<a id="seam-ruling-for-effect-graph-wp6"></a>
<a id="seam-rulings-for-clouds"></a>
<a id="seam-rulings-for-game-sdk"></a>
<a id="seam-rulings-for-game-ui"></a>
<a id="seam-rulings-for-puddles"></a>
<a id="seam-rulings-for-render-2d"></a>
<a id="seam-rulings-for-rivers"></a>
<a id="seam-rulings-for-scene-views"></a>
<a id="seam-rulings-for-sea"></a>
<a id="seam-rulings-for-session"></a>
<a id="seam-rulings-for-track-10"></a>
<a id="seam-rulings-for-track-11"></a>
<a id="seam-rulings-for-track-4"></a>
<a id="seam-rulings-for-track-5"></a>
<a id="seam-rulings-for-track-6"></a>
<a id="seam-rulings-for-track-8"></a>
<a id="seam-rulings-for-waters"></a>
<a id="session"></a>
<a id="sim-2d"></a>
<a id="the-atmosphere-as-a-whole"></a>
<a id="the-forest-valley-showcase"></a>
<a id="the-fourth-batch-from-river-gun"></a>
<a id="the-owners-request"></a>
<a id="the-second-batch-from-all-three-games"></a>
<a id="the-second-dogfood-round"></a>
<a id="the-third-dogfood-round"></a>
<a id="track-10-game-ai"></a>
<a id="track-11-water-to-the-bar-of-grand-theft-auto-vi"></a>
<a id="track-12-the-code-review-of-12-december"></a>
<a id="track-13-what-the-story-led-2d-game-asked-for"></a>
<a id="track-14-lighting-and-the-camera-as-one-design"></a>
<a id="track-15-creative-development-and-first-class-3d-physics"></a>
<a id="track-4-the-code-review-and-the-games-separation"></a>
<a id="track-5-ray-tracing-and-mesh-shaders-on-the-mac"></a>
<a id="track-6-the-cleanup-of-20-november"></a>
<a id="track-7-the-game-sdk"></a>
<a id="track-8-what-the-first-outside-game-asked-for"></a>
<a id="track-9-the-engine-for-the-racer"></a>
<a id="transport"></a>
<a id="v1-frame-cost"></a>
<a id="walking-scale-terrain-materials"></a>
<a id="water-as-one-system"></a>
<a id="where-each-candidate-goes-track-15"></a>
<a id="where-sea-and-clouds-are-finished"></a>
<a id="where-the-ports-readiness-conditions-are-met"></a>
<a id="who-judges-frame-cadence"></a>
