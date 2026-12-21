# PLAYTEST plan

A game's own rules are run thousands of times with no window, settings are compared on the same seeds and inputs, and
any result opens in the playable game.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md), whose label each work package below carries

Before any work package, read [Mechanisms](DESIGN.md#mechanisms) and [the course](DESIGN.md#the-course).

## Open for the user

- Assumption: a scenario's parameters are the game's shared settings, and its metrics are functions the game writes. The engine holds no metric of any game.
- Assumption: a run that never reaches its goal is a result. Only a killed or timed-out worker is a failure of the run itself.
- Assumption: the designer judges fun. A report gives numbers, their uncertainty and playable links.

## WP1 A course with wind is flown many times with no window, in any order and on any number of workers, and each seed gives the same result: done
[review](../../../.orchestrate/evidence/PLAYTEST/WP1-review.md)

## WP2 Three steering settings are compared on the same seeds: overshoot, settling time, their spread and what failed

Brief label P2. Compute the interval over the [pairs available for each metric](DESIGN.md#mixed-outcomes-for-the-report).
Keep the 2,100-trial guard in the [main tier](../../../ORCHESTRATE.md#test-tiers). Only that sweep exposes a runner
that truncates at 1,000 trials. The smaller tests cover the calculations and the actions the game receives.

## WP3 The failing seed opens in the playable game, the designer takes over before the failure, and the failure becomes a test

Brief label P3. `examples/helm-course` currently declares only `helm-course-worker` with `default = []`; give it a `play`-gated `src/main.rs` (`default-run = "helm-course"`) and a 2D screen view outside `src/rules.rs` (as `examples/skylark/src/screen.rs` does) so `thrum` and `thrum mcp` (`offscreen`) render the course without changing `rules_module!(crate::rules)`'s digest or bringing renderer, GPU, audio-device or network-host packages into its `--no-default-features` worker build. Add CLI and MCP entries only under `tools/thrum-cli/src/playtest/` through `GAME-SDK` WP119's command table without editing `tools/thrum-cli`'s shared parser or dispatch files, teach or list any new command, flag or MCP tool for `scripts/test_sdk_guides.py`, and run the playable take, marker, takeover, rule-mismatch and regression-export driver on an isolated scratch copy of `examples/helm-course` so the repository tree stays clean.

## WP4 Scripted, random and hesitant players find a missed jump and cut it to the shortest input that still fails

Brief label P4. Leave `examples/skylark` untouched because `GAME-SDK` owns it; build the headless 2D platformer fixture in `examples/ledge-course` with its `--no-default-features` worker binary and register it in `.config/architecture.toml`. Keep `crates/thrum-playtest` free of genre rules and world queries so scripted, random and hesitant players emit ordinary control inputs alone.

## WP5 A goal-directed walker maps what can be reached, what was tried and what is blocked

Brief label P5. After `PLAYTEST` WP4, `NAVIGATION` WP7.

## WP6 A search finds a dominant strategy within a fixed budget, checked on seeds it never saw

Brief label P6. After `PLAYTEST` WP2.

## WP7 A two-seat encounter is repeated with swapped seats, delay, loss and a reconnect

Brief label P7. After `PLAYTEST` WP3, `SESSION` WP2, `SESSION` WP3, `GAME-SDK` WP31.

## WP8 A player that sees only the screen shows whether a prompt can be found

Brief label P8. After `PLAY-REVIEW` WP3, `GAME-SDK` WP32.

## WP9 Seeded workshop trials find tunnelling, unstable rest and invalid states, and each replays from a marker

Brief label H26. After `DYNAMICS-3D` WP6, `DYNAMICS-3D` WP7, `DYNAMICS-3D` WP8, `PLAYTEST` WP1, `PLAY-REVIEW` WP2.
