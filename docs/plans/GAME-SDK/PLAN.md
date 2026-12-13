# GAME-SDK plan

[Design](DESIGN.md), [items](DONE.json), [log](LOG.md),
[modules](../ARCHITECTURE.md#track-7-the-game-sdk)

## Open for the user

- Assumption: the release package is `thrum-engine` (imported as `thrum`); publishing, licensing, app signing and hosting remain the owner's decisions, and the checkout keeps its `cargo play` alias until WP10.
- Assumption: `SIM-3D` and `AUDIO` back 3D space and sound; terrain shares one source for drawing and collision, solid-shape edits apply on restart while appearance edits redraw live, pads run on Mac and Chrome while phones use touch, and WP19 is the owner's hardware sitting for pad feel and sound.
- Assumption: contract-launched `thrum serve` hosts keep saves in memory only, invite links require a configured game page (typed code entry waits for text fields), [code reload](DESIGN.md#code-that-reloads) preserves or re-enters solo worlds by compatibility, Mac exports are unsigned, `--ios` exports target the simulator, and lead-commissioned fresh readers judge the built book in WP25 and WP8.
- Assumption: a game's rules may not use atomics, locks, lazy statics, thread-locals or unsafe code at all, as `SIM-2D` WP4 refuses them for the engine's rule packages.
- Assumption: WP51 changes every save, recording and join-image identity once; none made before it loads.

## WP1 Scenes, phases and rules in plain Rust against one crate: done

[review](../../../.orchestrate/evidence/GAME-SDK/WP1-review.md)

## WP11 Prefabs, variants, attachment and despawn: done

[review](../../../.orchestrate/evidence/GAME-SDK/WP11-review.md)

## WP20 The rules check passes on a busy Mac, and tests stop rebuilding the engine: done

[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP20/check-fixed-items.json)

## WP2 A crowd of 10,000 steps identically on Mac, Chrome and the iPhone simulator: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP2-review.md)

## WP21 Linked game fixtures run within the fast test budget: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP21-review.md)

## WP12 A platformer on a level from a file, proved with no window: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP12-review.md)

## WP22 Compile-error fixtures keep reporting as the build directory grows: done

[Design](DESIGN.md#compiler-arguments-for-compile-error-fixtures-wp22)

## WP3 A small 2D game on Mac and Chrome from one command, with a picture for an agent: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP3-review.md)

## WP23 A game in its own repository runs from a template: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP23-review.md)

## WP33 A test clicks what its screen shows, and a choice under a pause is kept: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP33-review.md)

## WP6 A status display, a menu and a modal choice: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP6-review.md)

## WP28 A running game is read and changed from outside: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP28-review.md)

## WP29 A key press opens a running game's tools: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP29-review.md)

## WP32 An agent drives a running game through `thrum mcp`: done

[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP32/index.md)

## WP24 `thrum` is ready to publish: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP24-review.md)

## WP34 The workspace checks on Linux and Windows: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP34-review.md)

## WP13 Saves, resumes, player progress and replays: done

[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP13/portable-replay-proof.md)

## WP5 The crowd hosted on the Mac and joined from Chrome and a second Mac: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP5-review.md)

## WP31 A game's tools work in a match: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP31-review.md)

## WP7 A game plays on the iPhone simulator with a touch stick: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP7-review.md)

## WP15 Gamepads on Mac and Chrome: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP15-review.md)

## WP43 The guest's in-game panel test passes: done

[Items](DONE.json)

## WP42 The workspace type-checks on Linux and Windows with sound: done

[Items](DONE.json)

## WP18 Sound on Mac and Chrome, with layered music: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP18-review.md)

## WP45 A second `thrum run` compiles nothing: done
[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP45/README.md)

## WP46 `thrum check` refuses a game's rules that keep state between calls, and each thing the checker refuses has a test that it still does

Copy `SIM-2D` WP4's profile; do not write a second list. Syntax refusals are plain unit tests; lint cases share
one prepared build, and are long tests only where that cannot make them fast.
[Design](DESIGN.md#the-rules-check-refuses-process-local-state-and-each-refusal-is-tested-wp46)

## WP47 A rule that only enables, disables or moves an entity cannot make the next rule alias a component

WP47 to WP56: [the code review's fixes](DESIGN.md#the-code-reviews-engine-fixes-wp47-to-wp56).

## WP48 A save the game could not read at startup is kept, and the player is told

## WP49 A game starts whatever is wrong with its stored settings, and an iPhone keeps bindings

## WP50 Saving and changing a setting never stall a tick or a frame on the disk

## WP51 A doc comment, a `pub` or a rebound key no longer invalidates saves, recordings and peers

## WP52 A misspelt or unsupported key in `#[bind]` is a compile error

## WP53 A broken heading from a peer and a broken world image are refused

## WP54 A failed Host keeps the solo game, and a reconnect during a profile upload still ends in a seat

## WP55 A shot swept through a crowd tests only the bodies near its path

## WP56 A level larger than 2,304 drawn tiles shows every tile

## WP4 A small 3D game with the sky, the Sun, textured models that move and tuning sliders runs on the Mac and in Chrome

Leave legacy `thrum_app::sky` scenes until WP10 (seam ruling 6) and stationary `MeshPlacement` layout unchanged; keep `templates::` a fast merge-tier file check and run the outside-checkout `3d` template build/test in `WP4/check.py`.

## WP14 A small 3D game is hosted on the Mac and joined from Chrome, and each player's own character answers at once

## WP16 A 3D character walks over hills, climbs steps and is stopped by walls, proved with no window

Expose 3D space and terrain types unconditionally over `thrum-sim3d` (including `--no-default-features`) and allow `thrum-sim3d` on `thrum-engine` in `.config/architecture.toml`.

## WP17 A third-person 3D game on the Mac and in Chrome stands on the ground it draws

Cook terrain mesh and `thrum-sim3d` heights from one source (seam ruling 9); hold live solid-shape edits until restart while promoting textures live.

## WP35 A game's characters find a way by routes, move as a herd or a crowd and walk with planted feet, in three small games written on the SDK

Gets items after the owner approves [track 10](../ARCHITECTURE.md#track-10-game-ai). Needs NAVIGATION WP7,
NPC WP2 and ANIMATION WP2.

## WP36 A game's characters take turns at spots, choose with a record of why, notice and remember the player, sleep far from the players and do what they chose, in three small games written on the SDK

Gets items after track 10's approval. Needs NPC WP6,
WP11 and WP12 and ANIMATION WP8.

## WP37 A wall, a door or a tree that a rule spawns blocks the way as part of the level, and stops when it is despawned

## WP38 AI rivals drive craft by the players' own control function in any number, a late joiner takes one over, and craft that move together are resolved together

## WP39 A restored save brings back who was chasing whom, with what each character had chosen, sensed and claimed

## WP40 A character takes advice from outside the tick, replayed exactly

## WP41 A two-legged character moves by motion matching, waves and reaches

## WP44 A game runs at double and triple speed, and keeps its hours by a day clock

Gets items after track 10's approval. Needs WP36 and NPC WP6.

## WP26 Friends play one match found by an invite code, and a player who drops comes back to their seat

Use `thrum-matches`'s HTTP protocol and `GAME-UI`'s browser clipboard route (seam ruling 14) as built.

## WP27 A game is exported as a Mac app, a website folder, an Xcode project and a Linux host

Keep `export_guards::` fast and `--offline` for refusals and `--no-dev` closure checks; build the four release exports and scan/size their artifacts in `WP27/check.py`.

## WP25 A game maker reads one book that stands on its own, with the kit games playable in it and llms.txt

Add `Book.test_standalone_book` in `scripts/test_sdk_guides.py` for seam ruling 15's guides and `docs/MATCH-HOSTING.md`; ask the lead to commission WP25.3's fresh-reader session.

## WP30 A saved change to a game's code is in the running game within seconds, with the world as it was

Precompile separate library variants for `code_reload_world::` and `code_reload_recordings::` in a `.config/nextest.toml` setup script (following `build_sdk_dev_fixtures.py` and WP21) outside the 10 s test timer. Keep `WP30.3` unattended; for `WP30.6` (`THRUM_BACKGROUND=0`), preflight unlocked console, Screen Recording and Accessibility before taking `gpu` (ending `BLOCKED needs_access` unlocked if unavailable).

## WP8 A newcomer builds a 2D game, a 3D game and an online game from the book alone

Enforce seam ruling 5 in `repo_check.py` and `game_gate.py` (exempting the proving ground and its iPhone app, `examples/` engine proofs, old sky-kit scenes until WP10, and `thrum-games`'s showcase until WP9 plus its thin `thrum-app` iPhone shell); ask the lead to commission the three fresh-reader sessions.

## WP19 The owner plays a 2D game and a 3D game with a pad in hand and the sound on, and says what is wrong

## WP9 The showcase is written on the SDK, and passes the V1 exit check from the games repository

Drop `v1-game`'s game-package exemption in `.config/architecture.toml` while retaining a scoped `thrum-app` exemption for `thrum-games`'s thin iPhone shell folder (keeping it compiling for `aarch64-apple-ios-sim` if already moved by `GAME-SPLIT` WP5).

## WP10 The SDK is the one way to make a game: the old kit is gone and the engine's guides point at it

Builder's notes: [the log](LOG.md), 10 December 2026.
