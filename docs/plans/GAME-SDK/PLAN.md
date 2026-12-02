# GAME-SDK plan

A developer or an agent builds a 2D, a 3D or an online game in plain Rust against one documented crate.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-7-the-game-sdk)

Read [the game at a glance](DESIGN.md#the-game-at-a-glance), [the core](DESIGN.md#the-core),
[the reference](DESIGN.md#the-reference), [the worked examples](DESIGN.md#worked-examples),
[what a builder may change](DESIGN.md#what-a-builder-may-change)
and [the seam rulings](../ARCHITECTURE.md#seam-rulings-for-game-sdk) before any work package, and from WP23
[what the first outside game asked for](DESIGN.md#what-the-first-outside-game-asked-for).

## Open for the user

- Assumption: SDK work packages never take a builder V1 is waiting for.
- Assumption: your yes to 3D collision queries brings [camera pitch and a boom that avoids the level](DESIGN.md#camera-pitch-and-rigs).
- Assumption: your yeses need two engine modules, `SIM-3D` and `AUDIO`.
- Assumption: a pad works on the Mac and in Chrome. The phone stays touch alone.
- Assumption: you judge how a pad feels and how a game sounds once, in WP19.
- Assumption: [round 4's smaller additions](DESIGN.md#what-round-4-found) are wanted.
- Assumption: a save's kept entities come back under their kept parents, and a relic on a player's back comes back on the ground.
- Assumption: a terrain is drawn and stood on from one source, and a level may place things that are drawn and not solid.
- Assumption: in 3D, an edit to a mesh's or a terrain's shape waits for the next start, and an edit to its look is redrawn at once.
- Assumption: a host with no window continues a saved run only through the standard lobby, reads its save once as it starts, and takes no save or restore from a player's screen.
- Assumption: only a named function draws from `Random`. A closure or a function pointer that asks is refused.
- Assumption: two functions that take `Random` may not share a name. The game is refused when it starts.
- Assumption: a test's `game.run`, a save's capture and its condition draw what a scene's first run of that function draws at that tick, and are not counted.
- Assumption: a draw is the same in every build by one version of the compiler, and may differ under another.
- Assumption: a checked game refuses a function pointer as a rule. A sketch and a test's `game.run` take one.
- Assumption: a phase's length is fixed before its enter functions run, so `lasts` cannot read what they set up.
- Assumption: a scene resumed from a save carries on its phase's clock only. `Tick::in_scene()` starts again.
- Assumption: at a game's crate root only the module is named `rules`.
- Assumption: a separate rules library needs a crate name distinct from the game's other linked targets.
- Assumption: a test, and a program Cargo built alone, are held to that name only when the check next runs.
- Assumption: the 3D work packages come after the 2D and online ones the swarm game needs. WP4 is parked until `RAY-TRACING` WP6 and `MESH-SHADING` WP3 are Done.
- Assumption: nothing is published. The package would be `thrum-engine`, still `thrum` in a game's code, because `thrum` on crates.io is someone else's. Publishing and the licence are yours.
- Assumption: a game from crates.io runs on the released wgpu crates. The Mac's cooked shaders and pipeline archive need a feature and two patch lines, which every template writes. The other course is publishing our patched wgpu copies.
- Assumption: the command is `thrum`. `cargo play` stays an alias in the engine's checkout until WP10.
- Assumption: code hot reload is a rebuild and a restart that keeps the world, not code patched into a running game, and is refused in a match.
- Assumption: the inspector, the profiles and the network panel open as a browser page beside the game, from a key.
- Assumption: an invite code arrives by a link, a paste or a launch argument. Typing one waits for the text field.
- Assumption: a Mac app export is not signed, the Xcode project runs on the simulator only, and the book's site is built into a folder. Signing and putting the site on the web are yours.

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

## WP22 Compile-error fixtures keep reporting their diagnostics as the Cargo build directory grows: done

[Design](DESIGN.md#compiler-arguments-for-compile-error-fixtures-wp22)

## WP3 A small 2D game runs on the Mac and in Chrome from one command, pauses, and an agent gets a picture of it without a screen

Resume `build/game-sdk` at `4d46734eea74` from the [builder's handoff](../../../.orchestrate/evidence/GAME-SDK/WP3-handoff.md).
Once [RENDER-2D WP7](../RENDER-2D/DESIGN.md#3-sprite-rows) lands, route Skylark's cooked hero through the
retained world row. For WP3.10, trace the published pair and host alpha from the frame function to the GPU draw.
Mark the hero for picture transforms at extraction. Submit its selected frame and picture-local appearance,
including flash colour and amount, scale and offset, through WP7. WP3.10 follows the SDK's flash across a
dropped picture and checks the restored geometry and black marking after expiry.
Refresh the affected Mac, Chrome and offscreen T2 captures. Keep the record drivers with the module's evidence.

## WP23 A game in its own repository installs one tool, makes a new game from a template, cooks its sprites and runs on the Mac and in Chrome with no engine checkout

Read [what it starts from](DESIGN.md#what-the-next-work-packages-start-from).

## WP24 `thrum` is ready to publish: a game names it by one line with a version and features, and it builds from its packaged crates with nothing patched

Read [what it starts from](DESIGN.md#what-the-next-work-packages-start-from). Publish nothing.

## WP6 A game shows a status display, a menu and a modal choice, worked by key, pointer and touch

Read [what it starts from](DESIGN.md#what-the-next-work-packages-start-from).

## WP13 A game saves a run and resumes it, keeps each player's progress, and a recorded run replays in a test

## WP5 The crowd is hosted on the Mac and joined from Chrome and a second Mac process, with no rule changed

## WP7 A game made with the SDK plays on the iPhone simulator, steered by a stick drawn under the thumb

## WP26 Friends play one match found by an invite code, and a player who drops comes back to their seat

## WP27 A game is exported as a Mac app, a website folder, an Xcode project and a Linux host

## WP25 A game maker reads one book that stands on its own, with the kit games playable in it and llms.txt

## WP18 A game has sound on the Mac and in Chrome, with music in layers that follow the fight

## WP28 An agent sees into a running game and drives it: entities, settings, input, time, pictures and network conditions

## WP29 A key press opens a running game's tools beside it: entities, profiles, settings and network conditions

## WP30 A saved change to a game's code is in the running game within seconds, with the world as it was

## WP15 A game is played with a gamepad on the Mac and in Chrome

## WP4 A small 3D game with the sky, the Sun, textured models that move and tuning sliders runs on the Mac and in Chrome

Parked until `RAY-TRACING` WP6 and `MESH-SHADING` WP3 are Done. Read
[what it starts from](DESIGN.md#what-the-next-work-packages-start-from).

## WP14 A small 3D game is hosted on the Mac and joined from Chrome, and each player's own character answers at once

## WP16 A 3D character walks over hills, climbs steps and is stopped by walls, proved with no window

## WP17 A third-person 3D game on the Mac and in Chrome stands on the ground it draws

## WP8 A newcomer builds a 2D game, a 3D game and an online game from the book alone

## WP19 The owner plays a 2D game and a 3D game with a pad in hand and the sound on, and says what is wrong

## WP9 The showcase is written on the SDK, and passes the V1 exit check from the games repository

## WP10 The SDK is the one way to make a game: the old kit is gone and the engine's guides point at it
