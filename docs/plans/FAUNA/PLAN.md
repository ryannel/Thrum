# FAUNA plan

The [design](DESIGN.md) goes through independent design review before WP1. Each work package ends in the running scene on native Mac and hardware Chrome.

## Open for the user

- Assumption: A deer at the bank and a bird crossing the canopy are the forest's first animals.

## WP1 See an articulated animal walk in a lit clearing

## WP4 The proving ground builds for Linux and Windows again with the forest wildlife in it

WP2's merge `4ee7fa28d` left `attach_forest_fauna` in `examples/v1-game/src/content.rs` calling
`GameWorld::attach_fauna` on every target, while the method sits in an impl that exists only on Mac and wasm with
`proving` on. Choose the gate that matches where the wildlife can run. Mac and Chrome behaviour stays as WP2 built it.

## WP2 Watch deer visit the river and birds take flight

## WP3 A deer herd finds its own way to the river, takes turns at the bank, startles at the viewer and stands on the ground it walks, and a flock circles above

Named on 9 December 2026 with [track 10](../ARCHITECTURE.md#track-10-game-ai), and given items only after the owner
approves that track's design. It moves the wildlife onto the engine's NAVIGATION, NPC and ANIMATION modules and
keeps in this module only what is the forest's own: which animals, what they do through the day, and where the bank
access points, perches and cover are. It needs NAVIGATION WP2, NPC WP3 to WP5 and ANIMATION WP2. The planner who
writes its items also rewrites [the design](DESIGN.md) to that boundary, and asks FOREST-ASSETS for the gaits a
locomotion set needs. WP1 and WP2 are unchanged, and the forest's delivery does not wait for this work package.
