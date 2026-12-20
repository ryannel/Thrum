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

## WP1 A course with wind is flown many times with no window, in any order and on any number of workers, and each seed gives the same result

Brief label P1. [The stock ship](../../../tools/thrum-cli/templates/2d/rules.rs.in) moves directly with input and stays as it is. The course is a new SDK game in the proving ground, `examples/helm-course`, with inertia, drag and the seeded gust, built with the SDK's play feature off for its workers. [Game tests](../../sdk/testing.md) show how a game is stepped with no window. `scripts/playtest_tree.py` is tracked because its check is a guard.

## WP2 Three steering settings are compared on the same seeds: overshoot, settling time, their spread and what failed

Brief label P2. Compute the interval over the [pairs available for each metric](DESIGN.md#mixed-outcomes-for-the-report).
Keep the 2,100-trial guard in the [main tier](../../../ORCHESTRATE.md#test-tiers). Only that sweep exposes a runner
that truncates at 1,000 trials. The smaller tests cover the calculations and the actions the game receives.

## WP3 The failing seed opens in the playable game, the designer takes over before the failure, and the failure becomes a test

Brief label P3. After `PLAYTEST` WP2, `PLAY-REVIEW` WP2.

## WP4 Scripted, random and hesitant players find a missed jump and cut it to the shortest input that still fails

Brief label P4. After `PLAYTEST` WP1.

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
