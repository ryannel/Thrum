# North star: a draft for the owner

**This is a draft for you to decide on, written 22 December 2026. Nothing here is decided.** No plan, order or hold
has changed because of it. The five sections take about ten minutes. The appendix is for looking things up.

## The short answer

- **Show the valley.** The first release is River Bend, your valley showcase, as a walk in Chrome on your website and
  on the Mac, with two small teaching demos beside it: light and mist over a lake, and a boat moving water.
- **Fix the list at 32 work packages**, plus eight kept places for work nobody has planned yet. The other 285 wait.
- **Aim for Friday 22 January 2027.** The best case is 15 January, and 5 February if speed proves hard.
- **Speed is the biggest risk, not looks.** When it was last measured, in mid-December, River Bend ran at about
  10 to 16 frames a second on a busy Mac.
- **The river, cloud and air work it needs is on hold.** The date assumes you answer section 4 by 23 December.

"Done in a month" is realistic for this release and not for the whole list. Thrum finished 128 work packages in the
eight days from 15 to 22 December and added 142.

## 1. What the first release should show

| Candidate | For it | What it would leave out |
|---|---|---|
| **The valley, with two teaching demos** (recommended) | It is already Thrum's best picture, and it runs in Chrome. The demos reuse scenes that already look strong. It serves your stated purpose, teaching demos first and games after. | The racer, people, crowds, furnished interiors, 3D physics, baked lighting, online play and a finished 3D game SDK |
| The racer | It would be the most fun and the best proof that Thrum makes games. | The valley's close detail and the teaching demos. It has a design and no game yet, and its engine work waits behind the valley by your 5 December decision. |
| Teaching demos alone | They are the quickest to finish. | Any sense of a place. Visitors would see good fragments and no proof that they work together. |

The release has four parts:

1. **River Bend.** Walk both banks at sunset, change the weather and the hour, and run time-lapse. Deer and hawks
   appear across the river.
2. **Light on a lake.** Move the Sun and the mist, and see why the picture changes.
3. **A boat in the water.** Steer, and see how the hull makes its wake.
4. **A short film of the working loop.** A designer copies a marker from a moment of play and an agent finds the same
   frame. It uses a small 2D game, because the marker tools work there first.

### What is weakest today

I looked at still frames from the battery's latest round (`player-02`) and read its findings. I didn't watch the
videos, and only one reviewer has.

1. **Speed.** River Bend managed 10 to 16 frames a second on the Mac at 1280 × 720, and 9 in Chrome while recording.
   Its process took 4.65 GiB on the Mac. The machine was busy and the engine has changed since, so measure it again
   first.
2. **Rain.** Drops fall but don't visibly land, and it scores 4 out of 5 for harm.
3. **The waterline.** A straight cut crosses the river when the eye dips to the surface, also 4 out of 5. It was the
   worst defect in round 1 and is still second after ten more rounds.
4. **People and animals.** The walker is a jointed mannequin. The release shows no people, and keeps animals at a
   distance.
5. **Close ground and interiors.** The valley's own notes say the bank looks too smooth. Rooms are bare boxes, so none
   is shown.
6. **The battery doesn't include River Bend.** The scene we would publish isn't yet the scene we test.

## 2. What is needed first

"Judged by eye" means that a reviewer must accept how it looks in motion. That is 21 of the 32. No package here
depends on one marked later, by the dependencies the plans declare.

| Module | Needed for the first release | Why |
|---|---|---|
| `RIVERS` | WP16, WP17, WP18, WP19 | The river must read as flowing water at walking height and keep a playable speed. |
| `WATERS` | WP36, WP43, WP47, WP48, WP49, WP50, WP51, WP53 | They give reflections, clean edges at rocks and quality presets, and cut the cost of the river and the boat's wake. |
| `ATMOSPHERE` | WP24, WP27, WP28 | Mist is what makes the valley, and these keep it moving at an affordable cost. |
| `CLOUDS` | WP29, WP54, WP55 | They make the present sky cheaper without changing its look. |
| `VEGETATION` | WP5, WP13, WP15, WP16, WP17, WP18 | The forest costs less when still, leaves let sunlight through, and plants and litter sit on the ground. |
| `PUDDLES` | WP10 | It makes rain land, the battery's top finding. It stays with the battery's Codex session. |
| `FOREST-ASSETS` | WP6 | It gives the deer and hawk a full set of movements. |
| `FAUNA` | WP3 | It gives the valley a herd that drinks, startles and hides. |
| `POST-PROCESS` | WP1 | Sunlight on water needs its glow, and this is already waiting for review. |
| `CONTENT-LOOP` | WP13 | Scenes stop reserving far more memory than they use, which matters in a visitor's browser. |
| `PLAY-REVIEW` | WP1, WP2, WP3 | They are the marker and the comparison page that the film shows. |

