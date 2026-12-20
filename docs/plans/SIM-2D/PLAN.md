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
- Assumption: a crowd's bodies are circles, and boxes and capsules are shapes a game can ask about. A rigid body (WP10 to WP13) is a circle, a box, a capsule or a convex polygon of up to eight points.
- Assumption: a game's rigid bodies are proved through the SDK as its crowd was: one game, `bodies-sdk`, stepped from a retained trace on the Mac, in Chrome and on the iPhone simulator, and a match of two peers with a late joiner. Seen in real time they are judged against Angry Birds' block towers.
- Assumption: the solver is this module's own, on the profile number, after Box2D 3's published soft step with four sub-steps; a pair's contacts are world state; bodies at rest sleep and wake a whole island at a time, so a touch wakes all of a pile; joints, shapes of several parts and stopping two fast small bodies from passing through each other are not built.
- Assumption: in a match a character steered through its own rigid body answers at the confirmed tick, a round trip late, and its control line says `.unpredicted()`; a character that must answer at once is a kinematic body moved by the kinematic move, which pushes bodies and is not pushed by them.
- Assumption: every rigid body meets every other and the level, whatever their layers; a scene has one report threshold; a body does not pass up through a one-way piece; and `Space2d` finds a turned rect or capsule as if it were not turned, and a polygon by the circle that bounds it. Each is said in the book as not built.
- Assumption: a world is finite. Positions keep millimetre resolution within 16 km of the origin at one unit per metre, queries are refused beyond 16,777,216 units, and an endless map is not built.
- Assumption: devices agree for one build of one rule set. A recording made on one engine version is not promised to replay on a later one.
- Assumption: rules may not use atomics, locks, lazily initialised statics, thread-locals or unsafe code at all, not only in statics, because the lint that refuses them sees types. A rule package's tests are held to this too, as they are to the older refusals. No rule code uses one today; one test in `thrum-npc` counts with an atomic, and WP4 changes its counter.

## WP1 A crowd of 10,000, stepped from one recorded trace, holds the same state tick for tick on the Mac, in Chrome and on the iPhone simulator: done
[review](../../../.orchestrate/evidence/SIM-2D/WP1-review.md)

## WP2 A game finds overlaps, neighbours and the nearest body among 10,000, and every answer matches a brute-force search: done
[review](../../../.orchestrate/evidence/SIM-2D/WP2-review.md)

## WP3 A rule that would make devices disagree fails the project's check, and a game maker can write and prove rules from the guide: done
[review](../../../.orchestrate/evidence/SIM-2D/WP3-review.md)

## WP4 The crate every rule package is built on is held to the deterministic profile, and the profile refuses state that outlives a call: done
[review](../../../.orchestrate/evidence/SIM-2D/WP4-review.md)

## WP5 A random draw keyed by seed, tick, entity and stream differs when any one of them does: done
[review](../../../.orchestrate/evidence/SIM-2D/WP5-review.md)

## WP6 The reference crowd spawns its enemies from the corrected draw, and its traces hold on the Mac, in Chrome and on the iPhone simulator: done
[review](../../../.orchestrate/evidence/SIM-2D/WP6-review.md)

## WP7 The seeded 3D collision cases are 1,000 different cases, drawn from the corrected draw, and hold on the three devices: done
[review](../../../.orchestrate/evidence/SIM-2D/WP7-review.md)

## WP8 Herds, flocks and crowds wander from the corrected draw, and their digests hold on the three devices: done
[review](../../../.orchestrate/evidence/SIM-2D/WP8-review.md)

## WP9 A random reachable point is drawn from the corrected draw, and the folded draw is gone: done
[review](../../../.orchestrate/evidence/SIM-2D/WP9-review.md)

## WP10 Two small games try the proposed 2D body calls: done
[review](../../../.orchestrate/evidence/SIM-2D/WP10-review.md)

## WP11 Circles and boxes fall, bounce, slide, roll and come to rest, and report how hard they met, the same on the Mac, in Chrome and on the iPhone simulator: done
[review](../../../.orchestrate/evidence/SIM-2D/WP11-review.md)

## WP12 Stacks stand and piles sleep, capsules and polygons collide, and a fast body does not pass through a wall: done
[record](RECORD.json)

## WP13 A game gives a thing a body, pushes it and reads how hard two things met

Criteria: WP13.1–WP13.7 in the done-when file, rewritten on 20 December 2026 from
[what WP10's trial settled](DESIGN.md#through-the-sdk-wp13). The names are in
[`GAME-SDK`'s entry](../GAME-SDK/DESIGN.md#rigid-bodies-in-2d); a spelling you change goes in a line of the
log and of that entry.

Built in `GAME-SDK`'s crate, `crates/thrum`, with a chapter under `docs/sdk`, under
[the track's ruling](../ARCHITECTURE.md#the-second-batch-from-all-three-games). The step, the bodies and
the contacts are `thrum-sim2d`'s, from WP11 and WP12; the SDK names them and
[keeps no body state of its own](DESIGN.md#through-the-sdk-wp13). Two things are new in `thrum-sim2d`,
which is this module's own crate: a body that holds its turn, and the step meeting a level's fixed
collision if it cannot yet. Neither may move a retained digest of `bodies-2d`.

`bodies-sdk` is a new game under `examples/`. WP10's two programs and their sketch are in
`.orchestrate/evidence/SIM-2D/WP10/trial/`, in the shared working folder and nowhere in Git: carry
`rocks` and `yard` into `bodies-sdk` on the real calls. They set `Space2d::cells` without need, and
`bodies-sdk` sets none. The rocks program's header says Waterbearer wrote "about 250 lines", which is the
game's own feedback; the trial counted 211 at `98c5e2e`. If the game or the chapter cites a count, cite
one with its source. `examples/crowd-sdk`, its runner `crowd-sdk-run` and its entry in `.config/architecture.toml`
show how an SDK game is registered for the conformance run, with its witnesses and its retained trace. The
conformance runner takes Chrome and the simulator itself for each of its turns.
