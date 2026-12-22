# DYNAMICS-3D plan

A 3D game gives a thing a body, and the engine moves it: it falls, collides, stacks, rests, hangs from
joints, rides on springs and breaks, the same on every device.
[Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md), whose label each work package below carries

Before any work package, read [Mechanisms](DESIGN.md#mechanisms), [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff)
and [the seam rulings for track 15](../ARCHITECTURE.md#seam-rulings-for-track-15).

## Open for the user

- Assumption: the solver is chosen by WP1's trial against the design's five gates, as the owner's brief asks. WP1 selected the portable rules-profile kernel in `thrum-dynamics3d`.
- Assumption: a body's shape is one or more of `SIM-3D`'s spheres, capsules and cuboids. A convex hull from a model is not in the first stretch.
- Assumption: in a match a 3D body is confirmed state and is not run ahead, as in 2D, until `SESSION` WP11 qualifies coupled state.
- Assumption: public SDK `Joint3d` angular limits, cone half-angles, `angle_now()` and angular drive speeds use signed degrees (`Num`), while `thrum-dynamics3d` and `ANIMATION`'s cooked `RagdollJoint` use radians (`Number`).
- Assumption: WP9 to WP12 get their items once WP6 to WP8 and their external prerequisites (`SIM-3D` WP7 and WP8, `CONTENT-LOOP` WP25) are near landing.

## WP1 A crate is dropped, struck off-centre and hit by another under each solver that could carry 3D bodies, and one is chosen from what was measured: done

[Review](../../../.orchestrate/evidence/DYNAMICS-3D/WP1-review.md)

## WP2 Two small programs try the proposed 3D body calls: done

[Review](../../../.orchestrate/evidence/DYNAMICS-3D/WP2-review.md)

## WP3 Static, kinematic and dynamic bodies fall, turn and answer forces, torques and impulses by their mass: done

[Review](../../../.orchestrate/evidence/DYNAMICS-3D/WP3-review.md)

## WP4 Bodies slide, roll, bounce and rest on boxes, slopes and terrain, and a sensor says who came and went

Brief label H5. Add the four-point local-frame contact manifold with deterministic `u32` feature identities to `crates/thrum-sim3d` additively under [ruling 2](../ARCHITECTURE.md#seam-rulings-for-track-15), leaving `examples/sim3d-run` and `scripts/sim3d_conformance.py` untouched, and extend `scripts/dynamics3d_conformance.py` with the `manifold` vectors and `wp4` trace and cost cases. `crates/thrum-sim2d/src/bodies/` shows feature-matched soft-step warm starts, sub-step point alternation and `Begin`, `Pressed` and `End` reporting with `point`, `normal`, `speed` and `impulse`, while `FixedLevel::visit_primitives` in `crates/thrum-sim3d/src/fixed.rs` visits fixed boxes, mesh triangles and heightfield cells. Keep solver warm starts per part and level primitive in `Contacts`, while aggregating contact and sensor events per interacting partner — `(body_a, Body(body_b))` (`body_a < body_b`) or `(body_a, LevelPiece(piece))` for one `FixedLevel` piece (which WP6 maps to `b = None` in `Contact3d`, matching 2D). Keep sleeping islands for WP5 so WP4's ten-second rest is proved on awake bodies.

## WP5 A stack of crates settles, sleeps, wakes on an impact and replays the same from a save taken in contact

Brief label H6. `crates/thrum-sim2d/src/bodies/` shows sleeping-island union-find, per-body sleep timers in world state and warm-start retention across sleep and wake, while WP4 added `Contacts` (`ContactEntry` keyed by `ContactKey` with `LevelInput::piece_ids`), `SensorOverlap` and `Settings` in `crates/thrum-dynamics3d`. Static bodies, kinematic bodies, `FixedLevel` pieces and sensors must never bridge two dynamic groups into one island, and removing an earlier `FixedLevel` piece when stable `piece_ids` are supplied must wake only the island resting on the removed piece while leaving surviving pieces' warm-start keys untouched.

## WP6 Drop a crate onto a stack in the SDK workshop, push it off-centre, vary floor friction, inspect the bodies and replay the first fall headlessly, on Mac and in Chrome

Brief label H11. Add `"thrum-sim3d"` and `"thrum-dynamics3d"` to `thrum-engine` in `.config/architecture.toml` and `crates/thrum/Cargo.toml`, put the 3D body integration in its own `crates/thrum/src/physics3d.rs` module after `crates/thrum/src/physics.rs` (keeping `Collider3d` pre-registered like `Collider2d` in `crates/thrum/src/space.rs` for `GAME-SDK` WP16 to reuse, keeping an internal `LevelInput` helper and unit test for `ContactPartner::LevelPiece` -> `Contact3d { b: None }` while public-SDK WP6 floors use `Body3d::fixed()` until `GAME-SDK` WP16 wires `Level3d`, and widening `docs/sdk/errors.md`'s existing `T0241`, `T0250` and `T0251` rows to cover `Body3d`, `Collider3d::compound` and `physics3d::step`), and follow [ruling 3](../ARCHITECTURE.md#seam-rulings-for-track-15) and [`GAME-SDK-3D`'s collision rules](../GAME-SDK-3D/DESIGN.md#where-the-two-modules-could-collide-and-the-five-rules): keep `Scene::camera(Camera2d)` and `GAME-SDK` WP4's `Camera3d`, `Model` and `Sky` untouched, insert `mod bodies3d;` and `mod bodies3d_match;` alphabetically in `crates/thrum/tests/it.rs`, register only `cpu` test rows in `.config/device-tests.tsv` (the device-case ratchet cannot rise, so playable `thrum mcp` and T2 capture checks run from the evidence script), and regenerate `docs/sdk/llms.txt` and `docs/sdk/llms-full.txt` exclusively through `python3 scripts/sdk_book.py write`. `Hosted` in `crates/thrum/src/game/play/hosted.rs` currently prepares only `FrameHost::new_2d`; when a hosted scene uses 3D physics with no `Camera2d`, prepare `FrameHost::new` (`SceneKind::ThreeD`) with a fixed `SyntheticView` camera and a `SceneContribution` solids pass (after `crates/thrum-nav-overlay`) that draws active `Collider3d` primitives (and joint links in WP8) with depth and lighting without needing a cooked asset store. Build `examples/workshop-3d` after `examples/bodies-sdk` and `examples/helm-course` (default `play` feature for `src/main.rs` and `thrum mcp`, `--no-default-features` for `examples/workshop-3d-run` in `scripts/dynamics3d_conformance.py`, scenario parameters declared with `#[derive(Settings)]` via `Game::settings` for `PLAYTEST` WP9, and `examples/workshop-3d/Cargo.toml` added to `PROJECTIONS` in `scripts/sdk_release_name.py`).

## WP7 A thin panel stops a fast ball and a turning blade, and the workshop replays a fast shot at the stack from a save

Brief label H7. `thrum-sim3d` already owns translational shape sweeps (`sweep` and `FixedLevel` sweeps) and exact shape-pair distance queries; leave `examples/sim3d-run` and `SIM-3D`'s retained vectors untouched. Keep `Body.fast` in `StateEncode` and `StateDecode`, evaluate turning candidates along the step's own linear and quaternion integration path so swept-box overlaps that clear by more than contact tolerance never trigger a hit, and extend `examples/workshop-3d` with its stage-2 fast shot and pre-impact save/replay without breaking WP6's stage-1 tests.

## WP8 Doors, hanging loads and motors turn on joints, a link breaks once and the workshop exposes live hinge limits to rules and inspection

Brief label H8. After WP7; `DEFORMABLES` WP2, `SESSION` WP11, `ANIMATION` WP16 and `PLAYTEST` WP9 all wait on this work package. Match `ANIMATION` WP12's cooked `RagdollJoint` frame convention in `crates/thrum-asset/src/animation/ragdoll.rs` (local anchor plus local unit-turn frame on each body, with local `+X` as the primary hinge, slider or twist axis, radians in `thrum-dynamics3d` and signed degrees `Num` on the public SDK's `Joint3d`), and compute quaternion swing-twist angles and limit clamps strictly through `thrum_core::profile::{direction_turn, rotate_vector}` in `crates/thrum-core/src/profile/turn.rs` so `thrum-dynamics3d` calls zero platform trig functions and passes `sim2d_profile.py` across all six builds. Fold `Physics3d` solver settings and scene-declared joint and exclusion definitions into rule-set identity and keep `Joints` (including cached warm-start impulses and excluded `(StableId, StableId)` pairs) in `StateEncode` and `StateDecode` so `SESSION` WP11's incompatible-peer refusal and sleeping-jointed baseline rejoin work directly, and expose impact speed, mass ratio, floor friction and hinge limits on `examples/workshop-3d`'s `#[derive(Settings)]` struct (`Game::settings`) for `PLAYTEST` WP9 while keeping any optional stop bumper outside the tested hinge limit arc.

## WP9 A character grabs a crate, carries it through a doorway and lets go with its momentum

Brief label H2. After `SIM-3D` WP8, `DYNAMICS-3D` WP6.

## WP10 A car sits on its springs and settles after a bump

Brief label H16. After `SIM-3D` WP7, `DYNAMICS-3D` WP4.

## WP11 A car accelerates, brakes, slides and recovers by the grip under each wheel

Brief label H17. After `DYNAMICS-3D` WP10, `DYNAMICS-3D` WP7.

## WP12 Strikes at opposite ends of a wall open different holes and cutting the last support brings down the pieces above

Brief label H24. After `CONTENT-LOOP` WP25, `DYNAMICS-3D` WP7, `DYNAMICS-3D` WP8.
