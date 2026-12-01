# GAME-SDK plan

A developer or an agent builds a 2D, a 3D or an online game in plain Rust against one documented crate.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-7-the-game-sdk)

Read [the game at a glance](DESIGN.md#the-game-at-a-glance), [the core](DESIGN.md#the-core),
[the reference](DESIGN.md#the-reference), [the worked examples](DESIGN.md#worked-examples),
[what a builder may change](DESIGN.md#what-a-builder-may-change)
and [the seam rulings](../ARCHITECTURE.md#seam-rulings-for-game-sdk) before any work package.

## Open for the user

- Assumption: SDK work packages never take a builder V1 is waiting for.
- Assumption: your yes to 3D collision queries brings camera pitch and a boom that avoids the level with it, as [that entry](DESIGN.md#camera-pitch-and-rigs) said.
- Assumption: the two engine modules your yeses need are `SIM-3D` and `AUDIO`, each planned by its own planner.
- Assumption: a pad works on the Mac and in Chrome. The phone stays touch alone in the first release.
- Assumption: you judge how a pad feels and how a game sounds once, in WP19, with a pad in hand.
- Assumption: [round 4's smaller additions](DESIGN.md#what-round-4-found), beyond the four you were told of, are wanted.
- Assumption: a save's kept entities come back under the kept parents they hung from, and a relic on a player's back comes back on the ground.
- Assumption: one terrain is drawn and stood on from one source, and a level may place things that are drawn and not solid.
- Assumption: in a 3D game, an edit that changes a mesh's or a terrain's shape waits for the game to be started again, and an edit to how it looks is redrawn at once.
- Assumption: a host with no window continues a saved run only through the standard lobby, reads its save once as it starts, and takes no save or restore asked for by a player's screen.
- Assumption: only a named function draws from `Random`. A closure or a function pointer that asks for it is refused with a message, because neither has a name that is the same in every build.
- Assumption: two functions that take `Random` may not share a name. The game is refused when it starts, and one is renamed.
- Assumption: a test's `game.run`, a save's capture and its condition draw what a scene's first run of that function draws at that tick, and are not counted.
- Assumption: a draw is the same in every build by one version of the compiler, and may differ under another version.
- Assumption: a checked game refuses a function pointer as a rule. A sketch and a test's `game.run` take one.
- Assumption: a phase's length is fixed before its enter functions run, so a `lasts` function cannot read what they set up.
- Assumption: a scene resumed from a save carries on its phase's clock and nothing else. The scene's own time, `Tick::in_scene()`, starts again, and a game that wants it kept saves it.
- Assumption: at a game's crate root only the module is named `rules`. The check refuses anything else of that name.
- Assumption: a separate rules library must have a Rust crate name distinct from the other targets linked into the game. The author can keep the dependency alias when renaming a conflicting game target.
- Assumption: a test, and a program Cargo built alone, are held to that name only when the check next runs.

## WP1 An agent writes a game's scenes, phases and rules in plain Rust against one crate, in the order they run, and proves them in an ordinary test with no window: done

[review](../../../.orchestrate/evidence/GAME-SDK/WP1-review.md)

## WP11 A game names a reusable thing, spawns it and variants of it, attaches one thing to another and takes a thing out of play: done

[review](../../../.orchestrate/evidence/GAME-SDK/WP11-review.md)

## WP20 A game's rules check passes however busy the Mac is, and its tests stop rebuilding the engine on every run: done

[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP20/check-fixed-items.json)

## WP2 A crowd of 10,000 written on the SDK, steered by four players, steps identically on the Mac, in Chrome and on the iPhone simulator, and costs what the hand-written crowd does: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP2-review.md)

## WP21 Linked game fixtures run within the fast test budget: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP21-review.md)

## WP12 A platformer's hero runs, jumps and lands on a level loaded from a file, proved with no window: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP12-review.md)

## WP22 Compile-error fixtures keep reporting their diagnostics as the Cargo build directory grows

The two `workspace-tests` failures on `aa91bae15` occurred before rustc could read the game
source. Clearing the target made room in the argument list for the next run. Apply the
[fixture compiler fix](DESIGN.md#compiler-arguments-for-compile-error-fixtures-wp22) before
resuming WP3. Exercise the merge runner's per-unit layout in test-owned scratch so the regression
check can run against a fresh checkout and leave concurrent Cargo builds alone.

## WP3 A small 2D game runs on the Mac and in Chrome from one command, pauses, and an agent gets a picture of it without a screen

Resume `build/game-sdk` at `4d46734eea74` from the [builder's handoff](../../../.orchestrate/evidence/GAME-SDK/WP3-handoff.md).
Once [RENDER-2D WP7](../RENDER-2D/DESIGN.md#3-sprite-rows) lands, route Skylark's cooked hero through the
retained world row. For WP3.10, trace the published pair and host alpha from the frame function to the GPU draw.
Mark the hero for picture transforms at extraction. Submit its selected frame and picture-local appearance,
including flash colour and amount, scale and offset, through WP7. WP3.10 follows the SDK's flash across a
dropped picture and checks the restored geometry and black marking after expiry.
Refresh the affected Mac, Chrome and offscreen T2 captures. Keep the record drivers with the module's evidence.

## WP4 A small 3D game with the sky, the Sun, textured models that move and tuning sliders runs on the Mac and in Chrome

Example B and [seam ruling 8](../ARCHITECTURE.md#seam-rulings-for-game-sdk) distinguish the rule's
turn between ticks from the decorative turn applied for a picture. The existing starter, stones and
lighthouse supply the authored scenes and parameter files. Their SDK versions live beside them until
WP10. WP12 supplies the shared settings resource. WP4 brings panel edits to it through tick admission.

For WP4 and WP6, follow [WP21's fixture rules](DESIGN.md#linked-game-fixtures-run-within-the-fast-test-budget-wp21).
Keep CPU guards in the existing `thrum::it` target. Build linked game fixtures before Nextest times
them, isolate incompatible declarations and use the smallest game that distinguishes the outcomes.
Only compiler diagnostics need the compiler inside a test. Advance ticks, input and frame time explicitly.
Keep captures and timing records in the work package's evidence.

## WP6 A game shows a status display, a menu and a modal choice, worked by key, pointer and touch

WP3 supplies the play context, pointer capture and solo pause. [GAME-UI WP4](../GAME-UI/DESIGN.md)
supplies focus, hit testing and input routing for the submitted layout. Use example E's card loop
for the live insertion in WP6.7. Offer A, B and C from the start. First declare only A and B, then
insert C between them while B has focus. Use the windowless roster to exercise a returning player's
hand. WP5 covers the network connection, WP7 the phone shell and WP15 the pad.

## WP13 A game saves a run with the things in it and resumes it from its title screen, keeps each player's own progress, and a recorded run replays in a test

## WP5 The crowd is hosted on the Mac and joined from Chrome and a second Mac process through the standard lobby, and no rule changed to allow it

## WP14 A small 3D game is hosted on the Mac and joined from Chrome, and each player's own character answers at once

## WP7 A game made with the SDK plays on the iPhone simulator

## WP15 A game is played with a gamepad on the Mac and in Chrome: its sticks, buttons and triggers do what the keys do, a menu is worked by pad, prompts show the pad's own buttons, and the pad rumbles

## WP16 A 3D character walks over hills, climbs steps, is stopped by walls and sees along a ray, proved with no window, and answers at once in a match

## WP17 A third-person 3D game on the Mac and in Chrome: the ground drawn is the ground stood on, the camera looks up and down and keeps out of the hillside, and the starter's rock stops the ball

## WP18 A game has sound on the Mac and in Chrome: a hit is heard where it happens, a thing hums while it exists, music changes with a cross-fade, and the player sets the volumes

## WP8 A newcomer builds a 2D game, a 3D game and an online game from the guides alone

## WP19 The owner plays a 2D game and a 3D game with a pad in hand and the sound on, and says what is wrong

## WP9 The showcase is written on the SDK, and passes the V1 exit check from the games repository

## WP10 The SDK is the one way to make a game: the old kit is gone and the engine's guides point at it
