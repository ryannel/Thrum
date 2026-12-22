# Showcase: the exit scene and the V1 exit record (G7)

13 November 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md) · [the brief](../VISION.md). Governed by
[the route decision](../../design/decisions/G7-SHOWCASE-ROUTE.md), which built the launch and the six-stop route,
by C04, C05, C07 and C12 in [CONTRACTS](../../design/CONTRACTS.md), and by
[exact baselines](../ARCHITECTURE.md#exact-baselines). Revised on 18 November 2026 after WP5's first review:
[Motion on a shared machine](#motion-on-a-shared-machine) says how motion is judged before WP8. Revised again that
day for [the design review](../../../.orchestrate/evidence/SHOWCASE/design-review.md) of that revision: how each target produces
a tick-by-tick sequence, what build a timing record is of, how the exit baseline is replaced, and what WP7 does
with a late frame it cannot explain. Revised a third time for that review's second round: a timing record's
digest also covers the scripts that launch, drive and observe its arms. Revised on 19 November 2026 for
[the ruling on the valley's lookout rim and sunrise stop](../ARCHITECTURE.md#ruling-on-the-valley-fix), which
adds WP9: [The lookout's rim and the sunrise stop](#the-lookouts-rim-and-the-sunrise-stop). Revised the same
day for the design review of WP9: culling is compared again on the changed terrain, a diagnostic control is drawn
at its stop's hour, the bare valley's check cannot pass without its baseline, and what WP9 may change in another
module's files is said file by file. Revised for that review's second round: the root pins are every route file
that names an old root when WP9 starts, WP6's `exit-fast-yaw.json` among them. Revised on 20 November 2026 after
[WP9's review](../../../.orchestrate/evidence/SHOWCASE/WP9-review.md): WP9's landing also moved the retained references
into test fixtures, and [what moves with the terrain](#the-lookouts-rim-and-the-sunrise-stop) says which
paths follow them. Revised on 26 November 2026 to unblock WP7: the cooked root a row reports is the drawn
publication's, from `CONTENT-LOOP` WP6, and
[what the three rows are held to](#what-the-three-rows-are-held-to-wp75) replaces one fixed threshold for
every stop and every pair of rows. Revised that day for the design review of that revision: WP7.5's review
judges [each stop by what the route gives it to show](#what-each-stop-must-show), and the median is credited
only with what it can see. The owner's 1 December decision keeps windowed 120 Hz in the exit and moves full-screen
120 Hz after it. [Motion on the built-in display](#motion-on-the-built-in-display) Revised on 2 December 2026
to unblock `ATMOSPHERE` WP18: [the west view from the lookout](#the-west-view-from-the-lookout-wp11) adds WP11,
which gives the exit scene its own terrain west of the lookout. Revised that day for the design review of
that revision: WP11 judges the 17.9 h stop in WP18's candidate light, the exit's Ground weather reads the
exit's own heights, the Sun's passage to the ridge is checked by sight line, and the layout command proves
the terrain the cook draws. Revised later that day for the lead's ruling after WP11's third review: WP11
closes on its data and row checks, and [the west view's rock](#the-west-views-rock-wp12-and-wp13) moves the
look of that view to WP12, after the V1 exit, with WP13 to retake the comparisons on its root.

## The request

The human's words weren't passed on; this design answers the lead's task of 13 November 2026, to plan row 13 of
the module list. What the module must deliver is in [the brief](../VISION.md), the owner's page. Its text is
carried from the build plan and is not the owner's own words, except decision 3.

- **The V1 exit** (decision 1): "one reusable engine powers `examples/v1-game`, a single-player showcase on this
  M3 Max and its built-in 120 Hz ProMotion display, and the same scene in Chrome. It has physical sky, Sun and
  aerial perspective with time controls; cooked meshes/textures; live camera, lights and cascaded shadows; GPU
  culling; MetalFX, EDR and a quality governor; display-link interpolation; hot reload, profiler and
  native/browser demo UI. Keep 10,000 entities and 1,000–2,000 movers as the representative scene."
- **Gate G7:** "Assemble the exit scene on Mac Apple tile and portable and on Chrome portable. The fixed route
  passes correctness and agent visual review; record whole frames and visible stutter, startup and hitches. Native
  and web share scene and controls. Close with the visual digest, functional and platform status and the device
  runs owed."
- **Decision 2:** a gate closes when "its outcome runs in the game on the named target, correctness, lifecycle and
  required oracle checks pass, `./dev check` is green, and independent code, evidence and agent visual review
  pass."
- **Decision 3** (the owner, 6 November 2026): "Numeric performance and allocation figures are baselines, not
  gates."
- **Decision 4:** visual work "closes on a clean-context reviewer's pass. Acceptance never blocks other work."

## Purpose and scope

Every other track 1 module proves its part on the scene it had. This module puts the parts in one scene, shows
that they hold together on the three rows the gate names, and writes the record that closes V1. Its consumers are
the owner, who runs the showcase, and track 3, which starts when this module is Done.

**Three names used throughout.** The **exit scene** is the valley with its 10,000 entities. The **exit
configuration** is the one file that says how each row runs it. A **row** is one of: the Mac on its Apple recipe,
the Mac on the portable recipe, Chrome on the portable recipe.

**Built before this plan** and kept: the launcher `scripts/run_v1_showcase.py` (`mac`, `chrome`, `check`,
`startup`, `moving`), the six stop presets, the parity metric with its fixed calibration rule and controls, and the
valley's terrain and ground material ([route slice record](../../../.orchestrate/evidence/SHOWCASE/ROUTE-SLICE-RECORD.md)). Its
work packages were numbered M1 to M4, so this plan starts at WP5.

**What the valley is today.** `THRUM_SCENE=valley` draws the cooked terrain, one sphere and one rock. The
simulation already steps 10,000 entities with 1,500 movers, but they are cubes in a grid 1.8 m across near the
origin, about 240 m under the lookout, so none is seen. The representative scene exists as a workload and not as
a picture.

**Commissioned here:**

1. WP5: the valley is populated. 10,000 entities draw as cooked mesh rows, 1,500 of them moving.
2. WP6: the populated valley is culled on the GPU with no pixel changed, and the default mode is set by
   `CULLING`'s rule.
3. WP7: one command runs the exit scene on each row, and each run reports what it resolved, with frame records.
4. WP8: the visual review, the records taken on the built-in display, and the V1 exit record.
5. WP9, built after WP6 and before WP7: the lookout's ground runs to its rim without a bright band at sunset, and
   the sphere and the rock cast long shadows at the sunrise stop. Culling is compared with Direct again on the
   terrain that ships.
6. WP11, built after WP7 and before `ATMOSPHERE` WP18: the exit scene alone gets its own terrain west of the
   lookout, with a broken rim, a visible drop and land at several depths. It closes on its data and row checks.
7. WP10, built after `ATMOSPHERE` WP18 and `CONTENT-LOOP` WP9 and before WP8, proves the retained textured
   exit's prop layout, standing-rock bindings, row comparisons and culling equality.
8. WP12, parked until after WP8: the cliff and banks west of the lookout read as weathered rock by day and at
   dusk, shaped by a terrain-detail technique chosen from research.
9. WP13, after WP12: the row comparisons and culling receipts are retaken on WP12's root.
10. WP14, parked after WP8, owns the near slope on ordinary departure and the two visual inspections moved from WP10.

**Not built here:** level of detail for entities; entities that turn or animate; the iPhone simulator as a row; a live culling switch;
sea or clouds; anything published to the website. Performance tuning belongs to the phase the brief puts after
the exit.

## Cues

| Cue | Where it must read | Range | Plausible wrong substitute, and what rejects it |
|---|---|---|---|
| **S1 A populated place** | The six stops and the exit flythrough, Mac and Chrome | Dawn to night; near ground to the far slopes | 10,000 entities that exist and are not seen, as today. Rejected by in-view counts at each stop and inspected frames |
| **S2 Things move** | A held view and the flythrough, tick by tick, and in real time at the close | 1,500 movers; a run of hours; pause and resume | Movers that drift out of the valley after ten minutes, or sit too far off to read. Rejected by an hour stepped in a test, a capture of every tick, and WP8's real-time review |
| **S3 One scene, three rows** | Each stop on each row | Apple and portable recipes; Chrome | A row that quietly ran a fallback or drew another store, a comparison that cannot see a missing prop, one so loose that a row with a wrong exposure passes, or three rows that agree because all lack what a stop is there to show. Rejected by the game's own report of what it drew, a no-entities control, a median held at one code and a review of each stop against what the route gives it to show |
| **S4 Culling is never seen** | The flythrough with movers moving | Frustum and Occlusion; both recipes; Chrome | Equality on a scene with nothing hidden. Rejected by a non-empty prepass and hidden slots in the rows |
| **S5 Smooth** | The built-in panel at 120 Hz in the Mac window, both Mac recipes at their shipping full-screen rate, and Chrome’s visible window | The flythrough, a full day cycle, startup | An offline movie hides hitches. The capture-off Mac witness measures presented intervals on the populated flythrough. Chrome records frame callbacks. The exit names the full-screen 120 Hz run still owed. |
| **S6 One picture** | Stops and motion on each row | Low Sun, noon, night; fast yaw | Props lit or hazed differently from the terrain. Rejected by a clean-context review of crops |

The bar is a shipped high-end game's vista: scatter as in Red Dead Redemption 2's New Austin or Horizon Forbidden
West's desert, balloons adrift as over Forza Horizon 5's Mexico, time of day as `ATMOSPHERE` names it, smooth at
the display's full refresh in the Mac window. It is judged in words, never against a target image.

## Research and selection

- **Scatter from data, deterministic.** Horizon Zero Dawn places over 100,000 objects from authored 2D density
  maps turned into points by dithering, so placement is data-driven, deterministic and locally stable
  ([van Muijden, GDC 2017](https://www.guerrilla-games.com/media/News/Files/GDC2017_VanMuijden_GPUBasedProceduralPlacementInHorizonZeroDawn.pdf);
  I read the slides' summary, not the talk). Thrum's valley is small and fixed, so placement runs once, offline, in
  the generator that already authors the terrain. Density by distance and by asset size is the part carried over.
- **Frame records, not averages.** One 40 ms frame is a hitch a one-second average hides, so reviewers publish
  frame-time traces and low percentiles, with a warm-up run and the same content each time
  ([NVIDIA FrameView guide](https://help.bestware.com/hc/en-gb/articles/37725286171293-Analysing-frametime-consistency-and-1-Low-FPS-using-NVIDIA-FrameView)).
  A percentile says pacing is bad and not why, so the record here lists each late frame with its cause.
- **Read from this repository:** the route decision and its record, `examples/v1-game/src/{scene,content,showcase}.rs`,
  `scripts/run_v1_showcase.py`, and the designs of `CULLING`, `CONTENT-LOOP`, `APPLE-TILE`, `APPLE-PRESENTATION`,
  `CREATOR` and `PLATFORM-RUNTIME-MAC`.
- **What would change the selection.** If entities gain orientation from the tick page, movers may turn and the
  concept below widens. If the frame cannot hold the refresh interval with any measured prop set, entity level of
  detail becomes a `CULLING` proposal.

## Mechanisms

### The exit scene is new content; nothing that exists changes

`APPLE-TILE`'s exact baselines pin `THRUM_SCENE=valley`, the grid content and a fresh cook of
`examples/v1-game/assets/showcase` at root `70d2baf8…`, and `examples/v1-game/routes/moving-v1.json` pins that
root. So:

- The exit scene is a third game content beside `Grid` and `Field`, chosen by name. With it unselected, every
  existing configuration prepares, steps and draws as before.
- The valley's source folder and its cooked root do not change, except once, in
  [WP9](#the-lookouts-rim-and-the-sunrise-stop). The exit's props are separate sources, and the
  exit's cook source is the valley's files plus the props. The launcher already cooks a copy of the source; the
  copy step can assemble it. The builder may assemble it another way that keeps the valley's root. From
  [WP11](#the-west-view-from-the-lookout-wp11) the exit's cook source carries the exit's own terrain in place
  of the valley's.
- The six stop presets are reused as they are; WP9 changes the hour of one. The exit gets its own flythrough
  route file, pinned to the exit store's root.

### One generator authors the terrain, the props and the paths

`assets/showcase/generate.py` holds the only height function. The game has none, and must not gain a second copy.

- The generator writes a **layout**: for each of the 10,000 entities its mesh, material, position, turn and
  scale, and for each mover its loop. The layout is checked in and embedded by the native game and the Wasm.
- Still props are placed on the terrain surface from a density that falls with distance from the lookout and the
  flythrough. Each kind is placed only out to the distance at which it still reads; the builder sets those
  distances from captures.
- The generator refuses a prop inside the lookout or the camera's swept path, and a mover whose loop leaves the
  valley or comes near the ground.
- The generator is deterministic: it reproduces the checked-in layout byte for byte.

### Props are cooked mesh rows, sized by measurement

Entities draw whole mesh rows on `CULLING`'s bucket route, and `CONTENT-LOOP:WP2` supplies cooked meshes as rows.
The route allows 64 buckets, three per mesh, so the scene uses at most 21 meshes. Turn and scale come from each
slot's basis, fixed when the scene is prepared, so a few meshes give varied scatter. Each slot takes its tint
from the scene's material table. The two close standing rocks share one authored base-colour texture through their cooked row. Every other entity uses the typed defaults.
[Row base colour](../CONTENT-LOOP/DESIGN.md#base-colour-on-a-cooked-mesh-row-wp9)

There is no entity level of detail, so triangle count is the cost lever. **Sizing rule:** before the final meshes
are made, sweep triangles per prop on the exit scene at 1920×1080 with Sun shadows, at the stop with the most
entities in view, on both Mac recipes, in two separate runs. Ship the richest measured set whose whole-frame GPU
p95 stays under the panel's 8.33 ms interval in both. If none fits, ship the lightest and record the gap. Chrome's
rows are recorded and size nothing. The chosen rows are this module's cost baseline.

### The west view from the lookout (WP11)

Added 2 December 2026. `ATMOSPHERE` WP18 corrected the exit's light and stopped on the `sunset-sun` stop: a
hard horizontal edge crosses the frame, and both fresh opinions read the foreground as a flat strip
([handoff](../../../.orchestrate/evidence/ATMOSPHERE/WP18-handoff.md),
[diagnosis](../../../.orchestrate/evidence/ATMOSPHERE/WP18/diagnosis.md)). The edge is the terrain's, and
no light removes it.

**What the camera sees today.** The eye stands at (0, 244.9, 16), 4.9 m above a shelf that is flat to a
straight west edge at x = −55 m, from z = −45 to 60 m. Turned west the frame is 37° wide to either side, so at
55 m it spans 41 m to either side of the eye, all of it inside that straight edge: the rim is one level
line across the whole frame. The sight line over it falls 5.1°. The face under the rim drops 160 m in 100 m and
is hidden. The floor beyond is level at about 75 m of altitude and first comes into view 1,958 m away. From
there to the west ridge, 7 km off, the height function has no landform. The frame holds a flat strip, a
level line, a featureless floor seen at a grazing angle and one smooth crest.

**Why not a different view.** A stop's preset holds an hour, a yaw and a pitch, and the eye does not move.
A lower pitch shows more shelf and the same level line
([neighbouring views](../../../.orchestrate/evidence/ATMOSPHERE/WP18/diagnosis/nearby-poses/)). The six
presets also belong to the bare valley's baselines, the route decision and `ATMOSPHERE`'s closed G3s. So the
presets stay, and the land changes.

**The mechanism: the exit scene has its own terrain, different only to the west.** The generator writes a
second terrain for the exit from its one height function, with the west landforms added, and the exit's
cook draws that terrain. The valley's source folder, its cooked root and everything pinned to them stay
byte for byte, as [the exit scene is new content](#the-exit-scene-is-new-content-nothing-that-exists-changes)
requires. Reshaping the valley's own terrain was the other course. It would move all five registered exact
sets a second time, four other modules' route pins, both thresholded baselines, and the ground fog and rain
data that other modules authored on the valley's heights, for a view only the exit is judged on.

**What the west view gains.** Three things, each of which the level frame lacks. The builder shapes them
from captures of the two sunset stops.

- **A broken rim.** The west edge of the shelf varies in distance from the eye and in height across the
  frame, as weathered rock does, so no level line crosses the frame. Where the rim stands nearer the eye the
  sight line over it is steeper: at 20 m it falls 14° and reaches the floor 700 m out. Through such gaps the
  ground is seen falling away under the ledge, which is what makes it a ledge.
- **Land at several depths.** Landforms stand between the rim and the ridge at three or more distances and
  overlap in the frame, so the valley steps back. A form is in view where its top is above the sight line
  over the rim. Over today's rim that is 218 m of altitude at 300 m, 191 m at 600 m, 156 m at 1 km and 111 m
  at 1.5 km, against a floor at 75 m. Mesas, buttes and dune crests of that size suit a desert valley.
- **Relief on the floor.** Past 2 km the floor carries dunes or washes whose crests lie across the view, so a
  low Sun lights one face and shades the next.

**The 17.9 h stop has no sunlit face.** The view failed at `sunset-sun`, and there the Sun stands 1.1° up,
behind the west ridge: the handoff found the shelf and the floor both in the ridge's shadow. So at that stop
the drop and the dunes are read without a lit side and a shaded side. They are read by what shadowed land
still shows under a bright western sky: one outline in front of another, each farther form paler through the
air, and a face turned up to the sky lighter than one turned away. WP11's builder sized and placed the drop
and the dune crests from captures of that stop in `ATMOSPHERE` WP18's candidate light.
[WP12.3](#the-west-views-rock-wp12-and-wp13) judges that stop. Lit and shaded faces are what 12 h and 17.4 h
show.

**Terrain or mesh.** Dunes, washes and the rim's outline are height, in the generator's one function. A
steep rock form may instead be a cooked mesh row placed as a still entity, as shipped games set rock on a
heightfield, where the grid would stretch triangles down a cliff. Rows come from the 21 the bucket route
allows, five of which are in use. The builder chooses by form. The terrain mesh has 32,601 vertices and
16-bit indices, so it may gain lines up to 65,535 vertices. West of the lookout its columns stand 60 to
300 m apart out to 8 km, which carries a form hundreds of metres wide as it is.

**What stays, so nothing else moves.**

- **The six presets**, and what [each stop must show](#what-each-stop-must-show).
- **The Sun's passage to the ridge.** The disk from 17.2 h until the west ridge hides it stays clear of every
  new form, so it sets behind the ridge as it does now, and the times `ATMOSPHERE` measured hold. Two stops
  cannot show that: from 17.4 h to 17.5 h the Sun moves 1.1° along the skyline and stands 5.3° up, so a
  narrow butte between the two stops' bearings could cover it and both stills would pass. It is held by
  sight line (WP11.7). From the lookout's eye, at every 0.01 h from 17.2 h to 17.9 h, nine lines are drawn
  to the disk, to its centre and to eight points round its limb, in the game's solar direction for that hour
  and at the disk radius the atmosphere draws. Each line is blocked by the exit's terrain and landform
  meshes exactly when the valley's terrain blocks it. The step moves the Sun 0.11° along the skyline, a fifth
  of the disk's width.
- **The ground other things stand on.** The exit's terrain differs from the valley's only along the shelf's
  west rim and in the land west of it. It keeps the valley's heights on the shelf's top inside the rim, under
  the flythrough and over the ground the four authored stops see. The sphere, the rock, the shadow proof's
  balloon and the rain patch rest on those.
- **The flythrough's keys.** Its path runs north, clear of the new forms.
- **The valley.** `THRUM_SCENE=valley` draws the valley's terrain. No registered exact baseline moves, and the
  bare valley's check and baseline are untouched.

**What moves with the exit's terrain.** The layout is regenerated on the terrain the exit draws: props rest
on it, and no balloon's loop comes near it or a landform mesh.

Ground weather moves with it too. The exit accepts `CLOUDS`' Ground selection, and the game gives the weather
its [surface field](../ARCHITECTURE.md#seam-rulings-for-clouds), which mist pools against. That field is the
valley's heights on 20 m nodes from 3 km west of the lookout to 3 km east, so it covers the land WP11
reshapes: at x = −300 m, z = 0 it holds the floor's 76.70 m. The generator writes a second field for the
exit, the height of the exit's terrain triangles at each node of the same grid. The game gives every Ground
preset the exit's field when the exit scene is selected and the valley's field when it is not. The presets'
fog rows and the valley's field stay byte for byte, so every Ground check on the valley reads what it read.
The exit's default weather is off, so this is proved in game data and by sampling, with no frame drawn
(WP11.6).

The three exit routes take the new root and
generation, and change in nothing else. The exit baseline keeps its old identity, so the exit comparisons
refuse to run until WP10 calibrates them for the root that ships. WP10 also runs the two culling
equality commands on that root, which holds this terrain, so WP11 runs neither. Until then the rows draw in
Frustum, the exit configuration's mode, which reads no occluder. WP11 records the whole-frame GPU time at the
`sunset-sun` stop before and after on both Mac recipes, with the load, as a tripwire.

<a id="how-the-west-view-is-proved"></a>

**How it is proved.** WP11 proves data and rows, and judges no look. Its first plan also judged the shape
of the land by eye, in daylight (WP11.1) and at `sunset-sun` in `ATMOSPHERE` WP18's candidate light (WP11.5).
Three reviews on 2 December 2026 passed the five data and row items and failed those two, and the lead moved
them to WP12: [the west view's rock](#the-west-views-rock-wp12-and-wp13). WP11 closes on the terrain as it
stands on main, at root `b33a5285…`.

One command, `run_v1_showcase.py layout`, proves the data, and says which part failed:

- It builds the exit's terrain, the layout and the exit's surface field afresh from the generator and
  compares each byte for byte with the checked-in one. The terrain it compares is the file the launcher's
  assembly step puts in the exit's cook source, and the same file is sampled for footing and clearance.
  Each row's run then cooks that source and refuses a root that differs from the routes' pin (WP11.3 and
  WP11.4). A terrain edited by hand fails the first step even if its cook pin and a layout made on it agree.
- It checks every still prop's footing against that terrain, and every balloon loop's clearance against that
  terrain and against each landform mesh if the exit ships one. With all relief in the terrain there is no
  mesh to clear. It does not test footing against a landform mesh. On root `b33a5285…` the third review found
  by its own probe that no still prop stands under a cliff face, and
  [WP12.4](#the-west-views-rock-wp12-and-wp13) puts that test in the command.
- It compares every node of the exit's surface field with the terrain's triangles, and the valley's field
  with the valley's.
- It runs the Sun's sight lines above on the triangles the exit draws, and on a control: a copy with one
  vertex raised into the 17.5 h line, which must be refused.
- It compares the exit's terrain with the valley's over the ground other things stand on, listed above, and
  fails on a difference.

Each row runs the six stops and the flythrough on the new root and reports it, by WP7's row command.

**Handoff at `sunset-sun`.** WP11 handed the terrain to ATMOSPHERE WP18, which completed the
lighting work. Under the 3 December ruling, SHOWCASE WP12 judges whether the drop and dunes read in
the ridge's shade at that stop, how the cliff caps meet their faces and how the wash banks differ
from the dunes at dusk. [Exit lighting ruling](../ARCHITECTURE.md#ruling-on-the-exit-light) ·
[WP12's terrain inspection](#the-west-views-rock-wp12-and-wp13)

### The west view's rock (WP12 and WP13)

**Dropped by the owner on 22 December 2026**, with WP14. Kept as the record of the design.

Added 2 December 2026, after [WP11's third review](../../../.orchestrate/evidence/SHOWCASE/WP11-review.md).

**What three reviews found.** Every review passed the structure of the view: the ledge's edge is broken, the
ground falls away below it, land stands at three or more distances, the far floor has relief and no level
line crosses the frame. Every review failed how the rock reads at ordinary player distance, each time on a
new giveaway. [The first](../../../.orchestrate/evidence/SHOWCASE/WP11-review-1.md) and
[the second](../../../.orchestrate/evidence/SHOWCASE/WP11-review-2.md) found straight ramps and pointed
mounds. The third found thin polygonal plates where the new cliff's tops meet their faces, seen at yaw -70
and -110 at 17.4 h and through a noon pan, and at `sunset-sun` banks whose outlines repeat the dunes' smooth
descents on both Mac recipes.

**The ruling.** The owner, 2 December 2026: "Let's push the cloud, rivers, puddles, water, etc. till last. the
hard visual stuff. Let's get the engine setup." Under those words the lead ruled that day: stop iterating on
this look now, close WP11 on its data and row checks with the terrain as it stands, and judge the look in a
new work package after the engine work, with the other hard visual work. So WP12 and WP13 are parked, and
come after WP8. Until WP12 is Done the close form of this rock is a known defect: how its cliff tops meet
their faces at the headings 20° either side of west, and the outlines of the banks beside the wash at dusk.
WP10 and WP8 judge their own subjects on the land as it stands and do not fail on it, and
[the exit record](#the-exit-record) lists it.

**Why a technique, and not another round.** The three candidates share one method: forms written one at a
time into the height function or a mesh, and tuned on the frames that would be judged. Each repair held in
those frames and gave itself away in the next view. Rock reads as rock because one process shaped all of it:
beds of differing hardness weather back at different rates into steps, caps and fallen rock, water cuts the
banks, and wind builds the dunes. A rule of that kind applied to the whole landform gives detail that holds at
every heading. A look that has failed three times on its approach is not mended by a fourth round of tuning.
So WP12 starts with research into how shipped games and current terrain work reach this look, and selects a
technique before any land changes (WP12.1).

**Where the research starts.** These are starting points and not a selection. I read their summaries, not the
full texts, and the builder looks for newer work too.

- [Terrain Amplification with Implicit 3D Features](https://perso.liris.cnrs.fr/aparis/public_html/projects/paris2019_3D.html)
  (Paris and others, ACM Transactions on Graphics, 2019) adds stratified cliffs, overhangs and hoodoos to a
  heightfield as implicit surfaces turned into a mesh. The third review's fault sits where a mesh cliff meets
  the heightfield's tread.
- [Desertscape Simulation](https://perso.liris.cnrs.fr/aparis/public_html/projects/paris2019_Deserts.html)
  (Paris and others, Computer Graphics Forum, 2019) moves sand under a wind field to form barchan, longitudinal
  and anchored dunes, and abrades bedrock. It bears on banks that must not read as dunes.
- [A Review of Digital Terrain Modeling](https://www.cs.purdue.edu/homes/bbenes/papers/Galin19CGF.pdf)
  (Galin and others, Computer Graphics Forum, 2019) surveys procedural, simulated and example-based terrain,
  hydraulic and thermal erosion among them.
- ['Ghost Recon Wildlands': Terrain Tools and Technology](https://gdcvault.com/play/1024029/) (Werle and
  Martinez, GDC 2017) is a shipped pipeline that erodes the large landmass once and adds fine erosion detail
  after. I read coverage of the talk, not the talk.

Detail finer than the terrain's triangles may also belong in the surface's material and not in its shape.
The record weighs that too.

**What the selected technique must respect.**

- It runs offline in the generator and is deterministic, so the terrain, each landform and the layout still
  regenerate byte for byte, and the game gets no height function. The layout command regenerates the terrain
  each time it runs, so generator time is a cost every later check pays. The research record gives it.
- It is a rule applied along the whole rim and both banks. No block, cap or slope is placed and tuned by hand
  for the judged views.
- Everything [the west view](#the-west-view-from-the-lookout-wp11) lists under "What stays" holds: the six
  presets, the Sun's passage to the ridge, the ground other things stand on, the flythrough's keys and the
  valley. Balloons clear the surface the exit draws, and the exit's surface field follows it.
- Every still prop stands on exposed ground. It rests on a surface the exit draws, and the point it stands on
  is not inside rock. A landform's rock is the solid its closed mesh bounds; a landform that is not a closed
  mesh counts as solid down to the terrain under it. This holds for a landform WP12 adds and for one WP11
  shipped that WP12 reshapes or leaves alone. The layout command WP11 left tests footing against the terrain's
  heights alone: its cliff test covers balloon loops and the camera's path, and it would pass a prop that
  stands on the terrain inside the cliff. So WP12 makes the layout command test each still prop's standing
  point against every shipped landform's drawn triangles, with a control it must refuse: a still prop moved to
  a point on the terrain inside a landform's rock.
- Rock may be terrain height, a landform mesh in the terrain's cook as today, or a cooked mesh row, within
  the limits that section gives. A change to how the valley draws, such as its ground material or a shader
  every terrain uses, moves registered exact sets. It is a proposal in the log and not work here.
- The exit root changes, so the three exit routes take the new root. WP12 calibrates nothing and runs no
  culling command. It records the whole-frame GPU time at `sunset-sun` before and after on both Mac recipes,
  with the load, as a tripwire.

**How it is proved.** WP12.1 is the research record, with one trial frame of the rim. WP12.2 judges daylight on
the Mac at the west heading, 20° either side and a pan between them, because the plates showed between the
stills, and keeps the questions about the view's structure that WP11.1 asked, so the new rock cannot cost
the drop or the depth. WP12.3 judges `sunset-sun` on both Mac recipes in the light main then has, which is
`ATMOSPHERE` WP18's. It also takes that hour at yaw -70 and yaw -110 on either recipe and asks WP11.1's
question of the ledge's edge there: with the Sun behind the ridge a side of the rim can merge with the
shadowed land beyond it, though the same edge reads in daylight and the wash reads straight ahead. The
reviewer takes its own captures. WP12.4 holds the data as WP11 left it, through the layout command and the
Ground weather test. It holds every still prop on exposed ground on the root WP12 ships, against every
landform the exit ships and not only a form that is new. WP12.5 and
WP12.6 run the three rows on the root the routes pin. Chrome's look is not judged apart: WP13's row
comparisons hold Chrome to the Mac rows.

**WP13 retakes the comparisons once.** A review of the look can send WP12 back, and each return changes the
root. So the exit's calibration and the two culling equality commands run after WP12 is Done, on the root
that ships, as [WP10](#readable-scatter-and-balloons-wp10) does for WP11's root: by the existing calibration
rule, with its controls, and with earlier receipts kept as they are. The V1 exit record is of its claimed
commit and is not rewritten. The maturity ledger's note of the defect is brought up to date.

**Reopening.** A planner sets WP12 and WP13 back to Not Started when the lead takes up the hard visual work.
If `GAME-SPLIT` has moved the showcase game out of this repository by then, the planner first points the
items' commands at where the game lives.

### Readable scatter and balloons (WP10)

The six-stop review found that 8,500 props counted as present read as specks and the nearby ground looked
empty. Frame the existing rock, scrub and cactus meshes in patches just beyond the lookout and camera
clearances, with open ground between patches. Choose size and placement using the projected silhouette
at the player's camera on the actual stops and flythrough. Keep the sphere, rock and their shadow cues
in view at the authored stops. Sample the triangles of
[the exit's terrain](#the-west-view-from-the-lookout-wp11) for footing, and keep WP11's landforms and its west view.

**The two standing rocks on departure.** In the retained fracture-repair, fractured-shale and
departure-patches trials, the larger silhouettes read but the exposed faces still looked like clay
at the player's distance. The restored checkpoint spends 1,248 triangles on each of the two rocks,
479,448 across the whole population before culling. Its standing-rock generator assigns (0, 0) to
every UV. Keep the two grounded slots and use their dedicated mesh row on the existing instance
route. A separate cooked placement draws under meshlet visibility and cannot stand in for either slot.
[Builder handoff and trial comparisons](../../../.orchestrate/evidence/SHOWCASE/WP10-handoff.md)

Author a usable UV unwrap and one opaque, mipmapped base-colour texture for the asymmetric fracture
geometry. Let broken edges and undercuts carry the silhouette and cast shadows. Across the lit and
shaded faces, vary exposed bedding, chipped stone and dust accumulation at a scale the moving camera
can resolve. Keep directional light in the scene lighting. Use the existing cook and provenance rules.
Keep the whole population within its 480,000-triangle lightest-tier budget. The Last of Us Part I
shows how modeled erosion and baked surface variation work together. Forza Horizon 5 supplies the
landscape reference for desert stone and plants.
[Erosion breakdown](https://jaredsobotta.artstation.com/projects/8brNkO) · [Forza biome notes](https://forza.net/news/exploring-forza-horizon-5-biomes-and-seasons)

The layout check follows each of the 10,000 shipped slots through its selected mesh row to the
base-colour product in the binding declaration used by the exit. It compares the slots that resolve
to the authored standing-rock texture with the exact set {1504, 1506}. A missing binding yields an
empty set. Binding the boulder row as well includes the weather witness boulders and fails the same
comparison. CONTENT-LOOP WP9 proves the renderer samples the bound row and restores the default on
an unbound row. [Cooked row material](../CONTENT-LOOP/DESIGN.md#base-colour-on-a-cooked-mesh-row-wp9)

For WP14's inspections on each row, watch the whole ordinary departure first, ticks 144–216 at 1× and playback size.
Judge the exposed stone at the left edge, cactus, scrub and open ground together as the camera clears
the lip. Compare the matched material-off/on takes there for weathering visible at player distance.
Keep the soil, shape, UVs, transforms, tint, lighting and camera identical and retain both takes and their
identities. Then judge each rock in its full fast-yaw frame at playback size. At tick 180, does the
face of slot 1504 beside the cactus read as weathered desert stone? At tick 210, does the face of
slot 1506 on the opposite shoulder also read as weathered stone? Look for exposed bedding and chipped
edges on each face. Use native-size crops to diagnose soft shelves or stretched texels. Screen
the material on Portable Metal before retaking the selected cook on both Mac recipes and hardware
Chrome. Keep the original route cameras, six stop cues, weather witness boulders and Ground surface
field, and leave the west cliff and wash banks to WP12.

**Final departure trial, 3 December.** The trial started from `build/showcase-14c99807` at `8c83c0145673`.
The ordinary rock material comparison and both fast-yaw faces read on that checkpoint. At tick 216
the centre and right of the lower slope still show strings of isolated stones on nearly uniform sand.
Moving the stones into broken strands and changing the plant silhouettes were separate failed
diagnostics. The trial kept the retained checkpoint's layout. [Graded-scatter comparison](../../../.orchestrate/evidence/SHOWCASE/WP10/graded-scatter/README.md)

The trial baked the existing scatter layout into the forward terrain's cooked base colour. The aim was
for stony soil to carry from stone groups through scrub margins into open sand down the slope, as
terrain materials vary with the rocks around them in Horizon Forbidden West. The variation was local
in world space and scene lighting supplied the light and shadow.
[Terrain artist's breakdown](https://tomjacobs101.artstation.com/projects/PeBY5Z)

The full fixed Portable Metal departure on the trial build `e924accd2` fell short. At ticks 192–216,
smooth brown patches covered the centre and right of the lower slope. Independent review agreed.
That result ended pre-exit visual trials on this slope. [Trial take and build identity](../../../.orchestrate/evidence/SHOWCASE/WP10/soil-trial/README.md)

V1 retains the textured checkpoint on `build/showcase-960859df` at `381164862ff3`. WP10 closes on
WP10.1 and WP10.4–WP10.6 using the selected build's layout, binding, comparison and culling proofs.
WP8.12 still requires that closure. WP8.8 joins the per-arm receipts to the build, layout, flythrough
and publication it claims because the layout is embedded in the game binary.
[Selected build's captures, sizing and receipts](../../../.orchestrate/evidence/SHOWCASE/WP10/retained-current/README.md)

WP14 owns the retained build's near-slope defect. Its two parked inspections carry WP10.2 and WP10.3
in full after WP8. WP8 records the defect and judges its other stills, lighting, motion and cadence
on the selected scene.

The retained WP10 layout already groups the bounded balloon loops with clear sky between them.
Preserve the 1,500 loop records and their motion during the material repair.
Check that the closest envelopes taper to a legible hanging basket and that a player can follow
groups drifting smoothly relative to a fixed terrain landmark at ordinary playback size. Judge this
on all three rows of the revised exit scene
using the 20 seconds of `exit-held.json` after the camera settles. Use the six stops and flythrough
to judge silhouettes, spacing and the stop cues along the route.
Distance, backlight and darkness come from the shared environment. Keep the 1,500 translating movers,
existing cooked mesh rows and deterministic generator. Apply the existing mesh sizing rule to changed
detail and record the cost on the two Mac recipes with the Chrome row alongside.

Recook the exit and update the root and generation of its flythrough, held and fast-yaw routes. Retain
the six presets and the bare valley's cook. Review the stop cues before staging the bare-default exit
calibration and `exit --calibrate-comparison` for the configured rows. Run `check --exit` and
`exit --compare` against the retained result and log old and new hashes. Run the bare valley's canonical
`check`; if the reviewed lighting moved its grids, refresh those at the same identity and thresholds,
with the cause and hashes. Rerun the two exit culling equality commands on the new cook. Each arm,
including the Direct reference and the Metal DirectControl repeat, reads its drawn manifest hash and
generation from its own game's residency report for the draws being compared. The command accepts
equality only when both values are present and match the flythrough's `cooked_root` and
`cooked_generation` in every arm. Keep each arm's observed pair with the equality result, build and
route identity in the compact receipt for WP8.8.
[Calibration](#what-the-three-rows-are-held-to-wp75) · [Culling](#culling-on-the-assembled-scene)

### Movers translate on closed loops under one registered rule

The tick page carries an entity's position and material, not its orientation, and the existing rule adds a
constant velocity and never turns back, so any mover leaves the valley in time.

- One new registered rule moves each mover along its authored loop as a pure function of committed state and the
  tick. It is bounded by construction, so the scene looks the same after an hour as after a minute.
- It joins the game's corrected-run replay test with complete authority-state equality, as G2S requires. The four
  peers stay registered.
- Movers are things that need no turning: radially symmetric, or all facing one way. The plan's assumption picks
  hot-air balloons. A concept that needs turning is a proposal to the extraction owner, not built here.
- The GPU already interpolates positions between tick endpoints, so motion is smooth at any refresh.

### The exit configuration: one file, three rows, reported and not echoed

Reconstruction, EDR, the governor and the Apple recipe are selections their owners expose, several of them off by
default so that exact baselines hold. No one place says which of them the showcase turns on.

- One checked-in file lists, for each row, every selection that differs from the game's bare defaults, and the
  value the game must report for it. The launcher and every check read it. Nothing else holds a copy, as with the
  presets.
- The launcher translates the file into each target's existing inputs: environment variables natively, the page's
  query in Chrome. It adds no second way to select anything.
- The game reports what it **resolved**: the scene's cooked root, recipe, reconstructor, display mode, governor
  state and culling mode. A check compares the report with the file. The route slice learned that a field echoing
  the request proves nothing. Where an engine module does not yet tell the game a resolved value, the
  builder writes the proposal in the log and does not infer the value from the request
  ([resolved selections](../ARCHITECTURE.md#interfaces)).
- **The cooked root is the drawn publication's.** The root in the report is the manifest hash of the
  publication the game is drawing, read with its generation from residency's
  [drawn publication identity](../CONTENT-LOOP/DESIGN.md#the-drawn-publications-identity-wp6), at every stop
  and over the flythrough. It is not the store path the game was given, a `HEAD` the game or the page fetched,
  a root the launcher cooked, or the route file's pin: each of those can name a publication no frame showed,
  and every fresh store reports generation 1. The row checks compare it with the exit flythrough's pinned root.
  `CONTENT-LOOP` WP6 supplies the observation, which WP7's builder proposed on 26 November 2026 and stopped
  for; carrying it into the game's native reports and the page's cooked status is WP7's work.
- "The same scene" means the same cooked publication, layout, route and controls. Texture variant, reconstructor
  and display range differ by row, and the record says how.

The file's entries for MetalFX, EDR and the governor are written from `APPLE-PRESENTATION`'s closing record, so
WP7 depends on that module's paired proof, WP11, and WP7.1 checks the six work packages WP7 builds on in the
record files, `CONTENT-LOOP` WP6 among them. WP7 does not wait for `APPLE-PRESENTATION` WP17.

### The lookout's rim and the sunrise stop

WP9, added on 19 November 2026. `ATMOSPHERE` WP6 judges the valley's sky and sunlight against a list of defects
earlier reviews recorded, and its builder stopped on two whose cause is the authored valley. The module list's
[ruling](../ARCHITECTURE.md#ruling-on-the-valley-fix) gives the valley's source and stop presets to this
module and the fix to WP9. The numbers below are in
[the design proof](../../../.orchestrate/evidence/SHOWCASE/design-proof/lookout-rim.md), which is arithmetic on the generator
and not a GPU run.

**The band along the rim.** At the `sunset-clear-sun` stop, and through a pan there, a bright band lies along
the far edge of the lookout's ground, on the Mac and in Chrome. The lookout's top is flat to 55 m west of
the camera and then rolls over into a face that drops 160 m. The mesh has a column of vertices at 40 m and the next
at 60 m. So one strip of triangles covers 20 m of ground that the camera sees and that slopes 4°, while its far
vertices store a normal turned 33° toward the west, taken from the fall beyond them. Shading interpolates
between the two, and at the 17.4 h Sun the strip climbs from an N·L of 0.13 to 0.63. The ground itself, sampled
from the height function, keeps N·L between 0.07 and 0.15 everywhere the camera can see, and the part that
turns to the Sun is hidden behind the edge. Beyond 500 m the stored normals agree with the triangles to 0.13 or
better, so the fault is the rim's alone.

**The mechanism.** The mesh resolves the rim: wherever the lookout's camera can see the top's edge, at any yaw,
each triangle it sees carries the normals of the ground that triangle covers, and none carries a normal that
belongs to the face beyond. Two forms give that. A crease puts a row where the top ends, with the top's normal
on it, and gives the face rows of its own; it leaves no band. More rows across a smooth roll-over shrink the
band to the last metre or two and leave a rise of about a half there, which may still read as a rim. The
builder chooses from stills, and may reshape the rim so that it reads as a rock edge, where a straight
featureless edge reads as a stripe. The height function stays the generator's only one. Two things were tried
before and are not the fix: tapering the shelf to the west halved the step and moved it, and shading with face
normals in the shader cut the step and added a second contour
([the record](../../../.orchestrate/evidence/v1-workload/G3S-HANDOFF.md)). The renderer does not change here.

**What is and is not the defect.** The defect is a band of brighter ground on a surface that is one piece.
Where the lookout's ground ends, the valley floor beyond is nearly 2 km farther off, lit at another angle and
later in shadow while the lookout is still lit. A difference there is a depth edge, as in any view from a
ledge, and passes when it reads as the lookout's edge. Between 17.4 and 17.8 h the west ridge's shadow
crosses the lookout, and its edge on the ground is a shadow and not the band. How that edge moves is
`ATMOSPHERE`'s parked crossing, which no work package here judges.

**The sunrise stop.** At 6.1 h the Sun is about 1° up and the east ridge, 7 km away, hides its whole disk from
the lookout. The far ridges are lit and the lookout is in shade, so the sphere and the rock can cast no shadow,
and the list's entry "missing object shadows at sunrise" can never pass there. The stop moves later, to the
first hour at which both props stand in full sunlight with the ridge's penumbra past them, found by stepping
the preset's hour on the controls' 0.01 h grid. The Sun is then still low and the shadows several times as long
as the props are tall. The preset file is the stop's one authority, and
[the route decision](../../design/decisions/G7-SHOWCASE-ROUTE.md)'s table takes the new hour in the same
landing. The ridge is not lowered: that would reshape distant land other stops see, to keep one hour.

**What moves with the terrain.** The valley's cooked root and the exit store's root change. So, in the one
landing:

- The layout is regenerated on the new terrain and passes the layout check. A prop keeps its place where the
  ground under it did not change.
- **Root pins.** Every file in `examples/v1-game/routes/` names the cooked root it was made for. The rule is
  by what a file pins, not by a list: each one that names the old valley root or the old exit root when WP9
  starts takes its new root, and its generation if that moved, and changes in nothing else. Keys, phase and
  checkpoints stay. The valley's root is pinned by `moving-v1.json`, `culling-fast-yaw.json`,
  `effect-state.json` and `effect-after-opaque.json`, which are other modules'. The exit's is pinned by this
  module's `exit-flythrough.json` and `exit-held.json`, and by `exit-fast-yaw.json`, which WP6 adds for its
  frame-edge inspection. A route left on an old root stops before its first frame with `runtime route cooked
  root mismatch`, and nothing WP9 runs plays the fast yaw, so WP9.7 counts the files at WP9's starting commit. The
  launcher's calibrated root is the only other pin today. The rule "only the pin" is about a file that holds
  a pin. It says nothing against the next bullet.
- **`APPLE-TILE`'s references.** The retained references that moved, images and manifests, are regenerated by
  that module's own scripts, so their bytes change. In the registry the `pin` and the `refresh` of each
  baseline whose reference moved change. `APPLE-TILE`'s log gains the entry the ruling asks for. All three are
  the refresh the ruling requires, and a reviewer expects to see them in the diff.
- **Where the references are kept.** The same landing moves every retained reference out of `docs/evidence/`
  into the game's test fixtures, on the lead's ruling of 20 November 2026
  ([the module list](../ARCHITECTURE.md#ruling-on-relocated-references)). Each file keeps its name, and one
  that was not regenerated keeps its bytes. Only the paths that say where the references are follow them: the
  registry's `reference` and `covered_paths`, and the folder `scripts/apple_tile_m1.py` reads the native
  references from. Every pin changes with its path. A reviewer expects these in the diff too.
- **What stays.** What each comparison compares and how it decides. The registry's other fields and every
  other line of the files it lists as comparisons do not change.
- **This module's two thresholded baselines** are calibrated again, each once, for its new root, by the route
  decision's fixed rule, with every control failing as it must. That is a first calibration for a new root and
  not [the refresh](#the-route-check-sees-a-missing-prop), which keeps a root. No threshold is tuned.
  [What a route check must have compared](#what-a-route-check-must-have-compared) says what the two checks
  gain in this landing.
- **Culling.** The occluding mesh, the layout and the exit root are new, so
  [WP6's comparison is made again](#culling-on-the-assembled-scene) on them.

**How it is proved.** By eye on the Mac, in fixed captures with TAAU on, which is how the gate that asked for
the fix will judge it: the sunset stop, views 20° either side of it, and that view held from 17.2 to 17.8 h,
where the earlier sweep found the step largest; and the sunrise stop. The route checks compare the Mac with
Chrome at all six stops, so Chrome gets no inspection of its own here; `ATMOSPHERE` WP6 judges it there, with
motion. Culling is the exception to "by eye": an object wrongly hidden as it clears the new lip would vanish
alike on both targets and from both baselines, so it is proved by equality with Direct. While the terrain is
open the builder looks at the six stops for any other entry of
[`ATMOSPHERE`'s list](../ATMOSPHERE/DESIGN.md#closing-g3s) whose cause is the terrain's mesh, fixes it in the
same regeneration, and records in the log the ones whose cause is not, for WP6. The bar is that module's: time
of day as in Red Dead Redemption 2 or Horizon Forbidden West.

### The route check sees a missing prop

The parity metric averages each frame to a 32×18 grid. Its maximum cell catches a missing rock at the lookout, but
a thin scatter of small props could vanish on one target and stay under the thresholds. So the exit check gains a
third control beside the diagnostic scene and the retinted texture: the same store drawn with no entities must
fail at every stop that has entities in view. If it does not, the metric goes back to design (a finer grid) and is
not tuned to pass. Thresholds are set once for the exit store's root by the route decision's fixed rule. The exit
has its own baseline file; the bare valley's check and baseline are untouched until WP9.

<a id="what-a-route-check-must-have-compared"></a>

**What a route check must have compared (WP9).** Two gaps in the checks as built would let WP9's recalibration
pass on less than it claims. WP9 closes both in the launcher, and
[the route decision](../../design/decisions/G7-SHOWCASE-ROUTE.md) takes the same two changes with the new hour.

- **A control is drawn at its stop's hour and pose.** The negative control is the diagnostic scene, the page
  without the cooked store, and it shows the metric would catch a fallback. It shows that only when nothing
  else differs. Today five stops have one and each is at its stop's hour, yaw and pitch. The sunrise control is
  the checker's `phase-scene-sunrise`, which presses the page's Sunrise button and expects 6.1 h, so once the
  preset moves, a tenfold difference there could come from the sunlight alone. So each check reads, for every
  control frame, the hour, yaw and pitch the page applied, writes them in its record beside the stop's
  preset, and fails when they differ by more than the controls' steps, as the route frames are already held
  to. The sunrise control becomes a diagnostic frame at the preset's hour and pose, which the page's controls
  can set, as the checker's midnight phases show. The `sky-reflections` case keeps its nine phases and what
  they expect, and the Sunrise button keeps 6.1 h: other modules' evidence rests on both. The
  `sunset-clear-sun` stop still has no control.
- **The bare valley's canonical check fails unless it compared.** The exit check already refuses a baseline of
  another identity. The bare valley's does not: its comparison returns `other identity` or `absent` before
  reading a grid, and the check counts a baseline failure only when the status is `compared`. A baseline
  whose frame-source version differed would pass unread. The canonical check is `check` with the checked-in
  source and baseline and without `--recalibrate` or `--save-baseline`. From WP9 it fails unless the status is
  `compared` and all six stops on each target are under the thresholds. A run on another source or a scratch
  baseline, `--recalibrate` and `--save-baseline` behave as before: there another identity is information, or
  the thing being replaced.

**Replacing the exit baseline.** `check --exit --save-baseline` is the first calibration and nothing else: it
refuses to run while a baseline exists, and with the file deleted it would compute the thresholds again. A
reviewed change that moves a stop, as `ATMOSPHERE` WP10's shadow correction may, needs a refresh, which the
launcher gains the first time one is needed. The refresh requires the existing baseline and refuses a run whose
identity (comparator, frames, cooked root and presets) differs from the saved one. It judges parity and the
three controls by the saved thresholds, and replaces the grids only when all pass. It keeps the identity and the
thresholds, and writes into the baseline file a record of the refresh: the cause, the builds before and after,
and for each target and stop how far the grid moved, marking those over the thresholds. The cause and the old
and new file hashes go in the log. From WP7 the same refresh serves each row's baseline.

**Three rows, one encoding (WP7).** The rows are compared as 8-bit sRGB submitted output after tone mapping,
before display: T2's `sdr` source in Chrome and on the Mac's portable row. The Apple row keeps EDR selected and
is captured at headroom 1, where
[`APPLE-PRESENTATION`'s EDR transform](../APPLE-PRESENTATION/DESIGN.md#the-edr-transform-and-its-h--1-identity-wp6)
is the SDR curve term for term, and its submitted float frame is encoded to 8 bits for the comparison, within
one code of the SDR path's. What that row shows above headroom 1 is compared by nothing here: the exit record
cites `APPLE-PRESENTATION`'s own EDR evidence for it. The comparison's record names each row's source and
headroom. If a row cannot give this encoding, that is a proposal in the log, not a second metric.

### What the three rows are held to (WP7.5)

Added 26 November 2026, on the lead's ruling of that day, after WP7's builder stopped on the comparison
([handoff](../../../.orchestrate/evidence/SHOWCASE/WP7-handoff.md),
[comparison](../../../.orchestrate/evidence/SHOWCASE/WP7/compare/run.json),
[selection isolation](../../../.orchestrate/evidence/SHOWCASE/WP7/compare-isolation/run.json)).

**What was measured.** The exit baseline's thresholds are 1.0 for the median, the 95th percentile and the
maximum cell. They were calibrated between the Mac and Chrome on the game's bare defaults, where the route
decision's rule gave its 1.0 floor. WP7's rows run the exit configuration, and no pair of them fits:

| Largest cell, in 8-bit codes | Sunrise | Noon | Sunset, clear Sun | Sunset, Sun | Twilight | Night |
|---|---|---|---|---|---|---|
| Apple row against portable row | 2.17 | 1.41 | 2.53 | 3.43 | 5.48 | 0.61 |
| Apple row against Chrome | 2.36 | 1.51 | 1.62 | 2.00 | 4.51 | 0.44 |
| Portable row against Chrome | 0.72 | 0.41 | 2.53 | 1.44 | 1.03 | 0.32 |

The median cell is at most 0.054 in every pair at every stop, and the 95th percentile at most 1.11. On the Mac,
with everything else held, changing the recipe or the governor changed no cell, EDR at headroom 1 against SDR
changed the largest by 0.08, and changing only TAAU to MetalFX changed it by 5.77 at twilight. So the rows
agree over the picture as a whole and differ in a few cells, and the difference is the reconstructor's and,
between the two TAAU rows, the host's frame history at a still.

**The ruling.** The lead, 26 November 2026, on the owner's bar of 17 November (the look of a shipped game;
a reference diagnoses and never gates): WP7.5 shows that the three rows are the same scene and look alike. It
does not ask for the same pixels. Two reconstructors resolve an edge, a thin balloon line or a glint on the
sphere differently, as two upscaler settings do in any shipped game, and neither is the other's reference. So
the builder's other course, to trace and correct the reconstructor and frame-history differences until the
rows fit 1.0, is not taken: it would hold MetalFX to TAAU's pixels. The comparison must still catch a real
divergence: a wrong scene, a lost prop, a wrong texture, a missing pass, a wrong exposure.

**Why the fixed rule could not just be applied again.** The route decision's rule takes one threshold for
each statistic from the worst value across all the stops, times three. On these rows that gives 1.0, 3.32
and 16.44, all set by twilight. Night, where the rows differ by 0.61 at most, would be judged as loosely as
twilight, and its diagnostic control, 114 in the largest cell and 6.6 in the median, would no longer reach
ten times a threshold. One bound for every stop is as loose everywhere as its hardest stop needs.

**The mechanism: two comparisons, each with one job.**

1. **Across rows, stop by stop: the same scene, alike.** At each stop the three pairs of rows are compared
   under that stop's own thresholds.
   - **The median stays at 1.0, at every stop.** It is the statistic of the picture as a whole. A change of
     brightness or colour over most of the frame moves it: exposure, a tint, or haze or sky that fills more
     than half the cells. The reconstructors agree in it to a twentieth of a code. It is never calibrated, so
     a difference of that kind can never be absorbed. A loss in fewer than half the cells can leave the median
     unchanged. With every entity removed at sunrise the median difference is 0 and the largest cell 53.74.
   - **The 95th percentile and the maximum are, for each stop, the larger of 1.0 and three times the worst
     value among that stop's three pairs.** They are the statistics of edges and fine detail, where the
     reconstructors differ. This is the route decision's formula, applied to one stop at a time.
   - On the measured run that gives, for the 95th percentile and the maximum: sunrise 2.90 and 7.07, noon 2.25
     and 4.53, sunset with clear Sun 2.88 and 7.59, sunset with the Sun 2.83 and 10.30, twilight 3.32 and
     16.44, night 1.00 and 1.84. The builder's calibration run sets the numbers; these show the rule holds.
2. **Each row against its own baseline: nothing changed in this row.** Each row's six stop grids are kept as
   its baseline, and a later run of the row is compared with them. The row's thresholds come from the route
   decision's rule as it stands, from two runs of that row from one build, and are expected to be the 1.0
   floor. This is the tight comparison. One reconstructor is compared with itself, so a pass that goes
   missing, a moved exposure or a lost prop in any row fails it at 1.0, whatever the rows may differ by among
   themselves. If a row's two runs differ at a stop by more than that stop's cross-row thresholds allow, the
   row does not repeat. That is diagnosed before anything is kept, and is not calibrated.

**The controls, judged against each stop's cross-row thresholds.** They are the three the exit check has,
and the route decision's rule for each is unchanged.

| Control | It stands for | It must | On the measured run |
|---|---|---|---|
| The diagnostic scene, at the five stops that have one, at the stop's hour and pose | A wrong scene: a row that drew a fallback | Reach ten times a threshold on at least one statistic | 25 to 62 times on its best statistic, at each of the five |
| The exit store drawn with no entities, at every stop | A lost prop or balloon | Exceed a threshold at every stop with entities in view | 3.0 to 7.2 times at the 95th percentile, 5.0 to 17 times at the maximum |
| The retinted ground texture, at noon | A wrong texture | Exceed a threshold | 7.6 times at the maximum |

A wrong exposure and a missing pass have no control of their own. A wrong exposure, a tint or a pass lost
over most of the frame moves the uncalibrated median between rows. A pass lost in part of the frame on one
row, such as a prop's shadow, moves the 95th percentile or the largest cell between rows, and fails where it
passes that stop's threshold. Once a row's baseline is kept, either kind fails against it at 1.0. None of
the three sees a cue that all three rows lack at the calibration run: the rows agree, and each baseline
records the lack. The review of WP7.5 is what sees it.

<a id="what-each-stop-must-show"></a>

**What each stop must show, and what it must not.** A calibration can only repeat what its first run saw,
so the review of WP7.5 looks at the three rows' stills side by side and judges each stop by what
[the route](../../design/decisions/G7-SHOWCASE-ROUTE.md#the-route) gives that stop to show. "On all three
rows or on none" is not the test for these: a cue in the table that is missing from all three fails, and so
does a thing the table says is hidden that shows on any row.

| Stop | Hour, view | In the frame on all three rows | Not in the frame on any row |
|---|---|---|---|
| `sunrise` | 6.32 h, authored | The sphere and the rock, each casting a long shadow across the lookout | |
| `noon` | 12 h, authored | The sphere and the rock, each with a short shadow on the ground toward the camera | |
| `sunset-clear-sun` | 17.4 h, turned 90° to the west | The Sun's disk, clear above the west ridge | The sphere and the rock |
| `sunset-sun` | 17.9 h, turned 90° to the west | The sky's glow behind the west ridge | The Sun's disk, which the ridge hides; the sphere and the rock |
| `twilight` | 18.48 h, authored | The sphere and the rock, lit by the sky alone; the last glow low in the sky | A shadow cast by the Sun |
| `night-upslope` | 0 h, authored and raised 7° | The ridge line against the night sky | The Sun, and a Moon: the scene has none |

The view is 37° wide to either side of its heading, and the sphere and the rock stand about 9° from the
authored heading, so they are inside the four authored views and outside both sunset views. The disk is in
the frame at 17.4 h only. At 17.9 h the ridge hides it. At sunrise it is 87° to the right of the heading, and
at noon it is ahead and 45° up, above the frame. At twilight and at night it is below the horizon.
[`ATMOSPHERE`'s profile](../ATMOSPHERE/DESIGN.md) has no Moon. Props and balloons are in view at all six
stops, as the no-entities control shows, and are compared at each. Whether a cue looks right is not judged
here. `ATMOSPHERE` WP6 judged the sky and the sunlight, and WP8 judges each row. WP7.5 asks whether each row
has the cue, and has it where the other rows do. A calibration whose stills lack a cue in the table is not
kept: the cause is traced, and the thresholds and baselines are set again by the same rule once it is fixed.

**Calibrated once.** The cross-row thresholds, each row's thresholds and the row baselines are set by one
calibration run, which is refused unless every control separates under the thresholds it would write, and are
kept with the exit baseline. They belong to the comparator's version, the exit root, the presets and the three
rows' entries in the exit configuration: a run where any of those differs is refused and not compared. After
that run the numbers are fixed, and `exit --compare` judges later runs against them and never against
themselves. The record of every run gives each pair's three statistics at each stop, the thresholds, each
control's values and its ratio to them, and each row's difference from its baseline. A change that keeps
that identity and moves a row's stop, once reviewed, takes
[the refresh](#the-route-check-sees-a-missing-prop), which keeps the thresholds. A new exit root or a changed
row entry takes a new calibration by the same rule, with its cause in the log.

**When it does not hold.** A median over 1.0 between two rows is a divergence, and is traced to its cause. A
control that does not separate at a stop sends the metric back to this design, as before. Neither is answered
by a number.

**What stays as it was.** The bare valley's check and the exit check between the Mac and Chrome on the bare
defaults keep their baselines, their 1.0 thresholds and the route decision's rule. Pixel parity is still a
tripwire and not the visual review: WP8 judges how each row looks.

### Culling on the assembled scene

`CULLING` closed on the scenes that existed and left this rerun here. WP6 runs its equality command on the exit
scene: Frustum and Occlusion with Sun-caster culling against bucket-ordered Direct, at every submitted frame of
the flythrough with movers moving, on both recipes, and at checkpoints in Chrome. The default is set by
`CULLING`'s rule from paired rows in two runs. This module changes no culling code.

**The comparison is of one cooked root.** Equality says nothing was wrongly hidden by the geometry it ran on.
The Metal oracle is an ignored test that only the launcher's `culling` command runs, so `./dev check` does not
repeat it, and the command refuses a store whose root is not the one the flythrough pins. WP9 changes the
occluding mesh, the layout and the exit root, and neither a layout check nor a comparison of the Mac with
Chrome compares a culled draw with Direct. So WP9 runs WP6's two equality commands again, on both Mac recipes
and in Chrome, with its own receipts beside WP6's. WP6's receipts stay as they are, the record for the root
they name. Nothing else of WP6 is repeated: the default is a cost choice already made, and motion on the changed
valley is judged in `ATMOSPHERE` WP6 and in WP8. The same holds for any later landing that changes the exit
root, such as content regenerated to fit the frame in WP7. The exit record's culling clause cites the receipts
whose cooked root is the one the claimed commit cooks, and WP8.8 asks for that.

### Frame records, startup and hitches

- **Unattended (WP7).** With capture off, the frame host's completed samples over the flythrough and one full day
  cycle, per row: CPU stages, GPU passes by name and the callback interval, with build and load. Every frame that
  missed its opportunity is listed with its duration, its place on the route or in the day and what its
  investigation found. Startup to the first exit-scene frame is a labelled proxy.
- **What an investigation can end in.** WP7's records are taken while other builders work. The investigation
  reads the late frame's own stage and pass times, its neighbours and the load. Where a stage or pass of the
  engine's or the page's accounts for the delay, that is its **cause**, and it is fixed or proposed to its owning
  module. Where the record shows the delay lay outside the game, it says how. Where the frame's own work was
  ordinary and the time went between callbacks, the record shows the gap and cannot say whose it was: the frame
  is listed as **unresolved under load**, with the evidence read, and carried to WP8. Load is never a cause by
  itself. It is the reason a cause could not be established. WP8.13 answers every carried frame from the sitting
  with the other builders paused: it did not recur at that place, or it recurred and gets a cause there.
  WP7's per-frame evidence folder was pruned before the WP8 handoff. Recover identifiable entries from the
  surviving review and records. For the missing rows or positions, cover the full flythrough and day cycle
  on each row at the final root with capture off during the sitting. Give every observed miss its row,
  tick or solar time, clock and investigation. Record the historical gap explicitly. A clean interval
  supports a non-recurrence claim only for a carry whose row and position survived.
- **On the built-in display (WP8, attended setup).** The Mac's presented-time witness, as `PLATFORM-RUNTIME-MAC`
  qualifies it, over the windowed Apple flythrough, the full-screen flythrough on both recipes with capture off,
  and windowed startup on both. [Motion on the built-in display](#motion-on-the-built-in-display) gives the
  runs and their witnesses. For Chrome, the page's frame-callback intervals in a visible window. No
  presented-time witness exists for Chrome, and the record says so.
- **Tripwire.** A row about a quarter slower than WP5's baseline at the same stop is investigated (brief decision
  3). No figure is a gate.

<a id="the-full-refresh-at-full-screen-on-the-populated-exit"></a>

### Motion on the built-in display

In the paused-builder sitting, run the release game with capture off. Use the exit configuration, its
cooked root and the populated exit flythrough from first tick to last. The Mac witness qualified by
`PLATFORM-RUNTIME-MAC` records when the OS reports each submitted drawable was presented.

**Windowed 120 Hz (WP8.6).** Run both Apple recipe takes in the ordinary V1 window with its unforced 120 Hz
request. In each take the game's output record must show a 1920×1080 backing extent and a 1920×1080 drawable
extent throughout the route, at the shipping windowed output scale of 100% with `output_scale_forced` false.
The governor chooses the internal render scale before reconstruction.
Keep both takes, every presented interval, and the host load for every attempt. The witness rounds intervals
to whole refresh periods. An interval rounded to one period counts as one refresh even if it slightly exceeds
8.33 ms. List each missed refresh with its place on the route. An isolated miss is excused only when the record
shows an external cause and the other take is clear at that place. Fix a frame-side or recurring miss and repeat
both takes.

**Full-screen cadence and windowed startup (WP8.14).** Run the same flythrough at full screen on each Mac
recipe with the shipping defaults. WP11 requests a steady 60 Hz there at the V1 exit. Record what each row
actually resolved for the requested rate, cooked root, output scale, panel backing extent and drawable extent.
Both recipes use the same unforced registry scale and drawable size. Report the achieved cadence and investigate
misses against the requested interval. Keep the windowed startup record for each recipe through the first
exit-scene frame.

**The run owed after V1.** The exit motion record names the outstanding full-screen 120 Hz run on the built-in
panel. Frame-cost WP9 and WP10 lead to the Apple recipe's WP17 sitting on both the valley and the populated
flythrough, with a 67% output floor. [Owner decision](../VISION.md) · [WP17 qualification](../APPLE-PRESENTATION/DESIGN.md#reaching-the-full-refresh-at-full-screen-wp17)

### Motion on a shared machine

WP5's first review failed its two motion items on real-time takes: a held image for 49.81 ms and a step after
an 86.31 ms gap on the Mac, and a 92.8 ms gap in Chrome, every submitted image retained
([review](../../../.orchestrate/evidence/SHOWCASE/WP5-review.md)). The follow-up found two different things
([diagnostics](../../../.orchestrate/evidence/SHOWCASE/WP5-motion-diagnostics.md)).

- **A shadow that blinks on, in the renderer.** A dark strip appears on the Mac between committed ticks 233
  and 234 with every tick submitted. It is `ATMOSPHERE`'s, fixed by its M10
  ([what the caster height map holds](../ATMOSPHERE/DESIGN.md#what-the-caster-height-map-holds)), which WP5
  waits for.
- **Whole-frame gaps, from the machine.** Complete takes still held gaps: 121.8 and 176.1 ms in Chrome, 54 and
  70 ms on the Mac, and gaps with capture off as well. Every arm was taken while other builders compiled and
  tested, at load averages of 4 to 55. Nothing on a shared machine separates the engine's share of such a gap
  from the scheduler's, and [the project settings](../../../ORCHESTRATE.md) make a timing inside a work package a
  tripwire for that reason.

So motion is proved in two parts, and the project's rule for timing decides which part can fail a work package.

1. **What the engine draws at each tick is judged, and gates.** WP5.8 and WP5.9 judge tick-by-tick sequences.
   On the Mac every world tick is submitted exactly once. In Chrome a due tick can be deferred to the next
   callback under load, so a judge reads the source ticks and judges the runs that advance one at a time, as
   **Chrome** below says. What such a sequence draws at a tick is the same whatever the machine is doing, so a
   pop, a jump, a mover through terrain or a shadow that blinks is the engine's and is a finding.
2. **How evenly real time delivers those frames is recorded, and does not gate before WP8.** WP5.11 keeps
   real-time takes on both targets with capture-off arms back to back, their timelines and the load. Its
   check fails on a record of another build or of other capture scripts, on a missing arm or field, on an arm
   whose world stopped early,
   and on a median interval more than twice that of the retained arm it repeats. Those arms held the requested
   60 Hz: medians of 16.8 and 16.7 ms on the Mac and 16.7 ms in Chrome. A long interval in the record is
   looked into when the take's own timeline points at the engine, and is never a finding by itself.

**How each target produces a tick-by-tick sequence.**

- **Mac.** T2's `fixed` runner, `capture_v1_runtime.py --mode fixed`, cannot give one. Its loop ends after 480
  opportunities, four seconds, and it advances the world from elapsed host time, so a slow readback changes
  which ticks are submitted. The native route recorder can (`examples/v1-game/src/bin/window/route.rs`, started
  with `THRUM_CAPTURE_ROUTE`). It gives the world a synthetic time one tick on from the last, at a chosen phase,
  reads T2's submitted-image tap, and refuses a step that did not submit exactly one fresh tick. It logs every
  routed tick with its submission, and today keeps pixels only at a route's named checkpoints.
- **Windows.** WP5 extends the recorder to keep the submitted image of every tick inside **windows**, runs of
  consecutive routed ticks that the caller names, each image with the identity a checkpoint has. A take's span
  comes from its log: one line for each routed tick, in order, at one phase. A judge names its own windows, so
  no stretch of a take is the builder's choice alone. The route slice built this recorder and other modules'
  scripts drive it for registered checkpoint bytes, so a run that names no window records exactly as before.
- **The two takes.** The flythrough is `exit-flythrough.json`, 1,350 ticks. The held view is a second route
  file, pinned to the exit root, that holds the pose of the `exit-drift` case for at least 1,200 ticks. Both fit
  the recorder's 1,800-tick limit for an exit route.
- **Phase.** A route file's phase is one half. The strip was reproduced at route ticks 202 to 203, committed
  ticks 233 to 234, at phase 0.9999, which `THRUM_CAPTURE_PHASE` sets
  ([record](../../../tests/fixtures/showcase/motion-diagnostics.json), `fixed_shadow_diagnostic`). That window is
  judged at both phases, because a fault that shows near the end of a tick can hide at its middle.
- **Chrome.** `capture_v1_browser.mjs --mode fixed` gives the page a synthetic 60 Hz time at each callback, at
  phase one half, and retains every submission with its source tick. Under load the page can defer a due tick
  to the next callback ([ruling](../ARCHITECTURE.md#a-fixed-capture-that-stalls)): one record repeats a tick
  and the next carries two. That is a step of the page's clock and not of the scene. A judge reads a run's
  source ticks first, judges on runs whose ticks advance one at a time, and does not count a deferred tick as a
  jump. A deferral accounts for how far the scene moves between those frames and for nothing else: a mover or
  prop that is missing, new or changed in them is judged like any other.

**What a timing record is of.** A record that names a build proves nothing if the check never looks: a change
to a frame driver after the arms were taken would leave the record, the launcher and the check's result as they
were. The same holds for how the arms are run. A capture script decides which route the launcher starts, how a
frame is driven and how many submissions the receiver keeps, with the game's binary unchanged: Chrome's receiver
refused the flythrough's record 1,024 until `4ffb33052` raised its limit, a change to two files under `scripts/`
and to nothing else. So `motion` refuses a tree with uncommitted changes, builds both programs from it, and takes
all six arms from that one commit. The record holds the commit, each program's hash, and one digest of every
tracked file there that builds, launches, drives or observes an arm: the files under `crates/`,
`examples/v1-game/` (which holds the routes and the capture page), `scripts/` and `.cargo/`, and `Cargo.toml`,
`Cargo.lock` and `rust-toolchain.toml`. `scripts/` is taken whole and not as a list of today's helpers, because
the launcher and the two capture drivers import across it and a list would miss the next helper. `motion --check`
computes that digest again from the checkout it runs in, without building, and fails when it differs. WP5.11's
`reads` lists exactly those paths and the two records the check compares, so a pass is not reused once one of
them changes: the digest and the reuse of a pass cover the same files. Other modules land changes to those paths
most hours, and a record cannot outlive one. So the arms are the work package's last act, taken on a branch that
already holds main, and landed with nothing else. If another landing gets in first, the check fails on main and
the six arms, a few minutes of takes, are taken again. Nothing else is proved twice.

In WP5, WP6 and WP7 a reviewer who sees a step in a real-time take reads the take's timeline first. A step the
elapsed time between two submissions accounts for is a recorded gap. A step it does not account for, or
content that differs from the tick-by-tick capture of the same tick, is a finding. A late frame in WP7's frame
records is handled as [Frame records, startup and hitches](#frame-records-startup-and-hitches) says. Stutter at
1x is judged in WP8.2 and WP8.5, and on the built-in display in WP8.6, WP8.7 and WP8.14. WP8 is this module's last work package,
so its real-time takes and frame records, the three attended ones included, are made in the sitting the project
settings give a last work package, with the other builders paused.

### Defects found in another module's code

Assembly finds defects no single module could. The builder fixes one in place when the fix keeps that module's
design, tests and exact comparisons true, and notes it in both logs. A fix that changes an interface, a design or
an exact comparison is a proposal in this log, and the builder ends `BLOCKED needs_dependency`.

### Owner repairs before the WP8 sitting

The integrated checkpoint at `ccf6279a8b7a` holds the target receipts from release `6212c6c7f46a`,
including both ordinary-window 120 Hz takes. The release includes the previously required storage,
shadow, EDR and numbered-window landings. WP8.1–WP8.5 remain open. The
[retake ruling](../ARCHITECTURE.md#ruling-on-the-wp8-retake) places the outstanding SDR, night,
low-Sun and Chrome temporal work with their producers and the exact references with APPLE-TILE.
On those shipping defaults, SHOWCASE owns the apparent contact of the grounded foreground sphere at
sunrise and twilight and the full six-stop and 1× route judgements on all three rows. Use the
[WP8 plan](PLAN.md#wp8-the-showcase-passes-review-on-the-mac-and-in-chrome-its-motion-on-the-built-in-display-is-on-record-and-the-v1-exit-record-is-written-done)
for the retained release identities, thresholded comparison and the proof carried at its original revision.

### The exit record

One page, `.orchestrate/evidence/SHOWCASE/V1-EXIT.md`: each clause of the V1 exit and of gate G7 with its evidence at the
claimed commit, the rows it ran on and its status as implementation, correctness, visuals and device, kept apart;
the visual digest; platform status, the iPhone simulator's taken from the modules that proved it; known defects,
and the physical-device runs owed. The exit record and maturity ledger identify WP12 as the owner of
[the close form of the rock west of the lookout](#the-west-views-rock-wp12-and-wp13) and WP14 as the owner of
[the isolated stones on nearly uniform sand on the lower departure slope](#readable-scatter-and-balloons-wp10).
Bring the maturity ledger and README into line with the exit record. The brief is the owner's page and is not edited.

**Mac motion in the exit record.** The exit uses `APPLE-PRESENTATION` WP11's paired proof and WP18's
output-scale reporting. Cite WP8.6 for windowed 120 Hz and WP8.14 for the cadence achieved at full screen.
Report the observed output scale, backing extent and drawable extent on both recipes. Below 100% output
scale the layer enlarges the reconstructed drawable to fill the panel. At 100% the drawable already matches
the panel. The governor sets render scale before reconstruction. List the full-screen 120 Hz qualification
as outstanding under post-V1 `APPLE-PRESENTATION` WP17. [Motion on the built-in display](#motion-on-the-built-in-display)

### Check that it can work

- **Cost.** `CULLING` WP2 measured the mixed-mesh field, 100,513 instances with Sun shadows at 1920×1080: whole-GPU
  p50 48.7 ms with Frustum in the open and 108 ms Direct, contended
  ([record](../../../.orchestrate/evidence/CULLING/WP2.md)). A tenth of the instances at that mesh mix predicts about 5 ms, close
  to the 8.33 ms interval before terrain, sky and reconstruction. So the sweep comes first, on stand-in meshes.
- **Size on screen.** At 1080p and a 46° field of view a pixel spans about 0.74 mrad. A 1 m prop is under two
  pixels beyond 700 m; a 20 m balloon is still five pixels at 5 km. Small props stay near, and movers can fill the
  far valley.
- **Bounded movers.** A loop that is a function of the tick cannot drift. A test steps one simulated hour.
- **Baselines.** With the exit content unselected nothing in the covered configurations changes, and the
  main-branch check `exact-images` proves it after every landing.

## The system as it runs

| State | Owner |
|---|---|
| The exit content, its layout and generator, prop sources, the mover rule, the exit configuration, the flythrough, the exit baseline, the launcher and the exit record | This module (`examples/v1-game`, `scripts/run_v1_showcase.py`, `.orchestrate/evidence/SHOWCASE/`) |
| The bucket route, the mesh arena, culling modes and their rule | `CULLING` |
| Cooked products, mesh rows, the publication and the identity of the one being drawn | `CONTENT-LOOP` |
| Recipes, the graph, the native segment | `APPLE-TILE` |
| Reconstruction, EDR, the governor, pipeline preparation | `APPLE-PRESENTATION` |
| Sky, Sun, aerial perspective | `ATMOSPHERE` |
| Controls, the profiler, the app runner | `CREATOR` |
| Engine capture; the presented-time witness | `T2-CAPTURE`; `PLATFORM-RUNTIME-MAC` |

**A launch, in order.** The launcher builds, assembles and cooks the exit source, reads the row's entries from the
exit configuration and starts the game. The game prepares the exit content from the embedded layout and the
store's mesh rows, resolves its selections and writes its report. The launcher compares the report with the file
before it trusts any frame.

## Exact baselines

- No registered exact baseline moves, except in WP9. There the terrain changes, so all five registered sets are
  expected to move, and WP9 refreshes them in its own landing under
  [the ruling](../ARCHITECTURE.md#ruling-on-the-valley-fix), and moves them into the game's test fixtures
  under [the relocation ruling](../ARCHITECTURE.md#ruling-on-relocated-references). In every other work package the valley's source
  root, the grid and field contents and the default output stay as they are.
- Every landing here changes covered paths. WP7 and WP8 carry no verifier item: the scheduled main-branch
  check `exact-images` proves each landing on main after the merge
  ([why](../ARCHITECTURE.md#proofs-run-once-on-main)). WP5 and WP6 are Done and each carried one, which passed
  from that check. No builder runs the verifier before a merge.
- This module owns two thresholded baselines: the bare valley's, unchanged, and the exit's, created in WP5 and
  extended to one per row in WP7, with the thresholds
  [the three rows are held to](#what-the-three-rows-are-held-to-wp75). `ATMOSPHERE` WP10 takes a balloon's false strip off the far ground, so the
  exit's may be replaced once in WP5 for that cause, by
  [the refresh](#the-route-check-sees-a-missing-prop), which keeps its identity and thresholds. WP9 calibrates
  both again for the new roots, and from then the bare valley's canonical check fails without its baseline.
  [WP11](#the-west-view-from-the-lookout-wp11) changes the exit root and calibrates nothing.
  [WP10](#readable-scatter-and-balloons-wp10) calibrates the new populated root and refreshes the existing
  bare-valley grids where the reviewed lighting moved them. After the exit,
  [WP12](#the-west-views-rock-wp12-and-wp13) changes the exit root again and calibrates nothing, and WP13
  calibrates it.

## Limits for every work package

- **Nothing that exists changes.** With the exit scene unselected, every existing configuration prepares, steps
  and draws exactly as before, because exact baselines pin them. If one does not, stop and fix that first. WP9
  is the one exception, for the terrain and the sunrise hour alone. WP11's terrain is the exit's and leaves the
  valley's as it is.
- **Another module's comparison is not edited.** If a change fails an exact test, a baseline or a witness
  another module owns, write the proposal in the log and end `BLOCKED`
  ([rule 1](../ARCHITECTURE.md#exact-baselines)). The path a comparison reads its references from, moved under
  [the relocation ruling](../ARCHITECTURE.md#ruling-on-relocated-references), is not such an edit.
- **Exact images are proved on main,** by the scheduled check `exact-images`. No item of WP7 or WP8 asks for
  the verifier. Do not run it before a merge.
- **The game gets no height function.** Anything that needs the ground's height is decided in the generator,
  so that two copies cannot disagree.
- **Entity scope.** WP10 may use the cooked base-colour binding on the two departure rocks. Propose
  additional material channels, turning movers or entity level of detail in the log.
- **WP6 and WP9 change no culling code or comparison.** If equality fails, stop and diagnose. Never widen a
  comparison. A landing that changes the exit root runs the two equality commands on the new root and keeps
  earlier receipts as they are. WP11 is the exception: WP10 runs them on the root that ships, which holds
  WP11's terrain. WP12 is the other: WP13 runs them on WP12's root.
- **No parity threshold is tuned.** If a control does not fail as it must, the metric comes back to this design.
  The three rows' thresholds come from [their rule](#what-the-three-rows-are-held-to-wp75) in one calibration
  run, and the median is never calibrated.
- **A tripwire that trips is investigated.** A record is of the commit being claimed, with its load.
- **No target stands in for another.** If Chrome or Instruments will not start, leave the item open and say so.

## Risks

1. **The frame does not fit.** Early sign: WP5's sweep. Fallback: lighter meshes or fewer props near the lookout,
   by regenerating; then a level-of-detail proposal to `CULLING`.
2. **Distant props shimmer under reconstruction.** Early sign: WP5's flythrough crops. Fallback: shorter placement
   distances per kind.
3. **Props are lit or hazed unlike the terrain.** Early sign: WP5's stills at low Sun. It is an integration defect
   for `ATMOSPHERE` or the forward pass, handled as above.
4. **A row falls back silently.** Mitigation: the resolved report and a control with one selection removed.
5. **Shared files move under the builder.** `scripts/run_v1_showcase.py` and the game's sources are edited by
   other modules. Integrate sequentially. After a rebase, rerun only what the script says failed.
6. **The built-in display is not free when WP8 is ready.** Its three attended items are done in one sitting, batched
   with other modules' attended items.

## Proof and builder handoff

- **Targets.** `mac-metal` on both recipes, and `chrome-webgpu`. The iPhone simulator is not a row.
- **Capture.** T2 engine capture on the Mac and in Chrome: `fixed` for stops, checkpoints and WP5's tick-by-tick
  motion, which on the Mac comes from the native route recorder; `realtime` for WP5.11's record and for motion
  from WP6 on. [Motion on a shared machine](#motion-on-a-shared-machine) says how each is produced and read.
  Frame records are taken with capture off.
- **Reaching the targets.** A Mac GPU run holds the `gpu` lock and a run that starts Chrome holds `chrome`. The
  project runs Codex with `danger-full-access`, so Chrome and Instruments start without an approval. A reviewer
  takes its own captures and never judges the builder's in place of them. If a reviewer cannot start a target,
  the review moves to Claude.
- **Attended setup.** Three items in WP8 need the built-in display unlocked and awake. The agent runs and reviews;
  the owner does nothing else. Console state is recorded and is never a pass condition elsewhere.
- **WP8 day sweep.** Exercise the sweep through native and browser capture on the selected exit root.
  Gather fixed stills ahead of the quiet sitting and use the sitting for real-time takes and capture-off timing.
- **Storage.** Scratch in `tmp/showcase-<work-package>/`; selected evidence in `.orchestrate/evidence/SHOWCASE/`.

## Open questions

- Whether Occlusion or Frustum is the exit scene's default. WP6's paired rows settle it.
- Whether the frame holds the refresh interval under the full exit configuration. WP7's records settle it
  first, then WP8.6's windowed takes. The remedy for a content-side miss is to regenerate the content.
- How long a day-cycle sweep runs, and what its captures may store. The exit scene has a solar-time control and
  no sweep yet. WP7 builds the sweep for its capture-off records, which store no images. WP8's real-time day-cycle
  takes run longer than T2's four-second case, so before the first one its builder writes the storage record
  [T2's design](../T2-CAPTURE/DESIGN.md) asks of a longer session: extent, duration, expected peak from the
  bytes WP5's takes measured for each frame, the excerpts kept and the expiry.

## The forest valley after the V1 exit (WP15 to WP17)

**WP15 and WP16 were dropped by the owner on 22 December 2026. WP17 stays parked.** Parked on 13 December 2026. The owner and another agent now build the forest valley showcase in
`/Users/ryannel/Workspace/valley-showcase` using Thrum's SDK.

### Accepting the external forest

The Thrum lead accepts the external game against the [forest valley milestone](../VISION.md) under decisions
2, 4 and 7. For the submitted game and engine revisions and asset pins, verify the correctness, lifecycle
and required oracle checks, a green Thrum `./dev check` and independent code and evidence review. Require a
clean-context reviewer's pass on the running scene with working weather, time of day and time-lapse controls.
Use [WP17.1 through WP17.4](DONE.json) and the forest display-refresh sitting below to judge the whole scene
and fresh presentations at display refresh on both native Mac and hardware Chrome. Either target left open
keeps the racer on hold.

On acceptance the lead records the dated milestone verdict in [SHOWCASE's log](LOG.md) with the revision pair,
pins and links to the checks, reviews and both presentation records. That entry authorises the
[dependency update](PLAN.md#releasing-the-racer). WP17 stays parked.

### Historical Thrum production plan

The former thrum-games integration and handoff follow.

The [5 December goal](../../design/NEXT-GOAL-FOREST-SHOWCASE.md) commissions a different running scene. WP15 adds the forest selection to the external showcase in thrum-games after GAME-SPLIT WP4. Its own manifest pins the ground, banks, placement, forest families, river chart, sky/weather profile, and camera route. The game composes public engine capabilities and owns composition and staging. Thrum holds the designs, evidence and small provider fixtures. Preserve the existing exit route and its exact roots for qualification.

WP15 opens on sunset at a river bend. Let the viewer walk from a shaded stand to a gap that reveals the sunlit ridge, approach the riffle at eye height and rise to a view over the canopy. Use the two TERRAIN compositions to frame an early owner digest, then refine the approach with the strongest sense of depth. Review the whole in motion. Judge the walk by the natural light of Red Dead Redemption 2's mountain forests. At eye height the viewer can follow the current around the bend and distinguish the riffle from the quieter pool. On the climb the distant crowns hold their shapes in motion. From the overlook successive forested slopes stay distinguishable through mist, as in Horizon Forbidden West's Sunwing panorama. Independently inspect both targets from those positions and from between them. The digest includes the launch command, route, build and exact asset pins. [Rockstar wildlife](https://www.rockstargames.com/reddeadredemption2/features/wildlife), [Horizon landscape](https://www.playstation.com/en-us/games/horizon-forbidden-west/pc/).

For the WP15 handoff, launch the local native and web packages from the recorded engine and external game revisions with only their staged content available. Follow each viewer's forest selection through the public loading API and record the content hash of the manifest it resolves. Both must match the game revision's forest pin. For the bank-to-overlook walk, compare each viewer's loaded product identities and verified content hashes with the closure declared for that target in the same manifest. A target-specific product has its own pin there. This comparison exposes a stale spruce family even if it looks convincing in both views.

WP16 adds the wildlife pins to the forest manifest and binds the viewer's edits through CREATOR to ENVIRONMENT. Red Dead Redemption 2's wildlife sets the reference for the deer and birds in the running forest. Each consumer uses the integration described in [the module list](../ARCHITECTURE.md#the-forest-valley-showcase). Select the approved sunset cloud form and a rights-cleared content closure for local native and web packages. Inspect the clear-to-rain transition, drying interval, low mist at sunrise, shafts across trunks, a deer reflected at the bank and birds crossing the cloud deck. Run the same day in time-lapse at a moving and a stationary viewpoint. If a cloud or wet surface fails the whole-look review, use its existing provider and send the defect to its owner. A heavy waterfall, the open-ocean gale and a racing course are separate scenes.

WP17 is the **forest display-refresh sitting**. Warm the complete local release, run full screen on the M3 Max built-in 120 Hz display and in hardware Chrome on the active display, log the actual refresh/mode, native or portable recipe, output and internal extents, governor history and workload. Use the full forest with pinned settings at representative worst views. Respect the existing 67% output-scale floor. Compare a repeatable bank-to-overlook traversal in fair, mist and rain with a stationary time-lapse into night. Use C12/T2 fixed and realtime imagery to review the look at 1×. Qualify cadence separately with capture off, present feedback and compositor/display timing correlated with distinct scene submissions. Inspect interval distributions and bursts. Where Chrome exposes compositor timing, identify the clock and its limits. A browser without an attributable presentation witness leaves that row open. Compare capture-on observer load separately. Retain revision pair, pins, routes, actual setting ranges, hitches and the reviewer’s whole-look verdict. Report implementation, correctness, visuals and measured device results separately in the maturity ledger. WP17 delivers the local showcase and releases the racer.

### The receiver chooses whether it reads the Ground band (WP18)

WP18 is built before WP15. WP15's commit `24f97675e` dropped the Ground band from every lit receiver's
environment products whenever the device has WebGPU's portable limits of 16 sampled textures and 12 uniform
buffers per stage. That broke [interface 7](../ARCHITECTURE.md#interfaces), in which a receiver inside the band
reads it at its own position: `metal_tall_fog_keeps_sun_attenuation_through_the_ground_band` in
`crates/thrum-clouds/tests/ground_band_gpu.rs` opens Metal on the Portable profile and reads a factor of 1.0
where the query gives 0.51. The test is right. The fix under
[defects found in another module's code](#defects-found-in-another-modules-code) had to keep that test true.

The device's limits don't decide the omission; the one receiver that cannot fit does.

- `SceneSurface::environment_products_with_cloud` binds the Ground band whenever the cloud field has one, on
  every device profile, as it did before `24f97675e`.
- A receiver whose own bindings, counted with the band's against the device's limits, exceed a per-stage limit
  asks for the same products without the band. Today that is only the river the forest declares: the mapped
  water surface with its mirror, caustics and foam. A water that fits with the band reads it.
- Standing film is outside WP18. The forest never declares it, and with foam it puts the wet-ground texture in
  the water's own field group, which makes 17 sampled textures against the limit of 16 even without the band
  (18 with it, so it never fitted portable limits under Ground weather). Freeing a water sampled texture for it
  is `WATERS`' concern, recorded in [the log](LOG.md).
- The water report says whether the surface reads the Ground band, so the omission is never silent.
- The chart records stay lent as storage under Ground weather, as `24f97675e` left them.

So on the Mac's native limits nothing changes, the Portable Mac row and Chrome get the band back on every
receiver that fits, and Chrome's forest river draws as it does at WP15's recorded takes. No test, tolerance or
exact comparison of `ATMOSPHERE`, `CLOUDS` or `WATERS` changes. The river surface in Chrome still takes direct
Sun unshaded by fog it lies in; giving it the band back means freeing a water binding, which is a proposal to
`WATERS` and `ATMOSPHERE` in [the log](LOG.md), not part of WP18.

### The riverbank weather and time-lapse run

In WP16 start at the riffle with a sheltered bank, an exposed patch and the canopy opening in view. Use the same scene pins, initial world state and effective edit ticks on both targets. Retain the viewer's edit sequence with the ordinary T2 takes.

| Viewer action | What to see in the running scene | What the reviewer traces |
|---|---|---|
| Hold sunset and move from the shaded stand into the opening. | The camera moves through mist while the Sun holds its angle. The direction of light agrees on the trunks, animal and river. | The light and cloud providers sample the held phase. The main and reflected views use the same committed endpoints. |
| Bring rain across the bend, then clear the sky. | Rain strikes the open bank and pool. Falling drops cease while the exposed bank still shines and stored water drains. | Follow one wet interval and the first source-off interval from ENVIRONMENT through exposure to PUDDLES and the drawn response. |
| Accelerate across midnight, jump to dawn, then resume ordinary time. | The sky, mist and forest lighting change together. Animals keep their positions across the jump and move into the next activity. The riffle keeps flowing. | Trace the day phase, the animal's root and the bank's water store immediately across the jump. The edit changes the phase once. Root motion and drainage advance only by the elapsed world ticks. |

Compare committed inputs at matching ticks across hosts. For the visual comparison use each host's submitted frame and interpolation endpoints. This lets a reviewer distinguish a stale weather input from a difference in how Metal and WebGPU draw the same state.

## The first release (WP19 to WP21)

Added 22 December 2026 for [the north star](../NORTH-STAR.md), which the owner adopted that day, and revised the same day after its design
review. This module owns what Thrum itself puts in front of visitors beside River Bend: two [teaching demos](../GLOSSARY.md#teaching-demo), the
licences and the [working-loop film](../GLOSSARY.md#working-loop-film). The figures below marked as calculated are in
[the planning proofs](../../../.orchestrate/evidence/SHOWCASE/design-proof/first-release/README.md).

### The two demos (WP19)

Each demo teaches one thing with two or three controls and a few sentences. Both are built from scenes of `examples/water`, in one package of
their own with one program, and a launch parameter names the demo. A long article with many small scenes was rejected for this release: it
would be several times the work and each scene its own download.

**Light on a lake** starts on the lake the weather passages use (`?passage=mist`), which has the mountains, the forest and the reflections the visual
battery reviews. It starts on the shore at first light, with the mist drifting. It isn't a passage: a passage holds or scripts the Sun, the mist and the
view, and here the visitor has them. The island's `?clouds=dawn-mist` was rejected as the start, because its scenery is plainer and its mist answers to hours of
cooling. `?walk=lake` is the same shore, but it refuses fog.

| Control | What it drives | Today |
|---|---|---|
| Time of day | The Sun's height and bearing together, along the scene's own orbit from low Sun to low Sun (`settings::place_sun`) | The orbit exists. The slider is added to this shore |
| Mist, from none to thick | The amount of the lake's own fog row, through `GroundState::set_targets` with the cooling response off | The engine call exists and the V1 game uses it. The slider is added |
| Look round | The view's bearing from where the visitor stands | `?walk=lake` has it. Added here |
| Moment | One choice of three, below | Added |
| Quality | `water.quality` | Other water scenes have it. Added here |

The mist slider starts to change the picture on the next tick and settles within two seconds over its whole range (calculated on the CPU model). The amount isn't
linear in how thick the mist looks, so the demo shapes the slider to feel even.

| Moment | Time of day | Mist | View |
|---|---|---|---|
| First light | Low Sun, rising | Thin and drifting | Toward the Sun, over water |
| Noon | The day's highest Sun, 60° | None | Down into the water and across it |
| Mist at dusk | Low Sun, setting | Thick | Toward the Sun, over water |

A moment sets the time, the mist and the view together, and the sliders then stand where it put them. The two low Suns are about 166° apart on
this orbit, so one view can't hold both. The builder turns the day's bearing, and may move where the visitor stands, so that each is seen across water.

The words can say that mist sends most of the light it scatters onward, so it glows toward the Sun, and that the bright path is many small wave faces, each
mirroring the Sun. The time and the mist are separate controls, so the words never say that the Sun clears the mist.

**A boat in the water** starts on the open, deep sea in a light wind with the launch under way, as the wake route sets it (`?foam=breeze&view=chase&speed=3`),
buoys included. The launch is driven as the passages drive it (`floating/scene/launch.rs`: its hull loads, bow entry and foam), because that is the one
the battery has reviewed and the wake route's is simpler. The lake was rejected for this demo. It is about 50 m by 88 m and 5.4 m deep, so at
6 m/s the boat would cross it in 15 seconds or less, and the boat would be near the speed at which shallow water changes a wake's angle by itself.

| Control | What it drives | Today |
|---|---|---|
| Wheel | How fast the launch's course turns, either way and through a full circle | The passages script the course and the wake route turns 90° at most. Added, through the same motor and hull forces |
| Throttle, 0 to 7 m/s | The speed the motor asks for | `craft.speed` exists on the wake route, to 15 m/s. Narrowed to the range the lesson needs |
| View: following, or beside the hull | Following stands high enough to show both arms of the wake. Beside the hull moves with it at the waterline, so the hull is still in the picture and the water runs past | Chase and side views exist on the wake route. Both are set again for this demo |
| Quality | `water.quality` | Exists on the wake route |

**The lesson is the change of angle.** At a slow speed the two arms leave at nearly the same angle however fast the boat goes. Open the throttle and they close
in. For a hull of this length, 5.3 m, the model gives:

| Speed | Half-angle of each arm (calculated) |
|---|---:|
| 3 m/s | 20.6° |
| 4.5 m/s | 17.9° |
| 5.5 m/s | 12.4° |
| 6 m/s | 10.0° |
| 7 m/s | 8.9° |

The model's source isn't the launch's exact load, so the picture decides the words. Measure the drawn angle from above at 3, 4.5 and 6 m/s before writing
them. If the drawn wake doesn't close in, that is a fault to report, and the words don't claim it.

**Look at the hull first.** The [shared findings](../../../.orchestrate/evidence/CLOUDS/visual-rounds/FINDINGS.md) say more than once that the launch skims, with
little water rising at the bow, and `WATERS` WP38's bow spray is outside the release. Judge that before building the page. The launch, its loads and its drawing are
in `examples/water`, where WP19 may fix them. A fault in the water crates goes to the lead for `WATERS`, under the north star's rule.

**What `examples/water` gains** is a way to build each of those two scenes with the Sun, the mist, the view and the helm supplied by
the caller. Its own routes, passages and captures draw as before. A control that would need new engine work beyond the tables is left out.

**The same lesson on both hosts.** The demo's words are a read-only row among its typed controls, so the words, the moments and the sliders have one source, and
the developer's rows (query counts, resolved quality) aren't declared.

| | In Chrome | On the Mac |
|---|---|---|
| Opened by | The demo's [release folder](../GLOSSARY.md#release-folder), in the [release page](../PLATFORM-RUNTIME-WEB/DESIGN.md#the-release-page-wp5) | `./dev scene` on the demo's package |
| The scene | The page's picture | The app's window |
| Words, moments and controls | Drawn over or beside the picture by a small part WP19 adds to the page, through its page object | The engine's control panel beside the window |
| Quality | The page's own choice | A row of the panel |

The panel gives a text row a fixed 540 by 500 points today. WP19 makes such a row fit its words, in `crates/thrum-controls/src/macos.rs` only.
The controls model doesn't change. Drawing the words inside the Mac picture was rejected, because the sky kit draws no interface there yet.

**Where the scene can't run,** the release page shows a poster and a [fallback film](../GLOSSARY.md#fallback-film), which the scene's owner supplies. WP19 makes both for each
demo, cut from the takes it records: a silent film of 10 to 20 seconds that shows the lesson happening, and one still from it.

**Speed.** WP19 measures its own demos under load. `BENCHMARKS` WP10 may finish before the demos exist and then measures the scenes they come from. In that
case the lead runs its command again on the pages, in a quiet window, and a miss there takes a kept place.

### Licences (WP20)

`docs/provenance/` records in prose what each module copied. What's missing is the other direction: from a folder about to be published back to the source and
licence of everything in it. Files a person can see in the folder are the smaller part, so the command reads four things:

| What is published | How it is found | How it reaches its source |
|---|---|---|
| Files of the folder: page, scripts, poster, fallback film | The folder itself | A record of that file, or the build step that wrote it |
| Cooked products, stored as `cas/<hash>` | The folder's store | The **cook list**: for each product its name, its hash and every source file read to make it, with their hashes. The cooker writes it beside the store. Today's manifest has only the name and the hash |
| Data inside the Wasm, such as the star catalogue, the night-sky profile and terrain meshes | The **build list**: every file the compiler read for this program. Cargo already writes it (the `.d` file beside the binary), and on the Mac build it names all of those | The file's path in the repository |
| Linked libraries | Cargo's dependency graph for this target and these features, with the vendored ones | The licence and notice files in each library's package |

Both lists are made by the build that made the folder and carry the Wasm's or store's hash, so a list from another build is refused. They stay
out of the published folder.

**A source record** is one row of `docs/provenance/sources.json`: the file's path and SHA-256, what it is, who made it and where it came from, its licence as an SPDX name, the
notice it requires, and for a generated file the program and inputs that made it. The prose stays for what a row can't say. A project outside this repository
keeps its own file of the same shape. REUSE's file headers were rejected, because they hold neither a source nor a hash.

- **Data needs a record; Thrum's own code doesn't.** Every file on the lists that isn't Rust or shader source needs one, embedded or not. Rust and shader source without a
  record counts as Thrum's own. WP20 reads `docs/provenance/` once and writes a record for each copied or translated code file on the demos' lists, so its notice is carried.
  Numbers typed into Rust source are code by this rule, and the command can't see where they came from.
- **Three answers.** *Refused*: something has no record, a file changed since its record, or a licence is share-alike or unknown. *Traced, not ready*:
  everything has a record, and rows whose terms only the owner can set are named as undecided. *Ready*: nothing is undecided. `check` fails only on the first.
  `ready` fails on the first two, and is what someone runs before publishing. It is expected to fail until the owner sets the terms.
- **It decides nothing.** Terms for the cloud volumes from Broadsides, and the licence Thrum's own pages carry, stay with the owner.
- **Where the item checks look.** The folders, their lists and the working-loop film are kept in `.orchestrate/evidence/SHOWCASE/WP20/` and `WP21/`, because Git doesn't
  hold them. `--release-demos` and `--release-film` read them there, compare them with the records in Git, and build nothing.

WP20 follows WP19, whose folders it checks. The cook list is a new file from `thrum-cook` and changes no product, key or manifest.

### The working-loop film (WP21)

`PLAY-REVIEW` WP1 to WP3 make the marker, the retained take and the side-by-side page, and they work in 2D first. The film shows them as they are.

- **The game** is the course of `examples/helm-course` as `PLAY-REVIEW` WP3 stages it. The example alone has no picture: WP3 adds a course screen in a scratch copy,
  with a baseline and a changed take, and WP21 films a copy of that.
- **How screens are recorded.** Engine capture sees neither a browser page nor an agent's session. The game and the review page run in Chrome and are recorded by the browser's
  own screencast. The agent's session is recorded as terminal text with its timings and played back in a page, recorded the same way. Neither needs a macOS permission.
  Filming real windows through macOS instead is an attended step that needs Screen Recording.
- **Its licence.** The film, its captions and any sound have source records, and it goes through WP20's command, so WP21 follows WP20.

### Proof of the first release

The demos are judged by using them, then by takes at 1440p. Release rounds of the visual battery cover both demos and River Bend.
