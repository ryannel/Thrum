# GAME-SDK-3D plan

3D starters, cameras, workflow trials and the five proving scenes on the public Game SDK.
[Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[ownership and collision rules](DESIGN.md#ownership-and-how-builders-in-game-sdk-and-game-sdk-3d-work-at-once) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics)

## Open for the user

- Assumption: starter templates live in their own `tools/thrum-cli/templates/<starter>/` folders and proving scenes keep their genre rules local, adding no genre-specific types to `thrum`.

## WP1 A marked failure of the 2D stack is replayed with the friction changed

Brief label H1 (was `GAME-SDK` WP124). Leave `examples/bodies-sdk` (`SIM-2D`) and `crates/thrum-review` (`PLAY-REVIEW`) untouched: put the CPU test in `crates/thrum/tests/stack_friction_replay.rs` (testing strict `T0902` refusal on `Game::trace_input` alongside permissive changed-rule replay on `Game::play_recording`), and run the Mac (`WP1.2`) and Chrome (`WP1.3`) marker-and-friction trials in a scratch SDK game pinned via `THRUM_SOURCE_URL`, capturing paused step-by-step T2 `fixed` sequences through `thrum mcp` (`experiment` / `picture`) without waiting on `PLAY-REVIEW` WP3.

## WP2 An old save loads after an asset was renamed, and a save that cannot load is kept

Brief label U3 (was `GAME-SDK` WP137). After `GAME-SDK` WP13, WP48 and WP50. Put new rename-migration helpers in `crates/thrum/src/save/rename.rs` with narrow hooks in `src/save.rs` (`SlotBytes::read_at` and fault-injected background writer seam) and `src/content.rs` (a pure, `Mutex`-free retired `Id<T>` remap usable in `src/rules.rs`), update `docs/sdk/saves.md`, and run `python3 scripts/sdk_book.py write` right before `./dev check` (and after any rebase).

## WP3 An agent starts a first-person walk from the public docs alone

Brief label G1 (was `GAME-SDK` WP122). Add first-person eye framing in `crates/thrum/src/frame/camera3d_follow.rs` (hooking `Camera3d` after `GAME-SDK` WP17), the `first-person` template under `tools/thrum-cli/templates/first-person/` with `NAMES` / `create` dispatch in `tools/thrum-cli/src/template.rs` (after `GAME-SDK` WP4) and `tools/thrum-cli/tests/first_person_template.rs`, and `docs/sdk/first-person.md` appended to `docs/sdk/README.md` without altering `GAME-SDK`'s core-template count prose; then commission a fresh subagent outside the checkout with only the installed `thrum` binary.

## WP4 A follow camera gets through a doorway, shortens at a wall and recovers

Brief label K1 (was `GAME-SDK` WP127). Extend `crates/thrum/src/frame/camera3d_follow.rs` and `docs/sdk/cameras-3d.md` on `GAME-SDK` WP17's `Camera3d` (keeping pending camera cuts latched across unsubmitted pictures until the first submitted picture under `C07`), regenerating `llms.txt` and `llms-full.txt` via `scripts/sdk_book.py write`.

## WP28 A first-person game holds something close to the eye, tilts its view with a kick and lights the place with a flash

After `WP3`, `PARTICLES` WP3.

## WP29 An agent sees one model in the game's own light without building the game around it

After `GAME-SDK` WP4, `GAME-SDK` WP62.

## WP5 A game sequences a camera rail, a focus change, a cut and the return to the player

Brief label K2 (was `GAME-SDK` WP128). After `WP4`, `GAME-SDK` WP62.

## WP6 An architecture starter has daylight outside, a room inside and materials to swap

Brief label G5 (was `GAME-SDK` WP130). After `WP3`, `LIGHTING` WP2, `LIGHTING` WP5.

## WP7 A strategy starter selects a group, sends it round an obstacle and reports a blocked order

Brief label G7 (was `GAME-SDK` WP132). After `GAME-SDK` WP4, `GAME-SDK` WP35, `NAVIGATION` WP7, `NPC` WP2.

## WP8 A fresh agent builds a patch from an instance list, a placement rule of its own and raw geometry

Brief label W1 (was `GAME-SDK` WP121). After `GAME-SDK` WP57, `GAME-SDK` WP58, `GAME-SDK` WP59, `GAME-SDK` WP71.

## WP9 The outdoor starter has sky, Sun, moving cloud, a river, rain and wet ground, and a game changes the weather in a line

Brief label G2 (was `GAME-SDK` WP123). After `WP3`, `GAME-SDK` WP70, `ENVIRONMENT` WP1, `ENVIRONMENT` WP2.

## WP10 A path and a spur are cut across a tile border, a bank is repainted, and one change is undone

Brief label W4 (was `GAME-SDK` WP125). After `WP8`, `GAME-SDK` WP87, `TERRAIN` WP5.

## WP11 The patch becomes an open-world starter: a cut tree is put back and a failed walk is explained

Brief label G3 (was `GAME-SDK` WP126). After `WP3`, `WP8`, `GAME-SDK` WP78, `GAME-SDK` WP81, `GAME-SDK` WP82.

## WP12 A physical car is driven round a short course under two steering laws

Brief label G6 (was `GAME-SDK` WP131). After `DYNAMICS-3D` WP6, `DYNAMICS-3D` WP11.

## WP13 A line is spoken with captions in the chosen language, and a missing recording falls back to text

Brief label S5 (was `GAME-SDK` WP135). After `AUDIO` WP7, `GAME-UI` WP10.

## WP14 A controller is rebound, pulled out mid-choice and plugged back in on another seat

Brief label U2 (was `GAME-SDK` WP136). After `GAME-UI` WP10, `GAME-SDK` WP15, `GAME-SDK` WP49.

## WP15 A game picks a graphics preset the device can afford and shows the choice

Brief label U7 (was `GAME-SDK` WP138). After `BENCHMARKS` WP6, `GAME-SDK` WP27.

## WP16 An adventurer climbs a ladder, swims and gets back onto a ledge

Brief label A4 (was `GAME-SDK` WP133). After `ANIMATION` WP20, `SIM-3D` WP4, `NAVIGATION` WP4.

## WP17 A third-person starter climbs, reaches and turns in a tight place

Brief label G4 (was `GAME-SDK` WP129). After `WP4`, `WP3`, `ANIMATION` WP20.

## WP18 A footfall, a hit and an explosion each fire their effect and sound once

Brief label E5 (was `GAME-SDK` WP134). After `PARTICLES` WP3 and WP4 and later E3 and E4, `ANIMATION` WP7, `GAME-SDK` WP35.

## WP19 A fallen character gets up, face up or face down, once it has room

Brief label H14 (was `GAME-SDK` WP139). After `ANIMATION` WP16, `SIM-3D` WP8, `DYNAMICS-3D` WP6.

## WP20 A character walks through a broken wall and round its rubble, and a reloaded save blocks the same way

Brief label H25 (was `GAME-SDK` WP140). After `DYNAMICS-3D` WP12, `DYNAMICS-3D` WP6.

## WP21 The fixed parts of a small settlement are baked while its trees, sky and weather stay live

Brief label I14 (was `GAME-SDK` WP141). After `LIGHT-BAKING` WP6, `BENCHMARKS` WP7, `WP8`.

## WP22 A wall broken in a streamed village lets light in at once while a bake is pending

Brief label I16 (was `GAME-SDK` WP142). After `BENCHMARKS` WP7, `DYNAMICS-3D` WP12, `CONTENT-LOOP` WP17.

## WP23 The Journey: a walk from a forest river to a ridge and back through changed weather

Brief label Q1 (was `GAME-SDK` WP143). After `WP9`, `WP11`, `CONTENT-LOOP` WP29, `PLAY-REVIEW` WP8.

## WP24 The Tavern: in from the rain, a door shut, past fire, cloth, wet wood and glass

Brief label Q2 (was `GAME-SDK` WP144). After `WP6`, `LIGHTING` WP8, `ATMOSPHERE` WP32, `COOKED-DRAW` WP11, `LIGHTING` WP16, `LIGHTING` WP17, `AUDIO` WP8, held `PARTICLES` E1.

## WP25 The Adventurer: a climb, a reach, a swim, a fall down steps and getting up in a doorway

Brief label Q3 (was `GAME-SDK` WP145). After `WP17`, `WP16`, `WP5`, `PLAY-REVIEW` WP8, `WP19`.

## WP26 The Workshop: a crate on a hung platform, a load swung through a wall and a fast ball at the stack

Brief label Q4 (was `GAME-SDK` WP146). After `DYNAMICS-3D` WP9, `DYNAMICS-3D` WP8, `DEFORMABLES` WP2, `WP20`, `PLAYTEST` WP9.

## WP27 The Battlefield: hundreds through a choke point under fire, with a delayed peer

Brief label Q5 (was `GAME-SDK` WP147). After `WP7`, `PLAYTEST` WP7, `WP18`, `AUDIO` WP10, `NPC` WP6, `GAME-SDK` WP14, `ANIMATION` WP16, `WP20`, `SESSION` WP11.
