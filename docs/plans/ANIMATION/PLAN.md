# ANIMATION plan

Bodies move with weight, from the motion the world committed. [Design](DESIGN.md) ·
[done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md#track-10-game-ai) ·
[research](../../design/research/GAME-AI-2026-12-09.md)

Every work package is parked until the owner approves the design. It then goes through independent design review
before WP1. Each visible work package ends in the running scene on native Mac and hardware Chrome.

## Open for the user

- Assumption: motion matching and learned animation wait for a game that brings dense captured motion. Buying or capturing that motion is the owner's decision.
- Assumption: from this module's first work package, the skeletal cook, products and skinned draw that FAUNA WP1 delivered are this module's to extend. FAUNA keeps the forest's wildlife.
- Assumption: a game chooses what a character plays in Rust through the SDK. The engine ships no animation graph editor or state-machine asset.
- Assumption: what a character is doing is world state a rule writes (an activity and a stance), and the rig says which clip or locomotion set that plays. A clip over the gait, such as a swing while walking, has a place in the pose stack and no work package.
- Assumption: a clip an activity plays once, with no clip named to follow it, gives way to the idle when it ends, and a smaller instance changes gait at a proportionally lower speed.

## WP1 A walking animal speeds up, slows, turns and stops in the clearing without its feet sliding, on the Mac and in Chrome

It starts after FAUNA WP2, which works in the same cook and sampling code and whose deer shows what stride matching
and a held hoof must do. `examples/clearing` has the fixture animal, its generator, its pose driver and
`check_footing.py`. The fixture needs a trot, a turn on the spot to each side and a spine joint, so the body can
bend between its fore and hind legs, all made by its generator: today one rigid body joint parents the neck and
all four legs. This work package builds mechanism 2 and the planted-feet part of mechanism 3, the lock and the leg solve,
because an arc, a turn on the spot and a lean cannot keep a hoof still without them. The clearing's floor stays
flat here, and probes, foot tilt, body pitch and roll and the look are WP2. The pose driver's travel code and the
leg solver and hoof hold its flat floor uses are what this work package replaces, so the clearing ends with less
code than it started with. What the clearing's bank still needs of them stays until WP2.

## WP2 Hooves and feet meet slopes, steps and banks, the body pitches with the hill, and a head follows what it watches

The clearing already has a bank (`examples/clearing/assets/bank.gltf`) beside its flat floor, and the take needs a
slope and a step as well, made by `examples/clearing/generate.py`. The ground comes from SIM-3D's published level
as it stands: its ground height and normal, and the slope limit and step height of its kinematic move. SIM-3D
changes nothing for this. `thrum-animation` keeps no GPU dependency, and its ground tests give the layer a height
and normal query of their own. WP1 left the lock and the leg solve, and this work package gives their targets the
ground. What is left of the leg solver and hoof anchors that FAUNA's clearing and bank scene wrote for one animal
goes here, so the scene code under `examples/clearing/src/` ends with none. The generator's own offline leg helper,
which authors the fixture's keyframes, stays.

## WP8 An animal drinks, lies down and gets up, and a character crouches and stands, each from what a rule said it is doing

It builds [mechanism 8](DESIGN.md#8-activities-stances-and-the-pose-stack) with the held support of mechanism 1
and the scaled stride and keyed phase offset of mechanism 2, on the locomotion, footing, ground layer and look
that WP1 and WP2 left in `thrum-animation`. The clearing's generator gains what the activity take needs: on the
fixture animal a drinking loop, a clip that lies down, a lying loop and a clip that gets up, and a two-legged
fixture with an upright and a crouched set, each an idle and a walk. The two-legged fixture is the first body
on two legs that mechanisms 2 and 3 pose, so a fault it shows in WP1's or WP2's code is fixed here. The
activity, the stance and the look target of each body in the take are written by a seeded rule in the example,
as the pace take's motion is. `Activity`, `Stance` and `LookAt` as words a game writes are GAME-SDK WP36's,
which starts after this, so nothing under `crates/thrum` changes here. The far tier is WP3, which bakes these
clips into the pose texture. Layer 2 of the pose stack, an action over the gait, is not built.

## WP3 Two thousand animals animate in view at once, and the far ones are posed by the GPU alone

Renamed from "the far ones cost the CPU nothing": a far instance still has a small record and one division for its
phase, and what it no longer has is a pose or a palette. The herd take is in the proving ground, in the clearing's
example or beside it, on ground wide enough to hold 2,000 animals from the camera to the far tier. Its animals move
by a seeded rule in the example. NPC's herds are not used, because neither module reads the other's tier. Far
instances are drawn in `crates/thrum-asset-gpu`, beside the skinned draw in `src/skin/`, as
[the design](DESIGN.md#4-cost-that-follows-the-view) says: the cooked meshlet draw (`src/draw.rs`, `src/cull.wgsl`)
and the foliage draw (`src/draw/foliage.rs`) show how that crate already chooses instances on the GPU and selects
indirect or direct. CULLING's instance path in `crates/thrum-render` is not used or changed. SCENE-VIEWS's mirror
and shadow views are used as they stand: if a far instance cannot be drawn in one without changing SCENE-VIEWS,
write the proposal in the log and end `BLOCKED`. FAUNA WP1 already samples less often at distance, which is where
the mid tier starts. The count of device cases can only fall, so what a device alone shows here is judged in WP3.1
and WP3.2, and WP3.6's tests need no device.

## WP4 Each device skins the way that measured fastest for it

`DeviceRecipe` and the capability record in `crates/thrum-render/src/capabilities` are how a path is selected,
and CULLING's WP2 is the pattern for a default that follows two measured runs. This work package adds the
clearing's views take: several near and mid animals, each in the main view, reflected in the pool and casting a
shadow in both. FAUNA WP1's mirror shot (`Shot::Mirror` in `examples/clearing/src/main.rs`) stays as it is, one
animal in the mirror alone with shadows off, because that module's inspection uses it. WP4.5's rows are taken
first, because they set each device's default, and WP4.1 and WP4.2 are captured after it. The skinned-motion
device case is extended in place and renamed so its name holds `skinning_paths`, which WP4.4's check looks for,
and its row in `.config/device-tests.tsv` follows the rename.

## WP5 A bird flaps, glides and banks from the way it is flying

The bird is a winged fixture from the clearing's generator or the bird FAUNA WP2 flies, whichever has a flap loop
and a glide on one skeleton. Its flight path is a seeded rule in the example. Taking off and landing are not part
of this. WP3's far tier exists by now, so the flying clips are baked into the set's pose texture here.

## WP6 A character with dense captured motion moves by motion matching

Parked beyond the owner's approval of the design: it waits for a game that brings the motion data. Its items are
written against [the design's account of it](DESIGN.md#6-the-place-kept-for-motion-matching-and-learned-controllers)
so the place is exact. The planner who reopens it checks them against the motion set that arrives.

## WP7 A game hears each footfall once, from marks a clip carries

It starts after GAME-SDK WP35, which builds the SDK's words for a frame function that reads marks and gives a
game a rig and a locomotion set through `thrum`. This work package adds the reading under those words in
`crates/thrum` (the package `thrum-engine`), on the delivery the SDK's frame events already have (`crates/thrum/tests/frame_events.rs` shows
it), and changes none of WP35's words: if a word is missing or cannot carry what
[the design](DESIGN.md#7-marks) says a report holds, write the proposal in the log and end `BLOCKED`. The
clearing's generator already authors the fixture's footfalls, which WP1's cook test compares the derived contacts
with, and the pace take is WP1's. The clearing is not an SDK game, so its footfall witness reads marks from
`thrum-animation` directly. AUDIO schedules no sound for an exact future moment, so a footstep sound starts on
the frame that reads the mark, at the mark's place.
