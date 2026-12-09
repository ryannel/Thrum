# NPC plan

Non-player characters steer, keep together, sense and choose on the committed tick. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

Every work package is parked until the owner approves the design. It then goes through independent design review
before WP1.

## Open for the user

- Assumption: a game writes its characters' decisions in Rust. The engine ships no behaviour-tree runtime, visual editor, planner or script language.
- Assumption: how much simulation a character gets depends on its distance to points of interest in the world, normally players' characters, and never on a camera.
- Assumption: characters trained by machine learning and characters driven by a language model are not part of this.
- Assumption: the devices are the Mac, Chrome and the iPhone simulator, and devices agree for one build of one rule set, as in SIM-3D.

## WP1 A herd keeps together over hills and a flock wheels above a ridge, stepped the same on the Mac, in Chrome and on the iPhone simulator

`crates/thrum-sim3d` is the pattern for the crate, its one test binary and its registration as a rule package.
`examples/crowd-2d` with `examples/crowd-2d-run` and `examples/walk-3d` with `examples/sim3d-run` are the pattern
for the reference herd and flock and their runner, and `scripts/sim3d_conformance.py` for the conformance command.
Call SIM-2D's and SIM-3D's helpers as they are and change none of them. `CircleIndex::nearest` returns no work
counts and takes no body to leave out, so the pass leaves the member out itself and counts only what it can see. The herd walks toward its goal directly
here: paths come in WP3, so this work package does not need `thrum-nav`.

## WP2 Ground characters pass one another, squeeze through a gap and stay on walkable ground without touching

## WP3 Watch a herd cross the valley to the river and a flock circle over the trees, on the Mac and in Chrome

## WP4 Animals take turns at the drinking spots and perches, and a developer sees why each chose what it did

## WP5 A character sees and hears a walker, remembers where it went and forgets in time

## WP6 Thousands of characters live across a large level, with effort spent near the players and the cost on record

## WP7 A crowd of thousands pours toward shared goals along flow fields, in 2D and in 3D

## WP8 Rival craft hold a line on a course and pass each other without colliding

For the racer. It starts after SIM-3D WP6 delivers the guided move.

## WP9 Thousands of distant birds, fish or insects that no rule reads swarm on the GPU