**Eight kept places.** Five jobs have no work package, and the first may need several:

1. Measure River Bend and both demos on a quiet Mac, then fix the largest costs.
2. Fix the waterline cut.
3. Move River Bend onto the release engine, with its weather, time-lapse and animals. This is your valley project's
   work.
4. Build the website pages: loading, download size, a quality choice, and a video for browsers that can't run it.
5. Check the licences of everything published.

**Everything else is later**, 285 work packages. The [appendix](#appendix-everything-marked-later) lists them by module
with a reason for each.

## 3. The order and the date

| Step | Work, side by side within a step | Expected |
|---|---|---|
| 0 | You decide section 4. Measure speed on a quiet Mac. | 23–24 December |
| 1 | `RIVERS` WP16 · `WATERS` WP36, WP53 · `CLOUDS` WP54 · `ATMOSPHERE` WP28 · `VEGETATION` WP5 · `PUDDLES` WP10 · `FOREST-ASSETS` WP6 · `POST-PROCESS` WP1 · `CONTENT-LOOP` WP13 · `PLAY-REVIEW` WP1 | by 28 December |
| 2 | `WATERS` WP49, then `RIVERS` WP17, WP18 · `CLOUDS` WP55, WP29 · `ATMOSPHERE` WP24 · `VEGETATION` WP13, WP15 · `FAUNA` WP3 · `PLAY-REVIEW` WP2 | by 3 January |
| 3 | `WATERS` WP50, WP51, WP43 · `ATMOSPHERE` WP27 · `VEGETATION` WP16, WP17, WP18 · `PLAY-REVIEW` WP3 | by 7 January |
| 4 | `RIVERS` WP19, the full walk at playable speed · `WATERS` WP47, WP48 | by 9 January |
| 5 | Release rounds of the visual battery on the three scenes, with fixes. The website pages are built alongside. | 9–20 January |
| 6 | You look, then publish. | 20–22 January |

**How the date is worked out**

- The overall pace is 16 work packages a day, but only 28 of those 128 were judged by eye, or 3.5 a day. At that pace
  the 21 here take six days if nothing waits.
- They do wait. The longest chain is eight packages through water and rivers: `WATERS` WP36, WP53, WP49, `RIVERS`
  WP17, WP18, `WATERS` WP50, WP51, `RIVERS` WP19. More builders don't shorten it.
- Visual packages finished in December took at most about a day each, with a few exceptions. I allow two days each
  for this chain, because some get stuck: only 22 of the last 60 passed their first review, and water has averaged
  more than two failed reviews a package.
- I allow 11 days of release rounds. The battery ran 11 rounds in a day, so rounds are quick, but fixing one defect
  often uncovers another.

**When the look is finished.** Two rounds in a row, each with two independent reviewers, find nothing of impact 3 or
more in the three scenes, on the Mac and in Chrome, and the speed target holds.

**Assumptions**

- The holds in section 4 are lifted by 23 December.
- Release work gets builders, reviews and the graphics lock first.
- Model quota lasts over the holidays.
- You and your valley agent have time for the River Bend work. It isn't in Thrum's pace.
- The cloud and water packages were written before the latest Codex work on the same code. Each needs a short check
  that it is still wanted before it starts.

**Checkpoint, 5 January.** If River Bend can't hold 30 frames a second in Chrome by then, make the walk smaller. If
that isn't enough, publish the lake and boat first and let the valley follow.

## 4. Decisions only you can make

1. **What is in the release?** I recommend the valley and the two demos, with the racer next.
2. **How fast must it be?** I recommend a steady 60 frames a second on this Mac, natively and in Chrome, never below
   30, at a quality you accept. Full-screen 120 Hz stays a later goal. This would be easier than the forest milestone's
   "display refresh", so the milestone would stay open and the racer's engine work would stay behind it until you say
   otherwise.
3. **Can it ship before the 3D game SDK?** I recommend yes. River Bend already runs on the engine directly. Waiting
   would add over 20 packages in one queue. The cost is that outsiders couldn't yet build their own valley with the
   SDK.
4. **Which holds are lifted?**

   | Hold | Recommendation |
   |---|---|
   | Rivers: WP16 to WP19, since 15 December | Lift all four. |
   | Waters: all open work, since 15 December | Lift for the eight packages in section 2 and keep the rest. |
   | Clouds: the whole module, since 16 December | Lift for WP29, WP54 and WP55. Keep the sunset and sky-form work on hold, and judge the sunset in River Bend. |
   | Atmosphere: the whole module, since 16 December | Lift for WP24, WP27 and WP28. |
   | Particles: WP1 | Keep. Rain doesn't need it, and the boat's wake can ship without extra spray. |
   | Parked wildlife: `FOREST-ASSETS` WP6 and `FAUNA` WP3 | Reopen both. |

   Rivers, Waters, Clouds and Atmosphere were held for your own Codex sessions. Your routing on 22 December gives
   Codex only the visual battery, so I recommend that ordinary builders take the released packages. The battery
   session keeps `PUDDLES` WP10 to WP14 and `ANIMATION` WP22, and the two agree on shared files first.
5. **What if the animals don't pass?** I recommend two failed reviews as the limit. After that, use the deer and hawk
   that already passed, kept across the river.
6. **What should be dropped, not deferred?** I recommend these 19:
   - **The old desert scene's rock:** `SHOWCASE` WP12, WP13 and WP14. That scene has done its job.
   - **Thrum's own copy of the valley:** `SHOWCASE` WP15 and WP16, `TERRAIN` WP3, `VEGETATION` WP4, and
     `FOREST-ASSETS` WP7 and WP8. Your valley project replaced it. `SHOWCASE` WP17 stays, because the racer's work
     points at it.
   - **Seven separate cloud timing records:** `CLOUDS` WP25, WP30, WP31 and WP33 to WP36. Time the whole scene
     instead. `CLOUDS` WP17 and WP27 would need rewording, because they read those records.
   - **The waterfall:** `RIVERS` WP6 and WP11. It failed repeatedly, and no planned scene needs it.
   - **A timing study of our own checks:** `GATE-TIME` WP5. `REPO-RULES` WP3 would stop waiting for it.
7. **May we publish, and under what terms?** Hosting the pages needs your go-ahead. The cloud library copied from
   Broadsides carries an owner-only licence, so if a published scene uses it, you need to say on what terms. I
   recommend settling this by 8 January.
8. **Do you accept the rule below?** I recommend yes, starting the day you fix the contents.

## 5. A rule so the release stops growing

> **The release has 40 places: 32 named and eight kept. Something new comes in only when something of the same size
> moves to later, and you approve the swap.**

- **Defects are not requests.** A crash, or a battery finding of impact 4 or 5 in a release scene, is fixed without a
  swap. It uses a kept place if it needs its own work package.
- **Lower findings wait** unless they fit inside a package already open.
- **Other requests go on one list** that you read once a week. Nobody plans them before the release.
- **Planners stop detailing later work** until the release. New plans added 142 work packages in eight days.
- **Spare builders may take later work that is already planned**, but never ahead of release work.
- **Report one number each day:** how many of the 40 places are still open.

## Appendix: everything marked later

285 work packages: 197 open and 88 only outlined, which are marked with a star. "Drop" means that section 4 recommends
dropping it. Packages being built or reviewed now should finish.

| Module | Later | Why it can wait |
|---|---|---|
| `ANIMATION` | WP5–WP7, WP9, WP10, WP13, WP14, WP22, WP15*–WP21* | The release shows no people. WP13 is in review, and WP22 stays with the Codex session. |
| `APPLE-PRESENTATION` | WP17, U2, U3, WP31* | Full-screen 120 Hz and engine-library upkeep come after a steady 60. |
| `ATMOSPHERE` | WP32* | It lights mist inside rooms, and no room is shown. |
| `BENCHMARKS` | WP2, WP3, WP4*–WP8* | They measure the tools and compare engines, which visitors don't see. |
| `CLOUDS` | WP12, WP17, WP22, WP27, WP32; drop WP25, WP30, WP31, WP33–WP36 | The sky already carries the scene, and its sunset is judged in River Bend. |
| `CONTENT-LOOP` | WP10, WP14–WP23, WP27*–WP32* | River Bend streams its own small area, so large streamed worlds can wait. |
| `COOKED-DRAW` | WP4, WP10, WP11, WP12* | Layered ground and per-character surface detail wait on the game SDK queue. |
| `CULLING` | WP5 | It reports what was skipped and speeds nothing up by itself. |
| `DEFORMABLES` | WP2, WP3, WP4*, WP5* | No rope, cloth or soft body is shown. |
| `DYNAMICS-3D` | WP4–WP8, WP9*–WP12* | 3D physics is valuable and isn't in these scenes. |
| `FOREST-ASSETS` | drop WP7, WP8 | The valley project makes its own ground and trees. |
| `GAME-SDK` | WP4, WP8–WP10, WP14, WP16, WP17, WP19, WP35, WP47–WP89, WP93–WP96, WP98, WP100–WP102, WP107–WP112, WP116, WP36*–WP41*, WP44*, WP113*, WP118* | The valley doesn't need the 3D SDK to ship. WP47 and WP100 are being built and should finish. |
| `GAME-SDK-3D` | WP1–WP4, WP5*–WP27* | Starter games and the five proving scenes follow the SDK. |
| `GAME-SPLIT` | WP5 | It is a renaming job. |
| `GAME-UI` | WP8, WP9, WP10* | Game title cards, world text and languages aren't needed on a web page. |
| `GATE-TIME` | drop WP5 | It only measures our own checks. |
| `HOST` | WP6 | Recovering a crash report helps developers more than visitors. |
| `LIGHT-BAKING` | WP3, WP4*–WP6* | The valley is lit live. WP3 is in review and should finish. |
| `LIGHTING` | WP4–WP6, WP7*–WP17* | Rooms, polished floors, cloth and glass aren't shown. WP4 is being built and should finish. |
| `MATCH-HOSTING` | WP4, WP5 | Online hosting is parked by you. |
| `NAVIGATION` | WP5, WP6 | The herd uses routes that already work. |
| `NPC` | WP7, WP8, WP9 | Crowds, rival craft and swarms aren't shown. |
| `PARTICLES` | WP1, WP2 | Rain has its own method, and extra spray can follow. |
| `PLATFORM-RUNTIME-MAC` | WP13–WP16, WP22 | They tidy how our own test runs use the display. |
| `PLAY-REVIEW` | WP4*–WP8* | Variants, balance reports and a free camera build on the first three. |
| `PLAYTEST` | WP3, WP4, WP5*–WP9* | Automated players suit games, not a walk. |
| `POST-PROCESS` | WP2–WP6 | Lens blur, motion blur, exposure changes and grading aren't essential here. |
| `PUDDLES` | WP11–WP14, WP15* | The Codex session keeps building WP11 to WP14, and the release takes what is ready. |
| `RAY-TRACING` | WP11 | It supports lit rooms in Chrome. |
| `RENDER-2D` | WP17 | It is for 2D games. It is being built and should finish. |
| `REPO-RULES` | WP3, WP4 | Housekeeping. |
| `RIVERS` | drop WP6, WP11 | No planned scene has a waterfall. |
| `SCENE-VIEWS` | WP6 | It is an inspection aid for reflections. |
| `SESSION` | WP11 | It is for online physics. |
| `SHOWCASE` | WP17; drop WP12–WP16 | The valley project replaced these. |
| `SIM-3D` | WP6, WP7, WP8* | Cars, guided courses and pushed crates belong to later games. |
| `SPLIT-SCREEN` | WP1–WP6 | All of it is for the racer. |
| `T2-CAPTURE` | WP6 | It is an inspection aid. |
| `TERRAIN` | WP4, WP6*; drop WP3 | WP4 waits on layered ground from the SDK queue. WP3 dresses the replaced copy of the valley. |
| `V1-FRAME-COST` | WP10 | It belongs to full-screen 120 Hz. |
| `VEGETATION` | WP6–WP8, WP10, WP23, WP22*; drop WP4 | Bark relief and per-branch wind need new asset formats first. |
| `WATERS` | WP11, WP20, WP30, WP35, WP37–WP40, WP42, WP44–WP46 | Surf, gales, spray, tides and night water aren't in the release scenes. |
