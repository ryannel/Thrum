# FAUNA plan

The forest's wildlife. [Design](DESIGN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#faunas-boundary-revised)

The owner approved [track 10](../ARCHITECTURE.md#track-10-game-ai)'s design on 10 December and reopened WP3 for the first release on
22 December 2026. The rewritten design goes through independent design review before WP3. Each work package ends in the running scene on
native Mac and hardware Chrome.

## Open for the user

- Assumption: A deer at the bank and a bird crossing the canopy are the forest's first animals.
- Assumption: the herd is nine deer, one buck, six hinds and two fawns, with three drinking spots so they take turns. A hind is the buck's model without antlers, and a fawn is a hind drawn smaller.
- Assumption: the flock is five of the hawk FOREST-ASSETS already delivered, soaring over the river. Hawks do not gather in large flocks, so the group is small. A flocking species such as a crow would be a new asset.
- Assumption: the herd's fast gait is a gallop, asked of FOREST-ASSETS with a trot, because a herd that bolts at a trot would not read as startled.
- Assumption: the visitor the herd startles at is a walker in the world that a view can ride, never a camera, so two screens see the same herd.
- Assumption: the hawk flaps and glides by activities its rule writes. ANIMATION WP5, which would choose them from the flight itself and add the bank, stays on request.
- Assumption: the herd and the flock are built and judged in the proving ground's forest scene, which has no trees. River Bend's own project brings them into the showcase.

## WP1 See an articulated animal walk in a lit clearing: done

## WP4 The proving ground builds for Linux and Windows again with the forest wildlife in it: done

## WP2 Watch deer visit the river and birds take flight: done
[review](../../../.orchestrate/evidence/FAUNA/WP2-review.md)

## WP3 A deer herd finds its own way to the river, takes turns at the bank, startles at the viewer and stands on the ground it walks, and a flock circles above

**The limit is two failed reviews.** After the second, stop and tell the lead: the release then shows WP2's deer and hawk, and
[the design](DESIGN.md#if-the-herd-does-not-pass) says who puts them back and from where. So before your first merge, write in `LOG.md`
the last commit of `main` without your work, and leave `crates/` as it is. `LimbReach` stays there with its tests,
even though the scene stops calling it.

When the herd is ready for review, leave River Bend's project [its note](DESIGN.md#interfaces). It puts the herd in its own scene.

It replaces WP2's one deer and one hawk in `examples/v1-game/src/fauna.rs` and `fauna/`, where the seeded scene
rule, the waypoint walk, the hoof pins applied through `LimbReach` and `FaunaFeed` live, with
`attach_forest_fauna` in `src/content.rs` and `GameWorld::attach_fauna` in `src/host/world.rs` as the way in.
The scene rule's reading of ENVIRONMENT's day phase and rain is the part worth keeping. NPC WP3 to WP5 left the
wildlife selection in the same example, with the connections between `thrum-nav`, `thrum-npc` and the movement
rule, its drinking spots, perches and walker: use those connections from where they are, or move them to a
place both scenes share, and leave the selection's own scene and retained digests as they are. NAVIGATION WP2
left the valley's accessors for its heightfield piece, boulder placements and river depth. FOREST-ASSETS WP6
delivers the rigs under new pins, and WP2's pins stay restorable.

WP2's witness and cost code under `fauna/` proved WP2 and goes from the scene with what it measured. A Done item's
check is its record, so nothing has to keep WP1's or WP2's checks runnable.

WP3.3's tests come before the captures, because the takes show nothing useful until the rules choose right.
WP3.5's record is taken with the same build as the captures. Its check runs `scripts/fauna_animation_cost.py`, which knows only WP1
and WP2 today, so give it a WP3 case that fails when any figure WP3.5 names is missing.
