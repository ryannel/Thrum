# GAME-SDK plan

[Design](DESIGN.md), [items](DONE.json), [log](LOG.md),
[modules](../ARCHITECTURE.md#track-7-the-game-sdk)

## Open for the user

- Assumption: the release package is `thrum-engine` (imported as `thrum`); publishing, licensing, app signing and hosting remain the owner's decisions, and the checkout keeps its `cargo play` alias until WP10.
- Assumption: `SIM-3D` and `AUDIO` back 3D space and sound; terrain shares one source for drawing and collision, solid-shape edits apply on restart while appearance edits redraw live, pads run on Mac and Chrome while phones use touch, and WP19 is the owner's hardware sitting for pad feel and sound.
- Assumption: contract-launched `thrum serve` hosts keep saves in memory only, invite links require a configured game page (typed code entry waits for text fields), [code reload](DESIGN.md#code-that-reloads) preserves or re-enters solo worlds by compatibility, Mac exports are unsigned, `--ios` exports target the simulator, and lead-commissioned fresh readers judge the built book in WP25 and WP8.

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

## WP34 The workspace checks on Linux and Windows and the packaged SDK still runs on Mac and Chrome: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP34-review.md)

## WP13 A game saves a run and resumes it, keeps each player's progress, and a recorded run replays in a test: done

[Item checks](../../../.orchestrate/evidence/GAME-SDK/WP13/portable-replay-proof.md)

## WP5 The crowd is hosted on the Mac and joined from Chrome and a second Mac process, with no rule changed: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP5-review.md)

## WP31 A game's tools work in a match, and set its network conditions: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP31-review.md)

## WP7 A game made with the SDK plays on the iPhone simulator, steered by a stick drawn under the thumb: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP7-review.md)

## WP15 A game is played with a gamepad on the Mac and in Chrome: done

[Review](../../../.orchestrate/evidence/GAME-SDK/WP15-review.md)

## WP43 The guest's in-game panel test passes with a screen built in

In `crates/thrum/src/game/multiplayer/tests/dev_authority.rs` the `play`-only assertion expects 4 where `Feel.speed`'s default is 2; correct the test, not `panel_edit_from_screen`.

## WP42 The workspace type-checks on Linux and Windows again with sound in the SDK

Gate `sound/output/store.rs` and its caller `verify_music` to the targets `crates/thrum/Cargo.toml` gives `thrum-asset`; don't widen the dependency table.

## WP18 A game has sound on the Mac and in Chrome, with music in layers that follow the fight

Enable `sound` by default while keeping `Audio`, `Sound`, `Music` and `TestScreen` without it; use test module `sound_mix` (`SPLIT-SCREEN` WP3 reserves `local_audio`); run Mac/Chrome (`WP18.3`, `chrome` lock) and simulator (`WP18.4`, `simulator` lock) sound-output checks separately.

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

Gets items after the owner approves [track 10](../ARCHITECTURE.md#track-10-game-ai). The second dogfood
round's findings are settled in [the design](DESIGN.md#what-the-second-game-ai-round-found). Needs NPC WP6,
WP11 and WP12 and ANIMATION WP8.

## WP37 A wall, a door or a tree that a rule spawns blocks the way as part of the level, and stops when it is despawned

## WP38 AI rivals drive craft by the players' own control function in any number, a late joiner takes one over, and craft that move together are resolved together

## WP39 A restored save brings back who was chasing whom, with what each character had chosen, sensed and claimed

## WP40 A character takes advice from outside the tick, replayed exactly

## WP41 A two-legged character moves by motion matching, waves and reaches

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

Delete `scripts/check_starter_browser.mjs`, `scripts/check_starter_live_reload.py` (and their `.config/device-test-paths.tsv` rows), `scripts/check_sdk_fixture_arguments.py` and uncalled `GAME-SDK` record scripts while preserving other modules' `.config/shape-baseline.json` `script-caller` entries; name any remaining `thrum_app::sky` or `./dev scene` engine-proof callers in `LOG.md`.
