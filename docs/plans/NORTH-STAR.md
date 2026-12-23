# North star: the first release

**Adopted by the owner on 22 December 2026** ("Adopt both"), with the speed and lighting fixes the review of that day found.
This page fixes what is in the first release, the order and the date. [The vision and scope document](VISION.md) holds the
goal, and each module's done-when file holds the criteria.

## The short answer

- **Show the valley.** The first release is River Bend, the owner's valley showcase, as a walk in Chrome on the website and on
  the Mac. Beside it stand two small teaching demos, a lake's light and mist and a boat's wake, and a short film. The racer is next.
- **The list has 40 places:** 36 work packages in Thrum, one job in the valley project, and three kept for fixes nobody can
  name yet.
- **The date is still Friday 22 January 2027.** It does not move. The review added ten packages, and twelve others left or joined one another. The
  longest chain is now five packages, where the draft had eight.
- **Speed is the target most at risk:** a steady 60 frames a second on this Mac, natively and in Chrome, and never below 30.
  River Bend last measured about 10 to 16, on a busy Mac and an older engine.
- **Nothing is published yet.** Hosting, spending and licence terms are [the owner's open decisions](#decisions-still-open).

## What the release shows

1. **River Bend.** Walk both banks at sunset, change the weather and the hour, and run time-lapse. Deer and hawks appear across
   the river.
2. **Light on a lake.** Move the Sun and the mist, and see why the picture changes.
3. **A boat in the water.** Steer, and see how the hull makes its wake.
4. **A short film of the working loop.** A designer copies a marker from a moment of play and an agent finds the same frame.

It may ship before the 3D game SDK. The valley runs on the engine's own crates today.

## The 40 places

"Beside" means that a builder can start without touching files the visual battery's Codex session has changed. "After" means
that it is better started once that session's rain work is on `main`. The session has edited about 130 files. Its waterline work landed on 22 December, and
its rain work is still open in the same files.

| # | Work package | What it gives the release | With the battery session |
|---|---|---|---|
| 1 | `BENCHMARKS` WP9 | A command that says which of two versions draws faster | Beside |
| 2 | `CULLING` WP6 | Hidden ground is not shaded on the Mac | Beside; a few lines of `shaders.rs` overlap |
| 3 | `COOKED-DRAW` WP14 | Shadow maps draw only what reaches them | Beside |
| 4 | `V1-FRAME-COST` WP11 | The stuck shadow optimisation lands or goes | After: `wide_mapped_sun.wgsl` |
| 5 | `LIGHTING` WP18 | No shadow search on surfaces facing away | After: `synthetic.wgsl` and the Sun paths |
| 6 | `LIGHTING` WP19 | Grass and leaves keep their colour toward the Sun | After: `synthetic.wgsl`, and in `examples/water` `island.wgsl`, `island.rs`, `rain_yard.rs`, `landscape.wgsl` and `draw.wgsl` |
| 7 | `ATMOSPHERE` WP24 | Cheaper sky reflections | Beside |
| 8 | `ATMOSPHERE` WP33 | Ground colour in shade, ordinary air | Trial beside, code after: `sky.rs`, `scene_source.rs` |
| 9 | `ATMOSPHERE` WP28 | Mist that keeps moving at play speed | After: `view_volume.rs` |
| 10 | `POST-PROCESS` WP1 | Bloom | Already built; its builder finishes what the review found |
| 11 | `POST-PROCESS` WP7 | One tone curve, and the four picture changes judged together | Trial beside, code after: `sky.rs` |
| 12 | `POST-PROCESS` WP4 | Forests are not nearly black | Beside |
| 13 | `CLOUDS` WP56 | Whether fair clouds should be drawn another way | Beside |
| 14 | `RIVERS` WP18 | Where water and mist spend a frame | Beside to build; record after |
| 15 | `RIVERS` WP17 | River Bend reads as flowing water | After, and after `WATERS` WP49 |
| 16 | `RIVERS` WP19 | Both walks hold the speed | After |
| 17 | `WATERS` WP36 | Quality presets for water | Beside: it is nearly done. Agree who merges first in `settings.rs` and `prepare.rs` |
| 18 | `WATERS` WP53 | No dotted rim where water meets a rock | Beside; take `main` before the captures |
| 19 | `WATERS` WP49 | The river keeps its reflections | After: `optics/surface_paths.wgsl` |
| 20 | `WATERS` WP50 | A cheaper river | After: `prepare.rs` |
| 21 | `WATERS` WP55 | No straight cut at the waterline | After; it waits for `PUDDLES` WP10 |
| 22 | `PUDDLES` WP10 | Rain that lands | It is the session's own |
| 23 | `VEGETATION` WP5 | A cheaper forest when still | Already built; its review passed on 22 December |
| 24 | `VEGETATION` WP13 | Plants that differ in colour | Beside |
| 25 | `VEGETATION` WP15 | Sunlight through leaves | After: `synthetic/translucent.rs` |
| 26 | `FOREST-ASSETS` WP6 | A full set of deer and hawk movements | Beside |
| 27 | `FAUNA` WP3 | A herd that drinks, startles and hides | Beside |
| 28 | `CONTENT-LOOP` WP13 | Far less memory reserved in a browser | Beside |
| 29–31 | `PLAY-REVIEW` WP1, WP2, WP3 | The marker and comparison page the film shows | Beside; WP1 is being built |
| 32 | `BENCHMARKS` WP10 | River Bend and both demo scenes measured on a quiet Mac | After, so it measures what ships |
| 33 | `PLATFORM-RUNTIME-WEB` WP5 | The page: size, loading, quality, film | Beside |
| 34 | `SHOWCASE` WP19 | The two teaching demos | After: `examples/water` |
| 35 | `SHOWCASE` WP20 | Sources and licences of everything published | Beside |
| 36 | `SHOWCASE` WP21 | The film | Beside |
| 37 | River Bend on the release engine | [The valley project's work](#what-river-bend-needs-to-do) | After |
| 38–40 | Kept | Speed fixes the quiet measurement names, and defects of impact 4 or 5 | |

`FOREST-ASSETS` WP6 and `FAUNA` WP3 each stop after two failed reviews. The release then shows the deer and hawk that already
passed, across the river.

### What changed from the draft's 32

- **Twenty stay.** `RIVERS` WP16 joined WP18 and `WATERS` WP51 joined WP50, because their code is already on `main` and
  what is left is one record each.
- **Ten come from the review** (places 1 to 6, 8, 11, 12 and 13).
- **Six are Thrum's part of the jobs the draft left unplanned** (21 and 32 to 36). The draft named five jobs, and one of them, moving
  River Bend, is the valley project's. The demos and the film were in its list of contents with no package.

### Moved to later

These ten were in the draft's 32. They keep their items.

| Work package | Why it can wait |
|---|---|
| `CLOUDS` WP54, WP55 | They polish a renderer the two trials of WP56 may replace. |
| `CLOUDS` WP29 | It joins WP54 and WP55 and measures them, so it follows them. |
| `ATMOSPHERE` WP27 | It tunes the same cloud drawing, and the settings it would add already exist. |
| `VEGETATION` WP16, WP17, WP18 | River Bend already seats its own stones and sticks on the ground and passes its own check. |
| `WATERS` WP43, WP47, WP48 | Their code and tests are on `main`, so the release already has the gain. Only the closing proof waits. |

**Does the release still need cheaper clouds?** Probably. River Bend draws the fair-weather renderer, whose march took 7 to 11 ms on a busy Mac
out of the 16.7 ms a frame has at 60. It draws them at lean settings, though, so it may already pay much less. `BENCHMARKS` WP10 times
River Bend with clouds on and off. If clouds keep it below 60, whichever route `CLOUDS` WP56 recommends takes a kept place.

### Dropped

The owner dropped 19 packages for good on 22 December: `SHOWCASE` WP12 to WP16, `TERRAIN` WP3, `VEGETATION` WP4, `FOREST-ASSETS` WP7 and WP8,
`CLOUDS` WP25, WP30, WP31 and WP33 to WP36, `RIVERS` WP6 and WP11, and `GATE-TIME` WP5. `CLOUDS` WP17, WP27, WP29 and WP32 now time
the whole scene, and `REPO-RULES` WP3 no longer waits for `GATE-TIME`.

## Where the additions come from

The whole-engine review of 22 December is in `/Users/ryannel/Workspace/thrum/tmp/leverage-review-2026-12-22/ASSESSMENT.md`, with its notes beside it.

| Review item | Work package | The trial that can end it |
|---|---|---|
| 19 paired timing | `BENCHMARKS` WP9 | None: everything below needs it |
| 1 sample mask | `CULLING` WP6 | Delete the line and time the forest walk |
| 2 shadow search | `LIGHTING` WP18 | The pairs themselves |
| 3 stuck optimisation | `V1-FRAME-COST` WP11 | Rebase and pair at dawn |
| 4 shadow casters | `COOKED-DRAW` WP14 | Count the triangles each pass needs |
| 5 sheen | `LIGHTING` WP19 | Switch the reflection off and retake the launches |
| 6 tone curve | `POST-PROCESS` WP7, then WP4 | Three curves offline on four retained frames |
| 8 ground colour, 9 air | `ATMOSPHERE` WP33 | Five views at four ranges, ranked blind |
| Bet E, clouds | `CLOUDS` WP56 | It is only the two trials |

Items 5, 6, 8 and 9 all move the balance of light and contrast, so `POST-PROCESS` WP7 judges them together at 1440p, and in River Bend as soon as its
project has a build. Of the older `POST-PROCESS` packages the release needs WP1 and WP4. WP2, WP3, WP5 and WP6 are later.

Every other item and bet of the review stays out. **Two short trials wait for a reason:**

- **The canopy trial (bet A)** runs only if the forest floor in River Bend is still open-field bright, or nearly black, after places 6, 8, 11 and 12.
- **The haze trial (bet B)** runs only if `BENCHMARKS` WP10 names air and mist as the largest cost after `ATMOSPHERE` WP28.

Each would take a kept place. Item 21 and waterfall mist touch the owner's own rulings and are not approved.

## The order and the date

| Step | Work, side by side within a step | Expected |
|---|---|---|
| 0 | Design reviews of the eleven modules that gained a package, and of `FAUNA`. Holds lifted. | 23 December |
| 1 | `BENCHMARKS` WP9 · `RIVERS` WP18 · `WATERS` WP36, WP53 · `ATMOSPHERE` WP24 · `VEGETATION` WP5, WP13 · `POST-PROCESS` WP1 · `CONTENT-LOOP` WP13 · `FOREST-ASSETS` WP6 · `PLATFORM-RUNTIME-WEB` WP5 · `PLAY-REVIEW` WP1 · the battery session lands `PUDDLES` WP10 | by 28 December |
| 2 | `CULLING` WP6 · `COOKED-DRAW` WP14 · `CLOUDS` WP56 · `LIGHTING` WP18, WP19 · `V1-FRAME-COST` WP11 · `ATMOSPHERE` WP33, WP28 · `WATERS` WP49 · `VEGETATION` WP15 · `FAUNA` WP3 · `PLAY-REVIEW` WP2 · River Bend moves to the release engine | by 2 January |
| 3 | `BENCHMARKS` WP10 · `POST-PROCESS` WP7 · `WATERS` WP50 · `RIVERS` WP17 · `SHOWCASE` WP19 · `PLAY-REVIEW` WP3 | by 5 January |
| 4 | `RIVERS` WP19 · `WATERS` WP55 · `POST-PROCESS` WP4 · `SHOWCASE` WP20, WP21 · the kept places | by 9 January |
| 5 | Release rounds of the visual battery on the three scenes, with fixes | 9–20 January |
| 6 | The owner looks, and publishes if hosting and terms are settled | 20–22 January |

**How the date was checked again**

- **The longest chain is shorter.** The draft's ran through eight water and river packages. Two pairs were joined and `RIVERS` WP18 no longer waits, so
  it is five: `WATERS` WP36, WP53, WP49, WP50, `RIVERS` WP19. At the draft's two days each that is ten days, to 2 January.
- **There is a second chain of five:** `BENCHMARKS` WP9, `LIGHTING` WP18 and WP19, `POST-PROCESS` WP7 and WP4. Its lighting part waits for the battery
  session. If that lands by 28 December, the chain ends about 5 January.
- **The pace allows it.** About 23 of the 36 need a reviewer's eye. At the 3.5 a day measured in December they take a week.
- **So the date holds, with about three days in hand** before the release rounds start on 9 January. The best case stays 15 January, and
  5 February if speed proves hard.

**What would move it**

- The battery session's rain work is not on `main` by 28 December. Its merge needs the owner, and thirteen places above are better after it.
- The valley project has no time for its part. It isn't in Thrum's pace.
- Model quota runs out over the holidays.

**Checkpoint, 5 January.** If River Bend can't hold 30 frames a second in Chrome by then, make the walk smaller. If that isn't enough, publish
the lake and the boat first and let the valley follow. Settle the licence terms by 8 January.

**When the look is finished.** Two rounds in a row, each with two independent reviewers, find nothing of impact 3 or more in the three scenes, on the
Mac and in Chrome, and the speed target holds.

## What River Bend needs to do

This is a list for the owner and their agent. Thrum plans nothing in `/Users/ryannel/Workspace/valley-showcase`.

1. **Move to the release engine.** It is pinned at `62af44b29`, from mid-December. Move once the battery session and the speed fixes are on `main`,
   then again for the release.
2. **Take the new defaults and remove its own corrections:** its tone and grade, its exposure offset, its haze range and any ground tint. Each was made for
   the old defaults and would count twice.
3. **Choose the water and cloud qualities** it ships with, and offer them as named choices.
4. **Bring in the weather, the hour, the time-lapse and the animals.** The herd comes from `FAUNA` WP3, or the accepted deer and hawk if that stops.
5. **Add the paired timing exchange** to its measuring program, so its frames can be compared by `BENCHMARKS` WP9's command, with a clouds-off arm.
6. **Smooth the close bank.** Its own notes call it too smooth in the texture and too flat underfoot.
7. **Use the release page** of `PLATFORM-RUNTIME-WEB` WP5, with a film for browsers that can't run it.
   [What that changes in the valley's browser code](PLATFORM-RUNTIME-WEB/DESIGN.md#how-a-scene-opens) is five steps.
8. **List the source and licence of everything it ships,** and run `SHOWCASE` WP20's command on its folder.
9. **Join the visual battery,** so the scene that is published is the scene that is tested. The battery session has been asked to add it.
10. **Bring the memory down.** The process held 4.65 GiB in mid-December. `CONTENT-LOOP` WP13 is part of the answer.

## Decisions still open

These are the owner's.

1. **May the pages go public, and where?** Hosting and any cost need approval.
2. **On what terms?** The cloud volumes copied from Broadsides carry an owner-only licence. Say what the pages may include by 8 January.
3. **When does the racer's engine work start?** It waits for the forest milestone, which asks for the display's full refresh. The first release promises 60, so it
   doesn't close that milestone. Say whether the release is enough to start the racer.
4. **When may the battery session's rain work merge?** By 28 December keeps the date.

## The rule

> **The release has 40 places. Something new comes in only when something of the same size moves to later, and the owner approves the swap.**

- **Defects are not requests.** A crash, or a battery finding of impact 4 or 5 in a release scene, is fixed without a swap. It uses a kept place if it
  needs its own work package.
- **Lower findings wait** unless they fit inside a package already open.
- **Other requests go on one list** that the owner reads once a week. Nobody plans them before the release.
- **Planners stop detailing later work** until the release.
- **Spare builders may take later work that is already planned**, but never ahead of release work.
- **One number is reported each day:** how many of the 40 places are still open.

## Appendix: everything marked later

277 work packages: 190 with items and 87 only outlined, which are marked with a star. Those being built or reviewed should finish.

| Module | Later | Why it can wait |
|---|---|---|
| `ANIMATION` | WP5–WP7, WP9, WP10, WP14, WP22, WP15*–WP21* | The release shows no people. WP14 is being built. WP22 is the battery session's. |
| `APPLE-PRESENTATION` | WP17, U2, U3, WP31* | Full-screen 120 Hz and engine-library upkeep come after a steady 60. |
| `ATMOSPHERE` | WP27, WP32* | See [moved to later](#moved-to-later). WP32 lights mist in rooms, and no room is shown. |
| `BENCHMARKS` | WP2, WP3, WP4*–WP8* | They measure the tools and compare engines, which visitors don't see. |
| `CLOUDS` | WP12, WP17, WP22, WP27, WP29, WP32, WP54, WP55 | The two trials come first. The sunset is judged in River Bend. |
| `CONTENT-LOOP` | WP10, WP14–WP23, WP27*–WP32* | River Bend streams its own small area. |
| `COOKED-DRAW` | WP4, WP10, WP11, WP12* | Layered ground and character surfaces wait on the game SDK queue. |
| `CULLING` | WP5 | It reports what was skipped and speeds nothing up by itself. |
| `DEFORMABLES` | WP2, WP3, WP4*, WP5* | No rope, cloth or soft body is shown. |
| `DYNAMICS-3D` | WP4–WP8, WP9*–WP12* | 3D physics isn't in these scenes. WP4 is being built. |
| `GAME-SDK` | WP4, WP8–WP10, WP14, WP16, WP17, WP19, WP35, WP47–WP89, WP93–WP96, WP98, WP100–WP102, WP107–WP112, WP116, WP36*–WP41*, WP44*, WP113*, WP118* | The release doesn't need the 3D SDK. WP47 and WP100 are being built. |
| `GAME-SDK-3D` | WP1–WP4, WP5*–WP27* | Starter games and the proving scenes follow the SDK. |
| `GAME-SPLIT` | WP5 | It is a renaming job. |
| `GAME-UI` | WP8, WP9, WP10* | Title cards, world text and languages aren't needed on these pages. |
| `HOST` | WP6 | Recovering a crash report helps developers more than visitors. |
| `LIGHT-BAKING` | WP3, WP4*–WP6* | The valley is lit live. WP3 is being built. |
| `LIGHTING` | WP4–WP6, WP7*, WP8, WP9*–WP17* | Rooms, polished floors, cloth and glass aren't shown. The visual battery Codex session builds WP8. WP4 is finishing its review's fixes, and places 5 and 6 follow it. |
| `MATCH-HOSTING` | WP4, WP5 | Online hosting is parked by the owner. |
| `NAVIGATION` | WP5, WP6 | The herd uses routes that already work. |
| `NPC` | WP7–WP9 | Crowds, rival craft and swarms aren't shown. |
| `PARTICLES` | WP1–WP5 | Rain has its own method. The battery session builds WP1 and WP3 to WP5 beside the release. |
| `PLATFORM-RUNTIME-MAC` | WP13–WP16, WP22 | They tidy how our own test runs use the display. |
| `PLAY-REVIEW` | WP4*–WP8* | Variants, balance reports and a free camera build on the first three. |
| `PLAYTEST` | WP3, WP4, WP5*–WP9* | Automated players suit games, not a walk. |
| `POST-PROCESS` | WP2, WP3, WP5, WP6 | Lens blur, motion blur and a grade aren't essential here. |
| `PUDDLES` | WP11–WP14, WP15* | The battery session keeps building them, and the release takes what is ready. |
| `RAY-TRACING` | WP11 | It supports lit rooms in Chrome. |
| `RENDER-2D` | WP17 | It is for 2D games. It is being built. |
| `REPO-RULES` | WP3, WP4 | Housekeeping. |
| `SCENE-VIEWS` | WP6 | It is an inspection aid for reflections. |
| `SESSION` | WP11 | It is for online physics. |
| `SHOWCASE` | WP17 | The racer's work points at it. |
| `SIM-3D` | WP6, WP7, WP8* | Cars, guided courses and pushed crates belong to later games. |
| `SPLIT-SCREEN` | WP1–WP6 | All of it is for the racer. |
| `T2-CAPTURE` | WP6 | It is an inspection aid. |
| `TERRAIN` | WP4, WP6* | WP4 waits on layered ground from the SDK queue. |
| `V1-FRAME-COST` | WP10 | It belongs to full-screen 120 Hz. |
| `VEGETATION` | WP6–WP8, WP10, WP16–WP18, WP23, WP22* | Bark relief and per-branch wind need new asset formats. River Bend grounds its own litter. |
| `WATERS` | WP11, WP20, WP30, WP35, WP37–WP40, WP42–WP48 | Surf, gales, spray, tides and night water aren't in the release scenes. |
