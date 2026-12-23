# Thrum module list

**The first release, 22 December 2026.** The owner adopted [the north star](NORTH-STAR.md): 40 places, aimed at 22 January 2027, with
the speed and lighting fixes of that day's review. Work in it comes before every other work package, and
[its section](#the-first-release) has the order, the rulings and what was dropped. Where this page puts other
work first, the north star wins.

**V1 is behind us, 20 December 2026.** The owner, in chat: "I think we're post V1 already. Let's get GI in now
and just start fleshing out and polishing up Thrum." `SHOWCASE` WP8, the V1 exit, is Done. Where this page says a
module is built "never ahead of a V1 work package", "beside V1" or "after the exit", read it as the history of
how the work was ordered: no work package waits for the exit now, and a `depends_on` is the only thing that
orders two modules. [Track 14](#track-14-lighting-and-the-camera-as-one-design) is the first work planned on
that footing.

**Creative development and 3D physics, 20 December 2026 (updated 22 December 2026).** The owner, as the lead gave it: "Ok fold this all
into the orchestrator plan", and on 22 December, asked whether `GAME-SDK` WP121 to WP147 should go into a
second module or stay in `GAME-SDK`'s queue: "Second module". [Track 15](#track-15-creative-development-and-first-class-3d-physics) applies
decisions 10 to 13 of the vision and scope document: seven new modules (rows 55 to 61, with `GAME-SDK-3D`
holding those 27 work packages), rigid bodies in 3D in
scope now, dynamic lighting by default with optional bakes that nothing waits for, and the creation tools
as a roadmap only.

**LIGHT-BAKING scheduling update, 20 December 2026.** [I4](LIGHT-BAKING/PLAN.md#wp3-a-coloured-corner-and-a-glowing-panel-are-baked-into-directional-lightmaps-without-seams-or-leaks)
supersedes row 57 for lightmaps. WP3 needs LIGHT-BAKING WP1 and WP2 and CONTENT-LOOP WP26.
The worker traces its snapshot independently of RAY-TRACING WP11, which serves live lighting.

**CONTENT-LOOP scheduling update, 13 December 2026.** This supersedes the SHOWCASE prerequisites
for streaming in row 12 and track 9. After WP12 and WP13, [WP14–WP19](CONTENT-LOOP/PLAN.md)
deliver world streaming for the external valley walk, then WP10 proves the two-player route.
Only WP16 needs another module, SIM-3D WP4 for character movement. NAVIGATION and SPLIT-SCREEN
still consume WP10. Their own schedules are unchanged.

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

Modules are in build order. Rows 1 to 13 are the road to the V1 exit, 14 to 19 are water and clouds, 20 to 24
are the 2D and online engine work, which is built beside V1, `TRANSPORT` last and only when a builder slot is free. Rows 26 to 31 are [track 4](#track-4-the-code-review-and-the-games-separation), the code review's fixes and the game's separation, built beside the rest. Rows 32 and 33 are [track 5](#track-5-ray-tracing-and-mesh-shaders-on-the-mac), ray tracing and mesh shaders on the Mac, built beside the rest and never ahead of a V1 work package. Rows 34 to 36 are [track 6](#track-6-the-cleanup-of-20-november), the cleanup of 20 November, built beside the rest by Claude builders. Row 37 is [track 7](#track-7-the-game-sdk), the game SDK, whose design the owner approved on 27 November 2026 and which is built beside the rest and never ahead of a V1 work package. Rows 38 and 39 are the two engine modules its first release asks for, 3D collision queries and sound, which provide foundations for track 9. Row 40 measures the V1 frame. Row 41 is [track 8](#track-8-what-the-first-outside-game-asked-for), what the first game built outside the repository asked for on 2 December 2026: one new module, with the rest of its nine requirements planned in `GAME-SDK` and `AUDIO`. V1-FRAME-COST WP9 and WP10 lead straight from the exit to the full-screen 120 Hz sitting. Rows 42 to 46 deliver [the forest valley showcase](#the-forest-valley-showcase). Row 47 and additions to rows 12 and 38 form [track 9](#track-9-the-engine-for-the-racer). Rows 48 to 50 are [track 10](#track-10-game-ai), game AI, every work package parked until the owner approves its design. Rows 53 and 54 are [track 14](#track-14-lighting-and-the-camera-as-one-design), lighting and the camera, planned on 20 December 2026 when the owner said V1 was behind us and asked for global illumination now. Rows 55 to 61 are [track 15](#track-15-creative-development-and-first-class-3d-physics), 3D physics, the tools a designer and an agent iterate with, and the 3D SDK starters, cameras and proving scenes. `Needs` names the work packages a module waits on in other modules; each work package's `depends_on` in
its done-when file is the authority. Where each module stands is on [the status page](STATUS.md), which the
script writes.

This is the project plan the orchestrate build follows: the modules, what each owns, the build order, the
interfaces between them and the inputs for modules still to be planned. First written 10 November 2026.
[The vision and scope document](VISION.md) owns the purpose and the V1 exit. [The engine requirements](../design/ARCHITECTURE-BRIEF.md)
owns the engine-wide responsibility map (F1–T2) and [CONTRACTS](../design/CONTRACTS.md) owns shared invariants. A
module here is a unit of build ownership: one builder can work on it without touching the others, and each kind of
state has exactly one module in charge of it. [Track 3](#track-3-2d-and-online-play) covers the 2D and online
engine capabilities requested on 10 November.
Its engine modules are built beside V1 and the game after it, by
[the owner's decision of 14 November](#the-split-of-14-november-2026).

## The owner's request

Quoted word for word from the 10 November planning task:

> Plan the rest of Thrum's road to delivering the engine, as a project-level plan that brings water and clouds into
> it.
>
> Purpose. The owner wants work lined up continuously toward the V1 exit in docs/BUILD-PLAN.md, so builders always
> have a next milestone, and wants water and clouds finished and consolidated. Today only PLATFORM-RUNTIME-MAC WP2
> and APPLE-TILE (G3t) are planned and open; everything after them is unplanned.
>
> Water and clouds are built in the Broadsides repository at /Users/ryannel/Workspace/Broadsides, not here. Water is
> on branch codex/water-rust-system, with notes/water/DESIGN.md, DESIGN-PLAN.md and HANDOFF.md. Three spikes on 10
> November left results on branches claude/fable-hull-release, claude/fable-near-waterline and claude/fable-foam
> (notes/water/FABLE-*.md on each). Two cloud paths, a baked library and a procedural one, were built by separate
> Codex agents in Broadsides; find their branches and notes there. docs/design/decisions/SEA-AND-CLOUD-PORT.md
> governs bringing them into Thrum: it says Thrum wasn't ready on 6 November and that the owner schedules porting.
> The owner has now asked for both to be finished and consolidated. Decide, with reasons, what finished means for
> each, whether that finishing happens in Broadsides first or as Thrum modules, and where in the build order the
> port's readiness conditions are met.
>
> Done means: the project plan (module map, build order, contracts and a brief per module) covers the remaining work
> to the V1 exit plus water and clouds; each module that can start next has its design, plan and done-when file, so
> a builder can start it; and the build plan's active section points to it. List anything that needs an owner
> decision, such as port timing or spending, in your result rather than deciding it.
>
> Boundaries. Don't change the definitions of PLATFORM-RUNTIME-MAC WP2 or APPLE-TILE, because builders are on them.
> Read Broadsides but don't change it.

## Three tracks

**Track 1, the V1 exit.** Unchanged. Its remaining milestones are G3b, G3s, G3t, G3c, G4, G5, G6 and G7; G0, G2S and G3a
were reached before the build began. The exit has no dependency on track 2.

**Track 2, water and clouds.** Water is one system built by four engine modules, `SEA`, `WATERS`, `RIVERS` and
`PUDDLES` ([water as one system](#water-as-one-system)), and `CLOUDS` is one, all built in Thrum on the foundation
track 1 lays. They are finished here, not in Broadsides; [the reasons](#where-sea-and-clouds-are-finished) are below.
Track 2 adds two foundation modules, `EFFECT-GRAPH` and, for water's mirrored scenery, `SCENE-VIEWS`
([design](SCENE-VIEWS/DESIGN.md)), and asks track 1 for three things it was already going to build. `SEA`, `WATERS` and `CLOUDS` are planned and start under their plans' assumptions on the owner's words of 13
November ([SEA](SEA/PLAN.md#open-for-the-human), [WATERS](WATERS/PLAN.md#open-for-the-human),
[CLOUDS](CLOUDS/PLAN.md#open-for-the-human)); `RIVERS` and `PUDDLES` are planned too ([RIVERS](RIVERS/PLAN.md#open-for-the-human), [PUDDLES](PUDDLES/PLAN.md#open-for-the-user)).

**Track 3, 2D and online play.** Five modules provide reusable simulation, sprite rendering, interface,
transport and sessions. They build beside V1. [Track 3](#track-3-2d-and-online-play) records their interfaces
and the boundary with the external swarm-survival game.

## Modules and what each owns

| Module | Milestone or track | Owns (state and code) | Design or planning input |
|---|---|---|---|
| `PLATFORM-RUNTIME-IOS` | G3b | The iOS shell: the UIKit lifecycle, touch, the render owner and its surface lease, rotation, device-loss recovery, and the scene extent that follows the oriented surface | [Design](PLATFORM-RUNTIME-IOS/DESIGN.md) |
| `PLATFORM-RUNTIME-WEB` | G3b | The browser shell in `thrum_app::web`, its frame admission and the browser proof of frame slot reuse | [Design](PLATFORM-RUNTIME-WEB/DESIGN.md) |
| `PLATFORM-RUNTIME-MAC` | G3b | Qualification of the Mac surface, present and cadence path; Mac background window activation, display selection and temporary virtual-display leasing (`scripts/background_launch.py`, `scripts/virtual_display.m`); the panel sitting, sitting grant and panel watch that keep builders' and reviewers' runs off the built-in panel (`scripts/panel_sitting.py`); the display sleeper and wake gate that return the display to sleep between runs; the class macOS runs a window's frame threads at | [Design](PLATFORM-RUNTIME-MAC/DESIGN.md) |
| `T2-CAPTURE` | T2 | Engine capture: the submitted-output tap, its readback and writer, the capture modes and their evidence | [Design](T2-CAPTURE/DESIGN.md) |
| `COOKED-DRAW` | G5 | The direct cooked draw path, its selection alongside the indirect path, and the cooked forward material including optional shading normals | [Design](COOKED-DRAW/DESIGN.md) |
| `APPLE-TILE` | G3t | Recipe selection from the capability registry, the frame lifecycle and its one split scene/output graph, the pre-tone scene-linear input, the native Metal segment and its provider interface | [Design](APPLE-TILE/DESIGN.md) |
| `APPLE-PRESENTATION` | G4 | The view record (jitter, matrices), motion and reactive targets, history keys and acceptance, reconstruction, render extent and generation transitions, exposure retention, EDR present, the display record, the quality governor, pipeline preparation | [Design](APPLE-PRESENTATION/DESIGN.md); [planning notes for WP4–WP11](#apple-presentation-wp4wp11-g4) |
| `ATMOSPHERE` | G3s; track 2 from WP7 | The one sky, Sun, aerial perspective, night and stars; the environment identity; the direct-Sun path to receivers; the air's optics for a haze the weather sets; the view volume, which integrates air, haze and a provider's medium jointly near the camera, with its history; from WP14 the scene's ambient occlusion: its request, the one method a scene resolves, the read and its application in the light step, and the screen-space method with its history | [Design](ATMOSPHERE/DESIGN.md) |
| `BASELINE-GUARD` | T2 | The exact-baseline registry, the verifier that the main-branch check `exact-images` runs, and the reference guard in `./dev check`. Retained references stay with each baseline's owner | [Design](BASELINE-GUARD/DESIGN.md) |
| `CULLING` | G3c | Instance visibility lists, occlusion history, the culling mode and its resolution, the mesh-bucket route and Sun-caster culling | [Design](CULLING/DESIGN.md) |
| `CONTENT-LOOP` | G5 | Cooked products, the manifest, runtime mapping and GPU residency of cooked meshes, textures and volumes; leases of resident products to other modules; the geometry and optional base colour of cooked mesh rows, and the optional detail normal texture of a cooked placement | [Design](CONTENT-LOOP/DESIGN.md) |
| `CREATOR` | G6 | The typed controls model and its views, parameter files, the app runner, sky kit and starter, the creator docs, the profile window and profiler rows. The sky kit, the starter and the creator docs pass to `GAME-SDK` at its WP10 ([track 7](#track-7-the-game-sdk)) | [Design](CREATOR/DESIGN.md) |
| `SHOWCASE` | G7 | The valley's source in `examples/v1-game/assets/showcase` and the six stop presets, by [ruling](#ruling-on-the-valley-fix); the exit scene in `examples/v1-game` (its content, layout and generator, prop sources and mover rule), the routes, the exit configuration, the launcher `scripts/run_v1_showcase.py`, the V1 exit record | [Design](SHOWCASE/DESIGN.md) |
| `V1-FRAME-COST` | track 1 | The integrated V1 cost account and ranked trials under the [build ownership ruling](#v1-frame-cost) | [Design](V1-FRAME-COST/DESIGN.md) |
| `EFFECT-GRAPH` | track 2 | Graph resource kinds and cadence that simulated effects need; how an engine module declares its own passes; the list of contributions a scene holds; the tick stage, in which a pass answers the game every tick outside the frame | [Design](EFFECT-GRAPH/DESIGN.md) |
| `SEA` | track 2 | The wave model and its f64 oracle (`thrum-sea-model`); the wave field on the GPU: long-wave phases, spectral cascades and the field cache, evaluated each frame (`thrum-sea`). After its last work package both crates are `WATERS`' to extend | [Design](SEA/DESIGN.md); [Module brief](SEA/BRIEF.md) |
| `WATERS` | track 2 | The water map and its one sampling function, gains, the shore transform and the breaker section, the f64 surface model, the interaction, foam and caustic references and the light factor at a camera (`thrum-water-model`); the map on the GPU, the surface from both sides and its frame contract, optics and the gather, the mirror lookup, the view from under water, the caustic field and its Sun-path factor, shafts, interaction waves, foam stocks, the body-query ring (`thrum-water`); the water example scene (`examples/water`) | [Design](WATERS/DESIGN.md) |
| `SCENE-VIEWS` | track 2 | Secondary views of the scene: slots and requests, a view's record, its pass and fragment entry, its targets, and which contributions draw in it; a view's culling, Sun cascades, cluster table and aerial volume, built in their owners' files by [ruling](#seam-rulings-for-scene-views); the mirror example (`examples/mirror`) | [Design](SCENE-VIEWS/DESIGN.md) |
| `RIVERS` | track 2 | The flow solver, its brink rule and energy account, and the river file's writer (`thrum-river-model`); a river's flow samples and gauge, brink ends, fall records and the sheet's reference, the plunge's births and impulses, the flow bands and their gains, as files of its own and [ruled changes](#seam-rulings-for-rivers) in `thrum-water-model`, `thrum-water` and `thrum-sea`; the river selection and its ground in `examples/water` | [Design](RIVERS/DESIGN.md) |
| `PUDDLES` | track 2 | The tree of hollows, the fill step, kinematic overland slope routing (`WP12`) and its account, the 2.5D slanted shelter grid, conserving canopy and eave interception reservoirs (`WP13`) and exposure, the ground's uniform and spatial tile stores (`WP10`), moving-receiver local deck slices (`WP11`), walker sole moisture and evolving wet footfalls (`WP14`), the wetness function, the ring response, and the rain state a game keeps (`thrum-rain-model`); the hollows kind in the map, spatial/slanted rain bands, the fine interaction level, the film over standing rain water and overland runoff, stateless sheltered streaks, surface drop splashes and falling canopy drips, and the single-`wetness_field` wetness provider, as files of its own and [ruled changes](#seam-rulings-for-puddles) in `thrum-water-model`, `thrum-water`, `thrum-sea`, `thrum-cloud-model`, `thrum-clouds` and the forward shader; the rain selection, yard, sloped runoff reach, canopy trees, moving launches and walker footfalls in `examples/water` and `examples/v1-game` | [Design](PUDDLES/DESIGN.md) |
| `CLOUDS` | track 2 | The weather field, its state's step and the f64 references (`thrum-cloud-model`): every condensate from the cloud tops to mist, fog and low cloud on the ground, and how much haze the air holds; the weather map, cloud density and noise, the Sun-path optical-depth product in its cloud and ground bands, the cloud layer and its history, the sky overlay, placed-volume sampling, the medium coefficients it writes for the view volume (`thrum-clouds`); the cloud selection in `examples/v1-game` and `examples/water` | [Design](CLOUDS/DESIGN.md); [Module brief](CLOUDS/BRIEF.md) |

State that no module above owns stays where it is: committed world state and the tick page in `thrum-core`
(G1 and G2S), input and replay in `thrum-network` and core, and game content (the valley, presets, hull data,
cloud genus tables, looks) in `examples/` and never in engine crates.
[Track 3's modules](#modules-and-what-each-owns-track-3) are in their own table.

## Coverage of the V1 exit

| Exit clause | Closed by |
|---|---|
| One engine powers `examples/v1-game` on this M3 Max and its 120 Hz display, and the same scene in Chrome | `SHOWCASE` WP7 and WP8; `PLATFORM-RUNTIME-MAC` WP2 and WP3. The exit records windowed 120 Hz, the observed full-screen cadence and the full-screen 120 Hz run owed after V1 |
| Physical sky, Sun and aerial perspective with time controls | `ATMOSPHERE` WP6 |
| Cooked meshes and textures; hot reload | `CONTENT-LOOP` WP3; `CREATOR` |
| Live camera, lights and cascaded shadows | G3a, closed before the loop; shadow quality on the route in `ATMOSPHERE` WP6; the far ground under the exit scene's balloons in `ATMOSPHERE` WP10 |
| GPU culling | `CULLING` WP3 |
| MetalFX, EDR and a quality governor; no pipeline compilation during play | `APPLE-TILE` WP10–WP13; `APPLE-PRESENTATION` WP4–WP12 |
| Display-link interpolation | G3b's function rows, closed before the loop; Mac cadence in `PLATFORM-RUNTIME-MAC` |
| Profiler and native/browser demo UI | `CREATOR` WP1 and WP2 |
| 10,000 entities and 1,000–2,000 movers as the representative scene | `SHOWCASE` WP5 and WP6, with `CULLING` and `CONTENT-LOOP` |
| Headless corrected-run replay | G2S, closed before the loop |
| A fresh agent builds a small scene from public docs alone | `CREATOR` WP3 |
| Outstanding physical-device runs reported | `SHOWCASE` WP8 |

<a id="who-judges-frame-cadence"></a>

**Who judges frame cadence on the culled valley (with `CULLING` and `SHOWCASE`), 17 November 2026.** `CULLING`
WP3's review left WP3.7 and WP3.8 unjudged for "full-refresh smoothness", from submission intervals in a loaded
capture, and its builder asked for a paused-builder sitting
([review](../../.orchestrate/evidence/CULLING/WP3-review.md)). The project settings’ quality bar, "smooth at the display's full refresh", has one
judge for the showcase, and it is not `CULLING`.

- **`SHOWCASE` judges it**, on the exit scene, which is the valley populated and drawn in `CULLING`'s default
  mode: [cue S5](SHOWCASE/DESIGN.md#cues), with the capture-off whole-frame record that names each late frame's
  cause (WP7.9), the OS-reported presented intervals on the built-in panel (WP8.6) and a visible Chrome window's
  frame callbacks (WP8.7). WP8.6 judges windowed 120 Hz. WP8.14 records both Mac recipes at the shipping full-screen rate.
- **`PLATFORM-RUNTIME-MAC`** owns the Mac's surface, present and cadence path, qualified on the cooked valley in
  its WP2 and WP3. [WP6](PLATFORM-RUNTIME-MAC/DESIGN.md#background-windows-for-automated-runs-wp6) and
  [WP7](PLATFORM-RUNTIME-MAC/DESIGN.md#virtual-display-leases-under-screen-sharing-wp7) own Mac
  window activation, display selection and temporary virtual-display leasing (including under Screen Sharing) for builders, SDK tools and unattended checks. Its [WP9](PLATFORM-RUNTIME-MAC/DESIGN.md#bounded-leases-and-a-display-that-can-sleep-wp9) bounds every lease and moves checks that test no window off-screen, so the display can sleep. Physical-display
  qualification still uses an attended sitting. **`APPLE-PRESENTATION`** owns the governor, which holds the rate when a frame costs too much.
- **`CULLING`** owns what culling adds to a frame, recorded as paired rows and tripwires, as milestone G3c requires.
  Its items judge which geometry each submitted frame holds, and none judges cadence or takes a sitting
  ([its design](CULLING/DESIGN.md#frame-cadence)). When `SHOWCASE`'s record names a culling pass as the cause of
  a late frame, that is a proposal in `CULLING`'s log.
- **Between the two.** Until `SHOWCASE` WP7, no cadence figure exists for the valley with culling on, and none is
  claimed. The intervals of an engine capture taken under load, with its observer on, are not one.

## Build order

Riskiest and most depended-on first. A work package's `depends_on` in its done-when file is the authority; this is the
reasoning behind those entries. The project settings allow one Codex builder, so the lanes below say what is safe to run beside `APPLE-TILE` if the owner allows a second builder, and what a lone builder picks up while `APPLE-TILE` or the Mac qualification waits on an attended session.

1. **First.** `PLATFORM-RUNTIME-MAC` WP2. `APPLE-TILE` WP0, then WP1–WP3. `APPLE-TILE` is first because everything
   after it reads its graph, its recipe selection or its pre-tone input.
2. **Beside them, in other files.** `CREATOR` WP1 (`thrum-app`, `thrum-controls`, `examples/starter`, docs).
   `ATMOSPHERE` WP5 (`thrum-render/src/atmosphere`, the forward light group, the contribution seam), then its
   WP9 (the aerial pass at the model's ground), which waits for nothing and which `WATERS` WP2 waits for.
3. **After `APPLE-TILE:WP0`.** `APPLE-PRESENTATION` WP1 (jitter, matrices and motion), which runs on the current
   portable output and needs only WP0's proof tools.
4. **After `APPLE-TILE:WP2`.** `APPLE-PRESENTATION` WP2 (temporal inputs and history; it shares `runtime.rs`).
   `CULLING` WP1 (Occlusion on mixed meshes) and `EFFECT-GRAPH` WP1 (3D, cube and mipped-array textures in the graph),
   which both edit the graph and scene files WP2 moves. `BASELINE-GUARD` WP1 waits on nothing and is built first of
   these. `CULLING` WP1 and `EFFECT-GRAPH` WP1 do not wait for it, by an assumption in each plan; their later
   work packages do, so the proof check is in place before most of their renderer changes land.
5. **After `APPLE-TILE:WP3`.** `APPLE-PRESENTATION` WP3 (TAAU in the game). `PLATFORM-RUNTIME-MAC` WP3. `CREATOR` WP2
   (the profiler), which reads pass-name timing and adds the timing-demand switch in `runtime.rs`; it merges one
   after the other with the two beside it.
6. **After TAAU.** `ATMOSPHERE` WP6, because antialiasing changes every edge and gradient the sky review judges.
   `APPLE-PRESENTATION` WP4–WP7 (extent, scale, EDR, governor). `APPLE-TILE` WP10–WP11 and WP13, then `APPLE-PRESENTATION` WP8
   (MetalFX), WP9, WP10 and WP12 (prepared paths, cooked shader libraries, the pipeline archive). `CONTENT-LOOP` WP3 and `CREATOR` WP3 close at any point here. `CONTENT-LOOP` WP1
   (leases) starts earlier, after `APPLE-PRESENTATION:WP2`, and its WP2 (cooked mesh rows) after `CULLING:WP3`.
7. **The exit.** `SHOWCASE` WP5 and WP6 (the populated valley and its culling) start once `CONTENT-LOOP:WP2` is
   Done, beside the work of step 6. `APPLE-TILE` WP12 and `APPLE-PRESENTATION` WP11 (paired proof) come next, then
   `SHOWCASE` WP7. `APPLE-PRESENTATION` WP18 (the output scale) and `ATMOSPHERE` WP12 (the chart cadence) follow
   WP11 and are built side by side. `SHOWCASE` WP8 uses WP18's resolved output scale in the full-screen
   cadence record and closes V1 with the 120 Hz full-screen run listed as owed. Straight after the exit,
   `V1-FRAME-COST` WP9 profiles the GPU tail and WP10 qualifies its repair on both routes at 67% output.
   `APPLE-PRESENTATION` WP17 takes the integrated candidate into its full-screen 120 Hz sitting.
8. **Track 2.** `SEA`, `WATERS` and `CLOUDS` each start with a CPU work package that needs nothing from the renderer:
   `SEA` WP1 (the wave model), `WATERS` WP1 (where water lies, after `SEA:WP1`) and `CLOUDS` WP1 (the weather). `SEA`
   WP2 (the wave field on the GPU, on `EFFECT-GRAPH:WP2`) and `CLOUDS` WP2 (shade with no cloud drawn, on
   `EFFECT-GRAPH:WP2` and `ATMOSPHERE:WP5`) can run beside track 1 in files of their own. The first frames, `WATERS`
   WP2 and `CLOUDS` WP3, follow `EFFECT-GRAPH:WP3`, where [the readiness conditions](#where-the-ports-readiness-conditions-are-met)
   are met. Their closing work packages need the governor. Water is built in the order
   [water as one system](#water-as-one-system) gives: the wave field, then still water with the shared system,
   then running water, then rain. `RIVERS`' flow solver is CPU work in files of its own and can run beside
   `WATERS` once `WATERS:WP1` is Done, and so can `PUDDLES`' two CPU work packages. `SCENE-VIEWS` is renderer work that only `WATERS` WP14 waits for, on its WP3, so it
   can be built at any point after `CULLING:WP1`, `ATMOSPHERE:WP5` and `EFFECT-GRAPH:WP3`. It builds beside
   `CULLING` WP3 in that module's files and integrates on top of what has landed.
9. **The atmosphere as a whole** ([below](#the-atmosphere-as-a-whole)). `CLOUDS` WP13 (mist, fog and low cloud
   on the CPU) follows its WP1 and needs nothing. `ATMOSPHERE` WP7 (the view volume, haze and shafts) and WP8 (a
   test fog) follow its WP6, so they wait for TAAU and for G3s to close, in `thrum-render`'s atmosphere files.
   `CLOUDS` WP14 to WP16 (mist near the camera, far mist and low cloud, mist through a day) follow its WP10 and
   `ATMOSPHERE:WP8`.

**Every module is planned.** `APPLE-PRESENTATION` WP4 to WP12 were the last, on 14 November 2026.

## Where the port's readiness conditions are met

[The port decision](../design/decisions/SEA-AND-CLOUD-PORT.md#readiness-6-november) lists five conditions. Each is met at
a named work package.

| Condition (6 November) | Met by |
|---|---|
| G3s: one shared sky, Sun, light-transmittance and environment-reflection products | `ATMOSPHERE:WP5` (identity, lent products, the one cloud optical-depth path) |
| Graph: 3D and cube resources, cadence; async-compute eligibility as a declared seam | `EFFECT-GRAPH:WP3` (kinds in WP1, state and cadence in WP2, the stage after opaque and the declared seam in WP3) |
| Frame and V4: effects supply motion, reactivity and reset epochs; reconstruction | `APPLE-PRESENTATION:WP2` (third forward target, history protocol) and `WP3` (TAAU) |
| G5: cook and map 3D-volume products; cloud volumes loaded | `CONTENT-LOOP:WP1` (leased density volumes, R8 portable and BC4 desktop) |
| Recipes and governor: resource and quality selection, history-safe cadence | `APPLE-TILE:WP1` (recipe selection), `APPLE-PRESENTATION:WP7` (governor), `WP8` for the Apple reconstructor |

So a first sea or cloud frame can be built in Thrum once `APPLE-TILE:WP3`, `APPLE-PRESENTATION:WP3`,
`ATMOSPHERE:WP5` and `EFFECT-GRAPH:WP3` are Done. That point falls at step 5–6 of the build order, before G7. The
ports close after `APPLE-PRESENTATION:WP7`. Demo scenes in Chrome also need `CREATOR:WP1`.

Water's first frame, `WATERS` WP2, waits only on `EFFECT-GRAPH:WP3`, which itself waits on `APPLE-TILE:WP3`, and on
`SEA:WP2`. How water looks under TAAU is its WP10, after `APPLE-PRESENTATION:WP3`. `CLOUDS` is the same: its first frame is its WP3, on
`EFFECT-GRAPH:WP3`, and its look under TAAU is its WP9.

`EFFECT-GRAPH:WP3` proves that an effect's motion, reactive coverage and reset reach reconstruction's inputs. How
an effect looks after reconstruction (shimmer, ghosting, a cut) is accepted in `WATERS`' and `CLOUDS`' own
work packages, on `APPLE-PRESENTATION:WP3`'s reconstructor.

## Interfaces

Existing contracts are named by number. New interfaces are named here and defined in the design of the module
that provides them; they are provisional until that module's design review passes. A module does not change an
interface by itself: a builder writes a proposal in its module's log and a planner settles it here.

| Interface | Provider → consumers | Defined in |
|---|---|---|
| Tick page, committed and previous endpoints, tick-derived time | core → every simulated effect | C02 |
| Capability registry, recipes, quality values | `APPLE-TILE` (selection), `APPLE-PRESENTATION` (governor) → all GPU modules | C04, [hardware-native decision](../design/decisions/HARDWARE-NATIVE-ENGINE.md) |
| Graph declaration, GPU lifetime, device generations | `APPLE-TILE` → all GPU modules | C06, [graph decision](../design/decisions/G3-EXECUTING-RENDER-GRAPH.md) |
| **Effect passes and resources**: a contribution declares its own compute and render passes at five named frame stages, with 3D, cube and mipped storage-array textures, persistent, ping-pong and world-anchored wrapping state stepped by the tick and committed only with a submitted frame, a runtime cadence, and quality knobs. A scene holds an ordered list of contributions. From `EFFECT-GRAPH:WP7` a pass in the `simulate` stage may draw into its effect's own textures ahead of forward, with the executor beginning the pass | `EFFECT-GRAPH` → `SEA`, `WATERS`, `CLOUDS`, `ATMOSPHERE`; `RENDER-2D` later; the draw in `simulate` → `WATERS`' caustic field from its WP16 | [EFFECT-GRAPH](EFFECT-GRAPH/DESIGN.md#mechanisms), [the ruling below](#seam-ruling-for-effect-graph-wp7) |
| **Tick passes**: a contribution declares compute in a sixth stage, `tick`, outside the frame. In every advance that reaches the device the frame host asks for it, records it and submits it by itself, ahead of that advance's view and whether or not a view is drawn, up to a declared bound with a counted refusal. A tick pass reads the state the last submitted frame left and writes only its effect's own resources, its readback completes with its own submission, and nothing waits on the GPU. A host that may not touch the device runs none | `EFFECT-GRAPH:WP6` (the frame host submits, by [the ruling below](#seam-ruling-for-effect-graph-wp6)) → `WATERS`' body query from its WP19; any later query a game reads from GPU state | C02, C06, C09, [EFFECT-GRAPH](EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6) |
| **Display phase**: with the tick, the tick duration and the interpolation alpha, each frame gives every effect where its consumed target lies in ticks after the previous committed tick, with no stop at the committed one and at most 50 ms past it. The consumed target is the time the frame's host observed plus its bounded lead toward the platform's target, and is where alpha is taken today. A frame's display time is its tick less one plus the phase. It is a time of the world's, not of the host's clock: the world time of the tick before the frame's, plus the host time from the frame's tick falling due to the consumed target. So it holds none of the time a clock was paused or overloaded, equal intervals between consumed targets are equal steps of it while the clock runs, and an interpolating frame's record carries its tick's due time. An effect is given no host time. Alpha is the phase held to 1 and is the same function as before; sampling never advances authority; the tick a frame shows was due at or before its observation, so a world on its own thread shows a delayed frame an earlier pair; a quantity shown past the committed tick is a presentation-only prediction from committed state, carried a tick at a time by its own step | The world's clock in core and the frame host, built in `EFFECT-GRAPH:WP4` → `CLOUDS` from its WP2; `SEA`, `WATERS`, `RENDER-2D` and games when their owners plan it | C02, [EFFECT-GRAPH](EFFECT-GRAPH/DESIGN.md#the-timing-model), [the ruling below](#seam-ruling-for-effect-graph-m4) |
| **Entity visibility**: an entity drawn through the instance field is culled per instance and draws a whole mesh row from the scene's mesh selection; a cooked placement is culled per meshlet; nothing is in both. Cooked meshes reach entities as mesh rows, and an edited mesh replaces its row's geometry while the game runs, switching in the frame the content publication names | `CULLING` (the route and its culling), `CONTENT-LOOP:WP2` (cooked meshes as rows, by the ruling below) → `SHOWCASE` | [CULLING](CULLING/DESIGN.md#one-visibility-authority-per-entity), [CONTENT-LOOP](CONTENT-LOOP/DESIGN.md#cooked-mesh-rows-wp2) |
| Pre-tone scene-linear input with matching exposure, extent and sample identity | `APPLE-TILE:WP3` → `APPLE-PRESENTATION` | [APPLE-TILE](APPLE-TILE/DESIGN.md) |
| **Native provider**: a feature records raw Metal commands for one frame, and a portable twin, through `NativeProvider`. The native segment keeps the candidate frame, the reset decision, the choice of native or twin, the encoder split inside the one submission, completion, retention and the counters, for every provider alike | `APPLE-TILE:WP13` → `APPLE-PRESENTATION:WP8` (MetalFX) | C06, [APPLE-TILE](APPLE-TILE/DESIGN.md#the-native-segment-and-its-providers-wp13) |
| **Temporal contribution**: every drawer writes motion from unjittered positions, marks invalid history, writes the reactive target, and honours the frame's reset flag | `APPLE-PRESENTATION` WP1–WP2 → `ATMOSPHERE`, `CONTENT-LOOP`, `CULLING`, `WATERS`, `CLOUDS` | C07, [APPLE-PRESENTATION](APPLE-PRESENTATION/DESIGN.md#seams-for-thrum-core-proposals) seams 1–4 |
| **Environment identity and products**: source epoch and time, the true Sun (direction, raw illuminance, radius), and read-only sky, transmittance, aerial and reflection products with their WGSL lookups. From `ATMOSPHERE:WP12`, under the governor a lent sky radiance, incident diffuse or environment reflection is whole in every frame and may come from inputs up to two refreshes old (six frames at the first tier); the true Sun, direct sunlight and aerial `(T,S)` are this frame's | `ATMOSPHERE:WP5` → forward contributors, `WATERS`, `CLOUDS` | [ATMOSPHERE](ATMOSPHERE/DESIGN.md#environment-identity-and-products), [the chart cadence](ATMOSPHERE/DESIGN.md#the-chart-cadence-wp12), C08 |
| **Sun-path optical depth**: one provider's `tau` toward the Sun; V3 applies `exp(-tau)` once on each direct-Sun receiver. A provider may add a **ground band** that holds the whole path to the Sun: a receiver inside it reads the band at its own position in place of the field, so land inside fog loses its Sun and an upper cloud is counted once ([ruling 7](#seam-rulings-for-clouds)). The field is CPU bytes or, by [ruling 1](#seam-rulings-for-clouds), a texture the provider writes on the GPU, read along a path direction the provider keeps continuous at every Sun elevation, and fading across a border to a far value for receivers outside its region | `CLOUDS` from its WP2, the ground band from its WP14 (diagnostic stand-ins in `ATMOSPHERE:WP5` and `WP8`) → `ATMOSPHERE` receivers and its view volume, `WATERS` | C08, [ENVIRONMENT](../design/modules/ENVIRONMENT.md), [ATMOSPHERE](ATMOSPHERE/DESIGN.md#environment-identity-and-products), [CLOUDS](CLOUDS/DESIGN.md#the-suns-path-one-optical-depth-product) |
| **Sky overlay and haze scale**: a cube of cloud `(S,T)` around the camera, which `ATMOSPHERE` composes over the sky before it filters its reflection and diffuse products, and, in a scene without the view volume, one number a frame that scales the air's solar in-scatter. So ambient light, reflections and haze follow the clouds, and the sea reflects them through the environment reflection product | `CLOUDS:WP8` → `ATMOSPHERE`'s products, and through them the forward pass and `WATERS` | C08, [CLOUDS](CLOUDS/DESIGN.md#the-sky-the-world-sees), [rulings 3 and 4](#seam-rulings-for-clouds) |
| Ordered medium segments `(T,S)` and the reflection provider. Condensate is split along a view ray by distance, at a handover: nearer, it is in `ATMOSPHERE`'s view volume, integrated jointly with the air; beyond, it is the trace's segment, which stops at the scene's depth and is composed with the air once ([CLOUDS](CLOUDS/DESIGN.md#the-visible-layer)). The two shares sum to one. Water composes its own air, surface and water segments in its one pass and **writes scene depth**, so a medium drawn after it stops at the water; `WATERS` precedes `CLOUDS` in a scene's contribution list | `WATERS`, `CLOUDS` → V3 composition in `ATMOSPHERE` and the forward pass | C08, [WATERS](WATERS/DESIGN.md#optics) |
| **View volume and medium coefficients**: a scene may declare the view volume, and then the lent aerial `(T,S)` to a point is the joint transport of air, haze and a provider's medium near the camera, with the same arguments and units. A provider writes three coefficients (extinction, a solar kernel that already holds its own optical depth and phase, an ambient source) at the sample points the volume names, weighted by its near weight; `ATMOSPHERE` multiplies the kernel by its Sun light and the scene's shadow, sums with the air and integrates once. A ray that leaves the volume takes its terminal pair once: the sky behind it becomes `R·L + ΔS`, and stars and a disc drawn by itself are multiplied by `R` alone. A scene that declares none is unchanged | `ATMOSPHERE:WP7` (the volume, with air and haze), `ATMOSPHERE:WP8` (a medium) → every reader of the lent aerial operation; `CLOUDS:WP14` provides the medium | C08, [ATMOSPHERE](ATMOSPHERE/DESIGN.md#the-view-volume-haze-fog-and-light-near-the-camera), [CLOUDS](CLOUDS/DESIGN.md#condensate-that-meets-the-ground-mist-fog-and-low-cloud), [rulings 6 to 8](#seam-rulings-for-clouds) |
| **The air's haze**: the aerosol's amount, as the clear air's visual range, and its kind, as an Ångström exponent. The weather state holds both; `ATMOSPHERE` takes them as inputs of its air profile and recomputes its charts, with today's constant and an exponent of 0 as the defaults | `CLOUDS:WP13` (the range), `CLOUDS:WP16` (the exponent), `ATMOSPHERE:WP7` (the inputs) → `ATMOSPHERE`'s charts | [ATMOSPHERE](ATMOSPHERE/DESIGN.md#the-view-volume-haze-fog-and-light-near-the-camera) |
| **Surface field**: the height of the ground and the level of any water, on a grid, which a game gives the weather as data so that mist can pool in hollows and fog can keep to water. The engine never reads terrain meshes or the water map for it | games → `CLOUDS` | [CLOUDS](CLOUDS/DESIGN.md#condensate-that-meets-the-ground-mist-fog-and-low-cloud) |
| Cooked products and placements | `CONTENT-LOOP` → games, `CREATOR`'s sky kit | C05, [G5 decision](../design/decisions/G5-CONTENT-ADDRESSED-LOOP.md) |
| **Content publication**: one cooked generation changes through every reader a scene has (the placement set, each lease, each cooked mesh row) in one submitted frame. The scene's residency owns it: each reader prepares under its own bound without showing, the publication is ready when the slowest reader is, a ready publication is not superseded, and one a reader cannot take is refused for all. This is C05's qualified visual preview for cooked products; C05 is unchanged. Residency also reports which publication is being drawn, as its generation and manifest hash together, changed when the switch frame is submitted, so a game can say what its frames showed and not what it was given or fetched | `CONTENT-LOOP:WP1` (placements and leases), `CONTENT-LOOP:WP2` (rows), `CONTENT-LOOP:WP9` (row base colour), `CONTENT-LOOP:WP6` (the drawn publication's identity) → `CULLING`'s route, lease consumers (`SEA`, `CLOUDS`), games, `SHOWCASE`'s exit report | C05, [CONTENT-LOOP](CONTENT-LOOP/DESIGN.md#one-publication-one-switch-wp1-wp2) |
| **Leases**: an engine module names a set of cooked textures and volumes; the scene's one residency uploads them and lends read-only views, as a whole set, only after the frame that recorded the last copy is submitted, in the frame the content publication switches placements and rows. Each product carries identity and a change serial; a consumer keeps a change pending until a submitted frame that advances history has used it. Placement and meaning are the consumer's inputs | `CONTENT-LOOP:WP1` → `CLOUDS` (density volumes), `SEA` (foam texture); `RENDER-2D` and `GAME-UI` later | [CONTENT-LOOP](CONTENT-LOOP/DESIGN.md#leases-wp1) |
| **Body query**: one batched asynchronous GPU query for all water, one to two ticks late, with support and age, admitted by the tick as a tick pass and not by a view. The game posts points with a footprint, a use tick and a body ID and generation in its tick page, on that tick's world endpoint, and drains answers (the body of water with its depth and current, or dry ground; height, slope, surface velocity and time derivative, valid at the use tick, with that tick, the times they were made from and a support flag per layer) from a mailbox; a post is answered only from its own world's submitted water, and the game uses its fallback until then; nothing waits on the GPU, and a request over capacity is a counted refusal | `WATERS` → games and P3 | C09, [WATERS](WATERS/DESIGN.md#bodies-and-the-query) |
| **Wave field**: the wind's waves as analytic long-wave components and spectral cascades with their slope and Jacobian moments, evaluated every frame at the display's time and keeping nothing between frames; an f64 evaluator of the same waves; the spectrum's energy in each layer's band for a given fetch | `SEA` → `WATERS` | [SEA](SEA/DESIGN.md#the-ambient-sea) |
| **Water map**: a game declares bodies of water (a sea by its level, a basin by a seed and a level, a chart by grids of level, current and loss with a footprint, a source end and a mouth, and, by [ruling 1 for `PUDDLES`](#seam-rulings-for-puddles), hollows by a rectangle with its own bed, a label for each cell and a level for each hollow) over a bed; one function, the same on the CPU and the GPU and independent of the camera, gives the body, level, bed, depth, current and wave gains at any point; a stage, inside a declared range, moves a body's level. Bodies meet only at a chart's ends, where the chart's row is mixed to the joined body's, so level, current and waves are continuous across a join for every reader; preparation refuses a chart its banks do not hold and a basin that spills or merges. Each body also has a shore margin its waves wash, with its wave support, and, where a profile has surf, a shore transform that turns, shortens and raises its long waves over the bed. A chart is what a flow solver writes, and a hollows body is where puddles stand | `WATERS` → games, `RIVERS`, `PUDDLES` | [WATERS](WATERS/DESIGN.md#the-water-map), [PUDDLES](PUDDLES/DESIGN.md#hollows-the-tree-and-the-point-test) |
| **Secondary view** (water's mirror view): a contribution declares slots when the scene is prepared and asks each frame for a view from a rigid camera it names on the main camera's vertical (its two horizontal coordinates, at any height, facing any way; any other is refused by name), with an optional clip plane, from which its air may start when the plane is level, and a least size. The view holds the scene's opaque geometry beyond the clip plane, entities and cooked placements, shaded by the scene's own shader with visibility, Sun cascades, local-light clusters and air made again for that view, in the scene target's encoding for it (radiance through the view's air, pre-exposed; for a mirror that air starts at the plane, and the reader applies the air from its own camera to the plane itself), with coverage and depth, at the frame's jitter phase, and no sky, water, fog, after-opaque effect or history. The asking contribution reads its own slot's colour, depth and record in its own passes. A scene that declares none compiles and draws as before, but for where [ruling 3](#seam-rulings-for-scene-views) lays its height map out | `SCENE-VIEWS:WP3` (entities from its WP1, cooked placements from its WP2) → `WATERS:WP14`; `PUDDLES` and `RIVERS` through `WATERS` | C07, [SCENE-VIEWS](SCENE-VIEWS/DESIGN.md#slots-and-requests), [WATERS](WATERS/DESIGN.md#mirror-views-scenery-the-camera-cannot-see) |
| **Sun-path factor**: a water provider's factor on a receiver's direct Sun, read at the receiver's own position beside the cloud factor: `1 + D (C − 1)`, the beam's share times the caustic field's departure from even light, and exactly 1 at or above the water's level and outside the provider's window. With it goes the point at which a receiver under water reads its Sun visibility, where its refracted Sun ray leaves the water. This is C08's caustics, an illumination contribution whose owner is `WATERS`, applied once by V3's direct-Sun path | `WATERS:WP16` → `ATMOSPHERE`'s direct-Sun receivers in the forward pass, and every contribution that compiles the scene's shader | C08, [WATERS](WATERS/DESIGN.md#light-under-water-caustics-shafts-and-the-meter), [ruling 5](#seam-rulings-for-waters) |
| **Aloft casters**: a scene marks a mesh row of its entities as aloft. The row casts into the Sun cascades as before and is left out of the top-down caster height map, which holds the ground and what stands on it, so beyond the cascades it casts no shadow. A row is not aloft unless marked, and a scene that marks none draws the same bytes | `ATMOSPHERE:WP10` → `SHOWCASE:WP5`; any scene with entities in the air | [ATMOSPHERE](ATMOSPHERE/DESIGN.md#what-the-caster-height-map-holds), [the ruling](#seam-ruling-for-atmosphere-m10) |
| **Ambient occlusion**: a scene's preparation takes ambient occlusion as off, or a radius in metres with a preferred method, screen-space or traced. It resolves to one method before anything is allocated: screen-space on every recipe and device, and traced where the scene prefers it and `RAY-TRACING`'s admission passes, with the reason reported where the two differ. The method writes the occlusion history, a visibility and the depth it belongs to at half the render extent, and the forward pass reads it a frame late by reprojection and applies it to indirect light alone. A scene resolved to one method records no pass of the other, and a scene that asks for none prepares nothing and draws the same bytes. Default: off; the showcase asks in every launch | `ATMOSPHERE:WP14` (the request, the resolution, the read and the screen-space method), `RAY-TRACING:WP5` (the traced method) → games, the proving ground, `SHOWCASE`'s scenes | C04, C07, C08, [ATMOSPHERE](ATMOSPHERE/DESIGN.md#ambient-occlusion-on-the-default-path-wp14), [the ruling](#seam-ruling-for-atmosphere-wp14) |
| **Lent Sun visibility**: with the environment products, the scene's Sun visibility at a world point as one tap of its cascades and height map, for an effect's own volume samples; 1 in a scene with no shadows | `ATMOSPHERE` (built by `WATERS:WP16`, [ruling 6](#seam-rulings-for-waters)) → `WATERS`' shafts | C08, [WATERS](WATERS/DESIGN.md#light-under-water-caustics-shafts-and-the-meter) |
| **Meter medium factor**: a camera request may carry three numbers that multiply the incident light the camera's meter reads, for a camera inside a medium; 1 by default, and with 1 the resolved exposure sample is unchanged to the bit. `thrum-water-model` gives the factor for a camera under water, and the game sets it | `APPLE-PRESENTATION` (V4; built by `WATERS:WP16`, [ruling 7](#seam-rulings-for-waters)) → games | C07, [WATERS](WATERS/DESIGN.md#light-under-water-caustics-shafts-and-the-meter) |
| **River**: everything one steady solve of the map's bed writes, as a stored file with a key: one chart for each reach, each holding one or more flow samples (level, current, loss and flow gains) and the gauge level of each; brink ends where the ground drops away; and a fall record for each fall. A chart's loss is the power that breaks the surface, in watts a square metre. A game declares a river's rectangle, sources, bodies and flow samples; a build step or a native game's preparation solves it, and a page only loads it. A surveyed reach can instead supply one prepared sample directly through the same map registration, with a public flow diagnostic | `RIVERS:WP1` (one sample), `RIVERS:WP2` (falls), `RIVERS:WP3` (samples and gains), `RIVERS:WP16` (surveyed reach) → games, and `WATERS`' map through [rulings 1 to 3](#seam-rulings-for-rivers) | [RIVERS](RIVERS/DESIGN.md#what-a-solve-writes) |
| **Fall record**: along a fall's lip, for each flow sample, the water's path with the time it takes, its discharge for each metre of lip and its launch speed; the reach above and the body below; stable IDs for its segments; and so the fall's power, which a later mist may read | `RIVERS:WP2` → `WATERS`' pass (the sheet, by ruling 7), games | [RIVERS](RIVERS/DESIGN.md#the-falls-sheet) |
| **Impulse records**: a place, a vertical impulse, a radius, a tick and a stable ID, which raise interaction waves on any water; refused over capacity in ID order and counted. A footfall in a puddle is one; a raindrop is not, since rain's rings are [wave layers](PUDDLES/DESIGN.md#rain-rings) | games, `RIVERS` (a fall's plunge) → `WATERS` | [WATERS](WATERS/DESIGN.md#interaction-waves) |
| **Rain record**: the rain's flux and the drying rate, in kilograms a square metre a second, held over a tick (uniform over a scene or sampled spatially with 3D drop velocity `v_drop` and typed C09 validity from `CLOUDS`'s `FrontFrame` under [ruling 9](#seam-rulings-for-puddles)), and the flux and sub-canopy drip history of the last second, which the rain state keeps and the rain bands, streaks, splashes and drips read; with it a game's static and moving-receiver shelters, rasterised up to two 2.5D intervals in a column with optional conserving crown/eave interception reservoirs (`WP13`) | games, `CLOUDS` (`FrontFrame` from `PUDDLES:WP10`) → `PUDDLES`, and through it `WATERS`' rain bands | C09, [PUDDLES](PUDDLES/DESIGN.md#rain-and-what-it-reaches), [rulings 9 to 12](#seam-rulings-for-puddles) |
| **Ground wetness**: the pores' fill and the surface water with its cover (plus overland flow vector and footfall modulation when enabled) at a world or moving-receiver point, one function in f64 and in WGSL of prepared fields (2.5D slanted exposure, slope, relief, drainage area) and the rain state a game steps (uniform stores, spatial tiles, moving-receiver slices and tile-binned wet footfalls packed into the single `wetness_field` data texture), reading no camera. A forward surface reads it before it is lit, composed as the cloud factor is, with zero added sampled texture bindings across `WP10` to `WP14`; with no provider a scene compiles the shader text and draws the bytes it does today | `PUDDLES:WP2` (the function), `PUDDLES:WP5` (the provider), `PUDDLES:WP10`–`WP14` (slanted shelter, moving receivers, overland runoff, canopy drips, wet footfalls) → the scene's shader and the cooked material, `WATERS`' film, games | C09, [PUDDLES](PUDDLES/DESIGN.md#wet-ground), [rulings 5 and 10 to 13](#seam-rulings-for-puddles) |
| **Quality knobs**: each cadence and step budget is a runtime value with a declared history invalidation. None changes a physical profile or what a query returns. From `ATMOSPHERE:WP12` a knob may hold one value with the governor off and another at the governor's first tier; a knob that declares no such value is as `APPLE-PRESENTATION:WP7` built it | `WATERS`, `CLOUDS`, `ATMOSPHERE` → the governor in `APPLE-PRESENTATION:WP7` | C04, port decision, [WATERS](WATERS/DESIGN.md#capabilities-recipes-limits-and-knobs), [APPLE-PRESENTATION](APPLE-PRESENTATION/DESIGN.md#the-governors-knobs-and-state-wp7) |
| **Output scale**: on the Mac a generation's output extent is the window's backing extent times an output scale, one of 100, 85, 75, 67 and 50%, and the display's layer scales the drawable to the window. It is 100% except at full screen on a display faster than 60 Hz, where a 3D scene resolves the capability registry's value for the device, and a launch setting forces any step. The frame record and the display record a game reads name the backing extent, the output scale, the output extent and whether a setting forced it. Engine capture's frames have the output extent. A 2D scene, the iPhone shell and Chrome always resolve 100% | `APPLE-PRESENTATION:WP18` (the value for this Mac from its WP17) → games, `SHOWCASE`, `T2-CAPTURE`'s tap, `PLATFORM-RUNTIME-MAC`'s render actor | [APPLE-PRESENTATION](APPLE-PRESENTATION/DESIGN.md#the-output-scale-wp18), [the hardware-native decision](../design/decisions/HARDWARE-NATIVE-ENGINE.md) |
| Typed controls, parameter files, the scene shell on Mac and web | `CREATOR` → `SHOWCASE`, demo scenes for `WATERS` and `CLOUDS` | C11, [G6 decision](../design/decisions/G6-CREATOR-EXPERIENCE.md), [CREATOR](CREATOR/DESIGN.md) |
| **Frame timing feed**: completed frame samples with pass-name GPU timing, each timed pass's begin and end within the timed span, and one timing-demand switch on the frame host (on by default; off writes no timestamps and the sample says GPU time was not requested) | The frame runtime (`APPLE-TILE:WP3` for pass names; the switch by the ruling below; begin and end by [ruling 20 of track 8](#seam-rulings-for-track-8)) → `CREATOR`'s profiler, frames reports, Mac qualification, capture, `GAME-SDK`'s frame cost report | C12, [CREATOR](CREATOR/DESIGN.md#the-frame-timing-feed), [GAME-SDK](GAME-SDK/DESIGN.md#what-a-frame-cost-wp85) for begin and end |
| Engine capture modes and evidence, and a realtime capture's admission policy: `omit` by default, `wait` for a sequence that must keep every submitted frame | `T2-CAPTURE` → every visual work package | C12, [T2 capture](T2-CAPTURE/DESIGN.md) |
| **Resolved selections**: each selectable path tells the game what it resolved to on this device (recipe, reconstructor, display mode, governor state, culling mode), so a run can report what it ran and a fallback cannot pass as the feature | `APPLE-TILE`, `APPLE-PRESENTATION`, `CULLING` → `SHOWCASE`'s exit report | C04, [SHOWCASE](SHOWCASE/DESIGN.md#the-exit-configuration-one-file-three-rows-reported-and-not-echoed) |
| **Exact baselines**: retained references, their owner, and the verifier that one run on main shares between every landing | Each baseline's owner (references), `BASELINE-GUARD` (registry, verifier, reference guard) → every module that edits the covered paths | [Exact baselines](#exact-baselines) |

**Seam rulings for `APPLE-PRESENTATION` WP1–WP3.** Its design proposed nine seams to Thrum Core. Under the loop the
module list settles them. Seams 1–4 are accepted as written there:
- seam 1 (submission-order history acceptance, `history.rs` and `runtime.rs`) is built in WP2, after
  `APPLE-TILE:WP2` has moved `runtime.rs`;
- seam 2 (the view-record change in RENDER-SPEC) is built in WP1, and the builder refreshes the design hashes;
- seam 3 (the third forward target) is built in WP2 across `contribution.rs`, `thrum-asset-gpu` and the sky
  pipeline, keeping COOKED-DRAW's path selection and history rules;
- seam 4 (sky and star motion at infinity) is built in WP1 by the `APPLE-PRESENTATION` builder inside the
  atmosphere shaders, for motion output only.

Seams 5–9 were settled on 14 November 2026, when WP4 to WP12 were planned. Each is built by the
`APPLE-PRESENTATION` builder of the work package named, inside state another module owns, with the behaviour
[its design](APPLE-PRESENTATION/DESIGN.md#wp4-to-wp12-settled-14-november-2026) defines. No item of the owning module
changes and no exact comparison is loosened. Once built, each belongs to its owner: later work there keeps its
tests passing.
- seam 5 (render extent and generation transitions; `PLATFORM-RUNTIME-MAC`'s render actor, the frame runtime,
  and `PLATFORM-RUNTIME-IOS`'s render owner) is built in WP4. The surface lease on iOS is not changed, and iOS keeps
  preparing a new extent in its render owner between two frames. GPU work a module runs off the render thread on
  the game's device runs as a job on the frame host's preparation thread, so that a surface switch can exclude
  every other submitter. The Mac's cadence
  qualification (`PLATFORM-RUNTIME-MAC` WP3) stands for the path it measured, and `SHOWCASE` WP8's attended record
  measures the path as it ships;
- seam 6 (the platform display record, the EDR layer properties, and engine capture's tap reading the float
  target; `thrum-app`'s platform files and `T2-CAPTURE`'s tap) is built in WP6. T2's records in the 8-bit mode
  do not change;
- seam 7 (the governor: missed ticks from the frame host, thermal state from the platform, value commits inside
  a profile generation, and the knob registry) is built in WP7. The aerial lookup's cadence knob is built in
  `ATMOSPHERE`'s files by the WP7 builder if that module has not declared one;
- seam 8 (MetalFX as a provider in `APPLE-TILE`'s native segment) is built in WP8, after `APPLE-TILE:WP11` and
  `APPLE-TILE:WP13`, under [the boundary decision](../design/decisions/G3T-METAL-BOUNDARY.md). `APPLE-TILE` owns the
  segment and its provider interface and builds them in its WP13
  ([ruled 25 November 2026](APPLE-TILE/DESIGN.md#the-native-segment-and-its-providers-wp13), when WP8 found the
  segment built only inside the copy/select witness). The WP8 builder writes the MetalFX provider, and may change
  the interface in `APPLE-TILE`'s files where MetalFX needs something it lacks, leaving the segment's duties where
  they are;
- seam 9 (pipeline preparation: the library cook as a step beside `CONTENT-LOOP`'s cooker, the passthrough
  loader, and a pinned copy of wgpu's Metal backend) is built in WP10 and WP12. The pinned copy arrives in WP10,
  where it carries stage records to shaders compiled ahead of time, and WP12 adds the archive to it. WP12 also
  pins wgpu-core, changed only where a pipeline cache's header is written and checked on Metal, and every module
  builds against that copy too. From WP10
  every module builds against that copy, and its patches leave the WGSL path and every exact baseline as they
  are. No shipping package links the cook, and nothing is posted upstream.

**Seam ruling for `APPLE-PRESENTATION` WP16.** Metal allows a process 32 live timestamp query sets, and passing
that loses the device, so `thrum-render` creates every one at
[one call site](APPLE-PRESENTATION/DESIGN.md#timestamp-query-sets-and-metals-limit-wp16) in the frame runtime's
timing files, which asks Metal first and refuses when the process has none left. The ray build probe asks for a
query set for each mesh build it brackets, in `RayBuildProbe::encode` in `RAY-TRACING`'s
`synthetic/raytrace/build_probe.rs`, so a refusal can reach a probe that is already installed. The
`APPLE-PRESENTATION` WP16 builder changes that one call site to ask there. A refusal means the same for both of
`encode`'s callers, the renderer and the cooked-asset uploader: the mesh build is recorded as it is without a
probe, the mesh answers ray queries, no sample is recorded for that build, and the probe stays installed. No
item of `RAY-TRACING` changes. Once built, the call site belongs to the frame runtime.

The call site answers requests one at a time for the whole process, and its guarantee is bounded by who uses
it: while every timestamp query set created in a process during a request comes through it, no request loses a
device and a refused request leaves nothing behind. A timestamp query set made with
`wgpu::Device::create_query_set` directly is outside that guarantee, and made during a request it can cost the
request its device. So the call site is the one route for code that shares a process with a timed frame host
or a ray build probe: a module that needs a timestamp query set in `thrum-render` creates it there, and
`thrum-render` offers the call site to tests and crates outside it. `SEA`'s test harness
(`crates/thrum-sea/tests/support.rs`) creates its own directly, in test binaries that prepare no timed frame
host and install no probe, and does not change.

<a id="seam-ruling-for-the-output-scale"></a>

**Seam ruling for the output scale (`APPLE-PRESENTATION` WP18 and WP17), 27 November 2026.** The owner chose
120 Hz at full screen on the built-in display with the picture reconstructed below the panel's pixel size:
"So the 120 upscale for full screen."
[The output scale](APPLE-PRESENTATION/DESIGN.md#the-output-scale-wp18) is built by the `APPLE-PRESENTATION`
builder under seam 5's terms, inside state other modules own: the request and its resolution in
`PLATFORM-RUNTIME-MAC`'s platform files and render actor, the frame runtime's extent and transition files, and
the capability registry's row for the device. Engine capture's tap is not changed: it reads the drawable, whose
extent is now the output extent. No item of `PLATFORM-RUNTIME-MAC`, `T2-CAPTURE` or `APPLE-TILE` changes, no
exact comparison is loosened, and a host that resolves 100% draws what it drew. A 2D scene always resolves
100%, so no item of `RENDER-2D` or `GAME-UI` changes; an interface drawn in the frame of a 3D game at full
screen is scaled with the picture, and a module that needs it at the panel's pixel size proposes that here.
WP17's sitting runs `SHOWCASE`'s exit flythrough beside its own route to choose the registry's value, by the
engine's refresh account. Its builder drives the exit configuration's Apple recipe row through `SHOWCASE`'s
launcher or its own proof script, and changes no row, route or content of `SHOWCASE`. [Who judges frame cadence](#who-judges-frame-cadence) assigns the showcase's OS-reported presented intervals to WP8.6 in a window and WP8.14 at full screen.

<a id="seam-ruling-for-atmosphere-wp12"></a>

**Seam ruling for `ATMOSPHERE` WP12, 27 November 2026.**
[The chart cadence](ATMOSPHERE/DESIGN.md#the-chart-cadence-wp12) is a knob in the governor's registry, which
`APPLE-PRESENTATION` owns. Its builder changes the registry in the governor's files, `thrum-render`'s
`contribution/quality.rs` and `runtime/governor.rs`, in one respect: a knob may declare a value it holds with
the governor off that differs from its first tier's
([the governor's knobs](APPLE-PRESENTATION/DESIGN.md#the-governors-knobs-and-state-wp7)). The aerial knob,
`WATERS`' and `CLOUDS`' knobs and the behaviour `APPLE-PRESENTATION` D7.5 proved are unchanged, and the
policy's order stays scale first, then tiers. Once built, the change belongs to the registry's owner.
`CLOUDS`' sky overlay is read by the diffuse and reflection stages in the frame each runs, so under the
governor a cloud's reflection may trail the cloud by up to two refreshes; no item of `CLOUDS` or `WATERS`
changes. It answers the code review's M31.

**Seam ruling for `CREATOR` WP2.** The profiler needs the frame host to stop timing frames while it is off, which
no interface offered. The timing-demand switch and the "not requested" reason are built in `thrum-render`'s
runtime and timing files by the `CREATOR` WP2 builder, after `APPLE-TILE:WP3` is Done, with the behaviour
[CREATOR](CREATOR/DESIGN.md#the-frame-timing-feed) defines. `APPLE-TILE`'s items do not change. Once built, the switch
belongs to the frame runtime: later work there (`APPLE-TILE` WP10–WP12, `APPLE-PRESENTATION`, `EFFECT-GRAPH`) keeps
its tests passing, and any timing it adds, a native segment's included, is not gathered while the switch is off.

**Seam ruling for `CONTENT-LOOP` WP2.** Replacing a mesh row's geometry in a prepared scene needs a change to the
mesh arena and the bucket route, which `CULLING` owns and which no interface offered. It is built in
`thrum-render`'s `synthetic/{mesh_arena,mesh_route,camera_culling,shadow}.rs` and the frame host by the
`CONTENT-LOOP` WP2 builder, after `CULLING:WP3` is Done, with the behaviour
[CONTENT-LOOP](CONTENT-LOOP/DESIGN.md#cooked-mesh-rows-wp2) defines. The route writes a replacement, reports the
write done, and switches the row only in the frame residency's
[publication](CONTENT-LOOP/DESIGN.md#one-publication-one-switch-wp1-wp2) names; `thrum-render` gains no dependency
on `thrum-asset-gpu`. `CULLING`'s items and its exact comparisons do not change. Once built, row replacement
belongs to the route: later work there keeps its tests passing.

<a id="row-base-colour"></a>
**Seam ruling for CONTENT-LOOP WP9 and SHOWCASE WP10.** Each of the two standing rocks already
occupies a still-entity slot. A cooked placement has its own meshlet visibility and draw, so replacing
or overlaying the slot with a placement would break the one-visibility-authority contract. Keep both
slots on CULLING's bucket route. CONTENT-LOOP WP9 owns the optional named base-colour product,
its residency and its switch with the cooked row. Its builder may extend CULLING's row reader and
bucket draw in `thrum-render` and APPLE-TILE's shared scene preparation, forward material binding and
frame host for both Mac recipes and portable WebGPU. WP9 also owns the change to SCENE-VIEWS' secondary
entity draw. Both the main and secondary bucket draws select the row's material binding from the
publication chosen for that frame, including its switch frame. The feature uses the existing material ABI, row
UVs and lighting, keeps depth and Sun casters on the same slot geometry, and preserves bucket order and
every culling oracle. The game's only part in WP10 is the binding declaration, authored rock assets
and proof on the selected cook. The parked SDK model work can consume this seam on its own schedule.
[Content contract](CONTENT-LOOP/DESIGN.md#base-colour-on-a-cooked-mesh-row-wp9) · [Exit inspection](SHOWCASE/DESIGN.md#readable-scatter-and-balloons-wp10)

<a id="seam-ruling-for-atmosphere-m10"></a>
**Seam ruling for `ATMOSPHERE` WP10.** `SHOWCASE` WP5 found that a balloon in the air drops a dark strip on the
ground beyond the Sun cascades, which blinks on and off as it drifts: the top-down caster height map holds its
top, and the march reads that as a tower. The Sun's visibility at a receiver is `ATMOSPHERE`'s, so which casters
that map holds is too. The aloft mark is built by the `ATMOSPHERE` WP10 builder in `thrum-render`'s scene mesh
table and Sun passes (`synthetic/{scene_source,scene_graph,shadow}.rs`), in the bucket route's caster draws
(`synthetic/mesh_route.rs`, `CULLING`'s) and, as one mark on the balloon row, in
`examples/v1-game/src/exit_scene.rs` (`SHOWCASE`'s), with the behaviour
[ATMOSPHERE](ATMOSPHERE/DESIGN.md#what-the-caster-height-map-holds) defines. `CULLING`'s items and exact
comparisons do not change, and an aloft row is left out the same way in every culling mode. `SHOWCASE`'s layout,
generator, routes and launcher do not change. No registered exact baseline moves. Once built, the
membership belongs to the Sun path and the mark to the exit scene.

<a id="seam-ruling-for-atmosphere-wp13"></a>
**Seam ruling for `ATMOSPHERE` WP13, 27 November 2026.** The owner reported Sun shadows that flicker, float
above the ground and stop at a line. The Sun's visibility at a receiver is `ATMOSPHERE`'s, so how many Sun
cascades there are, how they are laid out and which casters each holds are too
([its design](ATMOSPHERE/DESIGN.md#the-suns-cascades-round-the-camera-wp13)). The WP13 builder builds it in
`thrum-render`'s Sun files (`synthetic/shadow.rs`, the Sun read in `synthetic.wgsl`, the cascade record, the
view volume's cascade read and the Sun passes of `synthetic/{scene_graph,scene_source}.rs`), and in four places
other modules own: the bucket route's caster draws and the caster cull (`synthetic/mesh_route.rs` and
`visibility/casters`, `CULLING`'s), for more passes and the size rule; a secondary view's cascade
(`synthetic/shadow/secondary.rs`, `SCENE-VIEWS`'), laid out by the same rule; the typed pass names
(`pass_key.rs`, `REVIEW-RENDER`'s), for the new passes; and `SyntheticView::with_sun_shadow_profile`, which
admits more cascades. The contribution interface does not change: a contribution is asked to draw its casters
into each cascade, as it is asked for two today. No item of `CULLING`, `SCENE-VIEWS`, `REVIEW-RENDER`,
`RAY-TRACING`, `WATERS` or `SHOWCASE` changes. Their tests that `./dev check` runs keep passing, restated for
more passes where they name two, with the same claims (`ATMOSPHERE` WP13.3). The interface rows that say "Sun
cascades" hold as written: the aloft mark, the lent Sun visibility, which `WATERS` WP16 builds as one tap of
whichever cascade holds the point, and a secondary view's one cascade. If `WATERS` WP16 and WP13 are built at
once, whichever lands second carries the other's change. Once built, the layout belongs to the Sun path.

<a id="seam-ruling-for-atmosphere-wp14"></a>
**Seam ruling for `ATMOSPHERE` WP14, 27 November 2026.** The owner amended [decision 34](#owner-decisions):
"Yes, add screen-space ambient occlusion to the default path". Ambient occlusion is how much of the sky's
light reaches a surface, as a Sun shadow is how much of the Sun's, and `ATMOSPHERE` owns both sources and
already owns the Sun's visibility with `RAY-TRACING`'s rays as its traced method. So from WP14 the scene's
ambient occlusion is `ATMOSPHERE`'s: the request, the one method a scene resolves, the read and its
application in the light step, and the screen-space method with its history
([its design](ATMOSPHERE/DESIGN.md#ambient-occlusion-on-the-default-path-wp14)). `RAY-TRACING` keeps the traced
method: its rays, its filter and its channel of the traced visibility history. One authority, so a scene has
one occlusion value at a fragment from one method, and traced occlusion replaces the screen-space method
where a scene asks and rays run. They never stack.

The WP14 builder builds it in `thrum-render`: files of its own for the screen-space pass, and changes in
places other modules built or own. Those are the occlusion selection in `capabilities.rs` and
`synthetic/preparation.rs`, and the read and application in `synthetic/raytrace/ambient*`, which `RAY-TRACING`
WP5 built under [track 5's ruling 6](#seam-rulings-for-track-5) and which pass to `ATMOSPHERE` here; the
forward shader's composition and the light group's two occlusion bindings (the forward pass, as
[APPLE-TILE's design](APPLE-TILE/DESIGN.md#mechanisms) describes it), which gain no colour target; the scene's
graph and the typed pass names (`synthetic/scene_graph.rs`, `pass_key.rs`, `REVIEW-RENDER`'s); the history's
acceptance and reset, by `APPLE-PRESENTATION`'s rules as found; one quality value registered through the
contribution seam's knobs, with no change to the governor's registry or policy; the resolved-selections
record of [track 5's ruling 10](#seam-rulings-for-track-5), whose occlusion line gains the method; and the
showcase's scene setup and proving launch values in `examples/v1-game` and its browser page (`SHOWCASE`'s),
where the valley and the exit scene ask for the screen-space method in every launch.

It follows [the two steps of the forward shader](#held-open-for-after-v1-cluster-level-of-detail-dynamic-gi-and-virtual-shadow-maps)
(ruling 2 there): occlusion is an argument of the light step and reaches indirect light alone (C08). It selects
no guide buffer (ruling 3 there): the pass takes its normals from depth, and no depth prepass is built. A scene
that asks for no occlusion prepares nothing and draws the bytes it drew, so the test scenes of `CULLING`,
`SCENE-VIEWS`, `WATERS`, `CLOUDS` and the rest do not move, and a secondary view reads no occlusion in any
scene. No item of `APPLE-TILE`, `APPLE-PRESENTATION`, `REVIEW-RENDER`, `SCENE-VIEWS`, `CULLING`, `WATERS`,
`CLOUDS` or `SHOWCASE` changes, and no Done item of `RAY-TRACING`. `RAY-TRACING`'s tests that `./dev check` and
the long tests run keep passing, restated only where they name the request, with the same claims: a scene that
prefers traced, where rays run, traces what it traced. `RAY-TRACING` WP6, which is not started, is re-planned
with this ruling and waits for WP14: where rays cannot run, a traced request now resolves to the screen-space
method where it resolved to off. `WATERS` WP16 and `PUDDLES` build in the same shader, so whichever lands
second carries the other's change. Once built, the selection, the read and the screen-space pass belong to the
scene's ambient occlusion.

<a id="seam-ruling-for-effect-graph-m4"></a>
**Seam ruling for `EFFECT-GRAPH` WP4.** `CLOUDS` WP2 found that the interpolation alpha is not the display's time:
it stops at the committed tick, and under a display lead the target is past that tick for part of every tick, so
drift taken by alpha takes a short step and a long one in turn. No interface offered the target's place. The
display phase is built by the `EFFECT-GRAPH` WP4 builder in `thrum-core`'s clock, world lane and clocked world,
the frame host's world observer, effect time and frame sample in `thrum-render`, `thrum-app`'s sky world and
offscreen runner, the V1 game's world wrappers and its capture time record, with the behaviour
[EFFECT-GRAPH](EFFECT-GRAPH/DESIGN.md#the-display-phase-wp4) defines. The phase describes the target the clock
consumes, the host's observed time plus its lead, so alpha is the phase held to 1 in every frame. It adds to
each file and changes two things. The offscreen runner measures its lead from the clock read it gives the world,
where it read the clock twice, so a capture consumes the platform's target exactly
([one read of the clock](EFFECT-GRAPH/DESIGN.md#one-read-of-the-clock), revised 16 November after the design
review). And a world on its own thread shows a delayed frame, one that polls after a tick due later than its
observation was committed, an earlier pair where it took the newest: the Mac window, Mac captures and the
iPhone app meet such frames, and the browser never does
([the frame's pair](EFFECT-GRAPH/DESIGN.md#the-frames-pair), settled 16 November after WP4's first review, with
what each reader sees). Alpha as a function, the lead's 50 ms bound and its statuses, the Mac's render actor, the iPhone's
render owner, the clock's authority and every exact baseline stay as they are, and no item of `CREATOR`, the
platform modules, `T2-CAPTURE` or `SHOWCASE` changes. WP4's second review found that the rule had been written
with display time on the host's clock, which fails after any pause, and
[the timing model](EFFECT-GRAPH/DESIGN.md#the-timing-model) (17 November) restates every rule about a frame's
time as one set, with C02. It changes no phase, alpha or pair that a frame is given. It adds one fact to each
producer: the clock sample states the host time its tick fell due, every implementer of the frame host's world
observer passes it on, and the frame's sample and the capture time record carry it, so `docs/CAPTURE.md`
gains a field and loses none. `thrum-app`'s sky world with a tick duration, which `examples/water` runs,
states its own clock's phase where it reported 1; its alpha and so the sea's images do not move. Readers
change nothing: `CLOUDS` reads the same phase, its design now says that display time is the world's, and its
items stand; readers of alpha are untouched. Once built, the phase belongs with
the clock and the frame host: `HOST` WP2 to WP5, `SESSION` WP7 and later work there keep its tests passing, and a
[driven world](SESSION/DESIGN.md#12-a-driven-world) states its phase and its tick's due time from its driver's
position as a clocked world does from its clock. `HOST` was the other candidate and is not the owner: what a frame tells an effect
about time is `EFFECT-GRAPH`'s interface, and `HOST` waits on seven work packages. Readers are separate. `CLOUDS`
WP2 takes its drift at the phase. `SEA`'s and `WATERS`' wave time, `RENDER-2D`'s sprites and a game's camera and
entities still read alpha and are uneven under a lead by the same arithmetic; each is for its owner's next plan,
the camera and entities with `HOST` WP4's contract.

<a id="seam-ruling-for-effect-graph-wp6"></a>
**Seam ruling for `EFFECT-GRAPH` WP6.** `WATERS` WP19 found that its body query, a pass of the frame, waits for
the next view the frame host admits: with a view skipped for want of a frame slot, 69% of open-water answers
reached the game within two ticks and none within one. Its builder asked the frame host's and `WATERS`'
owners to decide how a tick query is admitted and completed apart from presentation. `WATERS` is not the
owner: C06 gives submission to the one executor, and a contribution holds no device and submits nothing. The
frame lifecycle is `APPLE-TILE`'s, but what was missing is a way for a module to declare a pass that is not
part of a view, and how a module declares its passes and when the host records them is `EFFECT-GRAPH`'s
interface. So [the tick stage](EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6) is `EFFECT-GRAPH` WP6. It is built
by that builder in `contribution.rs` and the graph's declaration checks, in the frame host (`runtime.rs`, its
tokens and its timing files, `APPLE-TILE`'s and `APPLE-PRESENTATION`'s), and in the V1 game's diagnostic
effect with its browser qualification, with the behaviour that design defines. `advance_without_rendering`
keeps its contract and its tests. After [the design's review](../../.orchestrate/evidence/EFFECT-GRAPH/design-review.md)
two shells change too, each in one place and by the same builder. The Mac's render actor
(`crates/thrum-app/src/app/render_actor.rs`, `PLATFORM-RUNTIME-MAC`'s and `HOST`'s) asks the host for tick
work before its wait for a frame slot, so a posted pass is not charged that wait. The iPhone's render owner
(`examples/v1-game-ios`, `PLATFORM-RUNTIME-IOS`'s) gives its host a submission permission made of its
surface lease, the epoch of the frame request it is serving and its background flag. The host enters it
before it records a tick submission and confirms it last before that submission's submit. A tick submission
so has the guarantee against a revocation that [the lease](PLATFORM-RUNTIME-IOS/DESIGN.md) gives a frame's
section, and no more (C06): none is entered after a revocation, one already entered is refused at its
confirmation, one past its confirmation is made, at most one for each revocation, and UIKit never waits.
After [the second review](../../.orchestrate/evidence/EFFECT-GRAPH/design-review.md) a third place changes,
by the same builder: `thrum-app`'s sky world (`crates/thrum-app/src/sky.rs`, which `WATERS` gave a tick
under [its ruling 3](#seam-rulings-for-sea)) hands a game's fixed update the endpoint of each tick, the
world epoch, the timeline and the tick, beside the tick number and duration it gives today. A post is asked
on that endpoint, the world owns it, and `examples/water` builds unchanged until `WATERS` WP19 reads it.
The wait's length, the lead, the lease's protocol, the frame's present section and every call into
the host stay as they are, and the browser page is not edited. No item of `APPLE-TILE`, `APPLE-PRESENTATION`,
`HOST`, `CREATOR`, `PLATFORM-RUNTIME-MAC` or `PLATFORM-RUNTIME-IOS` changes, and no exact baseline moves: a
scene with no tick pass makes the submissions it makes today, and one with a tick pass compiles the same frame graph. C02, C06, C07 and C09 hold as written, and
[the design](EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6) says how. Once built, the tick submission belongs to
the frame runtime and the stage to `EFFECT-GRAPH`'s seam: later work there keeps their tests passing.
`WATERS` WP19 then moves the body query to the stage in its own crate. The other route in the builder's
handoff, a path that draws the same scene and still meets the query's age, is not taken: a view is optional
by C02, and a gale's frame costs more than a tick on a busy machine.

<a id="seam-ruling-for-effect-graph-wp7"></a>
**Seam ruling for `EFFECT-GRAPH` WP7.** `WATERS` WP16 found that its caustic field, which is drawn with
additive blending and read by forward in the same frame, has no stage: `simulate` hands an effect a compute
pass, and every stage that draws has the scene's attachments bound or runs after the receivers are shaded.
Which kinds of pass a stage admits is `EFFECT-GRAPH`'s interface, so
[a `simulate` pass that draws](EFFECT-GRAPH/DESIGN.md#a-simulate-pass-that-draws-wp7) is `EFFECT-GRAPH` WP7,
built by that builder in the seam's own files (`contribution.rs`, `contribution/graph.rs`,
`contribution/list.rs`, through which a water scene reaches the stage, `synthetic/{contributed,scene_graph}.rs`,
the 2D scene's preparation check) and the V1 game's diagnostic effect with its browser qualification. It is
not a fourth ruling for the `WATERS` WP16 builder to build
beside [rulings 5 to 7](#seam-rulings-for-waters): those add a reader to another module's pass, and this
changes what a stage hands every effect, with rules of its own to refuse and to prove. The executor begins
the pass and derives its load and store (C06), and the effect attaches only its own textures. No item of
another module changes and no exact baseline moves: a scene with no drawing pass compiles the passes and the
storage it compiles today, and `thrum-water` builds unchanged until `WATERS` WP16 declares its draws. The
other route in the builder's handoff, a compute producer of the same field, is not taken:
[the design](EFFECT-GRAPH/DESIGN.md#research-and-selection) says why. Once built, the draw belongs to
`EFFECT-GRAPH`'s seam, and later work there keeps its tests passing.

<a id="seam-rulings-for-sea"></a>

### Seam rulings for WATERS

Water draws after opaque geometry, and two things it needs there are not in `EFFECT-GRAPH`'s after-opaque
stage as designed. Both are built in `contribution.rs` and `synthetic/{contributed,scene_graph}.rs` by the `WATERS`
builder, after `EFFECT-GRAPH:WP3` is Done, with the behaviour [WATERS](WATERS/DESIGN.md#the-surface-and-the-frame-contract)
defines. `EFFECT-GRAPH`'s items do not change and its tests keep passing: a scene with no effect that uses them
compiles to the same passes and storage as before. If WP3 as built already allows either, nothing is added. A
third ruling covers the water example scene, the first game after the V1 game to run on the shell with a world
that ticks.

1. **An after-opaque pass may write scene depth** (`WATERS` WP2). The stage let an effect read depth and write
   colour, motion and reactive coverage. Water that left depth alone would hand reconstruction the depth of
   whatever lies behind the water, and a cloud march drawn later would run through it. Stored depth still follows
   the union of its readers.
2. **An effect's own pass may read scene colour and scene depth as textures and write only that effect's
   targets** (`WATERS` WP8). Water copies opaque colour and depth only inside the screen rectangles its readers
   need: the bodies a scene registers, water thin enough to see through, and the screen while water still enough
   to mirror is in view. On an open sea with no body in view that is nothing. It does not request the shared
   refraction copy. Depth cannot be sampled
   in the pass that writes it, so the gather is a pass of its own.

3. **The window, the page and the capture tap for a second ticking game** (`WATERS` WP2 on the Mac, WP3 in Chrome;
   `CREATOR`'s and `PLATFORM-RUNTIME-WEB`'s shell in `thrum-app`, `T2-CAPTURE`'s tap and the scene packaging
   scripts). `examples/water` is a game on the shell with its own ticking world and the engine's sky. Whatever the
   shell, the page, the packaging or the tap still assume of the V1 game, or of the sky kit's world that never
   ticks, is made a property of the game. The V1 game, the starter and the creator scenes build, run and draw as
   they did, no item of an owning module changes, and no engine crate gains a type or file of the water scene.
   `CREATOR` WP2 and WP3 edit the same crate; the `WATERS` builder integrates on top of what has landed.

4. **A mirror view is `SCENE-VIEWS`' to draw** (`WATERS` WP14). Water mirrors scenery the camera cannot see by
   reading a second draw of the scene, from the camera's mirror image. That draw needs the scene's culling,
   lights, shadows and air for another view, which no effect may reach, so it is a module of its own with the
   [secondary-view interface](#interfaces) and not work the `WATERS` builder does in the renderer's files. Every
   other original `WATERS` work package is built without it. WP49 reuses this interface for graded charts.

Three more, for [light under water](WATERS/DESIGN.md#light-under-water-caustics-shafts-and-the-meter), are
built by the `WATERS` WP16 builder with the behaviour that design defines. No item, test, bound or reference
of `ATMOSPHERE` or `APPLE-PRESENTATION` changes, and a scene with no water provider and a camera with no
medium factor composes the shader text and draws the bytes it does today.

5. **A water provider on the direct-Sun path** (`WATERS` WP16; `synthetic/scene_source.rs`, the light group and
   `thrum-render`'s atmosphere files). The forward shader's direct Sun is `sun_irradiance · sun_factor ·
   cloud_factor`. A water provider may register a Sun-path factor with its textures, composed there as the
   cloud factor is, and, for a receiver the provider reports as under water, the point at which that
   receiver's Sun visibility is read. C08 says caustics are an illumination contribution with an explicit
   owner; this is that contribution, and V3 still applies each direct path once. `CLOUDS`' factor is
   unchanged and multiplies with it.
6. **A lent Sun visibility** (`WATERS` WP16; the lent environment products). An effect may read the scene's
   Sun visibility at a world point, one tap of the scene's cascades and height map, for volume samples of
   its own. `ATMOSPHERE`'s view volume reads the scene's shadow itself and is not changed by this.
7. **A medium factor on the incident meter** (`WATERS` WP16; `synthetic/view.rs` and `synthetic/exposure.{rs,wgsl}`,
   V4's). The camera request's incident meter takes three numbers that multiply the light it reads. C07's
   request stays a declared physical incident meter: the factor is the medium's transmission to the metering
   point, as [ruling 3 for `CLOUDS`](#seam-rulings-for-clouds) gives the meter the cloud factor there.

Once built, rulings 1 and 2 belong to `EFFECT-GRAPH`'s seam, ruling 3 to the shell's owners, rulings 5 and 6
to `ATMOSPHERE` and ruling 7 to `APPLE-PRESENTATION`: later work there
keeps their tests passing, and `CLOUDS` uses the same accesses and adds none.

The stage the caustic field is drawn in is not among these. `EFFECT-GRAPH` WP7 builds it, by
[its own ruling](#seam-ruling-for-effect-graph-wp7), and `WATERS` WP16 waits for it.

### Seam rulings for RIVERS

Running water is charts in `WATERS`' map, wave layers in its field, births in its foam and records in its
interaction step, so most of what `RIVERS` builds at run time lies in `WATERS`' crates, and after `SEA`'s last
work package in the two sea crates. Each ruling is built by the `RIVERS` builder there, with the behaviour
[RIVERS](RIVERS/DESIGN.md#mechanisms) defines. No item, test, bound or reference of `WATERS` or `SEA` changes,
and all keep passing. A scene with no river, no flow bands and no falls compiles to the same shader text,
passes and storage, and `thrum-water-model` gives it the same answers to the bit. `WATERS`' builder edits the
same crates; whichever lands second integrates on top. Two of these replace what
[WATERS' design](WATERS/DESIGN.md#what-the-later-modules-build-on) expected of this module: the flow's roughness
is no longer a gain on the wind's cascades (ruling 3), and a reach no longer keeps its prepared flow whatever
its source's stage (ruling 2). [RIVERS' design](RIVERS/DESIGN.md#judged-from-first-principles) gives the reasons.

1. **A chart's end may be a brink** (`RIVERS` WP2; the map's preparation in `thrum-water-model`, and the map on
   the GPU in WP6). Beside a source end and a mouth, a chart may declare a brink end: a stretch of its footprint's
   edge where the ground drops away and the water leaves as a fall. Preparation's rule for a footprint's edge
   does not refuse a cell on a declared brink, and the chart's row there is its own, with no mix. The ground
   below a brink is in no body. A chart whose source is a fall has no source body, as a spring has none.
   That ground ends at the receiving water (`RIVERS` WP6): where a body's level stands above the foot of the
   rock, the ground under it is that body's, and the rock above its waterline is its shore margin, as on any
   bank of [the map's](WATERS/DESIGN.md#the-water-map). Only the rock above that margin is in no body.
   Preparation does not refuse a basin's fill for reaching a brink from below, nor the reach below a fall for
   standing against the brink's cells, which bank it and hold none of its water or margin. It refuses a fall
   whose foot the map can give a level as high as the lip, over the range of every stage and gauge that sets
   that level, a joined body's backwater among them, whatever kind of body receives the fall.
2. **A chart may hold several flow samples** (`RIVERS` WP3 in `thrum-water-model`, WP4 in `thrum-water`). Each
   sample is a chart's grids with a gauge level. The chart's row at a point is the mix, linear in the gauge, of
   the two samples that bracket it: the source body's level where the chart has one, else the river's own
   stage. Every chart of one river takes the same gauge. Between two samples each cell also has a prepared
   **wetting gauge**, and holds no water, wave support or shore margin below it: a cell that only the upper
   sample wets, and that is reached through another such cell, stays dry until that cell is wet, so a hollow
   behind a ridge is never filled from the level beside it. The solve writes the gauges, spreading water from
   the lower sample's wet cells and from where each inflow enters, so a reach the lower sample leaves dry
   wets from its landing when the lip above it runs. From its wetting gauge a cell's level and current run
   linearly to the upper sample's, which for a bank cell is the level of the water beside it. A chart with one sample is
   unchanged, and its stage adds to its level as [the map](WATERS/DESIGN.md#the-water-map) says.
3. **Flow bands** (`RIVERS` WP3 in `thrum-water-model`, WP5 in `thrum-sea` and `thrum-water`). The world's wave
   field gains two layers the wind does not fill, of the cascades' kind, generated only where a scene's profile
   names them. A chart's row holds a gain for each, which may be any size the depth limit allows, and every
   other body's is zero. Every reader of the wave layers, the game's query among them, reads them through the
   one sum, with the rules a cascade has. Their cadence is a knob for the display alone: on a frame whose
   query dispatch holds a point over a chart with a flow gain they are evaluated at that frame's `t`, whatever
   the cadence and the camera, so no query answer changes with either. `WATERS:WP16`'s caustic field reads them too; whichever of it and
   `RIVERS` WP5 lands second makes
   that so.
4. **Births from a chart's loss and at a plunge** (`RIVERS` WP5 and WP6; the foam's births in `thrum-water`), by
   the bounded rule the foam's other births use.
5. **A current ladder in the interaction step** (`RIVERS` WP6; the interaction step in `thrum-water`. An f64
   reference of the ladder in `thrum-water-model` is a diagnostic a builder may add, and is not required). A
   region whose wet cells run at different currents is stepped with a
   few carriage currents whose span, as vectors, holds them, and each cell takes the blend of the outputs
   carried at the currents that bracket its own, as the depth ladder blends by depth. So two sets of rings raised at once
   on a pool and on a riffle are each carried by their own water, whatever the other's strength. On still
   water and on a uniform current the ladder has one current and the step is what it was.
6. **A river selection in `examples/water`** (`RIVERS` WP4). The game gains a selection that is off by default.
   With it off, the game's ground, bodies, tick page, compiled graph and frames are what they were, and the
   hand-made channel is `WATERS`' stand-in as built. With it on, the island's ground gains a valley, a spring
   and a cliff, and its rivers are solved. `RIVERS` adds its cases and scenes to `scripts/check_water_browser.mjs`
   and `scripts/water_cost.py` and changes none of theirs.
7. **The sheet, and the Sun's shadow on water** (`RIVERS` WP6 and WP7; the water's contribution in `thrum-water`).
   A fall's sheet is drawn by a pass of the water's contribution that runs before its gather, under
   [rulings 1 and 2 for `WATERS`](#seam-rulings-for-waters), and writes colour, depth, motion and reactive
   coverage. Once `WATERS:WP16` has built the lent Sun visibility, the direct Sun on a sheet, on foam and in the
   surface's Sun lobe takes it at the surface point, so water in a hill's shadow is not lit by the Sun. If
   `WATERS` has built that by then, nothing is added.

8. **Surveyed flow and graded reflections.** RIVERS WP16 exposes registration and inactive flow
   through the existing map and water report in the water crates. WATERS WP49 selects and filters
   chart reflections independently of registration using the existing horizontal secondary views.
   RIVERS WP17 owns current transport and the final look in motion. WATERS owns reflection failures
   found there. Neither changes the secondary camera contract or adds a second surface.

Once built, the changes inside `WATERS`' own files belong to `WATERS`: later work there keeps their tests
passing. The files `RIVERS` adds stay its own.

### Seam rulings for PUDDLES

Rain's water is a body in `WATERS`' map, wave layers in its field, a level of its interaction waves, its
film and levels of its mirror, and wet ground is a read in the forward shader, so most of what `PUDDLES` builds at run time lies in
other modules' files. Each ruling is built by the `PUDDLES` builder there, with the behaviour
[PUDDLES](PUDDLES/DESIGN.md#mechanisms) defines. No item, test, bound or reference of `WATERS`, `SEA`,
`RIVERS`, `ATMOSPHERE`, `COOKED-DRAW`, `CONTENT-LOOP` or `SHOWCASE` changes, and all keep passing. A scene with
no hollows body, no rain capability and no wetness provider compiles to the same shader text, passes and
storage and draws the same bytes, and `thrum-water-model` gives it the same answers to the bit. `WATERS`' and
`RIVERS`' builders edit the same crates; whichever lands second integrates on top. Three of these replace what
[WATERS' design](WATERS/DESIGN.md#what-the-later-modules-build-on) and the interface table expected of this
module: a puddle is not a basin with a seed (ruling 1), a raindrop is not an impulse record (ruling 3), and
the film is drawn off the shore (ruling 4). [PUDDLES' design](PUDDLES/DESIGN.md#judged-from-first-principles)
gives the reasons.

1. **A hollows body in the map** (`PUDDLES` WP1 in `thrum-water-model`, WP3 in `thrum-water`). Beside the sea,
   the basin and the chart, a game may declare hollows: a rectangle with a bed of its own, a label for each
   cell and a level for each hollow, which the game sets with the tick as it sets a stage. A point's water is
   its cell's hollow's level where that stands above the bed. Inside the rectangle the map's bed is the
   body's own; its row has no current and no wind gain. Its identity and generation do not change as its
   puddles join and part, and a change of its levels relabels the interaction waves' regions and resets no
   state. Preparation refuses a hollows body with a cell in another body's water or shore margin anywhere in
   that body's stage range, so this settles how puddles merge without changing what preparation refuses of a
   basin: two basins that would merge are still refused.
2. **A fine interaction level** (`PUDDLES` WP8, in `thrum-water-model` and `thrum-water`, after `WATERS:WP6` has built the interaction step it extends). A profile may name
   a third level, of 2 cm cells with a depth ladder from 5 mm and surface tension in its frequency, which
   takes the waves under 1 m from the near level, so that no wave is on two levels, and steps one tick at a
   time. With none, the two levels hold and step what they did.
3. **Rain bands** (`PUDDLES` WP2 in `thrum-water-model`, WP4 in `thrum-sea` and `thrum-water`). The world's wave
   field gains two layers that are a function of time and of the rain's committed rate over the last second, and
   keep nothing of their own between frames, generated only where a scene's
   profile names them. Every body's row has a rain gain, exposure times the depth response at the point, and
   every reader of the wave layers reads them through the one sum, with the rules a cascade has. They are
   layers beside [`RIVERS`' flow bands](#seam-rulings-for-rivers) and share nothing with them.
4. **The film over standing rain water** (`PUDDLES` WP5; the water's contribution in `thrum-water`). The film
   `WATERS` draws on sand the waves wash is also drawn over a hollows body's ground, wherever the wetness
   function gives surface water and no puddle stands, with the cover as its weight. It stays a declared
   residual: no depth, no query, no optical depth.
5. **A wetness provider on the forward surface** (`PUDDLES` WP5; `synthetic/scene_source.rs` and
   `synthetic.wgsl` in `thrum-render`, and the cooked material in `thrum-asset-gpu`). A scene may register a
   provider of ground wetness with its textures, composed into the scene's shader as the cloud factor is and
   read by every contribution that compiles it. A surface's base colour and roughness take the wet look
   before it is lit, after any material hook. The light, the shadows, the air, the cloud factor and
   `WATERS`' Sun-path factor are applied as they were. `WATERS` WP16 adds to the same shader; whichever lands
   second integrates.
6. **A rain selection in two games** (`PUDDLES` WP3 in `WATERS`' `examples/water`, WP6 in `SHOWCASE`'s
   `examples/v1-game`). Each game gains a selection that is off by default. With it off, the game's ground,
   bodies, world, tick page, compiled graph and frames are what they were. With it on, the game keeps a rain
   state in its world and steps it, registers the wetness provider, and adds ground with hollows: a yard on
   the island, and in the valley a patch of ground beside the terrain, with the water's contribution.
   `PUDDLES` does not edit the showcase's terrain, generator, routes or exit configuration, and adds its cases
   to `scripts/check_water_browser.mjs`, `scripts/check_v1_browser.mjs` and `scripts/water_cost.py` and changes
   none of theirs. Putting rain in the V1 exit scene by default would change the exit, which is the owner's.
7. **The Sun's shadow on the film** (`PUDDLES` WP7). [`RIVERS`' ruling 7](#seam-rulings-for-rivers) gives the
   surface's Sun lobe the lent Sun visibility once `WATERS:WP16` has built it; the film's Sun lobe takes it
   too. Whichever of `RIVERS` WP7 and `PUDDLES` WP7 lands first builds the surface's.
8. **Mirror levels of a hollows body** (`PUDDLES` WP7; the mirror views' selection and lookup in
   `thrum-water`, which `WATERS:WP14` builds). A hollows body has no one level. It gives the mirror each
   puddle's level and the ground's height where its film stands. Each frame those are grouped into bands no
   taller than the profile's tolerance for hollows, 5 cm in the first, and a band's plane is its lowest
   water, so a view's cut removes nothing above a water it serves. Bands rank for the profile's views with
   every other level, by the screen area of their water and with `WATERS`' hysteresis. The lookup starts
   from the surface point's own height and refuses a sample that lies below it. Rain water in no band
   with a view takes the screen's reflection, as `WATERS`' third level does. `WATERS`' rule for its own
   bodies, its items and its tests are unchanged.
9. **Spatial weather and unified sheltered streaks** (`PUDDLES` WP10; `thrum-cloud-model`, `thrum-clouds`
   and `thrum-water`). `FrontFrame` exposes spatial surface/point horizontal precipitation flux `F_horiz`,
   3D drop velocity `v_drop` and typed C09 domain/validity status (`Valid`, `Outside`, `Unavailable`,
   `Stale`, `Unsupported`), never silently turning a missing source into dry calm air. When `PUDDLES`
   shelter and impacts run in a front scene, one open-air streak pass draws slanted rain and cuts off under
   2.5D world and moving-receiver shelters without duplicating `CLOUDS`'s unsheltered `shower` streaks inside
   roofs or boat cabins. `CLOUDS`'s approved design and open items are unchanged.
10. **Single-texture packing, Portable binding fit, spatial rain bands and stateless splashes** (`PUDDLES`
    WP10; `thrum-water`, `thrum-render`, `thrum-asset-gpu`). To stay inside Chrome WebGPU's (`DeviceProfile::Portable`)
    `16`-sampled-texture, `12`-uniform-buffer and `8`-storage-buffer (`20` total buffers) per-stage ceilings
    when `CLOUDS` and `PUDDLES` prepare together: (a) 2.5D shelter intervals, spatial wetness tiles, overland
    runoff vectors, moving-receiver transforms/slices and tile-binned wet footfalls pack into addressed rows of
    the existing `RGBA32Float` `wetness_field` data texture (`textureLoad`), adding zero new sampled texture
    bindings to the forward shader or `wet_film`; (b) forward preparation (`16/16` sampled textures with front
    `sun_optical_depth`, `wetness_field`, `sun_path` caustics and `ScreenSpace` AO when `has_ground_band ==
    false`) omits the forward `Ground` band via `CloudVariant::without_ground()` whenever binding `has_ground_band`
    would exceed `limits.max_sampled_textures_per_shader_stage` (matching `environment_products_for_receiver`,
    while keeping `Ground` band bound on Metal and prepared for the view volume and exposure), and lends
    `ChartBindings::Storage` when Portable uniform pressure requires it; and (c) `thrum-water` extends
    `portable::fit_receiver` and `portable::draw_shader` across `rain`, `standing_film` (including the
    non-gather `ShaderOptics::Film` path) and `lens_buffers.is_none()` (alongside `EnvironmentProducts` lending
    `ChartBindings::Storage` under uniform pressure), folds `RainSurface` into `Rain::canopy` rows or an
    existing water buffer so `rain` adds zero separate fragment buffers (with near-field coupled water rings
    using two extra array layers of `cascades` and window rows in `Rain::canopy`, keeping worst-case connected
    `CLOUDS` + `hollows` + `rain` + `interaction` + `foam` + `lens_history` + `scene_mirror` within `<= 20`
    total fragment buffers: `<= 12` uniforms and `<= 8` storage), and keeps `standing film` on its dedicated
    `standing film field` bind group even when `foam` whitewater is active so `WET_GROUND_BINDING` stays out of
    `water field`. Near the viewer, one stateless impact-anchored drop schedule couples trackable falling
    streaks, `after_opaque` surface splashes and near-field `cascades` water rings drop by drop (including
    first and last drops at a wind-moving shelter edge), handing over smoothly across distance and above a
    trackable rate ceiling to rate-matched streaks and spatial/slanted periodic `RainBands` (recording
    prescribed-lake and sea receipts in C09's `external-reservoir` account), lit by `ATMOSPHERE` and thinned by
    a quality knob (`Off` to `Ultra`) without `PARTICLES` WP1.
11. **Moving rigid receivers and boat decks** (`PUDDLES` WP11; `thrum-rain-model`, `thrum-water`,
    `thrum-render` and `examples/water`). A moving rigid craft steps a body-local 2.5D shelter grid and
    deck wetness slice on the world tick using relative drop velocity `v_rel = v_drop - v_body_at(q)`, shades
    both custom craft draws (`examples/water`'s launches) and cooked entity draws from `wetness_field`, carries
    `WP10`'s coupled near-field drop events into body-local coordinates for deck/cabin streaks and plank-locked
    splashes (including first and last drops along the turning cabin lee), and projects a wind-slanted rain
    shadow (with moving-hull interception on near-field lake drops) onto the water body's `RainBands` and
    splashes beneath it. All open `WATERS` and `RIVERS` work packages and items stay untouched.
12. **Kinematic overland slope runoff and canopy/eave post-shower drips** (`PUDDLES` WP12 and WP13;
    `thrum-rain-model` and `thrum-water`). `Tree` and `RainState` gain optional topological downslope routing
    with finite Manning travel speed (`h_runoff >= 0`) driving advected drainage-concentrated `wet_film`
    threads into receiving hollows on arrival (`WP12`), and optional conserving crown/eave interception
    reservoirs `C(x, z)` whose post-shower `q_drip` drives coupled gravity-accelerating drips ending where and
    when their ground splashes and pool rings begin after open-air rain ends (`WP13`). Static cooked crown and
    roof triangles are read without touching `VEGETATION` WP5 or `COOKED-DRAW` WP6.
13. **Walker sole moisture and evolving wet footfalls** (`PUDDLES` WP14; `thrum-rain-model`, `thrum-water`,
    `thrum-render`, `thrum-asset-gpu` and `examples/water`). `thrum-rain-model` steps left/right walker sole
    moisture and a bounded world- or moving-receiver-anchored ring of `FootfallRecord`s under the receiving
    `GroundClass`'s own `step_store` (depleting by pace, displacing thin film, impressing soft soil, washing
    out under fresh rain and drying sheen-first, darkness-last), read from tile-binned rows of `wetness_field`
    in `wet_material` and `wet_film`.

Once built, rulings 1 to 4, 8 and 10 to 13 belong to `WATERS`, ruling 5 to the owners of the files it is in
(`ATMOSPHERE` for the scene's composed shader, `COOKED-DRAW` for the cooked material), ruling 6 to each game's
owner and ruling 9 to `CLOUDS`: later work there keeps their tests passing. The files `PUDDLES` adds stay its
own. Every work package from `PUDDLES` WP10 to WP15 is built by the owner's visual battery Codex session, not
by orchestrate's builders, and held by the lead for that session ([decision 101](#owner-decisions)): `WP10`
lands first, `WP11`, `WP12`, `WP13` and `WP14` depend only on `WP10` and can proceed independently, and `WP15`
waits as a heading on `WP10`–`WP14`, `WATERS:WP36` and `GAME-SDK-3D:WP9`.

### Seam rulings for SCENE-VIEWS

A secondary view runs the scene's own shader from another camera, so everything the shader reads that belongs
to a view has to exist for a second view, and each of those has an owner. Each ruling is built by the
`SCENE-VIEWS` builder in the owner's files, with the behaviour [SCENE-VIEWS](SCENE-VIEWS/DESIGN.md#mechanisms)
defines. No item, test, bound or reference of an owning module changes, and all keep passing. A scene that
declares no view compiles to the same shader text, passes, pipelines and storage and draws the same bytes as
before, but for where ruling 3 lays its height map out.

1. **Slots on the contribution seam** (`SCENE-VIEWS` WP1; `contribution.rs` and
   `synthetic/{contributed,scene_graph}.rs`, `EFFECT-GRAPH`'s). A contribution may declare secondary-view
   slots, ask for them in its upload, opt in to drawing in views, and read its own slots' colour, depth and
   record in its own passes, as [ruling 2 for `WATERS`](#seam-rulings-for-waters) reads scene colour and depth.
2. **A camera-drawn compaction against another volume** (`SCENE-VIEWS` WP1; `visibility.rs` and
   `synthetic/{camera_culling,mesh_route,buckets}.rs`, `CULLING`'s). One more compaction of the scene's
   instances for each asked view, against that view's frustum, clip plane and least size, into lists of its
   own, as `CULLING` already culls casters for each Sun pass. Occlusion is never used in a view, and the main
   view's lists, bits and byte-equality with Direct are untouched.
3. **Lighting products for a second view** (`SCENE-VIEWS` WP1; `synthetic/{shadow,cluster}.rs` and
   `atmosphere/{graph.rs,aerial.wgsl}`). A view has Sun cascades fitted to its own frustum by the scene's
   fit, a cluster table built by the scene's pass, and an aerial volume from `ATMOSPHERE`'s aerial pass.
   The caster height map and the air's shadow heights stay one of each for the frame, laid out round the
   main camera's horizontal position by the scene's fit, and a view reads them unchanged. They are a view's
   own only on the main camera's vertical, so a request from a camera off it is refused when it is asked for.
   The fit lays that map out from the position a camera declares and no longer from one taken back out of
   its view matrix, in every scene, so that every camera on a vertical has the one map
   ([why](SCENE-VIEWS/DESIGN.md#where-the-height-map-is-laid-out)). It is the one change here that reaches a
   scene with no view: its bytes differ only where its camera's matrix had rounded its position across a
   texel's edge of the map. No registered exact baseline is expected to move, and rule 1 of
   [Exact baselines](#exact-baselines) applies if one does.
   For a view that asks for **air from the plane**, which must be level, the pair at a point is the
   transport from where the point's line of sight crosses the view's clip plane to the point, sampled at
   the true positions beyond the plane with the line's own direction and the scene's Sun visibility there,
   and nothing before the crossing. The view's volume is the pass's own for an observer at the plane's
   height, on every line whether or not it crosses, so the pass gains no second integrator; the decoder
   reads it by a fragment's distance beyond its own crossing. That product, drawn by the main view from the
   crossing, is what a view's air is held to. Air from a plane that is not level is refused. The reader owns
   the stretch from its own camera to the plane. With no such request the pass writes what it writes today, and the main view's
   shader text is unchanged. A view has clear air where a scene declares the view volume.
4. **A view that is not presented** (`SCENE-VIEWS` WP1; `synthetic/view.rs`, `APPLE-PRESENTATION`'s view
   record). [C07](../design/CONTRACTS.md) now names a secondary view: a product of its presenting view that
   publishes no frame contract, has no history key and is never given to a reconstruction provider. It takes
   the frame's jitter phase at its own extent and the frame's exposure sample.
5. **Cooked placements in a view** (`SCENE-VIEWS` WP2; `thrum-asset-gpu`, `COOKED-DRAW`'s paths and
   `CONTENT-LOOP`'s residency). The cooked contribution opts in: the direct path draws its placements in a
   view, and the indirect path culls meshlets for the view into arguments of its own. If the indirect path
   cannot hold a second set inside a device's limits, a view of cooked placements resolves to the direct
   path and reports it. Residency, publication and the main view's path selection are untouched.

6. **Sun layers at upload** (`SCENE-VIEWS:WP5` → `ANIMATION:WP3`). In `thrum-render`'s contribution and
   synthetic shadow and view paths, SCENE-VIEWS exposes [the current lateral fit](SCENE-VIEWS/DESIGN.md#sun-layers-at-upload)
   for main and secondary views before caster bounds are collected. The renderer owns the fit and draw identity.
   ANIMATION owns pose selection and per-view instance lists in `thrum-asset-gpu`.

Once built, each belongs to the owner of the files it is in: later work there keeps its tests passing.

### Seam rulings for CLOUDS

Clouds shade and light the world through `ATMOSPHERE`, and four things they need are not in its lent interface
as `ATMOSPHERE:WP5` built it. Each is built in `thrum-render`'s atmosphere files by the `CLOUDS` builder, with the
behaviour [CLOUDS](CLOUDS/DESIGN.md#what-clouds-asks-of-other-modules) defines. `ATMOSPHERE`'s items, tests,
bounds and references do not change and keep passing. A scene with no cloud provider composes the same shader
text and draws the same bytes as today, which is that module's cue E3. `ATMOSPHERE` WP6 edits the same files;
whichever builder lands second integrates on top. A fifth ruling covers the two games clouds are shown in.

1. **A provider may write the Sun-path optical depth on the GPU** (`CLOUDS` WP2). WP5's field is CPU bytes with a
   rigid drift, read along the true Sun, and a receiver below its lowest Sun elevation or outside its region gets
   exactly 1. A provider may instead register a 2D texture that its own `simulate` pass writes, with, each
   frame, its plane, region, displacement and validity, the **path direction** its columns follow, a border
   width and one `tau_far`. Such a field has no lowest elevation: the provider keeps its path direction a
   continuous function of the true Sun (`CLOUDS` holds its elevation at a floor), and a receiver is projected
   to the plane along it at every Sun elevation. Its factor is `mix(exp(-tau_far), exp(-tau), w)`, where `w` is
   1 inside the region, falls smoothly to 0 across the border inside the region's edge, and is 0 outside. So
   the factor is continuous in the Sun's elevation and across the edge, whatever the field holds there. The
   CPU-fed form states none of these and its receivers get exactly what they do now. A receiver at or above the
   plane, and an invalid frame, still get exactly 1.
2. **Aerial transport to a far sky point** (`CLOUDS` WP3). The lent aerial operation stops at 32 km. For a point
   beyond it on a ray that ends in the sky, it returns the transmittance chart's ratio between the two ends, and
   an in-scatter that is the sky's radiance in that direction apportioned by optical depth: a stated
   approximation, continuous at 32 km and exact at infinity. At 32 km and nearer the operation is unchanged.
3. **A sky overlay in the reflection and diffuse products** (`CLOUDS` WP8). A provider may register a small cube
   of `(S,T)` in physical units. The reflection and diffuse producers then filter a sky whose radiance in each
   direction is `T·L + S`. The lent sky radiance stays cloud-free, and the provider lights itself from that. If
   the incident-light meter has a Sun term without the cloud factor, it gains it at its metering point.
4. **A haze scale** (`CLOUDS` WP8). A provider may give one number a frame that multiplies the solar part of the
   aerial in-scatter. Transmittance and the night term are untouched. It is the stated approximation
   `ATMOSPHERE`'s design left to `CLOUDS` for in-scatter under cloud: no shafts and no colour shift. A scene
   that declares the view volume does not take it, because there the air is lit sample by sample through the
   cloud factor; whichever of `CLOUDS` WP8 and `ATMOSPHERE` WP7 lands second makes that so.
5. **A cloud selection in two games** (`CLOUDS` WP2 in `SHOWCASE`'s `examples/v1-game`, WP11 in `WATERS`'
   `examples/water`). Each game gains a selection that is off by default. With it off, the game's world, tick page,
   compiled graph and frames are what they were, and no item of the owning module changes. With it on, the game
   keeps a weather state in its world, adds the cloud contribution after any sea, and the labelled stand-in
   shade provider is not used. `CLOUDS` does not edit the showcase's generator, routes or exit configuration.
   Putting clouds in the V1 exit scene by default would change the exit, which is the owner's. With the
   Ground capability the selection also gives the weather the game's surface field, made in the game from its
   own terrain heights (`CLOUDS` WP14) or its own bed and water levels (`CLOUDS` WP11), and declares the view
   volume.

Rulings 6 to 8 are `ATMOSPHERE`'s own work packages and not the `CLOUDS` builder's, because the view volume is
large, has its own inspections and must leave the V1 scene untouched:

6. **The view volume takes a provider's medium coefficients** (`ATMOSPHERE` WP8), as
   [the interface](#interfaces) states. `ATMOSPHERE` never evaluates a density, a phase or a medium's own
   shadow, and a provider never integrates the air.
7. **A ground band of the Sun-path optical depth** (`ATMOSPHERE` WP8). A provider may register optical depth
   toward the Sun at heights above the ground, with its mapping and a border width, and with where the land
   blocks the Sun beyond the shadow cascades kept apart from it. The band holds the whole path: the
   provider's march from each node to where the ray leaves the band, plus the 2D field's value there. The
   one cloud-factor function makes one read: the band at a receiver's own position for a receiver inside
   it, and the 2D field at or above the band's top and outside its region. It never adds the two, so an
   upper cloud dims a receiver in the band once. The factor is continuous at the band's top, where the
   band's value is the 2D field's, and mixes to the 2D field's across the band's border. Only the view
   volume's cells read the land's blocking; no surface does.
8. **The air's haze is an input** (`ATMOSPHERE` WP7) of two numbers: its amount, as the clear air's visual
   range, and its kind, as an Ångström exponent from 0 to 2. The defaults are today's constant and an exponent of
   0, today's grey aerosol, so a scene that sets neither draws as before, and neither number moves the epoch when
   it moves. The weather state holds both (`CLOUDS` WP13 the range, WP16 the exponent); `ATMOSPHERE` turns them into
   the aerosol in each band ([its design](ATMOSPHERE/DESIGN.md#the-view-volume-haze-fog-and-light-near-the-camera)).

Ruling 9 is outside `ATMOSPHERE`. The `CLOUDS` builder builds it in `thrum-render`'s contribution seam and the
frame host's extent preparation, which are `EFFECT-GRAPH`'s, `SCENE-VIEWS`' and `APPLE-PRESENTATION`'s:

9. **A contribution may hold storage sized by the scene's extent** (`CLOUDS` WP15). With
   [a stop at every pixel's depth](CLOUDS/DESIGN.md#the-visible-layer) the cloud layer is addressed by render
   pixel, so it must grow with the scene, where every earlier contribution kept storage of a fixed size through
   a resize. A contribution says whether an extent needs more than it holds. One that does supplies a job that
   prepares the replacement where the frame host prepares its own targets for that extent. On the Mac that is
   the preparation worker, and the switch installs what the worker made and creates no texture, view, bind
   group or pipeline, as [the Mac's lifecycle](APPLE-PRESENTATION/DESIGN.md#the-lifecycle-of-a-generation-build-wp4)
   requires. The ruling adds to a resize and changes none: when no contribution needs more, a resize is
   prepared, refused and published as it was before the ruling, for one contribution and for a list of them,
   whether or not a member declares secondary view slots and whether or not such a member has bindings of its
   own to replace. [`CLOUDS` WP15.17](CLOUDS/DONE.json) lists the cases. The three owners' items, tests and
   bounds do not change and keep passing.

Once built, rulings 1 to 4 belong to `ATMOSPHERE`: later work there keeps their tests passing. Rulings 6 to 8
are its own from the start. Ruling 9, once built, belongs with the seam's owners in the same way. `CONTENT-LOOP`'s
anticipated cook-time atlas is not asked for: a game stacks its shapes into one `TVOL` source of power-of-two
slabs, cooked as any volume is. Its mips stay inside a slab only down to the level with one texel a slab, so
`CLOUDS` reads no coarser level and holds its coordinate inside the slab
([CLOUDS](CLOUDS/DESIGN.md#placed-volumes)); nothing is asked of the cooker.

Track 3's interfaces are in [their own table](#interfaces-track-3).

## Exact baselines

An **exact baseline** is a set of retained bytes that a proof compares rendered output with, byte for byte. Each
has one owner. On 11 November `APPLE-PRESENTATION` WP1 applied jitter to every game view, which moved every
rasterised pixel of `APPLE-TILE`'s WP0 baseline. The builder changed two exact tests in `./dev check` to absorb it,
and the change merged. `APPLE-TILE` WP2 was then claimed on evidence from a binary built before its rebase
([APPLE-TILE WP2 review](../../.orchestrate/evidence/APPLE-TILE/WP2-review.md), MF1;
[APPLE-PRESENTATION WP1 review](../../.orchestrate/evidence/APPLE-PRESENTATION/WP1-review-1.md), MF1). Three rules close those holes.

<a id="proofs-run-once-on-main"></a>

**Ruling: proofs run once, on main (15 November 2026).** Rule 2 first asked every builder for a proof of the
exact content it pushed. Main changed the covered paths about every 20 minutes and a proof took about 16, so
with more than three covered merges an hour a proof was usually void before it could be used. In one day four
work packages reached Ready for Review against 419 commits, 163 of 288 background jobs failed, and the one GPU lock
was busy 92% to 94% of the day, mostly in rebase, re-prove and merge attempts that failed. Of 79 verifier runs,
one failure was a real pixel change and 21 were flakes or infrastructure
([the report](../../.orchestrate/evidence/BASELINE-GUARD/WP2-replan/proof-regime.md)). The owner approved its regime: "Ok, let's
get the script and skill changes done then once we've got orchestrate to where it needs to be, let's get the
lead on Thrum working." and "We want all these fixes in place before I head to bed tonight." In the lead's
session that day the owner said "Go ahead" to a check that only warns, an hourly verifier on main, `gpu: 2,
chrome: 1`, `BASELINE-GUARD` re-planned, the rule and skill text updated, and an unintended image change
sitting on main for about two hours.

- **What changed.** Rules 2 and 3 are written again below. Rule 1 stands. A proof before the merge is no longer
  asked of anyone, and `./dev check` no longer refuses for the lack of one.
- **Earlier text.** The rules below supersede earlier module guidance that assigns a main-branch check to
  a work-package item, tells the builder to mark an item passed from a shared run, or requires a verifier
  run before landing outside an approved refresh or a verifier-specific qualification.
- **The rulings on [a frame that varies under load](#a-frame-that-varies-under-load) and
  [a fixed capture that stalls](#a-fixed-capture-that-stalls).** On main, the script's second attempt stands in
  for the builder's second run: a run that passes on its retry is recorded by the script and needs no record
  from a module. Their conditions and records now apply to a `verify --full` run made for a planned refresh, and
  to a module that disputes a failure which held on main.
- **Not done here, recorded as later work.** A `./dev check` that tests only the crates a merge batch affects,
  with a full run on main every few hours; and a two-minute tier of the native matrix for routine runs on main,
  which needs a ruling with `APPLE-TILE`, whose sampling it is.

**1. An exact comparison is its owner's interface.** A builder never changes another module's retained
references, its comparison, its tolerance or its sampling (accepting the closest of several frames, for example),
nor an exact test of output another module owns, to make its own change pass. The registry, the verifier and the
reference guard of rule 2 are `BASELINE-GUARD`'s in the same way. When its change fails one, it stops, writes the proposal in
its log and ends `BLOCKED`; a planner settles it here with the owner, as for any interface. A change that needs
different output is built behind a selection whose default leaves every registered image exact, which is how MF1
was fixed: jitter is enabled only with explicit temporal sampling. When a work package is meant to change the default output,
its planner names here, before it is built, which baselines move and which work package of the owner refreshes them.
A refresh records the cause and the old and new hashes in both modules' logs. Nobody refreshes a baseline
silently. A loop builder pushes a covered-path change only through `land` with its check on, never
`land --no-check`. Any other thread that pushes one runs `./dev check` on the exact commit it pushes.

<a id="ruling-on-the-filtered-sun-shadow"></a>

**Rule 1 ruling on the filtered Sun shadow, 23 December 2026.** After a pass on `5a6af602f`,
`exact-images` failed twice on `bbd50d17b` at `apple-tile-native` / `portable-sdr-approach`.
Undoing just the two Sun shader edits in `914071927` [restored both Mac recipes](../../.orchestrate/evidence/CLOUDS/player-battery/sun-first.md).
The default should close the leak where the near and far filters each miss part of a solid obstruction.
That includes the doorway and the same leak in the retained valley, where the mirror sphere blocks
the whole solar disc. The broad filter also [shades unobstructed faces and ground](../../.orchestrate/evidence/CLOUDS/player-battery/solar-cone.json).
The shader must fix that fault before any refresh.

- **Limit.** Only a reduction of leaked direct Sun on receivers proved fully occluded by the submitted
  geometry may move a reference. Account for every changed region on each target. Sunlit and partly lit
  surfaces and everything outside the proven leak stay byte-identical. Rounding alone authorises no
  change, even one code value or one binary16 step. Sample identity, exposure, proof content, sampling,
  comparisons and exact equality stand.
- **Owner and order.** The lead holds [`APPLE-TILE:WP21`](APPLE-TILE/DESIGN.md#closing-the-sun-leak-wp21)
  exclusively for the owner's visual battery Codex session, outside the first release's 40 places.
  That session commits the final shader repair first on its branch. After independent design approval
  it measures `apple-tile-native` and all four registered Chrome sets on that repair, regenerates only
  the references it proves moved and verifies the result. Merge the repair, references and registry
  together under rule 2. If the repair already landed, follow it immediately with the verified refresh
  against that landed code. If all five sets already match, drop WP21 and leave the registry untouched.
  Rule 2's response to a fault on main still applies.

**2. After the merge: one run on main proves every landing.** The main-branch check `exact-images`, declared in
`ORCHESTRATE.md`, runs the verifier that [BASELINE-GUARD](BASELINE-GUARD/DESIGN.md) WP1 built on main's tip:
`python3 scripts/exact_baselines.py verify --full`, in the script's own clean checkout, holding the `gpu` and
`chrome` locks. It draws fresh output on the Mac and in Chrome and compares it with every registered baseline,
byte for byte. One run covers every commit merged since the last one, whoever merged them.

- **When it runs.** The lead calls `main-check --due` each hour. `exact-images` is due on a changed main tip
  at the interval registered in `ORCHESTRATE.md`, currently four hours.
- **When it fails.** The script runs it again once. A failure that holds is traced over main's commits since
  the last pass to the first that fails, and the result names that commit and its module. That module fixes it
  as its next task. If no fix has merged an hour after the commit is named, the lead reverts the commit. Every
  other module keeps merging meanwhile.
- **What is accepted.** Main can hold an unintended image change until the next scheduled run detects it.
  Work-package completion proceeds independently of that run.
- **Before the merge.** No image run is needed. `./dev check` runs the CPU-only reference guard. Each registry
  entry pins its definition (all fields except `pin` and `refresh`) and the paths and Git object IDs of its
  retained files and `comparison_files`. A changed pin requires a changed refresh naming an existing anchor
  here, a module and a work package. The guard prints pins computed from HEAD and rejects uncommitted protected
  changes. Commit protected changes, copy the computed pins into the registry, record the refresh and commit
  before checking. An owner editing a comparison file follows the same procedure, naming its ruling or the
  ownership rule. An added or redefined baseline needs a pin and refresh; a planner retiring one moves its
  identity and owner to `retired` with a refresh naming the ruling. The registered set is checked against
  the registry at the merge base with main, so deleting an entry alone fails.
- **What does not change.** Bytes are compared exactly. The verifier does not retry inside a run, accept a
  nearer frame, skip a record or compare within a tolerance.
- **A planned refresh** is the one run made before a merge. A work package that a ruling here allows to move a
  baseline regenerates the references on its candidate, runs `verify --full` there under the `gpu` lock, and
  updates and commits the pin and refresh, and merges the change, references and registry in one landing,
  so the next run on main passes with them.
- **What a planned refresh changes in the registry** (16 November 2026) is two fields of each baseline whose
  reference moved, and nothing else: the `pin`, to the value the guard prints for the committed references,
  and the `refresh`, to the anchor of the ruling that allows it with the refreshing module and work package. A
  baseline whose reference did not move keeps both. Every definition, `covered_paths` and the retired list
  stay as they are, and so does every comparison file. Where a ruling or an item written before the guard
  says the registry stays as it is, it means this. Only the guard reads the two fields: the verifier, the
  comparisons and the game do not. So a commit whose whole diff is those fields changes nothing that was
  drawn or compared, and no image proof made before it is made again for it. A rebase that changes a pin,
  because main changed a comparison file, is settled the same way: the builder copies the pins the guard
  prints and keeps its own refresh.
- **A relocation is separate.** Moving the retained files to another folder changes paths, which a refresh does
  not. [The ruling on where retained references are kept](#ruling-on-relocated-references) says which paths
  follow the files and what still may not change.

<a id="the-covered-paths-are-derived"></a>

**Unlinked crates leave the covered paths: withdrawn (15 November 2026).** `BASELINE-GUARD` WP2 was to take the
files of crates the game never links out of the proof's key, so that fewer rebases lapsed a proof. No proof is
asked before a merge now, so nothing lapses and the narrower key has no use. The work is set aside unmerged, and
[the design](BASELINE-GUARD/DESIGN.md#later-work) records it. The covered paths are the listed paths in the
table below, whole, and they key the verifier's record.

**3. At the claim: work-package proofs.** An item check proves what the work package can show on its
checkout. Orchestrate refuses `main-check` inside an item check, including through
`python3 scripts/exact_baselines.py verify`. The reference guard in rule 2 handles registered files at the
merge, and the scheduled run handles rendered output on main. Keep work-package checks for their own
behaviour, including planned refreshes and verifier-specific qualifications. Every exact or visual proof
records the revision, clean-diff hash and binary hash it ran on, and that revision is the commit claimed.
A reviewer who finds a baseline, the registry, the verifier or an exact test changed by a module that does
not own it, with no ruling here, records a Must Fix.

| Baseline | Owner | What it pins | Compared by | Covered paths |
|---|---|---|---|---|
| `examples/v1-game/tests/fixtures/exact-images/native/` | `APPLE-TILE` | On the Mac, for both recipes: submitted SDR and scene-linear bytes at the moving route's checkpoints, Sun and night stills at 1080p, and letterbox bytes in two surface formats | `scripts/apple_tile_m1.py` and `scripts/apple_tile_m2.py`, on a release build of the commit and a fresh cook of the showcase valley | Listed: `crates/`, `examples/v1-game/`, `scripts/`, `tools/`, `.cargo/`, `.config/exact-baselines.json`, the workspace manifest, lockfile and toolchain file, and all registered retained files. |
| Four Chrome manifests: `examples/v1-game/tests/fixtures/exact-images/chrome/prechange-chrome-fixed-manifest.json.gz` (day, submitted SDR), and under `examples/v1-game/tests/fixtures/exact-images/chrome/` the `manifest.json.gz` of `chrome-prechange-linear-3` (day, scene-linear), `chrome-prechange-night-sdr` and `chrome-prechange-night-linear` | `APPLE-TILE` | Chrome's portable output on the moving route: for each of 481 records, the identity fields and the SHA-256 of the frame's decoded bytes | A fresh Wasm build and `fixed` capture of the commit, compared record by record with the retained digests by `scripts/apple_tile_m1_compare_browser.py` | The same |
| `examples/v1-game/tests/fixtures/showcase/valley-baseline.json` | `SHOWCASE` | The six route stops on both targets, within thresholds, not exactly. Not in the verifier | `python3 scripts/run_v1_showcase.py check` | The same |
| `examples/v1-game/tests/fixtures/showcase/exit-baseline.json`, created by `SHOWCASE` WP5, with one baseline per row planned for WP7 | `SHOWCASE` | The six stops of the exit scene, within thresholds, not exactly. Not in the verifier | `python3 scripts/run_v1_showcase.py check --exit` | The same |

The verifier, `python3 scripts/exact_baselines.py verify --full`, runs the first two rows.

**Ruling on the Chrome reference (with `APPLE-TILE`).** The complete reference captures, 481 frames each, were
kept only in the scratch of the builder that made them, so a clean checkout could not run the byte comparison.
The retained manifests are the reference: each holds every record's identity fields and the SHA-256 of its decoded
bytes. A fresh frame whose decoded bytes hash to the retained digest is taken as byte-equal. `BASELINE-GUARD` WP1
adds this reference-by-digest mode to `scripts/apple_tile_m1_compare_browser.py`; the script's byte mode, the
retained files and `APPLE-TILE`'s items do not change. If a set does not match on untouched main, the builder
ends `BLOCKED` and `APPLE-TILE` refreshes it under rule 1.

<a id="ruling-on-native-mip-bias"></a>

**Ruling on the material mip bias (with `APPLE-TILE`).** `APPLE-PRESENTATION` WP5 deliberately restored
the [designed mip bias](APPLE-PRESENTATION/DESIGN.md#techniques-and-evidence) of −1 at native width in
`32dfd3c14`, including with temporal reconstruction off. That changes `apple-tile-native` starting at
`portable-sdr-approach`. The formula applies on every target. The lead extended the ruling after a matched
Chrome WebGPU control recovered all 1,924 retained frames by restoring zero bias in the spatial branch.
`APPLE-PRESENTATION` WP14 regenerates the affected native references and all four registered Chrome manifests
with `APPLE-TILE`'s capture scripts. Both modules' logs record the cause and each replaced file's old and new
SHA-256. The refresh follows rule 2, including `verify --full` on the candidate before landing.
The registry changes the five refreshed baselines' pins and refresh records. Each refresh names
`ruling-on-native-mip-bias`, `APPLE-PRESENTATION` and `WP14`. The comparison files and their sampling stay as
they are. Report any other baseline mismatch to the lead with its capture record.


<a id="ruling-on-atmosphere-m9"></a>

**Ruling on `ATMOSPHERE` WP9 (with `APPLE-TILE` and `SHOWCASE`), 14 November 2026.** WP9 is meant to change
the default output of every scene: the aerial pass no longer stops a line of sight at the model's ground
([its design](ATMOSPHERE/DESIGN.md#the-air-at-the-ground)). It is not built behind a selection, because the
stop is a defect of the one aerial product and a selection would keep it in every scene that did not ask.

- **Which baselines move.** All five registered sets are expected to: `apple-tile-native` and the four Chrome
  manifests. Each holds terrain that reads a line which met the ground: low ground 3 to 12 km from the
  valley's cameras, up to 0.4% of the covered pixels at the route's checkpoints, 4% to 5% in the sunset still
  and 0.1% to 0.2% in the night still
  ([the planner's reading of the mesh](../../.orchestrate/evidence/ATMOSPHERE/design-proof/README.md), a prediction and not a
  GPU run). Those pixels gain haze. The sky, the stars, the near ground, the props and the letterbox bars are
  predicted not to move. WP9's builder records which sets did move.
- **Who refreshes them.** The change and the references land together, as rule 2's planned refresh, so no
  work package of `APPLE-TILE`'s could hold them. By this ruling WP9's builder regenerates each reference that moved, from the changed commit, with `APPLE-TILE`'s own
  scripts, in the landing that makes the change. In the registry it changes the `pin` and the `refresh` of
  each baseline whose reference moved, as rule 2's planned refresh says, and the refresh names
  `ruling-on-atmosphere-m9`, `ATMOSPHERE` and `WP9`. Every other field of the registry, the comparisons, their
  sampling and every script stay as they are. The refresh is `APPLE-TILE`'s in every other respect: `ATMOSPHERE` WP9.5 holds
  the verifier at the starting commit and at the claimed one and the old and new hashes in both modules'
  logs, WP9.6 has a reviewer see that only distant low terrain moved, and `APPLE-TILE` WP12 reruns its exact
  matrices on the refreshed references with its items unchanged.
- **Other baselines.** `SHOWCASE`'s six route stops are compared within thresholds; WP9.7 runs that comparison
  with its baseline and thresholds as they are. If it fails, the builder ends `BLOCKED` and `SHOWCASE`
  settles it. Any other module's exact test that WP9 moves is that module's under rule 1, and the builder
  ends `BLOCKED` with it.
- **Everyone else.** Nothing is owed: the run on main after WP9's landing compares with the new references,
  and a module whose work package carries the verifier as an item needs no change.

<a id="ruling-on-atmosphere-wp13"></a>

**Ruling on `ATMOSPHERE` WP13 (with `APPLE-TILE` and `SHOWCASE`), 27 November 2026.** WP13 is meant to change
the default output of every scene with a Sun shadow: the two fitted cascades become a nested set round the
camera, read with a wider filter and a bias counted in texels
([its design](ATMOSPHERE/DESIGN.md#the-suns-cascades-round-the-camera-wp13)). It is not built behind a
selection, because the flicker, the gap at a caster's foot and the line where shadows stop are defects of the
one Sun visibility every scene reads.

- **Which baselines move.** `apple-tile-native`, `chrome-day-sdr` and `chrome-day-scene-linear` are expected
  to: each holds the sphere's and the rock's shadows and the terrain's own. The two night sets hold no Sun
  shadow and are predicted not to move. The pixels that move lie where a Sun shadow or its soft edge falls
  and at the foot of an object; the sky, the stars and the bars are predicted not to. WP13's builder records
  which sets moved.
- **Who refreshes them.** As for [`ATMOSPHERE` WP9](#ruling-on-atmosphere-m9), the change and the references
  land together as rule 2's planned refresh, so no work package of `APPLE-TILE`'s could hold them. WP13's
  builder regenerates each reference that moved, from the changed commit, with `APPLE-TILE`'s own scripts, in
  the landing that makes the change. In the registry it changes the `pin` and the `refresh` of each baseline
  whose reference moved, and the refresh names `ruling-on-atmosphere-wp13`, `ATMOSPHERE` and `WP13`. Every
  other field of the registry, the comparisons, their sampling and every script stay as they are. Both
  modules' logs record the cause and each moved reference's old and new SHA-256. `ATMOSPHERE` WP13.9 holds
  this, and WP13.10 has a reviewer see that only shadows moved.
- **`SHOWCASE`'s two thresholded baselines.** The bare valley's six stops and the exit's rows show the same
  shadows and are expected to move past their thresholds at the stops where a prop's shadow shows. They are
  not in the verifier and nothing on main compares them. WP13's builder does not touch them. `SHOWCASE`
  replaces them in its next work package by [its own refresh](SHOWCASE/DESIGN.md#the-route-check-sees-a-missing-prop),
  which keeps their identity and thresholds and records the cause, as its design provides for a reviewed
  change that moves a stop. Until then a run of `SHOWCASE`'s comparison reports those stops over.
- **Other exact tests.** Any other module's exact test that WP13 moves is that module's under rule 1, and the
  builder ends `BLOCKED` with it. A test that compares a run with itself, as `CULLING`'s and `SCENE-VIEWS`'
  equalities do, needs no change.
- **Everyone else.** Nothing is owed: the run on main after WP13's landing compares with the new references.

<a id="ruling-on-atmosphere-wp15"></a>

**Correction to the WP13 native refresh, 29 November 2026.** The final guard-band refresh in
`6d7412a2b` retained native bytes that a clean build of its own source cannot reproduce.
[The two Metal controls](../../.orchestrate/evidence/ATMOSPHERE/WP15-plan/README.md) place the discrepancy
at that refresh. Under rule 2, `ATMOSPHERE` WP15 corrects `APPLE-TILE`'s `apple-tile-native` references
before WP14. The permitted changes are the native fixtures whose stored pixels differ from clean WP13,
their corresponding retained presentations, the native registry entry's `pin` and `refresh` (naming
`ruling-on-atmosphere-wp15`, `ATMOSPHERE` and `WP15`), and the cause and old/new file hashes in both
modules' logs. The existing comparisons, identities and sampling govern the repair. All four Chrome sets
serve as controls in the full verification. WP14 then proves its off path against this corrected starting
point before its separate ambient occlusion refresh.

<a id="ruling-on-atmosphere-wp14"></a>

**Ruling on `ATMOSPHERE` WP14 (with `APPLE-TILE` and `SHOWCASE`), 27 November 2026.** WP14 is meant to change
the showcase's default output: the valley and the exit scene show screen-space ambient occlusion in every
launch ([its design](ATMOSPHERE/DESIGN.md#ambient-occlusion-on-the-default-path-wp14)), by the owner's
amendment of [decision 34](#owner-decisions). The engine's own default stays off, so the selection rule 1 asks
for exists; it is the showcase's default that moves, because the owner asked for the default path.

- **Which baselines move.** All five are captures of the valley as the game launches it, and all five are
  expected to move: `apple-tile-native`, `chrome-day-sdr`, `chrome-day-scene-linear`, `chrome-night-sdr` and
  `chrome-night-scene-linear`. Sky light reaches the ground by day and by night. At 1× the visible darkening is on
  surfaces within about the occlusion radius of another surface, at the foot of the sphere, the rock and the
  cubes and in terrain creases. The sky, stars and bars keep their bytes. WP14's builder records which sets
  moved. [WP14.8](ATMOSPHERE/DESIGN.md#exact-baselines-for-wp14) gives the stored-step allowance for smooth
  ground beyond the radius.
- **Who refreshes them.** As for [`ATMOSPHERE` WP13](#ruling-on-atmosphere-wp13): WP14's builder regenerates
  each reference that moved, from the changed commit, with `APPLE-TILE`'s own scripts, in the landing that
  turns occlusion on in the showcase. In the registry it changes the `pin` and the `refresh` of each baseline
  whose reference moved, and the refresh names `ruling-on-atmosphere-wp14`, `ATMOSPHERE` and `WP14`. Every
  other field of the registry, the comparisons, their sampling and every script stay as they are. Both
  modules' logs record the cause and each moved reference's old and new SHA-256. `ATMOSPHERE` WP14.7 holds
  this, and WP14.8 has a reviewer see that only occlusion moved them.
- **After WP13.** WP14 follows the [WP15 correction](#ruling-on-atmosphere-wp15) to WP13’s native references.
  Its off comparison uses those corrected native bytes and the four existing Chrome manifests.
- **`SHOWCASE`'s two thresholded baselines.** The bare valley's six stops and the exit's rows show the same
  contacts and may move past their thresholds. They are not in the verifier and nothing on main compares
  them. WP14's builder does not touch them. `SHOWCASE` replaces them by
  [its own refresh](SHOWCASE/DESIGN.md#the-route-check-sees-a-missing-prop), as the ruling on WP13 says.
- **Other exact tests.** No other module's scene asks for occlusion, so none is expected to move. One that
  does move is that module's under rule 1, and the builder ends `BLOCKED` with it.
- **Everyone else.** Nothing is owed: the run on main after WP14's landing compares with the new references.

<a id="ruling-on-culling-m3"></a>

**Ruling on `CULLING` WP3 (with `APPLE-TILE` and `BASELINE-GUARD`), 14 November 2026.** WP3's builder stopped under rule 1: on Metal
the valley drawn Direct is not one image under GPU load, the correction moves `APPLE-TILE`'s references, and no
plan said who owned either ([its design](CULLING/DESIGN.md#wp3-one-image-under-load) has the defect, the
mechanism and the evidence). The correction is an all-ones coverage output on the forward shader's opaque
fragment entries, which stops the driver's triangle merging. It is not built behind a selection, because the
variation is a defect of the one forward pass, and a selection would leave it in every scene that did not ask
and in every exact test of the default.

- **Who builds the correction.** `CULLING` WP3's builder, in `thrum-render`'s forward shader and wherever else
  an opaque forward fragment entry takes an implicit derivative. No work package is added to `APPLE-TILE`, which
  has a builder on WP10. Once built, the output belongs to the forward pass: later work there keeps it, and an
  opaque fragment entry added by any module writes the same output.
- **Which baselines move.** `apple-tile-native` is known to: 8,303 pixels of `portable-sdr-approach` on the
  candidate, and the verifier stopped there, so the other native references and the four Chrome manifests are
  unmeasured. Pixels on shared triangle edges of textured or shadowed opaque geometry are expected to move in
  every set that holds such geometry; the sky, the stars and the letterbox bars are not. WP3's builder records
  which sets moved.
- **Who refreshes them.** As for WP9, the change and the references land together, as rule 2's planned
  refresh, so no work package of `APPLE-TILE`'s could hold them. By
  this ruling WP3's builder regenerates each reference that moved, from the changed commit, with `APPLE-TILE`'s
  own scripts, in the one landing that adds the output. In the registry it changes the `pin` and the `refresh`
  of each baseline whose reference moved, as rule 2's planned refresh says, and the refresh names
  `ruling-on-culling-m3`, `CULLING` and `WP3`. Every other field of the registry, the comparisons, their
  sampling and every script stay as they are. The references stay `APPLE-TILE`'s in every other respect: `CULLING` WP3.10 holds
  the verifier at the starting commit and at the claimed one and the old and new hashes in both modules' logs,
  WP3.11 holds the proof that the corrected image no longer varies, WP3.12 has a reviewer see that only shared
  triangle edges moved, and `APPLE-TILE` WP12 reruns its exact matrices on the refreshed references with its
  items unchanged. No other change of WP3 may move a reference.
- **Proved once, then merged.** (16 November 2026; replaces "Qualified before the push" of 15 November.) The
  earlier text had WP3.11's campaign, WP3.12's difference images and `verify --full` pass on a local candidate
  before the push, and had the campaign stand, path by path, for the commit pushed and the commit claimed.
  The builder enforced that order with a chain of jobs, each asserting the one before, which rebuilt the proof
  before the merge that [proofs run once, on main](#proofs-run-once-on-main) removed: a job audit of 16
  November traced about 30% of all failed background jobs and five failed GPU holds to it. WP3 now lands as
  rule 2's planned refresh, like any other. The branch regenerates the references, runs `verify --full` once
  and commits the pins, and `merge` lands the output, the references and the pins together. No proof is made
  again for a rebase unless the rebase changes a registered reference. If the refresh proves wrong after it
  lands, rule 2's course applies: the module fixes it or the lead reverts the merge.
  [`CULLING`'s design](CULLING/DESIGN.md#how-it-lands) has the order, and forbids the builder a landing
  pipeline of its own.
- **The loaded proof is made on main.** (16 November 2026, later that day; replaces "tied to main through the
  references".) The registered references are drawn Direct. A build that lost the output's effect on Direct's
  pipelines draws the old bytes and fails the main-branch check on every run, but Frustum, Occlusion and the
  bucket route prepare pipelines of their own, which no reference draws. A campaign made on the branch
  therefore says nothing sure about a culled or bucket pipeline that the rebase changed. So WP3.11's campaign,
  the build with the output taking turns with a control without it under counted load, is taken once after
  the merge, on a build of a commit of main that holds the landing, over the cube route and the bucket route.
  It is taken again only if WP3 itself merges another change to what the game is built from, never because
  main moved. It is one job of the builder's, with nothing chained to it. If the build with the output
  differs there, the builder ends `BLOCKED` and a planner settles here what main keeps. After WP3 no standing
  loaded proof guards those pipelines: the ruling on
  [a frame that varies under load](#a-frame-that-varies-under-load) stops any module whose exact comparison
  varies on content that holds the output. [The design](CULLING/DESIGN.md#what-a-campaign-stands-for) says
  what the campaign stands for.
- **Order with `ATMOSPHERE` WP9.** Both landings regenerate references. Whichever lands second rebases, holds a
  verifier pass at its new starting commit (the main-branch check's, or one `verify --full` of its own) and
  regenerates from there. Each records its own old and new hashes, so the two causes stay apart.
- **Other baselines.** `SHOWCASE`'s six route stops are compared within thresholds, which stay as they are.
  Any other module's exact test that the output moves is that module's under rule 1, and the builder ends
  `BLOCKED` with it.
- **Everyone else.** Nothing is owed: the run on main after the landing compares with the new references. Exact
  tests that compare a run with itself need no change, and stop
  varying under load once they are built on it.

<a id="ruling-on-culling-wp6"></a>

**Ruling on `CULLING` WP6, 22 December 2026.** On Metal the all-ones coverage output also stops the GPU from skipping hidden surfaces.
[WP6](CULLING/DESIGN.md#opaque-shaders-and-hidden-surfaces-wp6) tries a replacement that Metal alone is handed, made in one place where
shader modules are created. The two rulings that ask for the output, [WP3's](#ruling-on-culling-m3) above and
[the guide buffers'](#held-open-for-after-v1), stand as written.

- **What an opaque fragment entry owes.** The same before WP6, after it lands and if it stops, on every backend: it writes the all-ones
  `sample_mask` in its WGSL, and its module is created through `DeviceSite::create_shader_module`. This covers the main view, a
  secondary view, the ambient receiver, a contribution's own entries and any later prepass.
- **Who changes what.** WP6 changes that creation step and no entry. No other module edits an entry for it, removes the mask or adds a
  Metal form of its own.
- **What Metal runs.** The replacement if WP6 lands, and the mask as today if it stops. It is not a selection: no scene chooses, and
  every scene on one device gets the same form. WebGPU always runs the mask.
- **Which baselines may move.** `apple-tile-native` alone, and only by rounding, because the new form can compile to different
  arithmetic. If one does, WP6's builder regenerates it with `APPLE-TILE`'s own scripts in the same landing, as
  [rule 2's planned refresh](#proofs-run-once-on-main), naming `ruling-on-culling-wp6`, `CULLING` and `WP6`, and both logs record the
  old and new hashes. A difference that follows triangle edges is the fault WP3 corrected. It is not refreshed, and the mask stays.
  The Chrome sets don't move.

<a id="ruling-on-the-exit-light"></a>

**Exit lighting and content, 1 December 2026.** ATMOSPHERE WP18 owns the noon and night sky, the light and
aerial perspective on balloons, the terrain lighting at the sunset edge and the clear Sun disk. It follows
the Mac portable disk through the shared sky draw and the portable recipe to submitted output, using Mac
Apple and hardware Chrome as controls. APPLE-TILE owns recipe integration and its retained exact sets.
SHOWCASE WP10 owns the scatter, balloon geometry, materials and layout. Its changed cook precedes WP8.

Under rule 2, ATMOSPHERE WP18 may refresh APPLE-TILE's native and four Chrome sets where the reviewed light
changes registered pixels. Compare the candidate at matching sample identities, inspect what moved, and
regenerate the affected references with the owner's tools. Verify the candidate with `verify --full` under the GPU lock, then land the code,
references and registry together. For each affected set record the computed `pin` and `refresh` naming
`ruling-on-the-exit-light`, `ATMOSPHERE` and `WP18`. Both modules' logs give the cause, old and new SHA-256
for each moved reference, and the sets reproduced byte for byte. Preserve comparator code, sample identities,
registry definitions and exact equality.

SHOWCASE WP10 owns the thresholded bare-valley and exit comparisons. It may refresh bare-valley grids for
the reviewed lighting at fixed thresholds and calibrate the exit for its new root by WP7's rule. The content
change is confined to the populated exit and carries fresh three-row culling receipts. BASELINE-GUARD WP5
delivers the fixture repair that blocked the WP8 branch from merging. The integrated main check precedes
the WP8 captures and attended sitting.

**The west view, 2 December 2026.** ATMOSPHERE WP18's builder traced the level edge at the sunset stop to the
land: the camera's ray leaves the lookout's straight rim for a floor 1.9 km away, with nothing between. The
land is SHOWCASE's, so SHOWCASE WP11 gives the exit scene its own terrain west of the lookout, before
ATMOSPHERE WP18 judges the light on it and before WP10 places scatter on it. The valley's source, its root,
every registered exact set and the six stop presets stay as they are.
[SHOWCASE's design](SHOWCASE/DESIGN.md#the-west-view-from-the-lookout-wp11) has the mechanism. WP11 changes the
exit root and pins the three exit routes to it. WP10 still owns the exit's calibration and culling receipts,
on the root that ships. By [ruling 5 for `CLOUDS`](#seam-rulings-for-clouds) the game makes the weather's
surface field from its own terrain heights, so WP11 gives the exit scene a field of the exit's terrain and
the game hands Ground weather that field when the exit is selected. The valley's field and the Ground
presets stay byte for byte. By the lead's ruling of 2 December 2026, under the owner's words that day to
push the hard visual work till last, WP11 closes on its data and row checks with the terrain as built, and
the look of the west view's rock is judged in SHOWCASE WP12, after the V1 exit
([SHOWCASE's design](SHOWCASE/DESIGN.md#the-west-views-rock-wp12-and-wp13)). If
WP18 still cannot pass without a change of land, its builder ends `BLOCKED needs_dependency` and a planner
places that terrain work in SHOWCASE ahead of WP18, because WP10 waits for WP18. The close form of the rock
that WP12 owns, meaning its cliff tops at the headings 20° either side of west and the banks' outlines at
dusk, is a recorded defect until then and is no cause for that block.

**What WP18 lands, 3 December 2026.** ATMOSPHERE WP18's builder stopped a second time, on the tone of the
shaded land at `sunset-sun` and on the game's graph snapshots. The planner's rulings are in
[ATMOSPHERE's design](ATMOSPHERE/DESIGN.md#what-the-builder-settled-and-what-is-left), and no interface and
no other module's work package changes.

- The even tone of the land in the ridge's shade is not a fault of the light, and WP18 no longer judges
  relief there. SHOWCASE WP12 judges the drop and the dunes at that stop, as its items already ask.
- The terrain lighting at the sunset edge includes the Sun's shadows on the land, and on the air in front
  of it, at a low Sun. WP18 finds the stage that draws the square blocks at `sunset-clear-sun` and corrects
  that stage. It changes the horizon march's read of the caster height map only where an isolating frame
  shows the march drawing them. The refresh above covers the registered frames the correction moves.
- The five graph texts beside `examples/v1-game/tests/sprite_scene_3d_control.rs` are not registered
  baselines. The exit's air changes the exit's graph, so WP18 records them again with the revision the test
  names, as ATMOSPHERE WP13 and V1-FRAME-COST WP2 did. It changes no comparison, every case but the exit's
  compares equal before and after, and ATMOSPHERE's log gives the cause.

<a id="ruling-on-the-exit-sun"></a>

**Exit Sun and its exact references, 4 December 2026.** ATMOSPHERE WP19 widens the valid outdoor meter’s
scene-storage range. WP20 corrects the caster or receiver operation responsible for the low-Sun step.
Each lands behind an internal candidate selection. Both can therefore be judged on the retained exit
while the registered default still reproduces. APPLE-TILE WP17 owns the review and the single landing
that makes both corrections the default and refreshes the affected references. APPLE-PRESENTATION WP23
repairs the loss of the clear-Sun gradient in its MetalFX provider and delivers the matched display
input to WP22, which qualifies the extended-range display shoulder. C07 supplies the matched exposure sample. C08 keeps
the physical light, stored radiance and display transform distinct.
[Fixed-stop evidence](../../.orchestrate/evidence/SHOWCASE/WP8/fixed-integrated/README.md)
· [Cascade isolation](../../.orchestrate/evidence/SHOWCASE/WP8/solar-stages/README.md)

Under exact-baseline rules 1 and 2, the expected change includes `apple-tile-native`’s `sun-linear`
checkpoint. Its 121 saturated disk pixels record the defect. APPLE-TILE may refresh affected samples
of that native set and of `chrome-day-scene-linear`, `chrome-day-sdr`, `chrome-night-scene-linear`
and `chrome-night-sdr` **only for differences traced to the reviewed storage or surface-shadow
correction**. Compare each set on matching sample identities, inspect the disk and the dark controls,
and explain stored-value changes using the submitted scale. Keep every unaffected reference, comparison,
tolerance, record count and sampling rule. An unexplained difference returns to its producer. Run the
existing full candidate verification under the GPU lock, then land activation, affected references and
registry together. Only the changed sets receive a computed pin and a refresh naming
`ruling-on-the-exit-sun`, `APPLE-TILE`, `WP17`. Record cause and old/new hashes in both module logs.
SHOWCASE owns its separate six-stop comparison under its existing thresholds.

For this refresh, match the same route, checkpoint or ordinal, submission and history. In native
checkpoint identity files and Chrome manifests that carry exposure, APPLE-TILE may replace storage-scale
word 0 with WP19’s verified value for that submission. All other sample identity fields and exposure
words 1–7 must match the originals. The existing full verifier compares the approved replacements
exactly, including all eight words in native checkpoint and Chrome scene-linear exposure comparisons.

**Numbered window admission.** APPLE-PRESENTATION WP21 permits three outstanding timing reports on the
governed numbered Mac path, including submissions still rendering. C06 and C07 still bound active rendering
to two GPU slots. A completed render may release its target while its timestamp readback is pending.
PLATFORM-RUNTIME-MAC WP5 integrates this policy in the ordinary window. SHOWCASE WP8 waits for both
owners and the three Sun owners’ packages before requesting its attended retake. APPLE-PRESENTATION’s
full-screen WP17 stays after V1.
[Matched runs and delivery order](../../.orchestrate/evidence/SHOWCASE/WP8/mac-deferred-trial/README.md)

<a id="ruling-on-the-wp8-retake"></a>

**The five open exit inspections, 4 December 2026.** The handoff at `ccf6279a8b7a` records submissions from
`6212c6c7f46a`. Use that release's cook, layout, capture fixes and temporal shader when reproducing these faults.
The completed headroom-two and numbered-window repairs are controls for this work.
[Fixed stills](../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/fixed/README.md) ·
[Full-rate motion](../../.orchestrate/evidence/SHOWCASE/WP8/integrated-release/motion/README.md)

| Exit finding | Owner and delivery |
|---|---|
| The Portable Metal and Chrome SDR disk loses the detail preserved in scene storage. | APPLE-PRESENTATION WP24 preserves the gradient through the final 8-bit encode and qualifies the H=1 and H=2 controls. |
| Moonless ground loses relief on all three rows. The ridge at dawn and the foreground at dusk change light abruptly. | ATMOSPHERE WP21 repairs night depth. WP22 isolates both recurring steps at the authored sweep rate and corrects their lighting contributions. A step isolated to presentation passes to WP25 with the matched frames. |
| Distant scatter flashes square bright flecks in the held Chrome view. | APPLE-PRESENTATION WP25 isolates the original peaks on matching Chrome submissions and judges the held dusk at player size and speed. WP26 corrects the moving opaque crossing in that selectable resolve before APPLE-TILE WP18 activates it. The web shell owns any demonstrated history or submission handoff fault at its boundary. |
| The sphere appears lifted at sunrise and twilight despite its measured contact. | SHOWCASE WP8 judges and, where needed, corrects the foreground cue in its exit content after the lighting lands. |
| Registered output changes. | Producers supply independently selectable internal candidates. APPLE-TILE WP18 reviews and activates the combined shipping defaults. SHOWCASE then retakes its five open visual items. |

Under [exact-baseline rule 2](#exact-baselines), APPLE-TILE WP18 compares `apple-tile-native`,
`chrome-day-scene-linear`, `chrome-day-sdr`, `chrome-night-scene-linear` and `chrome-night-sdr`
with their registered defaults. Match route, checkpoint or ordinal, extent, submission and history using
WP17's identity rules. Compare one correction at a time where changes overlap. The SDR shoulder can
change display pixels only. A scene-linear difference requires the corresponding lighting or reconstruction
arm to reproduce it at that tap. An exposure change requires WP21's night-only arm to reproduce the
specific physical or camera value in words 0–3. Match the metadata words and every other identity field.
Trace unexplained differences before promotion, including any from reconciling the unmerged WP8 branch.

For a reviewed change, regenerate only affected references with the owner's tools. Run the existing
`verify --full` on the candidate under the GPU lock. Land activation with the approved bytes and each
affected set's computed `pin` and `refresh` naming `ruling-on-the-wp8-retake`, `APPLE-TILE`, `WP18`.
Keep exact equality, sampling and comparison definitions. Record each set's disposition and old/new
hashes for replacements in the owner and affected producer logs. If all five reproduce, activate with
the existing references and pins. SHOWCASE's thresholded route grids follow its own WP7 refresh rule.

<a id="ruling-on-the-shared-receiver-light"></a>

**Ruling on the shared receiver light (with `APPLE-TILE`), 20 December 2026.** The `exact-images` check failed
twice on `3155ad0f2` at `portable-sdr-approach`, its first native comparison, after passing on `99fd123ce`.
Commit `33d0b7320` ("ATMOSPHERE: share receiver and contact light across water, hulls and shores") changed
the picture. It moved the end of the opaque forward fragment into one function, `opaque_radiance`, which
scene materials and opaque contributions now share. The WGSL computes the same values in the same order as
before, and Metal compiles the new shape to slightly different arithmetic
([diagnosis](../../.orchestrate/evidence/APPLE-TILE/main-regression-2026-12-20/README.md)). With that commit's
`crates/thrum-render/src` changes reversed on `3155ad0f2`, all five checkpoints of the portable SDR route equal
the retained bytes, so `369c5c9c4`, `5525bd9c6` and the `WATERS` commits of that range leave the default exact.

- **What moved.** On both recipes' SDR routes: 43 pixels of the approach checkpoint and one or two pixels of each
  other checkpoint. In scene-linear storage most are single pixels one binary16 step apart. The exception is 50
  pixels along dune crests on the approach checkpoint, where direct Sun light at a grazing angle changes by up to
  13% (10 SDR levels on 15 pixels of one row, one or two levels elsewhere).
- **It is a refresh, not a fault to repair.** The old and the new picture are two roundings of one calculation,
  and neither is the more correct. The move is the one shape of the forward pass, which the hull and shore
  contributions now use, so, as for [`CULLING` WP3](#ruling-on-culling-m3), it is not built behind a
  selection. `33d0b7320` stays on main, and rule 2's revert after an hour does not apply to it.
- **Which baselines move.** `apple-tile-native` is known to. The verifier stopped at its first comparison, so
  the rest of both native matrices and the four Chrome sets are unmeasured.
- **Who refreshes them.** [`APPLE-TILE` WP19](APPLE-TILE/DESIGN.md#following-the-shared-receiver-light-wp19),
  as rule 2's planned refresh. It measures all five sets and regenerates only those that moved, with the
  owner's tools, keeping exact equality, sampling and every comparison file. Each refreshed set takes its
  computed `pin` and a `refresh` naming `ruling-on-the-shared-receiver-light`, `APPLE-TILE` and `WP19`. The cause
  and the old and new hashes go in `APPLE-TILE`'s and `ATMOSPHERE`'s logs.
- **What WP19 may absorb.** Only what `33d0b7320` changed. While `exact-images` fails at its first comparison it
  hides any later image change on main. WP19 therefore shows that a build with that one move undone reproduces
  every set it replaces. A difference that remains belongs to another commit: WP19's builder names the set, the
  sample and the commit range in its log and ends `BLOCKED`, and that difference is traced as any failure on
  main is.

<a id="ruling-on-the-valley-fix"></a>

**Ruling on the valley's lookout rim and sunrise stop (with `SHOWCASE`, `APPLE-TILE`, `CULLING`, `EFFECT-GRAPH`
and `ATMOSPHERE`), 19 November 2026.** `ATMOSPHERE` WP6's builder stopped under rule 1. At the held sunset stop a
bright band lies along the rim of the lookout, on the Mac and in Chrome, and `APPLE-TILE`'s sunset references
hold the same band. At the sunrise stop the sphere and the rock cast no shadow. Both causes are in the authored
valley and neither is in the sky or the Sun: the terrain mesh is too coarse at the rim for the normals it
stores, and at 6.1 h the lookout is still in the east ridge's shade
([SHOWCASE's design](SHOWCASE/DESIGN.md#the-lookouts-rim-and-the-sunrise-stop) has the measurements). The fix
changes the valley's terrain, so it moves every registered set, and no plan said who builds it or who refreshes.

- **Who owns the valley.** `SHOWCASE`. One generator authors the terrain and the exit scene's layout, the six
  stop presets came from its route slice, and its WP8 judges the picture. The valley's source folder and the
  presets join what that module owns.
- **Who builds the fix.** `SHOWCASE` WP9, a new work package after its WP6. `ATMOSPHERE` WP6 waits for it and then
  judges the whole route on the changed valley. No work package is added to `APPLE-TILE`, whose work packages are
  all Done.
- **What may change.** The terrain's mesh and normals, the layout regenerated on it, and the hour of the sunrise
  preset. The valley's cooked root and the exit store's root change with them. The renderer, the other five
  presets, every route's checkpoints and every comparison stay as they are.
- **Root pins.** A route file names the cooked root it was made for. WP9's builder writes the new root, and the
  generation if it moved, into each file that names an old one: `moving-v1.json` (`APPLE-TILE`'s),
  `culling-fast-yaw.json` (`CULLING`'s), `effect-state.json` and `effect-after-opaque.json` (`EFFECT-GRAPH`'s),
  its own exit routes and launcher, and any other pin of those roots that `./dev check` reads. In a file that
  holds such a pin it changes nothing else (`SHOWCASE` WP9.7). The refresh below is separate and changes
  `APPLE-TILE`'s references, registry fields and log. Those modules' items do not change, and their tests keep
  passing.
- **Which baselines move.** All five registered sets are expected to, since each draws the valley's
  terrain. WP9's builder records which did. `SHOWCASE`'s own two thresholded baselines are calibrated again for
  the new roots, by the route decision's fixed rule.
- **Who refreshes them.** As for [`ATMOSPHERE` WP9](#ruling-on-atmosphere-m9), the change and the references land
  together as rule 2's planned refresh. WP9's builder regenerates each reference that moved, from the changed
  commit, with `APPLE-TILE`'s own scripts. In the registry it changes the `pin` and the `refresh` of each
  baseline whose reference moved, and the refresh names `ruling-on-the-valley-fix`, `SHOWCASE` and `WP9`. Every
  other field of the registry, the comparisons, their sampling and every script stay as they are, apart from
  the paths that [the relocation in the same landing](#ruling-on-relocated-references) moves. Both
  modules' logs record the cause and each moved reference's old and new SHA-256. `SHOWCASE` WP9.6 holds this.
- **A change to the look in `ATMOSPHERE` WP6.** After the valley is fixed, WP6's list may still need a change to
  the sky or the sunlight, which [its design](ATMOSPHERE/DESIGN.md#closing-g3s) allows. Such a change also
  moves these sets. WP6's builder then refreshes each set that moved in the same way, in the landing that makes
  the change, and the refresh names `ruling-on-the-valley-fix`, `ATMOSPHERE` and `WP6`. `ATMOSPHERE` WP6.9 holds
  it. WP6 does not change the valley's source; a defect it traces to the terrain goes to `SHOWCASE` as a
  proposal in its log.
- **Records on the old valley.** A record another module took on the old root stands as history for what it
  measured, and none is taken again for this. A work package not yet claimed when WP9 lands integrates on top, as
  after any merge.
- **Everyone else.** Nothing is owed: the run on main after WP9's landing compares with the new references.

<a id="ruling-on-relocated-references"></a>

**Ruling on where retained references are kept (with `SHOWCASE`, `APPLE-TILE` and `BASELINE-GUARD`), 20 November
2026.** Evidence left Git for the working folder on 19 November, and the loop's merge guard now refuses a commit
that changes a file under `docs/evidence/`. The retained references were kept there, so `SHOWCASE` WP9 could not
land its refresh. The lead ruled that a file a check reads is test data and not evidence, and the references
moved to test fixtures in WP9's landing. The 16 November text on a planned refresh and the valley ruling were
written before that. Both say the registry's other fields and every comparison file stay as they are, and
[WP9's review](../../.orchestrate/evidence/SHOWCASE/WP9-review.md) failed WP9.6 on that wording. This ruling says
what a relocation may change, so that the freeze keeps protecting what it was written for: what each comparison
compares and how it decides.

- **Where they are kept.** `APPLE-TILE`'s native references are in
  `examples/v1-game/tests/fixtures/exact-images/native/` and its four Chrome manifests under
  `examples/v1-game/tests/fixtures/exact-images/chrome/`. `SHOWCASE`'s two thresholded baselines are in
  `examples/v1-game/tests/fixtures/showcase/`. The table above names each.
- **What a relocation is.** Every retained file keeps its name under the new folder, and its bytes. A file the
  same landing does not regenerate has the same Git blob at its new path as it had at its old one.
- **What follows the files.** Only a path that says where the references are: the registry's `reference`, the
  matching entries of `covered_paths`, and the line of a comparison file that names the folder it reads them
  from, which is `BASELINE` in `scripts/apple_tile_m1.py`. A pin covers its baseline's definition and its
  files' paths, so each relocated baseline's `pin` changes, and its `refresh` with it. The refresh names the
  ruling that the landing's planned refresh names, or `ruling-on-relocated-references` when a relocation
  lands alone.
- **What does not change.** The registry's other fields: each baseline's identity, owner, scene, source,
  candidate, comparison, record count and lists of comparison files. The sampling and the exactness. Every
  other line of every comparison file. A relocation that needs more than a path is a change to the owner's
  interface under rule 1.
- **Proof.** A relocation draws nothing. The reference guard pins the blobs at their new paths, and the next
  run on main compares fresh output with them there. A reviewer compares the retained files before and after,
  by name and Git blob.
- **Earlier text.** Where a ruling or an item written before this says a refresh changes only the `pin` and
  the `refresh`, or that the comparison files are as they were, it means apart from these paths. `SHOWCASE`
  WP9.6 is written again to say so. `ATMOSPHERE` WP6.9 judges that work package's own commits, which hold no
  relocation, and stands.
- **Another relocation** is named here first, with its old and new paths, as any change to an owner's
  interface is.

<a id="a-frame-that-varies-under-load"></a>

**Ruling on a frame that varies under load (with `APPLE-TILE`, `BASELINE-GUARD`, `CULLING` and `EFFECT-GRAPH`),
15 November 2026.** `EFFECT-GRAPH` WP3's builder stopped under rule 1. At `324586ee` the verifier passed both
native matrices and three Chrome sets, and failed Chrome night scene-linear at one record of 481, with every
identity field equal. The builder asked for `APPLE-TILE` to resolve it; no plan said whose it was.

- **What it is.** In the reference, records 0 and 1 of that set are one tick submitted twice, with one digest.
  In the failed capture record 0 hashes to it and record 1 does not. The two differ at 12,637 pixels, by a median
  of 2 half-float steps, and those pixels are thin lines along the triangle edges of the far hills
  ([the planner's reading](../../.orchestrate/evidence/EFFECT-GRAPH/WP3-replan/README.md)). `APPLE-TILE` WP10 met the same a day
  earlier on a build without `EFFECT-GRAPH` WP3: Chrome day SDR, record 227, 299 pixels, at most two byte values,
  and a retry that matched all 481 ([its record](../../.orchestrate/evidence/APPLE-TILE/WP10/chrome-frame-227/chrome-diagnostic.json)).
  This is the signature of the defect in [`CULLING`'s design](CULLING/DESIGN.md#wp3-one-image-under-load), where
  derivatives at shared triangle edges change with GPU load, now seen in Chrome, which that design lists as not
  measured. It is an inference from where the pixels lie, not a reading of Chrome's derivatives.
- **Whose it is.** Nothing is owed by `APPLE-TILE` or `BASELINE-GUARD`: the references, the comparisons, the
  registry and the verifier are right and stay as they are, and neither module gains a work package. The correction
  is `CULLING` WP3's, by the ruling above. `EFFECT-GRAPH` WP3 does not wait for it. Every landing on a covered path
  meets the same variation, so a hold on one work package would settle nothing, and a hold on all of them would stop
  the build until a work package that must itself pass the verifier.
- **The rule, for content without `CULLING` WP3's coverage output.** A failed verifier run stays failed: it
  writes no proof, and nothing from it counts towards one. The builder may set it aside as **load variation**
  and run the verifier again, in place of stopping under rule 1, only when all four of these hold:
  1. *Identities.* Every identity field of every record matches. Only image bytes, or their digests, differ.
  2. *Matching bytes.* For each failed image the builder holds bytes that match its reference: the retained
     reference on the Mac; in Chrome a frame whose decoded bytes hash to the retained digest, from another
     record of that digest in the same capture or from a fresh capture of the same content.
  3. *Where.* Between the failed image and the matching bytes, every differing pixel lies along an edge between
     triangles of opaque geometry: thin lines, with no patch filled, and none in the sky, among the stars or in
     the letterbox bars.
  4. *The same content passes.* The whole verifier, unchanged, then passes on the same covered content, by its
     content key. That run is the proof, and it is complete: every record of every set, in one run. If it
     fails, it is a failed run of its own and is judged by these same tests, and a record that fails in both
     runs is not variation.

  A failure that misses any of the four is rule 1's: the builder stops, writes the proposal in its log and ends
  `BLOCKED` with every run. An identity field that differs while the images are equal is judged by
  [the next ruling](#a-fixed-capture-that-stalls).
- **What does not change.** The verifier does not retry inside a run, accept a frame from a failed run, search
  for a nearer frame, skip a record or compare within a tolerance, and no reference is refreshed. The check still
  passes covered content only on a complete pass.
- **The record.** In the module's evidence folder, for each run set aside: the failed run's record with its
  content key, revision and binary or Wasm hashes; each failed image and its matching bytes, lossless; an image
  of where they differ, with the count of differing pixels, their bounds and the largest difference; and the
  passing run's record on the same content key. The module's log gains one line that links it. At the review of
  the refresh or disputed result, the reviewer reads each record. A run set aside without one,
  or a difference image that shows anything but those lines, is a Must Fix.
- **When it ends.** With the landing that puts `CULLING` WP3's coverage output on main. On content that holds
  the output, a failure of this kind is evidence that the correction does not hold on that target: the builder
  ends `BLOCKED` with the record, and a planner settles it here. The same goes for a module's own exact
  comparison of two draws of the same content, when it differs only along such edges (16 November 2026): the
  verifier draws Direct, so a loss on a culled or bucket pipeline can show nowhere else.

<a id="ruling-on-the-chrome-day-sun-filter"></a>

**Chrome day scene-linear after the mapped Sun lookup changed (30 November 2026).** On clean
`BASELINE-GUARD` candidate `3507cd2ec`, the full verifier and a separate fixed capture produced the same
two changed frames with every sample identity equal. Restoring the scalar mapped Sun filter from
`41d68846b` in a diagnostic copy of the candidate's proving Wasm recovered the retained digests at
ordinals 107 and 312. A fresh capture from that diagnostic bundle passed all 481 registered comparisons.
The difference at each was one half-float step in one channel of one pixel. This identifies the
receiver shader changed by `V1-FRAME-COST` WP6 at [ATMOSPHERE's Sun visibility seam](#v1-frame-cost).
[Builder's failure](../../.orchestrate/evidence/BASELINE-GUARD/WP4-handoff.md) ·
[Controlled shader comparison](../../.orchestrate/evidence/BASELINE-GUARD/WP4-plan-chrome/diagnosis.md)

[ATMOSPHERE WP17](ATMOSPHERE/PLAN.md#wp17-the-portable-sun-filter-reproduces-chromes-retained-day-scene-linear-frames)
restores the registered output in the shipping browser renderer. APPLE-TILE's five definitions,
retained bytes, sample identities and comparisons remain binding. The renderer repair authorizes no refresh.
After that landing, BASELINE-GUARD WP4 qualifies its own verifier under the
[existing schedule ruling](#ruling-on-exact-images-and-realtime-motion) on one clean integrated candidate.

<a id="a-fixed-capture-that-stalls"></a>

**Ruling on a Chrome record that holds the tick before (with `APPLE-TILE`, `BASELINE-GUARD`, `T2-CAPTURE`, `HOST`
and `REPO-RULES`), 15 November 2026.** `REPO-RULES` WP1's builder stopped under rule 1. At `db4a38fc` the verifier
passed both native matrices and Chrome day SDR, and refused Chrome day scene-linear at record 98 of 481 on its
identity: the reference holds tick 218 with alpha 0, and the capture held tick 217 with alpha 1. The builder asked
for `APPLE-TILE` to resolve it.

- **What it is.** No image moved, and neither the reference nor the content key is stale. All 481 digests of the
  failed capture equal the retained ones, and tick 217 with alpha 1 is the instant of tick 218 with alpha 0. The
  same covered content, by its content key and with the same Wasm and native binaries, passed the whole verifier
  less than an hour before ([`WATERS`' record](../../.orchestrate/evidence/WATERS/WP1-baselines.json)), on the same Chrome. A fixed
  capture gives the game a synthetic time at each callback, but in the browser the game's world stops committing
  due ticks once a callback's tick work has taken 2 ms of real time, and commits the rest at the next callback
  (`with_tick_work_slice` in `examples/v1-game/src/host/world.rs`). Record 98 is one of 140 that two ticks reach.
  Its callback took 12.9 ms, the longest of the 481, where the median is 1.6 ms
  ([the planner's reading](../../.orchestrate/evidence/REPO-RULES/WP1-replan/README.md)). So the page stalled inside the first
  tick, and the second waited for record 99, where the capture is level with the reference again. This is an
  inference from the callback's time: no tick was timed. `EFFECT-GRAPH` WP3 met the same once, on earlier content.
- **Whose it is.** Nothing is owed by `APPLE-TILE` or `BASELINE-GUARD`: the references, the comparisons, the
  registry and the verifier are right and stay as they are, no reference is refreshed, and neither module gains
  a work package. The defect is that real time reaches a fixed capture through the world's overload policy, which is
  `HOST`'s ([its design](HOST/DESIGN.md#a-fixed-capture-commits-every-due-tick-wp7)). On 21 December 2026 its
  correction is planned as `HOST` WP7, placed ahead of `HOST` WP6 so it does not wait on `PLAY-REVIEW` WP1, and
  `REPO-RULES`' earlier deferral assumption is withdrawn now that proofs run once on main. In the shared
  proving-ground files `examples/v1-game/web/capture.mjs` and `examples/v1-game/src/browser.rs` (shared with
  `T2-CAPTURE` and `APPLE-TILE`), `HOST` WP7 selects full due-tick stepping for `mode=fixed` and changes nothing
  else there; ordinary browser play, `mode=realtime` capture and the iPhone app keep the 2 ms slice. No other
  work package waits for it.
- **The rule, until that correction lands.** A failed verifier run stays failed: it writes no proof, and nothing
  from it counts towards one. The builder may set it aside as a **stalled tick** and run the verifier again, in
  place of stopping under rule 1, only when all three of these hold:
  1. *Images.* Every record of the failed Chrome set holds the retained digest. The comparison stops at the
     first refusal, so the builder reads the capture's manifest against the retained one for all 481
     (`.orchestrate/evidence/REPO-RULES/WP1-replan/identity_reading.py` is one way).
  2. *Identities.* The only identity fields that differ are `tick`, `source_tick` and `alpha`, and in every
     record where they differ the reference holds a tick with alpha 0 and the capture holds the tick before it
     with alpha 1. Every other identity field of every record matches.
  3. *The change passes.* The whole verifier, unchanged, then passes on the same covered content, or on the
     same branch rebased onto a later main. That run is the proof, and it is complete: every record of every
     set, in one run. If it fails, it is a failed run of its own, judged by these tests and by the ruling
     above, and a record that fails in both runs is not a stalled tick.

  A failure that misses any of the three is rule 1's, any other identity difference included: the builder stops,
  writes the proposal in its log and ends `BLOCKED` with every run.
- **What does not change.** The comparison is not taught that the two identities are one instant, and its
  identity fields stay as they are. The verifier does not retry inside a run, accept a record from a failed run
  or skip one, and no reference is refreshed. The check still passes covered content only on a complete pass.
- **The record.** In the module's evidence folder, for each run set aside: the failed run's record with its
  content key, revision and Wasm hashes; the failed capture's manifest; the records that differ, with both
  identities; the time of each callback from the capture's `runtime.json`, where the scratch still holds it;
  and the passing run's record. The module's log gains one line that links it. At the review of the refresh or
  disputed result, the reviewer reads each record. A run set aside without one is a Must Fix.
- **`REPO-RULES` WP1.** The failed half of its record is on its branch. Its builder rebases, runs the verifier
  unchanged and lands as for any covered change. None of its items changes.
- **When it ends.** With `HOST` WP7's landing, which makes a fixed capture commit every due tick whatever real
  time its tick work takes. On content that holds it, a failure of this kind is evidence that the correction does
  not hold: the builder ends `BLOCKED` with the record, and a planner settles it here.

<a id="ruling-on-a-capture-that-drops-frames"></a>

**Ruling on a motion capture that drops frames under load (with `T2-CAPTURE`, `APPLE-TILE`, `BASELINE-GUARD` and
`REVIEW-ENGINE`), 16 November 2026.** `REVIEW-ENGINE` WP3's builder stopped with every item passed: the
main-branch check kept failing before any pixel was compared
([its handoff](../../.orchestrate/evidence/REVIEW-ENGINE/WP3-handoff.md)). The owner asked for the capture to keep every frame on
a loaded machine and to exit 75 when it is incomplete.

- **What it is.** Four runs of the verifier failed on 16 November, each at a different realtime motion arm of
  `APPLE-TILE`'s native matrices and two of them on one commit. One retained record holds 129 ring omissions
  and none from the writer, with five modules' GPU tests running beside it. No image differed and no reference
  is stale. Those arms run on elapsed time, and their six-slot readback ring fills when other GPU work delays
  readbacks ([`T2-CAPTURE`'s design](T2-CAPTURE/DESIGN.md#a-full-ring-and-a-run-that-could-not-judge)).
- **Whose it is.** The capture is `T2-CAPTURE`'s, and the work is its WP3. `APPLE-TILE` and `BASELINE-GUARD`
  gain no work package and no item: `APPLE-TILE` WP10 is waiting for an attended sitting, and this must not wait
  with it. `REVIEW-ENGINE` WP3 changes nothing and stays blocked until a shared run covers its commit, which the
  lead may get before WP3 lands.
- **What WP3's builder changes in other modules' files, and nothing else there.** In `APPLE-TILE`'s
  `scripts/apple_tile_m0.py`, `apple_tile_m1.py` and `apple_tile_m2.py`: the realtime motion arms select `wait`
  admission, and a matrix exits 75 when a capture it ran was incomplete and nothing it had compared differed.
  In `BASELINE-GUARD`'s `scripts/exact_baselines.py` and `exact_baselines_native.py`: a run whose matrix exited
  75 exits 75, its record says it could not judge and names the capture, and the scratch rule keeps that
  capture as it keeps the latest failure.
- **What does not change.** Every retained reference, compared checkpoint, sampling and equality rule, and the
  completeness rule: every submission has its image, with no ring or writer omission. The verifier still exits
  non-zero on any difference and never 75 for one. It does not retry inside a run, accept a nearer frame, skip
  a record or compare within a tolerance. The motion arms compared no pixels before and compare none now.
- **The registry.** The matrices and the verifier are pinned comparison files, so every baseline's pin changes
  and no reference moves. The builder copies the pins the guard prints and sets each `refresh` to
  `ruling-on-a-capture-that-drops-frames`, `T2-CAPTURE` and `WP3`, in the landing that changes the files. There
  are no reference hashes to record.
- **Earlier rulings.** [Load variation](#a-frame-that-varies-under-load) and
  [a stalled tick](#a-fixed-capture-that-stalls) are differences, so they stay failures and their rules stand.
  Where `T2-CAPTURE`'s earlier text says a capture never holds the renderer back, its WP3 section now says when
  one may. `BASELINE-GUARD`'s limit on editing the matrices binds its own builders.
- **Everyone else.** Nothing is owed. A module's own realtime capture keeps `omit` unless that module selects
  `wait`, which it may do only for a claim that every submitted image was kept.
- **Not part of this.** `.orchestrate/evidence/APPLE-TILE/WP10/window-proof.py` ending "CUA app selection timed out" is
  a wait for a computer-use action in the attended window proof. It stays with `APPLE-TILE` WP10's sitting.

<a id="ruling-on-exact-images-and-realtime-motion"></a>

**Exact images and realtime motion on main, 29 November 2026.** Three work packages implement the owner's
20–21 November test-tier decisions for native captures.

| Owner | Work and handoff |
|---|---|
| T2-CAPTURE WP5 | Owns the capture exit tests that xtask discovers in `scripts/test_capture_unjudged.py`. Tests drive the production capture, matrix and verifier verdicts with small CPU fixtures and controlled completions. |
| APPLE-TILE WP14 | Exposes the existing M1/M2 fixed and realtime arms separately to the native adapter. Direct matrix callers and the verifier still get both by default at this landing. |
| BASELINE-GUARD WP4, after APPLE-TILE WP14 and T2-CAPTURE WP5 | Routes all registered comparisons through `exact-images` and the elapsed-time arms through a separately scheduled quiet Mac run on main. Activates both routes together. Owns their run records and the schedule handoff to the lead. |

WP14 may also adapt T2’s fixed/still child supervision where its inner deadline would defeat the
matrix change. Elapsed-time capture keeps the existing fault and deadline behavior. WP14 may repin
the native comparison files it changes. WP4 may repin the verifier and its adapter,
wire the quiet job into the project's schedule, and adapt the verifier dispatch fixture in T2's suite
for the two callers. Each landing records this anchor, its module and its own work package against
each affected pin. All five baseline definitions, reference bytes, checkpoint selections and equality
rules remain binding. BASELINE-GUARD WP5 may repin `scripts/exact_baselines.py` for its scheduler
lifetime check at realtime completion. Its refresh uses this anchor and WP5 for each affected pin.
The [capture verdicts](#ruling-on-a-capture-that-drops-frames) apply in both tiers.

<a id="ruling-on-the-wasm-a-chrome-capture-runs"></a>

**Ruling on the Wasm a Chrome capture runs (with `GAME-SPLIT`, `T2-CAPTURE`, `APPLE-TILE` and `BASELINE-GUARD`),
25 November 2026.** `GAME-SPLIT` WP3 split the browser build in two. `examples/v1-game/web/build.sh` builds the
**normal bundle**, which holds no qualification page or hook, and `build.sh --proving` builds the **proving
bundle**, which holds them. From `c33723d47` a capture given no web root builds and serves the proving bundle.
The verifier still builds and hashes the normal bundle and gives the capture no web root, so a passing run
records the hashes of a Wasm file that no capture ran. Three reviews of `GAME-SPLIT` WP3 found it:
[the second](../../.orchestrate/evidence/GAME-SPLIT/WP3-review-2.md), finding 2;
[the third](../../.orchestrate/evidence/GAME-SPLIT/WP3-review-3.md), finding 1, which measured `5f62545d…`
for the normal bundle against `710c305c…` instantiated; and the fourth, of 25 November at `45f660d5d`, which
passed all five items and failed WP3 on this alone. WP3's builder had changed the verifier to follow the split,
met the reference guard, put the verifier back in `14c3adb4e` and wrote
[a proposal](../../.orchestrate/evidence/GAME-SPLIT/WP3/round-3/exact-receipt-proposal.patch), as rule 1 asks.

- **What it is.** A fault in the record, not in a comparison. Every image compared was drawn by the proving
  bundle and compared exactly, no reference is stale, and no exact image went unguarded.
- **Which build the registered baselines draw.** The one with `proving` on, on both targets. By
  [track 4's ruling 11](#seam-rulings-for-track-4) the references are drawn through the proving ground with
  `proving` on by default, and the capture page is compiled only there. The native binary is built with default
  features, so it has `proving` on already. No registered baseline draws the normal bundle. What that bundle
  ships is `GAME-SPLIT` WP3.3's to check.
- **Whose it is.** The verifier is `BASELINE-GUARD`'s, and the work is its WP3. `GAME-SPLIT` owes nothing: its
  WP3 left the verifier as it found it and is judged on its own items, and from this ruling on a reviewer does
  not hold this fault against it. `APPLE-TILE` gains no work package and no item.
- **What WP3 builds.** The verifier builds the proving bundle once, records the SHA-256 of each of its files,
  and gives that folder to each of the four registered Chrome captures. Each capture reports the SHA-256 of the
  bytes its page handed to WebAssembly, taken inside the page. The verifier compares that with its recorded hash
  of the Wasm file and writes it in the record against the baseline. A hash that differs or is missing fails the
  run, naming the baseline and its owner. [`BASELINE-GUARD`'s design](BASELINE-GUARD/DESIGN.md#the-wasm-a-chrome-capture-runs)
  has the mechanism.
- **What WP3's builder changes in other modules' files, and nothing else there.** In `T2-CAPTURE`'s
  `scripts/capture_v1_browser.mjs`: a capture that is asked to reports that hash, by `scripts/wasm_receipt.mjs`
  as `HOST`'s lifecycle checks take it. A capture that is not asked builds, serves, draws and writes what it did
  before. In `T2-CAPTURE`'s `scripts/test_capture_unjudged.py`: the stand-in for the verifier's web build
  follows the bundle the verifier now builds, and no assertion changes. `examples/v1-game/web/build.sh` and
  `scripts/wasm_receipt.mjs` are used as they are.
- **What does not change.** Every retained reference file keeps its Git blob. Each baseline keeps its
  definition: identity, owner, scene, source, reference, candidate, comparison, record count and lists of
  comparison files. The comparison scripts other than the verifier, the sampling and the exactness stay as they
  are. The verifier does not retry inside a run, accept a nearer frame, skip a record or compare within a
  tolerance, and a Wasm hash that differs is a failure, never exit 75. What `verify` without `--full` answers
  does not change.
- **The registry.** The verifier is a comparison file of all five baselines, so every pin changes and no
  reference moves. The builder copies the pins the guard prints and sets each `refresh` to
  `ruling-on-the-wasm-a-chrome-capture-runs`, `BASELINE-GUARD` and `WP3`, in the landing that changes the
  verifier. There are no reference hashes to record.
- **Records made before WP3 lands.** A run on a commit from `c33723d47` on, made by the verifier as it is,
  names the normal bundle under `wasm_artifact_hashes`. Its comparisons stand. Its Wasm hashes identify nothing
  that Chrome drew, and nobody cites them for that. [Load variation](#a-frame-that-varies-under-load) pairs runs
  by content key, which is not affected.
- **Everyone else.** Nothing is owed. `GAME-SPLIT` WP4 still has the verifier hand on `THRUM_GAMES`, by ruling
  11. Whichever of the two work packages lands second copies the pins the guard prints and keeps its own
  refresh, as for any rebase over a changed comparison file.

Exact tests that hold no retained references (a culled mode against Direct, the cooked direct path against its
reference, paused frames against each other) come under rule 1: they belong to the module that owns the output.

`CULLING` WP1 and `EFFECT-GRAPH` WP1 may be built before the check exists. Each carries the native matrix as its
rule-3 item, and its builder reruns that item after every rebase and before `land`; Chrome is first rechecked
when `BASELINE-GUARD`'s builder runs the verifier on main. Their later work packages wait for `BASELINE-GUARD` WP1 and
carry the verifier. Work packages planned before this rule (`APPLE-PRESENTATION` WP2 and WP3, `ATMOSPHERE` WP6, `CREATOR`
WP2, `APPLE-TILE` WP3) need no new item: the check covers their landings once it exists. `SHOWCASE` moves no exact
baseline: its exit scene is new content beside the grid and the field, and the valley's source folder and cooked
root stay as they are ([design](SHOWCASE/DESIGN.md#exact-baselines)). `APPLE-PRESENTATION` WP3 puts
TAAU in the game: if that changes the default output, its planner settles the refresh under rule 1 before it is
built.


## Where sea and clouds are finished

**Decision: both are finished as Thrum modules. No further finishing happens in Broadsides.** The Broadsides
branches are frozen references at the commits their module briefs pin. Reasons:

1. **Cost.** Thrum's bar is the display's full refresh. Broadsides presents the stock sea at about 21 frames a
   second at 1440p, with or without clouds, and its sea pass alone takes about 21 ms of GPU time. Its fair-weather
   cloud preset added about 289 ms a frame in a paired run on 6 November. Looks finished at those costs are
   references, not products
   ([performance rules](../../.agents/skills/thrum-engineering/references/performance.md)). Shipped engines
   reach comparable cues in a few milliseconds, so the mechanisms have to be re-costed before they are lifted.
2. **Light.** G3s is the only sky. Broadsides clouds and water are lit by their own sky, exposure and temporal
   path, and none of that is ported. Every visual verdict passed there has to be earned again under Thrum's light,
   reconstruction and display.
3. **Plumbing.** The port decision already says the Broadsides pass lists, target pools, frame packets and host
   glue are rewritten. The open Broadsides work is mostly in that plumbing: the baked path is paused on a reader
   defect in its atlas march, and the water branch's unfinished waterline assembly on a build error in its render
   module.
4. **Scope.** The open Broadsides work serve a naval game: spray leaving a planing hull at an 18 m chase,
   a rising gas cloud at the waterline, ten cloud genera, a squall and a warm front. Thrum's purpose is teaching
   demos and a reusable engine. Three spikes on 10 November tried the hardest water cues again and none reads at
   the shipped-game bar yet.
5. **What does transfer is already finished enough to lift.** The CPU maths and its tests, the GPU kernels, the
   accepted sea baseline, the first two water work packages, the accepted cloud library of twelve volumes and its
   growth track, and the weather field. The module briefs list each with its commit.

**What finished means** is defined in each module brief as a short list of cues with ranges, judged in a Thrum scene on
`mac-metal` and `chrome-webgpu`: [SEA](SEA/BRIEF.md#what-finished-means), [CLOUDS](CLOUDS/BRIEF.md#what-finished-means).
In one line each:
- **Sea** (widened on 14 November to all water, [below](#water-as-one-system)): an open sea from waterline to horizon across calm to gale, bodies that float on it through one
  asynchronous query, a wake that persists and moves another body, transported foam from breaking waves and hull
  contact, and sea optics through the shared light contract, at full refresh with governor knobs. The owner
  added three things the same day: surf, reflection of scenery that is off screen, and a camera under water.
- **Clouds:** one provider that draws a weather-driven sky from clear to overcast and placed cloud volumes from
  the baked library with the same march and light, shades the world through one optical depth, lights correctly
  from noon to sunset under G3s, and runs shadow-only, at full refresh with governor knobs. The owner added mist
  and fog on 14 November ([the atmosphere as a whole](#the-atmosphere-as-a-whole)).

**Consolidation** means one module per provider. The two cloud paths become one `CLOUDS` module. Judged from first
principles on 14 November, it is one medium and not a hybrid of two paths: the deterministic weather field is the
authority, convective cells, a deck and shapes cooked from density volumes are sources of its one density, and
which a sky has is the game's data ([CLOUDS](CLOUDS/DESIGN.md#judged-from-first-principles)).

## The atmosphere as a whole

The owner, 14 November 2026: "Oh and for clouds we also need to be taking into account mist / fog. We want a
plan that's able to deliver on top quality atmosphere." Sky, clouds, haze, mist and fog are one medium, and its
state has two kinds, each with one owner.

| Kind of state | Owner | Why there |
|---|---|---|
| What is in the air and where: cloud, fog and mist as one condensate, the amount and kind of haze, wind, and the weather state a game steps | `CLOUDS` | Fog is cloud at the ground. One field gives one density, one optical depth toward the Sun, one light model and one headless query, so a deck can come down onto the hills and a game can ask how far it can see |
| What light does in the air: the gases and the aerosol's optics, the charts, the sky, and the transport from the camera to any point and from the Sun to any receiver | `ATMOSPHERE` | Near the camera fog overlaps the air, which C08 requires one owner to integrate jointly, and every surface already reads that owner's aerial product |
| The surface field and the fog table | The game | Content, like the type table |

The picture is made by two integrators that share the one density and light: `ATMOSPHERE`'s view volume to a
handover a few hundred metres out, where fog meets the ground, water, props and the camera, and `CLOUDS`' trace
beyond, where mist is a soft shape on the land. The assumptions this replaces are listed in
[CLOUDS' design](CLOUDS/DESIGN.md#judged-again-for-the-whole-atmosphere) and
[ATMOSPHERE's](ATMOSPHERE/DESIGN.md#what-this-replaces). In short: fog is no longer a separate provider below
the cloud base; the camera and the land may stand in cloud; haze is no longer a constant; shafts of light are
no longer left out; `ATMOSPHERE` gains two work packages of its own after G3s; and RENDER-SPEC §5's joint froxel
integrator, which had no owner, is `ATMOSPHERE`'s view volume. No other module's design, plan or item changes:
`WATERS` reads fog through the lent aerial operation and writes the depth the trace stops at, and a
`SCENE-VIEWS` mirror carries clear air until its own plan says otherwise. The V1 exit scene declares none of
this and does not change.

## Water as one system

**Decision, 14 November 2026: Thrum's water is one system, designed in [WATERS](WATERS/DESIGN.md) and built by
four modules.** The owner asked that the sea work think "about water as a whole. So puddles, rivers, water falls,
streams, lakes, and more", "built cohesively". Until then `SEA` planned an open sea, and inland water lived in
[older designs](../design/modules/WATER.md) no module was planned from.

The system is a map that says where water lies and how it moves in bulk, waves that ride on it, material it
carries, and one optics. Every kind of water is data for those four, so there is one surface, one optics, one
foam and one query, and a new kind of water adds data and never a renderer. The modules follow the system's
state, each kind with one owner:

| Module | Owns | Why it is its own |
|---|---|---|
| `SEA` | The wind's wave field and its oracle | It depends on nothing about where water lies, every body reads it, and its first two work packages were planned and under way. They are unchanged |
| `WATERS` | The map, the surface, optics, interaction waves, foam and the query, with surf, mirrored scenery and the view from under water, proved on a sea, a beach, a lake, a pond and a hand-made channel | The shared system has to exist once, and it is proved on still water, where a bed and a shore first appear, before running water is drawn on it |
| `RIVERS` | The flow solver that writes charts, and waterfalls | A prepared flow is a different kind of work, on the CPU and in files of its own, and falls are a new kind of geometry |
| `PUDDLES` | Rain's hollows and their fill, rain's rings, and the wetness of ground | Its state is a game's own, stepped on the CPU, and it reaches into the forward pass's surfaces, which no other water module touches |

`SEA`'s old WP3 to WP10 became `WATERS`' WP2 to WP11, written again for every body of water. A module called `WATER`
would share its evidence folder's name with the 1 November `.orchestrate/evidence/water` on this Mac's file system, so
the module is `WATERS`. The older water designs and [the water decision](../design/decisions/E1-GPU-WATER.md) are
evidence `WATERS`' design judged; where they differ, that design holds.

**Build order.** `SEA` WP1 and WP2; `WATERS` WP1 and WP12 (surf on the CPU) beside `SEA` WP2; `WATERS` WP2 to WP7, WP13
(surf drawn), WP19 (the query in surf, in time for a game to use), WP8, WP9, WP15 (under water) and WP16 (light under water); `RIVERS` from `WATERS:WP9`, with its solver earlier; `PUDDLES` from
`WATERS:WP8`, with its CPU work packages earlier; `WATERS` WP10, WP14 (mirrored scenery, on `SCENE-VIEWS:WP3`) and WP11 close the shared system. `CLOUDS`
WP11 needs `WATERS:WP8`. `WATERS`' work packages keep the numbers other plans name, so its file order, and not its
numbering, is its build order.

**The owner's three additions, 14 November 2026.** "Scenery reflections we must have, that's a main stay in high
quality modern games. That's the standard we're after. Camera being able to go under water we need to support
as well. Breaking waves is something we'd like to have as well." [WATERS](WATERS/DESIGN.md#the-request) settles
each: surf comes from the sea's own long waves, carried over the bed by a prepared phase lag, so `SEA` is
unchanged and asked for nothing; the view from under water is water's own work; and scenery that is off screen
is read from a second draw of the scene, which is the one thing here water cannot own and is why `SCENE-VIEWS`
exists. `CLOUDS` is unchanged: clouds still reach a reflection, and the window overhead from under water,
through the environment product.

**Light under water, 14 November 2026.** The first plan for the camera under water left out caustics, shafts
of light and an exposure that follows the light down, which a shipped game's underwater view has. They are
one mechanism and all `WATERS`' ([its design](WATERS/DESIGN.md#light-under-water-caustics-shafts-and-the-meter),
WP16): the waves' focusing of the Sun, carried down from the surface the water is drawn from. It reaches what
lies under water through `ATMOSPHERE`'s direct-Sun path, so a shadow holds no net, stands in the water as
shafts in the water's own composition, and the camera's meter reads the light at the lens.
[Rulings 5 to 7](#seam-rulings-for-waters) settle what that asks of `ATMOSPHERE` and `APPLE-PRESENTATION`.

## Module planning inputs

The table above links to module designs. The notes below record planning inputs and decisions.

<a id="apple-presentation-m4m11-g4"></a>

### APPLE-PRESENTATION WP4–WP11 (G4)

Planned on 14 November 2026: [design](APPLE-PRESENTATION/DESIGN.md#wp4-to-wp12-settled-14-november-2026),
[plan](APPLE-PRESENTATION/PLAN.md). [The drafted work packages](../../.orchestrate/evidence/APPLE-PRESENTATION/WP4-M11-milestone-drafts.md)
became done-when items, with the drafted WP10 split in two: the order is WP4 (extent and generation transitions),
WP5 (dynamic scale), WP6 (EDR), WP7 (the governor and its knob registry), WP8 (MetalFX), WP9 (prepared paths and
launch-to-ready), WP10 (cooked shader libraries and parallel preparation), WP12 (the pipeline archive) and WP11
(the paired proof, which proves each clause of G4's sentence). Only two wait on another module: WP8 on `APPLE-TILE:WP11` and WP11 on
`APPLE-TILE:WP12`. `SHOWCASE` WP7 now waits for `APPLE-PRESENTATION:WP11`, and `WATERS` WP11 and `CLOUDS` WP12 for
its WP7 and WP8. The owner's look at EDR on the built-in display is asked for in WP11 and recorded as an
observation; under decision 4 of [the vision and scope document](VISION.md#decisions) the review and G4 can close without it.

**WP17 and the V1 exit, revised 1 December 2026.** WP11 qualifies the Apple recipe at a steady 60 Hz
at full screen on the built-in panel. The owner moved full-screen 120 Hz after V1. `SHOWCASE` WP8 keeps
windowed 120 Hz and the paired proof in its exit criteria. Its motion record gives both recipes' full-screen
cadence at the shipping settings and lists WP17's qualification as outstanding. WP17 still closes the Apple
reconstruction milestone at the largest eligible output scale that holds on both routes, with a 67% floor.
[Owner decision](VISION.md) · [WP17 qualification](APPLE-PRESENTATION/DESIGN.md#reaching-the-full-refresh-at-full-screen-wp17)

**The owner's answer, 27 November 2026.** WP17's planner measured the full-screen frame, found that no render
scale holds 120 Hz at the panel's pixel size, and put three options to the owner
([record](../../.orchestrate/evidence/APPLE-PRESENTATION/WP17-plan/README.md)). The owner: "So the 120 upscale
for full screen." WP17 qualifies 120 Hz with the picture reconstructed at an output scale
below the panel's pixel size and scaled up by the display. Three work packages carry it: `APPLE-PRESENTATION`
WP18 builds the output scale behind a launch setting; `ATMOSPHERE` WP12 spreads the rebuild of the sky's charts
over several frames under the governor, the largest cut in that frame that asks nothing of the picture; and
WP17 then promotes the largest scale that holds on the valley route and the exit flythrough, in one sitting
with the other builders paused, and removes the 60 Hz rule. The earlier `SHOWCASE` WP8.14 records the output
scale and drawable extent that shipped at the exit. [The rulings](#seam-ruling-for-the-output-scale) say what each builder
changes in another module's files.

### V1 frame cost

On 28 November, after 67% failed the second full-refresh sitting, the owner directed “Optimise, keep 67%”
and asked for general optimization of the shipped frame. `V1-FRAME-COST` (row 40) owns the measured frame-cost repairs.
The wider performance phase in the vision stays after the exit. This commission ends at the handoff for WP17.
[Design and measured workload](V1-FRAME-COST/DESIGN.md) · [work packages](V1-FRAME-COST/PLAN.md)

**Build ownership.** Following the [cross-module precedent](#why-new-modules), one builder owns the whole-frame
account, the order of trials and the integrated comparison. An individual renderer or presentation module cannot
rank savings across both hosts and the complete frame. The builder may implement the measured change at the
owning seam below. The module adds no runtime subsystem.

| Measured work | Where the change belongs |
|---|---|
| Graph, pass merging, attachments or feature execution | `APPLE-TILE` for recipes, graph execution and native boundary, `EFFECT-GRAPH` for contribution scheduling, the feature owner for its actual work |
| Shader, effect extent, update rate or reconstruction | The forward renderer and feature producer, including `ATMOSPHERE` for Sun and charts. `APPLE-PRESENTATION` owns governor selection, reconstruction and output. |
| Visibility, mesh submission or frame preparation | `CULLING` for visibility, `COOKED-DRAW` and `CONTENT-LOOP` for the cooked draw and residency, the frame runtime and native or browser shell for CPU preparation and submission |
| Measurement and acceptance | Extend the existing timing producers and showcase launcher. `SHOWCASE` owns its authored routes and exit rows. `APPLE-PRESENTATION` WP17 alone chooses the registry scale and judges present calls in the new sitting. |

The builder lands scoped internal changes in those owners' files. An active edit to the same seam is integrated
in sequence. Shared contract and baseline changes follow their existing rulings. The 1 December WP17 sitting used
`V1-FRAME-COST:WP4` and missed at 67% on both routes. WP9 starts after `SHOWCASE` WP8 closes V1. It profiles the valley tail by pass and checks the exit flythrough.
WP10 repairs the measured bottlenecks and hands over one integrated release that serves every 120 Hz interval
on both routes at 67%. WP17 waits for WP10 before repeating its sitting.
[Candidate proof](V1-FRAME-COST/DESIGN.md#the-candidate-for-the-next-sitting-wp10)

**Build order for the 67% repair.** Three owners start after the reviewed V1-FRAME-COST WP3 redraw
and feed WP7 directly. The WP7 checkpoint is their common measurement reference.

| Owner | Files and handoff to WP7 |
|---|---|
| APPLE-PRESENTATION WP20 | Mac request/reply, frame policy, slot admission and actual present ledger in `crates/thrum-app/src/app`, with completion/report-drain logic in `crates/thrum-render/src/runtime/frame_timing.rs`. Extract the admission part of the unmerged WP17 branch. WP17 keeps its rate, scale selection and quiet sitting. |
| APPLE-TILE WP16 | Renderer command preparation, scene graph execution, Metal segment and ordered submission in `thrum-render`. Own the finalization and queue-submit measurement. Keep atmosphere producer and host admission files with their owners. |
| ATMOSPHERE WP16 | Chart scheduling, GPU production and reflection levels in `crates/thrum-render/src/atmosphere`, with the existing WP12 governor interface. Report work saved and currency on the same submissions. |

Use request and submission IDs already shared by the worker, frame host and refresh account. Each owner
writes its own tests and receipts. Keep the common launcher, residual fixture and combined evaluator with
V1-FRAME-COST WP7. If both host and encoder need a hook in `runtime.rs`, land the small shared edit once in
sequence at integration, or move the host-side implementation to the existing frame timing module. WP7
then measures the cumulative return, closes any remaining GPU or CPU shortfall at its owning seam, and
feeds WP4 for the 1 December WP17 sitting. [WP7 budget and gates](V1-FRAME-COST/DESIGN.md#combined-frame-repair-at-67-wp7)

### CULLING (G3c)

Planned on 11 November 2026: [design](CULLING/DESIGN.md), [plan](CULLING/PLAN.md). Its planner settled the open
decision these planning notes carried: [each entity has one visibility authority](CULLING/DESIGN.md#one-visibility-authority-per-entity).
G3c closes on the scenes that exist, the mixed-mesh field and the valley as it stands, so it does not wait for
`SHOWCASE`.

### CONTENT-LOOP (G5)

Planned on 13 November 2026: [design](CONTENT-LOOP/DESIGN.md), [plan](CONTENT-LOOP/PLAN.md). The first sea or
cloud frame that samples a cooked product needs its WP1; `SHOWCASE` needs its last work package, WP3. Parked and
staying parked: CAS garbage collection and leases on the store, layered EAC, parameter files as a product kind.

WP4, added on 16 November 2026, is built at once and ahead of WP2: the cooker's watcher scans its source tree on
its own clock, because macOS left saves unreported on the fleet's Mac and `thrum-cook`'s watcher test failed the
full check for every module ([diagnosis](../../.orchestrate/evidence/CONTENT-LOOP/WP4-diagnosis.md)). `ATMOSPHERE` WP9 is Blocked
on it. It has no `depends_on` entry, so that its proved items stand, and the lead unblocks it when WP4 is Done.

WP6, added on 26 November 2026, reports the manifest hash of the publication being drawn beside its generation
([design](CONTENT-LOOP/DESIGN.md#the-drawn-publications-identity-wp6)). `SHOWCASE` WP7 stopped for it: an exit
row has to report the cooked root it drew, and every fresh store reports generation 1. `SHOWCASE` WP7 depends
on it. G5 closed with WP3 and stays closed.

### SHOWCASE (G7)

Planned on 13 November 2026: [design](SHOWCASE/DESIGN.md), [plan](SHOWCASE/PLAN.md). Its work packages are WP5 to WP8;
WP1 to WP4 were the route slice, built before the loop under
[the route decision](../design/decisions/G7-SHOWCASE-ROUTE.md) and kept in
[its record](../../.orchestrate/evidence/SHOWCASE/ROUTE-SLICE-RECORD.md). WP5 and WP6 need `CONTENT-LOOP:WP2` and `CULLING:WP3`; WP7
needs the closing work packages it builds on, including `CONTENT-LOOP` WP6 for the cooked root each row reports.
WP8.12 checks the prior closing records. The [exit Sun and admission ruling](#ruling-on-the-exit-sun) adds the owner repairs to WP8’s scheduling dependencies. WP8 reports the full-screen 120 Hz run owed after V1.

### EFFECT-GRAPH (track 2 foundation)

Planned on 11 November 2026: [design](EFFECT-GRAPH/DESIGN.md), [plan](EFFECT-GRAPH/PLAN.md). The first sea or
cloud frame needs WP3. WP4, WP6 and WP7 were each added for a consumer that met a gap: the display phase for
`CLOUDS`, the tick stage for `WATERS`' query, and a draw in `simulate` for `WATERS`' caustic field.

### SEA, WATERS and CLOUDS

`SEA` was planned on 13 November 2026 and narrowed to the wave field on 14 November: [design](SEA/DESIGN.md),
[plan](SEA/PLAN.md). `WATERS` was planned on 14 November: [design](WATERS/DESIGN.md), [plan](WATERS/PLAN.md).
`CLOUDS` was planned on 13 November: [design](CLOUDS/DESIGN.md), [plan](CLOUDS/PLAN.md), from
[its module brief](CLOUDS/BRIEF.md). It takes from `WATERS`' design that water writes scene depth and comes first in a
scene's contribution list, and it puts clouds into the environment reflection product water reads.

### SCENE-VIEWS

Planned on 14 November 2026: [design](SCENE-VIEWS/DESIGN.md), [plan](SCENE-VIEWS/PLAN.md). The first three work packages cover
entities on the Mac, cooked placements with a mirror example, then Chrome and cost. WP4 shortens the air and shade
test. WP5 supplies Sun layers at upload for ANIMATION WP3.
`WATERS` WP14 needs WP3. Its planner judged ray query for the Apple recipe and did not select it:
the raster view has to exist for Chrome whatever else does, and wgpu's ray query is experimental. Later
consumers whose camera stands elsewhere (a probe, a portal, a monitor in the world) are refused today: a view
reads the frame's terrain shadows, which are its own only on the main camera's vertical. Serving one adds a
slot with terrain shadows of its own, and changes no request.

### RIVERS and PUDDLES

Both build on [the water system](WATERS/DESIGN.md#what-the-later-modules-build-on) and add no second surface,
optics, foam or query. Each was planned from its module notes, with research into shipped
and published practice and reproductions of its own mechanisms. A cue that a seam of `WATERS` cannot carry is
settled here, with `WATERS`.

**`RIVERS`** was planned on 14 November 2026: [design](RIVERS/DESIGN.md), [plan](RIVERS/PLAN.md). Seven
work packages: the solver, falls and a river that answers its source on the CPU, after `WATERS:WP1`; then the
island's rivers, running water in a calm, the waterfall, and the close, after `WATERS:WP9`. Its planning notes asked for
a stream from a spring that pools, quickens and reaches the lake or the sea, water that reads as running, floats
carried, foam where it loses height and at rocks, and a waterfall with its sheet, plunge, foam and rings. Its
planner settled the open mechanisms in the planning notes, and [seven rulings](#seam-rulings-for-rivers) say what that asks of
`WATERS`. Mist at a fall is not planned and is [the owner's](#owner-decisions).

**`PUDDLES`** was planned on 14 November 2026: [design](PUDDLES/DESIGN.md), [plan](PUDDLES/PLAN.md). Eight
work packages: puddles, then wet ground and a drop's rings, on the CPU after `WATERS:WP1`; the yard's puddles, the
rain's rings, a footfall's rings and the wet ground on the island after `WATERS:WP8`; the V1 valley after
`SHOWCASE:WP5`; and the close,
after `WATERS:WP10`, `WP14` and `WP16`. Its planning notes asked for rain that wets the ground it can reach and leaves
shelter dry; puddles that form in the ground's hollows as it rains, join when they overflow, ripple under
drops and feet, reflect the sky and what stands in them, and dry out; sand that darkens where waves have
run, under the sheen and foam `WATERS` draws there as [its film](WATERS/DESIGN.md#the-surface-and-the-frame-contract);
and the same on the island and in the V1 valley behind a selection, in Chrome too. Its planner settled the
planning notes' open mechanisms, the first of them how puddles merge and part, and
[eight rulings](#seam-rulings-for-puddles) say what that asks of `WATERS`, the forward shader and the two
games. Rain seen falling was left out of the November slice and added on 22 December 2026 in `PUDDLES` WP10
to WP15 under rulings 9 to 13 ([decisions 27 to 29 and 101 to 103](#owner-decisions)).

<a id="track-3-the-swarm-survival-game-after-v1"></a>

## Track 3: 2D and online play

On 1 December 2026 the owner [retired the SWARM module](VISION.md#the-request). A separate session owns the
swarm-survival game's Git repository. It depends on the `thrum` crate at a pinned GitHub revision, uses only
the public SDK and changes files only in the game's repository. It reports SDK gaps to Thrum as engine requests.
Track 3 delivers the five engine modules below. The V1 exit is independent of this track.

<a id="the-split-of-14-november-2026"></a>

### The split of 14 November 2026

The owner, 14 November 2026: "Let's move the 2d engine side of things to before v1 and decouple them. But we
don't want to start working on the swarm game till v1 lands."

| Part | Modules | Starts |
|---|---|---|
| Reusable engine work | `SIM-2D`, `RENDER-2D`, `SESSION`, `GAME-UI` | As soon as the work packages it uses are Done. None waits for `SHOWCASE` |
| Transport | `TRANSPORT` | Before or after V1, when a builder slot is free. It waits for no work package and is last in line for a builder |

<a id="transports-timing"></a>

**Transport's timing.** The owner, 15 November 2026: "it can come before V1 if we have space for it, but it's
not urgent". So `TRANSPORT` WP1 has no edge to `SHOWCASE`, and `TRANSPORT` is the lowest priority of every
module: the lead starts its builder only when a builder slot is free. The ruling replaces "transport stays after
V1" in decision 1 of [the vision and scope document](VISION.md#goal-and-exit-rule), on which this plan had held WP1 behind
`SHOWCASE:WP8` since `TRANSPORT`'s design review earlier that day. Transport is still no part of the V1 exit.

An engine work package keeps an edge only where it uses another work package's output:

| Work package | Waits for | Because |
|---|---|---|
| `SIM-2D` WP1, `TRANSPORT` WP1 | Nothing | Core's simulation (G2S) and the shells they run in are Done. `TRANSPORT` WP1 starts when a builder slot is free, [as above](#transports-timing) |
| `RENDER-2D` WP1 | `EFFECT-GRAPH:WP3`, `APPLE-PRESENTATION:WP3` | It refuses a contribution that declares the after-opaque stage, which WP3 defines, and it declares a scene with no reconstruction, which exists in the game from TAAU on. It no longer waits for `APPLE-TILE:WP12`: it uses the split graph and the pre-tone input, which are Done, and nothing of WP10 to WP12 |
| `RENDER-2D` WP4 | `CONTENT-LOOP:WP1` | The sheet product is lent as a lease and switched by the publication, both WP1's. It no longer waits for `CONTENT-LOOP:WP3`, which closes G5 and adds nothing a sheet uses |
| `RENDER-2D` WP5 | `SIM-2D:WP1` | It draws the Crowd trace |
| `RENDER-2D` WP6 | `APPLE-PRESENTATION:WP6` | It gives a 2D scene the float display mode and the float capture that WP6 built for a 3D scene |
| `RENDER-2D` WP9 | `GAME-SDK:WP3` | It adds words to the looks, the play host and the test screen that WP3 built, under [ruling 4](#seam-rulings-for-render-2d). WP8 before it is `thrum-render`'s alone, and WP10 follows it |
| `SESSION` WP1, WP2, WP5 | `SIM-2D:WP3`, `TRANSPORT:WP1`, `TRANSPORT:WP2` | As before. WP2 and what follows it wait on `TRANSPORT`, which is last in line for a builder, and not on V1 |
| `SESSION` WP7 | `RENDER-2D:WP5` | The windowed match is the crowd view with a session attached |
| `GAME-UI` WP1 | `RENDER-2D:WP6`, `APPLE-PRESENTATION:WP6` | It runs the sprite pass a second time over the sprite scene `RENDER-2D` leaves, and it draws inside the EDR present pass, which `APPLE-PRESENTATION:WP6` builds and `RENDER-2D:WP6` gives a 2D scene |

Engine work that the game's plan had carried moved to engine modules, so that it is built and proved without
the game and the game changes no engine crate for it:

- **A driven world**, a world that commits the ticks its match names, is `SESSION` WP7
  ([ruling 3](#seam-rulings-for-session)), proved with the reference crowd in a window.
- **One iPhone shell for every game** is `GAME-UI` WP6 ([ruling 5](#seam-rulings-for-game-ui)), proved with the
  crowd view as a second app.

Where an engine item was worded for this game it is now worded for any game: `GAME-UI`'s level-up choice is a
modal choice of four cards. The engine modules' proof scenes are the reference crowd, the crowd view, and the
sprite and interface scenes in the V1 game; none is the swarm game, and no engine check builds a package of it.

**Shared files.** `RENDER-2D` WP1, WP4 and WP6 and `GAME-UI` WP1 change the frame runtime and the content loop while
`APPLE-TILE` WP10 to WP12, `APPLE-PRESENTATION` WP4 to WP12 and `CONTENT-LOOP` WP2 and WP3 are built in the same
files. That is not an edge: each builder integrates on what has landed and keeps the other's tests passing, as
the rulings below say. If it costs V1 too much, the owner can ask for `RENDER-2D` WP1 to wait for
`APPLE-TILE:WP12` ([RENDER-2D's plan](RENDER-2D/PLAN.md#open-for-the-human)).

### The owner's request (track 3)

The [10 November request](../design/NEXT-GOAL-SWARM-GAME.md) set the workload for these engine modules.

> - **A swarm survivor.** One or more players hold out against ever-growing crowds of enemies, with automatic
>   attacks and upgrades between waves. It's an original game: its own name, characters, art and rules.
> - **2D support in the engine.** The engine supports 2D games as well as 3D, and this game proves it.
> - **Multiplayer.** Several players play together over the network.

The engine workload from that request covers two to four peers and thousands of moving sprites on Mac, Chrome
and the iOS simulator.

### What the game needs from the engine

One run of the game, walked across the engine, gives the modules.

| The run needs | The engine has | So track 3 adds |
|---|---|---|
| Thousands of bodies that chase, crowd each other and get hit, every tick | The registered simulation, with rewind and replay proven at 10,000 entities (G2S). No spatial queries | `SIM-2D` |
| The same crowd on two to four machines | Headless multiplayer fitness, and a parked wire design sized for 128 visible actors a peer | `SIM-2D` and `SESSION` |
| Players on separate machines, one of them a browser | No sockets. Transport was parked for after V1 | `TRANSPORT` |
| Thousands of sprites, layered and crisp, with no sky or Sun | A 3D forward scene only | `RENDER-2D` |
| A health bar, a timer, a level-up choice and a join screen on all three targets | Demo panels in AppKit and the DOM; no text drawn in the frame, nothing on iOS | `GAME-UI` |

### Mechanisms settled here

Three choices decide where the lines between modules fall, so they are settled at this level. Each is provisional
until the design review of the module that owns it passes.

**1. The crowd is shared by causes, not by state.** Every peer steps the same registered rules from the same
baseline and the same admitted input frames. The host stays the only authority (C13): it admits inputs, commits
ticks and sends each peer the frames it admitted. In steady play no per-enemy state travels. Each peer sends a
digest of its committed state, and a peer whose digest differs is repaired with a full image.

- *Why not replicate the crowd.* The parked wire design packs a moving actor into about 18 bytes and proposes 64
  kbit/s down to each client at 20 Hz ([A0](../design/decisions/A0-N1-TRANSPORT-CODEC.md),
  [A5](../design/decisions/A5-STATE-DELTA-SESSION.md)). A 2D pose could shrink to about 6 bytes. 3,000 movers × 6 bytes ×
  20 Hz is 2.9 Mbit/s for each client, 45 times that target, and a crowd that chases the players changes every
  tick, so deltas against a baseline save little. Vampire Survivors' own online co-op met the same wall with
  hundreds of enemies: each client simulates the crowd locally and takes position corrections at 1 Hz, because
  full sync for each enemy "likely wouldn't scale"
  ([coherence case study](https://coherence.io/blog/tradecraft/vampire-survivors-online-coop-case-study)).
- *What travels.* An input frame is about 31 bytes for each player and tick
  ([input wire](../design/decisions/A5-INPUT-WIRE.md)), which does not grow with the crowd. A peer that joins gets a
  baseline and catches up from the inputs that followed, as Factorio's joining clients do
  ([Friday Facts 149](https://www.factorio.com/blog/post/fff-149)).
- *What it rests on.* The game's rules must give the same bytes on Mac arm64, Chrome's wasm32 and the iOS
  simulator. C13 promises no bit identity across platforms, so the rules earn it: integers or fixed point, or
  floats held to add, subtract, multiply, divide and square root with non-finite values refused; no platform maths
  library; no order taken from hashing, threads or pointer width; random streams keyed by seed, tick and entity.
  `SIM-2D` owns that profile and its first work package tries to break it on all three targets.
- *What keeps a miss from spreading.* The digest catches a divergence that lasts to the next digest tick, at the
  interval `SESSION` sets, and
  repair is the reliable full image A5 already selects. A client that changes its rules only desyncs itself.
- *Range.* 2 to 4 peers and the thousands of bodies in the swarm game request. A full-world replay does not fit a frame at that size, so the
  crowd is shown at the confirmed tick and only the player's own character is predicted, which needs no crowd
  replay. [`SESSION`'s planner chose this](SESSION/DESIGN.md#11-the-predicted-controller) from `SIM-2D`'s probe;
  its WP4 sets `SIM-2D`'s measured replay beside it.
- *If the profile cannot be held.* The fallback is Vampire Survivors' own method: local simulation with corrections
  through the acknowledged deltas of A5, at a rate the byte budget allows.
- *Precedent in Thrum.* C13 already shares water by causes, and [NETWORKING](../design/modules/NETWORKING.md) leaves room for a game
  to "supply a qualified specialist protocol". The acknowledged-delta design stays selected for games whose state
  must travel. This game uses it for the baseline and for repair.

**2. 2D is its own scene half, not sprites in the 3D forward pass.** A profile selects a 2D scene whose passes run
through the one graph executor and write the same pre-tone scene-linear input. Exposure, tone, EDR, the governor,
present and capture are shared from that point. A 2D game then carries no sky tables, cascades or light clusters
(E02), and a 3D game carries no sprite path. Bevy
([`core_2d`](https://docs.rs/bevy/latest/bevy/core_pipeline/core_2d/index.html)), Godot and Unity's URP each keep
a 2D path separate from 3D on one backend. Drawing sprites inside a lit 3D scene is not part of this goal.

**3. A native process hosts and browsers join.** A browser cannot accept connections, and WebTransport gives it a
client only. So the authority is a headless host or a Mac player who also hosts, both on the one rules path of
C13. Chrome and the iOS simulator join as clients.

<a id="modules-and-what-each-owns-track-3"></a>

### Modules and what each owns (track 3)

The responsibility column names the row of [the engine requirements](../design/ARCHITECTURE-BRIEF.md#proposed-module-map)
that the module builds. The code home is where the planner is expected to put it; the planner confirms it and
registers any new crate in `.config/architecture.toml`. Each module is built by the profile's builder.

| Module | Responsibility | Owns (state and code) | Expected code home |
|---|---|---|---|
| `SIM-2D` | W1 and P3, for crowds | The deterministic rules profile and the check that enforces it; the digest of committed state; the 2D spatial index and its overlap, nearest and neighbour queries; the reference crowd and its retained traces | `thrum-core` for the profile and the digest, a new crate `thrum-sim2d` for the queries, `examples/crowd-2d` for the reference crowd ([design](SIM-2D/DESIGN.md)) |
| `RENDER-2D` | V2 and V3, for 2D | The 2D scene half and its pass; the 2D view record (a centre and a scale in output pixels per world unit); sprite rows extracted from the tick page and given each frame; draw order; sprite sampling and blending; sheet slots and frame tables on the GPU; the crowd view | `thrum-render`, and `examples/crowd-2d-view` for the crowd view ([design](RENDER-2D/DESIGN.md)) |
| `GAME-UI` | U1 | Text and interface drawn in the frame: the interface tree and its layout, focus and scopes, text runs, the paint list; which of the interface and the game gets each key, pointer and touch event. Glyphs are rasterised when a font is cooked, so it keeps no glyph cache | A new crate `thrum-ui`, and the interface scene in `examples/v1-game` ([design](GAME-UI/DESIGN.md)) |
| `TRANSPORT` | N1 adapters, F1 network I/O | Connections and their state: native QUIC, the browser's WebTransport, the in-memory conditioned link, a host's TLS identity and its join ticket. It holds no game state and gives no meaning to a message | A new crate `thrum-transport`, so a game that is not networked links no sockets, and `examples/link-proof` for the proof programs and the relay ([design](TRANSPORT/DESIGN.md)) |
| `SESSION` | N1 | The match, its roster and each connection's epoch; the handshake and the rule-set identity; the input lead and the playout clock; input staging, commands and the set stream; the baseline and join; digest exchange and repair; the predicted controller; retained results | `thrum-network`, and `examples/match-proof` for the proof programs and the scripted players ([design](SESSION/DESIGN.md)) |

State no module above owns stays where it is: the tick, committed world state, rewind and the tick page in
`thrum-core` (G1 and G2S); cooked products in `CONTENT-LOOP`; the graph, the split and the output half in
`APPLE-TILE` and `APPLE-PRESENTATION`; the demo panels and the app runner in `CREATOR`.

### What track 3 asks of existing modules

Each ask is new work inside state that an existing module owns. It becomes a work package of that module, numbered
after its V1 work packages and added by that module's planner when track 3 starts, unless a seam ruling below gives
it to the asking module's builder. None is added now, so no V1 plan changes.

| Owner | Ask | For |
|---|---|---|
| `CONTENT-LOOP` | A sprite-sheet product (pages, frames, pivots), cooked, mapped and hot-reloaded like meshes and textures. Built in `RENDER-2D:WP4` under [ruling 2](#seam-rulings-for-render-2d) | `RENDER-2D` |
| `CONTENT-LOOP` | A font product: a table of metrics and one sheet for each scale, in the sheet form `RENDER-2D` defines; a publication that waits for the interface's new layout, so text and sheets change in one frame. Built in `GAME-UI:WP2` under [ruling 3](#seam-rulings-for-game-ui) | `GAME-UI` |
| `APPLE-TILE` | A game selects the 2D scene half in place of the 3D one, and the output half gains a display-referred transfer. Built in `RENDER-2D:WP1` under [ruling 1](#seam-rulings-for-render-2d) | `RENDER-2D` |
| `APPLE-TILE`, with `APPLE-PRESENTATION` | The output half gains an interface stage at output extent, after reconstruction and the display transform, in the 8-bit display image and in the EDR present pass's float target. Built in `GAME-UI:WP1` under [ruling 1](#seam-rulings-for-game-ui) | `GAME-UI` |
| `RENDER-2D` | The sprite pass runs a second time in a frame, at the interface stage, with its own sheets and rows. Built in `GAME-UI:WP1` under [ruling 2](#seam-rulings-for-game-ui) | `GAME-UI` |
| `CREATOR`, `SHOWCASE` and `PLATFORM-RUNTIME-IOS` | The shells give a game pointer and touch events as well as keys, the display's density, the safe-area insets, text drops and the clipboard; the V1 game gains an interface scene. Built in `GAME-UI` WP1 to WP5 under [ruling 4](#seam-rulings-for-game-ui) | `GAME-UI` |
| `APPLE-PRESENTATION` | The governor and reconstruction accept a scene that declares no temporal reconstruction, so sprites stay crisp. Built in `RENDER-2D:WP1` under [ruling 1](#seam-rulings-for-render-2d) | `RENDER-2D` |
| `APPLE-PRESENTATION`, with `T2-CAPTURE` | A 2D scene uses the EDR display mode: the display-referred transfer gains a float form in the EDR present pass, a 2D host changes display mode as a 3D host does, and engine capture's tap reads a 2D host's float frame. Built in `RENDER-2D:WP6` under [ruling 1](#seam-rulings-for-render-2d) | `RENDER-2D`, `GAME-UI` |
| `CREATOR`, with `PLATFORM-RUNTIME-IOS` and `PLATFORM-RUNTIME-WEB` | An app runner on all three targets for a game that brings no sky kit. The iOS shell lives in `examples/v1-game-ios` today and serves one game. Built in `GAME-UI:WP6` for iOS and for a second program on the window and the page, under [its ruling 5](#seam-rulings-for-game-ui) | Game hosts |
| Core (W1) and `SIM-2D` | A world image: the bytes the digest covers, with a way back into a fresh runtime in another process. Built in `SESSION:WP1` under [ruling 1](#seam-rulings-for-session) | `SESSION` |
| `SIM-2D` | The reference crowd's player movement as one function its own rule calls, so a predictor can call it too. Built in `SESSION:WP4` under [ruling 2](#seam-rulings-for-session) | `SESSION` |
| Core (F1 and W1), with `CREATOR` | A world lane that commits ticks when its driver says, in place of its own clock, for a host's and a client's copy of a match. Built in `SESSION:WP7` under [ruling 3](#seam-rulings-for-session) | Any game in a match |

`RENDER-2D`'s own sprite pass is declared in the one graph by `thrum-render`, as the 3D scene's forward pass is.
An engine module outside `thrum-render` attaches to a 2D scene through `EFFECT-GRAPH`'s seam, at the upload and
simulate stages; a 2D scene has no shadow, opaque or after-opaque stage. A second way to declare passes is not
built.

<a id="seam-rulings-for-render-2d"></a>

**Seam rulings for `RENDER-2D`.** `RENDER-2D` needs seven changes inside state other modules own, which no
interface offered. Each is built by the `RENDER-2D` builder of the work package named, on what the owning modules
have landed by then, with the behaviour [RENDER-2D](RENDER-2D/DESIGN.md#mechanisms) defines. No item of
the owning module changes, its exact comparisons are not loosened, and a scene that asks for none of it compiles
to the same passes and draws the same bytes. Once built, each belongs to its owner: later work there keeps its
tests passing, and a V1 builder who lands in the same files afterwards keeps `RENDER-2D`'s. The rulings were
written while V1 was being built, so that no V1 plan changed; `CONTENT-LOOP`'s design says each ask becomes a
work package there, and ruling 2 replaces that for the sheet product.

1. **The frame runtime, in `RENDER-2D:WP1` and, for the float display mode, `WP6`** (`APPLE-TILE`,
   `APPLE-PRESENTATION` and `T2-CAPTURE`; `thrum-render`'s frame host, scene graph, display, present and capture
   files). A frame host is created for one
   [scene kind](RENDER-2D/DESIGN.md#1-the-scene-kind), 2D or 3D, and the 3D kind is the default. A 2D scene binds
   its own colour as the pre-tone input with a fixed exposure, selects a
   [display-referred transfer](RENDER-2D/DESIGN.md#7-colour) with no tone curve and no dither, and declares no
   reconstruction: its extent is the surface's, with no jitter, no history and no scale for the governor.
   C07 and [the hardware-native frame contract](../design/decisions/HARDWARE-NATIVE-ENGINE.md#frame-contract) carry
   this as the contract's second form: a view of a 2D scene publishes one unjittered projection, exposure and
   output extent and none of the provider inputs, the registry resolves no provider for it, and a request that
   names one is refused by name at preparation. Every view of a 3D scene still publishes the full form, so no
   provider, history rule or governor behaviour of `APPLE-PRESENTATION` changes. The declaration is the frame
   runtime's and the refusal is `APPLE-PRESENTATION`'s; both are built in `RENDER-2D:WP1`. `APPLE-PRESENTATION:WP6`
   landed the EDR surface after that, with a present, a change of display mode and a float capture that serve
   a 3D host only. `RENDER-2D:WP6` extends the three to a 2D host: the transfer's
   [float form](RENDER-2D/DESIGN.md#7-colour) is drawn in the EDR present pass, a 2D host changes display mode
   through the same generation transition, and engine capture's tap reads its float frame as seam 6 has it read
   a 3D host's. A capture that names the 8-bit stage on a float-mode 2D host is served from
   [an 8-bit display image](RENDER-2D/DESIGN.md#an-8-bit-capture-of-a-float-mode-host) held only while that
   capture is enabled. The image is the 8-bit mode's output up to capture's read, so the interface stage of
   [`GAME-UI`'s ruling 1](#seam-rulings-for-game-ui) draws into it in its 8-bit form as well as into the float
   target; `GAME-UI:WP1` builds that draw. A 2D game asks for the EDR surface with the declaration seam 6 put in `thrum-app`'s game
   contract for a 3D game: `RENDER-2D:WP6` rewords that declaration's documentation for either scene kind and
   changes nothing the shell does with it. A 3D host compiles the same passes and draws the same bytes in both
   modes.
2. **Content, in `RENDER-2D:WP4`** (`CONTENT-LOOP` and `EFFECT-GRAPH`; `thrum-cook`, `thrum-asset`,
   `thrum-asset-gpu` and the contribution list). The [sheet product](RENDER-2D/DESIGN.md#8-sheets) is a new
   product kind; its pages are lent as an array texture under the lease's rules, and they switch with its frame
   table under the content publication. In a 2D scene residency runs with leases only, and a contribution that
   declares a shadow, opaque or after-opaque stage is refused when it is attached.
3. **The V1 game and its shells, in `RENDER-2D:WP1` and, for the simulator, `WP5`** (`SHOWCASE`, `T2-CAPTURE` and
   `PLATFORM-RUNTIME-IOS`; `examples/v1-game`, `examples/v1-game-ios` and the capture and check scripts). A
   `sprites` scene selection, off by default, as the other modules' diagnostics are. It is never part of the
   showcase.
4. **The SDK's sprite calls, in `RENDER-2D:WP9` and, for the kit scene and the sprites guide, `WP10`**
   (`GAME-SDK`; `crates/thrum`'s looks, its play host and its test screen, `docs/sdk/sprites.md`, and one scene
   among the SDK's kit games). Added on 19 December 2026 for the sprite essentials the first outside game
   asked for. A frame function turns a sprite, scales it on each axis, mirrors it on either axis and sets its
   alpha for one picture, and draws sprites that are no entity, as
   [RENDER-2D's mechanism 9](RENDER-2D/DESIGN.md#9-what-a-game-reaches-through-the-sdk) defines. They are more
   words on `Shown<Sprite>`, `Draw2d` and `Color`, at extension points 2 and 3 of
   [the SDK's extension map](GAME-SDK/DESIGN.md#the-extension-map): no name or invariant of the SDK's core
   changes, what a frame function sets with them is this screen's state and never the world's, and it reaches
   the renderer only through the picture callback of `RENDER-2D:WP7`. The alpha of an entity's own sprite
   colour is world state, as the colour is. `GAME-SDK`'s design stays the authority for the public
   names. The calls are built under the names `RENDER-2D`'s design proposes, or under those `GAME-SDK`'s
   reference gives them if it names them first, and they belong to `GAME-SDK` once built. No item, test
   assertion or retained reference of `GAME-SDK` changes, its builders who land in the same files afterwards
   keep these tests passing, and a game that makes none of the calls submits the same bytes.
5. **The SDK's light calls, in `RENDER-2D:WP13` and, for the lit kit scene, `WP14`** (`GAME-SDK`;
   `crates/thrum`'s scene description, looks, play host and test screen, a new chapter under `docs/sdk`, and
   one scene among the SDK's kit games). Added on 19 December 2026 for
   [what the story-led game asked for](#track-13-what-the-story-led-2d-game-asked-for). A scene declares
   itself lit with an ambient colour, a `Light2d` is a look on an entity, a frame function dresses a light,
   draws one with no entity and sets this screen's ambient colour, and a sprite is marked unlit or given a
   glow, as [RENDER-2D's mechanism 10](RENDER-2D/DESIGN.md#10-light-and-darkness) defines. `Light2d` is world
   state, as `Sprite` is. Everything else is this screen's and reaches the renderer only through the picture
   callback. The names are those `GAME-SDK`'s reference gives, and the calls belong to `GAME-SDK` once built.
   No item, test assertion or retained reference of `GAME-SDK` changes, and a game that declares no lighting
   submits the same bytes.
6. **The SDK's shader values, in `RENDER-2D:WP15`** (`GAME-SDK`; the catalog `tools/thrum-cli` writes, its
   shader check and reload, `crates/thrum`'s screen values and `docs/sdk/effects.md`). The sprite shader that
   `GAME-SDK:WP90` added to the pass under [ruling 19 of track 8](#seam-rulings-for-track-8) reads two clocks
   and one block of the game's values, as
   [RENDER-2D's mechanism 11](RENDER-2D/DESIGN.md#11-values-a-game-gives-its-shader) defines. The binding is
   `RENDER-2D`'s. The catalog's typed constants, `Screen<ShaderInputs>`, the check and the reload that keeps
   values are `GAME-SDK`'s once built. A shader that declares no values is composed, checked and reloaded as
   before.
7. **The SDK's shapes and particle effects, in `RENDER-2D:WP16` and `WP17`** (`GAME-SDK`; `crates/thrum`'s
   `Draw2d`, its screen state, play host and test screen, the effect file in the SDK's cook and the catalog
   `tools/thrum-cli` writes, `docs/sdk/effects.md`, and one scene among the SDK's kit games). Added on 20
   December 2026 for [the demo games' second batch](#the-second-batch-from-all-three-games). A frame
   function draws a rectangle, a line, a polyline, a disc and a ring, and plays a particle effect as a burst
   or a stream, as [RENDER-2D's mechanisms 12 and 13](RENDER-2D/DESIGN.md#12-drawn-shapes) define. All of it
   is this screen's state and reaches the renderer as frame rows through the picture callback. The names
   are those `GAME-SDK`'s reference gives, and the calls belong to `GAME-SDK` once built. No item, test
   assertion or retained reference of `GAME-SDK` changes, and a game that draws no shape and plays no effect
   submits the same bytes.

<a id="seam-rulings-for-session"></a>

**Seam rulings for `SESSION`.** `SESSION` needs three changes inside state other modules own, which no interface
offered. Each is built by the `SESSION` builder of the work package named, after `SIM-2D`'s last work package is Done,
with the behaviour [SESSION](SESSION/DESIGN.md#mechanisms) defines. No item of `SIM-2D` changes, and its two
retained traces keep their retained digests: neither ruling refreshes an exact baseline, and a builder who finds
it cannot hold them stops and ends `BLOCKED`. Once built, each belongs to its owner: later work there keeps its
tests passing.

1. **The world image, in `SESSION:WP1`** (core and `SIM-2D`; `thrum-core`'s `sim` module and the component types
   of `examples/crowd-2d`). The state encoding gains its decoding half, and a registered runtime gains a way to
   write [a world image](SESSION/DESIGN.md#7-the-world-image-and-the-baseline) and to be built from one in
   another process. The image carries exactly what the digest covers. A type that supplies one half of the
   encoding without the other does not compile into a rule set, so every later rule package supplies both.
   The types registered under the profile before this ruling, the crowd's and the fixtures of `thrum-core`'s
   tests, gain the decoding half in the same work package. A test `SIM-2D` was accepted with may change for that
   alone: its types gain the decoding half and its code follows the encoding interface's new signatures, and
   no test, assertion, input or expected value is removed or altered.
2. **The reference crowd in a match, in `SESSION:WP4`** (`SIM-2D`; `examples/crowd-2d`). The player's movement
   becomes one function in the rule package, called by the crowd's own rule and by
   [the predicted controller](SESSION/DESIGN.md#11-the-predicted-controller). It is a change of shape only: the
   rule package still passes `SIM-2D`'s guard with nothing suppressed.
3. **A driven world, in `SESSION:WP7`** (core F1 and W1, with `CREATOR`; `thrum-core`'s world lane and clocked
   world, the frame host's world observer in `thrum-render`, and `thrum-app`). A world may be
   [driven](SESSION/DESIGN.md#12-a-driven-world): its driver names how many ticks to commit at each advance,
   none, one or several, and where the presentation stands between the last two. A driven world raises no
   overload for ticks nobody asked for. A world on the fixed clock behaves as it did, and its tests pass
   unchanged. The engine side names no session and no link: the driver is the game's, which asks `SESSION`.

<a id="seam-rulings-for-game-ui"></a>

**Seam rulings for `GAME-UI`.** `GAME-UI` needs six changes inside state other modules own, which no interface
offered. Each is built by the `GAME-UI` builder of the work package named, after `RENDER-2D`'s last work package and,
for ruling 1, `APPLE-PRESENTATION:WP6`, on what the owning modules have landed by then, with the behaviour
[GAME-UI](GAME-UI/DESIGN.md#mechanisms) defines. No item of the owning module changes and its exact comparisons are not loosened. A host prepared with
no interface compiles to the same passes and draws the same bytes, and a game that uses none of it links none of
it. Once built, each belongs to its owner: later work there keeps its tests passing.

1. **The interface stage, in `GAME-UI:WP1`** (`APPLE-TILE` and `APPLE-PRESENTATION`; `thrum-render`'s frame
   host, scene graph and display files). A host may be prepared with an interface, for either scene kind. It then
   has [one more stage](GAME-UI/DESIGN.md#1-the-interface-stage) after reconstruction and the display transform
   and before the frame is captured or shown, which draws a paint list into the target the transform wrote, in
   linear light, with interface white at SDR white. With the 8-bit display image that is a pass between the
   transform and present. With `APPLE-PRESENTATION`'s EDR surface it is in the present pass, after the
   transform's draw into the `Rgba16Float` target, where 1.0 is SDR white. It changes no pixel that no row
   covers, and its pipelines for both are made when the host is prepared.
2. **The sprite pass's second use, in `GAME-UI:WP1`** (`RENDER-2D`; `thrum-render`'s sprite files).
   [The pass](RENDER-2D/DESIGN.md#interfaces) runs once more in a frame with the display image as its target,
   a view in output pixels, its own set of up to eight sheets and the paint list as its rows. The scene's use of
   the pass is unchanged.
3. **The font product, in `GAME-UI:WP2`** (`CONTENT-LOOP`; `thrum-cook`, `thrum-asset` and `thrum-asset-gpu`).
   [A font](GAME-UI/DESIGN.md#4-fonts) is a new product kind: a table and one pixel-kind sheet product for each
   scale, leased and switched as sheets are. The interface is one more reader of a publication that changes a
   sheet it uses: it [lays out again beside what is drawn](GAME-UI/DESIGN.md#11-a-list-and-its-sheets-change-together),
   the publication is not ready until the render owner holds that layout's paint list, and a table the
   interface cannot take refuses the publication whole. `CONTENT-LOOP`'s design says each ask becomes a work package there;
   this ruling replaces that for the font product, as `RENDER-2D`'s ruling 2 did for sheets. The cooker gains
   `skrifa`, `harfrust` and `zeno`; no shipping crate does.
4. **The shells and the V1 game, in `GAME-UI` WP1 to WP5** (`CREATOR`'s `thrum-app` window and page; `SHOWCASE`'s
   `examples/v1-game` and its page; `T2-CAPTURE`'s scripts; `PLATFORM-RUNTIME-IOS`'s `examples/v1-game-ios`).
   Each shell gives every key, pointer and touch event to
   [the interface first](GAME-UI/DESIGN.md#8-who-gets-an-event), reports the output's extent, the display's
   density and the safe-area insets, and delivers text drops; the Mac shell also writes the clipboard. The
   translation sits behind a feature of `thrum-app`. An `interface` scene selection is added to the V1 game, off
   by default and never part of the showcase.
5. **One iPhone shell for every game, in `GAME-UI:WP6`** (`PLATFORM-RUNTIME-IOS` and `CREATOR`, with what
   `COOKED-DRAW`, `RENDER-2D` and this module added; `examples/v1-game-ios`, `thrum-app`, and the capture and
   packaging scripts). The UIKit lifecycle, touch delivery, the render owner and its surface lease, rotation,
   device-loss recovery and the reports of extent, density and insets move into `thrum-app`,
   [generic over a game](GAME-UI/DESIGN.md#12-one-shell-for-every-game) as the Mac shell is.
   `examples/v1-game-ios` becomes its first user and passes every simulator check those modules left,
   unchanged; the crowd view with a status display is its second, and runs from the window and the page too.
   Neither keeps a copy of that policy.
6. **The SDK's words for text and images, in `GAME-UI:WP7` to `WP9`** (`GAME-SDK`; `crates/thrum`'s `Ui`, its
   adapter over the interface tree, its `Draw2d`, play host and test screen, the font folder in the SDK's
   cook and the catalog `tools/thrum-cli` writes, and `docs/sdk/interface.md` and `effects.md`). Added on 20
   December 2026 for [the demo games' second batch](#the-second-batch-from-all-three-games), and built now,
   not after `RENDER-2D`'s last work package. A text takes a style, the interface shows an image and uses a
   game's own font, and a frame function draws text in the world, as
   [GAME-UI](GAME-UI/DESIGN.md#what-the-three-demo-games-asked-for-wp7-to-wp9) defines. The names are those
   `GAME-SDK`'s reference gives, and the calls belong to `GAME-SDK` once built. No item, test assertion or
   retained reference of `GAME-SDK` changes, and a game that styles nothing describes and paints what it did.

<a id="interfaces-track-3"></a>

### Interfaces (track 3)

New interfaces are defined in the design of the module that provides them and are provisional until its design
review passes. Changes to a numbered contract are settled with its producers and consumers, as the vision and scope document requires.

| Interface | Provider → consumers | Defined in |
|---|---|---|
| Tick page, committed and previous endpoints, rewind and replay | core → `SIM-2D`, `RENDER-2D`, `SESSION` | C02, [G2 decision](../design/decisions/G2-GENERIC-SIMULATION.md); unchanged |
| **Deterministic rules profile**: what a rule may compute with and in what order, so one input trace gives one result on every target. Rules live in a rule package that `./dev check` guards, and one conformance command runs any rule package's trace on the three targets | `SIM-2D` → `GAME-SDK`, `SESSION` | [SIM-2D](SIM-2D/DESIGN.md#mechanisms); C02 |
| **World digest**: one value for each committed tick over all authority state, computed on request. A baseline must restore everything it covers | `SIM-2D` → `SESSION` | [SIM-2D](SIM-2D/DESIGN.md#4-the-world-digest) |
| **2D queries**: overlap, nearest and neighbours, with results in a fixed order that depends on the index's cell size, which is a constant of the rule set and never a quality setting | `SIM-2D` → `GAME-SDK` | [SIM-2D](SIM-2D/DESIGN.md#5-the-index-and-its-queries); C03 |
| **Sprite rows**: a game's read-model components map to sheet frame, layer, sort value, tint, flash and transform, interpolated between tick endpoints on the GPU; a source can change a retained row’s appearance for one picture from WP7. Rows the game gives each frame are drawn among them. One total order: layer, sort value, stable identity, kept from tick to tick so that two rows near each other exchange places only when one has passed the other by more than the scene's band | `RENDER-2D` → `GAME-SDK`, 2D scenes | [RENDER-2D](RENDER-2D/DESIGN.md#3-sprite-rows); C07 |
| **Sheets**: a folder of images cooks to pages and a frame table; a sheet is pixel or smooth; a game names frames by name, and a scene shows at most eight sheets. A game written on the SDK has its sheets packed into shared products by kind and density from `GAME-SDK` WP100, so the eight do not count its images. A glyph is a frame, so a font cooks to sheets | `RENDER-2D` → `GAME-SDK`, `GAME-UI` | [RENDER-2D](RENDER-2D/DESIGN.md#8-sheets); C05 |
| **The sprite pass at another stage**: the pass takes its target, view and rows as inputs, so a second instance draws a paint list at the interface stage | `RENDER-2D` → `GAME-UI`, wired by [ruling 2](#seam-rulings-for-game-ui) | [RENDER-2D](RENDER-2D/DESIGN.md#interfaces) |
| **2D scene half**: a host created for the 2D scene kind compiles only that scene's pass and the output half's, writing the pre-tone scene-linear input at the surface's pixel extent | `APPLE-TILE` → `RENDER-2D`, by [ruling 1](#seam-rulings-for-render-2d) | [RENDER-2D](RENDER-2D/DESIGN.md#1-the-scene-kind); [APPLE-TILE](APPLE-TILE/DESIGN.md), C06, C07's no-reconstruction form |
| Sprite-sheet and font products. A **font product** is a table of metrics and one pixel-kind sheet for each scale, rasterised when it is cooked at the sizes a game names | `CONTENT-LOOP` → `RENDER-2D`, `GAME-UI`, games. The sheet product by [ruling 2](#seam-rulings-for-render-2d), the font product by [ruling 3](#seam-rulings-for-game-ui) | [RENDER-2D](RENDER-2D/DESIGN.md#8-sheets); [GAME-UI](GAME-UI/DESIGN.md#4-fonts); C05 |
| **Interface stage**: a paint list drawn at output extent into the target the display transform wrote (the 8-bit display image, or the EDR present pass's float target), before the frame is captured or shown, blended in linear light with interface white at SDR white. A host without one is unchanged | `APPLE-TILE` and `APPLE-PRESENTATION` → `GAME-UI`, by [ruling 1](#seam-rulings-for-game-ui) | [GAME-UI](GAME-UI/DESIGN.md#1-the-interface-stage); C06, C07 |
| **Event routing**: every key, pointer and touch event goes to the interface first, which consumes it or passes it on; each press has one owner until its release; the game is told when its input is interrupted and what is still held afterwards; text drops and the clipboard | shells, by [ruling 4](#seam-rulings-for-game-ui) → `GAME-UI` → the game | [GAME-UI](GAME-UI/DESIGN.md#8-who-gets-an-event); C11 |
| **Interface tree**: nodes a game builds in code (stacks, overlays, text, images, fills, panels, bars, buttons, scopes), laid out in points for the output's extent, scale and safe area; text runs from a font product; focus; activations handed to the game | `GAME-UI` → `GAME-SDK` | [GAME-UI](GAME-UI/DESIGN.md#interfaces) |
| **Message link**: whole messages on a reliable ordered lane (up to 65,536 bytes) and a datagram lane (up to 1,000 bytes), backpressure, lifecycle events with a reason, and counters, the same on every adapter and on the in-memory conditioned link. A reliable message arrives or the link closes, and a close can cut off the last ones sent. A datagram's wait is bounded in the link's own queue only, so one may arrive late and `SESSION` rejects old ones by content. A host's **join ticket** is its address and its certificate's hash | `TRANSPORT` → `SESSION` | [TRANSPORT](TRANSPORT/DESIGN.md#1-the-link); [NETWORKING](../design/modules/NETWORKING.md#transport-and-overload), A0 |
| **World image**: a world's whole authority state as bytes, the same bytes the digest is taken over, restored into a fresh runtime on any target | core and `SIM-2D` → `SESSION`, by [ruling 1](#seam-rulings-for-session) | [SESSION](SESSION/DESIGN.md#7-the-world-image-and-the-baseline); C02 |
| **Driven world**: a world whose driver names how many ticks to commit at each advance and where the presentation stands between the last two, in place of the lane's fixed clock. The engine side names no session | core and `CREATOR`'s app runner → any game in a match, by [ruling 3](#seam-rulings-for-session) | [SESSION](SESSION/DESIGN.md#12-a-driven-world); C02 |
| **Session**: a host and a client driven by time: join and leave, roster events for each player slot, the host's admitted set for each tick, how many ticks to commit now, the predicted controller’s independently owned, cloneable snapshots compared by reference for exact encoding equality, its corrections, and commands that happen once in order. A game supplies its maximum player count at host construction and says which of its actions are commands | `SESSION` → `GAME-SDK` | [SESSION](SESSION/DESIGN.md#interfaces); C13, A0 and the A5 decisions |
| **Connection state**: what a screen can show for this peer and for each slot, with the reason for a refusal or a close | `SESSION` → `GAME-SDK` for the lobby | [SESSION](SESSION/DESIGN.md#9-negotiation-and-leaving) |
| **Rule set in the gameplay manifest**: a match names its deterministic rule set and build, by an identity derived from their sources, and refuses a peer that differs. A proposed addition to C13, written into the contract by `SESSION:WP6` | `SESSION`, with `SIM-2D`, core and the game | [SESSION](SESSION/DESIGN.md#interfaces) |
| Quality knobs | `RENDER-2D` → the governor | C04; the interface above, unchanged. `RENDER-2D` registers none: a 2D scene has no scale, cadence or step budget to lower |
| The app runner and typed controls, with one iOS shell generic over a game from `GAME-UI:WP6` | `CREATOR` and `PLATFORM-RUNTIME-IOS` → game hosts | C11, [CREATOR](CREATOR/DESIGN.md); [GAME-UI](GAME-UI/DESIGN.md#12-one-shell-for-every-game) |
| Engine capture, one for each peer process | `T2-CAPTURE` → every visual work package | C12, [T2 capture](T2-CAPTURE/DESIGN.md); unchanged |

<a id="build-order-after-the-v1-exit"></a>

### Track 3 build order

Since [14 November](#the-split-of-14-november-2026), engine work packages can run beside V1 as soon as the
work they use is Done. `TRANSPORT` starts
[when a builder slot is free](#transports-timing). A design that changed needs a review that returns Design
Approved before a builder starts its module.

1. **The two proofs that can overturn the plan.** `SIM-2D`, first work package: one input trace gives equal digests
   on Mac, in Chrome and on the iOS simulator at the crowd size in the swarm game request, with tick, rewind and replay costs
   recorded. `TRANSPORT`, first work package, when a builder slot is free: one native host holds a Mac client, a
   Chrome client and an iOS-simulator client over real sockets under the A0 conditioner. They share no files
   with each other or with the renderer.
2. **Sprites.** `RENDER-2D`, which builds its asks of `APPLE-TILE` and `CONTENT-LOOP` itself under
   [the seam rulings](#seam-rulings-for-render-2d). It starts after `EFFECT-GRAPH:WP3` and
   `APPLE-PRESENTATION:WP3`; its fifth work package draws `SIM-2D`'s crowd and waits for `SIM-2D`'s first, and
   its sixth gives a 2D scene the EDR display mode and waits for `APPLE-PRESENTATION:WP6`.
3. **A match.** `SESSION`, after `SIM-2D`'s last work package, since its first work package works in the same files.
   Its matches on the in-memory conditioned link follow `TRANSPORT`'s first work package, which delivers that link,
   and its socket work packages follow `TRANSPORT`'s second. Its last work package, the windowed match on a driven
   world, follows `RENDER-2D:WP5`.
4. **Interface, and a shell for every game.** `GAME-UI`, after `RENDER-2D`'s last work package, whose sprite scene
   its first work package checks against, and after `APPLE-PRESENTATION:WP6`, whose EDR present pass it draws in.
   It builds the interface-stage and font-product asks itself, and in its last work package the shared iPhone
   shell, under [the seam rulings](#seam-rulings-for-game-ui).

A lone builder takes the engine modules in that order, with transport last: `SIM-2D`, `RENDER-2D`, `SESSION`'s
first work package and `GAME-UI`, then `TRANSPORT` and the rest of `SESSION`. With two builders, V1's work packages
come first whenever one can start, and `TRANSPORT` takes a slot only when no other module has a work package
ready for it ([the owner, 15 November](#transports-timing)).

**Reaching the targets.** `TRANSPORT` and `SESSION` open local sockets and drive Chrome, which Codex's
`workspace-write` sandbox does not allow without a request for each run. The owner settled it on 14 November:
[the project settings](../../ORCHESTRATE.md) give Codex full access, so no request is needed. `TRANSPORT` puts every socket proof
behind [one proof command](TRANSPORT/DESIGN.md#proof-and-builder-handoff) and keeps its own sockets out of
`./dev check`. `SESSION` does the same with [one match command](SESSION/DESIGN.md#proof-and-builder-handoff), through
`TRANSPORT`'s relay.

**Who selects socket tests.** The module that owns a test decides whether it runs in `./dev check`, and no module
makes a claim about another's tests. There is no repository-wide ban on sockets in `./dev check`: the cooker's
loopback dev-server tests (`CONTENT-LOOP`: `thrum-cook`'s `serve_and_watch` and the fetched-store cases of
`v1-game`'s `cooked_assets_gpu`) have run there since 6 November and stay. Where `TRANSPORT` or `SESSION`
says nothing in `./dev check` opens a socket, starts Chrome or calls the simulator, it means what that module
adds.

### What finished means (track 3)

The five engine modules qualify their interfaces with the reference crowd, sprite and interface scenes, and a
windowed match. Each module's done-when file defines its proof on the Mac, in Chrome and on the iPhone simulator.

### Module planning inputs (track 3)

A planner turns each module’s planning notes into a design, a plan and a done-when file. Costs are recorded
as tripwires. The quality bar is a shipped game, named for each work package by the planner.

#### SIM-2D

Planned on 13 November 2026: [design](SIM-2D/DESIGN.md), [plan](SIM-2D/PLAN.md). It waits for nothing. Its planner settled the two
choices these planning notes carried: rules compute in `f32` held to exactly rounded operations, not fixed point, and the
queries sit beside `thrum-core` in a new crate. Three work packages then, and WP10 to WP13 since
20 December 2026 for [rigid bodies in 2D](SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13); `SESSION` needs WP3, because its first work package works in
the same files, and quotes WP1's record of tick, rewind and replay costs. If WP1's three targets cannot be made equal, the
builder stops and [mechanism 1](#mechanisms-settled-here) is replanned.

#### RENDER-2D

Planned on 13 November 2026: [design](RENDER-2D/DESIGN.md), [plan](RENDER-2D/PLAN.md). Its planner settled the
four choices these planning notes carried: order is sorted rows on the CPU, with a band that stops jitter from reordering a
packed crowd; a 2D scene has no reconstruction and is drawn at the surface's own pixel size; values above white
are kept for the output half, and how they look on an EDR panel is not judged; and text shares the path as rows,
a glyph being a frame on a sheet. Six work packages. The sixth, added on 25 November, gives a 2D scene the float
display mode, which `GAME-UI:WP1` stopped for. `GAME-UI` needs WP6. The asks of `APPLE-TILE`,
`APPLE-PRESENTATION` and `CONTENT-LOOP` are built in WP1, WP4 and WP6
under [the seam rulings](#seam-rulings-for-render-2d). Three findings bind later planners: sprites blend in
linear light, so soft art looks lighter over dark than in a paint tool; a scene shows at most eight sheets; and
no iOS app for a second game exists yet, so the crowd view is drawn on the Mac and in Chrome and the simulator
is reached through the V1 game's shell. WP7, added on 30 November, lets a frame function dress a retained
sprite. On 19 December three more were added for the sprite essentials the first outside game asked for:
WP8 gives a picture's change a turn and a mirror on either axis and proves frame rows at a crowd's count, and
WP9 and WP10 build the SDK's calls, a kit scene and the guide in `GAME-SDK`'s crate under
[ruling 4](#seam-rulings-for-render-2d).

#### GAME-UI

Planned on 13 November 2026: [design](GAME-UI/DESIGN.md), [plan](GAME-UI/PLAN.md). Its planner settled the two
choices these planning notes carried: glyphs are rasterised when a font is cooked, with `skrifa`, `harfrust` and `zeno` in
the cooker only, so a shipped game holds no font code; and a join ticket is never typed, but arrives as a text
drop from a link, a launch argument or a paste. [A probe](../../.orchestrate/evidence/GAME-UI/planning-probe.md) sized a cooked
font and checked the rules for spacing, event ownership and direction keys. Six work packages, all after
`RENDER-2D:WP6`, whose sprite scene the first checks against in both display modes, and `APPLE-PRESENTATION:WP6`, whose EDR present pass
the interface is drawn in. The sixth, added on 14 November, is the iPhone shell shared by every game. The asks of `APPLE-TILE`,
`RENDER-2D`, `CONTENT-LOOP` and the shells are built in WP1 to WP5 under
[the seam rulings](#seam-rulings-for-game-ui). For SDK consumers, text exists only at the sizes and scales a font was
cooked at, and a size that was not cooked is refused; the interface blends in linear light, so a half-transparent
panel is lighter than in a paint tool; whether a choice pauses the run is the game's, and the interface only
says what was activated; there is no text field, scrolling list or transition system; and the app runner
must deliver events, density, insets and text drops as the V1 game's shells now do.

#### TRANSPORT

Planned on 13 November 2026: [design](TRANSPORT/DESIGN.md), [plan](TRANSPORT/PLAN.md). Its planner settled the
three choices these planning notes carried: Quinn with `web-transport-quinn` on the host and a hand-written binding of the
browser's `WebTransport`; one I/O thread that meets the world lane only at bounded queues; and no WebSocket
fallback. [A probe](../../.orchestrate/evidence/TRANSPORT/planning-probe.md) reached one host from the Mac, Chrome and the
simulator with datagrams, so the fallback in the planning notes, input on the reliable stream for Chrome, is held in
reserve and not built. Two work packages, the first waiting for nothing and started
[when a builder slot is free](#transports-timing); `SESSION` needs WP1 for the in-memory conditioned link and WP2 before its socket
work packages. WP1 also delivers the three socket adapters and a cost record under each congestion controller. Four findings bind `SESSION`: a join's baseline
should flow from the host down; a frozen browser page keeps its link open, so silent input is `SESSION`'s to time
out; a datagram can arrive long after it was sent, so old input and state are rejected by content; and a close can
cut off the last reliable messages, so one that must arrive is answered before the link is closed.

#### SESSION

Planned on 13 November 2026: [design](SESSION/DESIGN.md), [plan](SESSION/PLAN.md). Its planner settled the three
choices these planning notes carried: the crowd is drawn at the confirmed tick and only a player's own character is
predicted; digests are compared twice a second to start, a setting of the match; and a modal choice is a command
on the reliable lane, admitted at one tick and sent to every peer in that tick's set.
[A timing model](../../.orchestrate/evidence/SESSION/planning-probe.md) settled two more: the host's admitted input travels as
datagrams that repeat what a client has not acknowledged, and a client sizes its input lead from what the host
reports. Seven work packages; the seventh, added on 14 November, is a windowed match on a driven world. The world
image and one function of the reference crowd are built in WP1 and WP4 under
[the seam rulings](#seam-rulings-for-session). For games using the session, a client's world must step
when the session says, which WP7's driven world allows; a hero the crowd can push is
corrected every tick it is pushed; the crowd is drawn behind the hero by the lead plus the confirmed delay; and
a peer too slow for the match is dropped, since one match has one crowd.

## Track 4: the code review and the game's separation

Added 14 November 2026 from two requests of the owner's that day. On the
[whole-repository code review](../../.orchestrate/evidence/code-review-2026-11-14/CODE-REVIEW.md) (20 High, 81 Medium, 61 Low and
17 Nit findings, in thirteen themes T1 to T13): "can you not just plan and drive that work?" On the game: "it
sounds like we're blurring the lines between the engine and the game a ton. Please let's separate out the game as
much as we can, it shouldn't even sit in the same code base ideally." Six modules, rows 26 to 31. None is required for the
V1 exit, and none changes an item of another module.

### Why new modules

The review's findings sit in code that existing modules own, and eight of those modules have builders at work. A
module's design is approved word for word, so adding a work package and its mechanism to an owning module's design
would stop its builder until the design is reviewed again. The fixes are therefore cut into new modules by
isolation, so that each can be built without colliding with the others, and built inside the owners' code under
[the rulings below](#seam-rulings-for-track-4), as `WATERS`, `RENDER-2D` and `GAME-UI` build inside other modules'
state. Ownership does not move: once built, each fix belongs to the module that owns the code, and later work
there keeps its tests passing.

### Modules and what each owns (track 4)

| Module | Owns (state and code) | Builds inside |
|---|---|---|
| `REPO-RULES` | The shape rules, their baseline and the `--zero` proof (`scripts/shape_rules.py`, `.config/shape-baseline.json`); the evidence size rule, the bulk manifest and its restore command; the one rename and split of names and files; repository layout, and [where Thrum's folders outside the checkout sit](REPO-RULES/DESIGN.md#one-folder-for-what-sits-outside-the-checkout-wp7) ([design](REPO-RULES/DESIGN.md)) | `scripts/repo_check.py`; every crate, for the rename only |
| `REVIEW-ENGINE` | Nothing of its own: the review's fixes in `thrum-core`, `thrum-network`, `thrum-sea`, `thrum-sea-model`, `thrum-asset`, `thrum-asset-gpu`, `thrum-cook` and `thrum-controls`, and the iPhone app's device request ([design](REVIEW-ENGINE/DESIGN.md)) | Core (G1, G2S), `SEA`'s and so `WATERS`' crates, `CONTENT-LOOP`'s and `COOKED-DRAW`'s, `PLATFORM-RUNTIME-IOS`'s |
| `TEST-SUPPORT` | `crates/thrum-test-support`: the GPU test admission and the test device. `crates/thrum-fixtures`: fixtures shared between packages, as plain data. The registration of both and the `test-crate-edges` rule on who may depend on them ([design](TEST-SUPPORT/DESIGN.md)) | Every crate's tests |
| `REVIEW-RENDER` | Nothing of its own: the review's fixes in `thrum-render` ([design](REVIEW-RENDER/DESIGN.md)) | `APPLE-TILE`'s, `APPLE-PRESENTATION`'s, `ATMOSPHERE`'s, `CULLING`'s and `EFFECT-GRAPH`'s files |
| `HOST` | The device recipe and its fault watch; the world lifecycle policy for pause and overload; what a surface outcome means; render-once and await-drawn; the contract a game implements to be hosted ([design](HOST/DESIGN.md)) | `thrum-render`'s capabilities (`APPLE-TILE`), `thrum-core`'s clock, `thrum-app` (`CREATOR`, `PLATFORM-RUNTIME-MAC`, `PLATFORM-RUNTIME-WEB`), the iPhone app (`PLATFORM-RUNTIME-IOS`), the V1 game's host code |
| `GAME-SPLIT` | The external game check and the games repository's layout; the rule that no engine package reaches a game; the proving ground as the engine's own test content, with the frozen qualification content the exact baselines are drawn from; the move of the game ([design](GAME-SPLIT/DESIGN.md)) | `examples/v1-game`, `examples/v1-game-ios`, `.config/architecture.toml`, the engine's tests that read game files, `TEST-SUPPORT`'s `thrum-fixtures` (its first fixture) |

### Where each theme of the review is fixed

| Theme | Fixed by |
|---|---|
| Step 1, the canonical shapes and their rules | The shapes are in [patterns](../../.agents/skills/thrum-engineering/references/patterns.md); the rules are `REPO-RULES` WP1 |
| Confirmed bugs | H01: `REVIEW-ENGINE` WP1 (iPhone features and limits), then `HOST` WP1 (one recipe). H14: `REVIEW-ENGINE` WP1. H09, M41, H11: `REVIEW-RENDER` WP1 |
| T1 Rust and WGSL records | `REVIEW-ENGINE` WP2 (sea) and WP3 (cooked assets); `REVIEW-RENDER` WP2 |
| T2 typed keys | `REVIEW-ENGINE` WP2 (sea); `REVIEW-RENDER` WP3 |
| T6 test support and one GPU test admission | `TEST-SUPPORT` WP1 and WP2 |
| T5 the engine and game boundary | `GAME-SPLIT` WP1 to WP5; H19 in `REVIEW-ENGINE` WP3; M56 in `HOST` WP4 |
| T4 one device recipe and host core | `HOST` WP1 to WP4 |
| T3 errors | `REVIEW-ENGINE` WP4, `REVIEW-RENDER` WP4, `HOST` WP5; the games keep string errors until they are their own repository's concern |
| T12 cost | H16 and H18: `REVIEW-ENGINE` WP2 and WP3. M52, M67, M64: `REVIEW-ENGINE` WP5. M40, M38: `REVIEW-RENDER` WP5. M01: `HOST` WP3 |
| T9 and T10 names and splits | `REPO-RULES` WP3, one landing |
| T13 hygiene | `REPO-RULES` WP2 (bulk files, H03) and WP4 |
| Not scheduled | T7 (shader source), T8 (configuration by environment variable, beyond a rule that stops new reads in libraries) and T11 (mechanisms built several times) are not in the review's order of attack. M24, M71 and M58 wait for the performance phase the vision and scope document puts after the exit. M31 waited for the governor's cadence controls and is planned as `ATMOSPHERE` WP12 since 27 November 2026. Each is an assumption in the owning plan |

### What starts at once, and what waits

Running when this was planned: `CULLING` WP3, `APPLE-PRESENTATION` WP3, `APPLE-TILE` WP10, `CREATOR` WP3, `EFFECT-GRAPH`
WP3, `ATMOSPHERE` WP9, `CLOUDS` WP1 and `WATERS` WP1. A new work package never rewrites a file one of them holds; it waits
for that work package. Later work packages of those modules are built on what has landed here.

| Starts | Work packages | Because |
|---|---|---|
| At once | `REPO-RULES` WP1; `REVIEW-ENGINE` WP1, then WP2 and WP3 | Scripts and docs; `thrum-core`, the iPhone app's request, `thrum-sea`, `thrum-asset-gpu` and `thrum-cook`, where no builder is at work |
| When `REPO-RULES` WP1 is Done | `REPO-RULES` WP2; `TEST-SUPPORT` WP1; `REVIEW-ENGINE` WP4 | They use the rule engine. None touches a held file |
| When `TEST-SUPPORT` WP1 is Done | `GAME-SPLIT` WP1 | The external game check's `boundary` runs `TEST-SUPPORT`'s `test-crate-edges` rule. It touches no held file |
| When `ATMOSPHERE` WP9, `APPLE-TILE` WP10, `APPLE-PRESENTATION` WP3, `EFFECT-GRAPH` WP3 and `CULLING` WP3 are Done | `REVIEW-RENDER` WP1 to WP5 | Every one of them holds files in `thrum-render` |
| When those, less `ATMOSPHERE` WP9, and `CREATOR` WP3 are Done | `HOST` WP1 to WP5 | They hold `thrum-app`, the frame runtime and the V1 game's host and capture files |
| When `CULLING` WP3, `EFFECT-GRAPH` WP3 and `APPLE-PRESENTATION` WP3 are Done | `GAME-SPLIT` WP2 | They hold the visibility tests, the game's effect and the temporal witness |
| After `HOST` | `TEST-SUPPORT` WP2 (`HOST` WP1, and `GAME-SPLIT` WP2); `GAME-SPLIT` WP3 (`HOST` WP4) | The test device is the recipe's, and the last `#[path]` includes of game source go with `GAME-SPLIT` WP2; the game must hold no host code before it is cut |
| After every fix above | `REPO-RULES` WP3, then WP4 | A rename collides with everything, so it lands once, last |
| After `SHOWCASE` WP8 | `GAME-SPLIT` WP4 | The V1 exit closes before the game moves |
| After the last work package whose check names `-p v1-game` | `GAME-SPLIT` WP5 | A builder cannot edit a pinned check |

`thrum-sea` becomes `WATERS`' to extend at its WP2, and `thrum-core` is where `SIM-2D` WP1 works. `REVIEW-ENGINE` WP1
and WP2 are best landed before those start; if they have started, each builder integrates on what has landed.
`REPO-RULES` WP3 lands as one change: a builder in the renderer at that moment rebases once.

<a id="seam-rulings-for-track-4"></a>

### Seam rulings for track 4

Each change below is built by the track 4 builder of the work package named, inside state another module owns. No
item, test assertion, bound or reference of the owning module changes, no exact comparison is loosened, and every
registered baseline stays exact: each work package that edits a covered path carries the verifier. Once built, each
belongs to its owner.

1. **The rules bind everyone from `REPO-RULES` WP1.** They are ratchets: a file may not gain a violation and a new
   file starts at zero, so a running builder is refused only for a shape it adds. A rule's total may only go
   down: the accepted total is the lowest the checked-in baseline has held in Git history, so rewriting the
   baseline does not admit a new violation, and a moved file carries its allowance. A rule is registered when it
   reaches main, so a violation that reaches main before the rule does is in its baseline. Another module adds
   a rule through the same engine, with fixtures, in the work package that first needs it.
2. **Bulk evidence** (`REPO-RULES` WP2). A file over the cap leaves the tree and stays in Git history, listed in
   `.orchestrate/evidence/BULK.json`; the link check accepts a link to a listed path. Evidence folders stay their
   modules'. No review, record or design is edited, and a registered exact-baseline reference never leaves. From
   then on a builder keeps large captures in scratch or the local store, as
   [the design](REPO-RULES/DESIGN.md#mechanisms) says. The local store is one folder, in
   [`thrum-projects` beside the main checkout](REPO-RULES/DESIGN.md#one-folder-for-what-sits-outside-the-checkout-wp7) from `REPO-RULES` WP7,
   the same from every worktree, so what a builder puts there a reviewer's clean checkout restores.
3. **One publication model in core** (`REVIEW-ENGINE` WP1; G2S). The engine's page is the only one. The V1 game's
   dead patch closure is deleted by the same builder.
4. **The sea's keys, records and upload** (`REVIEW-ENGINE` WP2 and WP5; `SEA`, and `WATERS` from its WP2). The wave
   field interface and `SEA`'s bounds are unchanged. `WATERS`, `RIVERS` and `PUDDLES` extend the typed table, not
   positions.
5. **The cooked loader** (`REVIEW-ENGINE` WP3; `CONTENT-LOOP`, `COOKED-DRAW`). The cooked format, every content
   address and `COOKED-DRAW`'s equivalence are unchanged. `examples/asset-loop` is removed. The edit-to-visible
   tripwire measures the engine's loader from then on, so its baseline is recorded again once, with the old and
   new figures side by side; `scripts/check_g5_tripwires.sh` keeps its name for `CONTENT-LOOP` WP3.
6. **The renderer** (`REVIEW-RENDER` WP1 to WP5). The light group gains a second buffer, so every reader of the
   contribution seam's light layout follows in the same landing (`thrum-asset-gpu`, `thrum-sea`). In that landing
   the scene shader's two indirect-light functions also take a world position and a pixel position, with no
   value changed ([ruling 4 on work left until after V1](#held-open-for-after-v1)). Pass names stay
   exported constants and the frame timing feed gives `CREATOR`'s profiler what it gave. The timing-demand switch
   keeps its meaning. A change that cannot keep a retained image exact is not built: the builder ends `BLOCKED`.
7. **The device recipe** (`HOST` WP1; `APPLE-TILE`'s capabilities and registry, the three shells). Recipe selection
   does not change. The browser keeps today's request as the recipe's named portable profile, so no Chrome
   baseline moves; compressed textures in Chrome would change default output and are `CONTENT-LOOP`'s to propose
   under [rule 1](#exact-baselines). On the Mac an uncaptured GPU error is recorded and survived. A test that
   needs a reduced device asks the recipe for a restriction, which only lowers limits and removes features; no
   shell passes one.
8. **The host core and the game contract** (`HOST` WP2 to WP5; `CREATOR`, the platform modules, core's clock).
   `SESSION` WP7's driven world extends the one lifecycle policy. `GAME-UI` WP6 still moves the iPhone app's UIKit
   lifecycle into `thrum-app`, onto this contract. `APPLE-PRESENTATION`'s seams 5 to 7, `WATERS`' ruling 3,
   `RENDER-2D`'s and `GAME-UI`'s shell rulings are built on whichever of these has landed.
9. **Test support** (`TEST-SUPPORT` WP1 and WP2; every module's tests). A test's device and admission check change; what it
   asserts does not. No test that ran on the Mac becomes one that skips, and a skip elsewhere is a line on
   standard error that an ordinary run shows. `thrum-test-support` is a dev-dependency only. `thrum-fixtures`
   holds each shared fixture once, as plain data: any package's tests may use it, and the proving ground alone
   may take it as a normal dependency. `TEST-SUPPORT` owns both packages and that rule; `GAME-SPLIT` WP2 creates
   `thrum-fixtures` with its first fixture, the mixed-mesh field.
10. **Names** (`REPO-RULES` WP3). `synthetic` becomes `scene` and work package codes leave file names, in one landing.
    A name that an open check, `./dev` or the baseline registry uses keeps working. No `DESIGN.md` is edited:
    approved designs keep saying `synthetic`, and `thrum-engineering`'s table maps old paths to new. The graph
    and timing import nothing from the scene renderer from then on; the frame runtime and the presenter still
    do, held from growing by a rule, until a module is planned to put an interface between them.
11. **The proving ground and the game** (`GAME-SPLIT` WP2 to WP5; `SHOWCASE`, `CULLING`'s visibility tests,
    `APPLE-PRESENTATION`'s temporal witness, `BASELINE-GUARD`'s registry). Until WP5 the proving ground is the
    package `v1-game` at `examples/v1-game`, so every approved check that names it runs as written, and its
    `proving` feature is on by default. WP5 changes paths in `.config/exact-baselines.json` and no reference.
    Everything the verifier and its drivers read (the scenes, the valley's sources, the presets, the routes, the
    pages) stays in Thrum as the proving ground's frozen content; the game takes its own copies, and the
    verifier passes with the games repository unavailable. The verifier is `BASELINE-GUARD`'s; `GAME-SPLIT` WP4
    has it hand `THRUM_GAMES`, alone of the `THRUM_` variables, to the commands it starts, and changes nothing
    else in it. One `SHOWCASE` reference moves (ruled 9 December 2026): `SHOWCASE` WP8 refreshed the exit
    baseline's row grids for the light of `ATMOSPHERE` WP21 and WP22 and left the grids `check --exit` compares
    at the frames of 3 December, so `GAME-SPLIT` WP4 refreshes those once by the launcher's own refresh, with
    identity, thresholds and row comparison unchanged
    ([the first-check grids](GAME-SPLIT/DESIGN.md#the-first-check-grids)).

### The proving ground, and where a game lives

An engine work package proves itself in its own crate's tests or in the proving ground, never in a game. Where an
approved design says a selection or a test lives in `examples/v1-game` (`CLOUDS`, `PUDDLES`, `ATMOSPHERE` WP7 and
WP8, `CONTENT-LOOP` WP2, `RENDER-2D`, `GAME-UI`), that is the proving ground, and those plans stand as written.
`PUDDLES` WP6 draws rain over the populated valley: `SHOWCASE` WP5 builds that scene before the game moves, and the
proving ground keeps its frozen copy.

`SHOWCASE` builds WP5 to WP8 in `examples/v1-game`. After the exit, `GAME-SPLIT` WP4 moves the showcase to
`/Users/ryannel/Workspace/thrum-games/v1-game`, and `REPO-RULES` WP7 moves that repository to
`/Users/ryannel/Workspace/thrum-projects/thrum-games` ([one folder for what sits outside the checkout](REPO-RULES/DESIGN.md#one-folder-for-what-sits-outside-the-checkout-wp7)).
It reaches engine packages by a relative path that the game gate's folder of links resolves. Thrum keeps
the showcase plan, reviews and evidence. The [external game check](GAME-SPLIT/DESIGN.md#mechanisms) verifies
the exit against the engine checkout under test.

### Interfaces (track 4)

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **Shape rules**: `shape_rules.py check`, the ratchet baseline, `--rule R --zero PATH` as a proof that a path is clean, and how a module adds a rule | `REPO-RULES:WP1` → every module | [REPO-RULES](REPO-RULES/DESIGN.md#mechanisms) |
| **Bulk evidence**: the manifest, `evidence_store.py check`, `restore` and `put` | `REPO-RULES:WP2` → every builder and reviewer | [REPO-RULES](REPO-RULES/DESIGN.md#mechanisms) |
| **Where Thrum's folders outside the checkout sit**: `thrum-projects` beside the main checkout, which holds the games repository and the local evidence store; `THRUM_GAMES` and `THRUM_EVIDENCE_STORE` override | `REPO-RULES:WP7` → `GAME-SPLIT`'s game gate, `PLATFORM-RUNTIME-MAC`'s display audit, every builder and reviewer | [REPO-RULES](REPO-RULES/DESIGN.md#one-folder-for-what-sits-outside-the-checkout-wp7) |
| **GPU test admission and test device**: a test asks for a GPU and runs, is skipped with a `thrum-gpu-skip:` line on standard error, or fails under `THRUM_REQUIRE_GPU=1` | `TEST-SUPPORT:WP1` → every GPU test | [TEST-SUPPORT](TEST-SUPPORT/DESIGN.md#mechanisms) |
| **Shared fixtures**: `thrum-fixtures`, plain data defined once; `test_role`, `proving_ground` and the `test-crate-edges` rule | `TEST-SUPPORT:WP1` (the rule), `GAME-SPLIT:WP2` (the package and the field) → `CULLING`'s visibility tests, the proving ground, `REPO-RULES`' `library-env`, the external game check | [TEST-SUPPORT](TEST-SUPPORT/DESIGN.md#mechanisms) |
| **Device recipe**: a device, its capability record and its fault watch from one request, native or portable, optionally restricted | `HOST:WP1` → shells, captures, benches, `TEST-SUPPORT` | C04, [HOST](HOST/DESIGN.md#mechanisms) |
| **World lifecycle policy**, **render once** and **await drawn** | `HOST:WP2` and `WP3` → shells, captures, tests; `SESSION:WP7` | [HOST](HOST/DESIGN.md#mechanisms) |
| **Game contract**: what a game implements to run in the window, on the page and offscreen; and the render owner's **frame job and reply** | `HOST:WP4` → games, kit scenes, the iPhone app; `GAME-UI:WP6` adds the iPhone | C11, [HOST](HOST/DESIGN.md#mechanisms) |
| **External game check**: a game in the games repository built and checked against the engine checkout under test, with both revisions recorded | `GAME-SPLIT:WP1` → `SHOWCASE` after the move | [GAME-SPLIT](GAME-SPLIT/DESIGN.md#mechanisms) |

<a id="held-open-for-after-v1"></a>

## Held open for after V1: cluster level of detail, dynamic GI and virtual shadow maps

**20 December 2026: the owner lifted the deferral of global illumination** ("Let's get GI in now").
[Track 14](#track-14-lighting-and-the-camera-as-one-design) plans it on rulings 2 and 4 below, which were kept
for it. Ruling 3's guide-buffer prepass stays unbuilt, and cluster level of detail and virtual shadow maps stay
deferred.

Added 18 November 2026. The owner, 17 November 2026, as the lead's task reports it: Nanite-class geometry,
Lumen-class global illumination and virtual shadow maps are left until after V1, on condition that V1 lays no
foundation that forces rework. [The decision](../design/decisions/POST-V1-FOUNDATIONS.md) judges the three
changes a read-only check proposed, with the research, and says what was rejected and why. The rulings below are
what it asks of modules. None adds a work package, none is on the road to the exit, and none moves an exact
baseline. C05, C07 and C08 each gained the lines these rulings rest on.

1. **Mesh products and rows** (nothing to build; `CONTENT-LOOP`, read by `CULLING`, `COOKED-DRAW`,
   `MESH-SHADING` and `RAY-TRACING`). Every cooked mesh product carries its meshlet sections. A mesh row keeps
   its product's vertex numbering and index order and is held with the product's hash, so the product's meshlet
   table and bounds describe the row. Cluster facts arrive by a new container format and cooker version.
   [CONTENT-LOOP's design](CONTENT-LOOP/DESIGN.md#what-later-modules-will-ask) holds the three promises, and any
   work package that converts, uploads or draws a cooked mesh keeps them. A version field or reserved fields in the
   meshlet bounds record were rejected.
2. **The forward shader's two steps** (nothing to build; the forward pass, as
   [APPLE-TILE's design](APPLE-TILE/DESIGN.md#mechanisms) describes it). `shade` keeps a surface step and a light
   step with only the surface's values, the world position, the view direction and the pixel position between
   them (C08). It binds every work package that edits `shade` or adds a term to it, among them `RAY-TRACING` WP3 to
   WP5, `PUDDLES`' wet ground, `WATERS` WP16's Sun-path factor and `REVIEW-RENDER` WP2. A light term takes those
   values as arguments; a surface effect changes the surface before any light is evaluated. Nobody splits the
   shader text for this now.
3. **Guide buffers** (nothing to build; C07). Normals and roughness, when a later module builds them, are the
   output of a thin depth prepass declared in the one graph, selected at preparation, and absent from a scene
   that does not ask. They are never a fourth forward colour target: `SceneSurface`'s three colour formats stay
   three through `APPLE-PRESENTATION` WP4 to WP12 and for every forward contributor. The buffers are render-extent
   attachments under `APPLE-PRESENTATION`'s extent and generation rules. The prepass's fragment entries write
   [`CULLING` WP3's coverage output](#ruling-on-culling-m3), and `CULLING`'s occlusion prepass stays private: it
   draws only last frame's visible set, so it cannot be the producer. A contribution joins through one optional
   method on the contribution seam whose default draws nothing.
4. **The indirect-light query** (`REVIEW-RENDER` WP1, item WP1.5; `synthetic.wgsl`, its two composed variants,
   `thrum-asset-gpu`'s cooked volume and the test shaders that stub the functions). `ambient_irradiance` and
   `indirect_radiance` take the lit point's world position and pixel position, in the landing that splits the
   light buffer. Nothing reads them, so every byte is as it was, and WP1's verifier item holds it. The cooked
   volume is a medium and not a caller of the query: it reads the ambient light as a source, by direction, through
   `ambient_source`, which that landing splits out of `ambient_irradiance`, so its one read and its pixels stay.
   `RAY-TRACING` WP5 gives the pixel its first reader under [track 5's ruling 6](#seam-rulings-for-track-5), on
   the signature it finds. `ATMOSPHERE`'s lent `environment_diffuse` and `environment_reflection` do not change:
   they are the sky as a source, asked by direction, and `WATERS`, `CLOUDS` and `SEA` keep reading them as they
   do.
5. **Metal's one draw for each meshlet** (a note for track 5). The code review's M71, which `REVIEW-ENGINE`
   parked, is the finding `MESH-SHADING` closes for cooked placements, and its natural entry point.
   `REVIEW-ENGINE`'s plan now says so. Ruling 1 is what lets entities follow without a new cook, if
   `MESH-SHADING` WP3's record asks for them.

| Module | What changed on 18 November 2026 |
|---|---|
| `CONTENT-LOOP` | Design: three promises on mesh products and rows. No item |
| `REVIEW-RENDER` | Design: the indirect-light query, in mechanism 1. WP1 gains item WP1.5 |
| `APPLE-TILE` | Design: forward shading held open for a prepass. No item |
| `APPLE-PRESENTATION`, `CULLING` | A log line each. No design line and no item |
| `REVIEW-ENGINE` | The M71 assumption in its plan points at `MESH-SHADING`. Its design's parked note follows at its next re-plan |
| `MESH-SHADING`, `RAY-TRACING`, `ATMOSPHERE`, `WATERS`, `CLOUDS`, `SEA` | Nothing |

## Track 5: ray tracing and mesh shaders on the Mac

Added 17 November 2026, from the owner's words that day:

> Just do ray tracing and mesh shaders on mac, let's leave PC for now.

The lead's task asked for hardware ray tracing and mesh shaders on the Apple tile recipe, verified on this M3
Max under [the hardware-native decision](../design/decisions/HARDWARE-NATIVE-ENGINE.md), with the portable path
kept as fallback and reference, each path promoted only by a measured win, V1 not delayed, and the desktop-high
recipe out of scope. Two modules build it: [RAY-TRACING](RAY-TRACING/DESIGN.md) and
[MESH-SHADING](MESH-SHADING/DESIGN.md). Before either was designed,
[a probe](../../.orchestrate/evidence/RAY-TRACING/planning-probe/README.md) showed that the locked wgpu reaches both features on
this Mac through its public API, so neither needs raw Metal.

### What the two features serve

Decided from what the renderer does today and what shipped renderers spend these features on. Each module's
design gives the research.

| Problem in Thrum | Served | Why |
|---|---|---|
| The Sun's shadow on surfaces: two 1024² cascades, then a height map, with bias and a low-Sun correction | `RAY-TRACING`: a ray against the scene's own triangles, hard first, then soft | A ray is right at any distance and at contact. Visibility is the cheapest use of a ray |
| Lamps cast no shadow | `RAY-TRACING`: one ray for each lamp a surface faces | Raster needs a shadow map for each lamp. A ray needs none |
| Nothing darkens where objects meet | `RAY-TRACING`: ambient occlusion by ray. From 27 November 2026 the default path has a screen-space method, `ATMOSPHERE` WP14's, and the ray is the higher tier that replaces it ([decision 34](#owner-decisions)) | The scene's own geometry, including what is off screen, which the screen-space method cannot see |
| A cooked mesh costs one Metal draw for each meshlet, rejected ones included, and its shadows draw it whole | `MESH-SHADING`: the object stage culls and the mesh stage draws, in one draw for each placement | wgpu has no GPU-counted multi-draw on Metal, and the stages are the public way to draw a GPU-chosen set |
| Reflections of scenery on water | `RAY-TRACING` WP8: the radiance at a hit, which `WATERS` WP39 calls. Added 12 December 2026, when the owner reversed [decision 23](#owner-decisions) | A ray reaches scenery off screen on water at any level and follows each pixel's slope on rough water, which mirror views and the screen cannot. Reflections on glossy props and ground are not planned: nothing in the valley is mirror-like |
| Light bounced from the ground and walls | Not planned | A radiance cache with state of its own, on hit shading. A later module on `RAY-TRACING`'s structure |
| The exit scene's 10,000 entities drawn a meshlet at a time | Not planned yet | It changes `CULLING`'s route, whose every mode is byte-equal to an oracle. `MESH-SHADING` WP3's record decides whether it is planned |

### Why two new modules

A module is cut round state. Ray tracing brings state no module owns: the structures and the traced
visibility history. The mesh stages are a third way to draw a cooked mesh. `COOKED-DRAW` owns the choice between
the two there are, and `CONTENT-LOOP` owns the meshes' residency; both are on the road to the exit and their
designs are approved word for word. Work that is off that road is not added to them. `MESH-SHADING` builds
inside their files under the rulings below and hands what it builds to them, as `SCENE-VIEWS` and `RIVERS` do.

The two share no state and one function, the launch list. They are two modules so that two builders can work
at once, and so that one path failing to measure a win does not hold the other.

### Modules and what each owns (track 5)

| Module | Owns (state and code) | Design |
|---|---|---|
| `RAY-TRACING` | The mesh structures and the scene structure; ray instances and their masks; the traced method of the scene's Sun visibility; lamp shadows; the traced visibility pass with its history, soft Sun shadows and the traced method of the scene's ambient occlusion, which is `ATMOSPHERE`'s from its WP14; from its WP8 the hit table and the radiance at a hit; this Mac's opt-in record for ray paths (a `raytrace` module in `thrum-render`, and [ruled changes](#seam-rulings-for-track-5) elsewhere) | [Design](RAY-TRACING/DESIGN.md) |
| `MESH-SHADING` | The object and mesh stage shaders and pipelines of the cooked draw; a mesh's meshlet storage on the GPU; this Mac's opt-in record for the mesh stages (files of its own in `thrum-asset-gpu`, and [ruled changes](#seam-rulings-for-track-5) elsewhere) | [Design](MESH-SHADING/DESIGN.md) |

### Off the critical path

No piece of either module earns a place on the road to the exit. The exit asks for cascaded shadows and GPU
culling, and both are built.

- No V1 module's design, plan or done-when item changes, and nothing is added to any `SHOWCASE` work package's
  `depends_on`.
- A launch that names no hardware feature makes the device it makes today, and a scene that asks for nothing
  draws the bytes it draws today. Each work package proves it against [the exact baselines](#exact-baselines).
- Neither module changes the Mac window's default, before the exit or after it, and the verifier's runs name
  no hardware feature, so no registered baseline moves. Each module's last work package waits for `SHOWCASE` WP8
  so that its record describes the valley as the exit leaves it.
- A builder takes a work package here only when no V1 work package can start. Order among the other work that is
  off the exit is the lead's.
- Work packages running in the same crates when this was planned: `SCENE-VIEWS` WP1 in `thrum-render` and
  `REVIEW-ENGINE` WP4 in `thrum-asset-gpu`. Still to come there: `APPLE-PRESENTATION` WP4 to WP12, `ATMOSPHERE`
  WP6 to WP8, `REVIEW-RENDER`, `HOST` and `CONTENT-LOOP` WP3. A track 5 work package adds to a file one of them
  holds and never rewrites it, and where one of them has changed a shape (typed errors, one struct for each
  shader record, typed pass names) it uses the shape it finds.

`RAY-TRACING` WP1 and `MESH-SHADING` WP1 can start at once, in different crates. `RAY-TRACING` WP3 waits for TAAU
(`APPLE-PRESENTATION` WP3) and for the populated valley (`SHOWCASE` WP5), which the proving ground keeps.

<a id="seam-rulings-for-track-5"></a>

### Seam rulings for track 5

Each is built by the work package named, inside state another module owns, with the behaviour the builder's
design defines. No item of the owning module changes and no exact comparison is loosened. Once built, each
belongs to its owner: later work there keeps its tests passing.

1. **Hardware features at launch** (`RAY-TRACING` WP1 and `MESH-SHADING` WP1; `thrum-render`'s
   `capabilities.rs`, the device requests in `thrum-app`, the proving ground's hosts and
   `thrum-test-support`). One function of the registry makes the device for every host, from the host's own
   request, the adapter and a launch's list of names (`ray-query`, `mesh-stages`), each given as required or
   preferred. It adds the features, limits and experimental token the list needs. A required name is met or
   refused by name. A preferred name is left out where the adapter does not offer it, and where the device
   request with it fails the function asks once more without the preferred names; the registry records what
   was enabled and why any name was not. With no list the request is today's. Whichever work package lands first
   builds the function and the other adds its name. `HOST` WP1 gathers the device requests into its recipe when
   it is built, and the recipe carries the list. No host adds `ray-query` or `mesh-stages` unasked, and the
   registry holds no list of machines for either.
2. **Mesh pipelines in the creation ledger** (`MESH-SHADING` WP1; `runtime/creation.rs`). The creation authority
   gains an entry for mesh pipelines beside `render` and `compute`, counted as they are.
3. **A mesh structure for each arena row** (`RAY-TRACING` WP1; `synthetic/mesh_arena.rs`, `mesh_route.rs`). In a
   scene whose preparation resolved [ray demand](RAY-TRACING/DESIGN.md#the-structure-wp1-wp2), the arena's
   buffers carry the usage a structure build reads, and a row's mesh structure is built with the row's write,
   switched with the row and retired with it. In any other scene the arena is today's, on any device.
   `CULLING`'s route and `CONTENT-LOOP`'s row replacement behave as before.
4. **Cooked residency** (`RAY-TRACING` WP2 and `MESH-SHADING` WP1 and WP2; `thrum-asset-gpu`'s `load.rs`, `lib.rs`,
   `draw.rs`, `placement.rs` and `material.rs`). In a contribution whose scene's surface carries ray demand, a
   resident cooked mesh's buffers carry the usages a structure build reads and its mesh structure is part of
   its residency; under any other surface it uploads nothing more and changes no usage, on any device.
   `CookedDrawPath` gains `MeshStages`. In a contribution that resolved to the mesh stages, each mesh the
   device's limits can bind and dispatch also carries the usages the stages read and its meshlet storage; any
   other mesh draws by the path `COOKED-DRAW` selects, and a contribution on any other path uploads nothing
   more. A material reload prepares, draws and installs its hook for the indexed and the stage pipeline as one
   candidate, and is otherwise unchanged. A content publication keeps its three kinds of reader and its eight
   rules: a mesh's structure and meshlet storage are prepared, shown and retired with the mesh. C05 is
   unchanged. `COOKED-DRAW`'s selection between the direct and indirect paths is unchanged.
5. **Ray instances on the contribution seam** (`RAY-TRACING` WP2; `contribution.rs`). `SceneContribution` gains
   one optional method through which a contribution offers, each frame, every opaque placement it holds in
   the scene, whether or not a view or a pass draws it. The default offers none. `thrum-render` gains no dependency on `thrum-asset-gpu`.
6. **The scene's shader and light group** (`RAY-TRACING` WP3 to WP5; `synthetic.wgsl`,
   `synthetic_environment.wgsl`, `synthetic_plain.wgsl`, the light group's layout, and which shadow passes
   `synthetic/shadow.rs` records). In a scene that asked, `sun_visibility` is the traced operation, lamps
   trace in `local_radiance`, the ambient term takes the traced occlusion, the light group holds the scene
   structure and the visibility history, and the cascades are drawn only while something reads them. In a
   scene that did not ask, the shader text and every byte are today's. `ATMOSPHERE`'s direct-Sun path, its
   products and the Sun-path optical depth are unchanged: the traced value takes the place of the map lookup
   and nothing else. From `ATMOSPHERE` WP14 the occlusion's read and its application in the ambient term are
   `ATMOSPHERE`'s, shared with the screen-space method, and this ruling's part is the traced method that
   writes the value ([the ruling](#seam-ruling-for-atmosphere-wp14)).
7. **The frame graph, history and timing** (`RAY-TRACING` WP1, WP3 and WP4; `graph.rs`, the frame host,
   `timing.rs`). The structure build and the traced visibility pass are passes of the one graph, with their
   reads and writes declared. The visibility history is accepted, reset and committed by
   `APPLE-PRESENTATION`'s history rules. The frame's timing record gains the timed-pass span: from the begin
   of the first timed pass the frame encodes to the end of the pass that consumes its output, beside the
   pass times and the scene sum it has, which keep their meaning. The time between those passes lies inside
   it. It is a pass interval and not the whole frame's GPU time: transfers a frame queues with
   `Queue::write_buffer` run before its first pass and lie outside the span, and every record that reads the
   span names it so and says which transfers those are. `RAY-TRACING` WP3 or `MESH-SHADING` WP2 adds the span,
   whichever lands first, and the other uses it as found.
8. **Scene layouts for the object and mesh stages** (`MESH-SHADING` WP1: the view and light group layouts and
   `SceneSurface`; WP2: the caster view layout of `synthetic/shadow.rs`, which each Sun map pass binds at
   group 0 and lends as `SceneShadowSurface::view_layout`). On a generation that enabled the stages, those
   layouts are visible to the object and mesh stages as they are to the vertex stage. Nothing else about
   them changes, and on any other generation they are unchanged.
9. **Secondary views** (no build). A view of `SCENE-VIEWS` shades with the map method and its own cascade and
   draws cooked meshes by the path that module resolves, whatever the main view resolved. Rays or the stages
   in a view are proposals for that module's next plan.
10. **Resolved selections** (`RAY-TRACING` WP3, `MESH-SHADING` WP1). The report that names the culling mode also
    names the hardware features the device enabled, the Sun shadow method, the penumbra, lamp shadows, ambient
    occlusion and the cooked draw path, each as resolved, with the reason where it did not resolve as asked.
    `SHOWCASE`'s exit report prints what it reads; no item of `SHOWCASE` changes. From `ATMOSPHERE` WP14 the
    occlusion line names the method resolved: off, screen-space or traced.
11. **Pipeline preparation** (no build). A scene with a ray or mesh-stage request creates its pipelines
    through the creation authority before it is ready, from WGSL. `APPLE-PRESENTATION` WP10's shaders compiled
    ahead of time and WP12's pipeline archive cover a launch with no hardware request, which is what their
    strict runs take. Bringing track 5's shaders into the library cook is a proposal for that module once WP10
    is Done.
12. **A preferred recipe** (`MESH-SHADING` WP3 or `RAY-TRACING` WP6, whichever lands first, and the other
    uses it as found; `capabilities.rs`, `capabilities/recipe.rs` and the proving ground's Mac host). The registry's recipe resolution gains one
    input beside the named recipe: a recipe the host prefers. It is read only when no recipe is named. Where
    the facts that admit a named Apple tile admit it, the generation resolves to Apple tile. Where they do
    not, it resolves to portable and the registry records why. A preference is never an error. A named
    recipe, `portable` or `apple-tile`, resolves exactly as today, and so does a launch that names none and
    states no preference, so no launch that exists today moves and no item of `APPLE-TILE` changes.
    `MESH-SHADING`'s launch selection states a preference for Apple tile, and only on a generation that
    enabled `mesh-stages`. `RAY-TRACING`'s states the same preference, and only on a generation that
    enabled `ray-query`.
13. **Candidate preparation with the valley's cloud sky** (`RAY-TRACING` WP5, in `thrum-clouds` and the
    proving ground). The production list includes cooked geometry and `Shade`. `Shade` stages for traced and
    Maps surfaces through the [WP3 preparation boundary](RAY-TRACING/DESIGN.md#scene-preparation-and-maps-fallback-wp3)
    and keeps its cloud lighting and Sun-path product. `CLOUDS` WP7 provides the overcast preset for inspection.
14. **A reflection colour and a reflected bit on ray instances** (`RAY-TRACING` WP8; `contribution.rs`,
    `synthetic/mesh_arena.rs` and `thrum-asset-gpu`'s `ray_mesh.rs` and `material.rs`). In a scene that resolved
    [the radiance at a hit](RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8), each ray instance a contribution
    offers also carries one linear reflection colour, and its mask a third bit that says it is reflected. An
    entity's colour is its mesh row's base colour. A cooked placement's is the mean of its material's base
    colour, taken when the material becomes resident and replaced with it. An instance that gives none is
    mid-grey and reflected. In any other scene the offer, the arena and cooked residency are as they were,
    on any device. Added 12 December 2026.
15. **The radiance at a hit, lent to a contribution** (`RAY-TRACING` WP8; the contribution seam and the scene
    surface). A contribution may ask for the radiance at a hit when the scene is prepared. Where the request
    resolves, the scene lends the contribution's own passes, at or after the after-opaque stage, the scene
    structure, the hit table and the function's WGSL, as it lends the environment products, and the graph
    orders those passes after the structure build. Where it does not resolve the contribution is prepared
    without it. The function is `RAY-TRACING`'s: a caller composes it and writes no hit shading of its own.
    `WATERS` WP39 is the first caller and changes nothing in `thrum-render`'s `raytrace` module. A view of
    `SCENE-VIEWS` is still drawn with no rays (ruling 9). Added 12 December 2026.
16. **Candidate preparation in a water scene** (`RAY-TRACING` WP9, in `thrum-water` and `examples/water`;
    `PARTICLES` WP1 in `thrum-particles`). A list admits ray demand only if every leaf supports candidate
    preparation, and that rule stays. `RAY-TRACING` WP9 adds it to `thrum_water::Water` and to the water
    scene's craft-and-floats draw through the
    [WP3 preparation boundary](RAY-TRACING/DESIGN.md#scene-preparation-and-maps-fallback-wp3), and has the
    draw offer the craft and floats as ray instances. It changes nothing the water draws, no reset rule of
    its histories and no query, and the ordinary `rebuild` path stays for a scene with no ray demand. Those
    files are `WATERS`': after WP9 that module keeps the candidate path working for what it adds to the
    water's prepared state, WP39 first. `PARTICLES` builds its contribution with candidate preparation from
    WP1. A game's own contribution opts in itself; until it does, the scene's ray requests resolve to off
    with the reason. Added 12 December 2026, from
    [`RAY-TRACING`'s design review](RAY-TRACING/DESIGN.md#water-scenes-admit-ray-demand-wp9).

### Interfaces (track 5)

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **Hardware features at launch**: a launch names the hardware features it wants, each as required or preferred, and one function makes the device. A required name is enabled or the launch is refused by name. A preferred name never fails a launch: it is left out where the adapter does not offer it or the device request with it fails. The registry records what was enabled and why any name was not. Default: none. No host adds either name unasked | `RAY-TRACING:WP1`, `MESH-SHADING:WP1` → hosts, tests, captures | C04, [RAY-TRACING](RAY-TRACING/DESIGN.md#hardware-features-at-launch) |
| **Ray instances**: a contribution offers each frame, for each opaque thing it holds in the scene, drawn or not, a mesh structure, a transform and a mask (casts shadows, occludes ambient light, and from `RAY-TRACING:WP8` is reflected), and from that work package a reflection colour; the scene structure is rebuilt from them each frame | `RAY-TRACING:WP2` → `CONTENT-LOOP`'s cooked contribution; any later contribution with opaque geometry | [RAY-TRACING](RAY-TRACING/DESIGN.md#the-structure-wp1-wp2) |
| **Traced visibility**: a scene's preparation takes the Sun's shadow method (`Maps` or `Traced` with penumbra on or off), lamp shadows and ambient occlusion with a radius. Admission before allocation requires ray queries, the Apple tile recipe and candidate preparation support from every contribution. If admission or traced preparation fails, the scene draws Maps with lamp shadows off and reports why; its occlusion is off, and from `ATMOSPHERE` WP14 the screen-space method at the same radius (the ambient occlusion row of [Interfaces](#interfaces)). Ordinary Maps callers keep the existing rebuild hooks. Ray effects are off by default | `RAY-TRACING:WP3` (Sun, lamps), `WP4` (penumbra), `WP5` (ambient occlusion) → games, the proving ground | C04, C08, [Selection](RAY-TRACING/DESIGN.md#selection-fallback-and-the-opt-in), [contribution admission](RAY-TRACING/DESIGN.md#scene-preparation-and-maps-fallback-wp3) |
| **Radiance at a hit**: a contribution asks when the scene is prepared, and from its own pass at or after the after-opaque stage sends a ray with an origin, a direction and a reach. It gets back whether the ray hit, how far, and the light leaving the hit toward the origin, in the scene target's encoding and through the air along the ray: the hit instance's one reflection colour on its triangle's own normal, lit by this frame's Sun through one shadow ray and by the sky's diffuse light. No texture, lamp or second bounce. A miss returns no light. Met only where traced visibility is: on a device that enabled ray queries, on the Apple tile recipe, in a scene whose every contribution supports candidate preparation, the asking one included. `RAY-TRACING:WP9` gives that to the water and to the water scene's craft and floats, and `PARTICLES:WP1` to particles. Elsewhere the request resolves to off with the reason and the contribution is prepared without it. Default: nobody asks | `RAY-TRACING:WP8`, with `RAY-TRACING:WP9` for water scenes → `WATERS:WP39`; `RIVERS` and `PUDDLES` through `WATERS` | C04, C08, [RAY-TRACING](RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8), [rulings 14 and 15](#seam-rulings-for-track-5) |
| **Cooked draw path**: `Direct`, `Indirect` or `MeshStages`, resolved from the registry for the scene and for each mesh, and reported with the reason where it did not resolve as asked. `Auto` is `COOKED-DRAW`'s selection on every device and never the stages. `MeshStages` is met only on a device that enabled the stages and on the Apple tile recipe. Anywhere else, which includes the portable recipe whether named or resolved, and where a stage pipeline fails to build, the scene draws what `Auto` draws. It is not refused | `MESH-SHADING:WP1`, on `COOKED-DRAW`'s selection → games, the proving ground | C04, [MESH-SHADING](MESH-SHADING/DESIGN.md#selection-fallback-and-the-opt-in) |


## Track 6: the cleanup of 20 November

Added 20 November 2026 from the owner's request that day: "We want to do a code cleanup and consolidation for
Thrum." Its purpose, in the lead's words for this plan: make Thrum cheaper to change, with "a shorter merge
gate, no tools, records or code that nothing uses, and no proof heavier than the fault it guards", and without
changing "what the engine draws, simulates or sends". It starts from the cleanup review of that day, kept in the
main checkout at `/Users/ryannel/Workspace/thrum/tmp/cleanup-2026-11-20/`: 26 reviewers read the repository at main
`99f8033a0` and 57 verifiers tried to refute what they found. Where a verifier corrected a finding, the plan
follows the verifier. Three new modules, rows 34 to 36, and three work packages added to `TEST-SUPPORT`. The V1 exit has no dependency on this track. A second read of the plan, `HARDENING.md` in the same folder, was applied on 20 November with the
owner's decision that the merge tier is targeted.

### Why new modules, and three of them

As in [track 4](#why-new-modules), the work sits in code that other modules own, and seven of those modules have
builders at work, so it is cut into new modules that build inside the owners' code. Ownership does not move.
Work packages of one module run in order, so the work is three modules, to let three Claude builders (Opus 5.5 at
medium effort) work at once on files that do not overlap. They are ordered by payoff: merge verification time first, because
every merge pays it.

| Module | Takes from the review | Owns | Builds inside |
|---|---|---|---|
| `GATE-TIME` | Section 1, and the reference tests the 17 November bar may retire | The tiers as built ([design](GATE-TIME/DESIGN.md)), under [the test tiers](../../ORCHESTRATE.md#test-tiers): the main-tier list with `./dev long-tests` and the main-branch check `long-tests`, the merge selection with `./dev check-all` and the main-branch check `workspace-tests`, and how the check runs tests: side by side through cargo-nextest, with its configuration `.config/nextest.toml` and the limit on one test; the two rules for how a merge-tier test is written, one test binary a package, and the record of where a builder's session goes, by [ruling 13](#seam-rulings-for-track-6); the guard rules `limit-exempt`, `main-tier` and `test-binary`, by ruling 14; the module build cache for builder checkouts, by ruling 17; which steps a check runs, a main-branch check's three verdicts and the pass record, by ruling 18 | Tests of `WATERS`, `SHOWCASE`, `CULLING`, `CLOUDS`, `ATMOSPHERE`, `SCENE-VIEWS` and `CONTENT-LOOP`; `REPO-RULES`' check command and repository guards; one wait in `APPLE-TILE`'s frame host, by [ruling 12](#seam-rulings-for-track-6); from WP11 the test manifest and test files of every package |
| `DEAD-TOOLS` | Section 2, and the code half of section 6: fixtures and record writers that use `docs/evidence` | The rules `evidence-path`, `script-caller`, `bench-runner` and `shader-text-edit`, where the evidence manifest is kept, and where a provenance record is tracked ([design](DEAD-TOOLS/DESIGN.md)); from WP7, added 19 December 2026, the shape of the maturity ledger, its rules in `docs/design/MATURITY.md` and the check that holds it ([design](DEAD-TOOLS/DESIGN.md#the-compact-maturity-ledger-wp7)) | `scripts/`, `tools/xtask`, benches of `thrum-render` and the game, `docs/evidence`, `docs/provenance`, `REPO-RULES`' evidence store and repository check, `docs/design/maturity.json` |
| `DEAD-CODE` | Sections 3 and 4, and the water settings that are parsed twice | `thrum_render::binding`, and the five defaults of `SceneContribution` ([design](DEAD-CODE/DESIGN.md)) | `thrum-core`, `thrum-sea`, `thrum-water`, `thrum-render`, `thrum-rain-model`, the water scene, the game's host |
| `TEST-SUPPORT` WP5, WP6, WP3 and WP4 | Section 5, the test kit | The kit in `thrum-test-support`, and the rules `test-readback` and `test-deadline` ([design](TEST-SUPPORT/DESIGN.md#the-kit)); from WP6 the kit's small target, and how a test is written, in the engineering skill's block and pattern entries, by ruling 14 | Every crate's tests; the engineering skill |

### What can run side by side

Each design lists the files each work package touches, in its list of file ownership by work package, and the lead confirms
them against the builders at work before it starts one. Work packages of one module run in the order its plan
gives, which is the order of each cell below. By the owner's word of 20 November, "Cleanup first", no feature
work package starts until this track has landed, so the only other builders are the ones finishing the work packages
this track waits for.

**`GATE-TIME` WP1 merges first.** The other wave 1 work packages are built beside it and queue their merges behind
it, because each merge before WP1 pays about 50 minutes of the merge lock and each one after pays about half that. After
WP1 merges the lead fast-forwards the main checkout, where the script reads the settings, or the new main-branch
check never starts. The same holds after `GATE-TIME` WP7.

| Wave | `GATE-TIME` | `DEAD-TOOLS` | `DEAD-CODE` | `TEST-SUPPORT` | Files they share |
|---|---|---|---|---|---|
| 1, at once | WP1: six tests marked, `./dev long-tests`, the main-tier list, one settings line. WP6: tests behind a Cargo feature compiled at every merge and run on main. WP8: tests run side by side, the test build a measurement picks, step times and the limit on one test. WP7: the merge selection, `./dev check-all`, one settings line | WP5: five new files under `docs/provenance`. WP6: four frozen rules. WP1: `scripts/`, the script-suite step, three designs, ledger rows | WP1, once `GATE-TIME` WP1 is Done: `thrum-core`'s simulation, `thrum-sea`, two files of `thrum-water` | WP5, once WP2 is Done: the kit's functions and two frozen rules | `tools/xtask/src/main.rs`: `GATE-TIME` WP1, WP6, WP8 and WP7 and `DEAD-TOOLS` WP1 edit different arms of it and one help text, which WP1 puts on a line for each command. The rule files `scripts/shape_matchers.py`, `shape_rules.py` and `test_shape_rules.py`: `DEAD-TOOLS` WP6 and `TEST-SUPPORT` WP5 each add rules. `scripts/repo_check.py`: `GATE-TIME` WP1 and WP6. Whichever lands second rebases |
| 2 | WP2, after `TEST-SUPPORT` WP2: test files of `thrum-water`, `thrum-clouds`, the game and the atmosphere. WP10: a record of where a builder's session goes, with no tracked file. WP12, after `TEST-SUPPORT` WP6: three rules in the rule files, and two lines of the check's report. WP9: the test files that hold a test over ten seconds, in the game and the river, water-model and sea crates. WP13: the check command's second run of a stopped test, and the limit in `.config/nextest.toml`. WP11: the test manifest and test files of every package, folded into one test binary a package | WP2: benches and the `baseline-inventory` command. WP3: `docs/evidence`, the evidence store, five documents | WP2, after `GATE-TIME` WP6: `contribution.rs` and every implementation. WP3: `thrum-core`'s runtime, three small deletions | WP6: the kit's small target, and the block and entries on writing a test in the engineering skill. WP3, after `GATE-TIME` WP2 and WP6 and `DEAD-CODE` WP2: test files of every crate and kit scene | `GATE-TIME` WP2 and `DEAD-TOOLS` WP2 both edit `examples/v1-game/Cargo.toml`, in different tables. `DEAD-TOOLS` WP3 edits a test module that `GATE-TIME` WP2's `atmosphere/gpu/tests.rs` declares. `TEST-SUPPORT` WP3 is the widest set: its design says what it runs beside. `GATE-TIME` WP11 edits the manifests and test files of every package, so the lead does not run it beside `TEST-SUPPORT` WP3 or WP4 where it can choose, and whichever lands second rebases. `GATE-TIME` WP12 adds rules to the rule files where `TEST-SUPPORT` WP3 edits one rule's exemptions, and both it and `TEST-SUPPORT` WP6 edit the Tests section of the engineering patterns, WP6 first |
| 3, each after another module's work package | WP3, after `WATERS` WP7: the foam test and the water scene's other slow tests. WP4, after `REVIEW-RENDER` WP2. WP15: the bounded Cargo cache for merge verification. WP16: the main tier's feature tests, each in a process of its own. WP5, after WP15 and `DEAD-TOOLS` WP2: the post-rollout record and contributor guide | WP4, after `TEST-SUPPORT` WP2: the cost scripts | WP4, after `WATERS` WP7. WP5, after `HOST` WP3. WP6, after `REVIEW-RENDER` WP3 and `GATE-TIME` WP6 | WP4, after `REVIEW-RENDER` WP2 | `GATE-TIME` WP8 and `DEAD-CODE` WP5 both edit the root `Cargo.toml`, in different tables. `GATE-TIME` WP8 edits the check's test step and `DEAD-TOOLS` WP2 another arm of the same file. `GATE-TIME` WP9 and `TEST-SUPPORT` WP3 both edit test files under `crates/`: the lead does not run them side by side where it can choose |

Three files are everyone's: `.config/shape-baseline.json`, which each landing that lowers a rule's count
rewrites, `docs/design/maturity.json` and `Cargo.lock`. A builder changes them when its landing moves them,
whatever its row says, and one that meets a conflict there rebases and makes its edit again. `REPO-RULES` WP3, the
one rename, waits for all of track 6 as it stood on 20 November, and not for `DEAD-TOOLS` WP7, which was added on
19 December and touches no file the rename moves.

Waves 2 and 3 wait for `TEST-SUPPORT` WP2, `WATERS` WP7, `REVIEW-RENDER` WP2 and WP3 and `HOST` WP3. The track cannot
land while any of them is held.

### Seam rulings for track 6

1. **A Done item's check is its record.** [The project settings](../../ORCHESTRATE.md#targets) say so from this
   plan on. Track 6 moves, merges and deletes tests and scripts that only Done items name, and edits no Done
   item. An owning module's design that names a proof this track moved or retired is corrected at that
   module's next re-plan, as after [the ruling of 15 November](#proofs-run-once-on-main).
2. **Long tests** (`GATE-TIME` WP1, WP9 and WP3; `WATERS`, `SHOWCASE`, `CULLING`, and from WP9 any module with a
   test over about ten seconds that cannot be made fast). By the owner's decisions of 20
   November, kept as [the test tiers](../../ORCHESTRATE.md#test-tiers), no test over about a minute runs in a
   merge's check, and no short run of one stays there. From `GATE-TIME` WP9 the bound is about ten seconds: a
   slower test is made fast with every assertion kept, or becomes a long test with the fault it leaves unguarded
   before a merge written beside it in the main-tier list. The ten-minute gale, the moored foam's ten minutes, the
   exit scene's stepped hour, the field flythroughs and the shore-blend solve still run, whole and with the
   assertions they had, in the main-branch check `long-tests` after merges: in release, or in the debug build for
   a test that fails in release at the starting commit, whose owner the log names. `WATERS`', `SHOWCASE`'s
   and `CULLING`'s designs and Done items stand, because the proof they name still runs. A failure on main is
   fixed by the module whose commit caused it, as for exact images. The builder of `GATE-TIME` WP1 writes the one
   settings line, in its design's words.
3. **References retired under the 17 November bar** (`GATE-TIME` WP2 and WP4; `ATMOSPHERE`, `SCENE-VIEWS`,
   `CONTENT-LOOP`). The atmosphere's guards P3, P4 and P11 stay. Nothing an open item of `ATMOSPHERE` WP6 reads
   changes: its referee and `products/tests/` are untouched. Each retirement is the owner's call and an
   assumption in [GATE-TIME's plan](GATE-TIME/PLAN.md).
4. **The evidence manifest** (`DEAD-TOOLS` WP3; `REPO-RULES` WP2's bulk evidence interface). The manifest moves
   under `.config/` and the two become one. `evidence_store.py check` and `restore` keep their names and
   results, and the link check still accepts a link to a listed path.
5. **`SceneContribution`** (`DEAD-CODE` WP2; every contribution). Five hooks gain defaults equal to today's empty
   bodies; `passes`, `rebuild` and `encode_upload` stay required. No implementation's behaviour changes, and a
   builder in another module may delete a stub of its own or leave it.
6. **`thrum_render::binding`** (`DEAD-CODE` WP6). New public API in `thrum-render`, accepted because five crates
   and the examples already write these entries by hand. Every layout stays what it was.
7. **Exact baselines.** No track 6 work package may move a retained image. Each that touches a covered path carries
   the verifier, and none edits a file the registry pins. A script a pinned file imports, directly or through
   another script, is not pinned: a work package may edit it, and it keeps its name and everything the pinned files
   use from it. `DEAD-TOOLS` WP6, WP3 and WP4 edit four such scripts, as
   [their design](DEAD-TOOLS/DESIGN.md#mechanisms) lists, `TEST-SUPPORT` WP5 edits two of the same four, and
   `GATE-TIME` WP1 and WP6 edit `repo_check.py`.
8. **Provenance records** (`DEAD-TOOLS` WP5; `SEA`, `WATERS`, `CLOUDS`, `PUDDLES`, `RIVERS`). By the owner's
   decision of 20 November, a module's record of what it copied, from where and under what licence is tracked at
   `docs/provenance/<MODULE>.md`. It is not evidence, because a person must read it to publish the code. Each
   module still owns what its record says. `CLOUDS` WP6, the first work package that copies a library, waits for
   `DEAD-TOOLS` WP5. The five designs still name the working-folder file; [the settings](../../ORCHESTRATE.md#starting-from-a-clean-clone)
   say that means the tracked record, and each design is corrected at its module's next re-plan.

9. **Tests behind a Cargo feature** (`GATE-TIME` WP6; the modules whose tests they are, among them
   `RAY-TRACING`, `MESH-SHADING`, `CONTENT-LOOP` and `SCENE-VIEWS`). Every merge compiles them, and the main-branch check `long-tests` runs
   them, from the main-tier list. The list covers a package's feature tests whole or by test binary, and
   `thrum-render` is covered whole, so a new test file behind a Cargo feature there runs with no edit to the list. Anywhere else
   the docs check fails a test file whose `cfg` names a feature, or a test target that requires one, until the
   list names it. No test is edited to join the list: one that fails at the commit WP6 starts
   from is listed as not run, with its failure, and its owning module fixes it. Open items that run these tests
   by name keep their text. `DEAD-CODE` WP2 and WP6 and `TEST-SUPPORT` WP3 edit files that hold them, wait for WP6
   and carry the main-branch item.
10. **The merge selection** (`GATE-TIME` WP7; every module, and `REPO-RULES`, whose check command it is). By the
    owner's decision of 20 November, `./dev check` runs the tests of the packages a change can reach, by Cargo's
    graph, and the main-branch check `workspace-tests` runs the whole workspace. A shared input, or a path the
    selection has no rule for, selects everything. A test that reads another package's files when it runs is
    reached by a declared edge, kept with the path rules: `crates/thrum-asset-gpu/src/` selects `thrum-render`,
    for the renderer's guard on where cooked pipelines are created, and a module that adds such a reader
    declares its edge in the same landing. The risk accepted is in
    [the test tiers](../../ORCHESTRATE.md#test-tiers): a missed edge sits on main until the next whole run, and
    until it is fixed or reverted a later merge can be refused for it, and so can any work package's Ready for
    Review, which runs the whole workspace on main's tip. A module that adds a folder outside a package gets the
    whole workspace on every change there until it adds a path rule. No merge waits for the whole run.
11. **Frozen rules** (`DEAD-TOOLS` WP6, `TEST-SUPPORT` WP5; `REPO-RULES`' rule engine, and every builder). Six
    rules enter the shape check at the count of the commit they land on, before the cleanups that lower them:
    `evidence-path`, `script-caller`, `bench-runner`, `shader-text-edit`, `test-readback` and `test-deadline`.
    They go in through the engine with fixtures, as the track 4 rules did, and the engine itself does not
    change. From the day one lands, a landing in any module that adds one more of its shape is refused, with a
    message that says what to write instead. `script-caller` refuses a script that nothing names. A done-when
    item's check names one, whether its work package is open or Done, so a proof tool is tracked under `scripts/`
    at the path its item gives and lands with no extra step. Records under `docs/evidence` name nothing.
    A change that removes the last thing naming a script
    or a bench deletes it, or names it elsewhere, in the same landing; that binds a planner who drops the last
    check naming a script that exists, because the next merge in any module would fail on it. `shader-text-edit` holds a shape whose replacement is
    [not planned yet](#not-planned-in-track-6); until that design exists a new variant is made the way the
    engineering patterns already ask, through a hook with a stub.

12. **How the check runs tests** (`GATE-TIME` WP8; every module that writes a test, and `REPO-RULES`, whose check
    command it is). By the owner's words of 20 November, "A 20min merge check still sounds crazy. Tests are meant
    to be fast", a merge's check is planned to about five minutes for a typical landing. From WP8 `./dev check`
    runs tests through cargo-nextest, each test in a process of its own beside the tests of every other binary,
    and needs it installed. So a test relies on no other test of its binary having run and on no static it
    shares with one. A test that needs a device to itself joins a group in `.config/nextest.toml`, and one that
    starts a thread pool is counted there as heavy, in the landing that adds it. A test that runs for over sixty
    seconds fails the check, and a failed test is not run again. Test builds may be optimised where WP8's
    measurement shows a gain; nothing but a test is built differently. No module but `GATE-TIME` adds a name to
    the list of tests exempt from the limit. Tests side by side found one race in the engine, older than WP8:
    `FrameHost::capture_pixels` failed when another thread's poll of the same device took its readback's
    completion. By the lead's decision of 21 November WP8 fixes it in `APPLE-TILE`'s frame host, as its item
    WP8.9: the capture keeps polling until its own readback arrives or `GPU_WAIT` has passed, and no pixel or
    frame timing changes. `APPLE-TILE` keeps the frame host and, once landed, the test; its log records the
    hand-over. Any other engine fault the runner exposes goes to its owner as a proposal.

13. **How a test is written, and one test binary a package** (`GATE-TIME` WP10, WP9, WP3 and WP11; every module that
    writes a test). By the owner's approval of 21 November, "These all sound really reasonable", kept in
    [the test tiers](../../ORCHESTRATE.md#test-tiers): a merge-tier test uses the smallest world that shows its
    behaviour, and logic is tested without a device. Both bind a test written or changed from that day. WP9 and
    WP3 apply them to the tests over ten seconds that exist, and no module's faster tests are swept. From WP11 a
    package's integration tests are modules of one test target, `it`. WP11 folds the test files that nothing
    holds, in every package: an open item's check that names the binary, the main-tier list, a long test or a
    test behind a Cargo feature in the file, a `required-features` or `harness = false` entry, a build for
    another target or a script keeps a file a target of its own. It changes no assertion and no open item. An
    item approved before WP11 keeps its check, and its builder adds the file as a target of its own; a planner's
    new item, and the unstarted items of a module that is re-planned, run a file's tests as
    `cargo test -p <package> --test it <file>::`. The repository guards fail a test file that no target
    compiles. Each owning module keeps its tests. WP10 measures where a builder's session goes and changes no
    rule: what follows from its record is the owner's to decide.

14. **The guard rules, and how to write a test** (`GATE-TIME` WP12 and WP13, `TEST-SUPPORT` WP6; `REPO-RULES`' rule
    engine, and every builder and planner). By the owner's approval of 21 November, "Yes, plan it", the
    fast-test habits are held in the merge check, which Codex and Claude builders both pass, and not in a hook.
    From WP12 three counts enter the shape check as they stand and only fall, with the engine unchanged:
    `limit-exempt`, the tests exempt from the limit on one test; `main-tier`, the entries of the main-tier list
    and the tests marked `long:`; and `test-binary`, the lines of `.config/unplanned-test-binaries.txt`, which
    lists the integration test targets that no plan names. A plan names a target when a done-when item's check
    runs it with `--test`, open or Done, or the main-tier list names it, and a target that is neither named nor
    listed fails: so a planner who wants a builder to create a test binary names it in an item's check, and a
    builder adds any other test to a test file that exists. That binds a planner as ruling 11 does for a
    script: one who drops the last check naming a binary that exists leaves the next merge in any module to
    fail on it, so the name is kept until the file has joined `it`. A main-tier test is added only by a landing that a
    done-when item asks for, which raises `main-tier`'s version; the item says what only that test can show, as
    [the project settings](../../ORCHESTRATE.md#what-is-proved-and-how-hard) now ask of every plan, with a
    guard or a record named for each check. From WP13 a test is stopped at ten seconds, and one that passes
    within ten when the check reruns it serially does not fail the merge. WP14 gives only the `./dev check-all`
    rerun 30 seconds, with proof under builder load. It precedes GATE-TIME WP5. `TEST-SUPPORT` owns how a test
    is written: its WP6 adds the kit's small target and one block in the
    engineering skill, with the pattern entries WP12's messages link to, and WP12 waits for it. `GATE-TIME` owns
    the tiers and the limits, which the entries link to and do not restate.

15. **Merge verification's Cargo cache** (`GATE-TIME` WP15 and WP5, `REPO-RULES`, and the lead). WP15 owns the
    bounded cache and the test-command cutover for both singleton and batch merges. `REPO-RULES` keeps the
    check's coverage and verdict. The lead coordinates the cutover and disk cleanup. WP5 measures the first 20
    qualifying Rust landings after activation. [Cache design](GATE-TIME/DESIGN.md#cargo-cache-for-merge-verification).

16. **The main tier runs a feature test in a process of its own** (`GATE-TIME` WP16; every module with a test
    behind a Cargo feature). From WP6 `./dev long-tests` ran the tests behind a Cargo feature through
    `cargo test`, a binary's tests in one process, the one place where ruling 12's rule for a test was untrue.
    The main-branch check `long-tests` failed about every other run from 27 November, when the tests of
    `thrum-render`'s library passed the 32 timestamp query sets Metal gives a process, which no test passes
    alone. WP16 runs each feature line through cargo-nextest, as ruling 12 has `./dev check` run a merge's
    tests, with a limit that only stops a hang. It changes no test file, no item of another module and nothing
    in the main-tier list. The cap in `thrum-render`'s library tests stays the frame runtime's, and nothing in a
    tier rests on it afterwards. [Mechanism 16](GATE-TIME/DESIGN.md#feature-tests-in-processes-of-their-own).

17. **The module build cache** (`GATE-TIME` WP34; every builder, any module whose tool builds under `target/`,
    and the lead). Owner, 11 December 2026: "Yes, plan it." In a builder's turn the checkout's `target` is a
    link to the module's folder under the settings' `Build output:` root, so plain `cargo` and every tool
    follow it unchanged. One checkout owns a module's cache at a time, a takeover by the next run's worktree
    keeps only third-party output, and a cap and idle removal bound each module. Merge verification, merged
    batches, the main-branch checks, reviewers and people keep their own target directories. A tool that fails
    through the link is repaired by its owner.
    [Cache design](GATE-TIME/DESIGN.md#module-build-cache-for-builder-checkouts).

18. **What a check costs the Mac** (`GATE-TIME` WP36 to WP42; every module with a guard, a script suite or a
    device test, and the lead). Owner, 12 December 2026: "make the delivery, build and orchestration process
    as efficient as possible; its performance is the project's bottleneck." A step of `./dev check` runs when
    the change touches what it reads, and the landing that gives a guard or a suite a new read declares it
    with the selection, as ruling 10 says for a test. A main-branch check exits 75, unjudged, for a case a busy
    Mac stopped twice, so a failure on main that reaches a module is an assertion, a runner error or a case
    that is slow on a quiet Mac. A check on main's tip, and the three main-branch commands, judge only what
    differs from the nearest commit they passed on. `gpu-tests` stays hourly and `workspace-tests` moves to
    every four hours. No test, suite or guard changes owner or assertion.
    [Design](GATE-TIME/DESIGN.md#machine-time-for-the-checks).
19. **The maturity ledger** (`DEAD-TOOLS` WP7; every module, planner and reviewer). Owner, 19 December 2026, asked
    whether to compact the ledger to one row for each capability: "Yes, compact it." From WP7's landing
    `docs/design/maturity.json` holds a row for each capability, with one word for each of implementation,
    correctness, visuals and each target's device status, the work packages or commit those rest on, and the
    open work packages a status waits on. A module's `RECORD.json` stays the one authority for whether a work
    package is Done and how its review went, so no row repeats it and none is rewritten after a review. A
    landing that changes what a row says edits that row; one that changes nothing a row says writes nothing;
    figures, captures and lists stay in the work package's evidence and the module's design. The repository
    check holds the shape and the size, and fails on nothing that moves without an edit to the ledger or a
    done-when file. The ledger stays one of the files that are everyone's, and a builder who meets a conflict
    there after the switch takes main's file and makes its edit again as a row edit. Eleven open items of
    `APPLE-PRESENTATION`, `CLOUDS`, `GAME-SDK`, `PARTICLES`, `RIVERS` and `WATERS` ask something of the ledger and are
    not edited: one written before 19 December that asks the ledger to list, carry figures or link records is
    met by the capability's row and its pointer to the record that holds the rest, "the `E1.water` row" means
    the rows of that responsibility, and the row `game_sdk_experiments` keeps its id. Their planners may
    reword them at a next re-plan. [Design](DEAD-TOOLS/DESIGN.md#the-compact-maturity-ledger-wp7).

<a id="not-planned-in-track-6"></a>

### Not planned in track 6

Each of these needs a design of its own, or a decision, before it is planned.

- **Shader variants made by exact-text replacement and marker slicing**, in the renderer and the cooked shader
  (L3-11, A1-08, L6-04, L6-05): the 14 November review's unscheduled theme T7.
- **Two camera draw routes**, the cube route and the bucket route (R1-10).
- **2D carried through the 3D frame host** by four parallel enums and a `Deref` that panics (R2-09), and a scene
  source that makes a 2D game implement the 3D half (L4-09).
- **A CPU-fed cloud field** kept as a second production path (R3-01); removing a launch option is the owner's.
- **Graph resources and passes identified by integers and arithmetic** (E2-07, E1-09).
- **Four height-lattice types** across the water models (L3-06).
- **Eleven cost scripts and the browser scripts**, each with its own harness (P1-05, P1-04, P2-02, P2-08).
- **Three Mac window proofs** threaded through the production render owner (S1-08).
- **The state-delta and state-ack codecs** (N1-01, L4-01) stay, because `SESSION`'s design says keep.
- **A sweep of the tests under ten seconds** for the two rules of [ruling 13](#seam-rulings-for-track-6), and
  **changing open items so that the binaries they name fold at once**: each is an assumption in
  [GATE-TIME's plan](GATE-TIME/PLAN.md). One test binary for each water model crate (W2-01) is now `GATE-TIME`
  WP11's, less the binaries that open items name.
- **Selecting a merge's tests more finely than by package** (L1-12): `GATE-TIME` WP7 selects by package, and
  nothing says which test binary of a package a source file reaches without a coverage map.
- **From the hardening pass, not applied**: moving `scripts/open_check_names.py` ahead of `REPO-RULES` WP3, and
  an owner for fifteen medium findings no plan names (its A8); its eleven proposals other than the frozen rules.
- **Three benches the review did not look at**: `thrum-core`'s `v1_workload`, `thrum-water-model`'s `surf` and
  the game's `recipe_cost`.
- **The grid-parity and CIEDE2000 checks of `run_v1_showcase.py`** (P1-10): `SHOWCASE`'s and `APPLE-PRESENTATION`'s.
- **The frozen pre-sprite graph snapshot** (G2-09): a guard, kept under an assumption in
  [DEAD-TOOLS' plan](DEAD-TOOLS/PLAN.md).
- **Dead scripts the review confirmed at low payoff** (L5-02, P2-04, P1-02, P2-05, L2-07), about 4,700 lines.
- **Plan text left for the modules' planners**: `GAME-SPLIT` WP5 does not wait for `REVIEW-RENDER` WP5,
  whose checks name the package it renames (L8-09); `ATMOSPHERE` WP6.4 and WP6.9 name folders where they could
  name what must not change (L8-11); `REPO-RULES` WP3.2 would force an edit to a pinned comparison script (L8-02).

### Interfaces (track 6)

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **Long test**: a test over about a minute, and from `GATE-TIME:WP9` one over about ten seconds that cannot be made fast, marked ignored with a reason that starts `long:`, in a binary the main-tier list names, with the fault it leaves unguarded before a merge beside it; the main-branch check `long-tests` runs it | `GATE-TIME:WP1` and `WP9` → any module with such a test | [GATE-TIME](GATE-TIME/DESIGN.md#mechanisms), [the test tiers](../../ORCHESTRATE.md#test-tiers) |
| **The main-tier list**, `.config/long-tests.txt`: each long-test binary with its package and build, and each package with tests behind a Cargo feature, with those features, whole or by test binary | `GATE-TIME:WP1` and `WP6` → any module that adds a long test, or a test behind a Cargo feature in a package the list does not cover whole | [GATE-TIME](GATE-TIME/DESIGN.md#mechanisms) |
| **The merge selection**: `./dev check` runs the tests of the packages a change can reach, by Cargo's graph and the declared edges; `./dev check-all` and the main-branch check `workspace-tests` run the whole workspace | `GATE-TIME:WP7` → every builder, and any module with a test that reads another package's files at run time | [GATE-TIME](GATE-TIME/DESIGN.md#mechanisms), [the test tiers](../../ORCHESTRATE.md#test-tiers) |
| **The module build cache**: in a builder's turn `target` is a link to the module's folder under the `Build output:` root; one checkout owns it at a time, and no workspace-package output passes between checkouts | `GATE-TIME:WP34` → every builder, and any module whose tool builds under `target/` | [GATE-TIME](GATE-TIME/DESIGN.md#module-build-cache-for-builder-checkouts) |
| **The runner**: `./dev check` runs each test in its own process, side by side through cargo-nextest. `.config/nextest.toml` holds the groups and heavy tests. From WP13 a test stopped at ten seconds runs once more serially, with the same cap. From WP14 the `./dev check-all` serial rerun has a 30-second cap and reports passes above ten seconds. From WP16 `./dev long-tests` runs the tests behind a Cargo feature the same way, a process to each test, stopped only as a hang at 120 seconds; the long tests still run one binary at a time | `GATE-TIME:WP8`, `WP13`, `WP14` and `WP16` → every module that writes a test | [GATE-TIME](GATE-TIME/DESIGN.md#mechanisms), [the test tiers](../../ORCHESTRATE.md#test-tiers) |
| **Two rules for a merge-tier test**, written or changed from 21 November 2026: it uses the smallest world that shows its behaviour, and it tests logic without a device, leaving a GPU test what a device alone can show | `GATE-TIME` → every module that writes a test, and every planner and reviewer | [the test tiers](../../ORCHESTRATE.md#test-tiers), [GATE-TIME](GATE-TIME/DESIGN.md#mechanisms) |
| **One test binary a package**: a test file under a package's `tests/` folder is a module of the package's `it` target and runs as `cargo test -p <package> --test it <file>::`; the repository guards fail a file there that no target compiles; a file is a target of its own only while an open item, the main-tier list, a Cargo feature, a long test or a script holds it | `GATE-TIME:WP11` → every module that adds a test file, and every planner who writes a check that runs one | [GATE-TIME](GATE-TIME/DESIGN.md#one-test-binary-a-package), [the test tiers](../../ORCHESTRATE.md#test-tiers) |
| **Guard rules**: `limit-exempt`, `main-tier` and `test-binary`, each a count that can only fall; `main-tier` rises only through its version, in a landing a done-when item asks for; a test target is named by a plan when an item's check runs it with `--test` or the main-tier list names it, and one that is neither named nor on `.config/unplanned-test-binaries.txt` fails | `GATE-TIME:WP12` → every builder and planner | [GATE-TIME](GATE-TIME/DESIGN.md#the-guard-rules), [the test tiers](../../ORCHESTRATE.md#test-tiers) |
| **Writing a test**: the small target `thrum_test_support::target`; one block in the engineering skill; the pattern entries `the-smallest-world`, `logic-without-a-device`, `simulated-time`, `an-existing-test-binary` and `a-main-tier-test` | `TEST-SUPPORT:WP6` → every builder who writes a test, and `GATE-TIME:WP12`, whose messages link to the entries | [TEST-SUPPORT](TEST-SUPPORT/DESIGN.md#writing-a-test) |
| **Frozen rules**: `evidence-path`, `script-caller`, `bench-runner`, `shader-text-edit`, `test-readback` and `test-deadline`, each a count that can only fall | `DEAD-TOOLS:WP6` and `TEST-SUPPORT:WP5` → every builder and planner | [DEAD-TOOLS](DEAD-TOOLS/DESIGN.md#mechanisms), [TEST-SUPPORT](TEST-SUPPORT/DESIGN.md#the-kit) |
| **Provenance record**: what a module copied or translated, from where and under what licence, tracked at `docs/provenance/<MODULE>.md` | `DEAD-TOOLS:WP5` → `SEA`, `WATERS`, `CLOUDS`, `PUDDLES`, `RIVERS` and any module that copies a file | [DEAD-TOOLS](DEAD-TOOLS/DESIGN.md#mechanisms) |
| **Where evidence goes**: run records in the working folder, test data in fixtures, held by the rule `evidence-path`; the evidence manifest under `.config/` | `DEAD-TOOLS:WP3` and `WP4` → every builder and planner | [DEAD-TOOLS](DEAD-TOOLS/DESIGN.md#mechanisms) |
| **The maturity ledger**: a row for each capability in `docs/design/maturity.json`, with its four statuses as one word each, `rests_on` and `waits_on`; five rules for what a landing writes; the repository check that refuses any other shape, a row over 800 characters and a file over 50,000 bytes | `DEAD-TOOLS:WP7` → every builder who lands a change of status, every planner who writes an item about the ledger, and every reviewer who reads a row against its record | [DEAD-TOOLS](DEAD-TOOLS/DESIGN.md#mechanisms-of-the-compact-ledger), `docs/design/MATURITY.md` |
| **Contribution defaults**: five hooks of `SceneContribution` need not be written | `DEAD-CODE:WP2` → every contribution | [DEAD-CODE](DEAD-CODE/DESIGN.md#mechanisms) |
| **Layout entries**: `thrum_render::binding`, and a graph resource declared from a texture | `DEAD-CODE:WP6` → every crate that creates a bind-group layout or declares a graph texture | [DEAD-CODE](DEAD-CODE/DESIGN.md#mechanisms) |
| **The test kit**: readback, the prologue, waits, scratch folders and the record reflection check | `TEST-SUPPORT:WP5`, `WP3` and `WP4` → every GPU test under `crates/` and in the kit scenes | [TEST-SUPPORT](TEST-SUPPORT/DESIGN.md#the-kit) |

## Track 7: the game SDK

Added 25 November 2026 from the owner's request that day: "What I would like you to plan is a high end,
intuitive, expressive, readable, SDK that game developers can use to build new games. this should be what V1
uses ideally and what we will use to build the swarm game. It's VITAL that we get this right as it's the entire
interface that developers and coding agents will use to build a variety of games. It's the front of the product
we're building. So it needs to be as intuitive, well documented and easy to use as possible." And the owner's
decisions: "V1 first, Rust only, I'll approve the design." One module, row 37. It is no part of the V1 exit.
On 27 November 2026 the owner approved its design ("I approve the sdk plan") with the planner's
recommendation on each scope question, which puts 3D collision queries, gamepads and audio in the first
release. Two of those need an engine module of their own: `SIM-3D`, row 38, and `AUDIO`, row 39.

### Why a new module

Every engine module has a public API of its own, and a game written against them is mostly plumbing: the crowd
view is about 1,100 lines with no rule in it. `CREATOR` gave a newcomer a still scene from a kit, which closed
milestone G6. `HOST` gave a game one contract to be hosted through. `GAME-SPLIT` put a game outside the engine.
None of them owns how a game's code is written: its entities, rules, input, scenes and what a player sees, the
same for 2D and 3D, alone and online. That is one design, read by game makers and not by engine builders, and
the owner approves it by reading game code. So it is one module, with [a design](GAME-SDK/DESIGN.md) of its own.

### What `GAME-SDK` owns, and what it does not

| Module | Owns (state and code) | Expected code home |
|---|---|---|
| `GAME-SDK` | The crate a game depends on, `thrum`: the game structure (game, scene, entity, component, resource, rule, frame function), actions, commands and players, the look components and their extraction, the maths a game writes in, settings, the interface description, the multiplayer opt-in, the test harness and the errors a game maker sees. The game commands, which from 2 December 2026 are one installed tool, `thrum` ([track 8](#track-8-what-the-first-outside-game-asked-for)), the templates, the kit games (Rockfall, the crowd on the SDK, the starter), the SDK guides and the one-file reference. It holds no world state, no device and no clock: each stays with [its owner](GAME-SDK/DESIGN.md#state-and-owners) | A new crate `crates/thrum`, with a derive crate beside it; `examples/crowd-sdk`, `examples/rockfall` and the rewritten starter; `templates/`; `docs/sdk/` |
| `SIM-3D` | 3D collision queries, as `SIM-2D` owns the 2D ones: a deterministic index of spheres, capsules and cuboids on layers; fixed collision built from triangle meshes, a heightfield and boxes; exact overlap, ray and swept-shape tests against both; and a kinematic move that slides, climbs a step, holds to a slope and reports its contacts. All in the rules profile's numbers, with conformance vectors on the three targets. No rigid bodies in this module, and no world state: positions stay `thrum-core`'s. Rigid bodies in 3D are `DYNAMICS-3D`'s from 20 December 2026 ([track 15](#track-15-creative-development-and-first-class-3d-physics)) | A new crate beside `thrum-sim2d`, registered when its first work package lands |
| `AUDIO` | Sound output: the mix and its voices, each target's device output (the Mac, Chrome, the iPhone simulator), decoding, the cooked form of a sound and of streamed music, and the mix rendered to a buffer with no device for a test. It holds no world state and runs off the frame and off the tick | A new crate, registered when its first work package lands; the cooker's sound products |

**Reconciled with the modules it overlaps.**

- **`CREATOR`** (Done) keeps the typed controls model and its views, parameter files, the profile window and
  the profiler rows, which the SDK's settings use as they are, but for
  [ruling 18](#seam-rulings-for-track-8)'s addition for a reload. Its sky kit, its starter and its creator docs
  were the public way to make a scene. They stay as built until `GAME-SDK` WP10. `GAME-SDK` WP4 writes the
  starter, stones and the lighthouse on the SDK as new kit games beside them, and WP10 removes the old ones
  and the kit where nothing else uses it, and points the creator guide at the SDK's. G6 stays reached: it was
  closed on what `CREATOR` built.
- **`HOST`** (Done) keeps the device recipe, the lifecycle policy and the game contract. A game no longer
  implements that contract: the SDK implements it once, for every game. The proving ground still does, because
  it tests the engine's own API.
- **`GAME-SPLIT`** keeps the external game check, the games repository's layout and the move of the showcase.
  Its WP4 moves the game as V1 left it, on today's API. `GAME-SDK` WP9 then rewrites the game's code on the
  SDK, in the games repository, proved through the external game check. The proving ground stays in Thrum on
  the engine's own API and is not rewritten.
- **`SIM-2D`, `RENDER-2D`, `SESSION`, `TRANSPORT` and `GAME-UI`** keep everything they own. The SDK is a game
  maker's way in to each, and their guides ([the session guide](../SESSION.md),
  [sprite scenes](../SPRITE-SCENES.md), [portable rules](../SIM2D-RULES.md)) stay as the reference for what
  is under it.
- **`SIM-3D` and `AUDIO`** are new, and each is planned by a planner of its own from
  [its planning input](#module-planning-input-track-7). The SDK is their first consumer. `SIM-3D` uses the
  rules profile as `SIM-2D` left it and changes nothing of `thrum-sim2d`. A pad reaches `GAME-UI`
  through its existing bindings.

### Off the V1 path (track 7)

No work package on the road to the exit waits on this module: none of `APPLE-PRESENTATION` WP8 to WP12,
`SHOWCASE` WP7 and WP8, `RAY-TRACING` WP6, `GAME-SPLIT` WP4 or `MESH-SHADING` WP3 has, or gains, an edge to it.

| `GAME-SDK` work package | Waits for | Because |
|---|---|---|
| WP1, WP11, WP20, WP2, WP12 | `SIM-2D:WP3`, Done. The owner approved the design on 27 November 2026 | New crates, with additions in `thrum-core`, `thrum-sim2d` and the rules profile. No V1 builder works there |
| WP3 | `RENDER-2D:WP7`, `BASELINE-GUARD:WP5` | The renderer applies the frame function’s appearance to the interpolated row. WP5 repairs the merge gate’s false pass after scheduler loss during native motion |
| WP4 | For its change to the 3D scene's instance passes (ruling 8), the V1 work packages that hold those passes, their motion vectors or their compiled shaders: today `APPLE-PRESENTATION` WP8 to WP12, `RAY-TRACING` WP6 and `MESH-SHADING` WP3 | It uses `CONTENT-LOOP`, `ATMOSPHERE`, `CREATOR` and `HOST` as built, and a model that turns between ticks needs the passes changed |
| WP5 | `SESSION:WP7`, `SESSION:WP9`, `SESSION:WP10` | A driven world steps the game, the host enforces its player limit at Hello, and the session reconciles the complete state the local control function reads |
| WP14 | Its own WP4 and WP5 | A 3D match on screen needs the 3D starter and the match |
| WP6 | `GAME-UI:WP4` | Menus and a modal choice |
| WP13 | Its own WP6 | A save is resumed from a title screen |
| WP7 | `GAME-UI:WP6` | The one iPhone shell for every game |
| WP15 | Its own WP6 | A pad works a modal. Pad input in the shells is its own to build, under ruling 3 |
| WP16 | `SIM-3D:WP5` and `DYNAMICS-3D:WP6` | 3D space is `SIM-3D`'s index, fixed collision and move, reusing `DYNAMICS-3D` WP6's `Collider3d` and wiring `Level3d` into `physics3d::step` |
| WP17 | Its own WP4 and WP16 | 3D space on screen needs the 3D scene and the space |
| WP18 | `AUDIO`, once planned: the work package that delivers the mix on the three targets | Sound is `AUDIO`'s to play |
| WP8 | Its own WP1 to WP7 and WP15 to WP18 | The guides teach only what is built |
| WP19 | Its own WP15, WP17 and WP18 | The owner plays with a pad in hand and the sound on, once |
| WP9 | `GAME-SPLIT:WP4`, which waits for `SHOWCASE:WP8` | V1 lands on today's API, and the game moves before it is rewritten |

**Priority.** A `GAME-SDK`, `SIM-3D` or `AUDIO` work package takes a builder only when no V1 work package is
waiting for one, as track 5's do. **Shared files.** No `GAME-SDK` work package edits `thrum-render`'s frame runtime, the 3D scene's
instance passes, `thrum-asset-gpu` or `examples/v1-game` while a work package named above is open; where one
would have to, it waits for that work package. `GAME-SDK`'s planner writes WP4's `depends_on` from this rule when it gives WP4
its items. Elsewhere its builder integrates on what has landed and keeps the other's tests passing.

### Seam rulings for GAME-SDK

Each change below is built by `GAME-SDK`'s builder inside state another module owns, on what that module has
landed. No item, test assertion or retained reference of the owning module changes, and every registered
baseline stays exact. Once built, each belongs to its owner.

1. **The rules profile** (`SIM-2D`; `thrum-core`'s profile, `.config/sim2d-profile`, the profile and
   conformance scripts). Built in WP2. Additions only: a number made from a literal; angles, their directions
   and turning in 2D and 3D, from the profile's exactly rounded operations with no platform maths call, each
   with conformance vectors on the three targets; `thrum` with its default features off, with its derive crate, as
   dependencies checked rules may have; four more refusals, of a file read or written through `std::fs`, a
   socket through `std::net`, a process through `std::process` and standard input, each with a control beside
   the profile's own; and a check of a game's own rules, which builds the game's `rules` module on its own, or
   a rule package the game's manifest marks, so that a game outside the engine checkout is checked for its
   own rules and not for the registry's. Built in WP2 and WP12, as additions to `thrum-sim2d`: exact overlap
   and sweep tests for rectangles and capsules beside the index's circles; a level's fixed collision, built
   from tiles and fixed shapes; and a box and a circle move against it that slides and reports its contacts.
   The profile's refusals of raw-float arithmetic and methods, of hash order, clocks, threads and outside
   crates stand, and the check of the registered rule packages is unchanged. `crowd-2d`'s retained digests
   do not change.
2. **The registered simulation** (core, G2S). Built in WP1, WP11 and WP2. Additions only: a query over
   several components with filters; what a parent link and a disabled entity need; and **a barrier after each
   registered system**, for a schedule that asks for it, at which the tick's staged structural edits are
   applied inside the tick's one transaction, so the next system sees them and a refused tick undoes them
   with everything else. A schedule that does not ask resolves structural edits when the tick ends, as
   today. Nothing of the existing API changes and G2S's tests pass unedited. The owner decided on 26
   November 2026 that what a rule did is what the next rule sees; `GAME-SDK` WP1.1 proves the barrier before
   anything is built on it.
3. **The shells and the tool** (`thrum-app`, which is `CREATOR`'s, `HOST`'s and the platform modules';
   `tools/xtask` and `./dev`). Built in WP3, WP4 and WP7. Whatever the window, the page and the phone shell
   still assume of the V1 game or the sky kit is made general, so that a game with neither runs. The SDK
   learns whether each picture it encoded was submitted or dropped from the game contract's readback of the
   frame host, which holds the last submission, with the contract as built; where that falls short on a
   target, the builder writes a proposal in `HOST`'s log and a planner settles it here. The shells hand the
   SDK what a frame function reads of this machine alone (local actions, the pointer and its capture), give
   it storage for saves on each target, and can stop stepping ticks while a game is paused. The game commands
   are added to `./dev`. The sky kit, `./dev starter` and `./dev scene` keep working until WP10.
   Built in WP15, as additions: the Mac's and the browser's shells hand the SDK a connected pad's sticks,
   buttons and triggers with the other local input, and take a rumble pulse back. A dependency or a system
   framework the Mac's shell needs for that is registered in `.config/architecture.toml` in that landing,
   and no game without the SDK's default features links it. The phone's shell is not changed for a pad.
   Built in WP5: a game hosted with no window, through `SESSION`'s headless host as built.
4. **The interface and the match** (`GAME-UI`'s `thrum-ui`, `SESSION`'s `thrum-network`). The SDK uses their
   public interfaces as built, in WP5 and WP6. Where one falls short, the builder writes a proposal in that
   module's log and a planner settles it here. In `SESSION:WP9` the host takes a player limit at construction
   and enforces it at Hello. `GAME-SDK:WP5` supplies the upper end of the game’s declared range and maps the
   host’s full refusal to the lobby and test API. SESSION owns slot reservations and token returns within grace.
   In `SESSION:WP10`, SESSION accepts an independently owned, cloneable prediction snapshot and compares
   snapshots by reference for exact encoding equality. SESSION owns the 64-tick history and replay.
   In `GAME-SDK:WP5`, the live guest and `TestMatch` supply the same controller and consume its endpoints and corrections.
   A pad works a modal in WP15 through the same interface: the
   interface tree's bindings are a table from the game's own key type to an intent, so the SDK names a pad's
   buttons and directions in its key type and binds them, and `thrum-ui` is not changed.
5. **The guard** (`scripts/repo_check.py`, `.config/architecture.toml`, `REPO-RULES`' shape rules,
   `GAME-SPLIT`'s `boundary`). WP1 registers `thrum`. WP2 lets `boundary` admit a path between two packages of
   one game, so a game may keep its rules in a package of its own; a path that leaves the game still has to
   reach a registered package under the engine's `crates/`. WP8 adds a shape rule through `REPO-RULES`' engine
   and `boundary`: **every package of a game, a kit game or a template names no engine crate but `thrum`.**
   - *Covered:* every package in a games repository, every package under the engine's `templates/` and every
     package under the engine's `examples/`, a game's rules package and helper packages included. Coverage comes
     from where a package is and never from what it names, so a package cannot leave the rule by dropping
     `thrum`.
   - *The rule:* none of a covered package's dependencies (ordinary, development, build or for one target,
     under any alias, from a path, a git address or a registry) is a package registered under the engine's
     `crates/`, other than `thrum`, and a path of its that leaves its game reaches `thrum` and nothing else.
   - *Not covered:* the packages `.config/architecture.toml` marks as written on the engine's own API, each
     with its reason. When WP8 lands: the proving ground and its iPhone app, which keep the engine's API for
     good, under whatever name `GAME-SPLIT` WP5 gives them; the engine's own proofs under `examples/`
     (`crowd-2d`, `crowd-2d-run`, `crowd-2d-view`, `link-proof`, `match-proof`, `mirror`, `water`); the old
     starter, stones and lighthouse, until WP10 removes them and their entries; and the showcase in the games
     repository, with its iPhone app if that has followed it, named by their folders there, until WP9. A module that adds a proof of its own engine API under
     `examples/` marks it where it registers it. A game made for game makers is never marked.

   The showcase is on the list whether it has moved or not, so it passes `boundary` on today's API in
   `GAME-SPLIT` WP4 whichever of that and WP8 lands first. WP9 removes its entry in the landing that rewrites
   it, and it is held to the rule from then.
6. **The creator's kit and docs** (`CREATOR`). WP4 writes the starter, stones and the lighthouse on the SDK
   as new kit games and leaves the old ones as built. WP10 removes the old ones with `./dev starter` and
   `./dev scene`, and `thrum_app::sky` if no other module's example uses it, or keeps it and names it in the
   log if one does. A name an open item's check uses keeps working.
7. **The showcase in the games repository** (`SHOWCASE`, `GAME-SPLIT`). Built in WP9, in
   `thrum-games/v1-game` only. The exit record is `SHOWCASE`'s and gains a dated note. Nothing of the proving
   ground or the frozen qualification content changes.
8. **Models that turn and scale** (`thrum-render`: the extraction columns, the entity-row adapter, the 3D
   scene's mesh selection, and every pass that places an entity row of the 3D scene, which are `CULLING`'s,
   `RAY-TRACING`'s and the scene's other owners'; and `CONTENT-LOOP`'s cooked mesh rows in `thrum-asset-gpu`).
   Built in WP4. **The path.** An entity's `Model` is drawn as an entity row of the 3D scene and by no other
   route: its cooked mesh is in the scene's mesh arena through `CONTENT-LOOP`'s cooked mesh rows, as the
   showcase's 10,000 entities are, and its `Transform3d` is the row's placement. The SDK makes no cooked
   placement for an entity. The cooked placement (`thrum-asset-gpu`'s `MeshPlacement` record, with one matrix
   and no tick, and `COOKED-DRAW`'s and `MESH-SHADING`'s draw paths, shadows, culls and ray instances that
   read it) is used as built for the SDK's placements, which a scene stands once and nothing moves, and is not
   changed. So the starter's cooked rock, written on the SDK, turns through the rows this ruling changes, and
   WP4 is judged on that rock and not on a built-in cube. Today a row carries a position for each of the two
   ticks and the passes interpolate only that, so a model that turns in place does not move between ticks.
   The producer side: the extraction and the adapter carry each row's turn and scale at both ticks, and a
   row's mesh is chosen by name when its entity is spawned, where a slot's mesh is fixed when the scene is
   prepared today. The renderer side: the scene's vertex stage,
   for positions and normals; the shadow caster; the culling bounds for the camera and for the shadow; motion
   vectors; and the ray-traced instances where ray tracing is on, all from one interpolated placement, with
   position and scale linear and the turn by the shorter way. A row whose turn and scale are the same at both
   ticks is placed exactly as today, so every registered exact baseline stays exact, and the instance row
   keeps its size. **A texture on a row's material.** The owner decided on 26 November 2026 that a thing has
   the same model and material whether it is placed or moves, so an entity row's material takes a texture, as
   a cooked placement's does. A row with no texture is shaded exactly as today. The optional cooked row base colour is delivered first under the
   [WP9 ruling](#row-base-colour). The SDK's Model integration and remaining pass changes land under the
   shared-files rule above when no V1 work package that holds those passes is open.
9. **3D space and sound** (`SIM-3D`, `AUDIO`). The SDK uses their public interfaces as built, in WP16 to
   WP18, as it uses `SIM-2D`'s. Where one falls short, the builder writes a proposal in that module's log
   and a planner settles it here. A terrain's mesh and its collision heights are cooked from one height
   image: the heights are `SIM-3D`'s cooked form and the mesh is `CONTENT-LOOP`'s cooked mesh as built, both
   written by the SDK's cooking step in WP16 and WP17. A sound's cooked form is `AUDIO`'s, and the asset
   catalog's entry for it is the SDK's.

### Interfaces (track 7)

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **The `thrum` crate**: what a game is written against. With its default features off, everything a game writes builds with no renderer, window, GPU, network or platform crate | `GAME-SDK` → the showcase after WP9, every game, the kit games and templates | [GAME-SDK](GAME-SDK/DESIGN.md#the-core) |
| **The game commands**: `cargo play` for the Mac, Chrome and the iPhone simulator, a picture with no screen, a recorded run, the rules check. From `GAME-SDK` WP23 they are the commands of one installed tool, `thrum`, with `thrum new` ([track 8](#interfaces-track-8)) | `GAME-SDK` → every game | [GAME-SDK](GAME-SDK/DESIGN.md#14-running-a-game-documentation-and-templates) |
| **The SDK guides and the one-file reference** | `GAME-SDK` → game makers and their agents | [GAME-SDK](GAME-SDK/DESIGN.md#14-running-a-game-documentation-and-templates) |
| The game contract, the typed controls, the interface tree, the session, sprite rows, cooked rows, the rules profile | Their owners → `GAME-SDK`, which is now the consumer a game was | As their rows above define them, including [sprite appearance in RENDER-2D WP7](RENDER-2D/DESIGN.md#3-sprite-rows) |
| **3D collision queries**: an index of spheres, capsules and cuboids on layers that answers overlaps, rays and swept shapes, nearest first or earliest contact first; fixed collision built from triangle meshes, a heightfield and boxes, which answers the same and the height of the ground; and a kinematic move against both that slides, climbs a step, holds to a slope and reports each contact with its normal, where the mover stood and the motion it had left. In the rules profile's numbers, equal on the Mac, in Chrome and on the iPhone simulator. No rigid bodies here: [the physics step in 3D](#interfaces-track-15) is `DYNAMICS-3D`'s | `SIM-3D` → `GAME-SDK`, and `DYNAMICS-3D` from 20 December 2026 | [What the SDK asks](GAME-SDK/DESIGN.md#interfaces), until `SIM-3D`'s design defines it |
| **Sound output**: sounds and music cooked from `.wav` and `.ogg` sources; a mix on each target that plays a sound as a voice with a volume, a pitch and a place, loops one, streams music and cross-fades it, and bounds the voices of one sound; three volumes; and the mix rendered to a buffer with no device | `AUDIO` → `GAME-SDK` | [What the SDK asks](GAME-SDK/DESIGN.md#interfaces), until `AUDIO`'s design defines it |

### Module planning input (track 7)

Planned on 25 November 2026, rewritten on 26 November 2026 and revised on 27 November 2026 so its core shape
can be locked: [design](GAME-SDK/DESIGN.md), [plan](GAME-SDK/PLAN.md). The owner approved it on 27 November
2026. Nineteen work packages, the first three with items. The owner agreed on 26 November
to an industry review's ten recommendations and four decisions, three agents then wrote whole games against the
amended design, and the owner asked for "the best possible design" with no weight on rework. The design's
decisions D1 to D4 and R1 to R10 are the owner's. Its planner settled the rest: plain-data components and rule
functions, kept apart from frame functions by type; one written order for a scene; a scene as a type; prefabs,
phases and action maps; portable numbers in rules and floats on the screen; and one package whose `rules`
module is checked. The owner's first-release scope of 25 November stands ("Planner's default"), with one
change: on 27 November the owner asked to "bring multiplayer back into scope" and to "lock in the shape of the
SDK, not design every feature", so multiplayer is in the first release for 3D games as well as 2D, proved
with no window in WP5 and on screen in the new WP14, and the design states its core once and gives every
feature it does not build an entry in [an extension map](GAME-SDK/DESIGN.md#the-extension-map). The owner
answered its scope questions on 27 November 2026 with the planner's recommendation on each
([decision 44](#owner-decisions)), and a fourth round of games added to the core without reshaping it
([what round 4 found](GAME-SDK/DESIGN.md#what-round-4-found)). Three findings bind later planners: what a rule
did is what the next rule sees, which rests on ruling 2's barrier; a game's rules live in its `rules` module,
which is built on its own to be checked; and a work package's surface arrives with its reference
documentation, because WP1's guard holds every later one to an example on each public item.

**`SIM-3D`**, to be planned. The owner's answer: 3D collision queries and a kinematic character move, with no
rigid bodies. Its consumer's needs are [the SDK's 3D space](GAME-SDK/DESIGN.md#3d-space-and-a-kinematic-character)
and [the interface it asks for](GAME-SDK/DESIGN.md#interfaces). It follows `SIM-2D`'s shape: the rules
profile's numbers, one result on the three targets proved by conformance vectors and a digest, CPU tests on
small worlds, and the cost of a query and a move recorded beside `SIM-2D`'s as a tripwire. Its planner
chooses the index and the tests from the field's current practice. `GAME-SDK`'s planner names the work
package that delivers the move in WP16's `depends_on` when it gives WP16 its items.

**`AUDIO`**, initial scope before [track 15](#where-each-candidate-goes-track-15). The owner's answer: audio in its small form. Its consumer's needs are
[the SDK's audio](GAME-SDK/DESIGN.md#audio) and [the interface it asks for](GAME-SDK/DESIGN.md#interfaces):
one-shot sounds with a voice limit, looped sounds with a place, streamed music with a cross-fade and three
volumes, with no effects and no mixing graph. Its planner chooses how each target's device is reached and
which crates decode and play, and registers them. No agent can hear, so its items are proved on the mix
rendered to a buffer, and how it sounds is judged by the owner in `GAME-SDK` WP19.

**Skeletal animation** stays out of the first release by the owner's answer, and is the first engine module
planned after it. It has no row yet.

## Track 8: what the first outside game asked for

Added 2 December 2026. The swarm-survival game is built in its own repository, as an outside user of the game
SDK (the vision and scope document, 1 December 2026). Its session read the engine at `6231b5423` and sent back
nine requirements, R1 to R9, in its `ENGINE-FEEDBACK.md` at its commit `78d7bf6`. The owner, 2 December 2026,
as that session relayed it: "when we miss something we'd expect a mature trend leading game engine to provide
then we give that as a requirement to thrum to support. We're going to build out and harden thrum through
this work. It's a dog fooding exercise." And: "We want thrum to have an amazing developer experience for
people building games. how should thrum be packaged for them in 2026 if we look towards trend modern leading
game engines as examples." And, of co-op: "let's get this hosted". Later that day, as the same session
relayed it: "Let's just do local only for now. Make your best swarm survival game. Send any SDK work to thrum
delivery lead and ask it to priorise it as you're working on the next milestone which is a working game."
So `GAME-SDK` serves a game played alone first ([decision 51](#owner-decisions)).

[GAME-SDK's design](GAME-SDK/DESIGN.md#what-the-first-outside-game-asked-for) carries the nine in the game's
words. This section says which module answers each, what is new between modules, and the order.

### Where each requirement goes

A module that already owns a thing answers for it. One module is new.

| | The requirement | Answered by |
|---|---|---|
| R1 | One `thrum` crate on crates.io with versions and features, with multiplayer, menus and sound through it | `GAME-SDK`: WP24 makes the crate ready to publish, and WP6, WP5 and WP18 are the menus, the match and the sound it already planned. Publishing is [the owner's](#owner-decisions) |
| R2 | One command-line tool: new, run, export, serve and check, with cooking and hot reload | `GAME-SDK`, which owns the game commands: WP23, WP27 and WP30, with `thrum serve` in WP5 |
| R3 | User documentation that stands on its own | `GAME-SDK`, which owns the guides: a chapter with each work package from WP23, then WP25 and WP8 |
| R4 | Multiplayer a game turns on, with the Mac, Chrome and the simulator in one match, invite codes and rejoining | `GAME-SDK` WP5, WP7 and WP26, over `SESSION` and `TRANSPORT` as built, and `MATCH-HOSTING` for the code |
| R5 | An inspector, a profiler, live settings and network conditions inside a running game | `GAME-SDK` WP28 and WP29 for a game played alone, over `CREATOR`'s profiler rows, and WP31 in a match, over `TRANSPORT`'s conditioner |
| R6 | Hosting: a headless host, a lobby that hands out invite codes, certificates for WebTransport | **`MATCH-HOSTING`, new**, with `thrum serve` and the Linux export in `GAME-SDK` WP5 and WP27 |
| R7 | `llms.txt`, and MCP into a running game | `GAME-SDK` WP25 and WP32 |
| R8 | A gamepad and a touch stick | `GAME-SDK` WP15 and WP7, both in its approved design |
| R9 | Adaptive music, and sounds cooked and reloaded | `AUDIO` WP5 for music in layers, and `GAME-SDK` WP18 |

### Why one new module

`TRANSPORT` moves bytes and made the join ticket, `SESSION` runs a match and can host one with no window, and
`GAME-SDK` gives a game its lobby and its commands. None owns a program that outlives a match: one that takes
a request, starts a host and tells a friend's game where it is. `TRANSPORT`'s plan names the gap: "A short
code a player could type needs a directory service, which is not built." So the match service, its recipe
for a rented machine and the proof of a host on Linux are [MATCH-HOSTING](MATCH-HOSTING/DESIGN.md), row 41.
Everything else in R1 to R9 has an owner already and is planned there. The tool is a crate of its own and
could be a module of its own; it stays `GAME-SDK`'s because that module owns the game commands, and
[decision 52](#owner-decisions) says what that costs.

### Modules and what each owns (track 8)

| Module | Owns (state and code) | Expected code home |
|---|---|---|
| `MATCH-HOSTING` | The match service: which matches are running, each one's invite code, ticket and host process, and the bounds on what a stranger can ask. The launcher that starts a host, the contract a host keeps with it, the operator's package and the recipe that runs both on a Linux machine from it, and the operator's guide. It holds no match state and no seat count: a match and its seats stay `SESSION`'s and the game's, inside its host | A new crate with a binary, registered when its first work package lands; the recipe's files; `docs/MATCH-HOSTING.md` |
| `GAME-SDK`, added | The tool, `thrum` (including `thrum trace`), as an installed program with its templates; the published form of `thrum` and of the crates it is built from, their versions and changelog; the book and its site; the dev link, the tools page, the MCP server, the warm change-and-see reload loop across windowed and windowless (`thrum mcp`) runs (code, WGSL shader hooks, dynamic `dev` content and `CONTENT-LOOP` cooked assets), and replay input tracing; the game's side of hosted play (`CONTENT-LOOP` keeps cooked assets, watcher and `DevServer`; `CREATOR` keeps `thrum-controls`; `COOKED-DRAW` keeps 3D `MaterialReload`; `GATE-TIME` keeps merge and main test tiers) | `tools/thrum-cli`; `docs/sdk/`; additions in `crates/thrum` |
| `AUDIO`, added | Music in layers and a replaced track, in the mix, the cooked form and the cook | `thrum-audio`, `thrum-audio-format` and the cooker's music arm |

### Off the V1 path (track 8)

No work package on the road to the exit waits on any of this. A `MATCH-HOSTING` work package, `AUDIO` WP5 and
every `GAME-SDK` work package take a builder only when no V1 work package is waiting for one, as track 7's do.
`GAME-SDK` WP24 gates code in `thrum-render` that `APPLE-PRESENTATION` owns, under ruling 10, and changes no
path the engine's own workspace takes.

| Work package | Waits for | Because |
|---|---|---|
| `GAME-SDK` WP23, WP24 | Its own WP3 | The tool is WP3's commands, made a program a game outside the checkout can run |
| `GAME-SDK` WP26 | Its own WP5 and WP7, and `MATCH-HOSTING:WP1` | A code is resolved by the match service, and the mixed match includes the simulator |
| `GAME-SDK` WP27 | Its own WP7, WP18 and WP26, and `MATCH-HOSTING:WP2` | The Linux host runs under the recipe |
| `GAME-SDK` WP18 | `AUDIO:WP4`, Done, and `AUDIO:WP5` | Music in layers is the mix's |
| `GAME-SDK` WP28, WP29 | Its own WP23, and WP6 for WP29 | The dev link is the game's connection to the tool that started it, and the page's proof tunes the `top-down` template's crowd. A game played alone needs no match |
| `GAME-SDK` WP32 | Its own WP29 | `thrum mcp` is a second client of the dev link. The inspector the game's milestone needs waits for nothing that only an agent's connection uses |
| `GAME-SDK` WP31, WP30, WP90, WP93 | Its own WP5, with WP29 and WP32 for WP31, WP7 and WP28 for WP30, and WP30, WP32 and WP45 for WP90 and WP93 | Network conditions need a match; reload hands on the world image a joining machine is sent, WP90 carries the warm change-and-see loop into windowless and windowed `thrum mcp` and `thrum run`, and WP93 holds the attended foreground Mac window sitting |
| `GAME-SDK` WP91, WP92 | Its own WP13, WP28 and WP32 (all Done) | Input tracing replays a D1 recording to `T - 1`, instruments tick `T` through the UI router, rule barriers and `dev_read`, and serves `thrum trace` and `thrum mcp`'s `trace_input` with optional T2 submitted pixel diffs |
| `MATCH-HOSTING` WP1, WP2 | `SESSION:WP7` and `TRANSPORT:WP2`, both Done | They use the engine's proof host, so they start now, beside `GAME-SDK` |
| `MATCH-HOSTING` WP3 | `GAME-SDK`'s WP26 and WP27 | An SDK game's exported host and website |
| `MATCH-HOSTING` WP4 | The owner | A rented machine, a name and payment |
| `AUDIO` WP5 | Nothing | It extends what `AUDIO` built |

The 2 December order put the 3D work packages after the 2D and online ones. [Track 9](#track-9-the-engine-for-the-racer) moves the 3D foundations ahead of the held invite-service work. WP4 keeps its
items, but for WP4.2, which is now WP28.1, and is parked: it waits for `RAY-TRACING:WP6` and `MESH-SHADING:WP3`, which have not started, and a
module's work packages run in order, so unparked it would hold everything the game needs.

### What the game can use, in order

The game pins a revision of the engine and moves the pin forward. Each row is a point where it can. The
first three rows are what its next milestone needs, a working game for one player on the Mac and in Chrome.

| When this is Done | The game can |
|---|---|
| `GAME-SDK` WP23 | Install `thrum`, make a game from a template in its own repository, cook its sheets, and run and check it on the Mac and in Chrome |
| `GAME-SDK` WP6 | Show its status display, its menus and its upgrade cards through `thrum`, starting from the `top-down` template |
| `GAME-SDK` WP28, then WP29 | Be tuned from the tools page beside it, with its entities in a table that sorts by a value, its profile and its settings |
| `GAME-SDK` WP32 | Be inspected and driven by an agent through `thrum mcp`, with pictures of it |
| `GAME-SDK` WP24 | Name `thrum` by one line with a version and features, with no `[patch]` of its own to keep |
| `GAME-SDK` WP13 | Save a run, keep each player's progress and replay a recorded run |
| `GAME-SDK` WP5, then WP7 | Play co-op on one network, hosted with or without a window, then with the simulator and a touch stick |
| `GAME-SDK` WP31 | Set a match's network conditions from its tools, on any machine in the match |
| `GAME-SDK` WP15 | Be played with a pad |
| `AUDIO` WP5 and `GAME-SDK` WP18 | Play sounds and layered music that follows the fight |
| `MATCH-HOSTING` WP1 and `GAME-SDK` WP26 | Play co-op by invite code, with the three targets in one match and a seat kept through a drop |
| `GAME-SDK` WP27, `MATCH-HOSTING` WP2 and WP3 | Export its app, its website and its Linux host, and run them under the recipe. `MATCH-HOSTING` WP4, the owner's, puts it on the internet |
| `GAME-SDK` WP25 | Read one book, and point its agents at `llms.txt` |
| `GAME-SDK` WP30 | Be reloaded with its world kept in unattended Mac and Chrome runs |
| `GAME-SDK` WP90 | Edit Rust game code, WGSL shader hooks, `.ron` scenes and content or cooked assets and see the result in seconds on a warm cache, in `thrum run` or in windowless and windowed `thrum mcp`, on the Mac and in Chrome |
| `GAME-SDK` WP91, then WP92 | Trace where a key press, pad input, pointer click or touch went at a chosen tick of a saved or live replay through `thrum trace` and `thrum mcp`'s `trace_input`, across UI routing, rules and world diffs, and semantic or T2 pixel diffs |
| `GAME-SDK` WP93 | Verify foreground Mac OS-window and controls-panel focus across a live code reload in an attended sitting |

### Seam rulings for track 8

They continue [track 7's](#seam-rulings-for-game-sdk), so a ruling's number names one ruling. Each change is
built by the named work package inside state another module owns, on what that module has landed. No item,
test assertion or retained reference of the owning module changes, and every registered exact baseline stays
exact. Once built, each belongs to its owner.

10. **The pinned backend as an opt-in** (`thrum-render`'s capability code and the copies of two wgpu crates
    under `vendor/`, which are `APPLE-PRESENTATION`'s). Built in `GAME-SDK` WP24. Gating only. With the
    pinned backend, which is the engine's own workspace and any game that carries the feature and the two
    patch lines, the engine compiles the code it compiles today and selects the paths it selects today, and
    the pin check passes. Without it the Mac build compiles against the released crates and the capability
    registry leaves out the two paths that need a patched call: a cooked Metal library through passthrough,
    and the pipeline archive. No patch file changes. Sending the patches upstream stays the owner's.
11. **Published manifests** (`REPO-RULES`' `scripts/repo_check.py` and `.config/architecture.toml`; the
    workspace's manifests). Built in `GAME-SDK` WP24. An outside dependency of a published crate is written
    as a range whose floor is the version the lockfile holds, and the registry keeps the exact version the
    engine is tested with, so the rule "each outside dependency at an exact version" becomes a rule about the
    lockfile for those crates. The wgpu crates stay exact, listed with their reason. Each published crate
    gains what Cargo asks of a package, and `publish` stays off. `boundary`'s rule that a game names no
    engine crate but `thrum` reads the package's name from its one setting.
12. **The tool takes over the game commands** (`tools/xtask`'s `play`, `scripts/play_game.py` and `./dev`,
    which ruling 3 gave them to; `thrum-cook`, the watcher and the dev server, which are `CONTENT-LOOP`'s;
    `T2-CAPTURE`'s offscreen capture). Built in `GAME-SDK` WP23. A new crate holds the tool and links the
    cooker. It uses the watcher, the dev server and the capture as built. `cargo play` and `./dev` run the
    same code, and the script goes when nothing runs it. The tool is authoring, so no shipping package links
    it. `./dev new` is not built. `./dev starter` and `./dev scene` are untouched until WP10.
13. **The link and the proof host** (`TRANSPORT`'s `thrum-transport`; `SESSION`'s proof host in
    `examples/match-proof`). Additions only. In `MATCH-HOSTING` WP1: a ticket re-addressed to the address
    players reach, with its hash kept and in the exact text form a host prints; one more way to start the
    proof host, which keeps [the launch contract](MATCH-HOSTING/DESIGN.md#2-the-launch-contract) whole: it
    binds the address and port it is given, starts its match with no control file, ends itself when it has
    stood empty or run for the times it is given, and ends its match with `SESSION`'s stopped reason when
    its standard input closes, dropping a row it can no longer write; and a way for the proof's Chrome page to take an invite code and a match
    service's address from its own address and resolve the code itself. The ways the proof host and its
    page are started today, and what they print, do not change. In `GAME-SDK` WP31: the conditioner put round a real
    link, behaving as the conditioned in-memory link does, compiled only into a game built with the SDK's
    `dev` feature. The wire, the ticket's form, what a client checks and A0's profile do not change.
14. **The clipboard in Chrome** (`GAME-UI`'s clipboard request and the browser shell). Built in `GAME-SDK`
    WP26. `GAME-UI` put a string on the clipboard on the Mac, "the only target that hosts". With a match
    service a page hosts too, so the same request is answered in Chrome, from the press that asks for it.
    The interface tree does not change.
15. **The other modules' guides** (`docs/SESSION.md`, `docs/TRANSPORT.md`, `docs/GAME-INTERFACE.md`,
    `docs/SOUND.md`, `docs/SPRITE-SCENES.md`, `docs/SPRITE-SHEETS.md`, `docs/SIM2D-RULES.md`,
    `docs/SIM3D.md`, and the README's path for a game maker). `GAME-SDK` WP23 for the two sprite guides and a
    line in the README that sends a game maker to the book, WP6 for the interface guide, and WP25 for the
    rest, with the README's path going to the book alone: one opening paragraph in each, which says the page describes the engine beneath the SDK and
    sends a game maker to the book. The rest of each page stays its owner's.
16. **The rules profile on Linux** (`SIM-2D`'s and `SIM-3D`'s conformance scripts and retained values).
    `MATCH-HOSTING` WP2 runs them in a Linux container. One addition: both scripts take a fourth target
    name, `linux-host`, which builds and runs the native runner where the script runs, as the Mac's name
    does, and labels its record with that name and the platform and architecture it ran on. No retained
    value, comparison or other target's path changes. What is compared is what is retained: every fold and
    checkpoint, the vectors and the walk. A difference is a fault in the profile: the builder writes it in
    `SIM-2D`'s log and a planner settles it here.
17. **The iPhone shell in a project** (`GAME-UI`'s one shell). `GAME-SDK` WP27 writes an Xcode project
    around the shell as built, and changes nothing of it.
18. **A reload inside the Mac's process** (the frame runtime in `thrum-render`, which is `HOST`'s and the
    platform modules'; `thrum-controls` and its AppKit panel, which are `CREATOR`'s; the Mac shell and
    offscreen host in `thrum-app`). Built in `GAME-SDK` WP30 and extended to `thrum_app::offscreen::Offscreen`
    for windowless `thrum mcp` sessions in `GAME-SDK` WP90, with WP30's attended foreground OS-window sitting
    split to `GAME-SDK` WP93. Two additions, and a third thing only where a builder finds the shell must pass
    one of them through. The frame host takes a scene prepared whole on the device it already has, between two
    frames, in place of the scene it was drawing, by the path it takes a scene prepared for a replacement
    device; the device, and in a windowed run the surface and the window, are not made again
    ([GAME-SDK](GAME-SDK/DESIGN.md#code-that-reloads)). And the controls model takes a new set of
    declarations in place of the one it has, whole, with the AppKit panel building its controls again
    inside the panel it has ([CREATOR](CREATOR/DESIGN.md#declarations-replaced-whole)). A host that is
    never handed a second scene, and an app that never replaces its declarations, behave as today. Under
    [track 7's shared-files rule](#off-the-v1-path-track-7) the frame runtime's part lands when no V1 work
    package that holds it is open.
19. **A 2D shader hook and an interface routing witness** (`RENDER-2D`'s `SpritePass` in
    `crates/thrum-render/src/sprite`; `GAME-UI`'s `Router` in `crates/thrum-ui/src/input.rs`, both Done with
    no open work packages). Additions only. In `GAME-SDK` WP90: an optional WGSL fragment hook (`shade_sprite`)
    on `SpritePass`, validated with `naga` (`file:line:column` diagnostics) and prepared and promoted at a frame
    boundary on the kept device; a scene without a shader hook compiles the byte-identical built-in WGSL with
    zero runtime cost ([GAME-SDK](GAME-SDK/DESIGN.md#an-agents-change-and-see-loop-wp90-with-wp30-and-wp93)).
    In `GAME-SDK` WP91: a read-only routing disposition witness on `Router` reporting which node and bounds
    consumed, activated, cancelled or suppressed an event (`disabled_control`, `disarmed_scope`,
    `exclusive_scope`, `slid_off_control`, `suspended_contact` or `passed_to_game`), with zero change to normal
    routing or layout ([GAME-SDK](GAME-SDK/DESIGN.md#tracing-one-input-through-a-replay-wp91-and-wp92)).
20. **Where each timed pass lies in the timed span** (`thrum-render`'s timing files, which are `APPLE-TILE`'s
    and `APPLE-PRESENTATION`'s, with no work package in progress that holds them; [the frame timing
    feed](#interfaces), which the frame runtime provides). Built in `GAME-SDK` WP85. An addition only. WP85
    found that on Metal a pass's two timestamps are the start of its vertex work and the end of its fragment
    work, so neighbouring passes overlap: the three passes of a 2D frame add to 2.2 to 2.5 times the timed
    span on the M3 Max, and a duration alone cannot say where a pass lies. The feed gives each timed pass
    its begin and its end as offsets from the start of the timed span, from the two counters its duration is
    already taken from when the batch is collected, so end less begin is the duration. An offset that falls
    outside the span is given as measured. A frame gains no query, resolve, readback, wait or allocation,
    nothing is gathered while the timing-demand switch is off, and a refused batch publishes what it
    publishes today. Durations, names, categories, the span, and the not-run, unmeasured and cleared lists
    read as built, so the profiler, the frames reports, qualification and capture change nothing
    ([GAME-SDK](GAME-SDK/DESIGN.md#what-a-frame-cost-wp85)). The system owner of a pass, which `GAME-SDK`
    WP96 also waits for, is not part of this ruling.
21. **A fill that reaches the whole output** (`GAME-UI`'s interface tree in `crates/thrum-ui`, Done with no
    open work package). Built in `GAME-SDK` WP101, and only if the tree as built cannot do it. An addition:
    a fill may cover the output's whole extent, the safe-area margins and the bars beside a camera's exact
    rectangle included, and may be painted before or after every other node of the frame's tree. It takes no
    event, so routing and focus are as they were, and a tree with no such fill lays out and paints as today
    ([GAME-SDK](GAME-SDK/DESIGN.md#a-fill-over-the-whole-screen-wp101)).

### Interfaces (track 8)

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **The match service's requests**: create, resolve and health, with their refusals | `MATCH-HOSTING` → `GAME-SDK`'s lobby | [MATCH-HOSTING](MATCH-HOSTING/DESIGN.md#1-the-match-service) |
| **The launch contract**: the address a host binds and the times it is given, what it reports, when it ends itself, how it is stopped, and that it shares no save with another host | `MATCH-HOSTING` → `GAME-SDK`'s `thrum serve` and `thrum export --server`; `SESSION`'s proof host | [MATCH-HOSTING](MATCH-HOSTING/DESIGN.md#2-the-launch-contract) |
| **The operator's package**: the folder a recipe runs from, with the place a game's exported host takes | `MATCH-HOSTING` → `GAME-SDK`'s `thrum export --server` | [MATCH-HOSTING](MATCH-HOSTING/DESIGN.md#6-the-recipe-the-operators-package-and-a-host-on-linux) |
| **Music in layers and a replaced track** | `AUDIO` → `GAME-SDK` | [AUDIO](AUDIO/DESIGN.md#13-music-in-layers) |
| **The tool**, `thrum` (including `thrum trace`), which is the game commands of track 7 as one installed program | `GAME-SDK` → every game and agent | [GAME-SDK](GAME-SDK/DESIGN.md#the-tool) |
| **The dev link's messages** (including `reload`, `reload_shader`, `reload_content` and `trace_input`) | `GAME-SDK` → its tools page, `thrum mcp`, a maker's own tools | [GAME-SDK](GAME-SDK/DESIGN.md#the-dev-link) |
| **A re-addressed ticket**, and **the conditioner round a real link** | `TRANSPORT`, built under ruling 13 → `MATCH-HOSTING`, `GAME-SDK` | [MATCH-HOSTING](MATCH-HOSTING/DESIGN.md#4-a-ticket-for-the-address-players-reach), [GAME-SDK](GAME-SDK/DESIGN.md#the-dev-link) |

### Module planning input (track 8)

**MATCH-HOSTING update, 6 December.** The owner chose Google Cloud and parked only the hosted edge.
This decision supersedes the earlier provider question in decision 47 and the module-wide hold noted in
the forest plan. After WP2, WP6 proves the operator’s HTTPS proxy locally and WP7 exercises regional
allocation and service restart against a local Google Cloud stand-in. WP3 stays local behind GAME-SDK
WP26 and WP27. WP4 (the public machine) and WP5 (live regional allocation) each require the owner to
unpark setup, rental or deployment on Google Cloud and any spending. [Current build order](MATCH-HOSTING/PLAN.md#local-work-and-the-hosted-edge)

`MATCH-HOSTING` WP3 is planned when `GAME-SDK` WP26 and WP27 have their items: it is one SDK game, exported,
run end to end under the recipe. WP4 is planned from the owner's choice of a provider, and is theirs to run.
It opens with the conformance runs of ruling 16 on the rented machine's architecture, which WP2 proves only
for the containers this Mac runs.
WP5, a launcher for a provider's machines near the players, follows that choice. `GAME-SDK`'s planner gives
WP13 its items next, while WP23 and WP24 are built, so the module does not wait for planning after WP6.

## The forest valley showcase

On 5 December the owner put a misty mountain forest at sunset ahead of the racer. The viewer controls weather, hour and time-lapse beside a small river with moving animals. The test is the whole scene in the running engine at display refresh on native Mac and hardware Chrome. The V1 exit still closes on its own route in SHOWCASE WP8. [Owner’s words and asset inventory](../design/NEXT-GOAL-FOREST-SHOWCASE.md).

### What is already available

| Owner | Forest contribution |
|---|---|
| ATMOSPHERE | Complete through WP22. Supplies the single Sun, light, haze, aerial perspective, local medium integration, night and stars. |
| CLOUDS | WP9, WP14–WP16 already supply controllable sky, ground mist and cooling. WP27 qualifies the sunset cloud form. WP22 separately investigates shafts under broken cloud. Use its field and the existing joint air integration for the forest. |
| SEA, WATERS and SCENE-VIEWS | SEA supplies wave forcing. WATERS WP8, WP9 and WP14 supply water optics, sloping channel surface and reflected scenery. SCENE-VIEWS supplies the reflected view. |
| RIVERS and PUDDLES | RIVERS WP4–WP5 supply a solved stream with pools and riffles. PUDDLES WP4–WP6 provide exposed rain rings, material wetness and puddles in the valley. The new scene uses these delivered slices. The waterfall and ocean qualification keep their own queues. |
| CREATOR, SHOWCASE and GAME-SPLIT | CREATOR WP6 binds the viewer’s controls. SHOWCASE owns the scene, composition, whole-look verdict and cadence qualification. After GAME-SPLIT WP4 the forest joins the external showcase through public APIs. Engine milestones use selections in the proving ground. |
| CONTENT-LOOP, COOKED-DRAW, CULLING and SIM-3D | Existing cook, residency, visibility and ground query paths support the fixed valley. FAUNA extends the cook and draw for skins. VEGETATION extends instancing and level selection. TERRAIN supplies one land surface. |
| EFFECT-GRAPH, APPLE-PRESENTATION, HOST and T2-CAPTURE | Existing graph, target recipes, reconstruction, controls host and engine capture are the basis for both targets. The full-screen native foundation is APPLE-PRESENTATION WP17. |

### Near rock on the bare terrain walk

[CONTENT-LOOP WP11](CONTENT-LOOP/DESIGN.md#placement-detail-normals-wp11) resolves the optional normal texture with the cooked placement through C05. It runs before WP10, which waits for the finished forest. [COOKED-DRAW WP2](COOKED-DRAW/DESIGN.md#wp2-shading-normals-on-cooked-rock) consumes that binding and delivers a relightable, authored cliff witness on Mac and Chrome. Its builder owns the narrow change to the composed forward surface in `thrum-render` and the cooked material in `thrum-asset-gpu`. The scene still owns C08 lighting and geometric shadow positioning. TERRAIN WP1 selects the material for its bare valley and proves the full walk against the same fine ground used by SIM-3D. Neither prerequisite needs the unmerged terrain implementation.

### New responsibilities and handoffs

| Owner | Produces | Consumers |
|---|---|---|
| [ENVIRONMENT](ENVIRONMENT/DESIGN.md) | One authored weather and day state in the world, advanced from F1 once per tick. Contains the existing cloud-model state, phase and rain input. Edits have an effective tick. | CREATOR submits edits and reads back the result. ATMOSPHERE and lighting take the solar phase and haze, CLOUDS reads weather and produces shadow and mist, WATERS and VEGETATION take wind, PUDDLES takes interval rain and resolves its exposure, FAUNA takes activity cues. Each provider owns its response. |
| [TERRAIN](TERRAIN/DESIGN.md) | Pinned heights, bed, material classes, planting masks, tiled mesh, rock, litter and soil cover | SIM-3D ground contact, CLOUDS surface support, RIVERS survey, PUDDLES drainage, VEGETATION instance placement, FAUNA footing |
| [VEGETATION](VEGETATION/DESIGN.md) | Stable planted instances, living ground cover, view-selected tree geometry and impostors, wind deformation and matching shadows | Main and reflected scene views, terrain composition and SHOWCASE |
| [FAUNA](FAUNA/DESIGN.md) | The forest's wildlife: which animals, what they do through the day, the herd's and flock's make-up, and where the drinking spots, perches and cover are. WP1's cooked skins, clips and skinned draw are ANIMATION's from its WP1 | The deer and hawk SHOWCASE WP16 shows. Nothing another module builds on |
| [FOREST-ASSETS](FOREST-ASSETS/DESIGN.md) | Reviewed, licensed family deliveries from the existing library, Tripo v3 and headless Blender, pinned by content. The library holds editable masters and bulk assets. | Runtime packages staged through CONTENT-LOOP for TERRAIN, VEGETATION, FAUNA and the external showcase |

C02 governs the committed day and weather phases that presentation reads. C05 governs delivery of the pinned forest assets, C07 view histories, C08 source light, C09 the wind, rain and surface exchange and C12 the device proof. A provider needing a different invariant returns the proposed change, affected producers and consumers and recommendation to the lead for a **decides: human** ruling before dependent work.

### Build order and what the owner can see

**22 December 2026 update.** [The first release](#the-first-release) publishes River Bend at a steady 60 frames a second. It does not accept the forest
milestone, which asks for display refresh. SHOWCASE WP12 to WP16, TERRAIN WP3, VEGETATION WP4 and FOREST-ASSETS WP7 and WP8 are dropped: read
them below as history. FOREST-ASSETS WP6 and FAUNA WP3 are reopened.

**13 December 2026 update.** [External forest acceptance](SHOWCASE/DESIGN.md#accepting-the-external-forest)
supersedes step 3 and the river-bend handoff below. SHOWCASE WP15 to WP17 stay parked. Track 9 retains its
WP17 dependencies until the lead records the external milestone pass and arranges the
[eight dependency changes](SHOWCASE/PLAN.md#releasing-the-racer).

1. **Start in parallel after each independent design review.** ENVIRONMENT WP1 runs a controllable day. TERRAIN WP1 finishes its walk from bank to ridge after COOKED-DRAW WP2. VEGETATION WP1 runs a wind-swept stand. FAUNA WP1 draws two independent moving poses. Each uses a small fixture on an existing public/proving-ground path. Share only the named seams. Each builder owns its selection and family-specific cook/draw work. FOREST-ASSETS WP4 supplies the close spruce and WP5 the revised shoulder fir for VEGETATION WP1. VEGETATION WP3 can land the stand checker repairs while WP5 builds the fir.
2. **Bring the pieces together while V1 closes.** After the bank kit, TERRAIN WP2 shows the dressed river. ENVIRONMENT WP2 brings rain and CREATOR WP6 exposes the controls. FOREST-ASSETS WP2 supplies replacement crowns, then WP3 delivers a deer and bird using FAUNA WP1. VEGETATION WP2 shows the full canopy along the moving route. FAUNA WP2 shows life at the bank and in the sky. Each package includes a running inspection on both targets and an asynchronous owner digest. Work batches and asset pins are in [the asset plan](FOREST-ASSETS/DESIGN.md).
3. **Deliver locally after V1.** SHOWCASE WP15 integrates the river and forest in the external showcase. WP16 integrates wildlife, the accepted sunset and viewer controls. WP17 closes on whole-look review and the named full-screen display-refresh sitting on both targets. The reviewer can reject a scene that passes every component inspection. Only WP17 releases the racer-specific packages. The [showcase design](SHOWCASE/DESIGN.md#the-forest-valley-after-the-v1-exit-wp15-to-wp17) defines the route and proof.

### From the first builds to the running forest

| When | Work a builder can take | Handoff |
|---|---|---|
| Before the five forest designs clear review | CLOUDS WP29 measures the repaired fair sky at gameplay cost. WATERS WP33 checks held-time water stability. | PUDDLES WP7 follows WATERS WP33. The valley uses RIVERS WP5's delivered riffle and pool while the separate waterfall work is blocked. |
| As each new design clears review | ENVIRONMENT, VEGETATION and FAUNA start on their WP1 prerequisites. TERRAIN resumes WP1 after the cooked rock material. FOREST-ASSETS stages the WP4 walking crowns first, then the WP1 CC0 bank kit. | Inspect the first scenes on both targets. WP5 revises the walking fir before the pair goes to VEGETATION WP1, the bank kit to TERRAIN WP2, the full plant family to VEGETATION WP2 and the rigged animals to FAUNA WP2. |
| At the forest river bend | SHOWCASE WP15 establishes the sightline. WP16 replays one sequence of viewer edits on native Mac and Chrome, using the sunset checkpoint the owner accepts in CLOUDS WP27. | Pair the visible responses with their committed inputs. WP17 takes the integrated scene into the display-refresh sitting. |

## Track 9: the engine for the racer

On 4 December 2026 the owner chose an original high-speed anti-gravity racer as Thrum's next showcase. The
[goal and defaults](../design/NEXT-GOAL-RACER-GAME.md) set the boundary. The racer is built in its own
repository against public `thrum`. That team reviews the game design before building, playtests for fun and
owns craft, parts, boosts, abilities, rivals, stages, rewards, damage tuning, courses and art. Its
`ENGINE-FEEDBACK.md` returns gaps to Thrum. Two Xbox controllers share one machine, with solo play against
AI also supported. Each racer-specific engine package below now has **SHOWCASE:WP8** and **SHOWCASE:WP17** in its own done-when record. No V1
exit package waits on any of them.

| Work after the exit | Verified starting point | What the outside game gains |
|---|---|---|
| [SPLIT-SCREEN WP1](SPLIT-SCREEN/DESIGN.md) | The scene renderer prepares one set of main targets. The secondary camera in `crates/thrum-render/src/synthetic/secondary.rs` draws opaque geometry for reflections, without C07 presentation history. | Two fully presented cameras at viewport resolution, independent culling, lighting and history, one world and one present. Cost compared with one view at equal total pixels. |
| SPLIT-SCREEN WP2 | `crates/thrum/src/game/input.rs` admits actions by seat but polls hardware into the first player. GAME-SDK WP15 plans the Mac and browser shells' bindings for the first pad on each machine. | Two physical Xbox controllers assigned to different local players, with independent actions, focus and reconnect. |
| [CONTENT-LOOP WP10](CONTENT-LOOP/DESIGN.md#terrain-and-scenery-along-a-fast-route-wp10) | The exit loads its prop layout from a fixed asset. The staging ring in `crates/thrum-asset-gpu/src/staging.rs` already bounds uploads. A hot-reloaded publication does not select terrain ahead of two moving players. | Terrain and scenery prefetched at the course's declared top speed with bounded residency, leases and safe traversal under C05. |
| [SIM-3D WP6](SIM-3D/DESIGN.md#a-guided-move-at-speed-wp6) | `fixed.rs`, `index.rs` and `movement.rs` in `crates/thrum-sim3d/src` provide fixed and moving sweeps and a kinematic move. Its path records legs travelled in a tick. The game needs an authored course to follow across ticks. | Guided movement with steering and line choice at boost, swept contacts against barriers, hazards and rivals, and reproducible impact information for the game's damage rules. |
| SPLIT-SCREEN WP3 | `crates/thrum-audio/src/handle.rs` has pitched emitters, one-shot play and one selected listener. AUDIO WP3–WP4 provide the native and Chrome outputs. GAME-SDK WP18 plans entity sounds and event playback. | Continuous pitch and gain from craft state and impacts heard once through a shared output. |
| SPLIT-SCREEN WP4–WP5 | GAME-SDK WP4, WP16 and WP17 plan 3D models, space and camera rigs. The renderer already supplies motion and depth to reconstruction, and the SDK design includes shake. | One public SDK example connects both players to moving craft, streamed ground and damage. Optional per-view blur and rig shake make speed and impacts readable. |
| SPLIT-SCREEN WP6 | APPLE-PRESENTATION WP17 owns the post-exit full-screen Mac presentation rate. T2 distinguishes submitted pictures from display timing. | One full-screen outside-SDK fixture qualifies the combined cost and lifecycle on Mac and hardware Chrome. The owner judges smoothness with the two pads. |

WP1, CONTENT-LOOP WP10 and SIM-3D WP6 can start independently after forest delivery. In SPLIT-SCREEN the remaining
packages run in order. Public input and audio depend on the existing SDK providers. The 3D client waits for
the SDK's parked WP4 and its 3D space and camera work. WP4 retains its recorded prerequisites and reopening
condition. The post-exit SDK order puts those foundations ahead of the held invite-service and export work. WP15 and WP18
retain their earlier single-player commissions. The two-player additions start only in SPLIT-SCREEN. The export's sound proof travels with the export in WP27. The racer has no network or hosting requirement. At SPLIT-SCREEN WP4 the outside team can playtest steering,
boost and damage on a dry course before it commits to handling or adds a track-specific visual feature.

**Ownership.** C02 and C03 govern one authoritative tick and its contacts. C05 separates cooked residency from
world activation. C06 and C07 already distinguish view-local resources and histories from shared world products.
C08 keeps one sky, Sun and atmosphere. C11 defines action mapping, event identity and the selected audio listener.
SPLIT-SCREEN composes these contracts in the host, renderer and public SDK. SCENE-VIEWS continues to provide a
reflection texture to a presented view. CONTENT-LOOP and SIM-3D own the reusable providers. GAME-SDK owns the
public authoring language. SPLIT-SCREEN delivers its local-play additions with that design. C12 governs device
and display evidence. The [design](SPLIT-SCREEN/DESIGN.md) records the handoffs and cost comparisons.

**Visual releases.** The owner released CLOUDS, WATERS, RIVERS and PUDDLES on 5 December for the forest. The racer can reuse them after forest delivery and qualifies the ones its tracks use on its two-camera route. MATCH-HOSTING stays held.

## Track 10: game AI

The owner's request of 9 December 2026, as the lead gave it to the planner: "decide what Thrum, as a modern and
powerful game engine, should provide for game AI, and what stays as stand-alone code in the forest valley
showcase." And: "The owner will approve the design before any build." So every work package in this track is
parked, and nothing in it is a dependency of a work package that is building.

**Dogfooded on 9 December 2026.** The owner then asked, as the lead gave it, to dogfood this plan across several
kinds of game "so the SDK base design is solid and expands cleanly, without planning every feature". Six agents
each wrote a whole game against the four designs: a wildlife game, a stealth game, a 2D colony game, an online
racer, a co-op horde game and a town-life game (reports in the main checkout under `tmp/sdk-dogfood-ai/`). All
six found the boundary below right, with confidence 6 to 7 out of 10, and each named one change to the base.
The four designs were revised from them the same day. Each design has a section, "What the six games changed"
([NAVIGATION](NAVIGATION/DESIGN.md#what-the-six-games-changed), [NPC](NPC/DESIGN.md#what-the-six-games-changed),
[ANIMATION](ANIMATION/DESIGN.md#what-the-six-games-changed), and
[the SDK's](GAME-SDK/DESIGN.md#what-the-game-ai-round-found)), that names the report finding each change
answers and the place each later feature plugs in. The track stays parked for the owner's approval.

**Replanned on 10 December 2026.** The owner, as the lead gave it: "the game-AI plan must become a modern,
intuitive and expressive SDK for 2026; replan, then another review and dogfood round." The designs were found
"sound on determinism, cost and debuggability", the six reports stand, and the lead named four gaps. Each has
an answer, recorded against its gap in the designs
([NPC](NPC/DESIGN.md#what-the-owners-four-gaps-changed),
[ANIMATION](ANIMATION/DESIGN.md#what-the-owners-four-gaps-changed),
[the SDK](GAME-SDK/DESIGN.md#what-the-owners-four-gaps-changed)):

| Gap | Answer | Built in |
|---|---|---|
| 1. Multi-step behaviour is hand-rolled | A **routine**: what a character does about its choice, as steps with a lifetime that each end as succeeded, failed, timed out or interrupted, and give back what they took. It is joined to the scored choice, its progress is plain world state, and `Why` shows it | NPC WP10, then GAME-SDK WP36 |
| 2. Too much plumbing shows | The passes' order is the engine's data. A scene writes `npc::standard()`, or its two halves, or each pass by name, and a list that breaks the order is refused at startup with what would go wrong | NPC WP10, then GAME-SDK WP35 and WP36 |
| 3. Animation is a generation behind | Motion matching is in the base for two-legged characters, on a library made from 100STYLE under CC BY 4.0, at no cost. A gesture over the gait and a reach are built. Animals keep the locomotion set, because no capture of them is free within the project's bounds | ANIMATION WP9, WP6 and WP10, then GAME-SDK WP41 |
| 4. Language-model characters are absent | No model runs in a tick. What a model says is **advice**: asked by a rule, answered on one machine, admitted as input at a tick, held by the recording and weighed by the character's own scored choice. The engine ships no model | GAME-SDK WP40 |
| The SDK should feel small | [Characters at a glance](GAME-SDK/DESIGN.md#characters-at-a-glance): five words, four more when needed, one example for each of the six game shapes | GAME-SDK WP36's chapter of the book |

NAVIGATION, FAUNA and FOREST-ASSETS were not changed. No work package that is building was touched. The new
names had not been through a dogfood round. That round ran the same day, and
[the second dogfood round](#the-second-dogfood-round) below is what it found and what was done with it.

The research, from engine documentation and studio talks read on the day, is in
[the game AI record](../design/research/GAME-AI-2026-12-09.md). Its six conclusions are the reasons below.

### The second dogfood round

**10 December 2026.** Six agents again each wrote a whole game against the four designs, with no sight of the
first round: a wildlife game, a stealth game, a 2D colony game, an online racer, a co-op horde game and a
town-life game, about 2,800 to 4,300 lines each (reports and source in the main checkout under
`tmp/sdk-dogfood-ai-2/`). **All six found the boundary right.** All six named routines, the scored choice,
spots, `Why`, advice and determinism among what they would fight to keep. Five gave the base 7 out of 10 and the
horde game 6, and five of the six would lock it once a few things were settled.

The lead's task for folding it in, with the owner's instruction: "Judge each finding on its merits for the best
system in 2026. Take what makes the base right and small; reject or defer the rest, with a sentence why. Settle
the base-type decisions now, because they are cheap now and breaking later. Keep the common case small: a
default character should still be one line."

**The common case is still one line**, `npc::standard().think(choose)`, and a default character is still
`Steering::walker(1.6)` on a prefab. Everything below is met only by the game that needs it. A finding is the
game's letter (W wildlife, S stealth, C colony, R racer, H horde, T town) and the number of the friction in its
report's section 3, and "V" is its verdict.

#### What was taken

Seven changes recur across games. Each is the one a report said would raise its confidence most, or settles what
a base type means.

| # | Decision | What a game writes | Asked by | Built in |
|---|---|---|---|---|
| 1 | **A step sets its wants through the step, and every ending gives them back**, an interruption included, for the engine's steps and a game's alike. A step may name an **exit activity** that the body does on the way out, so a lying deer gets up before it bolts | `step.steer(..)`, `step.look(..)`; `.exit_with(GET_UP, seconds(1.4))` | W1 and WV, R3, S6 | NPC WP10, GAME-SDK WP36 |
| 2 | **A body has one mover**: the engine's walk, the game, or a control function. A step that moves the body takes it and gives it back. A **crossing** is the routine a character runs at a nav link or a gate, inside the step that met it, with a default that needs no line | `Steer::by_game()`; `scene.crossing(LADDER, routine)` | HV, H3, H8, W8, S2, T9, and all six of the first round | NPC WP11, GAME-SDK WP35 and WP36 |
| 3 | **A target may be knowledge.** A choice about a percept is a **known target**: steps go to where the character last sensed it and fail as lost. A noise tells what its maker knows, and a percept may be of a place | `.about(percept)`; `Noise::..telling(percept)` | S1 and SV, S4, W9 | NPC WP12 and WP5, GAME-SDK WP36 |
| 4 | **A routine holds a carried thing as it holds a spot**, and puts it down however it ends. A character may **keep a spot** beyond the routine that claimed it, and a routine whose spot is lost fails | `Step::pick_up(..)`, `Step::put_down()`; `.kept()` | C1 and CV, H6 and HV, T4 and TV, C5, W7 | NPC WP10 and WP11, GAME-SDK WP36 |
| 5 | **An overlay**: a second, light choice beside the chosen routine that may look, gesture, reach and call, and nothing else. The look, the gesture and the reach get one writer and three levels | `.think(day).overlay(notices)` | T2 and TV, W5 | NPC WP11, GAME-SDK WP36 |
| 6 | **Pace and filter on a step, priority in avoidance, and a game's rule tied to a pass** | `.pace(Pace::RUN)`, `.with(filter)`; `Steering::..priority(2)`; `.after(Pass::Senses, wariness)` | W2, W4, S7, T9; H7; H5, S5, W3 | NPC WP2, WP10 and WP11, GAME-SDK WP35 |
| 7 | **On a course the game wants and the engine makes it safe.** The course kernel becomes a view pass before the think function and a want pass with steer, and decides nothing | `Steer::pass(e, side)`, read back as a `CourseAnswer` | R1, R2, R4 and RV | NPC WP8, GAME-SDK WP38 |

Smaller things taken with them, each a word or a sentence and no new mechanism:

- **Routines.** A routine under a name of the game's own, started with a target, on a character with or without
  a choice. An event when a routine ends. An event from a step, made by a function where it must name what was
  found. A round that repeats without end. A step that succeeds when its target is gone (C8, C10, H4, S6, S7,
  T7).
- **Spots.** A candidate about a spot, so the spot scored is the spot claimed. A find that includes held spots.
  A rule that ends one claim (C5, T6, W7).
- **Senses.** Sight that follows the look. An interval of the senses' own. Strength defined. How long a thing
  has been in view. A lifetime for a kind of percept and a rule that forgets. A noise that wakes the Dormant who
  would hear it, and an event when a character falls Dormant (S3, W11, R12, T10, H9, C7, T3).
- **Flow fields.** A change of cost keeps the field readable, and only a change of ground restarts it. A shut
  gate is an edge at a cost. A read names the wall or the gate ahead. A 3D field applies nav area costs, because
  NAVIGATION's nearest point now says its ground's area (C3, H2 and HV).
- **The SDK.** `Why` as named values and `Whys` for any character. An ask about the world, with the brief
  returned. A person in the seat holds the choice, and a dropped person's character carries on by its own mind.
  A keyed draw that holds across ticks. The 2D and flyer forms written down (S9, R10, C9, R5, R11, C6, W6).

#### What was left, and why

| Asked | By | Why not now |
|---|---|---|
| A value a routine's steps share | R3 | It can be added later without changing anything, and a component does it today. Decision 1 removed most of what it was asked for |
| A step that edits other entities | C2, H4 | A step's event and a rule keep every write to another entity in the scene's written order |
| A routine inside another option's routine | H6 | A kept spot does what it was asked for, and nesting stays at four forms |
| One step that brings two characters together | T1 | The named routine, the step's event and the ended event make it short. Named as an expansion |
| Interest that follows a view | C4 | No camera reaches the simulation. A focus entity moved by a command is the pattern |
| A sleeper that keeps its body | C7 | A noise that wakes covers the bell, and a sleeper someone must find sleeps as an activity |
| A game clock for every length of time | T8, C | Every length is committed ticks. An itinerary may now wait until a tick. A clock with a rate waits for the SDK's own time section |
| Hearing along the mesh, more sight test points, a trail of percepts | S | Each costs a path or rays for every pair. Hearing along the mesh is the first expansion a stealth game should ask for |
| A bot steered as a character under motion matching | H8 | `Intent` keeps one writer. Named as an expansion |
| Sectored fields, a field drawn on screen, a Dormant follower of a field | C3, H10, H11 | NPC WP7 waits for a game with a crowd, and each plugs in behind the read |
| A door that is one solid entity and a gate | S8 | Two lines in one rule today. Named in the SDK's solid entities |
| A craft's lean, a rider's look, two gestures at once, a step as long as its clip | R9, R8, T10, W12 | ANIMATION's named expansions. None changes the pose stack |
| A place to flee to, links found by the cook | W9, H | NAVIGATION's named expansions |
| A crowd that holds a predicted hero; a rule's local value; game speed; a test room with no model | H1, T, C, S | Not game AI. Left to the SDK's own planning |
| Eight seats; a guided move that slides along a contact | R6, R7 | SESSION's and decision 64; SIM-3D WP6's. Named to the lead, and nothing here changes either |

Each design has the same two tables for its own mechanisms, with every named expansion and the place it plugs
in: [NPC](NPC/DESIGN.md#what-the-second-round-changed),
[NAVIGATION](NAVIGATION/DESIGN.md#what-the-second-round-changed),
[ANIMATION](ANIMATION/DESIGN.md#what-the-second-round-changed) and [the
SDK](GAME-SDK/DESIGN.md#what-the-second-game-ai-round-found).

#### What changed in the plan

NPC gains two work packages: **WP11**, after WP10, for the mover, crossings, carried things and overlays, and
**WP12**, after WP5, for known targets. NPC WP2, WP5, WP6, WP7, WP8 and WP10 gain or change items. NAVIGATION
gains one item in WP7 and one in WP6. ANIMATION's items are as they were. GAME-SDK's WP35, WP36, WP38, WP39 and
WP40 gain scope as headings, and WP36 now also waits for NPC WP11 and WP12. FAUNA and FOREST-ASSETS were not
changed. Every work package of the track stays parked, no work package that is building was touched, and
decisions 71 to 74 list what is new to approve.

### The third dogfood round

**10 December 2026.** Six agents wrote the same six kinds of game a third time, with no sight of the earlier
rounds, about 2,800 to 4,300 lines each (reports and source in the main checkout under
`tmp/sdk-dogfood-ai-3/`). **All six gave the base 7 out of 10, found the boundary right and would lock the
base.** What they praised most was what the second round added: course wants, known targets, the overlay and
exit activities. What was left was mostly contracts nobody had written at the edges, which each game guessed.

The owner's words, as the lead gave them: "fold this round in, then approve the game AI base and unpark its
work." And the instruction for the fold: "Judge each finding on its merits for the best system in 2026. Take
what makes the base right and small; reject or defer the rest, with a sentence why. Keep the common case
small: a default character should still be one line."

**The common case is still one line**, `npc::standard().think(choose)`, a default character is still
`Steering::walker(1.6)` on a prefab, and the five words of
[characters at a glance](GAME-SDK/DESIGN.md#characters-at-a-glance) are the same five. No base word changed
its meaning. A finding is the game's letter (W wildlife, S stealth, C colony, R racer, H horde, T town) and the
number of the friction in its report's section 3, and "V" is its verdict.

#### What the third round took

Four things recur across games. Each writes down a contract the designs left open, or adds one word beside
those that stand.

| # | Decision | What a game writes | Asked by | Built in |
|---|---|---|---|---|
| 1 | **How a routine ends is a written contract.** Every function a step calls takes one **step view**. The ended event carries a fixed list: who, which routine, how, about what and holding what. **A despawn is an ending**, so what a dying character held or pinned is freed. A routine can say the thing is dealt with, and its steps may share one **routine value** | `RoutineEnded { who, routine, ended, step, about, place, spot, held }`; `Step::forget_target()`; `Routine::new().with::<T>()` | S2 and SV, H1, H5, T6, T9, R9, C4, W9. Five of six | NPC WP10 and WP12, GAME-SDK WP36 |
| 2 | **A door is one solid entity that is also its nav gate**, with a lock a rule changes while the game runs and a state a rule reads. Its leaf rebuilds no tile, and it may shut itself behind a walker | `.solid().gate(Gate::of(DOOR))`, `gate.lock(KEY)` | S1, C6, H3, T11, and S8 of the second round. Four of six | NAVIGATION WP7, GAME-SDK WP37 |
| 3 | **Game time.** A game runs at 2x and 3x by committing more ticks, never a longer one. A scene may have a **day clock** with a rate, and a wait may be a span of it or last until an hour of it | `Game::speeds([1, 2, 3])`; `scene.day(..)`, `.until_hour(hour(17))` | C2, T2, W4. Three of six | GAME-SDK WP44, NPC WP6 |
| 4 | **A player's character is a full body.** The engine gives a bot a **steering answer**, so it follows routes and keeps apart. One character may **hold**, carry or lead another's body, a player's included, and every ending gives it back. A rule may start a routine on a player's character | `SteerAnswer`; `Step::hold(e)`; `routines.start(survivor, REVIVE)` | H1 and HV, S7, W3. Three of six | NPC WP11, GAME-SDK WP35 and WP36 |

Taken from one game each, because each is small and makes a base mechanism whole:

- **A sense of the game's own in the sense pass** (W1 and WV): a kind, a range and one read-only test, run on
  the senses' interval in every tier. Scent on the wind is one function and no loop. NPC WP5.
- **The course group's inputs** (R2, R3, R7, R8 and RV): where the racing line comes from, a pace scale and a
  line bias on each craft that go in before the answer is made safe, the room beside each neighbour, and an
  answer that brakes for the bend ahead. The racer would lock the base once these were named. NPC WP8.
- **A spot claimed before it is gone to, and a pick-up that claims before it walks** (C1 and CV, C3): a smith
  reserves the anvil, fetches the iron and then works. NPC WP10 and WP11.

Smaller things taken with them, each a sentence and no new mechanism:

- **Routines.** Any argument of a step may come from a function asked as the step begins. A place that is an
  entity, a spot or a known target is followed. A rule's write stands under a step's, for every want. A
  second, shorter exit for an interruption. A start may be refused (R10, T9, H6, T5, H7, W5, W7, T14).
- **Tiers.** Which tiers have a mind is said: Full, Reduced and Far, and not Dormant. A wake holds for a time.
  A sleep step ends when its character wakes, and waking makes it think (T1 in part, H8, T4).
- **Flow fields and spots.** A field says its cell size and reach and names a link ahead. Spots close by tag.
  A rule marks a character to think now (H4, C11, T8, S5).
- **The SDK.** `GateKind` and `NavKey` as two things. `Events<Lapsed<B>>` with who and the brief, and an
  answer that may name only entities its brief held. A leaver's craft left to its own mind. Names for the
  guided move's places. Two startup warnings. A save that remaps entities the level rebuilt (H3, S9, T12, R4,
  R5, C7, W10, T13).

#### What the third round left, and why

| Asked | By | Why not now |
|---|---|---|
| A Dormant tier that goes on scoring and runs routines coarsely | T1 and TV, the town's top ask | The Far tier is that: a mind at a long interval on a body that follows its route, with the game's code unchanged. A town leaves Dormant out in one line and writes its day once. Dormant stays mindless so five thousand sleepers cost nothing. If NPC WP6's cost record shows Far too dear for thousands, a Far body kept out of the index is the named expansion, and no word of a game's changes |
| A pick-up that takes part of a stack | C3 | A stack and its count are the game's component, and the engine cannot split an entity it does not understand. The half that hurt, two settlers setting out for one meal, is fixed |
| Hearing along the mesh in the base | S4 | A path length for every noise and hearer, and no game on the plan is a stealth game. It is still the first expansion one should ask for |
| One step that brings two characters together | T3, W | A hold, a named routine and the ended event's fixed list make it short. Named as an expansion, for the first game with a conversation |
| A squad that shares out a noise at scoring time | S6 | A spot on the squad's own entity, scored as a candidate, is that claim today |
| One body that walks and flies | W2 | It wants a game with birds that walk. The forest's hawk perches by a spot |
| Sprite clips chosen from the activity in 2D | C5 | RENDER-2D's, and no 2D game with characters is on the plan |
| A step that lasts as long as its clip | R10, C5 | A rule's world must not depend on a drawn asset. A length kept as content is ANIMATION's named expansion |
| Light a rule can read | S3 | It would make a rule depend on the renderer, which differs between devices. A stealth game keeps its lamps as entities |
| A crowd that holds a predicted hero; other players' craft shown late | H2, R6 | Not game AI. The SDK's depth 2 and its own planning |
| Game speed in a match | C2 | The cadence of a match's ticks is SESSION's. Alone, speed is built |
| A percept for each sense; a second subject in `Why`; a percept's facing; one call that retires a body; a crossing for each nav agent; senses switched off by a step | T7, C9, H9, H5, H11, S8 | Each has a line in [NPC's table](NPC/DESIGN.md#what-the-third-round-changed) saying what does it today |
| Eight seats; a guided move that deflects on a glancing touch | R1, R5 | Decision 64, out of this round's scope; SIM-3D WP6's. Named to the lead again |

Each design has the same two tables for its own mechanisms: [NPC](NPC/DESIGN.md#what-the-third-round-changed),
[NAVIGATION](NAVIGATION/DESIGN.md#what-the-third-round-changed),
[ANIMATION](ANIMATION/DESIGN.md#what-the-third-round-changed) and [the
SDK](GAME-SDK/DESIGN.md#what-the-third-game-ai-round-found).

#### What the third round changed in the plan

No work package was added to NAVIGATION, NPC or ANIMATION, and none was unparked. NPC gains nine items (WP4.9,
WP5.8, WP10.12, WP10.13, WP11.9, WP12.6, WP6.9, WP7.8 and WP8.5) and WP11.3 is rewritten for a pick-up that
claims before it walks. NAVIGATION gains WP7.13. ANIMATION's items are as they were. GAME-SDK's WP35 to WP40
gain scope as headings, and one heading is new, **WP44**, for game speed and the day clock. FAUNA,
FOREST-ASSETS and every work package that is building were not touched. Decisions 76 to 80 list what is new
to approve.

### What exists

- [FAUNA](FAUNA/DESIGN.md) WP1 delivered a reusable path from cooked skeleton, skin and clip to a skinned draw.
  Its WP2, now building, adds one seeded scene rule: a deer that walks between authored waypoints, drinks and
  takes cover, and a bird that crosses the skyline. The pose driver and leg solver are written in the example.
- [SIM-3D](SIM-3D/DESIGN.md) answers collision queries and moves one character, stopping it at walls.
  [SIM-2D](SIM-2D/DESIGN.md)'s reference crowd chases and pushes apart by rules written in the example.
- [The game SDK](GAME-SDK/DESIGN.md#the-extension-map) has bots (a player seat whose input a rule writes) and two
  entries on its extension map that the owner has not yet released: navigation and path queries, and skeletal
  animation.
- [The engine requirements](../design/ARCHITECTURE-BRIEF.md) already name the responsibilities: P4 animation and
  characters, P5 navigation and agents, P6 behaviour and interaction, with "behaviours, species and tactics" as
  game content. No module owned them.

### The boundary: what the engine provides and what a game writes

The test for each line: is it the same in every game, is it costly or easy to get wrong in the hot loop, and does
it have to agree with the engine's own collision, streaming, tick or renderer? If yes, the engine provides it. If
it is what makes one game's characters different from another's, the game writes it.

| The engine provides | Module | Why it is the engine's |
|---|---|---|
| A navigation mesh for each nav agent, built from the level's collision in tiles, and path queries over it | NAVIGATION | It must agree with SIM-3D's collision and kinematic move, follow streaming, and give the same bits on every device. Every shipping engine provides it, all by one method |
| A route: the path a character holds, followed for it, with searches rationed across the tick | NAVIGATION | All six dogfood games wrote the same two hundred lines, and every shipping engine owns them. The ration must be the same on every machine |
| Ground that costs more, ways only some may take, and doors that open without a rebuild: nav areas, the query filter and nav gates | NAVIGATION | One mesh then serves every kind of walker. Without them a game declares a second mesh for a permission |
| Steering, flocking and local avoidance over a shared neighbour search | NPC | Small in idea, dominant in cost. The value is all cores and determinism, which a game cannot easily add from outside |
| Smart objects: spots that one character at a time claims, uses and releases | NPC | The reservation must resolve the same way on every machine |
| Senses on a ray budget, and percepts that age: the memory | NPC | Games rebuild the same cone, ray and forgetting logic, and the ray budget is where they go wrong |
| Scored choice, a think cadence and a record of why | NPC | Scaffolding that makes a game's own decisions staggered, level-of-detail aware and inspectable by a developer or an agent |
| Routines: steps over time that end one of four ways and give back what they took | NPC | Every dogfood game wrote the timers, sub-states and clean-up by hand, and the clean-up is where a claimed spot leaks. The progress must be world state so a rewind and a joiner agree |
| Who moves a body, and a crossing at a nav link or a gate | NPC, with the game SDK's walk | A place must have one writer on every tick, and every game hand-wrote the hand-over. The default crossing makes a link work with no line |
| Going to what a character knows: a known target that can be lost, and knowledge passed on by a noise | NPC | A target that reads a true place makes every guard omniscient, and the fix reaches the choice, the steps and the senses at once |
| What a routine holds: a spot, a carried thing, and what is put back when it ends | NPC | The clean-up is the same in every game and is where a load is lost or a seat leaks |
| An overlay beside the chosen routine, with one writer for the look, the gesture and the reach | NPC, shown by ANIMATION | Two writers of one component is a quiet fault only the engine can rule out |
| A body held, carried or led by another, and given back however that ends | NPC, with the game SDK moving it | A pin that outlives the creature that made it is a quiet fault in every game that hand-writes it, and a player's body must have one mover on every machine |
| A sense of the game's own, run in the sense pass | NPC | The gather, the cadence, the tiers and the cores are the engine's. The test is one function of the game's |
| Game speed, and a day clock with a rate | GAME-SDK | More ticks in a second is the driver's to do, and a wait until an hour must be compared by the pass that owns the wait. Neither can be added from outside |
| The view along a course, and a course want made safe | NPC | Measuring along authored connections and keeping craft apart is the same in every racer. Deciding to pass is not |
| The order of the engine's passes, checked | NPC's data, the game SDK's check | A wrong order fails quietly and reads as bad tuning. Only the engine knows what each pass reads |
| Motion matching for a body with dense motion, on a free motion library; a gesture over the gait; a reach | ANIMATION | The modern shape for a person on foot, and the data to prove it costs nothing. The layers are written once for every skeleton |
| Advice: a slow source's answer admitted as input at a tick | GAME-SDK | Replay, rewind and agreement between machines hold only if the answer enters where a player's command does. A game cannot add a kind of input from outside |
| Simulation level of detail decided from world state, and the place of a character that is dormant | NPC, with the game SDK writing the place | It has to be invisible to the game's code and identical on every machine. A dormant character's place has one owner, so no game keeps a second account of where its sleepers are |
| Flow fields for crowds with shared goals | NPC | The technique for thousands, tied to the nav mesh and the tick |
| Gait that follows achieved motion, feet that meet the ground, look-at | ANIMATION | It reads what physics committed under C03 and feeds C07's motion vectors. Written once, it serves every skeleton |
| Thousands of animated instances from baked pose textures, and skinning chosen for the device | ANIMATION | This is where the hardware-native decision applies: the GPU animates the far crowd alone |
| What a character is doing shown on its body: an activity's clip and a stance's gaits, chosen on the rig | ANIMATION | A rule writes the activity as world state and no frame function scans a crowd for it |
| A wall, a door or a tree that is one entity and also part of the level's collision, and a door that is also its own nav gate | GAME-SDK, on NAVIGATION's gate | Navigation, moves, rays and saves must all see one thing. A game that keeps a piece, a gate and an entity in step by hand gets it wrong after a restore |
| AI rivals that drive by the players' own control function, in any number | GAME-SDK | A rival can then do only what a stick can, and takes no seat |

| A game or the showcase writes | Why it stays out of the engine |
|---|---|
| Species, needs and schedules: that a deer drinks at dusk and takes cover in rain | It is content. The engine holds no game types, and no engine surveyed ships it |
| Which options a character has, how each is scored, and which steps each routine holds | Decisions are Rust in the game. A visual editor or a behaviour asset is an authoring surface for people who do not write code, which is not Thrum's user |
| The model, its prompt, where it runs and what it may say | A language model is one game's content and one game's cost. The engine ships none |
| Tactics, squads, difficulty, rubber-banding and a rival's personality, and when and on which side a rival passes | Game design, tuned in playtests |
| The move across a link that has a shape of its own: a leap, a climb, a pounce | One game's feel. The engine hands over the body and takes it back |
| Where the drinking spots, perches and cover are, and what a route passes | Level content, placed in the scene |
| Planners, stealth meters, dialogue, quests | One game's systems, built on the engine's queries. A planner moves into the engine only when a second game asks |
| The clip set for each animal, and its tuning | Assets, from FOREST-ASSETS or the game's own pipeline |

**In the forest valley showcase, this code stays stand-alone:** the seeded rule that chooses a deer's or a bird's
activity from the day phase, light and rain; the herd's size and make-up; the flock's roost and circuit; the
placement of bank access points, perches and cover; and every weight and timing. Everything those rules call to
find a way, keep a herd together, take turns at the bank, notice the viewer and put hooves on the bank is the
engine's.

**Not part of this at all:** a model evaluated in a tick, of any kind, and opponents trained by reinforcement
learning, which need training infrastructure no proof-of-concept game has.
[The research](../design/research/GAME-AI-2026-12-09.md#decisions) records both as shipped by others. A language
model is no longer wholly outside: the engine's position, from 10 December 2026, is that it runs outside the tick
on one machine and its answer is [advice](GAME-SDK/DESIGN.md#advice-from-outside-the-tick), admitted as input.
The engine ships no model and calls no service, and a hosted model is the owner's spending decision.

### Judged against Thrum's goals

- **Native-first and full use of the hardware.** The split follows determinism. What a rule can read (paths,
  intents, percepts, claims) stays on the CPU, in the rules profile, on every performance core through the job
  graph, in loops over component columns. What only a screen shows goes to the GPU: far crowds animated from pose
  textures with no CPU work for each instance, skinning once per frame where it measures faster, and ambient
  swarms simulated in a compute pass. The portable recipe runs all of it in Chrome.
- **Deterministic committed ticks.** Under [C03](../design/CONTRACTS.md#c03-authority-and-interaction-ordering--w1-and-p3p4p6),
  game and AI produce intent, physics owns the resolved pose and animation owns the skeletal pose. Every NAVIGATION
  and NPC kernel reads state committed at the start of the tick and writes intent or its own derived state. Work
  spread over ticks (nav tiles, flow fields, line-of-sight rays) advances by an allowance counted in work, never in
  time, so its results arrive on the same tick on every machine. No camera reaches the simulation. No contract's
  text changes.
- **The game SDK is the public surface.** A game reaches all three modules through `thrum`, at the extension
  points the SDK's design already has. The names were chosen from the six dogfood games and are in the SDK's
  entries for [navigation](GAME-SDK/DESIGN.md#navigation-and-path-queries),
  [non-player characters](GAME-SDK/DESIGN.md#non-player-characters) and
  [skeletal animation](GAME-SDK/DESIGN.md#skeletal-animation).
- **Games drive requirements.** Each milestone names the first game that uses it. Milestones with no game asking
  are named and wait.

### Why three modules

Each is one kind of state with one owner, in crates of its own, so three builders can work without touching each
other: NAVIGATION owns the mesh and its queries (`thrum-nav`), NPC owns intent, percepts and claims (`thrum-npc`),
and ANIMATION owns the pose (`thrum-animation` and the skinned path FAUNA WP1 left). The first two are rule
packages held to the rules profile. The third is presentation and is not. NAVIGATION also owns
`thrum-nav-overlay`, the small crate outside the profile that draws its overlay. Within each module the milestones run in
order.

### FAUNA's boundary, revised

FAUNA keeps WP1 as delivered and WP2 as it is building, with every item unchanged, and the forest's delivery in
SHOWCASE WP15 to WP17 does not wait for this track. What changes is what FAUNA owns afterwards:

- **FAUNA owns the forest's wildlife and nothing else**: which animals there are, what they do through the day,
  and the scene that shows them. It is the first user of the three modules, not a provider.
- **ANIMATION takes over the skeletal path**: the cook, the products and the skinned draw that FAUNA WP1 built are
  extended by ANIMATION from its WP1, which starts after FAUNA WP2 so two builders do not meet in the same code.
- **FAUNA WP3** replaces the waypoint rule's plumbing with the
  engine's: a herd that finds its way, keeps together, takes turns at the bank, notices the viewer and stands on
  the ground it walks. Its scene rule stays, and gets shorter.

FAUNA's design file was rewritten to this boundary on 10 December 2026, when WP3 got its items. WP3 needs
NAVIGATION WP7, NPC WP5, ANIMATION WP8 and FOREST-ASSETS WP6, which delivers the gaits, named hooves and
activity clips ANIMATION's rig needs of the deer and the hawk. FAUNA WP3 and FOREST-ASSETS WP6 are still parked;
the three engine modules were reopened on 10 December 2026.

### Milestones in order, and the first user of each

| Order | Work package | What someone sees | First user |
|---|---|---|---|
| 1 | NAVIGATION WP1 | A path over hills, round a boulder and up a step, the same on three devices | Headless proof |
| 1 | NPC WP1 | A herd and a flock that hold together, the same on three devices | Headless proof |
| 1 | ANIMATION WP1, after FAUNA WP2 | An animal that changes pace and turns without sliding feet | The proving ground's clearing |
| 2 | NAVIGATION WP2 | The mesh over the valley and a walker crossing it | The proving ground's valley |
| 2 | NPC WP2 | Characters passing and squeezing through a gap | Headless proof |
| 2 | ANIMATION WP2 | Hooves on slopes and banks, a head that follows | The clearing |
| 3 | NAVIGATION WP7 | A walker follows a route the engine holds, keeps to the cheap ground and passes a door that opens for it | The proving ground's valley |
| 3 | NPC WP3 | A herd crossing the valley and a flock over the trees | The proving ground's valley |
| 3 | GAME-SDK WP35 | Three small games written and compiled on the SDK's words for routes, herds, crowds and planted feet | The SDK, then every game |
| 4 | NPC WP4, WP10 and WP5 | Animals taking turns at the bank, carrying out a drink step by step, and noticing a walker | The forest |
| 5 | NPC WP11 and WP12 | A porter who climbs a ladder mid-errand, sets its load down however it is stopped and glances at a passer-by; a guard who chases what it knows and loses it at a corner | The next game with people in it, then GAME-SDK WP36 |
| 4 | ANIMATION WP8 | An animal drinks, lies down and gets up, and a character crouches | The clearing, then the forest |
| 4 | FOREST-ASSETS WP6 | A deer that walks, trots, gallops, grazes and beds down, a hind, and a hawk that perches and lands | FAUNA WP3 |
| 4 | FAUNA WP3 | The forest's wildlife on the engine's modules | The proving ground's forest scene, then the forest valley showcase when SHOWCASE chooses |
| 5 | ANIMATION WP3 and WP4, NPC WP6 | Thousands alive and animated across a level | The next game with a population |
| 5 | GAME-SDK WP36 | Three small games on the SDK's words for spots, choices, senses and sleeping characters | The SDK, then every game |
| Later | NPC WP8, after SIM-3D WP6, then GAME-SDK WP38 | Rival craft that hold a line and pass, driven by the players' own control function | The racer |
| Later | GAME-SDK WP37 and WP39 | Walls and doors that are entities and block the way; a save that keeps who was chasing whom | The first game that builds, or saves a world with characters in it |
| Later | NAVIGATION WP3 to WP5 | Cooked tiles, links, streamed worlds | The first game that ships a level, climbs or streams |
| On request | NAVIGATION WP6, NPC WP7 | 2D paths and flow fields | A 2D game with a crowd, as the swarm game was |
| On request | NPC WP9, ANIMATION WP5 | Ambient swarms, birds that bank | The forest or a later scene |
| After GAME-SDK WP35 | ANIMATION WP7 | A game hears each footfall once, from marks a clip carries | A game with footstep sound |
| 5 | ANIMATION WP9, WP6 and WP10 | A person who moves from captured motion that cost nothing, waves while walking and puts a hand on a handle | The next game with a person on foot |
| Later | GAME-SDK WP40 | A character leaned by slow advice from outside the tick, replayed bit for bit | The first game with a language model, or a slow planner |
| Later | GAME-SDK WP41 | The SDK's words for motion matching, gestures and reach | The first game with a person on foot |
| Later | GAME-SDK WP44 | A game at 2x and 3x speed, and a town that keeps its hours by a day clock | The first colony, town or management game |

An interface people write against can be consistent and still awkward, so this track was to learn that early
from three small programs in GAME-SDK WP35. The six dogfood games of 9 December did that job sooner and across
more kinds of game, on paper, and the names are chosen. So no work package of NAVIGATION or NPC waits for the
SDK any longer. GAME-SDK WP35 and WP36 still write three small games each, now as the proof that the chosen
words compile and read well on the built kernels: a herd that crosses a valley, a guard on a round through a
door and a crowd through a doorway in WP35, and a herd that drinks in turn and bolts, a guard that sees, hears,
chases and gives up, and townspeople who sleep far from the player in WP36. GAME-SDK WP35 now has items in
[the SDK's plan](GAME-SDK/PLAN.md), while WP36 to WP41 and WP44 remain headings until their stretch comes.

### Seam rulings for track 10

- **Intent, not motion.** NAVIGATION and NPC never write a transform. A game's movement rule gives intent to
  SIM-3D's kinematic move. This is C03 as written. The SDK's standard movement rule is such a rule, offered to a
  game that wants no more than to walk by intent.
- **The path has one holder.** A route and its held path are NAVIGATION's, in the nav state. NPC walks to the
  corner the route gives, which the host copies onto the entity, so `thrum-npc` still never depends on
  `thrum-nav`. No game rule holds or follows a path unless it chooses to ask the queries itself.
- **A dormant character's place has one writer.** NPC works out where a Dormant character's itinerary puts it.
  The game SDK, as the host, writes that place to the transform, suspends the character's route and puts a
  waking character on the navigation mesh. A Dormant character is out of SIM-3D's collider index, so no
  resolved pose is overwritten, and C03 holds.
- **The engine's passes are rules in the written order.** A scene places `nav::routes` and NPC's passes among
  its own rules. They are rules of the SDK's own, admitted by name to the SDK's checked routes.
- **A solid entity is one thing.** The entity is the authority, and the game SDK adds and removes its piece of
  the fixed level with it. SIM-3D's and SIM-2D's contacts already name the piece struck, and the SDK maps it to
  the entity. Neither module changes.
- **One collision, one truth.** The nav mesh is built from SIM-3D's fixed level and nothing else, with the same
  step and slope numbers as the kinematic move. SIM-3D's fixed level gives contacts and never geometry, so
  NAVIGATION WP1 may add two read-only things to `crates/thrum-sim3d`: a visitor on the fixed level that gives
  every primitive reaching a box, for chosen layers, in a fixed order, as its placed triangle, terrain cell or
  box; and a piece's world bounds and layer. Nothing else in SIM-3D changes for this track: no existing function,
  result or retained vector, and none of SIM-3D's work packages or items.
- **The navigation overlay has one renderer.** `thrum-nav` is a rule package and may not depend on the renderer,
  so it gives the overlay's geometry in the profile's numbers. A second crate of NAVIGATION's,
  `thrum-nav-overlay`, which is not a rule package and depends on `thrum-nav` and `thrum-render`, draws it
  through scene contributions, as `thrum-water` sits beside `thrum-water-model`. The proving ground uses it in
  NAVIGATION WP2, and GAME-SDK WP35 takes the same crate behind the SDK's rendered feature, so `thrum` built
  without drawing depends on `thrum-nav` alone. `thrum-render` changes nothing for it.
- **One neighbour search.** NPC uses SIM-2D's and SIM-3D's indexes. It adds no index of its own.
- **Level of detail has two owners.** NPC decides how much a character thinks, from world state. ANIMATION
  decides how much a character is animated, for each view. Neither reads the other's tier.
- **The skeletal path has one owner at a time.** FAUNA until its WP2 is Done, ANIMATION after.
- **Cooked products.** NAVIGATION's tile store and ANIMATION's locomotion sets and pose textures are new product
  kinds under C05 and CONTENT-LOOP's publication rule, each added by its own module's work package.
- **Ambient swarms are an effect.** They run on EFFECT-GRAPH's compute steps and are never read by a rule.
- **A routine writes wants, and the host connects them.** NPC's act pass writes, on the entity, the goal a step
  wants a route to and the activity and look it set. The game SDK makes the route in NAVIGATION and copies the
  rest to the components ANIMATION reads. `thrum-npc` still depends on neither.
- **The order of the passes has one authority.** NPC gives it as data. The game SDK places the passes from it
  and checks a hand-written list against it. No other document restates the order.
- **Advice is input.** It is admitted by the game SDK through SESSION's admitted input as a command is, from
  the host. No engine module below the SDK has a type for it, and nothing in a tick calls an adviser.
- **Motion data has a licence record.** A motion library is cooked only from a source whose licence
  ANIMATION's table allows, with the record in `docs/provenance/ANIMATION.md`. The source is never tracked.
- **A body has one mover.** NPC says, as world state, whether the engine's walk, the game or a control function
  moves a character. The game SDK's `npc::walk` moves it only in the first case, and carries out a default
  crossing. Neither NAVIGATION nor NPC writes a transform, so C03 holds as written.
- **What a body shows has one writer.** For a character on a routine NPC's act pass decides the activity, the
  stance, the look, the gesture, the reach and the support from its steps and its overlay. The game SDK copies
  them to the components ANIMATION reads, and ANIMATION asks nobody who wrote them.
- **A known target reads a percept.** No step, steering term or record line reads an entity's true place for a
  choice that is about a percept.
- **On a course the engine decides nothing.** NPC gives the view and makes a want safe. The game's steps and
  rules choose the want. What a game gives the course, a pace scale and a line bias, goes in before the want is
  made safe and never after.
- **A held body has one mover.** NPC says, as world state, who holds a body. The game SDK stops running the
  held body's control function, attaches a carried one and walks a led one, and a machine runs no held
  character ahead. Every ending of the hold gives the body back to the mover it had.
- **A despawn is reported before the entity is gone.** The game SDK tells NPC of a character's despawn when
  the rule that asked for it finishes, so the routine's ending runs in that tick with the components there.
- **A door is one entity.** The game SDK owns the entity and its `Gate` state, puts its piece in and out of
  the fixed level and sets NAVIGATION's gate from it. NAVIGATION leaves collision wholly inside a gate's box
  out of every tile's input, so the leaf may stand on any layer. Neither SIM-3D nor SIM-2D changes.
- **Speed is more ticks.** The game SDK's driver commits more ticks for game speed. No module below it sees a
  speed, and no tick's length changes.
- **The clock is the SDK's, and a moment of it is NPC's to compare.** The game SDK owns the day clock and
  gives NPC's passes one rising count. NPC compares a wait with it and knows nothing of hours.

### Interfaces (track 10)

| Interface | Provider | Consumers |
|---|---|---|
| Nav build, queries, boundary edges, the navigation overlay | NAVIGATION | GAME-SDK, NPC, FAUNA |
| Routes with their next step, nav areas, the query filter, nav gates with a lock a rule sets and a leaf that changes no tile | NAVIGATION | GAME-SDK, and NPC through the corner and the ground source the host connects |
| Groups, steering with paces and avoidance with priority, who moves a body with the steering answer and a held body, smart objects and carried things, scored choice with targets of four kinds, routines with the wants a step sets, the step view, the routine value and the ended event, crossings and overlays, the standard order of the passes with rules tied to it, tiers with itineraries, the place of the dormant and waits until a moment of the clock, senses with a sense of the game's own and percepts, flow fields, the course view, a craft's pace scale and line bias and the course answer | NPC | GAME-SDK, FAUNA, the racer through the SDK |
| Locomotion set, motion database with the wanted path, the motion library, motion-driven pose, activities and stances, gestures and reach, view tiers and pose textures, marks | ANIMATION | GAME-SDK, FAUNA, FOREST-ASSETS for what a delivered animal must include |
| `Route`, `Next`, `NavFilter`, `Choice`, `Options`, `Why`, `Routine`, `Step`, `StepRun`, `npc::standard()` with `.overlay`, `.after` and `.before`, `scene.crossing`, `Spots`, `Carries`, `Holds`, `Percepts`, `Steer`, `Pace`, `Intent`, `SteerAnswer`, `StepView`, `CourseView`, `CourseTrim` and `CourseAnswer`, `Interest`, the `Dormant` filter, `Activity`, `Stance`, `Gesture`, `ReachFor`, `Asks` and `Advised`, solid entities with `Gate`, driven characters, `Game::speeds` and `DayClock` | GAME-SDK | Every game |
| Fixed level, ground height, kinematic move, collider indexes, rules profile | SIM-3D and SIM-2D, unchanged but for the read-only visitor and piece bounds NAVIGATION WP1 adds | NAVIGATION, NPC |
| Cooked skeleton, skin, clip and skinned draw | FAUNA WP1, then ANIMATION | ANIMATION, FAUNA |


## Track 11: water to the bar of Grand Theft Auto VI

Added 12 December 2026, from the owner's words that day as the lead's task gives them:

> we want GTA VI-quality water. [...] (1) Keep the 120 Hz target, but be realistic: full effects may not reach
> it on this Mac, so water gets quality settings. 30 fps is the floor, even if it may not be reachable here
> yet; see how far we can get. Never delete meaningful quality because it is expensive: keep it as a setting
> more powerful machines can enable. (2) Spray, splashes and other particles: the planner decides where they
> fit in the engine, including a new module if that is best. (3) Ray-traced reflections on water: yes, try
> them, under the same quality-settings rule.

[The lead's research](WATERS/DESIGN.md#the-bar-of-12-december-2026-grand-theft-auto-vi) was judged as evidence
in `WATERS`' design: nothing is published about how that game's water works, so the bar is what it is seen to
do, and Thrum's water already carries most of it. Three things were missing, and each of the owner's decisions
answers one.

### Where each decision goes

| Decision | What it needs | Module and work package |
|---|---|---|
| (1) Quality settings, 120 Hz the target and 30 frames a second the floor | Presets from Low to Ultra that change no query, then the cost cut at the same look and recorded at each preset | `WATERS` WP36 and WP37, planned before this track and unchanged by it |
| (2) Spray, splashes and other particles | An owner for particles | A new module, `PARTICLES`: WP1 and WP2 |
| | Water's causes, kinds and births | `WATERS` WP38 (hulls and impacts) and WP40 (breaking waves), which replaces the crest spray pass |
| (3) Ray-traced reflections on water | What a reflected ray sees | `RAY-TRACING` WP8, the radiance at a hit |
| | The rays, their gather and their place among the water's reflections | `WATERS` WP39 |

### Why one new module

A module is cut round state. Particles bring state no module owns: the births whose particles are alive. The
engine requirements name the responsibility, V5 Effects, and water is one user among several
([`PARTICLES`' design](PARTICLES/DESIGN.md#the-request) gives the reasons). Reflection by ray brings no new
module: the structure a reflected ray is traced against is `RAY-TRACING`'s, and so is what the ray sees.

| Module | Owns (state and code) | Design |
|---|---|---|
| `PARTICLES` | Particle kinds as data; the births held for each kind; how a particle moves, is lit and is drawn; the particle budget (a new crate, `thrum-particles`, and an example scene of its own) | [Design](PARTICLES/DESIGN.md) |

`WATERS` keeps what only water knows: where it throws water and how hard, the look of its spray as two
kinds, and the reflected ray and its gather. `RAY-TRACING` gains the hit table and the radiance at a hit
([track 5](#track-5-ray-tracing-and-mesh-shaders-on-the-mac)).

### Off the V1 path (track 11)

Nothing here is on the road to the V1 exit or the forest showcase. A scene that declares no particle kind and
asks for no radiance at a hit draws the bytes it draws today, on every device, and no registered exact
baseline moves. No ray effect becomes a default: reflection by ray is a level of water's Reflections setting
above the default preset, and making it a default is [the owner's](#owner-decisions-track-11).

### Build order (track 11)

`PARTICLES` WP1 and `RAY-TRACING` WP8 can start at once beside `WATERS` WP36.
Within `PARTICLES` the order is **WP1 → WP3 → WP4 → WP2 → WP5**. The visual battery Codex session
builds WP1, WP3, WP4 and WP5. WP2 is unheld for orchestrate's builders. The two early responses use
records only, so the session can build both without waiting on the field. Only the final journey needs the
shared budget. WATERS WP38 can still follow WP1 immediately. WP40 waits for WP2.

| Step | Work package | The owner can see |
|---|---|---|
| 1 | `WATERS` WP36, WP37 | Water at four presets, and how near each comes to 120 Hz and to 30 frames a second |
| 1 | `PARTICLES` WP1 | A fountain of lit spray on the Mac and in Chrome |
| 1 | `RAY-TRACING` WP8 | The valley as a reflected ray sees it |
| 1 | `RAY-TRACING` WP9, beside WP8 | A water scene that can trace rays, with its craft and floats in the structure |
| 2 | `PARTICLES` WP3 after WP1 and `DYNAMICS-3D` WP3, then WP4 | A struck corner lights its surroundings and throws sparks, then a larger blast leaves lit smoke the camera can enter |
| 2 | `PARTICLES` WP2 after WP4 | Spray born from a field, thinned by a budget |
| 3 | `PARTICLES` WP5 after WP2 and `DYNAMICS-3D` WP4 and WP5 | The complete loading ledge journey at different budgets |
| 2 | `WATERS` WP38, after `PARTICLES` WP1 | A craft that throws spray and a stone that splashes |
| 3 | `WATERS` WP40, after `PARTICLES` WP2 | Spray off breaking crests and the beach's breaker |
| 3 | `WATERS` WP39, after `RAY-TRACING` WP8 and WP9 and `PARTICLES` WP1 | Water that reflects by ray on this Mac |

<a id="seam-rulings-for-track-11"></a>

### Seam rulings for track 11

Each is built by the work package named, with the behaviour the builder's design defines. No item of an
owning module changes and no exact comparison is loosened.

1. **Who depends on whom** (`PARTICLES` WP1, `WATERS` WP38; `.config/architecture.toml`). `thrum-particles`
   depends on `thrum-render`'s contribution seam and on no module that uses it. A module that gives kinds
   and births, `thrum-water` first, may depend on `thrum-particles` for those types. `thrum-particles` never
   reads the water map, a body record or a wave.
2. **Births** (`PARTICLES` WP1 for records, WP2 for fields). A birth record is a tick value under C02: posted
   with the tick, committed with it, independent of the camera. A birth field is a texture its provider
   writes in its own pass and lends read-only, with its mapping to the world, as products are lent today.
   If `EFFECT-GRAPH` as built cannot lend one contribution's texture to another's pass, `PARTICLES` WP2 adds
   that to the contribution seam with `EFFECT-GRAPH`'s tests kept passing, and it then belongs to
   `EFFECT-GRAPH`. Nothing is read back from the GPU to make a birth.
3. **Particles in the frame** (`PARTICLES` WP1). After opaque, one compute dispatch places and lights
   the live spray once per particle. One blended draw consumes its output, reads scene depth and writes
   scene colour and reactive coverage under C07. Neither writes depth or motion, enters a secondary
   view or contributes ray geometry. Both follow the water surface and precede `CLOUDS` where present.
   The `WATERS` builder supplies the lens mask when a water scene first adopts particles.
4. **Sun visibility for late compute** (`PARTICLES` WP1). The fountain builder adds an opt-in to
   `thrum-render`'s contribution seam. `EFFECT-GRAPH` owns the pass declaration, ordering and bindings.
   At preparation a contribution requests point Sun visibility on its after-opaque compute pass and
   takes the matching view layout and shader from `SceneSurface`. The executor lends that pass the
   main view's existing cascade record, depth array and filter sampler read-only, with or without a
   Sun-path provider. With shadows off visibility is one and needs no shadow bindings.
   [`ATMOSPHERE`](#seam-ruling-for-atmosphere-wp13) owns the operation, including the
   [repaired mapped Sun filter](#ruling-on-the-filtered-sun-shadow). That visibility
   multiplies the lent `sun_irradiance` at the same point, which already holds the air and the planet's
   shadow on the Sun's path, and never the raw illuminance. Apply cloud attenuation to direct Sun and aerial transport to the result once
   each (C08).

   Only the requesting pass may need a different view layout. Preserve the existing provider and
   fragment paths and the [Portable binding budgets](PARTICLES/DESIGN.md#portable-binding-limits)
   of the rain and cloud passes. Without a request there is no added binding, resource, shader text,
   pipeline or pass and the image stays byte-identical. WP1 moves no baseline.
5. **The budget** (`PARTICLES` WP2). One quality knob through the contribution seam, stepped by
   `APPLE-PRESENTATION`'s governor as any knob is. Water's Thrown water setting resolves to it
   ([WATERS](WATERS/DESIGN.md#quality-settings-and-presets-wp36)).
6. **The crest spray pass** (`WATERS` WP40). Water's own pass for windblown crest spray is removed when
   particles draw that spray at least as well, by WP40's inspection, and not otherwise.
7. **Reflection by ray** is ruled in track 5: [rulings 14, 15 and 16](#seam-rulings-for-track-5). Ruling 16
   says who gives each contribution of a water scene candidate preparation, without which no ray runs there.
8. **[The loading ledge](PARTICLES/DESIGN.md#the-loading-ledge)** (22 December). A rule owns the
   hit, damage, impulse and choice of response. `DYNAMICS-3D` supplies bodies and later the solved
   contacts. `PARTICLES` WP3 and WP4 turn the committed cause into WP1 records and a bounded flash
   sampled by the scene source through `SceneSource::sample_local_lights`. Ordinary scene lighting
   shades nearby surfaces. Smoke reads the same admitted flash. The one after-opaque particle draw
   handles emission, smoke and depth. No change to C02, C07 or C08. WP5 integrates the solved stack
   and budget. `GAME-SDK-3D` WP18 owns later delivery with sound across corrections. The 2D
   equivalents stay in `RENDER-2D`. The two renderers share no particle state.

<a id="interfaces-track-11"></a>

### Interfaces (track 11)

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **Particle kinds and births**: a module or a game declares a kind as data when the scene is prepared (how a particle of it moves, looks and takes light, and its capacity), and posts births with the tick: a kind, a stable cause ID, a tick, a place, a velocity, their spreads, a count and an ending level. A provider may instead lend a birth field, a texture of rate and velocity with its mapping to the world, which is sampled on the GPU with nothing read back. A particle's whole life is a function of its birth and its age, so the same births give the same particles on every device. Births over a kind's capacity are refused and counted. Nothing a game reads comes from a particle. A scene that declares no kind is unchanged | `PARTICLES:WP1` (records), `PARTICLES:WP2` (fields) → `WATERS:WP38` and `WP40`; games; later `RIVERS`, `PUDDLES` and the racer. The particle contribution supports candidate preparation ([ruling 16 of track 5](#seam-rulings-for-track-5)) | C02, C06, C07, C08, [PARTICLES](PARTICLES/DESIGN.md#kinds-and-births) |
| **3D hits and blasts** use an authored selection of kinds and a flash envelope. A committed cause gives identity, tick, world contact, outward normal, blow direction and strength. One scene source samples the flash and posts the births. A game reads neither back | `PARTICLES:WP3` and `WP4` → engine ledge fixture, later `GAME-SDK-3D:WP18` | C02, C07, C08, [PARTICLES](PARTICLES/DESIGN.md#one-cause-through-submission) |
| **Particle budget**: one quality knob for a scene, from none to full. A lower budget draws a subset of the particles drawn at full and moves no birth; at none no pass is recorded; changing it creates nothing | `PARTICLES:WP2` → the governor, `WATERS`' Thrown water setting, games | C04, [PARTICLES](PARTICLES/DESIGN.md#the-budget) |
| **Radiance at a hit** | `RAY-TRACING:WP8`, with `RAY-TRACING:WP9` and `PARTICLES:WP1` for candidate preparation in a water scene → `WATERS:WP39` | [Interfaces (track 5)](#interfaces-track-5) |

<a id="later-track-11"></a>

### Later (track 11)

Waiting, each with the module that will own it:

| Piece | Owner when it is planned |
|---|---|
| Rain falling in the air and its splashes | Planned in `PUDDLES` `WP10` to `WP13` as stateless sheltered streaks, surface splashes and post-shower canopy drips thinned by a quality knob, independent of `PARTICLES` WP1 ([decisions 27 and 102](#owner-decisions)) |
| The spray at a waterfall's foot moved onto `PARTICLES`, and mist drifting off a fall | `RIVERS` for the foot; the mist is the weather's ([decision 24](#owner-decisions)) |
| Racing dust, sparks and tyre or skid spray | The racer's plan, on `PARTICLES` |
| Reeds parted by a hull, as an airboat does | `VEGETATION`, reading water's body records |
| Particles that react after birth: bouncing, pushed by a hull, following a current | `PARTICLES`, as a stepped pool beside its own |
| Decals, trails and ribbons, the rest of V5 Effects | `PARTICLES` |
| Bubbles under water and drops on a lens that has surfaced | `WATERS`, on `PARTICLES` |
| Lamps that light spray, and lamps that light what a reflected ray hits | `PARTICLES` and `RAY-TRACING` |
| Full materials at a reflected hit | `RAY-TRACING`, if the flat-coloured hit fails off screen |
| Reflections by ray on glossy props and ground, and global illumination | `RAY-TRACING`, when a scene has something to show them |
| Shelter behind buildings and harbour walls, lamps under water, many waters in one large map | `WATERS`, when a scene has them |

## Track 12: the code review of 12 December

Added 13 December 2026. The owner, as the lead gave it: "The owner wants the fixes from the code review
planned." The review is `tmp/code-review-2026-12-12/REVIEW.md` in the main checkout, taken at `038917660`: 561
findings, each confirmed by a second reader, of which 64 are must fix, 261 medium and 236 nitpick. The outcome
asked for: "work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those
modules' unfinished feature work", with a medium finding brought in only "where it shares the fix or the root
cause with a must-fix". The rest of the medium tier and the nitpicks are a later round.

About a third of the must-fix tier is about the checks and not the engine, and the lead put those first: "Those
decide whether any builder's proof can be trusted, so they come first. The owner is willing to pause feature
building to get them in." This track therefore has two rounds. **Round one, planned here with items,** is the
20 findings about checks, tools and records: 15 work packages in eleven modules. **Round two** is the 42
findings in engine code: this section groups them and names the module that owns each group, and each of those
modules' planners writes the work packages, ahead of its unfinished feature work.

Two must-fix findings sit in the orchestrate script and have gone to its maintainers: GAP3-1 (one pass in two
attempts lands a merge) and GAP3-3 (checks re-test commits that change no code), with the medium GAP3-2 and
GAP3-5.
Nothing here plans them.

No new module. Each fix is a work package of the module that owns the code, and where a module has a builder
at work the new work package follows the running one.

### What had changed by 13 December

The findings are evidence from a frozen revision, and main had moved by 107 commits when this was planned.

- **GR5-1** (the hourly GPU check fails for load) is fixed: `GATE-TIME` WP37 landed on 13 December, and a case a
  busy Mac stops twice now leaves the run unjudged. What is left of it is GAP3-3, the script's.
- **GR4-1** (merges cost far more than planned) is a measurement, not a defect of its own. Its three causes are
  formatting that failed late (`GATE-TIME` WP36, landed 13 December), steps that run for changes they cannot
  judge (`GATE-TIME` WP38 to WP42, planned on 12 December) and tests stopped for the Mac's load (T1-1, WP43
  below). `GATE-TIME` WP5 measures the result.
- Every other finding of round one was read against `93c996a17` and stands. Three were tried:
  the iPhone build has not compiled since 5 December (`examples/v1-game/src/host/scene_source.rs` names a star
  catalogue that the iPhone build leaves out, from `106cbe463`), with eleven lint warnings behind the error; the
  SDK's Chrome code compiles with ten lint warnings and the AudioWorklet module is clean; the game's shipped Mac
  feature set compiles, with one unfulfilled lint expectation in the pinned `wgpu-core`. Six worktrees still
  predate the display creation budget.
- Round two's findings were not re-read against main. `CLOUDS` WP46 and WP47 and `WATERS` WP36 have changed files
  that CL1-1, CL3-1, W2-6 and M1-1 name, so those modules' planners check them first.

### Round one: the checks, grouped by what makes a verdict wrong

| Group | Findings | Fixed by |
|---|---|---|
| A verdict that depends on the Mac's load | T1-1; GR5-1 and GR4-1 as above | `GATE-TIME` WP43: the serial retry is judged on the case's own processor time |
| Code no check compiles or runs | GR1-1 (the SDK's Chrome code and the AudioWorklet module) | `GATE-TIME` WP44, in the merge check's wasm lint |
| | GR2-1 (67 CPU tests behind `multiplayer,dev`), with GR2-4 below | `GATE-TIME` WP45 |
| | GR1-2 (the iPhone build), GAP5-1 (the shipped Mac feature set, with ARCH1-3) and the medium GAP2-3 (creation counters without pinned Metal) | `TEST-SUPPORT` WP9, in the scheduled `cross-target` check |
| Hand-kept lists nothing compares with the code | GR2-4 (the test inventory against the compiled tests, with T1-3 and SC1-2) | `GATE-TIME` WP45 |
| | T1-2 (tests that read changed data are not selected, with GR2-5) and T1-4 (a GPU proof reads as reusable after its data changed) | `GATE-TIME` WP46. It lands before `GATE-TIME` WP40, which would otherwise skip the whole-workspace run for exactly those changes |
| | GR2-6 (tests held out of their tier with no owner, with T1-5, GAP5-5 and GR5-3) | `GATE-TIME` WP47 for the rule; `MESH-SHADING` WP4 and `MATCH-HOSTING` WP8 for the two sets of tests held out today |
| | ARCH1-2 (the renderer's layering count was never registered) | `REPO-RULES` WP6, taken out of WP3, which waits for every other cleanup |
| A tool that reports success for a failure | AS3-2 (`thrum-cook cook` exits 0 when an asset fails) and AS3-1 (a changed cooker can serve an old product) | `CONTENT-LOOP` WP12 |
| | SC3-1 (cost records write their own justification) | `WATERS` WP41 for `water_cost.py`, ahead of WP37; `CLOUDS` WP48 for `cloud_cost.py`, ahead of WP29 |
| The determinism profile | S1-2 (`thrum-sim2d` is not held to it) | `SIM-2D` WP4, which also adds process-local state to what the engine's profile refuses |
| | T2-2 (a game's rules may keep process-local state) and the medium T2-3 (the shipped checker has no refusal tests) | `GAME-SDK` WP46 |
| The display creation budget | SC2-1 (old checkouts and a stale host escape it), SC2-2 (a crashed host is started again, each start able to spend a creation) and the medium SC2-4 (a refusal that will recur is rediscovered by creating again) | `PLATFORM-RUNTIME-MAC` WP12. The six old worktrees are the lead's to bring to main or remove, and starting the audit with each builder is the orchestrate script's |

**Not fixed, and why.** SC3-4 (each cost script fails only on a collapse, at two to twelve times the frame
interval) is left as it is. The collapse limits are the owner's policy of 6 and 15 November: a timing inside
a work package is a tripwire taken beside other builders, and no budget is invented. The review's remedy of a
recurring cost run on main spends the machine time the owner asked on 12 December to save. What the policy does
ask and four scripts lack, a comparison with the last comparable record, joins the medium round for `TERRAIN`,
`VEGETATION`, `ANIMATION` and `FAUNA`.

### Round two: the engine findings, grouped by owner

Each row is one work package unless its module's planner finds a better cut. A planner reads the findings in
`result.json` by their IDs, checks each against main, and places the work packages ahead of the module's
unfinished feature work.

| Module | Findings, grouped | Note for its planner |
|---|---|---|
| `SIM-2D` | C1b-1: the keyed random function returns the same draw for different keys, and the 3D conformance corpus is two cases | Planned on 13 December as `SIM-2D` WP5 to WP9, [staged by owner](SIM-2D/DESIGN.md#the-keyed-draw-takes-every-bit-of-its-key-wp5-to-wp9) and not one landing: WP5 corrects the function and moves no caller's numbers, then WP6 moves the reference crowd, WP7 `SIM-3D`'s seeded corpus, WP8 `NPC`'s scenes and WP9 `NAVIGATION`'s random point, each with its retained values, and WP9 deletes the old function. Games on the SDK keep their digests. `NPC` WP13 changes the mistaken call in the reference bank before WP8 so that replay drops a claim under both draws |
| `CONTENT-LOOP` | R3-1: the live mesh arena reserves about 4 GiB of vertices and 4 GiB of indices on the default Mac profile | The top finding of the review |
| `AUDIO` | AU1-1: a lost Mac output device is never reopened | Planned 13 December as `AUDIO` WP6, with the part of the medium AU1-3 that let the fault pass its test. Unchanged on main since the review |
| `CLOUDS` | CL3-1 (a moving camera rebuilds the whole Sun path every other frame with placed shapes on) and CL1-1 (a weather ramp turns sparse refresh off) | Planned on 13 December as `CLOUDS` WP49 for CL3-1, [a changed placed map ages the Sun's path](CLOUDS/DESIGN.md#a-changed-placed-map-ages-the-suns-path-and-never-refills-it-wp49), then WP50 and WP51 for CL1-1, [a global change is judged across the refresh cycle](CLOUDS/DESIGN.md#a-global-change-is-judged-across-the-refresh-cycle-wp50-and-wp51), for weather and then the Sun. Both findings stand on main: WP46 and WP47 changed the files and not the faults |
| `GAME-SDK` | Saved data is never lost or fatal: G1b-3, G1b-2 with G2c-1, and A1a-1 | |
| | Saves and settings leave the tick and the render thread: G1b-1 with G2c-3 | After the row above |
| | A type's identity and a binding are checked, not spelt: S3a-1, G2a-1 with S3a-2 | Changes every save and wire schema identity once |
| | Rules stay sound after a refused or enable-only edit: GAP4-1, G2b-2 | GAP4-1 is undefined behaviour reachable from safe code |
| | Bytes from a peer or a file are refused, not trusted: G2b-1, GAP4-3 | |
| | A failed Host and a reconnect leave the player in the game: N1-1, N1-2, with the medium N1-4 | |
| | `Space2d` sweeps ask the grid first: GAP4-2 | |
| | A level larger than the tile pool, and the iPhone launcher: G1a-1, G1a-5 | |
| `NAVIGATION` | The route pass costs what its allowance says: S2a-1, S2a-2, S2a-3; a decoded path with no corners is refused: S2a-4 | |
| `WATERS` | Growing the window with the lens on: W1-1 | A bug: first |
| | Work whose output nobody sees: W3-1 (the lens above dry air), W3-2 (caustics at night) | |
| | The map is not cloned and re-flooded each frame: M1-1, W3-3, with W2-5, PERF2-1 and W1-2 | |
| | The interaction waves: W2-1, W2-2; whitewater: W2-6 | W2-6 says to profile first: fold it into WP37, which already lowers the water's cost |
| `ATMOSPHERE` | R5b-1 (the reflection prefilter's 512 to 1,024 taps a texel) and GAP2-2 (two users of forward light binding 30) | R5b-1 is the earlier review's M31, deferred once already. Planned on 13 December as two work packages: WP23 for GAP2-2, then WP24 for R5b-1. Both stand on main unchanged |
| `ANIMATION` | AS4-1: a degenerate leg panics the pose | |
| `VEGETATION` | AS1-1, with PERF2-2 and AS2-5: plants are re-staged and re-uploaded every frame and view | Unmeasured: measure first |
| `RAY-TRACING` | R4a-2: the ray effects are outside the frame-time governor | Planned on 13 December as `RAY-TRACING` WP10, ahead of WP8: [the governor steps traced occlusion and the penumbra](RAY-TRACING/DESIGN.md#the-ray-effects-under-the-governor-wp10). It makes the medium GAP2-1, in the governor's policy, show on ray effects |
| `APPLE-PRESENTATION` | The Apple frame path under a lost device and across frames: U1-1, U1-2 with GAP6-3, GAP1-1 | U1-2's worker thread is shared with `HOST` and the iPhone shell |

Two findings wait for the medium round, because no code reaches them today and neither is worth a work
package alone: R6a-2 (a sprite pushed then removed in one patch panics; every caller removes only what it did
not push) goes with `RENDER-2D`'s medium findings, and C1a-3 (a staged edit overrides a later system's direct
write; no registered system pairs the two) with `thrum-core`'s.

### What starts at once, and what waits

Building when this was planned: `CLOUDS` WP47, `FOREST-ASSETS` WP7, `GATE-TIME` WP38 and `NPC` WP4, with `WATERS`
WP36 in progress. None of their items changed.

| Starts | Work packages | Because |
|---|---|---|
| At once, side by side | `TEST-SUPPORT` WP9, `PLATFORM-RUNTIME-MAC` WP12, `REPO-RULES` WP6, `SIM-2D` WP4, `CONTENT-LOOP` WP12, `MESH-SHADING` WP4, `MATCH-HOSTING` WP8 | Each works in its own scripts, crate or tool. None edits `tools/xtask`, and none touches a file a running builder holds |
| After `SIM-2D` WP4 | `GAME-SDK` WP46 | It copies the profile that work package changes |
| After `GATE-TIME` WP38, in this order | `GATE-TIME` WP43, WP44, WP45, WP46, WP47, then WP39 to WP42 | All are in `tools/xtask`, where one builder works at a time. WP46 must precede WP40 |
| After `WATERS` WP36 | `WATERS` WP41, then WP49 after RIVERS WP16, WP50–51 after RIVERS WP18, before WP42–48 and WP37 | WP36's builder holds `water_cost.py`; WP37 is the next work package to take a cost record |
| After `CLOUDS` WP47 | `CLOUDS` WP48, then WP49 to WP51, then WP29 | The same, for `cloud_cost.py`; WP49 to WP51 are round two's, in files WP47's builder holds |

Two pairs meet in a file and rebase: `GATE-TIME` WP44 and `TEST-SUPPORT` WP9 both clear lint warnings in
`crates/thrum/src/game/play/hosted.rs`, and `MESH-SHADING` WP4, `MATCH-HOSTING` WP8 and `GATE-TIME` WP47 each
edit lines of `.config/long-tests.txt`.

#### River Bend priority

**22 December 2026.** [The first release](#the-first-release) supersedes this order. RIVERS WP16 is part of WP18, WATERS WP51 of WP50, ATMOSPHERE
WP27 and VEGETATION WP16–18 are later, and the waterfall is dropped. The mechanisms and owners below stand.

Owner, 13 December. Finish round one first. Schedule the external valley's River Bend ahead of other
unstarted features across tracks. Leave running builders in place. RIVERS WP16 waits on the remaining
round-one checks, including WATERS WP41 after WP36. WATERS WP49 then uses that SDK example,
and RIVERS WP17 accepts both together before parked falls or further feature starts. Round-two
repairs remain separate. This order supersedes track 11's feature order at this point.

[PLATFORM-RUNTIME-WEB WP2](PLATFORM-RUNTIME-WEB/PLAN.md) shares this priority and the same
round-one gates as RIVERS WP16. Start it alongside the river chain before other unstarted features.

The two-valley performance case shares this priority. After WP17, RIVERS WP18 supplies
[the engine-owned walks](RIVERS/DESIGN.md#surveyed-valley-cost-wp18-and-wp19) and the replay
validator. WATERS WP50–51 own mapped surface coverage and refined depth. ATMOSPHERE WP27–28
can proceed in parallel after WP18 on cloud settings and mist visibility, followed by WP24
for selectable reflection filtering. Each owner supplies its
own guard cases and records behind the common validator. RIVERS WP19 tests both together
after WATERS WP51, ATMOSPHERE WP24 and CLOUDS WP51, including the existing march, placed-cloud Sun path and sparse refresh
repairs. Keep CLOUDS WP47 and the round-one gates intact. No private valley input qualifies.

#### Ground contact for shared instances

Give this the same River Bend priority behind round one. TERRAIN WP5 can start alongside
the repairs, before WP4. VEGETATION keeps the repair group, WP5 staging and the queued
valley colour and transmission work, then WP16–18 before WP6. No external asset prerequisite.

- [TERRAIN WP5](TERRAIN/DESIGN.md#the-drawn-ground-wp5) exposes the selected triangles,
  page generations, edge state and coverage for a view to public CPU callers.
- [VEGETATION WP16–18](VEGETATION/DESIGN.md#ground-contact-for-shared-instances-wp16wp18)
  tries the public calls, resolves authored rigid and multi-piece placements against that
  selection and reports actual contact, residency and submissions. WP18 is the first
  complete Metal and browser retest point.
- CONTENT-LOOP keeps C05 products and page leases unchanged. A project can group existing
  shared mesh products into pieces. [GAME-SDK WP89](GAME-SDK/DESIGN.md#grounded-instances-on-return)
  exposes the opt-in binding and evidence on the one-crate path and repeats the proof on
  WP84 streaming ground after WP88. Only this integration waits for the refined catalog.

#### Walking-scale terrain materials

Share River Bend's priority immediately after round one, alongside the river chain and before
unstarted features across tracks. GAME-SDK WP86 tries the interface after WP46 and the other
round-one gates. CONTENT-LOOP WP23 then extends WP11 after WP12, COOKED-DRAW WP4 consumes it,
and TERRAIN WP4 proves the moving walk before WP3. Keep the SDK repairs and uniform grid
prerequisites in order. GAME-SDK WP87 delivers after WP65 and TERRAIN WP4, before WP74.
WP88 repeats the crossing after WP83–84 supply local detail and streaming. Only this last
regression waits for those features.

- [GAME-SDK](GAME-SDK/DESIGN.md#authoring-surface-layers) owns the optional terrain appearance and
  material source. One stable nonzero u32 surface key selects a set of one to four locally keyed
  surface layers, broad colour, coverage and optional wetness.
- [CONTENT-LOOP](CONTENT-LOOP/DESIGN.md#resident-surface-layers) publishes that association as
  one versioned C05 placement reference with shared maps, layer products and charged residency.
- [COOKED-DRAW](COOKED-DRAW/DESIGN.md#sampling-the-current-surface) resolves the submitted reference
  for both draw paths and supplies the public WGSL samples and one shaded result to C08.
- [TERRAIN](TERRAIN/DESIGN.md#walking-scale-materials-for-an-sdk-valley) owns registration,
  filtering, default blend and visual continuity. Class and planting queries keep their WP2 meaning.

#### Free-exploration culling, SkyGame contact light, canopy shadow continuity and Medium rock contact

Share River Bend's priority immediately behind round one and ahead of unstarted feature work across
tracks, while leaving running builders (`ANIMATION` WP4, `ATMOSPHERE` WP29, `CLOUDS` WP49,
`GATE-TIME` WP48, `RAY-TRACING` WP10 and `SIM-2D` WP8) and in-progress `WATERS` WP36 untouched. All four outcomes prove on Thrum-owned scenes on
Mac Metal and hardware Chrome WebGPU, with private diagnostic inputs kept local and out of
qualification and Git:

- [COOKED-DRAW WP8](COOKED-DRAW/DESIGN.md#off-camera-static-meshes-and-single-level-surfaces-wp8),
  ahead of WP7, WP5, WP6 and WP4, admits single-level `MeshLod` surfaces, keeps `mesh_lods` compatible
  with `CookedDrawPath::Auto` / `Indirect` as well as `Direct`, and culls off-camera ordinary static
  `MeshPlacement`s and single-level surfaces from main-view forward, ambient-receiver and meshlet-cull
  work while keeping their Sun shadows, mirror secondary views, ray-tracing instances and C07 rigid
  motion history intact.
- [CREATOR WP7](CREATOR/DESIGN.md#ambient-and-material-occlusion-on-skygame-wp7), serialized after
  `COOKED-DRAW` WP8 so one builder edits `crates/thrum-asset-gpu` at a time, exposes ambient occlusion
  requests (including optional Mac Metal `HardwareFeature::RayQuery` and `Recipe::AppleTile` admission
  across windows, `Offscreen` and native sky captures when `AmbientOcclusionMethod::Traced` is
  requested) and completed-frame `AmbientOcclusionSelection` plus summed multi-pass AO GPU timing
  observation on `SkyGame` alongside an `"Ambient occlusion"` readout in `ProfileWindow` on Mac and
  Chrome. Under this seam ruling, WP7's builder also delivers every drained `FrameSample` in
  `thrum_app::web::WebShell` to `Game::observe_frame` in submission order without requiring
  `Game::frame_timing_demand() == Some(true)` ([`PLATFORM-RUNTIME-WEB`](PLATFORM-RUNTIME-WEB/DESIGN.md#completed-frame-game-observation-creator-wp7-seam),
  keeping profiler-off browser runs untimed), applies `clamp(material.surface.x * orm.r, 0.0, 1.0)` in
  `crates/thrum-render/src/shaders.rs` and gates `orm.gb` with
  `select(orm.gb, vec2(1.0), (material.flags.x & 1u) != 0u)` in `material_lighting.wgsl` and
  `wetness.rs` under [`ATMOSPHERE`'s forward light step](ATMOSPHERE/DESIGN.md#cooked-surface-material-occlusion-seam)
  so material occlusion (including ordinary greyscale cooked `*.linear.png` maps where `R = G = B = ao`)
  attenuates indirect ambient light only without altering roughness, metalness, direct Sun or local
  lights under C08, and adds `MeshPlacement::occlusion`, `MeshPlacement::occlusion_texture` (reusing
  `CONTENT-LOOP` WP11's cooked linear 2D mipmapped texture path on `orm_textures` binding 3 across
  rigid, skinned and foliage placements and setting bit 0 of `MaterialRecord.flags[0]`) and
  `CookedSurface.occlusion` in
  [`COOKED-DRAW`](COOKED-DRAW/DESIGN.md#material-occlusion-on-cooked-surfaces-creator-wp7-seam),
  keeping existing `CookedMaterial` struct literals and legacy `cooked_surface` hooks unchanged.
- [VEGETATION WP21](VEGETATION/DESIGN.md#canopy-shadow-continuity-across-small-steps-and-turns-wp21),
  immediately after WP11 and ahead of WP19, replaces planar `clip.w` depth in foliage band and
  impostor angular-size evaluation with 3D radial Euclidean distance `|world_pivot - eye|` and
  persistent Sun-caster hysteresis so close off-camera canopy trees never drop out across the
  `clip.w = 0.05` plane in a centimetre step or under camera turns. WP11 and WP19 align with that
  radial distance.
- [WATERS WP53](WATERS/DESIGN.md#rock-waterline-contact-at-reduced-gather-resolution-wp53), placed
  immediately after round-one WP41 and ahead of WP49 (leaving running WP36 unchanged),
  retains per-pixel opaque ray distances across `water gather`'s `2×2` footprint at
  `water.gather_resolution_divisor = 2` (`Preset::Medium` and `Preset::Low`) while shading submerged
  radiance once from the furthest valid sub-pixel, eliminating the moving dotted rim where flowing
  water meets an emergent rock without giving up the current or Medium's reduced gather shading cost.

## Track 13: what the story-led 2D game asked for

Added 19 December 2026. The owner asked that day for three demo games built on the SDK from outside the
engine, to find what Thrum lacks, and said of what they send back: "be careful to assess each feature request
and test to see if it belongs in the Thrum engine. Test this against whether it belongs in the game or in the
engine, use leading game engines as your reference for how to decide and lean on a planner to help you make
the call." The first batch is from the story-led 2D game, "Last Light at Gull Point", pinned at `08d8d3124`:
the first five of the twelve entries in its `ENGINE-FEEDBACK.md`.

### Where each request goes

A request is engine work when the leading engines ship it, or when it needs state that only the engine holds.
Each owning design gives the call beside what Godot, Unity, Unreal and Bevy do. No module is new.

| Entry | The request | The call | Answered by |
|---|---|---|---|
| 3 | 2D lights and darkness | **Engine.** Godot, Unity and Unreal ship 2D lights, and a game cannot add a pass before its sprites. Which lamps are lit, and what light means in play, stay the game's | `RENDER-2D` WP12 to WP14, with the SDK's calls under [ruling 5](#seam-rulings-for-render-2d) ([the call](RENDER-2D/DESIGN.md#what-the-story-led-game-asked-for)) |
| 3 | Values a game gives its shader, and the time | **Engine.** All four ship it | `RENDER-2D` WP15, under [ruling 6](#seam-rulings-for-render-2d) |
| 3, 4 | Cast shadows, normal maps, lights by layer, more blend modes, a shader or grade over the whole screen | **Engine, and not planned now.** The game asked for none of them once it has lights and a fade | `RENDER-2D`'s design names each and waits for a game to ask |
| 2 | Camera bounds, a dead zone, a lead and a shake | **Engine.** Godot's `Camera2D` and Unity's Cinemachine ship the rig, and it is state between pictures that the SDK already owns. How hard a shake is stays the game's | `GAME-SDK` WP99 ([the call](GAME-SDK/DESIGN.md#what-the-story-led-2d-game-asked-for-wp99-to-wp102)) |
| 1 | More than seven sprite sheets, and a report before the game starts | **Engine.** No leading engine counts a game's images. The SDK's cook packs a game's sheets, as Unity's Sprite Atlas does, and `RENDER-2D`'s eight slots stay | `GAME-SDK` WP100 |
| 4 | A fade and a flash over the whole screen | **Engine** for the fill, which all four give a game. **Game** for its timing, which a frame function sets from a clock | `GAME-SDK` WP101, over `GAME-UI`'s fill under [ruling 21](#seam-rulings-for-track-8) |
| 5 | Backdrop layers with parallax | **Engine**, narrowly: only Godot ships it. A layer must be placed from the view its picture is drawn with, which the rig settles after a game's frame functions have run. The layers and their art stay the game's | `GAME-SDK` WP102 |

Entries 6 to 17 came with [the second batch](#the-second-batch-from-all-three-games).

### Order, and what the game can use

`RENDER-2D` has no other open work package, so light starts as soon as its design is reviewed and is built
beside `GAME-SDK`'s queue. In `GAME-SDK` the camera and the sheets stand straight after the running WP85, and
the fill and the backdrops after frame inspection (WP79 and WP80) and WP47, which is part built. No running
work package's items changed.

| When this is Done | The game can |
|---|---|
| `RENDER-2D` WP13 | Make its storm night with one line and its lamps and ember with a component each, in place of a grid of dark sprites |
| `GAME-SDK` WP99 | Keep its camera inside the level, lead the ember and shake on thunder, in place of a `Focus` entity |
| `GAME-SDK` WP100 | Keep one sheet for each size of art, in place of merged sheets |
| `RENDER-2D` WP15 | Drive its scene shader from the game |
| `GAME-SDK` WP101 | Fade between chapters and flash for lightning, in place of a scaled black sprite |
| `GAME-SDK` WP102 | List its sky, headland and village as layers, in place of drawing them from the camera's centre |

### Interfaces (track 13)

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **2D light**: a 2D scene prepared as lit, and for each picture an ambient colour and a list of lights, with an unlit amount on any sprite row. A scene that is not lit prepares, draws and costs what it did | `RENDER-2D` → `GAME-SDK` | [RENDER-2D](RENDER-2D/DESIGN.md#10-light-and-darkness) |
| **Shader values**: two clocks, and one block of a game's own values for each picture, read by its sprite shader | `RENDER-2D` → `GAME-SDK` | [RENDER-2D](RENDER-2D/DESIGN.md#11-values-a-game-gives-its-shader) |
| **A fill over the whole output** | `GAME-UI`, by [ruling 21](#seam-rulings-for-track-8) → `GAME-SDK` | [GAME-SDK](GAME-SDK/DESIGN.md#a-fill-over-the-whole-screen-wp101) |

The camera rig, the packed sheets and the backdrop layers are inside `GAME-SDK`, over the 2D view, the sheet
product and the frame rows `RENDER-2D` already provides, and change none of them.

### The second batch, from all three games

Added 20 December 2026, on the same words of the owner. All three demo games are pinned at `08d8d3124`: the
story-led platformer (S), the systems game "Waterbearer" (W) and the swarm game "Emberline" (E). This batch
is S2's addendum and S6 to S17, W1 to W11, and E1 to E14. Each owning design gives the call beside what
Godot, Unity, Unreal and Bevy do. No module is new. E15 to E17 of the swarm game's file came later and are
[the third batch](#the-third-batch-from-the-swarm-game).

| Entries | The request | The call | Answered by |
|---|---|---|---|
| S2 addendum, W3, E12 | A following camera that is where it looks, in a test, a shot and a trace | **A bug** | `GAME-SDK` WP103 |
| S17, W11, E12 | A trace of a long recording, past scene changes; a recording a test started with `go_to` | **A bug** | `GAME-SDK` WP104 |
| S13, E10, S14 | A test's controls after it uses the screen; a track that should play once; `thrum shot`'s path | **Bugs** | `GAME-SDK` WP105 |
| S12, W2, W5, W9, E1 | A rule's numbers as floats on the screen; a colour as an art tool gives it | **Engine.** Every engine draws with the number its logic holds | `GAME-SDK` WP106 |
| W3, E3 | Zoom and an offset on the 2D camera | **Engine.** All four | `GAME-SDK` WP99, as its item 4 |
| E9 | Tiles drawn by the cells in view, outside the sprite budget | **Engine.** Every tile renderer in use | `GAME-SDK` WP56, rewritten and moved up |
| S6, W6, E2 | A style on interface text, images, a game's own fonts, text in the world | **Engine.** All four. **Game** for a fade or a roll over time | `GAME-UI` WP7 to WP9, under [ruling 6](#seam-rulings-for-game-ui) |
| S15, S16, W7 | Rectangles, lines, discs and rings; particle effects | **Engine.** All four draw shapes; three ship particles. **Game** for what an effect looks like | `RENDER-2D` WP16 and WP17, under [ruling 7](#seam-rulings-for-render-2d) |
| W1 | 2D rigid bodies with contact events | **Engine.** Three of the four ship it. In the first release by the owner's decision of 20 December 2026, "Yes, build them" ([decision 38](#owner-decisions)) | `SIM-2D` WP10 to WP13 |
| S7, W9, E5, E7, E11 | `Phase`, a bundle of parameters and `Me` in a frame function | **Engine.** The SDK's reference already lists all three | `GAME-SDK` WP107 |
| S8, W4, S10, E14 | Helper modules for rules; a clash of names; a catalog written without a launch | **A docs fix and clearer refusals**, and `thrum cook`. Shared code goes under `src/rules/`, held to the rules check | `GAME-SDK` WP108 |
| S17, W11 | Pictures at many ticks from one replay | **Engine** | `GAME-SDK` WP109 |
| S11, W8 | Shift, digits and punctuation; the pointer's place in the world | **Engine.** **Game** for what carries an aim to the rules | `GAME-SDK` WP110 |
| S9 | An enum in a content record | **Engine** | `GAME-SDK` WP111 |
| E13 | Several players on one machine and one screen | **Engine.** All four | `GAME-SDK` WP112, a trial, then WP113 |
| W9, E12, E8, W11 | `exp` on `Num`; recordings with checkpoints; frames of mixed sizes in a sheet; a replay under `thrum run` | **Not planned**, each with its reason in [`GAME-SDK`'s design](GAME-SDK/DESIGN.md#engine-or-game) | |

**Order.** Bugs first: `GAME-SDK` WP103 to WP105 stand straight after WP85, with WP106 behind them, ahead
of the first batch's WP99 and WP100. WP56 follows WP100. `GAME-UI` and `SIM-2D` have no other open work
package and `RENDER-2D`'s new two follow its WP15, so text starts as soon as its design is reviewed and is
built beside `GAME-SDK`'s queue. So do `SIM-2D` WP10 to WP12, since 20 December 2026, and its WP13 after
them ([ruling 5](#the-second-batch-from-all-three-games)). `GAME-SDK` WP107 to WP113 follow WP102. `RENDER-2D` WP12 and `VEGETATION`
WP9, which were being built, are unchanged.

**Seam rulings.** Each is built by the builder of the work package named, in files another module owns,
with the behaviour the owning design defines. No item, test assertion or retained reference of the owning
module changes, and a game that uses none of it builds and submits what it did.

1. **The SDK's words for text and images**: [ruling 6 for `GAME-UI`](#seam-rulings-for-game-ui).
2. **The SDK's words for shapes and particle effects**: [ruling 7 for `RENDER-2D`](#seam-rulings-for-render-2d).
3. **A game's music record, in `GAME-SDK` WP105** (`AUDIO`; the cook of a game's `Music` file in
   `thrum-cook`). A record with no `loop_from` cooks with no loop point, as
   [the SDK's sound chapter](../sdk/sound.md) says. The product's format and the player are unchanged: both
   already hold a track with no loop point.
4. **The cook store's wait, in `GAME-SDK` WP104** (`CONTENT-LOOP`; the store's lock in `thrum-cook`). A
   tool that finds the store locked by a live process waits for it, and takes the lock of a process that is
   gone. An addition: what a holder of the lock may do is unchanged.
5. **The SDK's 2D bodies, in `SIM-2D` WP13** (`GAME-SDK`; `crates/thrum`, a chapter under `docs/sdk`). The
   names are those [`GAME-SDK`'s entry](GAME-SDK/DESIGN.md#rigid-bodies-in-2d) gives, settled on
   20 December 2026 from WP10's trial, and what each must do is
   [`SIM-2D`'s](SIM-2D/DESIGN.md#through-the-sdk-wp13). The builder adds them and changes no name the SDK
   already has. A control function that takes its character's `Body2d` joins the rows of
   [`GAME-SDK`'s control table](GAME-SDK/DESIGN.md#5-players-actions-and-control) that are not run ahead,
   under the startup refusal that table already has. WP13 is in the build queue, after WP10 to WP12.

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **Tile rows by view**: a level's tiles reach the sprite pass as frame rows for the cells a picture's view covers | `GAME-SDK`, over `RENDER-2D`'s frame rows, which do not change | [GAME-SDK](GAME-SDK/DESIGN.md#a-level-draws-every-tile-it-has-within-a-limit-the-scene-sets-wp56) |
| **Styled text, images and fonts in `Ui`; text in the world** | `GAME-UI` → `GAME-SDK`'s `Ui` and `Draw2d` | [GAME-UI](GAME-UI/DESIGN.md#what-the-three-demo-games-asked-for-wp7-to-wp9) |
| **Drawn shapes and particle effects**, as frame rows of the one draw | `RENDER-2D` → `GAME-SDK`'s `Draw2d` | [RENDER-2D](RENDER-2D/DESIGN.md#12-drawn-shapes) |
| **Rigid bodies in 2D**: a step over the profile number, contacts as world state, contact events | `SIM-2D` → `GAME-SDK` | [SIM-2D](SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13) |

### The third batch, from the swarm game

Added 20 December 2026, on the same words of the owner. The swarm game "Emberline", still pinned at
`08d8d3124`, added E15 to E17 after the second batch was planned. All three are `GAME-SDK`'s:
[its design](GAME-SDK/DESIGN.md#what-the-swarm-game-asked-next-wp114-to-wp116) gives each call beside
what Godot, Unity, Unreal and Bevy do. No module is new, no interface between modules changes and no seam
ruling is needed: the pause, the screen's clock and the standard lobby are all inside `crates/thrum`.

| Entry | The request | The call | Answered by |
|---|---|---|---|
| E16 | A match stays paused while every player's pausing modal is open, and plays on when the last closes. Met: the match stood still for good | **Engine, and a bug.** The pause is world state only the engine writes, so only the engine can count who holds it. Unreal, the one of the four that shares a pause, keeps a list of pausers | `GAME-SDK` WP114 |
| E15 | A picture taken through `thrum mcp` after paused steps shows what a player would see, with no pile of lasting sprites | **Engine.** All four give a run with no display its frame time from its steps | `GAME-SDK` WP115 |
| E17 | A backdrop, title art and music behind the standard lobby | **Engine**, for letting a game's description reach the lobby's screen: in all four the first screen is the game's own scene. **Game** for the art and music. Rules in the lobby stay after the first release | `GAME-SDK` WP116 |
| E17 | A second description of one scene type is ignored without a word | **A bug.** Refused when the game starts | `GAME-SDK` WP116 |

**Order.** WP114 stands straight after WP103, which is being built. WP115 follows WP105 and WP116 follows
WP102. No running work package's items changed.

### The fourth batch, from River Gun

Added 23 December 2026. River Gun is a first-person shotgun hunt at River Bend, built on the engine's own crates and `SkyGame`, not on
the SDK, and pinned at `0dc4cb2d3` with two engine patches. On 22 December the owner asked for its gaps to go to the planner "for it to figure out". Each gap is
judged as the batches above were: engine work when the leading engines ship it, or when only the engine holds the state. No module is
new. Everything here is **later than the first release**, whose [40 places](NORTH-STAR.md) are unchanged, except what is already in it.

**What a first-person game needs**

| The gap | The call | Owner, and what was planned already |
|---|---|---|
| Camera roll | **Engine.** All four engines let a camera roll | New: `GAME-SDK-3D` WP28 |
| Models close to the eye | **Engine.** All four expose the near plane. Unreal and Godot also draw held things with their own field of view and depth | New: `GAME-SDK-3D` WP28, with [a held model](GAME-SDK-3D/DESIGN.md#4-follow-and-sequenced-3d-cameras-wp4-and-wp5-briefs-k1-and-k2) |
| A first-person starter | **Engine** for the walk and one held thing to copy. **Game** for the gun, its recoil and its springs. Scripted filming is planned as recordings, named views and camera sequences | `GAME-SDK-3D` WP3 for the walk, then WP28. Filming: `GAME-SDK` WP62 and WP109, `GAME-SDK-3D` WP5 |
| Normal and roughness maps on models | **Engine.** All four | Half planned: `CONTENT-LOOP` WP22 cooks normals and tangents, and nobody owned drawing them on a model. New: `COOKED-DRAW` WP15, under [the choices below](#choices-that-hold-for-the-fourth-batch) |
| Muzzle light | **Engine.** All four add and remove a light while the game runs. The renderer can already change its lamps for each picture, but `SkyGame` has no way in | Planned: `PARTICLES` WP3. `GAME-SDK-3D` WP28 hands it to an SDK game. Its shadow is `LIGHTING` WP8 |
| Smoke, sparks and impacts | **Engine** for the system, **game** for the look | Planned: `PARTICLES` WP1, WP3 and WP4. General rates and curves stay with [its later work](#left-for-a-later-planner-track-15) |
| A lens that bends and fringes, with dark edges and grain | **Engine.** Unity ships all four. Unreal, Godot and Bevy each ship some, and a way for a game to add its own full-screen stage | Fringing and dark edges: `POST-PROCESS` WP5. New: [WP9](POST-PROCESS/DESIGN.md#what-a-game-draws-in-the-chain-wp8-and-wp9) for the bend, the grain and a game's own stage |
| Motion blur, focus blur, eye adaptation | **Engine.** All four ship at least two | Planned: `POST-PROCESS` WP3 and WP2, and WP4, which is in the release |

**Sound**

| The gap | The call | Owner, and what was planned already |
|---|---|---|
| Treble lost with distance, for each voice | **Engine.** Unreal, Unity and Godot | Not planned: `AUDIO` WP8 muffles by a wall, and WP9 moves and pans. New: [`AUDIO` WP11](AUDIO/DESIGN.md#far-sounds-outdoors-wp11-a-heading) |
| Outdoor space | **Engine** for a shared echo and a send. **Game** for where the hills are | Not planned: `AUDIO` WP8's reflections belong to its two rooms. The same `AUDIO` WP11 |
| Sounds to start from | **Neither.** Files belong in `thrum-assets`, beside its plants | [The owner's choice](#the-owners-choice-from-the-fourth-batch) |

**Running it**

| The gap | The call | Owner, and what was planned already |
|---|---|---|
| Frame pacing on a busy Mac | Planned separately | `PLATFORM-RUNTIME-MAC` WP23 |
| A wrapped game loses the Apple renderer without a word | **Engine, and a bug**, larger than reported: asking for the governor never asks for the recipe it needs, wrapped or not | New: [`CREATOR` WP11](CREATOR/DESIGN.md#a-sky-game-gets-the-renderer-it-asked-for-or-is-told-why-not-wp11-a-heading) |
| Bloom with a pre-tone effect | **Engine, and a bug.** `POST-PROCESS` WP1 does not cover it | New, with items: [`POST-PROCESS` WP8](POST-PROCESS/DESIGN.md#what-a-game-draws-in-the-chain-wp8-and-wp9) |

**Building it faster**

| The gap | The call | Owner, and what was planned already |
|---|---|---|
| Kit and engine in step | **Kit.** Its one literal of the engine's `Material` should end in `..Zeroable::zeroed()`, which compiles today and takes any later field as zero, the neutral value for `transmission`. The SDK's calls hide the record | `thrum-environments`. Nothing for Thrum |
| A prebuilt engine | **Engine**, in another form. Unreal, Unity and Godot ship built engines. Rust can't link a library built by another compiler or with other features | New: `GAME-SDK` WP149, one build folder for each engine revision, shared by a person's games |
| A model viewer in the game's own light | **Engine.** Unreal, Unity and Godot show an asset under a chosen light | Not planned: `GAME-SDK` WP120 reads a model and draws nothing. New: `GAME-SDK-3D` WP29 |
| Guide pages for the sky and the scene kit | **Dropped.** `SkyGame` retires at `GAME-SDK` WP10, so a guide to it would be thrown away. The scene kit's guide is `thrum-environments`' | The 3D chapters: `GAME-SDK` WP4, WP17 and WP70, `GAME-SDK-3D` WP3 and WP9 |
| Ready-made hands and animals | **Neither**, as for sounds | [The owner's choice](#the-owners-choice-from-the-fourth-batch) |

Only this game needs its two-barrel handling, its 480 Hz springs, its pellets and its fitted lens values. They stay there.

#### Order of the fourth batch

After the release, in this order where builders are free:

1. **`POST-PROCESS` WP8.** It is the one gap that stops a game's frame, it is small, and WP2 and WP3 would build over it.
2. **`CREATOR` WP11.** Every Mac game on `SkyGame` that asks for the governor runs without it.
3. **`AUDIO` WP11**, whose module has nothing else open, and **`GAME-SDK` WP149**, which every later demo gains from.
4. **`COOKED-DRAW` WP15**, after `CONTENT-LOOP` WP22. `VEGETATION` WP8's bark waits for the same drawing.
5. **`GAME-SDK-3D` WP28 and WP29**, once the SDK's 3D camera exists (`GAME-SDK` WP4, WP17 and WP62).
6. **`POST-PROCESS` WP9**, after WP5.

Only `POST-PROCESS` WP8 has items. The others are headings, with their choices written down for the planner who gives them items.

#### Choices that hold for the fourth batch

- **The camera work goes into the SDK, not into `SkyGame`.** The renderer already takes any up direction and near plane. `SkyGame` retires, so River
  Gun keeps `engine/camera.patch` until it moves to the SDK's camera.
- **`COOKED-DRAW` WP15 draws a model's own maps, for standing and skinned models alike.** The normal comes from the cooked tangent frame of
  `CONTENT-LOOP` WP22, and follows the skin. Roughness and metalness come from one packed image in the glTF layout, multiplied by the material's
  factors, as the light step already reads it. It adds that image to the cook by a seam ruling its planner writes. WP2's projected
  rock detail stays as it is, and a model with no maps draws the bytes it drew.

#### What River Bend needs before 22 January

**No gap here needs one of the 40 places.** Two of them reach River Bend, and both are work for place 37, the valley project's own:

1. **Its `Material` literal** doesn't compile on the release engine. It is the same kit code, and the one-line change above fixes it.
2. **Its Mac window runs on the portable recipe, with TAAU and no governor.** Its program wraps `SkyGame`, states no recipe and defaults to `taau`. It can change
   that with no change in Thrum: ask for an optional hardware feature, prefer the Apple tile recipe when that is on, and choose `governor`. Whether that
   is faster there has not been measured, so `BENCHMARKS` WP10 should measure River Bend on both recipes before its answer on speed is final.
   If the owner would rather have the engine do it, `CREATOR` WP11 can take one of the three kept places, 38 to 40, as a speed fix.

Bloom's bug doesn't reach the release: River Bend's own look is drawn before reconstruction, and nothing in the three scenes draws before tone. Only the two
diagnostic overlays do, [water's and the clouds'](POST-PROCESS/DESIGN.md#what-a-game-draws-in-the-chain-wp8-and-wp9), so a tester must turn bloom off to use them.

#### The owner's choice from the fourth batch

River Gun made about 130 sounds, a pair of rigged hands and its ducks itself, and that took most of its time. Shared packs would save the next
game that time. Making or buying one needs the owner's yes, so nothing is planned. The choices, for sounds and for models:

- **Share River Gun's own**, reviewed and released through `thrum-assets` under its MIT terms. It is the smallest step. The owner has already found fault with some of the
  sounds, and with how the gloves read at dusk, so those need another pass first.
- **Make a pack** for the purpose: water, wind, birds, insects, footsteps and handling, or hands and a few animals.
- **Buy or license one.** The licence decides whether it can ship in a public repository.
- **Neither**, and each game goes on making its own.

The planner recommends sharing River Gun's sounds first, because every outdoor game needs them.

## Track 14: lighting and the camera, as one design

Added 20 December 2026. The owner, in chat that day:

> I think we're post V1 already. Let's get GI in now and just start fleshing out and polishing up Thrum. Please
> look at each of these feature requests holistically. Assess what fits in a modern powerful game engine,
> compare it to how unreal and unity or other major engines implement it and build in a cohesive design.
> Rejecting a feature as something the game will need to develop is a viable answer.

The requests came from a Codex session working on water, air and weather (branches `codex/crossing-*`), which
found five things missing from the general 3D renderer and asked for the renderer's existing coverage to be
checked. [The decision](../design/decisions/LIGHTING-AND-CAMERA.md) holds the design in one page, the
comparison with Unreal, Unity, Godot and Bevy for each request, what a game builds itself, what the engine
does not build, and the coverage check. This section is what it asks of modules.

### Where each request goes (track 14)

| Request | The call | Answered by |
|---|---|---|
| 1. Local diffuse bounce or probe GI behind C08's query | **Engine.** A screen-space bounce on every device and a probe volume lit by rays, with no bake needed. Optional baked and hybrid lighting came into scope later that day ([track 15](#track-15-creative-development-and-first-class-3d-physics)) and changes nothing here | `LIGHTING` WP1, WP2 and WP5; `RAY-TRACING` WP11 for rays where a device has none |
| 2. Bloom, a grading LUT with identity, depth of field, motion blur, chromatic aberration, vignette | **Engine**, as one chain after reconstruction. **Game:** what is in focus, and blending looks between places | `POST-PROCESS` WP1, WP2, WP3 and WP5 |
| 3. A subsurface or thin-translucent material, leaves included | **Engine** for thin translucency now. **Engine, later,** for thick subsurface, as a heading that waits for a close-up that needs it | `LIGHTING` WP3; WP7 a heading. `VEGETATION` adopts it for plants in a work package a later planner writes |
| 4. Scene-luminance eye adaptation beside the incident meter | **Engine.** A third meter that writes the view's one exposure sample, bounded about the incident meter where a game asks | `POST-PROCESS` WP4 |
| 5. Glossy screen-space reflections on wet surfaces and smooth metals | **Engine.** Marched in the light step against the last frame. Wet ground needs no change of its own | `LIGHTING` WP4 |
| The coverage check | Two gaps beyond the five: a lamp casts no shadow without rays, and mist in a room is lit by the open sky | `LIGHTING` WP8 (held for the visual battery Codex session) and `ATMOSPHERE` WP32 (heading) |

### Why two new modules

A module is what one builder can work on without touching another's files. The three lighting requests all
change the forward shader's light step and the light group's bindings and would move the same exact baselines,
so they are one module and built in order: `LIGHTING`. The camera's effects share one input, one place in the
frame and one set of values, in files the lighting work does not open: `POST-PROCESS`. `ATMOSPHERE` keeps the
sky, the Sun and ambient occlusion, `RAY-TRACING` keeps rays, and `APPLE-PRESENTATION` keeps reconstruction,
the exposure sample, the display's tone response and the governor; each was considered as the owner and each
is either finished, held with the weather, or owns a contract that this work must leave alone.

### Modules and what each owns (track 14)

| Module | Owns (state and code) | Design |
|---|---|---|
| `LIGHTING` | The global illumination and reflections requests and what they resolve to; the bounce output of the screen-space gather; the probe volume; the last frame's scene colour and depth kept for reflections; the reflection march; the closures of the light step beyond the first; the lamp shadow maps and selection in [WP8](LIGHTING/DESIGN.md#lamp-shadows-without-rays-wp8); their quality settings, presets and governed values; the lighting example | [Design](LIGHTING/DESIGN.md) |
| `POST-PROCESS` | The camera chain between reconstruction and the display pass: its request, stages and images; camera effects values; the scene-luminance meter and its adaptation; the grade's table; the lens text composed into the display pass; their quality settings and presets | [Design](POST-PROCESS/DESIGN.md) |
| `RAY-TRACING`, added | Ray batches and the compute tracer: the mesh and scene hierarchies, the traversal, and the selection between ray providers | [Design](RAY-TRACING/DESIGN.md#the-compute-tracer-wp11) |

### Order, and what is seen (track 14)

`LIGHTING` and `POST-PROCESS` build side by side after `LIGHTING` WP1, which makes the example scene both use.
Nothing is on by default: a scene asks, and whether the showcase turns any of it on is the owner's after each
module's last record.

| Step | Work package | What can be seen | Where |
|---|---|---|---|
| 1 | `LIGHTING` WP1 | Shade tinted by the sunlit ground and walls beside it | Mac and Chrome |
| 2 | `LIGHTING` WP2 ∥ `POST-PROCESS` WP1 | A room lit through its door; bright things bloom | Mac; Mac and Chrome |
| 3 | `LIGHTING` WP3 ∥ `POST-PROCESS` WP2 ∥ `RAY-TRACING` WP11 | Light through leaves; a sharp subject on a soft background; rays in Chrome | Mac and Chrome |
| 4 | `LIGHTING` WP4 ∥ `POST-PROCESS` WP3 | Wet ground and metal mirror the scene; fast things streak | Mac and Chrome |
| 5 | `LIGHTING` WP5, then WP6 | The room lit in Chrome; lighting presets and their cost | Chrome; both |
| Held | `POST-PROCESS` WP4, WP5, then WP6 | The picture adapts indoors; the grade, vignette and fringing; the whole camera together | Mac and Chrome, once the lead lifts the hold |

Step 1 starts once the lead lifts the build hold on `LIGHTING` WP1 that
[ruling 7](#seam-rulings-for-track-14) records.

### Seam rulings for track 14

1. **The screen-space bounce is a second output of `ATMOSPHERE`'s occlusion gather** (`LIGHTING` WP1;
   `synthetic/screen_occlusion` and its history). One search of the depth buffer serves both. `ATMOSPHERE`
   keeps the pass, the occlusion request, the method a scene resolves and the value, and the value is the same
   with the bounce on as off. `LIGHTING` owns the bounce's output, its history and its read in the light step.
   A scene with the bounce and no screen-space occlusion runs the pass for the bounce alone.
2. **A ray hit takes its indirect light from the query** (`LIGHTING` WP2; `raytrace/hit_radiance.wgsl`).
   [The radiance at a hit](RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8) lit a hit with "the sky's diffuse
   light at the normal". That term becomes the scene's composed indirect-light query by position, with no
   pixel answer: the probe volume where a scene has one, and the sky's diffuse light where it has not, so a
   scene without probes returns the bytes it returned. `RAY-TRACING` keeps the function. `WATERS` WP39, its
   other caller, is not built and changes nothing; its reflections show bounced light when it is.
3. **Ray providers** (`LIGHTING` WP2 and `RAY-TRACING` WP11). A module's compute pass sends a **batch** of
   rays through one entry of `RAY-TRACING`'s `raytrace` module and takes the radiance at each hit. `LIGHTING`
   WP2 adds the entry with hardware ray queries as its one provider. `RAY-TRACING` WP11 adds the compute
   tracer as the second, and the capability registry selects: hardware where the device generation enabled
   ray queries and the recipe lists ray effects, the compute tracer elsewhere. The same tests run against
   both. **No per-pixel ray effect resolves to the compute tracer**: traced Sun shadows, lamp shadows, traced
   occlusion and water's reflection by ray resolve as they do today, and where rays cannot run in hardware a
   scene draws shadow maps and screen-space occlusion, as row 32 says.
4. **A cooked surface carries the translucent closure's values** (`LIGHTING` WP3; `thrum-asset-gpu`'s
   placement, material record and `material.wgsl`). A placement's transmission amount and colour and
   `CookedSurface.transmission` reach the light step by the route material occlusion took under
   [the cooked surface seam](COOKED-DRAW/DESIGN.md#transmission-on-cooked-surfaces-lighting-wp3-seam).
   `COOKED-DRAW` keeps the cooked material. Every existing literal and hook compiles and draws its bytes.
5. **The camera chain sits between reconstruction and the display pass, and the scene meter writes the one
   exposure sample** (`POST-PROCESS`; C07 gained the lines). The chain reads the reconstructed scene-linear
   image and the frame contract's depth and motion, writes to no history and adds nothing to the contract.
   WP1 to WP3 change only which image the display pass reads. WP5 composes chromatic aberration, vignette and
   the grade into the display pass ahead of its tone response; the tone responses, the EDR transform and the
   encoding keep their text and their owners, and a display pass with none composed is today's, byte for byte.
   WP4 adds the scene-luminance meter as a third mode of the exposure resolve; the fixed and incident modes,
   the low-light response and the overcast adaptation keep their text and results.
6. **The sky kit gains a request for each capability, written by the work package that builds it**
   (`crates/thrum-app/src/sky.rs`, `CREATOR`'s until `GAME-SDK` WP10). Each is off unless set, validated when
   set and reported with what it resolved to, as `with_ambient_occlusion` is. What a game written against the
   SDK says is `GAME-SDK` WP118's, a heading.
7. **Holds for the Codex session working on water, air and weather.** It asked that `WATERS` WP41 and its
   consumers be preserved, module holds kept, and file overlap agreed with it before building. This track
   changes no work package, item or `depends_on` of `WATERS`, `CLOUDS`, `SEA`, `RIVERS`, `PUDDLES`,
   `ENVIRONMENT` or `PARTICLES`, and writes nothing in their plan folders, because the session's branches
   change `WATERS`' and `CLOUDS`' designs and plans. No work package of this track edits a file under
   `crates/thrum-water`, `crates/thrum-sea`, `crates/thrum-clouds`, the water, river, rain and cloud model
   crates, `examples/water` or `crates/thrum-render/src/atmosphere`. Three overlap the session's files and
   wait on a hold the lead lifts by reopening them: `POST-PROCESS` WP4 (the exposure resolve and the sky
   kit's exposure, which the session's weather exposure reads), WP5 (the display shader, where its filmic
   response is landing) and WP6, which closes the module after them. `ATMOSPHERE` WP32 (the view volume) is
   a heading with no items and waits the same way. `LIGHTING` WP1 to WP4 overlap the session's files too:
   they edit the forward light step that the session reshaped in `33d0b7320` and still works in, which is
   `shaders.rs`'s opaque and environment compositions, `opaque_radiance` and `material_lighting.wgsl` under
   `synthetic/forward`, `ambient_indirect` and `AmbientResponse` under `synthetic/raytrace` and
   `synthetic/forward/ambient_output.wgsl`, the Sun path files and `synthetic/scene_source.rs`.
   [`LIGHTING`'s design](LIGHTING/DESIGN.md#files-shared-with-the-codex-session-and-the-hold-on-wp1) lists
   them and says how the query composes with the session's occlusion loss. `LIGHTING` WP1 waits on the lead's
   build hold `crossing-frame`, which the lead lifts with `human unhold`, and the rest of `LIGHTING`,
   `POST-PROCESS` WP1 and `RAY-TRACING` WP11 start after it. Two more files the session's
   filmic branch changes are touched additively by work that is not held, and each such work package's note
   says to build on a `main` that has that branch: `crates/thrum-app/src/sky.rs` (every request method of
   ruling 6) and `synthetic/display.rs` (`POST-PROCESS` WP1's change of the display pass's input).
8. **What reads the environment as a source keeps doing so.** A medium and water's own optics read the
   environment's products by direction (C08). The air, the clouds, water, spray and particles are not lit by
   the probe volume or the bounce in this track.

### Interfaces (track 14)

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **Global illumination**: a scene's preparation takes it as off, `Screen` or `Probes`, resolved to one method before anything is allocated; the light step's indirect-light query answers from it, each direction once | `LIGHTING` → the forward light step, every forward contributor through the lent light step, `RAY-TRACING`'s hit | C08, [LIGHTING](LIGHTING/DESIGN.md#the-indirect-light-query-and-each-direction-answered-once) |
| **Reflections**: a scene's preparation takes them as off or `Screen`; the query's glossy answer | `LIGHTING` → the forward light step | [LIGHTING](LIGHTING/DESIGN.md#screen-space-reflection-wp4) |
| **Local reflections** for opaque receivers, independently selectable with or without Screen. The scene supplies reflection probes and capture geometry. The glossy query spends each direction once in ray, screen, local, environment order | `LIGHTING` WP20 → the forward light step, held for the visual battery Codex session outside the first release | C04, C08, [LIGHTING](LIGHTING/DESIGN.md#local-reflections-without-rays-wp20) |
| **Direct lamp visibility** for the main view. Off, Maps or PreferTraced. The last uses the existing traced operation when admitted and maps otherwise. The legacy traced request keeps its original fallback | `LIGHTING` WP8 → the forward light step | C04, C08, [LIGHTING](LIGHTING/DESIGN.md#lamp-shadows-without-rays-wp8) |
| **The thin translucent closure**: a transmission amount and colour on a surface | `LIGHTING` → `COOKED-DRAW`'s material and hooks, the scene's material records; later `VEGETATION` | C08, [LIGHTING](LIGHTING/DESIGN.md#the-thin-translucent-closure-wp3) |
| **Ray batches**: a bounded list of rays from a compute pass, and the radiance at each hit, from whichever ray provider the registry selects | `RAY-TRACING` → `LIGHTING` | [RAY-TRACING](RAY-TRACING/DESIGN.md#the-compute-tracer-wp11) |
| **The camera chain**: a scene names its stages when prepared, and a view takes camera effects values with each picture | `POST-PROCESS` → hosts and the sky kit; later `GAME-SDK` | C07, [POST-PROCESS](POST-PROCESS/DESIGN.md#the-chain-and-its-order) |
| **The scene-luminance meter**: a third meter of the camera's exposure request, writing the view's exposure sample | `POST-PROCESS` → the exposure resolve; `APPLE-PRESENTATION` keeps the sample | C07, [POST-PROCESS](POST-PROCESS/DESIGN.md#the-scene-luminance-meter-wp4) |

### Left for a later planner (track 14)

- **`VEGETATION`**: its plants take the thin translucent closure. A builder is on its WP20, so this track
  wrote nothing in its folder. Plan it after `LIGHTING` WP3.
- **`RENDER-2D`**: bloom, the grade and the lens stage on a 2D view, when a 2D game asks. A builder is on
  its WP14, and its design already waits for a game.
- **`WATERS`, `CLOUDS`, `PUDDLES`, `PARTICLES`**: nothing to plan. Ruling 8 says why, and ruling 7 why their
  logs carry no line from this track.
- **`GAME-SDK` WP118**, **`LIGHTING` WP7 and WP9** and **`ATMOSPHERE` WP32** are headings.
  [Track 15](#where-each-candidate-goes-track-15) names what each is developed against (the brief's K3, F4,
  L4 and L3) and adds `LIGHTING` WP10 to WP17 as headings. L1 now has items in `LIGHTING` WP8.
- **Baking.** Excluded when this track was written. The owner brought optional baked and hybrid lighting
  into scope on 20 December 2026 ([decision 94](#owner-decisions)). No work package of this track depends
  on it, and [ruling 5 of track 15](#seam-rulings-for-track-15) says how the two meet.

## Track 15: creative development and first-class 3D physics

Added 20 December 2026. The owner, as the lead gave it: "Ok fold this all into the orchestrator plan". What
is folded in is the owner's requests of that day and decisions 10 to 13 of
[the vision and scope document](VISION.md#decisions), with the reviewed proposal that maps them to work,
[the creative development brief](../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md). The owner's words, from the
vision:

> We want to push hard on making this AI first and AI native. Trying to get that workflow working as FAST as
> possible so designers can work with their agents and iterate at incredible speed around concepts and
> ideas. Getting feedback both in a playable game but also in terms of balance simulations and simulated
> play tests, etc.

> 3D rigid-body dynamics - no let's get this in. we need to build for 3d as a first class citizen and do it
> now. Same for rag dolls and all the rest.

> Yes, let's get baked and hybrid lighting into the plan as well. Dynamic by default and let the agents bake
> where it makes sense. I don't want baking to slow down the development experience at all.

> I'm going to keep the character work going in it's own repo for now. Let's just have a plan for how to
> birng this together. Let's not do any work on environements for now if we don't have to. It sounds like
> we've got more than enough to do in the engine.

The brief proposes 132 engine work packages under draft labels (R1, H3 and so on) and ten more for a later
creation-tools integration. This track gives every one of the 132 a module and a route to delivery, starts
the first of them, and schedules none of the ten.

### Why seven new modules, and no eighth

A module is what one builder can work on without touching another's files, and each kind of state has one
module in charge of it. Each of the seven owns state, code or a builder lane that no existing module does:

| Module | Owns (state and code) | Why it is not an existing module's | Design |
|---|---|---|---|
| `DYNAMICS-3D` | Bodies with mass, a pair's contacts, joints, what sleeps, wheel forces and broken bonds, in 3D; the physics step; `thrum-dynamics3d` | `SIM-3D` has no world state by design and its queries are finished and depended on. A solver beside them leaves every retained vector alone | [Design](DYNAMICS-3D/DESIGN.md) |
| `DEFORMABLES` | Particles and constraints of ropes, cloth and soft bodies; `thrum-deformables` | A different solver from rigid bodies, with a presentation tier no rule reads. One builder can work on it while another builds contacts and joints | [Design](DEFORMABLES/DESIGN.md) |
| `LIGHT-BAKING` | Bake jobs, scene snapshots, bake products and their coverage records; `thrum-lightbake` and its worker | It must be something nothing depends on. Inside `LIGHTING` the baker would sit in the crate every scene links | [Design](LIGHT-BAKING/DESIGN.md) |
| `PLAY-REVIEW` | Takes, markers, variants and the review pages; `thrum-review`; its folder of the tool | `GAME-SDK` has sixty work packages queued and one builder. The owner asked for this "as FAST as possible", and it is a separable concern over the SDK's recordings | [Design](PLAY-REVIEW/DESIGN.md) |
| `PLAYTEST` | Scenarios, trials, sweep reports and players; `thrum-playtest`; the course game; its folder of the tool | As above. It needs no window, renderer or device, so it shares no file with review | [Design](PLAYTEST/DESIGN.md) |
| `BENCHMARKS` | Benchmark records and comparisons; `thrum-bench`; the driver; its folder of the tool | `V1-FRAME-COST` measured one valley and is closed. `GATE-TIME` times the merge check. Neither times a game maker's loop | [Design](BENCHMARKS/DESIGN.md) |
| `GAME-SDK-3D` | The 27 game-facing 3D starters, follow and sequenced cameras, workflow/save/controller trials and five proving scenes (`WP1` to `WP27`, formerly `GAME-SDK` WP121 to WP147), and WP28 and WP29 from [River Gun](#the-fourth-batch-from-river-gun); dedicated submodules/tests in `crates/thrum`, starter templates under `tools/thrum-cli/templates/<starter>/` and 3D chapters in `docs/sdk/` | Asked whether WP121 to WP147 should go into a second module or stay in `GAME-SDK`'s queue, the owner answered `"Second module"` (22 December 2026), making them schedulable in parallel with `GAME-SDK` under [ruling 9](#seam-rulings-for-track-15) | [Design](GAME-SDK-3D/DESIGN.md) |

**`CREATION-TOOLS` is not a module.** [Decision 13](VISION.md#decisions): "Build the engine first.
Characters continues independently in its own repository. Leave Thrum Environments as it is." Its ten
proposed work packages are [roadmap only](#roadmap-only-the-creation-tools-track-15). It has no row, no
folder and no done-when file, and nothing depends on it.

### What existing modules gain (track 15)

| Module | Items now | Headings | What changes in its design |
|---|---|---|---|
| `SIM-3D` | WP7, a test car's wheels on a course, ahead of WP6 | WP8, a character among bodies | The exclusion of rigid bodies now points at `DYNAMICS-3D`. The module still has no mass and no world state |
| `ANIMATION` | WP12 the ragdoll rig, WP13 a native human rig, WP14 a head's shape weights, ahead of WP5 | WP15 to WP21 | Faces and ragdolls leave "not built" and become mechanisms 11 to 13 |
| `CONTENT-LOOP` | WP25 breakable models and WP26 lightmap layout, ahead of WP23 | WP27 to WP32 | Two sections. The ordinary cook's bytes and keys are unchanged |
| `GAME-SDK` | WP119 the tool's command table and WP120 what Thrum can cook and inspect, after WP115 (plus WP35's items on 22 December) | None added here; the 27 later work packages (formerly WP121 to WP147) moved to [`GAME-SDK-3D`](GAME-SDK-3D/PLAN.md) as `WP1` to `WP27` | O15 and O16, [pointer and collision rules](GAME-SDK/DESIGN.md#the-later-work-packages-wp121-to-wp147). Every "no rigid bodies in 3D" of the first-release scope is marked superseded |
| `LIGHTING` | None. WP1 to WP6 keep their items and their order | WP10 to WP17, with WP7 and WP9 as they stood and WP8 now detailed for the battery | The exclusion of baking becomes "nothing waits for a bake", with the rule for answering each contribution once |
| `SIM-2D` | None | None | Two sentences that said rigid bodies in 3D stay out |
| `AUDIO` | WP7 (S1) | WP8–WP10 (S2–S4) | One mix routes speech, effects and layered music, then adds room paths, spatial sound and voice priority |
| `GAME-UI` | None | WP10 (U1) | One semantic layout across languages and scales |
| `HOST` | None | WP6 (U5) | Local recovery of a bounded failure report |
| `SESSION` | None | WP11 (H27) | Correction and rejoin with joint and sleep state |
| `COOKED-DRAW` | None | WP10–WP12 (D2, M1, F5) | Submitted primitive attribution, layered edits and per-actor face detail |
| `APPLE-TILE` | WP20, for D1 | None | The graph retains the winning sample for a requested view |
| `T2-CAPTURE` | WP6 (D1) | None | Depth and identity travel with one submission |
| `TERRAIN` | None | WP6 (D3) | Resolve the actual stitched triangle |
| `VEGETATION` | None | WP22 (D4) | Pin the drawn plant through wind and detail changes |
| `SCENE-VIEWS` | None | WP6 (D6) | Resolve the mirror sample separately |
| `APPLE-PRESENTATION` | None | WP31 (D8) | Read motion validity before reconstruction |
| `CREATOR` | WP9 (D9) | None | Attribute overlapping and fused work on the completed frame |
| `CULLING` | None | WP5 (D10) | Report decisions by kind, stage and view |

### Order, and what can start (track 15)

Every work package below with items starts once its module's design is reviewed. Each row is a short
stretch. A planner writes the next stretch of a module when its last work package with items is being
built, from what the built work found.

| Stretch | Work packages, side by side | What can be seen or done |
|---|---|---|
| **Sound and profiling** | `AUDIO` WP7 ∥ `CREATOR` WP9 (the latter after `GAME-SDK` WP85) | The offline mix isolates speech over a music transition. The profiler separates exclusive, shared and missing time |
| **First physics** | `DYNAMICS-3D` WP1 ∥ `ANIMATION` WP12 ∥ `SIM-3D` WP7 ∥ `DEFORMABLES` WP1 ∥ `CONTENT-LOOP` WP25 | A crate falls and is struck under each candidate solver and one is chosen; a skeleton's ragdoll rig is drawn over it; a car's wheels read a course; a strand, a patch and a block hold their shape; a wall is cooked into pieces |
| **First creative tools** | `PLAYTEST` WP1 ∥ `BENCHMARKS` WP1 ∥ `GAME-SDK` WP119 then WP120 ∥ `ANIMATION` WP13 then WP14 | A course flown on any number of workers with the same result; the edit loop timed stage by stage; an agent asks what Thrum can cook; a human rig and a head evaluate as their sources say |
| **Lighting in parallel** | `LIGHT-BAKING` WP1 ∥ `CONTENT-LOOP` WP26, beside `LIGHTING` WP1 to WP6, which do not wait | A bake job is stalled, crashed and starved while a cook, a run, a capture and a quit all complete; a model gains lightmap coordinates outside the ordinary cook |
| **Copyable markers** | `PLAY-REVIEW` WP1 then WP2, after `GAME-SDK` WP119 | A turn is kept across sessions; a designer copies a marker at tick 12 and another session resolves it |
| **Submitted views** | `APPLE-TILE` WP20 after WP19, then `T2-CAPTURE` WP6 | A reader can identify the surface seen through a cutout before and after a resize |
| **Then** | `DYNAMICS-3D` WP2, the body calls tried in two programs; `PLAYTEST` WP2, three settings compared on paired seeds; `GAME-SDK-3D` WP1 (after `PLAY-REVIEW` WP2), WP2 (after `GAME-SDK` WP48), WP3 and WP4 (after `GAME-SDK` WP17) | The SDK's 3D body calls are read by a reviewer before anything is built on them; a balance report with its uncertainty; the 2D stack's marked failure replayed under changed friction, a save migrated across an asset rename, and the first-person starter and doorway follow camera |
| **Next, as headings** | `DYNAMICS-3D` WP3 to WP6 from WP1's decision; `ANIMATION` WP16 after joints; `PLAY-REVIEW` WP3 and WP4; `PLAYTEST` WP3; `BENCHMARKS` WP2; `GAME-SDK-3D` WP5 to WP27 | The playable workshop; a fall down steps; a comparison played in the browser; a failing seed opened and taken over; the largest avoidable wait named; the remaining starters, cameras and five proving scenes |

`GAME-SDK` WP119 and WP120 stand after WP115 and ahead of WP106. That puts two work packages in front of
the demo games' requests, by the owner's words for this workflow, "as FAST as possible". `SIM-3D` WP7 and
WP8 stand ahead of WP6, which waits for the forest, so the early physics work has a start the racer does
not hold. `CONTENT-LOOP` WP25 and WP26 stand ahead of WP23, which waits for `GAME-SDK` WP86.

The forest showcase still precedes the racer. No work package of this track reopens a completed item,
lifts a hold, publishes content or changes [the V1 exit](VISION.md#the-milestones).

### Where each candidate goes (track 15)

All 132 draft labels of the brief, in its order. **Items**: the work package has done-when items now
(25, plus later stretches planned inside each module). **Heading**: it is named in its module's plan with
an ID that will not change, and a planner writes its items when its stretch comes (95). **Heading that
stood**: an existing heading already covered it (5).
**Left** means a [held producer](#left-for-a-later-planner-track-15) with no ID yet (7).
That gives 125 outcomes with IDs across the module plans (`GAME-SDK`'s former WP121 to WP147 are now
`GAME-SDK-3D` WP1 to WP27). The ten deferred trials are separate.
`After` gives the brief's prerequisites using plan IDs wherever assigned. Within a module the
queue sets the order. When adding items, put cross-module prerequisites in `depends_on`.

**Play review and sharing.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| R1 | A turn an agent tried is kept: closed and reopened, refused if altered, and pinned turns outlive the storage budget | `PLAY-REVIEW` WP1 | Items | `GAME-SDK` WP119, `GAME-SDK` WP13, `GAME-SDK` WP92, `CONTENT-LOOP` WP6 |
| R2 | A designer copies a short marker for a moment of play, and any agent with the project finds the same frame from another session | `PLAY-REVIEW` WP2 | Items | `PLAY-REVIEW` WP1, `GAME-SDK` WP32 |
| R3 | A designer plays, pauses, scrubs and compares a recorded turn in the browser, and copies a marker from it | `PLAY-REVIEW` WP3 | Heading | `PLAY-REVIEW` WP2, `PLAYTEST` WP1, `T2-CAPTURE` WP0, `T2-CAPTURE` WP1 |
| R4 | Three steering variants are saved, replayed under their own rules and rerun on the same inputs, and yesterday's playable version comes back without touching source | `PLAY-REVIEW` WP4 | Heading | `PLAY-REVIEW` WP3, `GAME-SDK` WP30, `GAME-SDK` WP90 |
| R5 | A designer flies a free camera through a recorded 3D moment and asks what a pixel is | `PLAY-REVIEW` WP8 | Heading | `PLAY-REVIEW` WP3, `GAME-SDK` WP62, `GAME-SDK` WP94, `GAME-SDK` WP95, `GAME-SDK` WP96 |
| R6 | A playtest is handed over as a local link and a clean export that both start without a checkout | `PLAY-REVIEW` WP5 | Heading | `PLAY-REVIEW` WP3, `GAME-SDK` WP27 |

**The missing 3D observations.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| D1 | Depth and identity are kept for the submitted view | `T2-CAPTURE` WP6 | Items | `T2-CAPTURE` WP0, `T2-CAPTURE` WP1, `APPLE-TILE` WP20, `APPLE-PRESENTATION` WP5 and WP18, `CONTENT-LOOP` WP6 |
| D2 | A submitted primitive names its cooked placement, surface and normal | `COOKED-DRAW` WP10 | Heading | `T2-CAPTURE` WP6 |
| D3 | A picked ground pixel names its tile, level, triangle and surface | `TERRAIN` WP6 | Heading | `T2-CAPTURE` WP6, `TERRAIN` WP5 |
| D4 | A windblown plant is pinned and names its primitive, detail and allocation | `VEGETATION` WP22 | Heading | `T2-CAPTURE` WP6, `TERRAIN` WP6 |
| D5 | Wet coverage and the water reflection are read at a point | `WATERS` | Left | `T2-CAPTURE` WP6 |
| D6 | A reflected-only object and the mirror's contribution are identified | `SCENE-VIEWS` WP6 | Heading | `T2-CAPTURE` WP6, `SCENE-VIEWS` WP5 |
| D7 | The Sun's depth and caster are identified on the main submission | `ATMOSPHERE` | Left | `T2-CAPTURE` WP6 |
| D8 | Motion validity tells a still object from missing history | `APPLE-PRESENTATION` WP31 | Heading | `T2-CAPTURE` WP6, `APPLE-PRESENTATION` WP2 |
| D9 | Timed passes are attributed to the system that owns them | `CREATOR` WP9 | Items | `GAME-SDK` WP85 |
| D10 | Visible and rejected counts are returned by kind | `CULLING` WP5 | Heading | `COOKED-DRAW` WP10 |
| D11 | A game reports each live allocation once, by product and owner, through staging and eviction | `CONTENT-LOOP` WP32 | Heading | `CONTENT-LOOP` WP13 |

**Balance and autonomous playtests.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| P1 | A course with wind is flown many times with no window, in any order and on any number of workers, and each seed gives the same result | `PLAYTEST` WP1 | Items | `GAME-SDK` WP12, `SIM-2D` WP5 |
| P2 | Three steering settings are compared on the same seeds: overshoot, settling time, their spread and what failed | `PLAYTEST` WP2 | Items | `PLAYTEST` WP1 |
| P3 | The failing seed opens in the playable game, the designer takes over before the failure, and the failure becomes a test | `PLAYTEST` WP3 | Heading | `PLAYTEST` WP2, `PLAY-REVIEW` WP2 |
| P4 | Scripted, random and hesitant players find a missed jump and cut it to the shortest input that still fails | `PLAYTEST` WP4 | Heading | `PLAYTEST` WP1 |
| P5 | A goal-directed walker maps what can be reached, what was tried and what is blocked | `PLAYTEST` WP5 | Heading | `PLAYTEST` WP4, `NAVIGATION` WP7 |
| P6 | A search finds a dominant strategy within a fixed budget, checked on seeds it never saw | `PLAYTEST` WP6 | Heading | `PLAYTEST` WP2 |
| P7 | A two-seat encounter is repeated with swapped seats, delay, loss and a reconnect | `PLAYTEST` WP7 | Heading | `PLAYTEST` WP3, `SESSION` WP2, `SESSION` WP3, `GAME-SDK` WP31 |
| P8 | A player that sees only the screen shows whether a prompt can be found | `PLAYTEST` WP8 | Heading | `PLAY-REVIEW` WP3, `GAME-SDK` WP32 |
| P9 | A balance report links its numbers to the median run, a failure and an outlier, each playable | `PLAY-REVIEW` WP6 | Heading | `PLAYTEST` WP3, `PLAY-REVIEW` WP4 |

**Local content and world edits.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| C1 | An agent asks what Thrum can cook and inspect, and tries a model, a rig and a patch of instances from local files with no generator installed | `GAME-SDK` WP120 | Items | `GAME-SDK` WP119, `GAME-SDK` WP32 |
| C4 | Two editions of a local pack are staged, a broken third is refused, and a switch and a rollback keep local edits | `CONTENT-LOOP` WP27 | Heading | `GAME-SDK` WP120, `CONTENT-LOOP` WP12 |
| W1 | A fresh agent builds a patch from an instance list, a placement rule of its own and raw geometry | `GAME-SDK-3D` WP8 | Heading | `GAME-SDK` WP57, `GAME-SDK` WP58, `GAME-SDK` WP59, `GAME-SDK` WP71 |
| W4 | A path and a spur are cut across a tile border, a bank is repainted, and one change is undone | `GAME-SDK-3D` WP10 | Heading | `GAME-SDK-3D` WP8, `GAME-SDK` WP87, `TERRAIN` WP5 |
| W5 | A long walk out and back changes biomes, passes far from the origin and returns after eviction | `CONTENT-LOOP` WP29 | Heading | `GAME-SDK-3D` WP10, `CONTENT-LOOP` WP19, `CONTENT-LOOP` WP10, `NAVIGATION` WP5, `GAME-SDK` WP89 |

**Faces, characters and movement.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| F1 | A small animated head is cooked with its joints, named shape weights, correctives and clip channels, and evaluates as its source says | `ANIMATION` WP14 | Items | `ANIMATION` WP11 |
| F2 | The animated head is drawn in motion on the Mac and in Chrome: eyelids, lips, jaw and silhouette | `ANIMATION` WP15 | Heading | `ANIMATION` WP14 |
| F4 | Skin, wax and snow scatter light beneath their surface | `LIGHTING` WP7 | Heading that stood | `ANIMATION` WP15 |
| F5 | Two actors sharing a material blink and wrinkle independently, with eye reflections | `COOKED-DRAW` WP12 | Heading | `ANIMATION` WP15 |
| F6 | Hair guides follow a moving scalp, clear the ears and answer the wind | `ANIMATION` WP17 | Heading | `ANIMATION` WP15 |
| F7 | A small human rig is cooked from its own sources and poses as they say: bind pose, rising from a chair, two planted steps and a gaze | `ANIMATION` WP13 | Items | `ANIMATION` WP11, `ANIMATION` WP8 |
| F8 | A sleeve and hair are swapped on a paused actor and stay fitted through a head turn | `ANIMATION` WP18 | Heading | `ANIMATION` WP13 |
| A1 | A walk and a stop are retargeted to two builds, and root motion is a request the committed move answers once | `ANIMATION` WP19 | Heading | `ANIMATION` WP9, `ANIMATION` WP6 |
| A2 | A character moves, turns, aims, reaches and breaks off a gesture on a slope | `ANIMATION` WP20 | Heading | `ANIMATION` WP19, `ANIMATION` WP10, `ANIMATION` WP7 |
| A3 | Clips are compressed and streamed, and one evicted mid-transition does not break the pose | `ANIMATION` WP21 | Heading | `ANIMATION` WP3, `ANIMATION` WP4 |
| A4 | An adventurer climbs a ladder, swims and gets back onto a ledge | `GAME-SDK-3D` WP16 | Heading | `ANIMATION` WP20, `SIM-3D` WP4, `NAVIGATION` WP4 |

**Rendering, materials and cameras.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| L1 | A lamp behind a wall does not light through it, on the Mac and in Chrome without rays | `LIGHTING` WP8 | Items, held for the visual battery Codex session | Existing lamp visibility in `RAY-TRACING` WP3 and the `LIGHTING` WP1 example and WP3 closure |
| L2 | A crowded row of lamps, a rectangular light and a bright sign each light the scene once, within a cap | `LIGHTING` WP14 | Heading | `LIGHTING` WP8 |
| L3 | Mist in a room is lit by the room (a held heading) | `ATMOSPHERE` WP32 | Heading that stood | `LIGHTING` WP8 |
| L4 | Smooth surfaces on the Mac reflect by ray what the screen cannot supply | `LIGHTING` WP9 | Heading that stood | `LIGHTING` WP4, `RAY-TRACING` WP8 |
| M1 | A layered material is authored through typed parameters and hooks, with wetness, a decal and weathering on one instance | `COOKED-DRAW` WP11 | Heading | `COOKED-DRAW` WP4, `COOKED-DRAW` WP5, `GAME-SDK` WP76 |
| M2 | Coated wood and brushed metal catch the light along their grain | `LIGHTING` WP15 | Heading | `COOKED-DRAW` WP11 |
| M3 | Cloth sheen, velvet and hair shade as cloth and hair | `LIGHTING` WP16 | Heading | `COOKED-DRAW` WP11 |
| M4 | Glass, a thin leaf and an iridescent sample pass and split light | `LIGHTING` WP17 | Heading | `LIGHTING` WP3, `COOKED-DRAW` WP11 |
| K1 | A follow camera gets through a doorway, shortens at a wall and recovers | `GAME-SDK-3D` WP4 | Items | `GAME-SDK` WP17, `SIM-3D` WP4 |
| K2 | A game sequences a camera rail, a focus change, a cut and the return to the player | `GAME-SDK-3D` WP5 | Heading | `GAME-SDK` WP62, `GAME-SDK-3D` WP4 |
| K3 | Camera effects and graphics settings | `GAME-SDK` WP118 | Heading that stood | `POST-PROCESS` WP6, `LIGHTING` WP6 |

**Dynamic, baked and hybrid lighting.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| I1 | A scene says which lamps and surfaces a bake may cover, and each lamp has a reference share of the light in a small room | `LIGHT-BAKING` WP2, and `LIGHTING` WP10 for the run-time rule | Heading | `LIGHT-BAKING` WP1, `CONTENT-LOOP` WP6 |
| I2 | A bake runs as a job apart from the game: it can stall, crash or fill its scratch space while a person edits, plays, cooks, captures and quits, and none of them waits | `LIGHT-BAKING` WP1 | Items | `CONTENT-LOOP` WP12 |
| I3 | A model gains lightmap coordinates, texel densities and padded atlases in a step outside the ordinary cook, and a game with none cooks exactly what it did | `CONTENT-LOOP` WP26 | Items | `CONTENT-LOOP` WP12 |
| I4 | A coloured corner and a glowing panel are baked into directional lightmaps without seams or leaks | `LIGHT-BAKING` WP3 | Heading | `LIGHT-BAKING` WP2, `LIGHT-BAKING` WP1, `CONTENT-LOOP` WP26 |
| I5 | Baked probes light a moving sphere through a doorway and do not leak through the wall | `LIGHT-BAKING` WP4 | Heading | `LIGHT-BAKING` WP2, `LIGHT-BAKING` WP1 |
| I6 | Only the charts and probes an edit can reach are rebuilt, and the result matches a cold bake | `LIGHT-BAKING` WP5 | Heading | `LIGHT-BAKING` WP3, `LIGHT-BAKING` WP4 |
| I7 | A gallery is lit from its bake, with moving actors, live highlights and the dynamic scene as its fallback | `LIGHTING` WP11 | Heading | `LIGHT-BAKING` WP3, `LIGHT-BAKING` WP4, `LIGHTING` WP10, `LIGHTING` WP1 |
| I8 | A tavern mixes baked bounce with live lamps: a door swings, a torch passes and a lamp goes out | `LIGHTING` WP12 | Heading | `LIGHT-BAKING` WP5, `LIGHTING` WP11, `LIGHTING` WP2, `LIGHTING` WP5 |
| I9 | Editing is as fast with a bake queued, running, interrupted or stuck as with baking off | `BENCHMARKS` WP3 | Heading | `LIGHT-BAKING` WP1, `BENCHMARKS` WP1 |
| I10 | An agent asks what can be baked and why, then starts, watches, cancels and rolls back a bake through the tool | `LIGHT-BAKING` WP6 | Heading | `LIGHT-BAKING` WP2, `LIGHT-BAKING` WP1, `BENCHMARKS` WP3, `GAME-SDK` WP119 |
| I11 | Baked maps and probes stream by region, and a missing one falls back on the first frame | `CONTENT-LOOP` WP30 | Heading | `LIGHT-BAKING` WP5, `LIGHTING` WP11 |
| I12 | Dynamic, baked and hybrid takes of one scene are compared, and a marker names the lighting it was drawn with | `PLAY-REVIEW` WP7 | Heading | `LIGHTING` WP12, `LIGHT-BAKING` WP6, `PLAY-REVIEW` WP3 |
| I13 | A real bake is chosen for one scene and rejected for another from measured gain, on the Mac and in Chrome | `BENCHMARKS` WP7 | Heading | `BENCHMARKS` WP3, `CONTENT-LOOP` WP30, `PLAY-REVIEW` WP7 |
| I14 | The fixed parts of a small settlement are baked while its trees, sky and weather stay live | `GAME-SDK-3D` WP21 | Heading | `LIGHT-BAKING` WP6, `BENCHMARKS` WP7, `GAME-SDK-3D` WP8 |
| I15 | A scene keeps baked lighting for day, night and power loss and changes between them | `LIGHTING` WP13 | Heading | `LIGHTING` WP12, `CONTENT-LOOP` WP30 |
| I16 | A wall broken in a streamed village lets light in at once while a bake is pending | `GAME-SDK-3D` WP22 | Heading | `BENCHMARKS` WP7, `DYNAMICS-3D` WP12, `CONTENT-LOOP` WP17 |

**Effects.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| E1 | Seeded bursts, rates and lifetime curves for sparks, smoke and a fire plume | `PARTICLES` WP3–WP5 for the hit and blast bursts | Left for general rates, curves and fire | WP1 for bursts, WP2 for the shared budget and full E1 |
| E2 | Bounded turbulence and vector fields move leaves, dust and insects | `PARTICLES` | Left | E1 (`PARTICLES`, left) |
| E3 | An impact spawns bounded debris and secondary sparks | `PARTICLES` | Left for reactive children. WP3–WP5 give primary sparks | E1 (`PARTICLES`, left) |
| E4 | Projectile trails, ribbons and beams | `PARTICLES` | Left | E1 (`PARTICLES`, left) |
| E5 | A footfall, a hit and an explosion each fire their effect and sound once | `GAME-SDK-3D` WP18 | Heading | `PARTICLES` WP3 and WP4 for hit and blast visuals, E3 (`PARTICLES`, left), E4 (`PARTICLES`, left), `ANIMATION` WP7, `GAME-SDK` WP35 |

**Sound in space.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| S1 | Speech, effects and music run through named buses with gain, ducking and a filter | `AUDIO` WP7 | Items | `AUDIO` WP1, `AUDIO` WP5 |
| S2 | A sound is muffled by a closed door and bends round an open one | `AUDIO` WP8 | Heading | `AUDIO` WP7, `SIM-3D` WP3 |
| S3 | A passing source is placed in front or behind, with distance and Doppler | `AUDIO` WP9 | Heading | `AUDIO` WP7 |
| S4 | A crowded encounter keeps speech clear by priority and virtual voices | `AUDIO` WP10 | Heading | `AUDIO` WP7, `AUDIO` WP6 |
| S5 | A line is spoken with captions in the chosen language, and a missing recording falls back to text | `GAME-SDK-3D` WP13 | Heading | `AUDIO` WP7, `GAME-UI` WP10 |

**3D games through the public SDK.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| G1 | An agent starts a first-person walk from the public docs alone | `GAME-SDK-3D` WP3 | Items | `GAME-SDK` WP4, `GAME-SDK` WP16, `GAME-SDK` WP17 |
| G2 | The outdoor starter has sky, Sun, moving cloud, a river, rain and wet ground, and a game changes the weather in a line | `GAME-SDK-3D` WP9 | Heading | `GAME-SDK-3D` WP3, `GAME-SDK` WP70, `ENVIRONMENT` WP1, `ENVIRONMENT` WP2 |
| G3 | The patch becomes an open-world starter: a cut tree is put back and a failed walk is explained | `GAME-SDK-3D` WP11 | Heading | `GAME-SDK-3D` WP3, `GAME-SDK-3D` WP8, `GAME-SDK` WP78, `GAME-SDK` WP81, `GAME-SDK` WP82 |
| G4 | A third-person starter climbs, reaches and turns in a tight place | `GAME-SDK-3D` WP17 | Heading | `GAME-SDK-3D` WP4, `GAME-SDK-3D` WP3, `ANIMATION` WP20 |
| G5 | An architecture starter has daylight outside, a room inside and materials to swap | `GAME-SDK-3D` WP6 | Heading | `GAME-SDK-3D` WP3, `LIGHTING` WP2, `LIGHTING` WP5 |
| G6 | A physical car is driven round a short course under two steering laws | `GAME-SDK-3D` WP12 | Heading | `DYNAMICS-3D` WP6, `DYNAMICS-3D` WP11 |
| G7 | A strategy starter selects a group, sends it round an obstacle and reports a blocked order | `GAME-SDK-3D` WP7 | Heading | `GAME-SDK` WP4, `GAME-SDK` WP35, `NAVIGATION` WP7, `NPC` WP2 |

**First-class 3D physics.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| H1 | A marked failure of the 2D stack is replayed with the friction changed | `GAME-SDK-3D` WP1 | Items | `SIM-2D` WP13, `PLAY-REVIEW` WP2 |
| H2 | A character grabs a crate, carries it through a doorway and lets go with its momentum | `DYNAMICS-3D` WP9 | Heading | `SIM-3D` WP8, `DYNAMICS-3D` WP6 |
| H3 | A crate is dropped, struck off-centre and hit by another under each solver that could carry 3D bodies, and one is chosen from what was measured | `DYNAMICS-3D` WP1 | Items | `SIM-3D` WP2 |
| H4 | Static, kinematic and dynamic bodies fall, turn and answer forces, torques and impulses by their mass | `DYNAMICS-3D` WP3 | Items | `DYNAMICS-3D` WP1, `SIM-3D` WP3 |
| H5 | Bodies slide, roll, bounce and rest on boxes, slopes and terrain, and a sensor says who came and went | `DYNAMICS-3D` WP4 | Items | `DYNAMICS-3D` WP3 |
| H6 | A stack of crates settles, sleeps, wakes on an impact and replays the same from a save taken in contact | `DYNAMICS-3D` WP5 | Heading | `DYNAMICS-3D` WP4 |
| H7 | A fast ball and a swung blade are stopped by a thin panel | `DYNAMICS-3D` WP7 | Heading | `DYNAMICS-3D` WP6 |
| H8 | Doors, hanging loads and motors turn on joints with limits, and a link breaks once | `DYNAMICS-3D` WP8 | Heading | `DYNAMICS-3D` WP6 |
| H9 | A character pushes a crate, rides a moving floor and steps off | `SIM-3D` WP8 | Heading | `DYNAMICS-3D` WP4, `SIM-3D` WP4 |
| H10 | Two small programs try the proposed 3D body calls | `DYNAMICS-3D` WP2 | Items | `DYNAMICS-3D` WP1 |
| H11 | A 3D workshop opens through the SDK: push a stack, read its contacts and replay the first fall, with no window, on the Mac and in Chrome | `DYNAMICS-3D` WP6 | Heading | `DYNAMICS-3D` WP5, `DYNAMICS-3D` WP2 |
| H12 | A test skeleton's ragdoll rig is cooked: a shape, a mass and a limited joint for each bone, shown over the body in two poses, and a bad rig is refused by name | `ANIMATION` WP12 | Items | `ANIMATION` WP11 |
| H13 | A running character falls into a ragdoll down steps, and the body follows its bones | `ANIMATION` WP16 | Heading | `ANIMATION` WP12, `DYNAMICS-3D` WP8 |
| H14 | A fallen character gets up, face up or face down, once it has room | `GAME-SDK-3D` WP19 | Heading | `ANIMATION` WP16, `SIM-3D` WP8, `DYNAMICS-3D` WP6 |
| H15 | A test car's wheels read the road on a small course: a bump, a split-grip strip, a banked corner and a jump | `SIM-3D` WP7 | Items | `SIM-3D` WP3 |
| H16 | A car sits on its springs and settles after a bump | `DYNAMICS-3D` WP10 | Heading | `SIM-3D` WP7, `DYNAMICS-3D` WP4 |
| H17 | A car accelerates, brakes, slides and recovers by the grip under each wheel | `DYNAMICS-3D` WP11 | Heading | `DYNAMICS-3D` WP10, `DYNAMICS-3D` WP7 |
| H18 | A pinned strand, a hanging patch and a squeezed block hold their shape against fixed obstacles, the same on the Mac, in Chrome and on the iPhone simulator | `DEFORMABLES` WP1 | Items | `SIM-3D` WP3 |
| H19 | A load hangs from a rope over a support, and the rope is cut | `DEFORMABLES` WP2 | Heading | `DEFORMABLES` WP1, `DYNAMICS-3D` WP8 |
| H20 | Cloth drapes over a moving body, and a cape follows a character in the wind | `DEFORMABLES` WP3 | Heading | `DEFORMABLES` WP1, `DYNAMICS-3D` WP4 |
| H21 | A soft body is squeezed, dropped and springs back | `DEFORMABLES` WP4 | Heading | `DEFORMABLES` WP1, `DYNAMICS-3D` WP4 |
| H22 | A game ties ropes, pins cloth and sets a soft body's stiffness, and an agent reads the error and the cost | `DEFORMABLES` WP5 | Heading | `DEFORMABLES` WP2, `DEFORMABLES` WP3, `DEFORMABLES` WP4, `DYNAMICS-3D` WP6 |
| H23 | A breakable wall and a bridge are cooked into pieces with stable identities, shapes, mass and bonds, and their mass adds up to the whole | `CONTENT-LOOP` WP25 | Items | `SIM-3D` WP3 |
| H24 | A wall breaks where it is hit, and what loses its support falls | `DYNAMICS-3D` WP12 | Heading | `CONTENT-LOOP` WP25, `DYNAMICS-3D` WP7, `DYNAMICS-3D` WP8 |
| H25 | A character walks through a broken wall and round its rubble, and a reloaded save blocks the same way | `GAME-SDK-3D` WP20 | Heading | `DYNAMICS-3D` WP12, `DYNAMICS-3D` WP6 |
| H26 | Seeded workshop trials find tunnelling, unstable rest and invalid states, and each replays from a marker | `PLAYTEST` WP9 | Heading | `DYNAMICS-3D` WP6, `DYNAMICS-3D` WP7, `DYNAMICS-3D` WP8, `PLAYTEST` WP1, `PLAY-REVIEW` WP2 |
| H27 | A delayed two-player push on a jointed stack is corrected, and a player rejoins while a body sleeps | `SESSION` WP11 | Heading | `DYNAMICS-3D` WP5, `DYNAMICS-3D` WP8, `SESSION` WP3 |
| H28 | A falling character and broken pieces cross a region boundary and are there on return | `CONTENT-LOOP` WP31 | Heading | `GAME-SDK-3D` WP19, `DYNAMICS-3D` WP12, `CONTENT-LOOP` WP17 |
| H29 | A crate floats and tips on calm water and in a current | `WATERS` | Left | `DYNAMICS-3D` WP4, `WATERS` WP5 |
| H30 | Physics is timed empty, asleep, in a pile and in dense joints at rising loads | `BENCHMARKS` WP8 | Heading | `PLAYTEST` WP9, `SESSION` WP11 |

**Production and hardware.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| U1 | One layout resolves language, font fallback, right-to-left and scalable text | `GAME-UI` WP10 | Heading | `GAME-UI` WP2, `GAME-UI` WP4 |
| U2 | A controller is rebound, pulled out mid-choice and plugged back in on another seat | `GAME-SDK-3D` WP14 | Heading | `GAME-UI` WP10, `GAME-SDK` WP15, `GAME-SDK` WP49 |
| U3 | An old save loads after an asset was renamed, and a save that cannot load is kept | `GAME-SDK-3D` WP2 | Items | `GAME-SDK` WP13, `GAME-SDK` WP48, `GAME-SDK` WP50 |
| U4 | An optional content pack updates by what changed, survives an interrupted transfer and rolls back | `CONTENT-LOOP` WP28 | Heading | `CONTENT-LOOP` WP12, `CONTENT-LOOP` WP27 |
| U5 | A crash or a lost device leaves a local report with the last committed tick | `HOST` WP6 | Heading | `PLAY-REVIEW` WP1 |
| U6 | One route is compared on Apple tile, portable Metal and Chrome, through heat and low memory | `BENCHMARKS` WP6 | Heading | `GAME-SDK-3D` WP9, `APPLE-PRESENTATION` WP11 |
| U7 | A game picks a graphics preset the device can afford and shows the choice | `GAME-SDK-3D` WP15 | Heading | `BENCHMARKS` WP6, `GAME-SDK` WP27 |

**Measure speed and quality fairly.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| B1 | The wait between an idea and a playable change is timed stage by stage, cold and warm, for a parameter, a material, a rule, a shader and an asset | `BENCHMARKS` WP1 | Items | `GAME-SDK` WP45, `GAME-SDK` WP90 |
| B2 | Restore, capture and simulation speed are measured, and the largest avoidable wait is named with its owner | `BENCHMARKS` WP2 | Heading | `BENCHMARKS` WP1, `PLAY-REVIEW` WP3, `PLAYTEST` WP1 |
| B3 | One portable scene is measured in Thrum and in one peer engine | `BENCHMARKS` WP4 | Heading | `GAME-SDK-3D` WP3, `PLAY-REVIEW` WP5 |
| B4 | Fresh agents make the same change in Thrum and in a peer from public docs | `BENCHMARKS` WP5 | Heading | `BENCHMARKS` WP4, `PLAY-REVIEW` WP4 |

**Five proving scenes.**

| Label | Outcome | Module and work package | State | After |
|---|---|---|---|---|
| Q1 | The Journey: a walk from a forest river to a ridge and back through changed weather | `GAME-SDK-3D` WP23 | Heading | `GAME-SDK-3D` WP9, `GAME-SDK-3D` WP11, `CONTENT-LOOP` WP29, `PLAY-REVIEW` WP8 |
| Q2 | The Tavern: in from the rain, a door shut, past fire, cloth, wet wood and glass | `GAME-SDK-3D` WP24 | Heading | `GAME-SDK-3D` WP6, `LIGHTING` WP8, `ATMOSPHERE` WP32, `COOKED-DRAW` WP11, `LIGHTING` WP16, `LIGHTING` WP17, `AUDIO` WP8, E1 (`PARTICLES`, left) |
| Q3 | The Adventurer: a climb, a reach, a swim, a fall down steps and getting up in a doorway | `GAME-SDK-3D` WP25 | Heading | `GAME-SDK-3D` WP17, `GAME-SDK-3D` WP16, `GAME-SDK-3D` WP5, `PLAY-REVIEW` WP8, `GAME-SDK-3D` WP19 |
| Q4 | The Workshop: a crate on a hung platform, a load swung through a wall and a fast ball at the stack | `GAME-SDK-3D` WP26 | Heading | `DYNAMICS-3D` WP9, `DYNAMICS-3D` WP8, `DEFORMABLES` WP2, `GAME-SDK-3D` WP20, `PLAYTEST` WP9 |
| Q5 | The Battlefield: hundreds through a choke point under fire, with a delayed peer | `GAME-SDK-3D` WP27 | Heading | `GAME-SDK-3D` WP7, `PLAYTEST` WP7, `GAME-SDK-3D` WP18, `AUDIO` WP10, `NPC` WP6, `GAME-SDK` WP14, `ANIMATION` WP16, `GAME-SDK-3D` WP20, `SESSION` WP11 |
Seven labels were placed in a different module from the brief's draft, each for a reason of ownership or
order. **H10, H11 and H2** (the 3D body calls, the workshop and a carried crate) are `DYNAMICS-3D`'s and
**H22** is `DEFORMABLES`', built through the SDK under [ruling 3](#seam-rulings-for-track-15), as `SIM-2D`
WP13 built the 2D bodies' names: in `GAME-SDK`'s queue they would wait behind sixty work packages, and the
brief says these trials must never "wait for all the 3D SDK work". **H15** (the vehicle fixture) is
`SIM-3D`'s, because it is casts against fixed collision with no solver, and that module has a builder free
now. **I1** is split: the coverage record and the reference room are `LIGHT-BAKING` WP2, and the run-time
rule is `LIGHTING` WP10, so the baker's work does not reorder `LIGHTING`'s dynamic sequence. **I10** (an
agent's bake commands) is `LIGHT-BAKING`'s, in its own folder of the tool.

### Seam rulings for track 15

1. **One authority for each kind of state**, agreed here for every producer and consumer the brief's
   handoff names. No two modules write the same thing, and a consumer reads it at a named tick.

   | State | Owner | Consumers, and how they read it |
   |---|---|---|
   | A body's solved place, turn and velocities; a pair's contacts; joints; sleep | `DYNAMICS-3D`, as world state | `ANIMATION` reads solved bodies into bones. `SIM-3D`'s move, rays and queries find bodies through the collider index at the tick's start. A rule reads them after the step |
   | A character's kinematic place | `SIM-3D`'s move, committed by the game's rule | `DYNAMICS-3D` takes the requested motion and its contacts in the same step (`SIM-3D` WP8). `ANIMATION` reads the achieved motion |
   | A skeleton's pose | `ANIMATION`: the pose stack, or the bodies' pose while a ragdoll holds it. One writer at any tick | The renderer, `DEFORMABLES`' pins, `GAME-SDK` |
   | The switch to and from a ragdoll | A rule asks. `ANIMATION` hands pose and velocities to `DYNAMICS-3D` at a tick boundary, and the kinematic shape is retired in that tick | C03: "Ragdoll changes authority explicitly" |
   | Contact and break events | `DYNAMICS-3D`, with stable identities, emitted once | Rules, `GAME-SDK-3D`'s effects and sound (WP18), `PLAYTEST` |
   | Particles of a rope, cloth or soft body | `DEFORMABLES`: world state on the authoritative tier, frame state on the presentation tier | `DYNAMICS-3D` takes their forces at a point, once, before its step |
   | A snapshot, a rewind and a late joiner's image | The world and its digest, as `SIM-2D` and `SESSION` left them | Every new kind of world state above is in them with no code of its own |
   | The identity of a recorded frame | `T2-CAPTURE`: session, submission and time record. `CONTENT-LOOP` WP6: the drawn publication | A take and a marker hold these and never restate them |
   | A recording, a save, an input trace, the camera in a trace | `GAME-SDK` (WP13, WP91, WP104, WP117) | A take points at them. `PLAY-REVIEW` adds no second format |
   | A retained experiment | `PLAY-REVIEW`: the take, its pin, its variant | `PLAYTEST`, `BENCHMARKS`, `LIGHTING`, agents |
   | A trial's result | `PLAYTEST`. The metric is the game's | `PLAY-REVIEW`'s report, `BENCHMARKS` |
   | An asset's version | `CONTENT-LOOP`'s content hash. The game chooses which version it uses | Breakables, lightmap layouts, bake products and takes are all keyed by it |
   | A bake product and its lighting revision | `LIGHT-BAKING` makes it. `LIGHTING` decides whether a frame may use it | `CONTENT-LOOP` streams it (WP30) |

   C03 gains two sentences that name the 3D step and the ragdoll handoff.
2. **`DYNAMICS-3D` may add to `thrum-sim3d`, additively** (`SIM-3D`; `crates/thrum-sim3d`). The points two
   touching shapes share, with the features that touch, and a shape of several parts, each with vectors on
   the three targets. No retained vector, query order or public item that exists changes, and a kinematic
   move with no body in reach returns the bits it returned. `SIM-3D` keeps the shapes, the tests, the index,
   fixed collision and the move.
3. **A capability's module adds its own names to the SDK** (`GAME-SDK`; `crates/thrum` and a chapter under
   `docs/sdk`), as [seam ruling 5 of the second batch](#the-second-batch-from-all-three-games) let `SIM-2D`
   WP13. This holds for `DYNAMICS-3D` WP2, WP6 and WP9, `DEFORMABLES` WP5 and what `ANIMATION` WP16 needs.
   The names are tried in small programs first and written in
   [`GAME-SDK`'s entry](GAME-SDK/DESIGN.md#rigid-bodies-in-3d-and-what-they-drive). The builder changes no
   name the SDK has, and the SDK keeps no state of its own for any of them.
4. **The tool's commands come from one table, and four modules have a folder each** (`GAME-SDK`;
   `tools/thrum-cli`). `GAME-SDK` WP119 builds [the command table](GAME-SDK/DESIGN.md#the-tools-command-table-wp119)
   and owns it and every shared file of the tool. `PLAY-REVIEW`, `PLAYTEST`, `BENCHMARKS` and `LIGHT-BAKING`
   own `src/review/`, `src/playtest/`, `src/bench/` and `src/bake/`, and add commands and MCP tools there
   alone. From its WP1 `PLAY-REVIEW` also edits the experiment under `src/mcp/` and, additively, the tools
   page, which `GAME-SDK` WP30, WP90 and WP29 built: a pin becomes a kept take, and what an existing call
   returns does not change. `GAME-SDK`'s open work in those files (WP109 and WP115) lands by rebase.
5. **Baked lighting is optional, apart and never waited for** (`LIGHTING`, `LIGHT-BAKING`, `CONTENT-LOOP`;
   C05 and C08 gained the lines). `LIGHT-BAKING` makes products in a worker nothing depends on.
   `CONTENT-LOOP` lays out lightmap coordinates in a step only a request runs. `LIGHTING` samples a product
   only under [one answer for each contribution](LIGHTING/DESIGN.md#baked-and-hybrid-lighting-wp10-to-wp13)
   and only while its lighting revision matches. No work package of `LIGHTING` WP1 to WP6,
   `POST-PROCESS` or `RAY-TRACING` depends on any of it. Decision 86 stands: nothing in track 14 is on by
   default, and "dynamic by default" turns nothing on.
6. **Holds and running work are as they were.** [Ruling 7 of track 14](#seam-rulings-for-track-14) stands:
   this track writes nothing in the plan folders of `WATERS`, `CLOUDS`, `SEA`, `RIVERS`, `PUDDLES`,
   `ENVIRONMENT` or `PARTICLES`, and changes none of their work packages. `POST-PROCESS` WP4 to WP6 and
   `ATMOSPHERE` WP32 stay held. `GAME-SDK` WP81, WP82 and WP94 to WP96 stay parked, as do `SHOWCASE` WP17's
   dependants. No item, statement, proof or `depends_on` of a work package that existed changed, in any
   module. The six being built on 20 December (`APPLE-TILE` WP19, `GAME-SDK` WP105, `GATE-TIME` WP51,
   `LIGHTING` WP1, `RENDER-2D` WP15 and `SIM-2D` WP13) keep their items. Three of their modules' designs
   gained text (`GAME-SDK`, `LIGHTING`, `SIM-2D`), which is reviewed without stopping the work in hand.
7. **Engine fixtures only** ([decision 13](VISION.md#decisions): "Engine work must run with all three
   external checkouts absent"). Every check of this track runs with `thrum-characters`,
   `thrum-environments` and `thrum-assets` absent, with no generator installed and no network. Rigs, heads,
   breakables, courses and rooms are generated or authored in this repository. If an engine work package
   finds it needs a change to Environments, its builder writes the missing operation against a minimal local
   example in the module's log and goes on with what is not affected. The change is a separate decision of
   the owner's.
8. **Proving games keep their rules.** The course (`examples/helm-course`), the workshop
   (`examples/workshop-3d`) and each later proving scene hold their own targets, metrics, damage and
   handling. No engine crate gains a rule of any genre.
9. **`GAME-SDK` and `GAME-SDK-3D` share `crates/thrum`, `tools/thrum-cli` and `docs/sdk/` without
   blocking each other** ([the full boundary and five collision rules](GAME-SDK-3D/DESIGN.md#ownership-and-how-builders-in-game-sdk-and-game-sdk-3d-work-at-once)).
   `GAME-SDK` owns the core runtime, 2D/UI/multiplayer, external terrain (`WP57`–`WP96`), first-release
   3D foundations (`WP4`, `WP14`, `WP16`, `WP17`), game-AI base (`WP35`–`WP41`, `WP44`), command table
   (`WP119`), cooker report (`WP120`), launch-stall fix (`WP148`) and whole-book/showcase closing
   (`WP8`–`WP10`). `GAME-SDK-3D` owns `WP1` to `WP27` (former `GAME-SDK` WP121 to WP147) and adds new
   code in dedicated submodules (`crates/thrum/src/save/rename.rs`, `src/frame/camera3d_follow.rs`,
   `src/frame/camera3d_sequence.rs`), dedicated test files (`crates/thrum/tests/<topic>.rs` with
   `mod <topic>;` inserted alphabetically in `tests/it.rs`), dedicated starter template folders
   (`tools/thrum-cli/templates/<starter>/`) and dedicated book chapters (`docs/sdk/first-person.md`,
   `cameras-3d.md`, and later starter chapters), touching `crates/thrum/src/lib.rs`, `prelude` and
   `Cargo.toml` only with narrow additive `mod` / `pub use` lines (changing no existing signature) and
   making narrow integration hooks in `crates/thrum/src/{save,content}.rs` (after `GAME-SDK` WP48 and
   WP50), `Camera3d` / hosted view settlement (after `GAME-SDK` WP17) and
   `tools/thrum-cli/src/template.rs` (after `GAME-SDK` WP4) only once those `GAME-SDK` prerequisites are
   Done.
   Because `docs/sdk/llms.txt` and `docs/sdk/llms-full.txt` concatenate every chapter and the rendered
   rustdoc reference, both modules regenerate them with `python3 scripts/sdk_book.py write` immediately
   before `./dev check` and rerun that command after rebasing onto `main`.

### Interfaces (track 15)

| Interface | Provider → consumers | Defined in |
|---|---|---|
| **The physics step in 3D**: bodies, contacts as world state, sleep, sensors, contact events | `DYNAMICS-3D` → `GAME-SDK`, `SIM-3D` | C03, [DYNAMICS-3D](DYNAMICS-3D/DESIGN.md#3-bodies-the-step-and-contacts-wp3-to-wp5) |
| **Joints**, by five names | `DYNAMICS-3D` → `GAME-SDK`, `ANIMATION`, `DEFORMABLES` | [DYNAMICS-3D](DYNAMICS-3D/DESIGN.md#5-joints-wp8) |
| **Contact points and shapes of several parts** | `SIM-3D`'s crate, added by `DYNAMICS-3D` → `DYNAMICS-3D` | Ruling 2, [SIM-3D](SIM-3D/DESIGN.md#for-dynamics-3d) |
| **The wheel course** | `SIM-3D` → `DYNAMICS-3D` | [SIM-3D](SIM-3D/DESIGN.md#a-test-cars-wheels-on-a-course-wp7) |
| **The ragdoll rig, and the pose to and from bodies** | `ANIMATION` → `DYNAMICS-3D`, `GAME-SDK` | [ANIMATION](ANIMATION/DESIGN.md#11-the-ragdoll-rig-and-the-fall-wp12-and-wp16) |
| **Shape weights and correctives** | `ANIMATION` → `GAME-SDK`; later `COOKED-DRAW` | [ANIMATION](ANIMATION/DESIGN.md#12-faces-wp14-and-wp15) |
| **Deformables**, on two tiers | `DEFORMABLES` → `GAME-SDK`, `ANIMATION` | [DEFORMABLES](DEFORMABLES/DESIGN.md#2-two-tiers-one-model) |
| **Breakable models** | `CONTENT-LOOP` → `DYNAMICS-3D` | [CONTENT-LOOP](CONTENT-LOOP/DESIGN.md#breakable-models-wp25) |
| **Lightmap layout** | `CONTENT-LOOP` → `LIGHT-BAKING` | [CONTENT-LOOP](CONTENT-LOOP/DESIGN.md#lightmap-layout-wp26) |
| **Bake jobs, bake products and coverage records** | `LIGHT-BAKING` → `LIGHTING`, `CONTENT-LOOP`, the tool, `BENCHMARKS` | C05, C08, [LIGHT-BAKING](LIGHT-BAKING/DESIGN.md#mechanisms) |
| **Lighting modes**: dynamic, baked, hybrid, and one answer for each contribution | `LIGHTING` → every forward contributor | C08, [LIGHTING](LIGHTING/DESIGN.md#baked-and-hybrid-lighting-wp10-to-wp13) |
| **The command table** | `GAME-SDK` → `PLAY-REVIEW`, `PLAYTEST`, `BENCHMARKS`, `LIGHT-BAKING` | Ruling 4, [GAME-SDK](GAME-SDK/DESIGN.md#the-tools-command-table-wp119) |
| **Takes, markers and variants** | `PLAY-REVIEW` → designers, agents, `PLAYTEST`, `BENCHMARKS`, `LIGHTING` | [PLAY-REVIEW](PLAY-REVIEW/DESIGN.md#mechanisms) |
| **Scenarios, trials and sweep reports; the course** | `PLAYTEST` → agents, `PLAY-REVIEW`, `BENCHMARKS` | [PLAYTEST](PLAYTEST/DESIGN.md#mechanisms) |
| **Benchmark records** | `BENCHMARKS` → every module, the owner | [BENCHMARKS](BENCHMARKS/DESIGN.md#mechanisms) |
| **Named buses and playback** | `AUDIO` → `GAME-SDK-3D` WP13, WP24 and WP27 | C11, [AUDIO](AUDIO/DESIGN.md#named-buses-wp7) |
| **Localised prompts** | `GAME-UI` → `GAME-SDK-3D` WP13 and WP14 | C11, [GAME-UI](GAME-UI/DESIGN.md#localised-prompts-wp10) |
| **Local failure report** | `HOST` reads build and take identities from `PLAY-REVIEW` when present | [HOST](HOST/DESIGN.md#local-failure-report-wp6) |
| **Confirmed physical state** | `DYNAMICS-3D` → `SESSION` → `BENCHMARKS` WP8 and `GAME-SDK-3D` WP27 | C03, [SESSION](SESSION/DESIGN.md#a-delayed-push-and-a-sleeping-rejoin-wp11) |
| **Layered surface edits and face detail** | `COOKED-DRAW` reads `ANIMATION` weights and supplies the material inputs to `LIGHTING` WP15–WP17 | C08, [COOKED-DRAW](COOKED-DRAW/DESIGN.md#editing-a-layered-material-wp11) |

### Observations for the parked SDK packages

Decision 10 keeps the existing game SDK, dev link and game rules authoritative. Rulings 1, 6 and 7
apply throughout. On Mac and hardware Chrome opt in before submission. Use the same session, device
generation, submission, view and drawn publication for every join. Preserve stage, units, validity
and reason for a missing sample. Freeze bounded records before reuse and reject stale callbacks.
Use the actual winning sample and the submitted draw decisions. No observer advances the world,
listener or history. Compare lag, retained bytes and work on and off on the same generated scene.
No extra stamps, allocation scans, readbacks or waits when off. Costs alone never request images.

- **Frame ownership.** [T2-CAPTURE WP6](T2-CAPTURE/DESIGN.md#submitted-depth-and-identity-wp6)
  supplies D1. [APPLE-TILE WP20](APPLE-TILE/DESIGN.md#winning-depth-and-identity-wp20) owns the
  requested graph variant and optional forward contribution interface in `thrum-render` on both recipes.
  [APPLE-PRESENTATION](APPLE-PRESENTATION/DESIGN.md#capture-and-the-forward-targets) keeps the
  three ordinary targets. For identity only, a continuation loads those targets and stored forward
  depth and adds an integer target for participating draws. Each draw runs once. This leaves C07
  guide buffers, the sky pipeline and the ordinary `SceneSurface` unchanged. The graph copies the
  requested planes into T2's reservation before reconstruction. FrameHost remains the sole submitter.
  T2 owns capture admission, readback and the frozen table. [COOKED-DRAW WP10](COOKED-DRAW/DESIGN.md#submitted-placements-wp10)
  adopts the interface for cooked attribution. D3, D4, D6 and D8 supply their own records against
  that key. D5 and D7 wait for clearance. D10 reads D2's decisions. D11 owns distinct allocation accounting.
- **Timing ownership.** As an addition to [track 8 ruling 20](#seam-rulings-for-track-8),
  [CREATOR WP9](CREATOR/DESIGN.md#system-costs-wp9) may carry owner sets from pass declarations
  through `thrum-render`'s timing feed (shared with APPLE-TILE and APPLE-PRESENTATION). Keep the
  existing timing contract and draw work intact. CREATOR supplies the common cost calculation
  and profiler rows. No edits to held producers. Resolve overlapping files with their owners before
  building. Report unavailable attribution explicitly.

These are future links for the planner at release. Keep all five SDK packages parked. Recheck
the walk WP73, replay WP77 and full producer coverage for WP94–WP96 before linking them.

| GAME-SDK consumer | Release checks and future links |
|---|---|
| WP94 | D1–D8 from T2-CAPTURE WP6, COOKED-DRAW WP10, TERRAIN WP6, VEGETATION WP22, held WATERS D5, SCENE-VIEWS WP6, held ATMOSPHERE D7 and APPLE-PRESENTATION WP31 |
| WP95 | WP94, VEGETATION WP22 (D4) and ATMOSPHERE D7 |
| WP96 | COOKED-DRAW WP7 and WP10, TERRAIN WP6, VEGETATION WP22, CREATOR WP9, CULLING WP5 and CONTENT-LOOP WP32 (texture totals, D2–D4 and D9–D11) |
| WP81 and WP82 | Preserve their separate edit and invalidation gates. Neither follows automatically from the observations |

### Roadmap only: the creation tools (track 15)

[Decision 13](VISION.md#decisions) and [the vision's table of repositories](VISION.md#bringing-the-creation-tools-together)
keep these out of current delivery. They are recorded so they are waiting and not forgotten. None has a
module, a done-when file, a builder or a review, none is a prerequisite of anything above, and no other
repository is changed or needs installing.

| Brief label | Trial, when integration resumes |
|---|---|
| C2 | Search asset families by use, habitat, scale and cost, and resolve a local pack by digest |
| C3 | Generate seeded variants with materials, collision, bounds and detail levels |
| C5 | Replay two approved recipes offline with no new model, provider or agent call |
| C6 | Stage a static object from a documented source with no character rig or world builder installed |
| C7 | One approved head sculpt becomes a stone bust in a small planted clearing |
| C8 | A reconstructed stump is compared with the procedural one |
| W2 | Lower-level adapter calls are replaced with public authoring operations on two glades |
| W3 | Each ecology is generated without Thrum and delivered through each adapter |
| F3 | A permitted head is staged, rolled back and rebuilt offline, and played in Thrum, its source viewer and Godot |
| F9 | One rise, walk and spoken close-up are compared in Thrum, Three.js and Godot |

The move to one `thrum-creation` repository follows those trials, by
[the brief's five stages](../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md#future-creation-tools-consolidation),
and each stage is the owner's to start.

### Left for a later planner (track 15)

Seven outcomes still lack an ID for their full scope under [ruling 6](#seam-rulings-for-track-15). The lead must
clear the affected work with the water, air and weather session before a planner allocates IDs.
The prerequisites below alone cannot lift a hold.

| Owner | Labels without IDs | Trigger after clearance |
|---|---|---|
| `WATERS` | D5, H29 | Attach wet coverage and reflection to T2-CAPTURE WP6. Plan buoyancy after DYNAMICS-3D WP4 and WATERS WP5 |
| `PARTICLES` | E1–E4 | Finish E1 on WP1–WP5, reusing the authored bursts. E2, E3 and E4 follow E1. The ledge uses no reactive debris, trails or general event delivery |
| `ATMOSPHERE` | D7 | Agree the Sun path files and attach caster and depth to T2-CAPTURE WP6's main submission |

L3 already has the held `ATMOSPHERE` WP32 heading. It and `POST-PROCESS` WP4–WP6 still require
the lead's release. [SDK observation dependencies](#observations-for-the-parked-sdk-packages) remain
planning links only. The new headings follow existing queues, including `VEGETATION` WP20.
In COOKED-DRAW the three headings have independent inputs. Schedule whichever is ready first
when writing items, without making face shading or layered edits wait for picking.
Before writing items, settle the font product for U1 and use the actual take, joint, hook and pose
interfaces for U5, H27, M1 and F5 respectively. No new public SDK spelling is approved here.

- **`GAME-SDK` WP35**: now has items (`WP35.1` to `WP35.7`), including `Shown<Model>`'s words for reading
  a clip's marks (`ClipMark`, report with entity, mark, `moment` and world `at`, and `missed() -> u32`),
  which `ANIMATION` WP7, `ANIMATION` WP20 and `GAME-SDK-3D` WP18 wait on.
- **Devices that are not here**: a physical iPhone and iPad, Windows and Linux desktops and Android are
  named in the brief as follow-ons for the platform runtime modules. No device is available, so nothing is
  planned and nothing claims them.

Two things about delivery, for the lead. On 22 December 2026 the owner answered `"Second module"` when
asked whether `GAME-SDK`'s twenty-seven later 3D starters, cameras and proving scenes (former WP121 to
WP147) should move into a second module or stay in `GAME-SDK`'s queue: they now have headings and their
first stretch of items in [`GAME-SDK-3D`](GAME-SDK-3D/PLAN.md) (`WP1` to `WP27`), running side by side
with `GAME-SDK` under [ruling 9](#seam-rulings-for-track-15). And `CONTENT-LOOP`'s queue waits at WP23 on
`GAME-SDK` WP86,
which is some twenty-five work packages down that same queue: WP25 and WP26 were placed ahead of it, and
the rest of its queue still stands behind it.

## The first release

Added 22 December 2026. The owner adopted [the north star](NORTH-STAR.md) that day. It owns the list, the order, the date and the rule that keeps the
list at 40 places. This section says who owns what is shared.

**What starts first.** `BENCHMARKS` WP9, because five of the release's packages prove their gain with it. In each module the release's work packages lead the
queue, and a builder already running finishes. The marks for the visual battery session's files are
[in the list](NORTH-STAR.md#the-40-places).

**Holds.** The lead lifts the holds of 15 and 16 December on RIVERS WP17 to WP19, WATERS WP36, WP49, WP50, WP53 and WP55, CLOUDS WP56 and ATMOSPHERE WP24, WP28
and WP33. The rest of those modules' open work stays held. PUDDLES WP10 to WP14, PARTICLES WP1 and WP3 to WP5, ANIMATION WP22 and LIGHTING WP8 stay with the
battery session. That Codex session builds LIGHTING WP8 outside the 40 places.

### Rulings for the first release

1. **The light step.** LIGHTING WP18 and WP19 edit the forward light step, the Sun path files and the translucent closure, one after the
   other. WP19 also edits the material record, the step in `thrum-render` that applies wetness, and `thrum-asset-gpu`'s placement, surface hook and
   crown impostor, which carry its factor. VEGETATION WP15 works in the closure too. V1-FRAME-COST WP11 edits only the mapped Sun lookup, in
   `wide_mapped_sun.wgsl` and `shadow.rs`. Whichever lands second takes `main` and repeats its image comparison.
2. **The Sun's shadow passes.** ATMOSPHERE owns the cascades and what is in them. COOKED-DRAW WP14 gives each pass its caster list and may skip a layer that no
   receiver reads. A skipped layer is marked as not drawn, never as empty.
3. **The curve.** POST-PROCESS owns the display curve's text from its WP7 on. APPLE-TILE keeps the display pass, and APPLE-PRESENTATION the headroom it
   reports.
4. **New defaults and old pictures.** LIGHTING WP19, ATMOSPHERE WP33 and POST-PROCESS WP7 change what a new scene gets. Every
   [registered exact scene](#exact-baselines) names the old value, so no reference moves. A package that finds one changed has a defect.
5. **The joint judgement.** POST-PROCESS WP7 judges the four picture changes together. A change that spoils the set goes back to its owner,
   and WP7 doesn't tune another module's value.
6. **Trials.** Where a work package starts with a trial, a clear no is a pass. `main` stays as it was, and the place becomes a kept place.
7. **Outside this repository.** River Bend's work is the valley project's. Thrum hands over calls, pins and pages and changes no file there.
8. **The land LIGHTING WP19 is judged on.** WP19 may edit how grass, soil, sand, litter and leaves reflect light in five files of `examples/water`:
   `island.wgsl`, `src/island.rs`, `src/island/rain_yard.rs`, `src/floating/draw/landscape.wgsl` and `src/floating/draw.wgsl`. It may also add one launch
   choice that turns its factor off, wherever those scenes read theirs. This amends [ruling 7 of track 14](#seam-rulings-for-track-14)
   for that package only. The water, hulls, dock, wetness and shapes stay as they are. In `examples/v1-game` it may set
   the factor for the forest walk in `src/vegetation`, and add the same launch choice beside the game's others. PUDDLES WP10 works in the island's files too:
   whichever lands second takes `main` and keeps both changes.

## Owner decisions

Nothing below is decided by this plan.

1. **Port timing.** The owner released CLOUDS, WATERS, RIVERS and PUDDLES for the forest on 5 December. Their outstanding package dependencies and individual review findings govern which work can start.
2. **Licence.** Broadsides code is marked `UNLICENSED` and its cloud library carries an owner-only licence.
   Thrum's demos are meant to have public source. On 14 November the owner said Broadsides may be copied and
   reused as is. `SEA` and `WATERS` read that as the licence for what Broadsides' authors wrote, with third-party material
   keeping its own, as [an assumption](WATERS/PLAN.md#open-for-the-human). `CLOUDS` reads it the same way, under
   [its own assumption](CLOUDS/PLAN.md#open-for-the-human): the twelve accepted volumes and their growth track
   enter as the example's content from its WP6, with their licence record, which grants nothing to third parties.
   What terms the library carries if Thrum's source is published is the owner's to say.
3. **The V1 exit stays as written.** Sea and clouds are not added to it. Adding them is the owner's call.
4. **Builders.** The profile says one Codex builder. Steps 2–4 of the build order hold work that is safe beside
   `APPLE-TILE` if the owner allows a second.
5. **Broadsides threads.** This plan asks nothing more of them. Whether they stay paused is the owner's call.
6. **Spending.** None is requested. Physical-device runs stay owed and are reported at the exit.

For [water as one system](#water-as-one-system), each recorded as an assumption in
[WATERS' plan](WATERS/PLAN.md#open-for-the-human):

16. **The split and the order.** Four modules, still water before running water before rain. The owner can ask
    for rivers or puddles sooner, or for one module.
17. **Flow that is prepared, not live.** Rivers do not flood, burst or change level downstream while the game
    runs. This sets aside the water decision's "all water simulation runs on the GPU" for a river's bulk flow.
18. **Surf, mirrored scenery and the camera under water**, which the owner asked for on 14 November, are planned
    as the plan's assumptions say: surf from wave theory and not from a baked simulation, with no spray;
    mirrors for two water levels in a view, through a new module, `SCENE-VIEWS`; and under water with the
    Sun's net of light, shafts and a picture that darkens with depth by a quarter of the light lost, and
    with no drops on the lens, particles or bubbles. On 12 December 2026 the owner asked for spray and
    ray-traced reflections ([decisions 81 to 84](#owner-decisions-track-11)); drops on the lens and bubbles
    stay unplanned.

For [the atmosphere as a whole](#the-atmosphere-as-a-whole), each recorded as an assumption in
[CLOUDS' plan](CLOUDS/PLAN.md#open-for-the-human) or [ATMOSPHERE's](ATMOSPHERE/PLAN.md#open-for-the-owner):

19. **Where fog sits in the order.** Fog near the camera waits for `ATMOSPHERE` WP6, so for TAAU and for G3s to
    close. The owner can ask for the view volume sooner, at the cost of track 2 work in the atmosphere files
    while G3s is still open.
20. **What the mist does by itself.** It forms after dusk and burns off after sunrise from the weather state,
    and low cloud can be climbed through to a summit above it. Narrower readings drop items the plan names.
21. **Lamps in fog** are not planned: the Sun, the sky and the ground light the air; local lights do not.

For `SCENE-VIEWS`, each recorded as an assumption in [its plan](SCENE-VIEWS/PLAN.md#open-for-the-human):

22. **What a reflection leaves out.** No sky, water, clouds or fog of its own, nothing below a least size,
    and Sun shadows from one cascade. Each is a cost the owner can choose to pay.
23. **Ray-traced reflection on water: reversed by the owner on 12 December 2026.** It read "No ray-traced
    reflection. Reflections are rasterised on every device, the Mac included." The owner: "Ray-traced
    reflections on water: yes, try them, under the same quality-settings rule." A view of `SCENE-VIEWS` is
    still rasterised, and where rays run water draws no mirror view ([decision 82](#owner-decisions-track-11)).

For `RIVERS`, each recorded as an assumption in [its plan](RIVERS/PLAN.md#open-for-the-human):

24. **No mist at a waterfall.** A fall has its sheet, its plunge, its foam and its rings, and nothing that
    drifts off it or hangs in the air. From 27 November 2026 a heavy fall also has spray at its foot, thrown up
    where the water lands and falling back within half the fall's height, which the fall draws itself.
    From 12 December 2026 particles have an owner, `PARTICLES`; whether the fall's foot moves to it is for
    `RIVERS`' next plan, and nothing of `RIVERS` changes until then.
    Mist is a medium in the air, which is the weather's through `ATMOSPHERE`'s view volume, so it needs a seam
    with `CLOUDS` after its WP14. The owner can ask for it; the fall record already carries what it needs.
25. **A river that answers its lake.** Raising a lake swells its outlet, by the outlet's own sill, at once along
    the whole river. This goes beyond decision 17's "prepared, not live" without a live solver; a rise still
    does not travel downstream.
26. **Rivers behind a selection.** The island shows the solved rivers only when the selection is on, until
    `WATERS` closes, so `WATERS`' reviews see the island they were written for.

For `PUDDLES`, each recorded as an assumption in [its plan](PUDDLES/PLAN.md#open-for-the-user):

27. **Rain in the air, splashes and canopy drips: commissioned by the owner on 22 December 2026.** It first
    left out streaks, splashes, drops on the lens and sound. On 22 December 2026 ("And yes plan the rain work",
    for the visual battery Codex session), `PUDDLES` `WP10` to `WP13` plan unified wind-slanted sheltered
    streaks, surface drop splashes and post-shower canopy and eave drips through stateless schedules thinned
    by a quality knob (`Off` to `Ultra`), independent of `PARTICLES` WP1 ([decision 102](#owner-decisions)).
    Drops on the camera lens and rain sound stay out of `PUDDLES`.
28. **Connected wind-driven weather: overturned in part on 22 December 2026.** Rain is no longer restricted
    to one uniform vertical rate: `PUDDLES` `WP10` and `WP11` link spatial precipitation flux and 3D drop
    velocity from `CLOUDS`'s convective `FrontFrame` (alongside authored rain) to 2.5D wind-slanted world and
    moving-boat shelter and spatial ground tiles. Drying remains one game- or weather-set rate outside canopy
    and eave drip zones.
29. **Puddles, overland runoff and wet footfalls: overturned in part on 22 December 2026.** Puddles still stand
    only where a game marks ground with a hollows body, and rain still does not raise the water stage of
    prescribed lakes or rivers (whose rain, overland outflow and overboard deck runoff record receipts in C09's
    `external-reservoir` account; [decision 103](#owner-decisions)). Within marked and wet ground, `PUDDLES`
    `WP12` adds visible overland slope runoff feeding pools with travel lag, and `WP14` adds evolving wet
    footfalls on stone, wood, soil and boat decks; deep mud deformation and vehicle tyre ruts stay out.
30. **Rain behind a selection in the V1 valley**, off by default, so the exit scene is unchanged.

For [track 5](#track-5-ray-tracing-and-mesh-shaders-on-the-mac), each recorded as an assumption in
[RAY-TRACING's plan](RAY-TRACING/PLAN.md#open-for-the-human) or
[MESH-SHADING's](MESH-SHADING/PLAN.md#open-for-the-human):

31. **What rays are spent on.** Shadows from the Sun and lamps, soft Sun shadows and ambient occlusion, and
    from 12 December 2026 reflections on water, which the owner asked for: "Ray-traced reflections on water:
    yes, try them". `RAY-TRACING` WP8 shades what a reflected ray hits. Global illumination is not planned.
    The owner can ask for it, as a later plan on the same structure.
    [The hardware-native decision](../design/decisions/HARDWARE-NATIVE-ENGINE.md)'s line "Ray query serves
    shadows and ambient occlusion. Reflections by ray, GI and the rest [...] stay after V1 and unplanned" is
    amended by the same words, and `RAY-TRACING` WP8 writes the amendment there. Its readiness constraints
    were written for a bindless material table at a hit, which WP8 does not use.
32. **What the mesh stages draw.** Cooked placements. Whether the exit scene's 10,000 entities follow is
    decided by the next plan from `MESH-SHADING` WP3's record. The owner can ask for them now.
33. **Nothing in track 5 is a default.** No ray effect and no mesh-stage path is on by default on any
    machine. A person turns each on with a launch setting, it falls back to the path it replaces where its
    feature is missing, and `RAY-TRACING` WP6 and `MESH-SHADING` WP3 record how it looks and what it costs on
    this Mac, timed while other builders work. Making either a default needs a measured win on a quiet
    machine and a rule for which Macs it covers, and in the showcase it would change the V1 exit. The two can
    be turned on together; neither module checks the pair. The mesh stages and the ray effects draw only on
    the Apple tile recipe, so each setting also selects Apple tile where no recipe is named, and a launch
    that names the portable recipe stays on the existing path.
34. **Effects with no portable version: amended for ambient occlusion.** Lamp shadows appear only on a device
    that traces rays, on the Apple tile recipe. On the portable recipe a scene that asks for them draws
    without them and reports why, and no stand-in is planned. Ambient occlusion was held to the same rule
    until 27 November 2026. That day the lead told the owner that the shadow diagnosis found nothing darkens
    where an object meets the ground in shade, because this decision kept ambient occlusion to ray tracing,
    and asked whether to revisit it so the default path gets cheap screen-space ambient occlusion. The owner:
    "Yes, add screen-space ambient occlusion to the default path". So screen-space ambient occlusion is on the
    default path, on the Mac and in Chrome, as `ATMOSPHERE` WP14 builds it
    ([the ruling](#seam-ruling-for-atmosphere-wp14)). Ray-traced occlusion from `RAY-TRACING` stays the higher
    tier where rays run, and replaces the screen-space method there. The two never stack. The plan reads "the
    default path" as the showcase, and records that as [an assumption](ATMOSPHERE/PLAN.md#open-for-the-owner).
35. **Where track 5 sits in the queue.** Behind every V1 work package. Its order among the other work off the
    exit is the lead's; the owner can set it.
36. **wgpu's experimental features.** Both modules depend on them. A fault in wgpu waits for
    `APPLE-PRESENTATION` WP10's pinned copy, and nothing is reported upstream without the owner.

For [track 7](#track-7-the-game-sdk), each recorded as an assumption in
[GAME-SDK's plan](GAME-SDK/PLAN.md#open-for-the-user):

37. **The SDK's design: approved.** The owner, 25 November 2026: "V1 first, Rust only, I'll approve the
    design." On 27 November 2026, asked "Approve the core and take the recommended scope answers?" after a
    fourth round of games in which all four authors would lock the core in, the owner said: "I approve the
    sdk plan." Builders start with [GAME-SDK](GAME-SDK/DESIGN.md#decisions) WP1.
38. **Physics, animation and audio: decided.** The owner, 25 November 2026, asked whether the first release
    should keep the planner's default or add physics and audio: "Planner's default". On 27 November 2026 the
    owner took the planner's recommendations (decision 44), which change that default in two places: audio
    is in, in its small form, behind `AUDIO`, and 3D collision queries with a kinematic move are in, behind
    `SIM-3D`. Rigid bodies and skeletal animation stayed out. On 20 December 2026, asked in chat whether to
    bring 2D rigid bodies into scope now, the owner said: "Yes, build them". So rigid bodies in 2D are in
    the first release, built as [`SIM-2D` WP10 to WP13](SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13)
    ([GAME-SDK's O14](GAME-SDK/DESIGN.md#decisions)). Rigid bodies in 3D stayed out in that answer, and the
    owner brought them in later the same day (decision 93, [GAME-SDK's O15](GAME-SDK/DESIGN.md#decisions)).
    Skeletal animation is `ANIMATION`'s, planned in [track 10](#track-10-game-ai)
    ([the table](GAME-SDK/DESIGN.md#physics-animation-and-audio)).
39. **When SDK builders start.** The plan reads "V1 first" as: beside the road to V1, behind every V1
    work package for a builder. The owner can hold them until the exit closes.
40. **Numbers that agree on every device, in every game: decided.** The owner, 26 November 2026, agreed that
    shared rules replay from input on every device, a game played alone included, and that each player's
    presentation uses ordinary floats ([decision D1](GAME-SDK/DESIGN.md#decisions)).
41. **The names.** The crate `thrum`, the command `cargo play`, and the words proposed in
    [the glossary](GLOSSARY.md).
42. **One way to make a game.** The sky kit and the route milestone G6 delivered are replaced by the SDK at its
    WP10.
43. **The vision and scope document** says game makers come "later" and does not carry the SDK request.
    Adding it is the owner's page.
44. **The SDK's first-release scope: answered.** [Eleven questions](GAME-SDK/DESIGN.md#scope-questions-for-the-owner),
    each with the planner's recommendation, which the owner took on 27 November 2026 with the approval in
    decision 37. In the first release: 3D collision queries with a kinematic character move and no rigid
    bodies in 3D (rigid bodies in 2D came in on 20 December 2026, decision 38, and rigid bodies in 3D later that day, decision 93), gamepads, audio in its small form, multiplayer for 3D games, a host with no window, and a profile
    for every player. Not in it: predicted projectiles and contact, which come first in the release after;
    hits judged as the shooter saw them, after those; skeletal animation, which is the first engine module
    planned after the release; a text field and scrolling lists; and levels from an editor's file, which
    come after the first release.

For [track 8](#track-8-what-the-first-outside-game-asked-for), each recorded as an assumption in
[GAME-SDK's plan](GAME-SDK/PLAN.md#open-for-the-user) or [MATCH-HOSTING's](MATCH-HOSTING/PLAN.md#open-for-the-user):

45. **Publishing `thrum`.** `GAME-SDK` WP24 stops at crates that package and build from their packaged form.
    Three things are the owner's before anything is uploaded: the act itself; a licence, since the repository
    has none and crates.io asks for one; and the package's name, since `thrum` on crates.io is another
    project's crate. The plan works from `thrum-engine` for the package, with the library still `thrum` in a
    game's code, and `thrum-cli` for the tool.
46. **The Mac's native paths for a published game.** The engine builds against patched copies of two wgpu
    crates, through a `[patch]` no dependency can pass on. The plan makes a published `thrum` run on the
    released crates and makes the pinned backend an opt-in that every template writes. The other course is
    to publish the patched copies of three wgpu crates under names of Thrum's own. Sending the patches
    upstream would end the question, and is the owner's to do.
47. **Putting matches on the internet.** `MATCH-HOSTING` WP4: a provider, an account, payment and a name. The
    plan assumes one rented Linux machine in one region first, and a provider's machines near the players
    after the owner chooses a provider.
48. **Who may start a match.** Anyone who has the game, bounded by limits the operator sets. Accounts are not
    planned.
49. **The book's site.** It is built into a folder, with the kit games playable in it. Putting it on the web
    is the owner's.
50. **Signing.** An exported Mac app is not signed, and the Xcode project is run on the simulator. Signing,
    and a phone, need the owner's Apple developer identity.
51. **The order inside `GAME-SDK`.** Its 3D work packages now follow the 2D and online ones the swarm game
    needs, and WP4 is parked until `RAY-TRACING` WP6 and `MESH-SHADING` WP3 are Done. The owner can ask for
    3D sooner. Later on 2 December the owner put a game played alone first, so after WP3 come the tool
    (WP23), the interface (WP6) and the dev link with its tools page (WP28, WP29), ahead of the match and
    hosting. `thrum mcp` (WP32) follows the page, so the inspector waits for nothing of it. WP24 follows them, which is the planner's reading: the owner can ask for it straight after WP6.
52. **One lane.** `GAME-SDK` now holds thirty-three work packages, built one at a time. The tool could be a module
    with a builder of its own, at the price of two builders in `crates/thrum`. The plan keeps one module, as
    the lead's task for it asked: an existing module first, and a new one only where nothing owns the work.
53. **The vision and scope document** does not carry the owner's words of 2 December. Adding them is the
    owner's page.

For [track 10](#track-10-game-ai):

54. **The game AI design: approved on 10 December 2026.** The boundary between engine and game, the three modules
    NAVIGATION, NPC and ANIMATION, and FAUNA's revised boundary. The owner's answer is recorded as "Fold in, then
    unpark", and the work packages of the three that waited for it are in the build queue. NAVIGATION WP6 and NPC
    WP7 and WP9 stay parked until a game or scene asks. FAUNA WP3 and FOREST-ASSETS WP6 were reopened on 22 December 2026.
55. **Whether the forest waits for the herd.** The plan says no: SHOWCASE WP16 shows FAUNA WP2's deer and bird
    as planned, and FAUNA WP3 brings the herd and flock on the engine's modules afterwards. The owner can make
    the forest's delivery wait for FAUNA WP3 instead, which puts all of step 1 to 4 of track 10's order ahead of
    SHOWCASE WP16.
56. **When it starts.** The plan lets the three modules start as soon as they are approved and reviewed, beside
    the forest, as builder slots allow, on the owner's 8 December rule that engine work takes slots first. Only
    NPC WP8 is the racer's. The owner can hold the track until SHOWCASE WP17 instead.
57. **Releasing the SDK's entries.** The SDK's design says nothing on its extension map is built "until the owner
    says so". Navigation and skeletal animation are on the map, and non-player characters would be a new entry.
    The plan reads approval of decision 54 as releasing all three into GAME-SDK WP35.
58. **Motion data.** Rewritten on 10 December 2026. Motion matching no longer waits for spending: ANIMATION
    WP9 makes a motion library for two-legged characters from 100STYLE, which is free under CC BY 4.0 and asks
    only for credit. Licensing is the owner's, so three things are listed.
    (a) Confirming 100STYLE's use, with its credit in the repository and in a shipped game.
    (b) CMU's motion capture database, which would add sitting, reaching and sharp turns. Its own terms allow
    use in a product and forbid reselling the data. It is within the project's bounds and is not used until the
    owner says so, because the terms are not a standard licence.
    (c) Sets under a non-commercial licence, which the plan does not use: LAFAN1, which also forbids passing on
    any changed form, Bandai Namco's sets, and the one dense capture of a four-legged animal, AI4Animation's
    dog. With no such set, animals stay on locomotion sets. Buying or capturing motion is still spending.
    [ANIMATION's table](ANIMATION/DESIGN.md#10-the-motion-library-and-what-it-may-hold) has every set and says
    which licences were read at their source.
59. **Porting Recast's method.** NAVIGATION ports the method of the Recast library into the rules profile under
    its zlib licence, with a provenance record. Zlib is permissive, so the rule against GPL and share-alike code
    is kept. Licensing is the owner's, so it is listed.
60. **Learned characters stay out, and language models have a position.** Rewritten on 10 December 2026.
    Reinforcement-learned rivals are recorded in the research and not planned. For language models the plan's
    position is: none runs in a tick, the engine ships none, and what one says reaches a character as advice
    admitted as input (GAME-SDK WP40), proved with a scripted adviser and no model. The owner's to decide:
    whether that position is right; any hosted model, which is spending; and whether a kit example should run
    a small model on the player's machine, which costs nothing but needs a model whose licence allows it.
61. **The names.** NPC for the module and for a non-player character, because "agent" in Thrum's documents means
    an AI coding agent; and nav agent, nav tile, smart object, percept, point of interest, locomotion set and
    pose texture, all proposed in [the glossary](GLOSSARY.md).
62. **The vision and scope document** does not carry the request of 9 December. Adding it is the owner's page.
63. **The revised base, to approve with decision 54.** The six dogfood games changed the four designs on
    9 December: the engine follows paths (routes), one mesh serves many walkers (nav areas, the query filter,
    nav gates), a dormant character's place has one owner and a game can make a character dormant, a flow field
    has costs and floors and keeps answering while it settles, an option is scored for each target and a game
    can hold a choice, and the SDK's names for all of it are chosen. Approving the track approves these.
64. **AI rivals are driven characters, and a world keeps four seats.** The racer's report asked for a game to
    set its own seat count so twelve craft fit. The plan instead lets a rule drive any number of characters by
    the players' own control function, which changes no invariant of the SDK's core and costs the network
    nothing. The owner can ask for more seats instead.
65. **Three additions to the SDK that are not game AI alone**: solid entities, driven characters with moves
    resolved together, and saves that keep entity references and the engine's AI state. Each is a new entry on
    the SDK's extension map with a work package named for it (GAME-SDK WP37 to WP39), released with this track
    unless the owner holds one back.
66. **The new names**: route, nav area, query filter, nav gate, spot (in place of slot), itinerary, group,
    driven character, solid entity, activity and stance, all proposed in [the glossary](GLOSSARY.md).
67. **The four gaps' answers, to approve with decision 54.** Routines, the checked order of the passes with
    `npc::standard()`, motion matching with gestures and reach in the base, and advice. Approving the track
    approves these, after the review and dogfood round the owner asked for.
68. **How far a routine may nest.** The plan stops at four forms (one after another, a routine as a step, the
    first that can, alongside) and four deep, and builds no behaviour-tree runtime, editor or planner. The
    owner can ask for more.
69. **More names**: routine, step, adviser, advice, motion database, motion library, gesture (in place of
    "action over the gait") and reach, all proposed in [the glossary](GLOSSARY.md).
70. **The vision and scope document** does not carry the request of 10 December. Adding it is the owner's page.
71. **The second round's base, to approve with decision 54.** [The second dogfood round](#the-second-dogfood-round)
    settled seven things that change what a base type means: a step's wants are set through the step and given
    back, with an exit activity; a body has one mover, and a crossing runs at a nav link or a gate; a choice
    about a percept is a known target that can be lost; a routine holds a carried thing and a character may
    keep a spot; an overlay runs beside the chosen routine; pace, filter, avoidance priority and a rule tied to
    a pass; and on a course the game wants and the engine makes it safe. Approving the track approves these.
    The owner can strike any one, and each is built in a work package of its own or as items that can be
    removed.
72. **Two defaults that act with no line of the game's.** A character on a routine crosses a nav link in a
    straight line at walking pace, and has a shut gate opened when its filter allows it. They make a ladder and
    a door work on the first day, as Unity's and Godot's agents do, and a game replaces either for one kind in
    one line. The owner can ask that both be explicit instead.
73. **What was left out**, in [the table](#what-was-left-and-why). The owner can ask for any of it. Three are
    worth a look because a report ranked them high: a value a routine's steps share (the racer), hearing along
    the mesh in the base (the stealth game), and a game clock for every length of time (the town). Two findings
    are outside this track and are named for the owner: the racer's four seats, which is decision 64 again,
    and SIM-3D WP6's guided move stopping a craft for the rest of a tick on contact.
74. **More names**: exit activity, mover, crossing, carried thing, overlay, pace, known target, course want and
    course answer, all proposed in [the glossary](GLOSSARY.md).
75. **The vision and scope document** does not carry the second round. Adding it is the owner's page.
76. **The third round's base, to approve with decision 54.** [The third dogfood round](#the-third-dogfood-round)
    settled four things: how a routine ends, with a step view, a fixed ended event, an ending on despawn and a
    routine value; a door as one solid entity that is its own nav gate; game time; and a player's character as
    a full body, with a steering answer, a held body and a routine on it. It also took a sense of the game's
    own, the course group's inputs and a spot claimed before it is gone to. Approving the track approves these.
    The owner can strike any one, and each is built as items that can be removed.
77. **Game speed and a day clock are new to the SDK** and are not game AI alone. They are a new entry on the
    SDK's extension map and a new heading, GAME-SDK WP44, released with this track unless the owner holds it
    back. Speed is offered to a game played alone, and a match stays at 1x until the owner asks SESSION for a
    shared speed.
78. **Two more defaults that act with no line of the game's.** A door that is a solid gate is opened for a
    character on a routine whose filter allows it, as decision 72 says of any gate, and shuts itself only
    where the game says `.shuts_after(d)`. A pick-up reserves its thing before the walk.
79. **What was left out**, in [the table](#what-the-third-round-left-and-why). The owner can ask for any of it. One is
    worth a look because its report ranked it first: a Dormant tier that goes on scoring (the town), where the
    plan says Far is that tier and waits for NPC WP6's cost record. Two findings are outside this track and
    are named again: eight seats, which is decision 64, and SIM-3D WP6's guided move stopping a craft on a
    glancing touch.
80. **More names**: step view, routine value, held body, steering answer, game speed, day clock, pace scale,
    line bias and a gate's leaf, all proposed in [the glossary](GLOSSARY.md). **The vision and scope
    document** does not carry the third round. Adding it is the owner's page.

<a id="owner-decisions-track-11"></a>

For [track 11](#track-11-water-to-the-bar-of-grand-theft-auto-vi), each recorded as an assumption in
[PARTICLES' plan](PARTICLES/PLAN.md#open-for-the-user), [RAY-TRACING's](RAY-TRACING/PLAN.md#open-for-the-human)
or [WATERS'](WATERS/PLAN.md#open-for-the-human):

81. **Particles are a module of their own**, and a particle never reacts after it is born: it flies, slows,
    goes with the wind and ends. That keeps spray cheap and still when time is held. The owner can ask for
    particles that bounce or follow a current, as a later plan beside it.
82. **Where reflection by ray sits.** On the Apple recipe only, as the top levels of water's Reflections
    setting, in Ultra and not in High, with no mirror view drawn where rays run. Making it a default on
    this Mac, or anywhere, is the owner's choice from `WATERS` WP39's record.
83. **What a reflection off screen shows.** One flat colour for each object, lit by the right Sun, shadow
    and sky, with no texture, and no light from lamps. Water shows the real picture for whatever is also on
    screen. The owner can ask for full materials in reflections, at a higher cost.
84. **The present crest spray** is replaced by particles only if they look at least as good in the Gale.
85. **More names**: particle kind, particle birth, birth field, particle budget, radiance at a hit,
    reflection colour and reflection by ray, all proposed in [the glossary](GLOSSARY.md).

For [track 14](#track-14-lighting-and-the-camera-as-one-design), each planned as stated and the owner's to
overturn:

86. **Nothing in track 14 is on by default.** A scene asks for bounced light, reflections and each camera
    effect. Turning any on in the showcase, or making one a default of the kit, is the owner's choice from
    `LIGHTING` WP6's and `POST-PROCESS` WP6's records.
87. **No bake is needed.** Probes are lit while the game runs. Chrome gets them after the Mac, through a
    compute tracer, and has the screen-space bounce until then. As first written this said "No bake." The
    owner's decision 94, later the same day, supersedes that exclusion: baked and hybrid lighting are
    optional, and nothing here waits for them.
88. **What a game does itself.** It chooses what is in focus and blends its own looks between places: the
    engine has no autofocus and no post-process volumes. Exposure is never tied to aperture or shutter.
89. **What is not built.** Thick subsurface scattering for skin, wax and snow (`LIGHTING` WP7)
    and reflection by ray on opaque surfaces (WP9) are headings. Lamp shadow maps (WP8) gained items
    for the visual battery on 23 December. Lens dirt, flares,
    film grain, local tone mapping, camera effects on 2D scenes and cooked LUT files are not planned. Baked
    lighting stood in that list until decision 94.
90. **The hold.** `POST-PROCESS` WP4 to WP6 and `ATMOSPHERE` WP32 wait for the lead to lift a hold, at the
    request of the Codex session working on water, air and weather.
91. **More names**: global illumination, screen-space bounce, probe volume, ray provider, compute tracer,
    screen-space reflection, closure, thin translucent surface, camera chain, camera effects,
    scene-luminance meter and grade, all proposed in [the glossary](GLOSSARY.md). The game SDK's own names
    for them (`GAME-SDK` WP118) are not chosen yet.

For [track 15](#track-15-creative-development-and-first-class-3d-physics), each decided by the owner on
20 December 2026 and held in [the vision and scope document](VISION.md#decisions) as its decisions 10 to 13:

92. **Designers and agents iterate on the same game** (vision decision 10). "Keep the existing game SDK, dev
    link and game rules authoritative." Feedback is a pasted marker: "I think this can be as simple as a copy
    and paste reference to a point in the simulation." No in-engine chat, comment store or harness
    integration, and "we're not going to build a UI level designer".
93. **Rigid bodies in 3D are in, now** (vision decision 11). "3D rigid-body dynamics - no let's get this in.
    we need to build for 3d as a first class citizen and do it now. Same for rag dolls and all the rest."
    It supersedes "no rigid bodies in 3D" in decisions 38 and 44. Queries and the kinematic move stay, and
    the 2D bodies, the forest, the guided racer and a finished human character do not wait on it or it on
    them.
94. **Dynamic lighting by default, with optional bakes** (vision decision 12). "Dynamic by default and let
    the agents bake where it makes sense. I don't want baking to slow down the development experience at
    all." It supersedes the exclusion of baking in track 14 and decisions 87 and 89. Decision 86, existing
    opt-outs, the dynamic GI sequence and unrelated holds stand.
95. **The engine first** (vision decision 13). Characters continues in its own repository, Environments is
    left as it is, and the ten creation-tools trials and the move to `thrum-creation` are
    [roadmap only](#roadmap-only-the-creation-tools-track-15). Starting any of them is the owner's.
96. **The 3D solver is chosen by a trial.** `DYNAMICS-3D` WP1 measures a kernel in the rules profile, Rapier
    and Jolt against five gates and records the choice. The owner can overturn it.
97. **No timing is a gate.** `BENCHMARKS` records baselines and tripwires. The brief's figures are questions.
    Publishing a comparison with another engine is the owner's.
98. **Local automatic baking is off** on every device until `BENCHMARKS` shows that a worker does not slow
    editing there. Turning it on for a device is the owner's choice from that record.
99. **More names**: physics step, joint, ragdoll rig, breakable, bond, deformable, shape weight, corrective,
    take, marker, variant, scenario, trial, command table, bake job, bake product, coverage record, lighting
    revision, lightmap layout and benchmark record, all proposed in [the glossary](GLOSSARY.md). The SDK's
    names for 3D bodies are not chosen until `DYNAMICS-3D` WP2 has tried them.
100. **A second SDK module for the 27 later 3D work packages: decided.** Asked whether `GAME-SDK` WP121 to
     WP147 (3D starters, cameras and the five proving scenes) should go into a second module or stay in
     `GAME-SDK`'s queue, the owner answered on 22 December 2026: "Second module". Built in
     [`GAME-SDK-3D`](GAME-SDK-3D/DESIGN.md) (`WP1` to `WP27`, row 61) alongside `GAME-SDK` under
     [ruling 9](#seam-rulings-for-track-15), with the V1 game still first.
101. **Connected rain work packages built by the visual battery Codex session: decided.** On 22 December 2026
     the owner commissioned connected weather for the visual test battery ("the visual test session on Codex
     ... [is] designing a visual battery of tests that it needs to develop to test the engine. If it finds any
     missing features it will ask you to plan them ... and then it should work as the builder its self. ... And
     yes plan the rain work."). Planned in [`PUDDLES`](PUDDLES/DESIGN.md) as `PUDDLES:WP10` to `PUDDLES:WP14`
     (with full items; `WP11` to `WP14` proceed independently once `WP10` lands) plus heading `PUDDLES:WP15`
     (waiting on `WATERS:WP36` and `GAME-SDK-3D:WP9`). All six IDs (`PUDDLES:WP10`, `PUDDLES:WP11`,
     `PUDDLES:WP12`, `PUDDLES:WP13`, `PUDDLES:WP14`, `PUDDLES:WP15`) are built by the owner's visual battery
     Codex session, not by orchestrate's builders, and held by the lead for that session.
102. **Rain streaks, splashes and drips stay independent of particles.** Open-air rain streaks,
     surface drop splashes and falling post-shower canopy/eave drips in `PUDDLES` `WP10` to `WP13` run on
     deterministic world- and moving-receiver-anchored stateless hash schedules thinned by a quality knob
     (`Off` to `Ultra`), requiring nothing from `PARTICLES`. Decision 104 supersedes the earlier hold wherever the
     rain plan mentions it. The rain schedules stay as designed.
103. **No shared contract change (C02, C08, C09) for connected rain; finite lake and river stage rise stays a
     separate owner call.** True-patch vector flux, 2.5D slanted world and moving-receiver shelter, overland
     kinematic routing (`h_runoff`), conserving canopy interception (`C`) and `step_store`-driven wet footfalls
     fit C02, C04, C05, C07, C08, C09 and C10 as written, recording rain, overland outflow and overboard deck
     runoff onto prescribed lakes, rivers and the sea in C09's `external-reservoir` ledger while leaving open
     `WATERS` and `RIVERS` items untouched. If the owner later overturns decision 29 so rainfall and catchment
     runoff raise finite lake stage and swell downstream rivers, C09 would gain an additive conservative
     heterogeneous domain-edge profile co-planned with `WATERS` and `RIVERS`; no work package in `PUDDLES`
     `WP10` to `WP15` waits on it.
104. **The owner released PARTICLES WP1 for the visual battery Codex session** on 22 December 2026,
     “Lift it, for Codex”. That session builds `PARTICLES:WP1` from its approved design and
     `PARTICLES:WP3`, `PARTICLES:WP4` and `PARTICLES:WP5` for [the loading ledge](PARTICLES/DESIGN.md#the-loading-ledge).
     The lead reserves those IDs for the session. `PARTICLES:WP2` remains unheld for orchestrate.
     This exception to the earlier holds in tracks 14 and 15 covers only this work.

105. **The first release and its list: decided.** On 22 December 2026 the owner answered "Adopt both" to the north star draft and the additions of
     that day's review. It fixes the contents, the speed target, the holds to lift, the two-review limit for FOREST-ASSETS WP6 and FAUNA WP3, the
     19 dropped packages and the rule of 40 places. [The north star](NORTH-STAR.md)
106. **Publishing the release: open.** Hosting, spending and licence terms, the cloud volumes from Broadsides first among them.
107. **Whether the release starts the racer: open.** Decision 7 of the vision puts the racer after the forest milestone, whose display refresh the
     release doesn't promise. Until the owner says, the racer's eight `SHOWCASE:WP17` dependencies stay.
108. **Names for the release**: paired timing, porosity and ground colour, proposed in [the glossary](GLOSSARY.md).

For [track 3](#track-3-2d-and-online-play):

7. **When track 3 starts.** The owner put the engine modules beside V1 on 14 November 2026.
   On 15 November the owner gave transport the [last free builder slot](#transports-timing).
10. **A public host.** Play across the internet needs a machine others can reach, a domain and a certificate,
    which is spending and deploying. Until the owner asks for one, "online" is proved between separate processes
    on this Mac over real QUIC and WebTransport under the A0 conditioner. On 2 December 2026 the owner said of
    the swarm game's co-op: "let's get this hosted", as that game's session relayed it. `MATCH-HOSTING` plans
    it up to what runs on this Mac, and decision 47 is what is left for the owner.
11. **Sockets and Chrome under the Codex sandbox.** Decided on 14 November 2026: the project settings give
    Codex `danger-full-access`.
13. **The purpose line.** The vision and scope document still says "3D engine" and requirement E08 of the engine requirements
    still puts pure 2D outside scope. The 10 November goal overrides both; rewording them is the owner's page.
15. **Builders.** Steps 1 and 2 of track 3's order hold three lanes that share no files. With the engine
    modules now beside V1, the settings' two builders choose between a V1 work package and an engine one; this
    plan says V1 first, and the owner can say otherwise.

## Assumptions for modules not yet planned

Each stands until the owner overturns it, and moves to its module's plan, under `Open for the owner`, when that module is planned.

- The sea's assumptions have moved to [SEA's](SEA/PLAN.md#open-for-the-human) and
  [WATERS'](WATERS/PLAN.md#open-for-the-human) plans.
- The `RIVERS` assumptions have moved to [its plan](RIVERS/PLAN.md#open-for-the-human).
- The `PUDDLES` assumptions have moved to [its plan](PUDDLES/PLAN.md#open-for-the-user).
- The clouds' assumption has moved to [CLOUDS's plan](CLOUDS/PLAN.md#open-for-the-human).
- The `SCENE-VIEWS` assumptions have moved to [its plan](SCENE-VIEWS/PLAN.md#open-for-the-human).
- The track 3 assumptions on 2D engine support are in the [renderer](RENDER-2D/PLAN.md),
  [simulation](SIM-2D/PLAN.md) and [interface](GAME-UI/PLAN.md) plans.
- The `MATCH-HOSTING` assumptions are in [its plan](MATCH-HOSTING/PLAN.md#open-for-the-user).
- `SIM-3D`: its shapes are spheres, capsules and cuboids, and its fixed collision is triangle meshes, a
  heightfield and boxes, which is what [the SDK's 3D space](GAME-SDK/DESIGN.md#3d-space-and-a-kinematic-character)
  names. It is a crate of its own beside `thrum-sim2d`, and the simulator proves function, never speed.
- `AUDIO`: "the small form" is one-shot sounds with a voice limit, looped sounds heard from a place, streamed
  music with a cross-fade, and three volumes. It plays on the Mac and in Chrome, and the simulator proves
  function. The owner judges how it sounds once, in `GAME-SDK` WP19, and not in each of `AUDIO`'s work
  packages.

## Log

- 2026-11-10 First module list. Planned from the owner's request above. `CREATOR`, `ATMOSPHERE` WP5–WP6 and
  `APPLE-PRESENTATION` WP1–WP3 gained done-when files; the other modules gained planning notes. Assumptions that belong to a planned module are in that module's plan, under `Open for the owner`; those for modules not yet planned are above.
- 2026-11-11 `CREATOR` revised after its design review. Its profiler could not be built as a reader of the
  existing timing interfaces, so the frame timing feed and its seam ruling were added above, and `CREATOR` WP2
  moved from step 2 to step 5 of the build order, behind `APPLE-TILE:WP3`. No other module's plan changed.
- 2026-11-10 Track 3 added from the owner's second request, quoted in its section: six modules with planning notes, the
  asks of existing modules, interfaces and a build order after the exit. No V1 module's plan, no done-when file
  and no part of the exit changed. The swarm game request’s three defaults are unchanged. Researched: Vampire Survivors' online
  co-op, Factorio's join, WebTransport's browser state and the 2D paths of Bevy, Godot and Unity. Its readings are listed above and stand until the owner overturns them.
- 2026-11-11 Reshaped for orchestrate 1.7.0. The module table now opens the page, in build order and without
  status; the status column, the readiness table's state column and the paragraphs on what was ready or owed are
  gone, since [the status page](STATUS.md) reports them. The capability designs the migration had carried into the
  plans folder went back to `docs/design/modules/`, and the build plan was folded into [the vision and scope document](VISION.md). No
  module's ownership, interface, build order or done-when item changed.
- 2026-11-11 `CULLING` and `EFFECT-GRAPH` planned, each with a design, plan and done-when file, from the owner's
  request quoted in their designs. `EFFECT-GRAPH` has three work packages, so the port's graph condition moved from its
  WP1 to its WP3. [Exact baselines](#exact-baselines) added after `APPLE-TILE` WP2's review found that another module's
  change had moved its baseline unnoticed: three rules, a registry, and a new module with one work package,
  `BASELINE-GUARD`, inserted at row 9 (later rows renumbered). The entity-visibility interface settles the open
  decision between `CULLING` and `CONTENT-LOOP`. No other module's done-when item changed.
- 2026-11-11 `BASELINE-GUARD`, `CULLING` and `EFFECT-GRAPH` revised after their design reviews.
  [Exact baselines](#exact-baselines): rule 2 is now a proof check in `./dev check`, keyed to the exact covered
  content, because `land` cannot hand control back between its rebase and its push; rule 3 is the backstop; the
  Chrome baseline is four retained digest manifests, by a ruling with `APPLE-TILE`. `CULLING` WP2 and `EFFECT-GRAPH`
  WP2 gained `BASELINE-GUARD:WP1` in their dependency lists. `CULLING` no longer builds a live mode switch. No other module's
  done-when item changed.
- 2026-11-13 `CONTENT-LOOP` planned, with a design, plan and done-when file, from the lead's task quoted in its
  design. Three work packages: leases (after `APPLE-PRESENTATION:WP2`), cooked mesh rows with live replacement (after
  `CULLING:WP3`) and the close of G5 (after `APPLE-PRESENTATION:WP3`). The leases interface and the seam ruling for
  row replacement were added above; `SEA` and `CLOUDS` now name `CONTENT-LOOP` WP1, and the port's G5 condition is
  met there. No other module's done-when item changed.
- 2026-11-13 `CONTENT-LOOP` revised after its second design review (MF3). The content-publication interface was
  added: placements, leases and cooked mesh rows switch in one frame, as C05's qualified visual preview asks.
  The leases and entity-visibility lines and the WP2 seam ruling name that frame. C05 is unchanged, and no other
  module's done-when item changed.
- 2026-11-13 `SHOWCASE` planned, with a design, plan and done-when file, from the lead's task. Four work packages, WP5
  to WP8: the populated valley (after `CONTENT-LOOP:WP2` and `CULLING:WP3`), its culling, the three rows from one
  exit configuration, and the review with the V1 exit record (after every other track 1 module's last work package).
  The resolved-selections interface and the exit baselines' row were added above. No exact baseline moves and no
  other module's done-when item changed. `APPLE-PRESENTATION` WP4 to WP11 are still to be planned, and the exit
  waits on them.
- 2026-11-13 `SIM-2D` planned, the first module of track 3, with a design, plan and done-when file, from the
  lead's task. Three work packages: the three-target proof at 10,000 bodies (after `SHOWCASE:WP8`), the queries
  against a brute-force search, and the check that refuses a rule which breaks the profile. Its three interfaces
  now link to its design. No contract, exact baseline or other module's done-when item changed.
- 2026-11-13 `TRANSPORT` planned, the second module of track 3, with a design, plan and done-when file, from the
  lead's task. Two work packages: one host holding Mac, Chrome and simulator clients through A0's conditioner (after
  `SHOWCASE:WP8`), and the hostile, stalled and frozen peers with the close. The message-link interface now links to
  its design and names its limits and the join ticket. Two assumptions moved to its plan. No contract, exact
  baseline or other module's done-when item changed.
- 2026-11-13 `TRANSPORT`'s design review asked for changes, and the message-link row and `TRANSPORT`'s entry now
  say two things the design had left unclear: a close can cut off the last reliable messages sent, and a
  datagram's wait is bounded in the link's own queue only, so `SESSION` rejects old ones by content. No contract,
  exact baseline or other module's done-when item changed.
- 2026-11-13 `RENDER-2D` planned, the third module of track 3, with a design, plan and done-when file, from the
  lead's task. Five work packages: a 2D scene through the game's frame with nothing 3D (after `SHOWCASE:WP8`,
  `APPLE-TILE:WP12` and `EFFECT-GRAPH:WP3`), ten thousand rows that glide in a stable order, crisp sampling at
  every window size, cooked sheets with live edits (after `CONTENT-LOOP:WP3`), and the reference crowd with the
  simulator and the close (after `SIM-2D:WP1`). Its asks of `APPLE-TILE`, `APPLE-PRESENTATION` and `CONTENT-LOOP`
  are settled as [seam rulings](#seam-rulings-for-render-2d) that its own builder builds after V1, so no V1
  module's design, plan or done-when item changed. The sprite-rows, sheets and 2D-scene-half interfaces now link
  to its design. No contract or exact baseline changed.
- 2026-11-13 `RENDER-2D`'s design review asked for two changes, and both reach this page. C07 required every view
  to publish motion, depth, a reactive mask and jitter, which a 2D scene under ruling 1 never makes; C07 and the
  hardware-native frame contract now name two forms, full for every view of a 3D scene and no reconstruction for a
  view of a 2D scene, with the refusal of a provider named for one. Ruling 1 states it. No 3D view's obligations
  changed, so no V1 module's design, plan or done-when item changed. The sprite-rows interface now says the order
  is kept from tick to tick with a band between near rows, replacing a band on each row's own value that the
  review showed could not hold.
- 2026-11-13 `SESSION` planned, with a design, plan and done-when file, from the lead's task quoted in its design.
  Six work packages: the world image (after `SIM-2D:WP3`), the steady match and its faults on the in-memory link
  (after `TRANSPORT:WP1`), the predicted controller, the match on sockets (after `TRANSPORT:WP2`) and the close,
  which writes the rule-set addition into C13. The seam rulings for `SESSION`, the world-image and
  connection-state interfaces and three asks were added above, one of them open for `SWARM`'s planner. Two
  assumptions moved to [SESSION's plan](SESSION/PLAN.md). No other module's done-when item changed.
- 2026-11-13 `SESSION`'s design review asked for four changes; one reaches this page. The line on what keeps a
  miss from spreading now says the digest catches a divergence that lasts to the next digest tick, since a digest
  is taken over one committed endpoint. No interface, seam ruling or other module's done-when item changed.
- 2026-11-13 `SWARM` planned, the last module of track 3, with a design, plan and done-when file, from the
  lead's task. Eight work packages: the owner's pick of a concept (after `SHOWCASE:WP8`), a slice alone at the
  crowd size in the swarm game request (after `SIM-2D:WP3`, `SESSION:WP1`, `RENDER-2D:WP5` and `GAME-UI:WP5`), the whole run, the
  finished content, a rehearsed match (after `SESSION:WP4`), the simulator, co-op on sockets (after
  `SESSION:WP6`) and the close. The seam rulings for `SWARM` settle the three requests in its planning notes and a
  fourth, the window and the page for a game with no sky kit; the ask of core that was open for this planner is
  ruling 4. The last two assumptions for unplanned modules moved to the game's plan. No contract,
  exact baseline or other module's done-when item changed.
- 2026-11-13 `SEA` planned, with a design, plan and done-when file, from the lead's task and
  [its module brief](SEA/BRIEF.md), on the owner's words of 13 November quoted in its design. Ten work packages: the CPU
  model (needs nothing), GPU state (on `EFFECT-GRAPH:WP2`), the first frame at cost (after `EFFECT-GRAPH:WP3`),
  Chrome, bodies and the query, the wake, foam, optics, the whole range in motion (after
  `APPLE-PRESENTATION:WP3`) and the close, which waits for the governor and MetalFX. The body-query, medium-segment
  and quality-knob rows now link to its design, and [three seam rulings](#seam-rulings-for-sea) settle its asks
  of `EFFECT-GRAPH` and the shell. The sea's assumption moved to [its plan](SEA/PLAN.md). No contract, exact
  baseline or other module's done-when item changed.
- 2026-11-13 `CLOUDS` planned, with a design, plan and done-when file, from the lead's task and
  [its module brief](CLOUDS/BRIEF.md), on the owner's words of 13 November quoted in its design. Twelve work packages: the
  CPU weather (needs nothing), shade with no cloud drawn (on `EFFECT-GRAPH:WP2` and `ATMOSPHERE:WP5`), the first
  frame at cost (after `EFFECT-GRAPH:WP3`), Chrome, light through the day, placed volumes with stand-in shapes
  (on `CONTENT-LOOP:WP1`), the weather range, the world lit by clouds, controls and motion (after
  `APPLE-PRESENTATION:WP3`), the accepted library (after the owner's licence), the sea (after `SEA:WP8`) and the
  close, which waits for the governor and MetalFX. The Sun-path row now names the GPU-written field, a row for
  the sky overlay and haze scale was added, and [five seam rulings](#seam-rulings-for-clouds) settle its asks of
  `ATMOSPHERE` and of the two games it is shown in. The clouds' assumption moved to [its plan](CLOUDS/PLAN.md).
  No contract, exact baseline or other module's done-when item changed.
- 2026-11-14 `CLOUDS` revised after [its design review](../../.orchestrate/evidence/CLOUDS/design-review.md).
  [Ruling 1](#seam-rulings-for-clouds) now gives a GPU-written Sun-path field a path direction, a border and a
  far value, so its factor is continuous in the Sun's elevation and across the field's edge; the Sun-path row
  says the same. The note on stacked volumes states how far their mips stay inside a slab. No other ruling,
  contract, exact baseline or other module's done-when item changed.
- 2026-11-14 `SEA` judged again from first principles, on the owner's words of 14 November quoted in
  [its design](SEA/DESIGN.md#the-request): Broadsides is a resource to copy from where a design finds it useful,
  and never dictates one. The layering, query, wake, foam and optics are kept. The ambient sea is now evaluated
  every frame at the display's time, and each part beyond the open sea is a capability a scene can leave out.
  [The port decision](../design/decisions/SEA-AND-CLOUD-PORT.md) and the water decision's open-sea row were
  brought into step, and owner decision 2 now records the sea's reading of the licence. The body-query row says
  "the times they were made from". No seam ruling, contract, exact baseline or other module's item changed.
- 2026-11-14 `CLOUDS` judged again from first principles, on the owner's words of 14 November quoted in
  [its design](CLOUDS/DESIGN.md#the-request). Kept: the weather field and its CPU query, the Sun-path product,
  placed volumes as cells of the field, and light and shade through `ATMOSPHERE`. Changed: one medium whose
  sources are data in place of two paths and a hybrid, capabilities a scene leaves out, the droplets' own phase
  for the first scattering order, drift at the display's time, shapes a game can place itself, and the accepted
  library as the example's content from WP6 with no licence wait. [The port decision](../design/decisions/SEA-AND-CLOUD-PORT.md)'s
  cloud half, the module table's row and owner decision 2 were brought into step. No seam ruling, contract, exact
  baseline or other module's item changed.
- 2026-11-14 Water re-planned as one system, on the owner's words of 14 November quoted in
  [WATERS' design](WATERS/DESIGN.md#the-request). `SEA` is narrowed to the wave field, with WP1 and WP2 unchanged;
  `WATERS` is added with a design, a plan and eleven work packages that carry `SEA`'s old WP3 to WP10 for every body of
  water; `RIVERS` and `PUDDLES` are added with [planning notes](#rivers-and-puddles).
  [Water as one system](#water-as-one-system) gives the decision. The body-query, medium-segment, knob and
  control rows now name `WATERS`; rows for the wave field, the water map and impulse records were added; the
  three sea rulings are now [rulings for `WATERS`](#seam-rulings-for-waters), with ruling 2 covering see-through
  and mirror-still water; `CLOUDS` WP11 waits on `WATERS:WP8`. Track 3's rows are renumbered 19 to 24. No
  contract, exact baseline or other module's item changed.
- 2026-11-14 `WATERS` re-planned after [its design review](../../.orchestrate/evidence/WATERS/design-review.md) asked for changes.
  The water-map row now carries a chart's ends and joins, stage ranges, what preparation refuses and the shore
  margin. the `RIVERS` planning notes gain the chart's ends and how a reach answers its source's stage; the `PUDDLES` planning notes
  gains the seam question of basins that merge, and its wet shore is the sand's darkening under the film
  `WATERS` draws. No contract, seam ruling, exact baseline or other module's item changed.
- 2026-11-14 The owner overturned three of `WATERS`' assumptions: "Scenery reflections we must have ... Camera
  being able to go under water we need to support as well. Breaking waves is something we'd like to have as
  well." `WATERS` re-planned: four work packages added (WP12 surf on the CPU, WP13 surf drawn, WP15 under water, WP14
  mirrored scenery) and its existing numbers kept. `SCENE-VIEWS` added at row 16 with planning notes, the mirror-view
  interface and ruling 4; later rows renumbered. `SEA`, `CLOUDS` and every other module's done-when file are
  unchanged.
- 2026-11-14 The owner: "Oh and for clouds we also need to be taking into account mist / fog. We want a plan
  that's able to deliver on top quality atmosphere." Ownership settled in
  [the atmosphere as a whole](#the-atmosphere-as-a-whole): the weather, in `CLOUDS`, owns every condensate from
  cloud tops to ground mist and the amount of haze; `ATMOSPHERE` owns the air's optics and the view volume that
  integrates air, haze and a medium jointly near the camera. `CLOUDS` gained WP13 to WP16 and three items in WP11;
  `ATMOSPHERE` gained WP7 and WP8 after G3s. Rulings 6 to 8 and three interfaces were added and ruling 4 narrowed.
  `CLOUDS` WP1's items are unchanged. No contract's text and no exact baseline changed.
- 2026-11-14 `SCENE-VIEWS` planned, with a design, plan and done-when file, from the lead's task and
  [its planning notes](#scene-views). Three work packages: entities in a view (after `CULLING:WP3`, `ATMOSPHERE:WP5` and
  `EFFECT-GRAPH:WP3`), cooked placements with the mirror example, and Chrome, cost and the close. The
  mirror-view row became the secondary-view interface, [five seam rulings](#seam-rulings-for-scene-views)
  settle its asks of `EFFECT-GRAPH`, `CULLING`, `ATMOSPHERE`, `APPLE-PRESENTATION` and the cooked draw, and
  C07 gained a paragraph naming a secondary view. `WATERS` WP14 now waits for `SCENE-VIEWS:WP3`. No exact
  baseline and no other module's done-when item changed.
- 2026-11-14 `WATERS` re-planned for light under water, on the bar the owner's words of that day set: the
  caustic field, shafts and a meter that follows the light, in a new WP16 after WP15. Rows for the Sun-path
  factor, the lent Sun visibility and the meter's medium factor were added, with
  [rulings 5 to 7](#seam-rulings-for-waters) for `ATMOSPHERE` and `APPLE-PRESENTATION`. `WATERS` WP1 is
  unchanged. C07's incident meter gained a clause for the medium's transmission. No other contract text, no
  exact baseline and no other module's item changed.
- 2026-11-14 `RIVERS` planned from [its planning notes](#rivers-and-puddles): [design](RIVERS/DESIGN.md), seven
  work packages. The river and fall-record rows were added, with [seven rulings](#seam-rulings-for-rivers) for
  what it builds in `WATERS`' crates. Two of them replace what `WATERS`' design expected of it: the flow has
  wave layers of its own in place of a gain on the wind's cascades, which give a stream nothing in a calm,
  and a river is solved at several levels of its source in place of one prepared flow. `WATERS`' design, plan
  and items are unchanged; its log records the rulings. No contract text, no exact baseline and no other
  module's item changed.
- 2026-11-14 `PUDDLES` planned from [its planning notes](#rivers-and-puddles): [design](PUDDLES/DESIGN.md), seven
  work packages. Rows for the rain record and ground wetness were added, the water-map row names the hollows
  kind, and the impulse-records row no longer lists rain's drops. [Seven rulings](#seam-rulings-for-puddles)
  settle what it builds in `WATERS`' crates, the forward shader and the two games. Three replace what
  `WATERS`' design expected: all the hollows of a stretch of ground are one body in place of a basin for each
  puddle, which is how puddles merge with nothing rebuilt; rain's rings are wave layers in place of impulse
  records; and the shore's film is also drawn over standing rain water. `WATERS`' design, plan and items are
  unchanged; its log records the rulings. No contract text, no exact baseline and no other module's item
  changed.
- 2026-11-14 Four designs revised after their design reviews: `ATMOSPHERE`'s view volume, `SCENE-VIEWS`,
  `RIVERS` and `PUDDLES`. Interfaces changed: the ground band of the Sun-path optical depth holds the whole
  path and is read once, never added to the 2D field ([ruling 7 for `CLOUDS`](#seam-rulings-for-clouds),
  with `CLOUDS`' ruling text and WP14.3 brought into line); a ray that leaves the view volume corrects the sky
  once and added emitters by transmittance alone; a mirror view's air starts at its plane and the reader
  owns the stretch before it ([ruling 3 for `SCENE-VIEWS`](#seam-rulings-for-scene-views), with `WATERS`'
  mirror text brought into line).
- 2026-11-14 The same revision, for water: a chart's samples carry a wetting gauge
  ([ruling 2 for `RIVERS`](#seam-rulings-for-rivers)); the interaction step gains a current ladder in place
  of a weighted mean current (ruling 5); `PUDDLES`' fine interaction level moved to a new work package after
  `WATERS:WP6` (ruling 2), and a hollows body gives the mirror bands of levels in place of the mean of its
  ground ([ruling 8 for `PUDDLES`](#seam-rulings-for-puddles)); the rain bands read the rain's rate over the
  last second, so stopping the rain lets its rings run out (ruling 3), and shelter is up to two layers in a
  column. No contract text and no exact baseline
  changed, and no item of a module other than these four, `CLOUDS` WP14.3 and `WATERS` WP14.2 changed.
- 2026-11-14 `SCENE-VIEWS` and `RIVERS` revised after their second design reviews, one Must Fix each. A
  view's air is laid out from the crossing and held to `ATMOSPHERE`'s own product drawn from there, with no
  transport bound of its own ([ruling 3 for `SCENE-VIEWS`](#seam-rulings-for-scene-views)). A chart's
  wetting gauges are written by the solve from the lower sample's water and from each inflow, so a reach
  that was dry wets when its lip runs, and carriage currents span a region's currents as vectors
  ([rulings 2 and 5 for `RIVERS`](#seam-rulings-for-rivers)). No design, item, test or bound of `WATERS`,
  `PUDDLES` or `ATMOSPHERE` changed, and no contract text.
- 2026-11-14 `SCENE-VIEWS` revised after its third design review, one Must Fix. A view's aerial volume is
  the pass's own for an observer at the plane's height on every line, so a fragment beside a line that
  never crosses the plane reads what the main view reads from the crossing; air from the plane now needs a
  level plane ([ruling 3 for `SCENE-VIEWS`](#seam-rulings-for-scene-views)). Every plane `WATERS` and
  `PUDDLES` give a view is a water level, so no design, item, test or bound of `WATERS`, `PUDDLES` or
  `ATMOSPHERE` changed, and no contract text. Open for `ATMOSPHERE`'s next plan, in its log: the aerial
  pass stops a column at the model's ground, which thins haze just above the horizon for any observer
  near sea level, the main view's included.
- 2026-11-14 `ATMOSPHERE` re-planned for [the air at the ground](ATMOSPHERE/DESIGN.md#the-air-at-the-ground),
  acting on `SCENE-VIEWS`' proposal: a new work package WP9, built before WP6, in which the aerial pass carries a
  line of sight on under the model's ground, with the air's density by its own law and the Sun's light dimmed
  by that air. No interface's arguments or units change. [Exact baselines](#exact-baselines) gains a ruling:
  WP9 changes the default output, all five registered sets are expected to move, and WP9's builder refreshes
  them in its own landing. `WATERS` WP2 now waits for `ATMOSPHERE:WP9`. `ATMOSPHERE` WP7.3 gains probes near
  the ground. No design or item of `SCENE-VIEWS`, `CLOUDS` or `APPLE-TILE` changed, no other item of
  `WATERS`, and no contract text.
- 2026-11-14 Dependency audit, on the lead's task from the owner's word that too few work packages can start at
  once: [the record](../../.orchestrate/evidence/dependency-audit-2026-11-14/README.md) gives a verdict for each of the 82
  edges. Five only set an order: `SCENE-VIEWS` WP1 now waits for `CULLING:WP1`, `PUDDLES` WP6 for `SHOWCASE:WP5`,
  `SHOWCASE` WP8 and not WP7 for `PLATFORM-RUNTIME-MAC:WP3` and `CREATOR:WP3`, and `SWARM` WP3 and WP6, not WP2, for
  `GAME-UI`. `SHOWCASE` WP7.1 no longer asks for `ATMOSPHERE`'s track-2 work packages. The swarm game still waits for the V1 exit, by the
  owner's decision. Nine work packages can start once the running ones finish, as before: the limit is one
  work package a module, two designs not approved and `APPLE-PRESENTATION` WP4 to WP11 not planned.
- 2026-11-14 Two changes, from the lead's task. (1) The owner's decision of that day, quoted in
  [the split](#the-split-of-14-november-2026): the five engine modules of track 3 no longer wait for
  `SHOWCASE:WP8` and keep only the dependencies that section lists. `SWARM` still waits for the V1 exit. A driven world moved from
  `SWARM` WP7 to a new `SESSION` WP7 and the shared iPhone shell from `SWARM` WP6 to a new `GAME-UI` WP6, with their
  rulings. (2) `APPLE-PRESENTATION` WP4 to WP12 planned, seams 5 to 9 settled, and `SHOWCASE` WP7, `WATERS` WP11
  and `CLOUDS` WP12 given their real edges. `APPLE-PRESENTATION` WP1 to WP3 are unchanged.
- 2026-11-14 Track 4 added from two requests of the owner's, quoted in its section: the code review's fixes and
  the game's separation, as six modules (rows 26 to 31) with designs, plans and done-when files. No item of any
  other module changed. `SWARM` WP2 gained a dependency on `GAME-SPLIT:WP4`, since the swarm game is built in the
  games repository; `SWARM`'s paths are re-planned before that work package. Decided here: fixes are built in new
  modules under rulings, because eight owning modules have builders at work and an approved design cannot gain a
  mechanism without stopping them; the game moves after `SHOWCASE:WP8`; no Git history is rewritten.
- 2026-11-14 [Exact baselines](#exact-baselines) gained a ruling on `CULLING` WP3, from the lead's task after
  its builder stopped under rule 1. `CULLING` WP3 builds the forward pass's coverage output and regenerates the
  `APPLE-TILE` references it moves in the same landing; the references stay `APPLE-TILE`'s. `CULLING` WP3.10 was
  rewritten and WP3.11 to WP3.13 added. No item of any other module changed, and no module or work package was added.
- 2026-11-15 Track 4's six designs revised after their first design reviews (16 Must Fix), on the lead's task.
  Settled between modules: shared fixtures are `TEST-SUPPORT`'s second package, `thrum-fixtures`, which the
  proving ground may take as a normal dependency and `GAME-SPLIT` WP2 fills (ruling 9); the device recipe takes a
  restriction for tests (ruling 7); `library-env` exempts the registered test-support package; `TEST-SUPPORT` WP2
  now waits for `GAME-SPLIT:WP2`. `REVIEW-RENDER` WP5 keeps the timestamp resolve in a later submission, because
  the retained Metal evidence outranks the code review's M40. The owner's decisions stand: no history rewrite,
  the game at `/Users/ryannel/Workspace/thrum-games` with path dependencies, `CLOUDS` and `WATERS` unchanged.
  No item of any module outside track 4 changed.
- 2026-11-15 The ruling on `CULLING` WP3 gained "Qualified before the push", after that design's review (MF2):
  the coverage output and the refreshed references are qualified on a local candidate and then pushed together.
  Ownership, the registry, the comparisons and every other module's items are unchanged.
- 2026-11-15 `GAME-SPLIT` revised after its second design review (one Must Fix). `GAME-SPLIT` WP1 now waits for
  `TEST-SUPPORT:WP1`, which delivers the `test-crate-edges` rule the external game check's `boundary` runs; the start order
  and row 31 say so. Ruling 11 gained the verifier's one change: it hands `THRUM_GAMES` to the commands it
  starts. No item of any other module changed.
- 2026-11-15 [Exact baselines](#exact-baselines) gained a ruling on a frame that varies under load, after
  `EFFECT-GRAPH` WP3's builder stopped on one Chrome record of 481 and named `APPLE-TILE`. The planner's reading
  of the retained frames puts the difference on shared triangle edges, the variation `CULLING` WP3 corrects. A
  failed run of that kind may be set aside, with a record, when the whole verifier then passes on the same
  content; the rule ends with `CULLING` WP3's landing. `EFFECT-GRAPH` WP3 gained WP3.9. The registry, the
  verifier, the comparisons, every reference and every other module's items are unchanged.
- 2026-11-15 [Exact baselines](#exact-baselines) gained a ruling on a Chrome record that holds the tick before,
  after `REPO-RULES` WP1's builder stopped on one identity of 481 with every image equal and named `APPLE-TILE`.
  The planner's reading: no drift and no stale key, since the same content passed within the hour; a stall of
  the page left one due tick for the next callback of a fixed capture. A failed run of that kind may be set
  aside, with a record, when the whole verifier then passes. No work package was added to `APPLE-TILE`; the
  correction is `HOST`'s to make and is not planned. The registry, the verifier, the comparisons, every
  reference and every module's items are unchanged.
- 2026-11-15 `TRANSPORT` WP1 waits for `SHOWCASE:WP8` again, after its design review of 15 November (`d686fe75`,
  one Must Fix): decision 1 of the vision and scope document says "transport stays after V1", and the owner's words of 14 November
  name the 2D engine side. The split, the edge table, the build order, row 21 and owner decision 7 say so.
  `SESSION`'s files are unchanged: its WP2 onward wait through `TRANSPORT:WP1`, and the sentence in its design
  that it "waits for nothing of V1's" now holds for its own edges only; reword it when that plan next changes.
- 2026-11-15 The owner ruled on transport's timing: "it can come before V1 if we have space for it, but it's not
  urgent". `TRANSPORT` WP1 no longer waits for `SHOWCASE:WP8`, and `TRANSPORT` is the lowest priority: the lead
  starts its builder only when a builder slot is free. Row 21, the split, the edge table, the build order, its
  entry and owner decision 7 say so, and decision 1 of the vision and scope document carries the ruling. `SESSION`'s files are
  unchanged: its WP2 onward wait on `TRANSPORT:WP1` alone, so its design's "waits for nothing of V1's" holds again.
- 2026-11-15 [Exact baselines](#exact-baselines) rule 2 gained "The covered paths are derived", on the lead's
  task with the owner's approval. `BASELINE-GUARD` gained WP2: the proof key covers the files a verified build or
  comparison reads, taken from Cargo's resolved graph, the scripts' references and the compilers' dependency
  records, in place of a hand list that took in every crate and script. The verifier's command, the registry's
  baselines, every reference, every comparison and every other module's items are unchanged.
- 2026-11-15 "The covered paths are derived" revised after `BASELINE-GUARD`'s fourth design review (MF3): a
  file is covered unless a rule withholds it, in place of a set found from the scripts' imports and quoted
  paths, so a script's optional and listed data files are in the key. A tripwire stands in the verification
  root for each script the key leaves out. No baseline, comparison or other module's item changed.
- 2026-11-15 "The covered paths are derived" replaced by "Unlinked crates leave the covered paths", on the
  lead's task after `BASELINE-GUARD`'s fifth design review returned MF3 a third time. WP2 now keeps WP1's listed
  paths and leaves out only the files of workspace packages Cargo does not link into `v1-game` or
  `thrum-cook`; the derived key, the verification root, unread sources and tripwires are withdrawn and recorded
  as later work in that design. The paragraph keeps its anchor. No baseline, comparison or other module's item
  changed.
- 2026-11-15 [Exact baselines](#exact-baselines) gained the ruling
  [proofs run once, on main](#proofs-run-once-on-main), on the lead's task with the owner's approval. Rule 2
  moved from a proof before each push to one run on main after the merge, by the main-branch check
  `exact-images`; rule 3's item now passes from that shared run and takes no lock; the check in `./dev check`
  only warns. "The covered paths are derived" is withdrawn, and `BASELINE-GUARD` WP2 is planned again as the
  reference guard. `ORCHESTRATE.md` declares `gpu: 2` and `chrome: 1` as shared and `simulator` as exclusive.
  No baseline, comparison or item text of another module changed; only items' `lock` fields did.
- 2026-11-16 `CULLING` WP3's builder stopped before its landing: WP3.10 and the ruling on WP3 said the registry
  stays as it is, and the reference guard, which landed after both were written, refuses moved references
  without a new pin and refresh. Rule 2 now says what a planned refresh changes in the registry: the `pin` and
  `refresh` of each baseline whose reference moved, and nothing else, in a commit that repeats no image proof.
  The rulings on `CULLING` WP3 and `ATMOSPHERE` WP9 say the same and gained anchors for a refresh to name,
  `ruling-on-culling-m3` and `ruling-on-atmosphere-m9`. `CULLING` WP3.10 and `ATMOSPHERE` WP9.5 are written
  again for it. Nothing of `BASELINE-GUARD` or `APPLE-TILE` changed.
- 2026-11-16 The ruling on `CULLING` WP3 lost "Qualified before the push" and gained "Proved once, then
  merged", on the lead's task after a job audit traced about 30% of failed background jobs to the pipeline
  that enforced the old order. WP3 lands as rule 2's planned refresh; its campaign runs once and is tied to main
  through the references. `CULLING` WP3.10 and WP3.11 are written again. The second of two refreshes may take
  the main-branch check's pass as its starting record. No reference, comparison, registry rule or other
  module's item changed.
- 2026-11-16 The display phase added as an interface, with a seam ruling for `EFFECT-GRAPH` WP4, on the lead's
  task after `CLOUDS` WP2 ended `BLOCKED needs_dependency`. `CLOUDS` WP2 now needs `EFFECT-GRAPH:WP4`. No other
  module's item or file changed. `SEA`, `WATERS`, `RENDER-2D`, `HOST` and `SESSION` are named in the ruling:
  their planners read it there.
- 2026-11-16 The ruling on `CULLING` WP3 gained "The loaded proof is made on main", after a design review
  found that the registered references are drawn Direct and so cannot tie a campaign made on the branch to
  the culled and bucket pipelines of the merged build. WP3.11's campaign is taken once on main after the
  merge. `CULLING` WP3.11 is written again. The ruling on a frame that varies under load now also stops a
  module whose own exact comparison varies along triangle edges on content that holds the output. No
  reference, comparison, registry rule or other module's item changed.
- 2026-11-16 The display phase and its ruling revised after the design reviews of `EFFECT-GRAPH` and `CLOUDS`
  each found one Must Fix in it. The phase describes the consumed target, the host's observed time plus its
  lead; the offscreen runner reads the clock once; a prediction past the committed tick is carried a tick at
  a time. `EFFECT-GRAPH` WP4.1 to WP4.4 and `CLOUDS` WP2.7 and WP2.11 are written again and `CLOUDS` gains WP2.13.
  No other module's item or file changed.
- 2026-11-16 `SCENE-VIEWS` ruling 3 and the secondary-view interface now say where a view's camera stands,
  after its design review found one Must Fix: a view reads the frame's caster height map and air shadow
  heights, which are its own only on the main camera's vertical, so a request from a camera off it is
  refused. Every water mirror is on it. `SCENE-VIEWS` WP1.1 and WP2.1 are written again and it gains WP1.13. No
  other module's item, file or design changed.
- 2026-11-16 `SCENE-VIEWS` ruling 3 now has the scene's fit lay the caster height map out from the position a
  camera declares, in every scene, after its sixth design review carried the Must Fix forward: taken back
  out of a view matrix, that position rounds differently by direction and height, so on a texel's edge two
  cameras on one vertical could have maps 32 m apart. A scene with no view changes only at such a camera.
  A reproduction of the showcase valley's cameras expects no registered exact baseline to move
  ([part G](../../.orchestrate/evidence/SCENE-VIEWS/design-proof/README.md)); the verifier decides. `SCENE-VIEWS` WP1.1, WP1.7
  and WP1.13 are written again and it gains WP1.14. No other module's item or design changed.
- 2026-11-16 `T2-CAPTURE` gained WP3 and the ruling on
  [a motion capture that drops frames under load](#ruling-on-a-capture-that-drops-frames), after the
  main-branch check failed four times at realtime motion arms under other modules' GPU tests. A realtime capture
  may now wait for its readback ring instead of dropping, and an incomplete Mac capture exits 75. WP3's builder
  edits `APPLE-TILE`'s matrices and `BASELINE-GUARD`'s verifier under that ruling; neither module's items change.
- 2026-11-17 [Ruling 8 for `CLOUDS`](#seam-rulings-for-clouds) and the air's-haze interface now carry the
  haze's kind, an Ångström exponent, beside its amount, after `ATMOSPHERE`'s f64 reference sky showed the
  colour it gives visible at a low Sun in haze of 20 and 3 km
  ([the check](../../.orchestrate/evidence/ATMOSPHERE/haze-kind-check.md)). The weather state holds it (`CLOUDS` WP16) and
  `ATMOSPHERE` WP7 applies it; the default, 0, is today's grey aerosol, so no scene and no exact baseline changes.
  No contract changed.
- 2026-11-17 Track 5 added from the owner's words, quoted in its section: `RAY-TRACING` (six work packages) and
  `MESH-SHADING` (three), each with a design, plan and done-when file, at rows 32 and 33. A planning probe
  showed wgpu 30.0.1 reaches ray queries and the object and mesh stages on this Mac. Eleven seam rulings, four
  interfaces and owner decisions 31 to 36 were added, and the hardware-native decision's Apple tile row and
  sequencing were brought into step. No V1 module's design, plan or done-when item changed, nothing was added
  to a `SHOWCASE` dependency, and no contract or exact baseline changed. Both design reviews are owed.
- 2026-11-18 Track 5 rulings 1, 4 and 10, the cooked draw path interface and owner decision 33 were amended
  after [MESH-SHADING's design review](../../.orchestrate/evidence/MESH-SHADING/design-review.md): the window asks for
  `mesh-stages` unasked only in a qualified configuration, meshlet storage follows the contribution's resolved
  path and each mesh's eligibility, a material reload covers both forward pipelines, and `Auto` reads the Sun
  shadow method. `RAY-TRACING`'s half of ruling 4 keeps its meaning. No contract or exact baseline changed.
- 2026-11-18 Track 5 rulings 1, 3, 4 and 5, the three ray interfaces, the module table's row 32 and owner
  decisions 33 and 34 were amended after [RAY-TRACING's design review](../../.orchestrate/evidence/RAY-TRACING/design-review.md):
  the window asks for `ray-query` unasked only in a qualified configuration, ray structures follow the scene's
  ray demand and not the device, a contribution offers what it holds and not what a pass draws, ray effects
  resolve only on the Apple tile recipe, and promotion needs a gain as well as no higher cost. No V1 module's
  item, contract or exact baseline changed.
- 2026-11-18 Track 5 rulings 1 and 7, the launch and traced-visibility interfaces, the module table's row 32
  and owner decisions 33 and 34 were amended after [RAY-TRACING's second design review](../../.orchestrate/evidence/RAY-TRACING/design-review.md)
  and the lead's direction, quoted in [its design](RAY-TRACING/DESIGN.md#the-request): no ray effect is promoted
  or chosen by the engine, a ray request that cannot be met falls back to the map frame, a launch gives a
  hardware name as required or preferred, and the frame's timing record gains a whole-frame GPU span.
  `MESH-SHADING`'s half of ruling 1 keeps its meaning. No V1 module's item, contract or exact baseline changed.
- 2026-11-18 Track 5 rulings 1, 7, 8 and 10, the launch and cooked-draw-path interfaces, the module table's
  row 33 and owner decisions 32 and 33 were amended after
  [MESH-SHADING's second design review](../../.orchestrate/evidence/MESH-SHADING/design-review.md) and the lead's direction,
  quoted in [its design](MESH-SHADING/DESIGN.md#the-request): the mesh stages are an opt-in a launch and a
  scene ask for and no host or `Auto` selects them, a `MeshStages` request that cannot be met falls back with
  a reason, the caster view layout is visible to the object and mesh stages on a device that enabled them,
  and whichever of `RAY-TRACING` WP3 and `MESH-SHADING` WP2 lands first adds the whole-frame GPU span. No V1
  module's item, contract or exact baseline changed, and no file of `RAY-TRACING` changed.
- 2026-11-18 Track 5 ruling 7, the cooked-draw-path interface and owner decision 33 were amended and ruling 12
  was added after [MESH-SHADING's third design review](../../.orchestrate/evidence/MESH-SHADING/design-review.md):
  `MeshStages` is met only on the Apple tile recipe, a host may prefer Apple tile where no recipe is named,
  and the timing record's span is named the timed-pass span, with the queued transfers it leaves out
  disclosed. No V1 module's item, contract or exact baseline changed, and no file of `RAY-TRACING` changed.
  Its design still calls the span the whole frame's and says its opt-in leaves the recipe as it is today.
- 2026-11-18 Track 5 ruling 12 and owner decision 33 were amended after
  [RAY-TRACING's third design review](../../.orchestrate/evidence/RAY-TRACING/design-review.md): `RAY-TRACING` WP6 builds
  the recipe preference if `MESH-SHADING` WP3 has not, and its launch selection prefers Apple tile on a
  generation that enabled `ray-query`. Its design now names ruling 7's timed-pass span as that ruling does.
  No V1 module's item, contract or exact baseline changed, and no file of `MESH-SHADING` changed.
- 2026-11-18 `SHOWCASE` WP5 ended blocked on a Sun-shadow strip under the exit scene's balloons. Added
  `ATMOSPHERE` WP10, the aloft-casters interface and [its seam ruling](#seam-ruling-for-atmosphere-m10): the
  caster height map holds the ground and what stands on it, and a marked row is left out of it. `SHOWCASE` WP5
  now waits for `ATMOSPHERE:WP10`. No contract or registered exact baseline changed, and no item of `CULLING`.
- 2026-11-18 `SCENE-VIEWS` WP3 ended blocked asking for a timing sitting with the other builders paused, the
  second last work package to stop that way after `CULLING` WP3. The project's rule now makes every timing a
  tripwire taken under load, a last work package's included; quiet figures wait for one batched window if they are
  still wanted, and only a sitting a design names, as `SHOWCASE` WP8's, pauses the others
  ([settings](../../ORCHESTRATE.md#targets)). `SCENE-VIEWS` WP3.4 was written again to it. No interface,
  contract or exact baseline changed, and no item of another module.
- 2026-11-18 `SESSION` WP1's review found that [ruling 1](#seam-rulings-for-session) asked for two things no build
  could give together: a compiler that refuses a type with half the encoding, and `SIM-2D`'s accepted tests
  left as they were, whose fixtures register such types. The ruling now says those fixtures gain the decoding
  half and nothing else in an accepted test changes. `SESSION`'s design also has a rule set's settings in its
  identity, so the crowd's Crowd and Mixed rules state two. No item of `SIM-2D`, contract or exact baseline
  changed.
- 2026-11-19 `ATMOSPHERE` WP6 ended blocked on "Assign the shipped valley fix and authorize the affected
  APPLE-TILE exact-reference refresh." [The ruling on the valley's lookout rim and sunrise stop](#ruling-on-the-valley-fix)
  gives the valley's source and stop presets to `SHOWCASE`, adds `SHOWCASE` WP9 to fix the rim's mesh and move
  the sunrise stop's hour, lets that work package refresh `APPLE-TILE`'s five sets and write the new cooked root
  into the route files of `APPLE-TILE`, `CULLING` and `EFFECT-GRAPH`, and lets `ATMOSPHERE` WP6 refresh the sets
  once more if its list needs a change to the look. `ATMOSPHERE` WP6 now waits for `SHOWCASE` WP9 and carries the
  verifier as WP6.9. No item of `APPLE-TILE`, `CULLING` or `EFFECT-GRAPH`, comparison or contract changed.
- 2026-11-20 `SHOWCASE` WP9's review failed WP9.6 on the lead's move of the retained references out of
  `docs/evidence/`, which the item's wording forbade. [Exact baselines](#exact-baselines) gained
  [the ruling on where retained references are kept](#ruling-on-relocated-references): a relocation keeps
  every file's name and bytes, and only the paths that say where the references are follow it. The text on a
  planned refresh and the valley ruling point at it, and `SHOWCASE` WP9.6 is written again. No comparison,
  sampling, reference byte or contract changed, and no item of `APPLE-TILE`, `BASELINE-GUARD` or `ATMOSPHERE`.
- 2026-11-20 [Track 6](#track-6-the-cleanup-of-20-november) added from the owner's request, "We want to do a
  code cleanup and consolidation for Thrum", and the cleanup review of that day: `GATE-TIME`, `DEAD-TOOLS` and
  `DEAD-CODE`, rows 34 to 36, and WP3 and WP4 of `TEST-SUPPORT`. The project settings gained the rule that a Done
  item's check is its record, and three rules for wording an item. Open items of `HOST`, `CLOUDS`, `SHOWCASE`,
  `WATERS`, `ATMOSPHERE`, `SWARM` and `PUDDLES` were reworded where a check passed on a missing path or an item
  asked for a file under `docs/evidence`; each module's log says which. `REPO-RULES` WP3 now waits for track 6.
  No Done item, exact baseline, comparison or contract changed.
- 2026-11-20 Track 6 revised after its first design reviews and three owner decisions of that day. The gale and
  every other test over about a minute leave the merge's check whole, under
  [the test tiers](../../ORCHESTRATE.md#test-tiers) now in the project settings, and run in release on main
  (seam ruling 2). All nine benches go. Provenance records are tracked under `docs/provenance` (seam ruling 8):
  `DEAD-TOOLS` gained WP5, built first, and `CLOUDS` WP6 waits for it. Seam ruling 7 now says what the designs
  say: a pinned comparison file is never edited, and a script it imports keeps its name and what the pinned
  files use. Open items of `CLOUDS` and `WATERS` that named the working-folder provenance file were reworded.
- 2026-11-20 Track 6 revised a third time, in one pass over `GATE-TIME`, `DEAD-TOOLS`, `DEAD-CODE` and
  `TEST-SUPPORT`: the second design reviews' Must Fix findings, the hardening pass, and the owner's decision that
  the merge tier is targeted, which the lead gave as "Every merge runs only the tests for what the change
  touches, and the full workspace runs on main." New work packages: `GATE-TIME` WP6 (tests behind a Cargo feature)
  and WP7 (the merge selection), `DEAD-TOOLS` WP6 and `TEST-SUPPORT` WP5 (six rules frozen before their cleanups).
  Seam rulings 9 to 11 and four interfaces were added, the wave table gained `TEST-SUPPORT`, and the test tiers
  in the project settings were written again. No Done item, exact baseline, comparison or contract changed.
- 2026-11-20 `GATE-TIME` and `DEAD-TOOLS` revised after their third design reviews. Seam rulings 9 to 11 and
  three interfaces now say what the designs say: the main-tier list covers a package's feature tests whole or
  by binary; the merge selection has declared edges, and its accepted risk includes every work package's Ready
  for Review; `script-caller` takes a done-when item's check as naming a script, so a proof tool is tracked.
  The test tiers in the project settings carry the same risk text.
- 2026-11-20 `GATE-TIME` revised a fifth time, for the owner's words with WP1 landed and a merge's check at 21 to
  24 minutes: "A 20min merge check still sounds crazy. Tests are meant to be fast." The goal is about five
  minutes for a typical landing, and a merge-tier test takes about ten seconds or less; both are assumptions for
  the owner. A measurement put 20 of the 23 minutes in test binaries run one after another. New work packages: WP8
  (tests side by side through cargo-nextest, a measured test build, a limit on one test) and WP9 (tests over ten
  seconds made fast or moved to the main tier). Seam ruling 2 changed, ruling 12 and one interface were added,
  and the test tiers in the project settings say the same. No other module's dependency changed.
- 2026-11-21 `GATE-TIME` WP8 gained one fix in the engine, by the lead's decision: the wait in
  `FrameHost::capture_pixels`, in `APPLE-TILE`'s frame host, which failed when another thread's poll took its
  readback's completion and stopped WP8's merge. Seam ruling 12 and track 6's table say so, and `APPLE-TILE`'s
  log records the hand-over. No module's dependency changed.
- 2026-11-21 `GATE-TIME` revised for four changes the owner approved that day, "These all sound really
  reasonable": the smallest world, logic without a device, fewer test binaries, and a measurement of where a
  builder's session goes. All four are `GATE-TIME`'s. Two are rules in the project settings' test tiers and
  routes of WP9 and WP3; WP10 (the measurement) and WP11 (one test binary a package) are new. Seam ruling 13 and two
  interfaces were added. `TEST-SUPPORT`'s plan did not change, and no module's dependency or open item changed.
- 2026-11-21 `GATE-TIME` and `TEST-SUPPORT` revised for the test guard rules the owner approved that day, "Yes,
  plan it". `GATE-TIME` gained WP12 (three counts that only fall, and two report lines) and WP13 (the stop at ten
  seconds, with one second run alone); `TEST-SUPPORT` gained WP6 (the kit's small target, and the block and
  entries on writing a test), which WP12 waits for. Seam ruling 14 and two interfaces were added, and the
  project settings gained three rules for the tests a plan adds. The hourly whole run on main keeps no `gpu`
  lock. No other module's dependency or open item changed.
- 2026-11-24 [Exact baselines](#exact-baselines) no longer assigns the scheduled run to work-package items.
  Orchestrate refuses `main-check` from an item check. The lead's working assumption is that the scheduled
  `exact-images` run and the merge-time reference guard suffice for ordinary landings. Planned refreshes
  and verifier-specific qualifications keep their own proofs.
- 2026-11-25 [Exact baselines](#ruling-on-the-wasm-a-chrome-capture-runs) gained a ruling on the Wasm a Chrome
  capture runs, after three reviews of `GAME-SPLIT` WP3 found the verifier recording the hashes of the normal
  bundle while the captures drew the proving bundle. `BASELINE-GUARD` gained WP3: the record names the Wasm
  each capture instantiated, and a run fails when it differs. No reference, definition or other module's
  dependency or open item changed. `GAME-SPLIT` WP3 is not held for the fault.
- 2026-11-25 `EFFECT-GRAPH` gained WP6, [the tick stage](EFFECT-GRAPH/DESIGN.md#the-tick-stage-wp6), with
  [a seam ruling](#seam-ruling-for-effect-graph-wp6) and the tick-pass interface, after `WATERS` WP19 ended
  `BLOCKED needs_dependency`: its body query rode the frame and waited for an admitted view. `WATERS` WP19 now
  depends on it, with its items unchanged, and `WATERS`' design says the query is admitted by the tick. No
  contract's words, no other module's dependency or open item, and no exact baseline changed.
- 2026-11-25 [The seam ruling for `EFFECT-GRAPH` WP6](#seam-ruling-for-effect-graph-wp6) now covers one place
  in each of two shells, after the design's review found a tick pass submitted outside the iPhone's lease and
  held behind the Mac's wait for a frame slot: the render actor asks before that wait, and the render owner
  gives its host a permission made of its lease. The tick-pass interface row, every other module's item and
  dependency, and every exact baseline stand.
- 2026-11-25 [The seam ruling for `EFFECT-GRAPH` WP6](#seam-ruling-for-effect-graph-wp6) revised after the
  design's second review. The iPhone's permission is checked on entry and again last before the submit, on
  the request's epoch and the background flag, so a tick submission has the guarantee a frame's section has
  and the ruling no longer claims more. `thrum-app`'s sky world hands a game's fixed update each tick's
  endpoint, the third place WP6 builds outside the seam, so `WATERS` WP19 posts with its world's own
  identity. The tick-pass interface row, every other module's item and dependency, and every exact baseline
  stand.
- 2026-11-25 [Seam ruling 1 for `RENDER-2D`](#seam-rulings-for-render-2d) now says what the 8-bit stage of a
  float-mode 2D host is, after the design's review found that a recording of such a host would lack the
  interface the player sees: `GAME-UI`'s float-mode stage draws into the float target only. `RENDER-2D:WP6`
  builds the stage as the 8-bit mode's output up to capture's read. Owed by `GAME-UI`'s planner before WP1
  starts: its mechanism 1 says the stage draws into both outputs of such a frame, and WP1 gains the comparison
  of a recording with a visible overlay against the 8-bit mode's frame. No interface row, no other module's
  item or dependency, and no exact baseline changed.
- 2026-11-26 Track 7 revised for `GAME-SDK`'s rewritten design, in track 7's section only. The owner agreed to
  an industry review's recommendations and asked for "the best possible design". Ruling 1 gains rectangles,
  capsules, a level's fixed collision and a character move in `thrum-sim2d`, and checks a game's `rules`
  module built on its own; ruling 2 asks core for a barrier after each registered system, replacing "spawns
  land when a tick ends"; ruling 3 gains local input, storage for saves and a pause; ruling 8 gains a texture
  on an entity row's material. `GAME-SDK` gains WP11, WP12 and WP13; the work packages `SWARM` waits on keep
  their numbers and outcomes. Owner decision 40 is recorded as decided and 44 added. No other module's
  section, item, dependency or interface row changed.
- 2026-11-25 Track 7's rulings revised after `GAME-SDK`'s design review 2, in track 7's section only: ruling 3
  says where the SDK reads whether an encoded picture was submitted, with the game contract as built; ruling 5 covers every package of a game, a
  kit game or a template by where it is, with the registry's list of packages on the engine's own API, so a
  package cannot leave the SDK-only rule by not naming `thrum`; ruling 8 names the path an entity's `Model`
  is drawn by, the 3D scene's entity rows with `CONTENT-LOOP`'s cooked mesh rows, and leaves the cooked
  placement as built for scenery. Owner decision 38 is recorded as decided. No other module's section, item,
  dependency or interface row changed.
- 2026-11-25 Track 7's rulings revised after `GAME-SDK`'s design review 1, in track 7's section only: ruling 1
  gains the profile's refusals of files, sockets, processes and standard input and a check of a game's own
  rule crate; ruling 5 lets a game hold a rule crate of its own and keys the SDK-only rule on naming `thrum`,
  so `GAME-SPLIT` WP4 and `GAME-SDK` WP8 may land in either order; ruling 6 has WP4 write the kit games on the
  SDK and WP10 remove the old route; new ruling 8 names the work for models that turn and scale between ticks,
  and WP4 waits for the V1 work packages that hold the instance passes, which row 37's `Needs` now names. No
  other module's section, item, dependency or interface row changed.
- 2026-11-25 Track 7 added from the owner's request for a game SDK, quoted in its section: one module,
  `GAME-SDK`, row 37, with its design, plan and done-when file, ten work packages named and the first two with
  items. No builder starts it before the owner approves its design. No work package on the road to the V1 exit
  gained an edge. `SWARM` WP2, WP3, WP5 and WP6 gained edges to it and `SWARM` is to be re-planned onto the SDK;
  `CREATOR`'s kit and docs pass to it at its WP10. Owner decisions 37 to 43 added.
- 2026-11-26 `APPLE-PRESENTATION` WP17 (the display's full 120 Hz at full screen on the built-in display) joined
  the work packages the V1 exit rests on, from [the module's design review](../../.orchestrate/evidence/APPLE-PRESENTATION/design-review.md).
  `SHOWCASE` WP8 gained the edge `APPLE-PRESENTATION:WP17` and WP8.12 lists it; WP7 still needs only WP11, which
  closes at a steady 60 Hz at full screen as an interim rate. The module table's row 13, the exit coverage table,
  step 7 of the build order and [the planning note](#apple-presentation-wp4wp11-g4) follow. No other module's
  item changed.
- 2026-11-27 [Seam rulings for CLOUDS](#seam-rulings-for-clouds) gained ruling 9, from the diagnosis of `CLOUDS`
  WP15: a contribution may hold storage sized by the scene's extent, prepared with the frame host's own targets,
  and a resize in which no contribution needs more is as it was. The `CLOUDS` builder had added the hook without
  a ruling, and three reviews each found a regression in another resize
  ([the log](CLOUDS/LOG.md#wp15-diagnosis)). No other module's item changed.
- 2026-11-27 Track 7 revised for `GAME-SDK`'s design of 27 November, in track 7's section and its owner
  decisions only. The owner asked to "lock in the shape of the SDK, not design every feature" and to "bring
  multiplayer back into scope". `GAME-SDK` gains WP14 (a 3D match on screen), which waits for its own WP4 and
  WP5; the work packages `SWARM` waits on keep their numbers and outcomes. Owner decision 44 records question
  6 as answered and names the ten still open. The interface rows' links follow the design's new sections. No
  ruling, no other module's section, item, dependency or interface row changed.
- 2026-11-27 The owner answered `APPLE-PRESENTATION` WP17's question on full screen: "So the 120 upscale for
  full screen." `APPLE-PRESENTATION` gained WP18 (the output scale) before WP17, and WP17 its items;
  `ATMOSPHERE` gained WP12 (the chart cadence), which WP17 waits for, with `SHOWCASE:WP7`; `SHOWCASE` WP8.6,
  WP8.14 and WP8.12 were reworded to the output scale. The interfaces gained the output scale, and the
  environment products and quality knobs rows say what changes from `ATMOSPHERE:WP12`. Two seam rulings, the
  module table's rows 7 and 8, the exit coverage table, step 7 of the build order and
  [the planning note](#apple-presentation-m4m11-g4) follow. `REVIEW-RENDER`'s plan still parks M31 in its own
  words, and `GAME-UI` is not re-planned for an interface over a scaled 3D picture. No other module's item
  changed.
- 2026-11-27 `WATERS` WP16's builder ended `BLOCKED needs_dependency`: its caustic field is drawn, and
  `simulate` gave an effect a compute pass only. `EFFECT-GRAPH` gained WP7, a `simulate` pass that draws into
  its effect's own textures, under [a seam ruling](#seam-ruling-for-effect-graph-wp7), and `WATERS` WP16 now
  waits for it. The effect-passes interface row and the module table's row 15 follow. `WATERS`' design and
  items, every contract's words, every Done item and every exact baseline stand.
- 2026-11-27 The owner reported Sun shadows in the showcase that flicker, leave props floating and stop at a
  line. `ATMOSPHERE` gained WP13: the Sun cascades become a nested set round the camera. It adds
  [a seam ruling](#seam-ruling-for-atmosphere-wp13) and [a baseline ruling](#ruling-on-atmosphere-wp13) under
  which its builder refreshes `APPLE-TILE`'s day sets in its own landing. No interface row, no other module's
  section, item or dependency, no contract and no line of the exit coverage table changed. Left for the lead
  and the owner: whether the V1 exit waits for WP13, which `SHOWCASE` WP8.12 does not list; `SHOWCASE` WP8
  naming the refresh of its two thresholded baselines; and taking `APPLE-PRESENTATION` WP17's sitting on a
  frame that holds WP13's cost.
- 2026-11-27 `RIVERS` WP11, the heavy fall, moved ahead of its WP7 with a technique chosen in
  [its design](RIVERS/DESIGN.md#the-heavy-fall-at-the-highest-gauge): layers about the sheet and spray at the
  foot, drawn by ruling 7's pass with that pass's outputs. Owner decision 24 says so: a heavy fall has spray at
  its foot and still no mist. No ruling, no interface row and no other module's item changed.
- 2026-11-27 Track 7 changed for the owner's approval of `GAME-SDK`'s design: "I approve the sdk plan", in
  answer to "Approve the core and take the recommended scope answers?". In track 7's section, its owner
  decisions and the module table only. Decisions 37, 38 and 44 record the approval and the eleven answers.
  The yeses add `GAME-SDK` WP15 to WP19 and two engine modules to be planned, `SIM-3D` (row 38, 3D collision
  queries and a kinematic move) and `AUDIO` (row 39, sound), each with what it owns, the interface the SDK
  asks of it and its planning input. Ruling 3 gains pad input in the shells and a host with no window, ruling
  4 says a pad works a modal through `GAME-UI`'s bindings as built, and ruling 9 is new. No other module's
  section, item, dependency or interface row changed, and nothing `SWARM` waits on moved.
- 2026-11-27 The owner amended decision 34: "Yes, add screen-space ambient occlusion to the default path",
  asked after the shadow diagnosis found that nothing darkens where an object meets the ground in shade.
  `ATMOSPHERE` gained WP14, after WP13, and from it owns the scene's ambient occlusion: a screen-space method
  on every recipe, with `RAY-TRACING`'s rays as the traced method that replaces it where a scene asks and rays
  run. It adds [a seam ruling](#seam-ruling-for-atmosphere-wp14), [a baseline ruling](#ruling-on-atmosphere-wp14)
  under which its builder refreshes all five of `APPLE-TILE`'s sets, and an ambient occlusion interface row.
  The traced visibility row, track 5's rulings 6 and 10, the two ownership rows, the module table's rows 8
  and 32 and C08 follow. `RAY-TRACING`'s design and its unstarted WP6 are re-planned to match, and WP6 waits for
  WP14. No Done item, no other module's item or dependency and no line of the exit coverage table changed.
  Left for the lead and the owner: whether the V1 exit waits for WP14, as for WP13; `SHOWCASE` WP8 naming the
  refresh of its two thresholded baselines; taking `APPLE-PRESENTATION` WP17's sitting on a frame that holds
  WP14's cost; and whether the starter scene and the SDK's 3D scenes ask for occlusion by default, which is
  `CREATOR`'s and `GAME-SDK`'s to plan.
- 2026-11-29 Row 40 adds the [shipped V1 frame cost pass](#v1-frame-cost) ahead of the new WP17 sitting, following the owner's direction of 28 November.
- 2026-12-01 The owner retired SWARM. Track 3 keeps its five engine modules. The swarm-survival game is an
  external consumer of the public SDK. GAME-SPLIT's local game gate and repository move serve the V1 showcase.

- 2026-12-01 Placed the [exit light and content repairs](#ruling-on-the-exit-light) ahead of SHOWCASE WP8 after the six stops failed whole-look review on all three rows.
- 2026-12-02 ATMOSPHERE WP18 stopped on the flat west view at sunset. Added SHOWCASE WP11, the exit's own terrain west of the lookout, ahead of it under [the same ruling](#ruling-on-the-exit-light). No registered exact set moves.
- 2026-12-02 SHOWCASE design review: the exit scene gets a surface field of its own terrain for Ground weather, and a west-view fault that fails ATMOSPHERE WP18 returns to SHOWCASE ahead of WP18, not to WP10. [The west view](#ruling-on-the-exit-light)
- 2026-12-02 Added [track 8](#track-8-what-the-first-outside-game-asked-for) from the nine requirements of the first game built outside the repository. One new module, `MATCH-HOSTING`, row 41. `GAME-SDK` gains WP23 to WP30 and is reordered for that game, with WP4 parked. `AUDIO` gains WP5. Seam rulings 10 to 17.
- 2026-12-02 The owner put a game played alone first. [Track 8](#track-8-what-the-first-outside-game-asked-for)'s order inside `GAME-SDK` changed: WP23, WP6, WP28 and WP29 come after WP3, ahead of WP24, the match and hosting. `GAME-SDK` gains WP31, the dev link in a match, which takes the conditioner of ruling 13 from WP28. Ruling 15's opening lines for the sprite-scenes and interface guides move from WP25 to WP23 and WP6. No interface and no other module's work package changed.
- 2026-12-02 `GAME-SDK` design review of the new order: `thrum mcp` leaves WP28 for a new WP32, after the tools page (WP29), so nothing only an agent's connection needs holds up the inspector. [Track 8](#track-8-what-the-first-outside-game-asked-for)'s waits table, what the game can use in order, R7's row and decisions 51 and 52 say so. No interface and no other module's work package changed.
- 2026-12-02 The lead's ruling after SHOWCASE WP11's third failed review: WP11 closes on its data and row checks, and the look of the west view's rock moves to SHOWCASE WP12, parked after the V1 exit with WP13, which retakes the exit's comparisons. ATMOSPHERE WP18 judges the light on the land as it stands. [The west view](#ruling-on-the-exit-light)
- 2026-12-03 ATMOSPHERE WP18's second stop: the shaded land at `sunset-sun` is not a fault of the light, WP18 repairs the square shadows a low Sun casts from the caster height map, and it records the game's graph texts again for the exit's air. No interface and no other module's work package changed. [What WP18 lands](#ruling-on-the-exit-light)
- 2026-12-03 ATMOSPHERE design review, Must Fix 1: the horizon march does not shade the blocked ground at `sunset-clear-sun`, so WP18 corrects whichever stage an isolating frame finds and changes the march only on that evidence. No interface and no other module's work package changed. [What WP18 lands](#ruling-on-the-exit-light)

- 2026-12-04 Added [track 9](#track-9-the-engine-for-the-racer) for the next outside game. Each racer package waits for SHOWCASE WP8. The 3D SDK prerequisites and the two-pad sitting are visible in the new module.

- 2026-12-05 Added the forest valley showcase before track 9 and gated the racer packages on SHOWCASE WP17. The four visual modules are released for this goal.

- 2026-12-09 Added [track 10](#track-10-game-ai), game AI, from the owner's request as the lead gave it: "decide what Thrum, as a modern and powerful game engine, should provide for game AI, and what stays as stand-alone code in the forest valley showcase." Three modules, NAVIGATION, NPC and ANIMATION, rows 48 to 50, every work package parked for the owner's approval. FAUNA keeps WP1 and WP2 unchanged and gains a WP3 heading; GAME-SDK gains a WP35 heading. No building work package, item or design file changed. Researched: Unreal 5.9, Unity, Godot 4.7, Photon Quantum, Recast and studio talks, in [the game AI record](../design/research/GAME-AI-2026-12-09.md).
- 2026-12-09 Track 10's seam rulings changed after NAVIGATION's design review: NAVIGATION WP1 may add a read-only primitive visitor and a piece's bounds and layer to `crates/thrum-sim3d`, and the navigation overlay is drawn by a second NAVIGATION crate, `thrum-nav-overlay`, which GAME-SDK WP35 takes behind its rendered feature. "The navigation look" is now "the navigation overlay". No building work package or item changed.
- 2026-12-09 NAVIGATION WP3 to WP6 were given items at the lead's task, ahead of [track 10](#track-10-game-ai)'s order, which gives the later work packages items after GAME-SDK WP35's three small games. To keep that order in effect, NAVIGATION WP3 depends on GAME-SDK WP35, so what those games find still reaches a planner before any of the four is built. WP5 depends on CONTENT-LOOP WP10. No interface or seam ruling changed.
- 2026-12-09 NPC WP2 to WP9 were given items at the lead's task, ahead of [track 10](#track-10-game-ai)'s order, which gives the later work packages items after GAME-SDK WP35's three small games. To keep that order in effect, NPC WP4 depends on GAME-SDK WP35, so what those games find still reaches a planner before WP4 to WP9 are built. WP3 depends on NAVIGATION WP2 and WP8 on SIM-3D WP6. `thrum-npc` does not depend on `thrum-nav`: a host connects NAVIGATION's corners and boundary edges to it, so NAVIGATION's interface is unchanged. The ambient swarm's GPU part is a second NPC crate, `thrum-npc-ambient`. No other module's work package, item or design changed.
- 2026-12-09 [Track 10](#track-10-game-ai) revised from six dogfood games, at the owner's request as the lead gave it: dogfood the game AI plan across several kinds of game "so the SDK base design is solid and expands cleanly, without planning every feature". NAVIGATION gains routes, nav areas, the query filter and nav gates (a new WP7, after WP2). NPC renames slots to spots and changes smart objects, scored choice, tiers, senses and flow fields. ANIMATION gains activities, stances and a written pose stack (a new WP8). The game SDK's names for all of it are chosen in its design, with solid entities, driven characters and saves that keep AI state as new entries (WP35 to WP39, headings only). NAVIGATION WP3 and NPC WP4 no longer wait for GAME-SDK WP35, because the six games did what its three small programs were to do, and NPC WP3 now waits for NAVIGATION WP7. Owner decisions 63 to 66 list what is new to approve. Every work package of the track stays parked.
- 2026-12-10 FAUNA WP3 was given items at the lead's task, ahead of the owner's approval of [track 10](#track-10-game-ai), and is parked for it. FAUNA's design is rewritten to the revised boundary. A new FOREST-ASSETS WP6, parked with it, delivers the deer's trot and gallop, named hooves, activity clips and a hind skin, and the hawk's perched and landing clips. Rows 45 and 46, the forest interfaces table and track 10's order follow. FAUNA WP3 depends on NAVIGATION WP7, NPC WP5, ANIMATION WP8 and FOREST-ASSETS WP6, and FOREST-ASSETS WP6 on ANIMATION WP8. No building work package, item or other design changed.
- 2026-12-10 [Track 10](#track-10-game-ai) replanned at the owner's request as the lead gave it: "the game-AI plan must become a modern, intuitive and expressive SDK for 2026; replan, then another review and dogfood round." Four gaps answered: routines (NPC WP10 and WP6.7), the checked order of the passes with one line in the SDK, motion matching on a free motion library with gestures and reach (ANIMATION WP9, WP6 rewritten, WP10), and advice from outside the tick (GAME-SDK WP40, a heading). GAME-SDK gained "characters at a glance" and WP41 as a heading. Decisions 58 and 60 were rewritten and 67 to 70 added. NAVIGATION, FAUNA and FOREST-ASSETS are unchanged, and the track stays parked.
- 2026-12-10 [Track 10](#track-10-game-ai) revised from the second dogfood round, at the lead's task: "Fold the second game-AI dogfood round into the NAVIGATION, NPC, ANIMATION and GAME-SDK designs and plans, so the owner can approve the game AI base and the parked work can reopen." [The second dogfood round](#the-second-dogfood-round) lists what was taken, what was left and why. Seven base decisions: wants set through a step and given back with an exit activity; one mover for a body, with crossings; known targets; carried things and kept spots; overlays; pace, filter, priority and a rule tied to a pass; and course steering as a want. NPC gains WP11 and WP12 and items in WP2, WP5, WP6, WP7, WP8 and WP10. NAVIGATION gains WP7.12 and WP6.8. ANIMATION's items are unchanged. GAME-SDK's WP35, WP36, WP38, WP39 and WP40 gain scope as headings. FAUNA and FOREST-ASSETS are unchanged. Owner decisions 71 to 75 added. No building work package or item was touched, and the track stays parked.
- 2026-12-10 SHOWCASE WP15 unblocked from `needs_dependency`: three sessions tuned the game and stopped on deliveries it only composes. TERRAIN gains WP3 (a riffle that breaks white by its bed, and bank and cliff materials, as a new valley root), FOREST-ASSETS gains WP7 (the ground kit of materials and cover forms) and WP8 (close crowns for the climb), and VEGETATION gains WP4 (a continuous forest floor derived round the eye). WP15 depends on TERRAIN WP3, VEGETATION WP4 and FOREST-ASSETS WP8. No interface changed: RIVERS' breaking band and solver, the C05 valley binding's shape and the plant family format stay as they are. No building work package or item was touched.
- 2026-12-10 The owner approved the game AI design of [track 10](#track-10-game-ai), recorded as "Fold in, then unpark". The work packages of NAVIGATION, NPC and ANIMATION that waited for it are Not Started in each plan's order. NAVIGATION WP6 and NPC WP7 and WP9 stay parked until a game or scene asks, and FAUNA WP3 and FOREST-ASSETS WP6 stay parked until a planner reopens them. No design, item or dependency changed.
- 2026-12-11 Owner, as the lead gave it: "Yes, plan it", of a shared build cache per module. `GATE-TIME` gains WP34, first in its queue, and [ruling 17 of track 6](#seam-rulings-for-track-6): a builder's `target` is a link to its module's bounded cache, one checkout owns it at a time, and a takeover keeps only third-party output, because Cargo 1.100 ran one checkout's binaries for another when two shared a target directory. No other module's work package, item or dependency changed.
- 2026-12-12 Added [track 11](#track-11-water-to-the-bar-of-grand-theft-auto-vi) from the owner's three decisions on water of that day, after `WATERS`' design review found they stopped at that module's edge. One new module, `PARTICLES`, row 51. Owner decisions 23 and 31 are reversed in the owner's words, with the matching `SCENE-VIEWS` assumption. `RAY-TRACING` gains WP8, the radiance at a hit, ahead of its WP6, with rulings 14 and 15 of track 5. `WATERS` WP38 and WP39 get items and a new WP40 takes spray off breaking waves. Decisions 81 to 85. No building work package or item changed, and no item of `WATERS` WP36, WP37 or WP11 or of `RAY-TRACING` WP6.
- 2026-12-12 Owner, as the lead gave it: "make the delivery, build and orchestration process as efficient as possible; its performance is the project's bottleneck." `GATE-TIME` gains WP36 to WP42, after `PLATFORM-RUNTIME-MAC` WP9, and [ruling 18 of track 6](#seam-rulings-for-track-6): a check runs only the steps its change touches, a main-branch check reports a busy Mac as unjudged, checks judge only what differs from the last commit they passed on, and `workspace-tests` moves to every four hours while `gpu-tests` stays hourly. No other module's files or items change.
- 2026-12-12 `RAY-TRACING`'s design review found that water, the first caller of the radiance at a hit, could not be given it: a list admits ray demand only if every leaf supports candidate preparation, and the water did not. [Ruling 16 of track 5](#seam-rulings-for-track-5): `RAY-TRACING` gains WP9, which opts the water and the water scene's craft and floats in, `PARTICLES` WP1 opts its own contribution in, and `WATERS` WP39 waits for both. The radiance-at-a-hit interface row names the condition. No building work package changed, and no item of `WATERS` WP36, WP37 or WP11 or of `RAY-TRACING` WP6.
- 2026-12-13 Added [track 12](#track-12-the-code-review-of-12-december) from the lead's task on the code review of 12 December (`038917660`; 64 must fix). Round one is planned with items: 15 work packages in eleven modules for the 20 findings about checks, tools and records (`GATE-TIME` WP43 to WP47 between WP38 and WP39, `TEST-SUPPORT` WP9, `PLATFORM-RUNTIME-MAC` WP12, `REPO-RULES` WP6 ahead of WP3, `SIM-2D` WP4, `GAME-SDK` WP46 ahead of WP4, `CONTENT-LOOP` WP12 ahead of WP10, `WATERS` WP41 ahead of WP37, `CLOUDS` WP48 ahead of WP29, `MESH-SHADING` WP4 and `MATCH-HOSTING` WP8 ahead of WP3). Round two, the 42 engine findings, is grouped by owner in the track and left to those modules' planners. SC3-4 is not fixed, with the reason; R6a-2 and C1a-3 wait for the medium round. No building work package or item changed. Tried on `93c996a17`: the iPhone build has not compiled since 5 December.
- 2026-12-15 `APPLE-PRESENTATION` WP29 unblocked from `needs_dependency`: `ATMOSPHERE` gains WP31 immediately after running WP29 and ahead of WP30 so `crates/thrum-render/src/atmosphere/reflection.rs` creates its reflection bind group layout through `DeviceSite::create_bind_group_layout`, giving `atmosphere governed specular prefilter` a Metal stage key during harvest, and `APPLE-PRESENTATION` WP29 depends on `ATMOSPHERE:WP31`. No interface or building work package's items changed.
- 2026-12-15 Routed four external valley free-exploration findings behind round one and ahead of unstarted feature work, leaving running builders (`ANIMATION` WP4, `ATMOSPHERE` WP29, `CLOUDS` WP49, `GATE-TIME` WP48, `RAY-TRACING` WP10 and `SIM-2D` WP8) and in-progress `WATERS` WP36 untouched: `COOKED-DRAW` WP8 (main-view frustum culling for ordinary static placements and single-level `MeshLod` surfaces on both cooked draw paths while keeping Sun shadows, mirror reflections, ray instances and C07 history), `CREATOR` WP7 (`SkyGame` ambient occlusion request, completed-frame and `ProfileWindow` method-and-cost readout, and cooked surface material occlusion across `thrum-app`, `thrum-render` and `thrum-asset-gpu`, serialized after `COOKED-DRAW` WP8), `VEGETATION` WP21 (3D radial distance `|world_pivot - eye|` and persistent Sun-caster hysteresis removing the 5.98 cm `clip.w = 0.05` canopy shadow drop, aligned with unstarted WP11 and WP19), and `WATERS` WP53 (per-pixel opaque distance retention across `2×2` reduced `water gather` blocks at `Preset::Medium` removing the moving dotted rim at emergent rock contacts, after WP41 and ahead of WP49). All four prove on Thrum-owned scenes on Mac Metal and Chrome WebGPU with zero private inputs in qualification or Git.
- 2026-12-15 Planned two Talos-inspired capabilities in `GAME-SDK` from the owner's 15 December request ("1. An agent's change-and-see loop... 2. Tracing one input through the game"), with no fifth module and zero overlap with water (`WATERS`, `RIVERS`) or running builders (`ANIMATION` WP4, `ATMOSPHERE` WP31, `CLOUDS` WP49, `GATE-TIME` WP48, `SIM-2D` WP8): `GAME-SDK` owns the inner edit-and-see loop (`WP30`, `WP90`, `WP93`) and replay input tracing (`WP91`, `WP92`), while `CONTENT-LOOP` keeps cooked assets and `DevServer`, `CREATOR` keeps `thrum-controls`, `COOKED-DRAW` keeps 3D `MaterialReload`, and `GATE-TIME` keeps merge and main test tiers. Extended [ruling 18 of track 8](#seam-rulings-for-track-8) so `FrameHost` scene replacement also serves `thrum_app::offscreen::Offscreen` in windowless `thrum mcp` runs, added ruling 19 for an optional 2D `SpritePass` WGSL shader hook (`RENDER-2D`, Done) and a read-only `Router` disposition witness (`GAME-UI`, Done), moved unattended `WP30` (`WP30.1`–`WP30.5`) plus new `WP90`–`WP92` ahead of `WATERS`-gated `WP86`, and split WP30's attended foreground Mac window sitting to `WP93` ahead of `WP19`.
- 2026-12-15 Revised [`CREATOR` WP7](CREATOR/DESIGN.md#ambient-and-material-occlusion-on-skygame-wp7) and [its seam ruling](#free-exploration-culling-skygame-contact-light-canopy-shadow-continuity-and-medium-rock-contact) after the [`CREATOR` design review](../../.orchestrate/evidence/CREATOR/design-review.md), leaving running builders (`ANIMATION` WP4, `ATMOSPHERE` WP30, `GATE-TIME` WP48, `RAY-TRACING` WP8, `SIM-2D` WP8) and all `PLATFORM-RUNTIME-WEB` and `COOKED-DRAW` work packages untouched: `SkyGame` requests optional `HardwareFeature::RayQuery` and `Recipe::AppleTile` across Mac windows, `Offscreen` and native sky captures when `AmbientOcclusionMethod::Traced` is requested; `thrum_app::web::WebShell` delivers every drained `FrameSample` to `Game::observe_frame` in submission order without requiring `Game::frame_timing_demand() == Some(true)` ([`PLATFORM-RUNTIME-WEB`](PLATFORM-RUNTIME-WEB/DESIGN.md#completed-frame-game-observation-creator-wp7-seam), preserving profiler-off untimed browser runs); `AmbientOcclusionReport` sums `sample.gpu_pass_ns` across the active AO method's passes; and `MeshPlacement::occlusion` / `occlusion_texture` also carry through `SkinnedPlacement` ([`COOKED-DRAW`](COOKED-DRAW/DESIGN.md#material-occlusion-on-cooked-surfaces-creator-wp7-seam)).
- 2026-12-18 `GAME-SDK`'s open work packages were reordered from the owner's words, "Let's get everything moving that we can, like the export.", so that none which can start queues behind one that waits ([the order and its reasons](GAME-SDK/DESIGN.md#the-work-packages)). WP26 and WP27 lead. WP47–WP56, WP86, WP57–WP65, WP74–WP76 and WP25 follow, then WP4, WP14, WP16, WP17 and WP87, then the river, weather and planting packages (WP66–WP73, WP77, WP78, WP83, WP84, WP88 and WP89), with WP8, WP93, WP19, WP9 and WP10 last. This supersedes "before WP74" under [Walking-scale terrain materials](#walking-scale-terrain-materials): WP87 still follows WP65 and `TERRAIN` WP4, and WP74–WP76 no longer wait behind it. No interface, item or `depends_on` changed, and no other module's work package.
- 2026-12-19 `GAME-SDK` moved the docs an agent builds from, and frame inspection for agents, straight after its export, on the owner's request through the lead ([the order and its reasons](GAME-SDK/DESIGN.md#the-work-packages)). WP25 now holds the chapters for today's surface, a guard against the book and the SDK drifting, `llms.txt` and a fresh agent, and a new WP97 builds the site. WP85, WP79 and WP80 were cut to the 2D scene an SDK game draws today and unparked, since that needs nothing from another module. Their valley scope is WP96, WP94 and WP95, parked on deliveries that no module has planned: depth and identity layer readbacks (`T2-CAPTURE`), visible identity and surface outputs (`COOKED-DRAW`, `TERRAIN`, `VEGETATION`), pass begin and end times with owners (the frame timing feed, `CREATOR`), resident bytes by owner, tile and plant decisions per view, culled counts by kind (`CULLING`) and `VEGETATION`'s close-pair records ([what has landed and what has not](GAME-SDK/DESIGN.md#what-the-3d-observations-wait-for-wp94-to-wp96)). No interface, seam ruling or other module's work package changed.
- 2026-12-19 `GAME-SDK` WP85 stopped on its item that pass times and the uncovered part sum to the timed span: on Metal the passes overlap, and the frame timing feed gave durations with no endpoints. [Ruling 20 of track 8](#seam-rulings-for-track-8) lets WP85 add each timed pass's begin and end to the feed, which the timing collection already holds, and [the feed's row](#interfaces) names them. WP85's items now ask for the span split into time one pass covers, time several share and time none covers ([the design](GAME-SDK/DESIGN.md#what-a-frame-cost-wp85)). No item, test assertion or reference of another module changed.
- 2026-12-19 `DEAD-TOOLS` gained WP7, the maturity ledger compacted to one row for each capability, from the owner's answer to the lead that day, "Yes, compact it." [Ruling 19 of track 6](#seam-rulings-for-track-6) and one row of [its interfaces](#interfaces-track-6) say what every module's landing writes to the ledger from then on. No other module's design or item changed: the ten open items that ask something of the ledger are read as the ruling says.
- 2026-12-19 Added [track 13](#track-13-what-the-story-led-2d-game-asked-for) from the lead's task on the story-led 2D game's first five engine requests, with the owner's words: "be careful to assess each feature request and test to see if it belongs in the Thrum engine. Test this against whether it belongs in the game or in the engine, use leading game engines as your reference for how to decide and lean on a planner to help you make the call." All five are engine work, each with a part left to the game. `RENDER-2D` gains WP12 to WP15 (2D light, and values for a game's shader) with rulings 5 and 6; `GAME-SDK` gains WP99 and WP100 after WP85 (the camera rig, packed sheets) and WP101 and WP102 after WP47 (a whole-screen fill, backdrop layers), with ruling 21 of track 8 for `GAME-UI`'s fill. No module is new, and no item of a running or Done work package changed.
- 2026-12-20 Added [the second batch](#the-second-batch-from-all-three-games) to track 13 from the lead's task on what the three demo games asked, with the owner's words: "be careful to assess each feature request and test to see if it belongs in the Thrum engine. Test this against whether it belongs in the game or in the engine, use leading game engines as your reference for how to decide and lean on a planner to help you make the call." `GAME-SDK` gains three bug fixes ahead of everything else it has not started (WP103 to WP105), WP106 to WP112 and a heading for WP113, an item on WP99 for zoom and an offset, and WP56 rewritten to draw a level by the cells in view. `GAME-UI` gains WP7 to WP9 (styled text, images and fonts, text in the world) under its ruling 6, `RENDER-2D` WP16 and WP17 (shapes, particle effects) under its ruling 7, and `SIM-2D` WP10 to WP13 (2D rigid bodies), parked because the owner's O4 keeps rigid bodies out of the first release. No module is new, and no item of a running or Done work package changed.
- 2026-12-20 Added [the third batch](#the-third-batch-from-the-swarm-game) to track 13 from the lead's task on the swarm game's E15 to E17, under the owner's words of 19 December quoted in the entries above. All three are `GAME-SDK`'s: WP114 (a match stays paused while any player's pausing modal is open; a bug, placed straight after the running WP103), WP115 (with no window the screen's clock is the ticks run) and WP116 (a game dresses the standard lobby, and a second description of one scene type is refused). No module, interface or seam ruling changed.
- 2026-12-20 The owner, asked in chat whether to bring 2D rigid bodies into scope now: "Yes, build them". `SIM-2D` WP10 to WP12 are back in the build queue with no statement or proof changed, and WP13 stays parked for WP10's trial alone. Row 20 of the module table, row W1, the order and seam ruling 5 of [the second batch](#the-second-batch-from-all-three-games), its interface row and owner decisions 38 and 44 now say rigid bodies in 2D are in the first release; `GAME-SDK`'s design records it as O14 and amends O4 and O8. Rigid bodies in 3D and skeletal animation stay out. The vision and scope document does not speak of rigid bodies and is unchanged. No work package or item of `GAME-SDK`, or of any running work package, changed.
- 2026-12-20 Added [track 14](#track-14-lighting-and-the-camera-as-one-design) from the owner's words in chat that day: "I think we're post V1 already. Let's get GI in now and just start fleshing out and polishing up Thrum. Please look at each of these feature requests holistically. Assess what fits in a modern powerful game engine, compare it to how unreal and unity or other major engines implement it and build in a cohesive design. Rejecting a feature as something the game will need to develop is a viable answer." The deferral of global illumination in [the post-V1 section](#held-open-for-after-v1-cluster-level-of-detail-dynamic-gi-and-virtual-shadow-maps) is lifted; [the decision](../design/decisions/LIGHTING-AND-CAMERA.md) judges the five requests and the coverage list against Unreal, Unity, Godot and Bevy. Two new modules, `LIGHTING` (row 53: a screen-space bounce, a probe volume, the thin translucent closure, screen-space reflection) and `POST-PROCESS` (row 54: bloom, depth of field, motion blur, the scene-luminance meter, the grade and lens stage), each with a design, plan and done-when file. `RAY-TRACING` gains WP11, a compute tracer for rays where a device has none. C07 and C08 gained the lines, the vision and scope document records the owner's words as decision 9, and the glossary twelve proposed names. Rulings 1 to 8, six interface rows and owner decisions 86 to 91. `POST-PROCESS` WP4 to WP6 are parked and `ATMOSPHERE` WP32 is a heading, on a hold the lead lifts for the Codex session working on water, air and weather; nothing was written in `WATERS`, `CLOUDS`, `SEA`, `RIVERS`, `PUDDLES`, `ENVIRONMENT`, `PARTICLES`, `VEGETATION`, `RENDER-2D` or `SIM-2D`, and `WATERS` WP41 and its consumers are as they were. Log lines in `ATMOSPHERE`, `RAY-TRACING`, `COOKED-DRAW`, `APPLE-PRESENTATION`, `APPLE-TILE`, `CREATOR` and `GAME-SDK`. No running or Done work package's item changed.
- 2026-12-20 The owner, in chat, about dozens of `thrum-*` folders in `/Users/ryannel/Workspace`: "If these still need to exist can we move them to a containing folder so my workspace stays clean?", then "Yes, clean it up". The lead moved four folders into `/Users/ryannel/Workspace/thrum-projects/`, and `REPO-RULES` gained WP7, ahead of its WP3, for the two that scripts find beside the main checkout: the games repository `thrum-games` and the local evidence store `thrum-evidence-store` ([the design](REPO-RULES/DESIGN.md#one-folder-for-what-sits-outside-the-checkout-wp7)). `REPO-RULES` owns where those folders sit; `GAME-SPLIT`'s design gives the games repository's new place, and row 26, the track 4 ownership and interface tables and seam ruling 2 say it here. No item of another module changed. The designs of `PLATFORM-RUNTIME-MAC` and `V1-FRAME-COST` write the old path of the games repository once each, in passing, and are read as the new one until a planner next revises them.
- 2026-12-20 Returned `SIM-2D` WP13 to the build queue on the lead's task, now that WP10's trial and WP11 and WP12 are Done. [Seam ruling 5](#the-second-batch-from-all-three-games) no longer parks it: the 2D body names are settled in [`GAME-SDK`'s entry](GAME-SDK/DESIGN.md#rigid-bodies-in-2d), a control function that takes its `Body2d` joins the rows of its control table that are not run ahead, and what each call must do is in [`SIM-2D`'s design](SIM-2D/DESIGN.md#through-the-sdk-wp13). No module, row of the module table or interface between modules changed.
- 2026-12-20 [Exact baselines](#ruling-on-the-shared-receiver-light) gained a ruling on the shared receiver light, on the lead's task after `exact-images` failed twice on `3155ad0f2`. Commit `33d0b7320` moved the end of the opaque forward fragment into one shared function, and Metal compiles the new shape to slightly different arithmetic. `APPLE-TILE` WP19 refreshes the sets that moved. No interface between modules changed.
- 2026-12-20 Added [track 15](#track-15-creative-development-and-first-class-3d-physics) from the owner's words as the lead gave them: "Ok fold this all into the orchestrator plan". It applies decisions 10 to 13 of the vision and scope document (`82cb0fc78`) and brings in the reviewed brief, `docs/design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md`. Six new modules, rows 55 to 60: `DYNAMICS-3D`, `DEFORMABLES`, `LIGHT-BAKING`, `PLAY-REVIEW`, `PLAYTEST` and `BENCHMARKS`. All 132 of the brief's engine candidates have a module in [the coverage table](#where-each-candidate-goes-track-15): 16 work packages have items, 65 are headings with fixed IDs, 27 are named with fixed IDs in `GAME-SDK`'s design because its plan file is at its size limit, and 24 are left with fifteen modules whose folders were not written in. `SIM-3D` gains WP7 ahead of WP6, `ANIMATION` WP12 to WP14 ahead of WP5, `CONTENT-LOOP` WP25 and WP26 ahead of WP23, and `GAME-SDK` WP119 and WP120 after WP115. Owner decisions 38, 44, 87 and 89 are amended in the owner's words and 92 to 99 added. C03, C05 and C08 gained lines. The ten creation-tools trials are roadmap only and `CREATION-TOOLS` is not a module. No item, proof or `depends_on` of an existing work package changed, no hold was lifted, and nothing was written in the folders track 14's ruling 7 holds.

- 2026-12-20 Continued [track 15](#where-each-candidate-goes-track-15) for “Ok fold this all into the orchestrator plan”. Of 24 labels left, 17 gained IDs in twelve modules. AUDIO WP7 and CREATOR WP9 have items. Fifteen gained headings. Seven await clearance under ruling 6. No earlier work package, hold or creation trial changed.
- 2026-12-21 [Exact baselines](#a-fixed-capture-that-stalls) amended on the lead's task after `exact-images` failed on `df8b17c77` with `chrome-day-scene-linear` ordinal 443 recording tick 562, alpha 1 in place of tick 563, alpha 0 on identical pixels. `HOST` gains WP7 ahead of WP6 ([its design](HOST/DESIGN.md#a-fixed-capture-commits-every-due-tick-wp7)) so a `mode=fixed` Chrome capture commits every due tick in the call without the 2 ms real-time slice, editing the shared capture page and browser bindings only for that selection, and `REPO-RULES`' deferral assumption is removed. No reference, pin, comparison or running work package changed.
- 2026-12-22 On the owner's answer "Second module", moved `GAME-SDK`'s twenty-seven later 3D starters, cameras, workflow trials and five proving scenes (former `GAME-SDK` WP121 to WP147) into [`GAME-SDK-3D`](GAME-SDK-3D/DESIGN.md) (row 61, `WP1` to `WP27`), with full items for `WP1` (`H1`), `WP2` (`U3`), `WP3` (`G1`) and `WP4` (`K1`), headings for `WP5` to `WP27`, updated cross-module references in `BENCHMARKS`, `CONTENT-LOOP`, `AUDIO`, `GAME-UI`, `ANIMATION` and track 15's tables, and [seam ruling 9](#seam-rulings-for-track-15) for concurrent `GAME-SDK` and `GAME-SDK-3D` builders sharing `crates/thrum`, `tools/thrum-cli` and `docs/sdk/`. Gave `GAME-SDK` WP35 its items (`WP35.1` to `WP35.7`) in place after WP82, including `Shown<Model>`'s clip-mark words for `ANIMATION` WP7. Ready-for-review `GAME-SDK` WP106, every running builder's work package (`COOKED-DRAW` WP6, `DYNAMICS-3D` WP3, `GAME-SDK` WP99, `LIGHT-BAKING` WP1, `LIGHTING` WP3, `PLAY-REVIEW` WP1, `POST-PROCESS` WP1, `VEGETATION` WP5) and the V1 game's priority are unchanged.
- 2026-12-22 Planned connected wind-driven weather, moving-boat deck wetting, overland slope runoff, post-shower canopy/eave drips and evolving wet footfalls in [`PUDDLES`](PUDDLES/DESIGN.md) (`WP10` to `WP14` with items, `WP15` as a heading waiting on `WATERS:WP36` and `GAME-SDK-3D:WP9`) from the owner's 22 December commission ("And yes plan the rain work") for the visual test battery's Codex session. All six new work packages (`PUDDLES:WP10` to `PUDDLES:WP15`) are built by that Codex session and held out of orchestrate's builders ([decision 101](#owner-decisions)); `WP11` to `WP14` proceed independently once `WP10` lands. Added [seam rulings 9 to 13 for `PUDDLES`](#seam-rulings-for-puddles), four proposed glossary terms (`canopy drip`, `overland runoff`, `moving receiver`, `wet footfall`), amended owner decisions 27 to 29 and added decisions 101 to 103. Zero shared contracts (`C02`, `C08`, `C09`), zero held modules (`PARTICLES` WP1, `WATERS`, `RIVERS`) and zero running work packages (`COOKED-DRAW` WP6, `DYNAMICS-3D` WP3, `GAME-SDK` WP47, `LIGHT-BAKING` WP2, `LIGHTING` WP3, `PLAY-REVIEW` WP1, `PLAYTEST` WP2, `POST-PROCESS` WP1, `TEST-SUPPORT` WP10, `VEGETATION` WP5, `WATERS` WP36) changed.
- 2026-12-22 Revised [`DYNAMICS-3D`](DYNAMICS-3D/DESIGN.md) (`WP6`, `WP8`) and [`GAME-SDK`](GAME-SDK/DESIGN.md) (`WP16`) after [`DYNAMICS-3D`'s design review](../../.orchestrate/evidence/DYNAMICS-3D/design-review.md): unified `Body3d` control-prediction refusal on `T0241`, scoped `DYNAMICS-3D` WP6's public-SDK floor contact proof to `Body3d::fixed()` with unit-tested `ContactPartner::LevelPiece` -> `Contact3d { b: None }` translation, sequenced `GAME-SDK` WP16 after `DYNAMICS-3D:WP6` to reuse `Collider3d` (`.turned`, `::compound`, `.sensor()`) and wire `Level3d`'s `FixedLevel` and stable `LevelPiece` IDs (plus `LevelMut3d::remove` sleeping-island wake) into `physics3d::step`, and settled `Copy` inline caps on `Collider3d::compound` and `Body3d::applied_forces()`, five-kind `Joint3d` limit readers/mutators, and `#[derive(Settings)]` on `examples/workshop-3d`. Every running builder's work package (`ANIMATION` WP13, `GAME-SDK` WP100, `LIGHT-BAKING` WP3, `LIGHTING` WP4, `PLAY-REVIEW` WP1, `POST-PROCESS` WP1, `RENDER-2D` WP17, `VEGETATION` WP5) is untouched.

- 2026-12-22 [Decision 104](#owner-decisions) assigns the approved PARTICLES WP1 and the new [ledge responses](PARTICLES/DESIGN.md#the-loading-ledge) to the visual battery Codex session. WP3 and WP4 precede the unheld WP2. WP5 joins the real stack to the budget. The remaining E1 and E3 scope and GAME-SDK-3D WP18 stay in track 15.

- 2026-12-22 The owner on the north star draft: "Adopt both". [The north star](NORTH-STAR.md) replaces the draft, with [its section](#the-first-release), seven rulings
  and decisions 105 to 108. New: `BENCHMARKS` WP9 and WP10, `CULLING` WP6, `LIGHTING` WP18 and WP19, `V1-FRAME-COST` WP11, `COOKED-DRAW` WP14, `POST-PROCESS` WP7,
  `ATMOSPHERE` WP33, `CLOUDS` WP56, `WATERS` WP55, `PLATFORM-RUNTIME-WEB` WP5 and `SHOWCASE` WP19 to WP21. Reopened: `POST-PROCESS` WP4, `FOREST-ASSETS` WP6 and `FAUNA` WP3.
  Joined: `RIVERS` WP16 into WP18, `WATERS` WP51 into WP50. Dropped by the owner: 19 packages, listed in the north star. No work package being built or reviewed changed.

- 2026-12-22 Added [the ruling on `CULLING` WP6](#ruling-on-culling-wp6) after [its design review](../../.orchestrate/evidence/CULLING/design-review.md). Every opaque
  fragment entry keeps writing the coverage output, and WP6 changes only what Metal is handed for it, in one place. No other module's work or interface changed.

- 2026-12-23 Added [the fourth batch](#the-fourth-batch-from-river-gun) to track 13 from River Gun's `ENGINE-FEEDBACK.md`, which the owner asked on 22 December to go to the planner "for it to figure
  out". New with items: `POST-PROCESS` WP8. New headings: `POST-PROCESS` WP9, `AUDIO` WP11, `CREATOR` WP11, `COOKED-DRAW` WP15, `GAME-SDK` WP149 and `GAME-SDK-3D` WP28 and WP29. All are later than the
  first release, and [the north star](NORTH-STAR.md) is unchanged. No work package being built, and no existing item, changed.
