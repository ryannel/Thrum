# GAME-SDK plan

A developer or an agent builds a 2D, a 3D or an online game in plain Rust against one documented crate.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-7-the-game-sdk)

Before any work package read [the game at a glance](DESIGN.md#the-game-at-a-glance), [the core](DESIGN.md#the-core),
[the reference](DESIGN.md#the-reference), [the worked examples](DESIGN.md#worked-examples),
[what a builder may change](DESIGN.md#what-a-builder-may-change)
and [the seam rulings](../ARCHITECTURE.md#seam-rulings-for-game-sdk), and from WP23
[what the first outside game asked for](DESIGN.md#what-the-first-outside-game-asked-for).

## Open for the user

- Assumption: SDK work packages never take a builder V1 is waiting for.
- Assumption: your yes to 3D collision queries brings [camera pitch and a boom that avoids the level](DESIGN.md#camera-pitch-and-rigs).
- Assumption: your yeses need two engine modules, `SIM-3D` and `AUDIO`.
- Assumption: a pad works on the Mac and in Chrome. The phone stays touch-only.
- Assumption: you judge a pad's feel and a game's sound once, in WP19.
- Assumption: [round 4's smaller additions](DESIGN.md#what-round-4-found) are wanted.
- Assumption: a save's kept entities return under their kept parents, and a relic on a player's back on the ground.
- Assumption: a terrain is drawn and stood on from one source, and a level may place things drawn and not solid.
- Assumption: in 3D, an edit to a mesh's or a terrain's shape waits for the next start, and one to its look is redrawn at once.
- Assumption: a windowless host continues a saved run only through the standard lobby, reads its save once at start, and takes no save or restore from a player's screen. One the match service starts keeps no save.
- Assumption: only a named function draws from `Random`. A closure or function pointer that asks is refused.
- Assumption: two functions that take `Random` may not share a name. The game is refused at startup.
- Assumption: a test's `game.run`, a save's capture and its condition draw what a scene's first run of that function draws at that tick, uncounted.
- Assumption: a draw is the same in every build by one compiler version, and may differ under another.
- Assumption: a checked game refuses a function pointer as a rule. A sketch and a test's `game.run` take one.
- Assumption: a phase's length is fixed before its enter functions run, so `lasts` cannot read their setup.
- Assumption: a scene resumed from a save carries on its phase's clock only. `Tick::in_scene()` restarts.
- Assumption: at a game's crate root only the module is named `rules`.
- Assumption: a separate rules library needs a crate name distinct from the game's other linked targets.
- Assumption: a test, and a program Cargo built alone, are held to that name only when the check next runs.
- Assumption: the 3D work packages follow the 2D and online ones the swarm game needs.
- Assumption: nothing is published. The package would be `thrum-engine`, still `thrum` in code, because `thrum` on crates.io is someone else's. Publishing and the licence are yours.
- Assumption: a game from crates.io runs on the released wgpu crates. The Mac's cooked shaders and pipeline archive need a feature and two patch lines, which every template writes.
- Assumption: the command is `thrum`. `cargo play` stays an alias in the engine's checkout until WP10.
- Assumption: code hot reload is a rebuild and a restart that keeps the world, not patched code, and is refused in a match.
- Assumption: a code reload keeps the world only while these stand: the order of scenes, phases and prefabs, scenes' fields, `max_entities`, and every record, map, prefab and queued offer's function the world names. Otherwise the game restarts in its scene, saying why.
- Assumption: a restart whose scene, or a record or prefab its value names, is gone starts in the first scene, saying why. A prefab that asks its spawn for something else counts as gone.
- Assumption: a restart keeps the person playing as the same `Player`. Every bot or guest the old run seated is `Gone`.
- Assumption: an agent's windowless game is drawn offscreen, so it needs the GPU and no screen.
- Assumption: a windowless host takes no dev edit. Its shared settings come from the lowest seat's machine.
- Assumption: the inspector, profiles and network panel open as a browser page beside the game, from a key.
- Assumption: an invite code arrives by a link, a paste or a launch argument. The link is the game's `.page(url)` address plus the code; no page, no link. Typing one waits for the text field.
- Assumption: a Mac app export is unsigned, the Xcode project runs on the simulator only, and the book's site builds into a folder. Signing and hosting are yours.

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
Read [what it starts from](DESIGN.md#what-the-next-work-packages-start-from).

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

Read [what it starts from](DESIGN.md#what-the-next-work-packages-start-from).

## WP14 A small 3D game is hosted on the Mac and joined from Chrome, and each player's own character answers at once

## WP16 A 3D character walks over hills, climbs steps and is stopped by walls, proved with no window

## WP17 A third-person 3D game on the Mac and in Chrome stands on the ground it draws

## WP8 A newcomer builds a 2D game, a 3D game and an online game from the book alone

## WP19 The owner plays a 2D game and a 3D game with a pad in hand and the sound on, and says what is wrong

## WP9 The showcase is written on the SDK, and passes the V1 exit check from the games repository

## WP10 The SDK is the one way to make a game: the old kit is gone and the engine's guides point at it
