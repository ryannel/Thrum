# NAVIGATION plan

Characters find a way across the level, the same on every device. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

Every work package is parked until the owner approves the design. It then goes through independent design review
before WP1.

## Open for the user

- Assumption: navigation is for bodies that walk. Flyers and swimmers steer without a mesh, through NPC.
- Assumption: the mesh is built from a level's collision and from pieces only navigation sees. Drawn meshes are never read.
- Assumption: WP2's valley gets its obstacles from a navigation selection in the proving ground: solid bank boulders, a stand of solid posts standing in for tree trunks, a fallen-log gate and the deep river closed to walkers. Real trees become obstacles only when a module makes them solid, which no plan does yet.
- Assumption: Recast's method is ported into the rules profile under its zlib licence, with a provenance record. No navigation crate is taken as a dependency.
- Assumption: the devices are the Mac, Chrome and the iPhone simulator, and devices agree for one build of one rule set, as in SIM-3D.

## WP1 A path across hills, round a boulder and up a step is found the same on the Mac, in Chrome and on the iPhone simulator, and a walking character follows it to the end

`crates/thrum-sim3d` is the pattern for the crate, its one test binary and its registration as a rule package in
`.config/architecture.toml`. `scripts/sim3d_conformance.py` and `examples/sim3d-run` are the pattern for the
conformance command and its runner. Call SIM-3D's and SIM-2D's helpers as they are and change none of them. The one
exception is [track 10's seam ruling](../ARCHITECTURE.md#seam-rulings-for-track-10): add the read-only visitor and
the piece's bounds and layer to `crates/thrum-sim3d` (WP1.10), and touch nothing else there. WP1.5's comparison
comes first, because the cell fraction it chooses is in every retained vector.

## WP2 See the navigation mesh over the valley and watch a walker find its way from the ridge to the riverbank, on the Mac and in Chrome

The proving ground's valley comes from TERRAIN WP2, whose collision is its heightfield alone.
[The design](DESIGN.md#the-valley-in-the-proving-ground) says what the navigation selection adds to it, and WP2.10
guards that before the inspections. Do not wait for VEGETATION's trees or edit `examples/v1-game/src/vegetation.rs`.
The overlay's pass goes in the new crate `thrum-nav-overlay`, not in the proving ground and not in `thrum-nav`.
The walker is a reference rule package beside `examples/walk-3d`, moved by SIM-3D's kinematic move. NPC and
ANIMATION are not needed: a plain capsule or the clearing's fixture animal on its walk loop is enough to judge
the path.

## WP3 A shipped level loads its navigation tiles from the cooked store and builds none on first visit

## WP4 A walker takes a jump, a drop and a ladder that the scene declared

## WP5 Navigation follows terrain as it streams in ahead of a fast traveller and closes before it streams out

## WP6 A 2D tile level answers the same path questions
