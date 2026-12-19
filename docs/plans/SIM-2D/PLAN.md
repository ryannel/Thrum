# SIM-2D plan

A game's rules give the same world on every device, and the game finds neighbours and hits among thousands of
bodies each tick. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md)

Read [Mechanisms](DESIGN.md#mechanisms), [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff) with its
[stop rules](DESIGN.md#stop-rules-for-every-work-package), and
[Exact baselines](../ARCHITECTURE.md#exact-baselines) before starting any work package.
[The planning probe](../../../.orchestrate/evidence/SIM-2D/planning-probe.md) says what was measured before the design was written;
its code was thrown away on purpose, so build from the design.

## Open for the human

- Assumption: "thousands" is proved at 2,000, 5,000 and 10,000 bodies, and 10,000 is the largest crowd claimed.
- Assumption: the devices are the Mac, Chrome and the iPhone simulator. The simulator shares the Mac's processor, so it proves only that the rules build and run there. A physical iPhone, an x86 PC, Android and other browsers are designed for and not run.
- Assumption: bodies are circles. Boxes and capsules are shapes a game can ask about, and no rigid-body physics (stacking, joints, spinning) is built.
- Assumption: the owner's scope still keeps rigid bodies out of the first release (`GAME-SDK`'s O4 and O8), so the 2D rigid bodies the systems demo game asked for are planned and parked (WP10 to WP13). The lead reopens them when the owner says they are wanted now.
- Assumption: when built, the solver is this module's own, on the profile number, after Box2D 3's published soft step with four sub-steps; a pair's contacts are world state; bodies at rest sleep; joints, shapes of several parts and stopping two fast small bodies from passing through each other are not built.
- Assumption: a world is finite. Positions keep millimetre resolution within 16 km of the origin at one unit per metre, queries are refused beyond 16,777,216 units, and an endless map is not built.
- Assumption: devices agree for one build of one rule set. A recording made on one engine version is not promised to replay on a later one.
- Assumption: rules may not use atomics, locks, lazily initialised statics, thread-locals or unsafe code at all, not only in statics, because the lint that refuses them sees types. A rule package's tests are held to this too, as they are to the older refusals. No rule code uses one today; one test in `thrum-npc` counts with an atomic, and WP4 changes its counter.

## WP1 A crowd of 10,000, stepped from one recorded trace, holds the same state tick for tick on the Mac, in Chrome and on the iPhone simulator: done
[review](../../../.orchestrate/evidence/SIM-2D/WP1-review.md)

## WP2 A game finds overlaps, neighbours and the nearest body among 10,000, and every answer matches a brute-force search: done
[review](../../../.orchestrate/evidence/SIM-2D/WP2-review.md)

## WP3 A rule that would make devices disagree fails the project's check, and a game maker can write and prove rules from the guide: done
[review](../../../.orchestrate/evidence/SIM-2D/WP3-review.md)

## WP4 The crate every rule package is built on is held to the deterministic profile, and the profile refuses state that outlives a call

Criteria: WP4.1–WP4.2 in the done-when file.

[The design](DESIGN.md#the-profile-holds-the-base-crate-and-refuses-process-local-state-wp4) lists what is
refused, which of the guard's checks `thrum-sim2d` takes, and the four things exempt there with the reason for
each. The guard is `scripts/sim2d_profile.py`, its configuration and controls are under
`.config/sim2d-profile/`, and `sync` copies the configuration to each rule package. Its manifest and source
checks run before Clippy and refuse a build script and an `env!`, so the exemption has to reach that step.

- Keep `thrum_sim2d::SIMULATION_BUILD` and the build script that feeds it. `crates/thrum` folds it into a
  match's simulation identity, so removing it to pass the guard breaks multiplayer for `SESSION` and `GAME-SDK`.
- `crates/thrum-npc/tests/world.rs` is `NPC`'s file. Change only how its edge source counts and where
  `tests/edges.rs` reads the count, keep what the test asserts, and touch no rule code there.
- `scripts/repo_check.py` calls the guard's manifest and source checks too.
- Leave `tools/thrum-cli/support/portable-profile.toml` alone: `GAME-SDK` WP46 copies it after you.

## WP5 A random draw keyed by seed, tick, entity and stream differs when any one of them does

Criteria: WP5.1–WP5.6 in the done-when file.

[The design](DESIGN.md#the-keyed-draw-takes-every-bit-of-its-key-wp5-to-wp9) fixes the generator, the layout of
the key and the names. Read it whole before WP5 to WP9: it says what each of them moves and what none may touch.
The function is `random_u64` in `crates/thrum-core/src/profile.rs`, its tests are in `profile/tests.rs`, and
the profile's retained vectors are `crates/thrum-core/src/profile/vectors.json`, made by `conformance_vectors`.

- This work package moves no caller's numbers. Rename every existing call to the `folded_` name, in whichever
  module it sits, and change nothing else there. The call sites when this was planned are in
  [the planning probe](../../../.orchestrate/evidence/SIM-2D/keyed-draw-planning-probe.md); search again, because main moves.
- `crates/thrum/src/rule/params.rs` is `GAME-SDK`'s. Change only the one call in `Random::word` to the two-word
  generator, and leave its key mixing as it is.
- `docs/SIM2D-RULES.md` describes the draw to rule authors. Keep it true.
- The profile row of `docs/design/maturity.json` describes the draw and its known-answer tests. Keep it true.
- Leave the cost records in `tests/fixtures/sim-2d/` as they are: this work package moves no value they hold.
- `NPC` has a builder at work in `crates/thrum-npc`. Rename there and nothing more, and rebase if it lands first.

## WP6 The reference crowd spawns its enemies from the corrected draw, and its traces hold on the Mac, in Chrome and on the iPhone simulator

Criteria: WP6.1–WP6.3 in the done-when file.

The crowd draws where an enemy appears, in `examples/crowd-2d/src/rules.rs`. `retain` and `retain-mixed` in
`scripts/sim2d_conformance.py` make the two retained files. `scripts/render2d_crowd.py`,
`scripts/game_ui_crowd_sim.py` and `scripts/match_hosting_linux.py` read the Crowd file and follow it; the
cost fixtures in `tests/fixtures/sim-2d/` and `scripts/test_sim2d_conformance.py` may name a fold. Retake a
cost record only if it holds a fold that moved; its input hashes were out of date before this work.
`examples/crowd-sdk` has its own retained file and does not move.

## WP7 The seeded 3D collision cases are 1,000 different cases, drawn from the corrected draw, and hold on the three devices

Criteria: WP7.1–WP7.4 in the done-when file.

`SIM-3D`'s files: `examples/sim3d-run/src/seeded.rs`, its retained inputs and vectors in
`examples/sim3d-run/tests/fixtures/`, and `crates/thrum-sim3d/tests/index_cases.rs`.
`scripts/sim3d_conformance.py retain` makes the vectors again. Each seeded case should key its draws by its
case number once, not as tick and entity both.

- If the corrected cases do not give both outcomes of each question the item lists, change the ranges the
  corpus draws from, in `seeded.rs` only. Do not change a query, a tolerance or an oracle in `thrum-sim3d`.
- A case whose answer differs between targets, or from its oracle, is `SIM-3D`'s finding:
  [stop as the design says](DESIGN.md#the-keyed-draw-takes-every-bit-of-its-key-wp5-to-wp9).

## WP8 Herds, flocks and crowds wander from the corrected draw, and their digests hold on the three devices

Criteria: WP8.1–WP8.5 in the done-when file.

Resume from the merged implementation at `ce1f5e933` and the results in
[the builder handoff](../../../.orchestrate/evidence/SIM-2D/WP8-handoff.md). Take `main` first and move any
new `folded_random` call if `NPC` landed one meanwhile.

`NPC`'s files: `crates/thrum-npc` (wander in `src/steering.rs`, and its tests), `examples/herd-3d`,
`examples/npc-run`, and the wildlife selection in `examples/v1-game/src/wildlife`.
`scripts/npc_conformance.py retain --scene` makes each scene's digests again. Move the call sites and retain;
change no rule, no tuning and no assertion. WP8 needs no exact-baseline refresh: WP8.5 checks the registered
reference pins and that `SIM-2D` recorded no baseline refresh on the candidate, while the scheduled
`exact-images` main-branch check compares rendered Mac and Chrome output on `main` after merge.

## WP9 A random reachable point is drawn from the corrected draw, and the folded draw is gone

Criteria: WP9.1–WP9.2 in the done-when file.

`NAVIGATION`'s caller is the random reachable point in `crates/thrum-nav/src/query.rs`, with its test in
`crates/thrum-nav/tests/filter_search.rs`. No recorded trek drew a point when this was planned; if one does
now, `scripts/nav_conformance.py` retains it. Then delete the two `folded_` functions and say so in
`docs/SIM2D-RULES.md` if it names them.

## WP10 Two small games try the proposed 2D body calls

Parked with WP11 to WP13: [the design, and why parked](DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13). Call shape
only. Write the friction in the log, for a planner.

## WP11 Circles and boxes fall, bounce, slide, roll and come to rest, and report how hard they met, the same on the Mac, in Chrome and on the iPhone simulator

Criteria: WP11.1–WP11.4 in the done-when file. The step is new code in `crates/thrum-sim2d`. The package the
conformance run steps is a new registered rule package, `bodies-2d`, with its retained trace.

## WP12 Stacks stand and piles sleep, capsules and polygons collide, and a fast body does not pass through a wall

Criteria: WP12.1–WP12.6 in the done-when file. If the stacks cannot be made to stand, stop and write what
was tried in the log: [a planner weighs a crate](DESIGN.md#how-bodies-work) behind the same step.

## WP13 A game gives a thing a body, pushes it and reads how hard two things met

Items follow WP10. Built in `GAME-SDK`'s crate under
[the track's ruling](../ARCHITECTURE.md#the-second-batch-from-all-three-games).
