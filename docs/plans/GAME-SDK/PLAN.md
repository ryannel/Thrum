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

## WP31 A game's tools work in a match, and set its network conditions

Lift WP5.9's match read-only hold in `TestMatch` and `tools/thrum-cli` by each screen's authority, and wrap real links in `thrum-transport`'s conditioner only under `dev` (seam ruling 13).

## WP7 A game made with the SDK plays on the iPhone simulator, steered by a stick drawn under the thumb

Draw touch controls through `thrum-ui` without altering `GAME-UI`'s layout API, and wire `thrum-app`'s simulator shell and `tools/thrum-cli/src/launch` to the scene-restart payload and loopback dev link.

## WP15 A game is played with a gamepad on the Mac and in Chrome

Register any Mac pad framework or crate in `.config/architecture.toml` (seam ruling 3), bind modal navigation through `thrum-ui`'s key-to-intent table, and place tests under `pad_input` in `crates/thrum/tests/it.rs` (`SPLIT-SCREEN` WP2 reserves `local_pads`).

## WP18 A game has sound on the Mac and in Chrome, with music in layers that follow the fight

Enable `sound` in `thrum-engine`'s `default` features while keeping `Audio`, `Sound`, `Music` and `TestScreen` available without it, place tests under `sound_mix` (`SPLIT-SCREEN` WP3 reserves `local_audio`), and run the simulator check outside the `chrome` lock.

## WP4 A small 3D game with the sky, the Sun, textured models that move and tuning sliders runs on the Mac and in Chrome

Add the SDK starter, stones and lighthouse as new kit games on `thrum-engine` while leaving the legacy `thrum_app::sky` scenes until WP10 (seam ruling 6), and keep stationary `MeshPlacement` size and identity-turn defaults unchanged.

## WP14 A small 3D game is hosted on the Mac and joined from Chrome, and each player's own character answers at once

## WP16 A 3D character walks over hills, climbs steps and is stopped by walls, proved with no window

Expose `Collider3d`, `Space3d`, `Level3d`, `LevelMut3d` and `Terrain::from_heights` unconditionally over `thrum-sim3d` (including `--no-default-features`) and allow `thrum-sim3d` on `thrum-engine` in `.config/architecture.toml`.

## WP17 A third-person 3D game on the Mac and in Chrome stands on the ground it draws

Cook each terrain's mesh and `thrum-sim3d` heights from one source under seam ruling 9, holding live solid-shape replacements until restart while promoting texture edits live.

## WP26 Friends play one match found by an invite code, and a player who drops comes back to their seat

Use `thrum-matches`'s HTTP create/resolve protocol and `GAME-UI`'s browser clipboard route (seam ruling 14) as built.

## WP27 A game is exported as a Mac app, a website folder, an Xcode project and a Linux host

## WP25 A game maker reads one book that stands on its own, with the kit games playable in it and llms.txt

Ask the lead to commission WP25.3's separate fresh-reader session once the built book folder is ready, and retain its transcript and built game as evidence.

## WP30 A saved change to a game's code is in the running game within seconds, with the world as it was

Keep the Mac's AppKit window, controls panel and `wgpu` device alive across game-library reloads, isolating `prefabs!` and `ids!` sets per library and repreparing capacity when `max_entities` grows.

## WP8 A newcomer builds a 2D game, a 3D game and an online game from the book alone

Enforce seam ruling 5's location-based SDK boundary rule in `scripts/repo_check.py` and `scripts/game_gate.py`, and ask the lead to commission the three separate fresh-reader sessions (2D, 3D and online).

## WP19 The owner plays a 2D game and a 3D game with a pad in hand and the sound on, and says what is wrong

## WP9 The showcase is written on the SDK, and passes the V1 exit check from the games repository

Rewrite `thrum-games/v1-game` through `scripts/game_gate.py` without touching Thrum's frozen proving ground or exact baselines, drop its `.config/architecture.toml` exemption, and add a dated note to `SHOWCASE`'s V1 exit record.

## WP10 The SDK is the one way to make a game: the old kit is gone and the engine's guides point at it

Remove the legacy `thrum_app::sky` starter, stones and lighthouse scenes, `./dev starter`, the `cargo play` alias and unreferenced `GAME-SDK` record scripts; keep `./dev scene` or `thrum_app::sky` only if another module's engine proof or open check still calls it, naming those callers in `LOG.md`.
