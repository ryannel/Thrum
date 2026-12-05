# GAME-SDK plan

[Design](DESIGN.md), [items](DONE.json), [log](LOG.md),
[modules](../ARCHITECTURE.md#track-7-the-game-sdk)

## Open for the user

- Assumption: V1 has first call on builders. The SDK uses `SIM-3D` and `AUDIO` for collision and sound.
- Assumption: 3D collision includes [camera pitch and a boom that avoids the level](DESIGN.md#camera-pitch-and-rigs). Terrain shares its source for drawing and collision. A level can also place scenery without collision.
- Assumption: mesh and terrain shape edits take effect on restart. Appearance edits redraw immediately.
- Assumption: pads work on Mac and Chrome. Phones use touch. WP19 is the owner’s sitting for pad feel and sound.
- Assumption: the SDK includes the [round-four additions](DESIGN.md#what-round-4-found).
- Assumption: a save restores kept children under kept parents and a carried relic without its parent at its saved world position. It resumes the phase clock and restarts the scene clock.
- Assumption: a windowless host reads its save once and continues through the lobby. The lowest seat supplies shared settings. Screen saves, screen restores and dev edits are refused. A service-started host keeps no save.
- Assumption: the [rules](DESIGN.md#3-rules-and-the-tick) govern named random draws and dealers, uncounted test and save draws, function pointers and the checked rules module.
- Assumption: phase length is fixed before entry. An expired hand holds a paused answer through the first resumed tick and reports an unread answer lost.
- Assumption: fresh readers judge the guarded SDK book in WP25 and WP8.
- Assumption: the release package is `thrum-engine`, imported as `thrum`. Publishing and licensing are the owner’s decisions. Templates opt into the Mac backend with its feature and two patches.
- Assumption: game makers use `thrum`. The checkout keeps its `cargo play` alias until WP10.
- Assumption: [code reload](DESIGN.md#code-that-reloads) restarts solo play. World compatibility determines whether the game keeps the world, re-enters its scene or starts in the first scene.
- Assumption: a windowless agent session renders offscreen on the GPU. A key opens the inspector, profiles and network panel beside the game in a browser.
- Assumption: players receive invite codes by link, paste or launch argument. A link needs a game page. Typed entry waits for the text field.
- Assumption: Mac exports are unsigned, the Xcode project targets the simulator, and the book builds into a folder. The owner decides signing and hosting.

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

## WP3 A small 2D game runs on the Mac and in Chrome from one command, pauses, and an agent gets a picture of it without a screen: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP3-review.md)

## WP23 A game in its own repository installs one tool, makes a new game from a template, cooks its sprites and runs on the Mac and in Chrome with no engine checkout: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP23-review.md)

## WP33 A test clicks what its screen shows, and a choice made under a pause is kept: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP33-review.md)

## WP6 A game shows a status display, a menu and a modal choice, worked by key, pointer and touch: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP6-review.md)

## WP28 A running game is read and changed from outside: entities, settings, input, time and profile: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP28-review.md)

## WP29 A key press opens a running game's tools beside it: entities, profiles and settings: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP29-review.md)

## WP32 An agent sees into a running game and drives it through `thrum mcp`, with pictures: done

[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP32/index.md)

## WP24 `thrum` is ready to publish: a game names it by one line with a version and features, and it builds from its packaged crates with nothing patched: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP24-review.md)

## WP34 The workspace checks on Linux and Windows and the packaged SDK still runs on Mac and Chrome

Run the existing release checks with WP34’s evidence folder.

## WP13 A game saves a run and resumes it, keeps each player's progress, and a recorded run replays in a test

[Solo save and recording cases](DESIGN.md#wp13-proof-cases)

## WP5 The crowd is hosted on the Mac and joined from Chrome and a second Mac process, with no rule changed

Resume the saved WP5 work at `822a45ebe4143` on `build/game-sdk-97cd0392` with `SESSION:WP10`
integrated. The [builder handoff](../../../.orchestrate/evidence/GAME-SDK/WP5-handoff.md) locates the
ten existing item proofs. WP5.2 and WP5.3 still need pre-confirmation motion, correction and emission
timing through the shared predictor in [section 11](DESIGN.md#11-multiplayer-an-opt-in-over-input-only-networking).
Use the game factory specified in [R6](DESIGN.md#r6-tests-and-errors). In the WP5.1 match-world tests,
exercise host and peer frame callbacks with a counter captured at registration. Drawing an extra host
picture must leave the peer's counter at its own count.

Keep the named WP5.1–WP5.9 rehearsals in the existing `thrum-cli --test it` binary. Exercise each
fault in the smallest CPU world that exposes it with simulated time. Preserve the explicit boundary
inputs, including WP5.1’s traffic comparison. Keep each merge-tier case within about ten seconds.
WP5.13 admits the feature-gated SDK library tests for compilation and linting at merge and execution
on main. A full-size soak belongs on main only when its own item identifies a scale-only fault.

Use the checkpoint’s `scripts/sdk_crowd_match.py` for WP5.10–WP5.12. Its Mac host, Chrome and second
Mac process runs remain work-package acceptance evidence. Keep the records and captures in
`.orchestrate/evidence/GAME-SDK/WP5/` and verify the [match cases](DESIGN.md#wp5-proof-cases) at the integrated revision.

## WP31 A game's tools work in a match, and set its network conditions

## WP7 A game made with the SDK plays on the iPhone simulator, steered by a stick drawn under the thumb

## WP15 A game is played with a gamepad on the Mac and in Chrome

## WP18 A game has sound on the Mac and in Chrome, with music in layers that follow the fight

## WP4 A small 3D game with the sky, the Sun, textured models that move and tuning sliders runs on the Mac and in Chrome

## WP14 A small 3D game is hosted on the Mac and joined from Chrome, and each player's own character answers at once

## WP16 A 3D character walks over hills, climbs steps and is stopped by walls, proved with no window

## WP17 A third-person 3D game on the Mac and in Chrome stands on the ground it draws

## WP26 Friends play one match found by an invite code, and a player who drops comes back to their seat

## WP27 A game is exported as a Mac app, a website folder, an Xcode project and a Linux host

## WP25 A game maker reads one book that stands on its own, with the kit games playable in it and llms.txt

## WP30 A saved change to a game's code is in the running game within seconds, with the world as it was

## WP8 A newcomer builds a 2D game, a 3D game and an online game from the book alone

## WP19 The owner plays a 2D game and a 3D game with a pad in hand and the sound on, and says what is wrong

## WP9 The showcase is written on the SDK, and passes the V1 exit check from the games repository

## WP10 The SDK is the one way to make a game: the old kit is gone and the engine's guides point at it
