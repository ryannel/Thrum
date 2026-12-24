# Cloth and soft things
Part 1 is the book page `docs/sdk/cloth.md` as it reads when the work is done. Part 2 is for the builder.

# Part 1. Cloaks, flags, nets and things that squash
There are two kinds of cloth, and they take the same words. **`Cloth`** is for the eye. It swings, settles and streams
in the wind on each screen, and no rule can see it. **`Cloth3d`** is a thing in the world: a ball bounces off it,
somebody stands on it, a sword cuts it. `Soft` and `Soft3d` are the same pair for things that squash.

| It is | Use | It costs |
| --- | --- | --- |
| A cloak, a skirt, hair, a strap, a flag, a curtain, a sail | `Cloth` | The picture a little, the rules nothing |
| A net that stops a ball, a tarpaulin to stand on, a rope bridge's deck | `Cloth3d` | Each tick, on every machine |
| A ball, a slime or a crate that flattens as it lands | `Soft` | As `Cloth` |
| A cushion that sinks under whoever steps on it | `Soft3d` | As `Cloth3d` |

Start with the one for the eye. Change to the other when a rule must know where the cloth is.

## Give somebody a cloak
Name the cloak in the model's file and it swings. There is nothing to write in the game:
```rust
use thrum::prelude::*;
mod art;
fn hero() -> impl Spawn {
    (Transform3d::ORIGIN, Model::new(art::PERSON), Figure::new())
}
```
Here `person.glb` has a mesh called `Cloak` beside the body. It hangs from its top edge, falls down the back, lifts when
the hero runs, wraps round when they turn, and stays outside the legs and arms. It works on any rigged model, with a
[`Figure`](people.md) or with clips alone.

The tool looks in the names of meshes and of joints for `Cloak`, `Cape`, `Skirt`, `Robe`, `Scarf`, `Hair`, `Ponytail`,
`Braid`, `Strap` and `Cloth`, whatever the capitals and numbers around them:

| In the file | It becomes |
| --- | --- |
| A mesh with such a name | Cloth, held where it is highest |
| A chain of joints with one, such as `cape_01`, `cape_02` | The same, swung joint by joint |
| Anything else | It follows the bones, as always |

A chain that a clip already moves is left to the clip. Make the cloak a mesh of its own, with the skin under it left in.
It may be as detailed as you like: Thrum moves a coarse net of points, and the drawn cloak follows that.

`thrum cloth person` prints what was found, and why:
```text
person: 19 limbs, which cover 9 in 10 of its 3,242 vertices
part    from   held by          points  far   fabric
CLOAK   mesh   chest, top 5 cm  301     116   WOOL, by its name
Left to the bones: Scarf. The clip Walk moves it.
```

## Choose the stuff it is made of
Each part is a constant in the model's module. `Cloth` beside the model says what one is made of:
```rust
use thrum::prelude::*;
mod art;
fn queen() -> impl Spawn {
    let dress = Cloth::new().part(art::queen::CLOAK, Fabric::SILK).part(art::queen::HAIR, Fabric::HAIR.stiff(0.6));
    (Transform3d::ORIGIN, Model::new(art::QUEEN), Figure::new(), dress)
}
```
| Fabric | Kilograms a square metre | It |
| --- | --- | --- |
| `SILK` | 0.08 | Floats, and streams at a walk |
| `COTTON` | 0.2 | Flags, skirts and curtains |
| `CANVAS` | 0.4 | Sails and tents: keeps large folds |
| `WOOL` | 0.5 | Cloaks: heavy, soft |
| `LEATHER` | 0.9 | Straps and aprons: hardly bends |
| `NET` | 0.15 | Lets the wind through |
| `HAIR` | 0.6 | Comes back to its shape |

`.weight(0.3)` sets the weight, `.stiff(0.5)` how much it holds its shape, from 0 to 1, and `.air(0.5)` how much of the
wind it catches. `Cloth::new().still(art::queen::CLOAK)` leaves a part to the bones.

What belongs to the file, such as a part with a name of another kind, goes in `person.cloth.ron` beside it. Every field
may be left out:
```ron
Cloth(parts: { "Shawl": (fabric: WOOL, held: Joint("chest")), "pouch_strap": (fabric: LEATHER, held: BothEnds) },
    limbs: { "thigh_l": 1.1 }, reach: 0.02)
```
`limbs` makes a limb thicker, here by a tenth, and `reach` is how far cloth keeps from the skin, in metres. To choose by
hand what is held, paint a vertex attribute called `_hold` on the mesh, 1 where it must follow the bones and 0 where it
is free. In Blender, tick Attributes when you export.

## Fly a flag, hang a curtain
`Model::sheet(width, height)` is an upright rectangle, seen from both sides, and `.flat()` lays it down. `held` says
which part stays put:
```rust
use thrum::prelude::*;
const PEOPLE: Layer = Layer::new("people");
fn harbour(mut entities: Entities) {
    let flag = Model::sheet(1.8, 1.2).material(Color::hex(0xb03020));
    entities.spawn((Transform3d::at(0.9, 5, 0), flag, Cloth::new().held(Hold::Left)));
    let sail = Model::sheet(4, 5).material(Color::hex(0xe8dcc0));
    entities.spawn((Transform3d::at(6, 4, 0), sail, Cloth::new().held(Hold::Corners).of(Fabric::CANVAS)));
    let curtain = Model::sheet(2, 2.4).material(Color::hex(0x355070));
    entities.spawn((Transform3d::at(-4, 1.2, 0), curtain, Cloth::new().held(Hold::Top).meets(PEOPLE)));
}
```
- **Wind** comes from the scene's [weather](world.md), so a gust that bends the trees lifts the flag. Indoors, or in
  front of a fan, `.wind(vec3(0, 0, 2))` gives a cloth its own.
- **What it touches.** Clothes meet their wearer and the floor. A sheet meets nothing until `.meets(layers)`, and then
  whatever is on those layers and close: a person who walks through the curtain parts it with their legs.
- **Held** may be `Top`, `Bottom`, `Left`, `Right`, `Corners`, `Edges` or `Nothing`. What is held goes with the entity,
  so a flag attached to a car streams from it.
- A puff of air belongs to the screen, like a flash. Send it from a frame function:
```rust
use thrum::prelude::*;
#[derive(Component)] struct Banner;
#[derive(Event)] struct Blast { at: Vec3 }
fn blow(blasts: Events<Blast>, banners: Query<(Entity, &Transform3d), With<Banner>>, mut shown: Shown<Model>) {
    for blast in blasts.read() {
        for (banner, at) in &banners {
            let away = at.position - blast.at;
            shown.of(banner).gust((away.normalized_or_zero() * (num(20.0) / (away.length() + 1))).f32());
        }
    }
}
```

## Make it squash
`Soft` beside a body squashes the picture as it lands, and it wobbles back. The rules keep the plain ball:
```rust
use thrum::prelude::*;
fn slime() -> impl Spawn {
    let body = Body3d::dynamic().mass(20).bounce(0.3);
    (Transform3d::at(0, 3, 0), body, Collider3d::sphere(0.5), Model::sphere(0.5), Soft::JELLY)
}
```
`Soft::JELLY` loses a quarter of its height in a fall of 1.5 metres and settles in a second, `Soft::CUSHION` a seventh
and in a third of a second, and `Soft::RUBBER` less still. `Soft::by(0.4)` sets that share, up to a half.

## Let the rules touch it
Write `Cloth3d` where `Cloth` stood. It moves in [`physics3d::step`](../../sdk/bodies.md), beside the rigid bodies:
```rust
use thrum::prelude::*;
#[derive(Component)] struct Net;
#[derive(Resource, Default)] struct Score { goals: u32 }
fn pitch(mut entities: Entities) {
    let goal = Cloth3d::new().held(Hold::Edges).of(Fabric::NET);
    entities.spawn((Transform3d::at(0, 1.2, -20), Model::sheet(4, 2.4), goal, Net));
    let ball = Body3d::dynamic().mass(0.43).bounce(0.6);
    entities.spawn((Transform3d::at(0, 0.2, 0), ball, Collider3d::sphere(0.11), Model::sphere(0.11)));
    let tarp = Cloth3d::new().held(Hold::Edges).of(Fabric::CANVAS).breaks_at(4_000);
    entities.spawn((Transform3d::at(8, 2, 0), Model::sheet(4, 4).flat(), tarp));
}
fn score(contacts: Events<Contact3d>, nets: Query<(), With<Net>>, mut score: ResMut<Score>) {
    for contact in contacts.read().filter(|contact| contact.kind == ContactKind::Began) {
        score.goals += contact.entities().filter(|&hit| nets.get(hit).is_some()).count() as u32;
    }
}
```
A ball at 25 metres a second bags the net and drops. Four tonnes lie as well on a sheet as ten kilos, but this one parts
first. A character stands on it and presses it down, and `Space3d` finds it as any collider.

| Call in a rule | What it does |
| --- | --- |
| `cloth.cut(from, to)` | Parts the threads that the line crosses, both points in the world |
| `cloth.let_go(Hold::Left)`, `cloth.hold(Hold::Left)` | Frees an edge, or holds it where it is now |
| `cloth.push(impulse)` | A shove over the whole of it, in newton seconds |
| `cloth.at(0.5, 0.5)` | Where a point of it is, from its left and top edges, 0 to 1 |
| `cloth.load()` | The most that any thread carries, in newtons |
| `.to(entity)` | Holds on to another body instead of the world, as a [joint](joints.md) does |
| `.breaks_at(4_000)` | A thread that carries more parts, and `Broke3d` says where |

A sheet for the rules has at most 144 points, 12 by 12. `.points(8, 8)` makes it coarser and cheaper. **A single line**
is a [rope](joints.md): `Rope3d`. `Soft3d::by(0.3)` beside a body makes a cushion, a bed or a tyre that sinks where it
is pressed and carries what lies on it.

## Good to know
- **It is the same picture twice.** Played again from the start, or captured at a tick, a cloak hangs in the same folds.
  Two players in a match each see folds of their own.
- It stands still while the game is paused, and goes along when its wearer is put somewhere else.
- It feels at most 1.2 g of a character's start, stop or turn, for characters in games turn faster than people can. For
  a whip or a comet's tail, `.lively()` lets it feel everything.
- **How many.** The four largest in the picture get every point and the next sixteen a third of them. The rest follow
  the bones. That is about 2 milliseconds a tick, and `thrum mcp` says who got what.
- Cloth passes through itself and through other cloth. Give a cloak over a skirt a larger `reach`.

## When it looks wrong
In `thrum mcp`, `cloth` with an entity answers for the shown tick: each part, its points, how far it is stretched, and
the limb it is deepest inside. `picture` with `show` of `["cloth"]` draws the net and the limbs over the model. A test
reads the same:
```rust
#[test]
fn the_cloak_stays_out_of_the_legs() -> Result {
    let mut game = game().test()?;
    let hero = game.single::<With<Figure>>()?;
    for tick in 0..240 {
        game.steer(Walk::GO, [vec2(0, 1), vec2(1, 0), vec2(-1, -1), vec2(0, 0)][tick / 60]);
        game.step()?;
        game.screen().picture(true)?;
        let cloak = game.screen().cloth(hero, art::person::CLOAK).unwrap();
        assert!(cloak.inside < 0.005, "{cloak:?}");
    }
    Ok(())
}
```
| What you see | What to change |
| --- | --- |
| A knee or an elbow shows through | Look at the limbs with `show`. Thicken that one under `limbs:`, or raise `reach` |
| It stands off the body | The other way round: a limb is too thick, or `reach` too large |
| It slides off, or is held in the wrong place | Paint `_hold` |
| It looks like paper | Lower `.stiff`, or choose a heavier fabric |
| It streams flat behind a running hero | Lower `.air` or raise `.weight` |
| A net lets a small ball through | Its holes are wider than the ball: raise `.points` |

# Part 2. Build notes
"Measured" means a probe with this kernel on the template's person: 19 joints, its walk and run, and a cloak of 4,697
drawn vertices. For eleven seconds it stands, starts at 25 m/s², runs at 5 m/s, turns back, circles, walks and stops.
Release builds on an M3 Max, one thread, at a load of 30 to 110, and Node's V8, which is Chrome's, for the browser.

`thrum-deformables` has a proved kernel of points, but no moving pins, no limbs and no wind, and it sweeps every point
through the level. Nothing draws cloth. `ModelInstances` draws a skin of up to 255 joints from rows written afresh for
each picture, and the figure host (`crates/thrum/src/game/figures.rs`, being built) walks each body by ticks.

## Two solvers, one set of words
| | For the eye | For the rules |
| --- | --- | --- |
| Who steps it | The figure host's neighbour, `game/cloths.rs`, in `ScreenState` | `physics3d::step` |
| How | Points and lengths, one pass a sub-step (XPBD) | All points and what lies on them in one matrix |
| Touches | Limbs, the floor, eight colliders near it, one way | Bodies and the level, both ways |
| Kept | Never | World state: saved, sent, rewound |

They are two components and not one with a switch, because a rule that asks an eye's cloth where it is must not compile.
`Cloth` has no `cut`, no `at` and no `load`. `Hold` and `Fabric` belong to both. A `Body3d` beside `Cloth` is not the
switch either: a crate with a flag on it has one.

**One solver for both was tried and fails.** In the eye's way, with one pass a sub-step a crate of 400 kg on a sheet of
6 stretched it by 182%, and with four passes of eight sub-steps, at four times the price, still by 63%.

## The eye's kernel
It goes in `thrum-deformables` in place of the kernel and fixtures there, in the rules' arithmetic (`+ - * / sqrt` on
`Number`). That costs nothing, and the Mac and V8 then end 600 ticks on one digest, for
`scripts/deformables_conformance.py` to go on proving. Each tick, in order:
1. **Carry.** What the wearer did beyond 12 m/s² and one turn a second is not felt: move all free points along by the
   rest. Without this a hard turn throws a cloak out level, over the shoulders.
2. **Gather** the pairs of a point and a limb that can meet in this tick, by both their speeds. About 360 for 19 limbs
   and 320 points, so the sub-steps test 6% of them.
3. **Sub-steps** of 1/480 s, 8 in a tick of 1/60. In each: gravity, damping 0.4 a second, and air along each point's
   normal, `(wind - v)·n`, at `0.17 / weight`, held to half of what would stop it; held points between their places at
   the two ticks; each length once, in cooked order; leashes; limbs, moved to this sub-step; then speeds from places.
   What a fabric's `stiff` adds is a pull toward where the bones would have the point.
- **Lengths** are the net's edges, rigid when stretched and soft when shortened (3e-4 m/N), and a soft one across each
  pair of faces for the bend. Real cloth buckles where it is squeezed, and a net that cannot looks like crumpled paper.
- **A leash** holds each point within 1.02 of its way along the cloth to the nearest held one, so none stretches.
- **A limb** is a cone with round ends. A point at `t` along it and `r` out is nearest to the ball at `t - r tan(a)`,
  where `sin(a)` is the difference of radii over the length: one square root and no search. Push out, then rub: friction
  0.3 against the limb's own movement.
- **The middle of each face near a limb meets it too,** pushing its three points. This is what ends the cutting:

| Points, cloth 2 cm off the skin | Deepest drawn vertex in a limb, in 600 ticks | Ticks over 5 mm |
| --- | --- | --- |
| 208, points alone; with the middles | 50 mm; 6 mm | 35; 2 |
| 320, points alone; with the middles | 11 mm; 0 mm | 1; 0 |
| 301 of an uneven mesh, points alone; with the middles | 15 mm; 1 mm | 4; 0 |

With limbs and distances as [the cook](#what-the-cook-makes) makes them, no vertex of coat, trousers or boots showed
through at all, in 200 pictures of the course and in each of three nets of 225 to 320 points.

**On the processor.** The same cloak on the M3 Max's GPU took 112 dispatches a tick:
| Every point, 8 sub-steps | Processor, Mac | Processor, V8 | GPU, Metal |
| --- | --- | --- | --- |
| 1 cloak of 320 points | 0.15 to 0.28 ms | 0.15 to 0.29 ms | 0.19 ms, and 0.04 to encode |
| 20 of them | 3 to 6 ms | 3 to 6 ms | 0.23 ms |
| 20 of 99 points, 6 sub-steps | 0.7 to 1.1 ms | 0.7 to 1.5 ms | |

The lower figure is for points alone at a load of 38, the higher for all of this at 66. For a hero the GPU gains
nothing. For twenty at full size it wins by ten times, but coarse nets make the crowd cheap enough here, and on the
processor the pose is at hand, a windowless test sees the cloak, and a rewind can start again. Turn to the GPU when a
game shows a hundred. The browser's SIMD flag alone changed nothing: sort the lengths by colour if a tick must get
cheaper.

## A picture that comes out the same
- **Ticks move it, never pictures.** The host already notes each figure's place at each tick. Each near body with cloth
  is posed once more at the tick itself, and the cloth steps from there. A picture draws each point between its last two
  places, by the picture's own share of the tick. So 60 and 120 pictures a second show the same cloth.
- **The start.** The cook hangs each cloth over the idle's first frame for 90 ticks and keeps the result. A cloth that
  comes into view starts in that shape, at the wearer's speed, 16 ticks back, from the samples the host already queues,
  and steps up to now. It costs 4 ms for a hero, so start at most two in a picture; the others follow the bones until
  then. In a running person it looks right from its first picture, but its folds are its own: after 60 ticks half its
  points were within 1 to 8 cm of the cloak that ran all along, and the last twentieth 5 to 70 cm away.
- **So a rewind cannot guess.** In a `dev` build the host keeps every near body and its cloths once in 60 ticks, for the
  480 ticks it keeps samples: 8 KB a cloak each time. A rewind starts from the last one kept and steps with the same
  samples, and the same bits come out if the level under the feet is the same. This makes feet exact too, where [the
  people chapter](people.md) promised only close.
- **A cut** (`state.cuts`), a new model and a correction of your own character carry the points along whole. **A pause**
  has no ticks. **A capture** at a tick has played the same ticks. In another view, or at another picture rate, a cloth
  may have come into view at another tick; test only one that stays in view.

## What the cook makes
- **Limbs,** a product of every rigged model that has cloth. For each joint, take the vertices it carries most, the
  cloth's own left out. A joint with one child runs a cone from itself to the child, with the radius that covers 92% of
  the near and of the far half. Any other takes the long axis of its vertices. It must end at the joint: cones that
  stopped short left a bent elbow bare. At 85% the coat's hem showed at the thighs, in up to five vertices.
- **A point that stands closer to a limb in the file than `reach`,** or inside it, keeps that distance to that limb, and
  the middle of a face keeps the least of its three. Without this, fat limbs push the cloak off the shoulders in spikes.
  `inside` counts from the same distance.
- [Ragdolls](joints.md) want twelve shapes of the same limbs. Find the limbs once, for both, and let a limb corrected in
  either file count for both.
- **A net,** from any mesh. Weld it. Pick vertices, the rim first, each the farthest along the surface from those
  picked, until none is over 6 cm away. Give each drawn vertex to its nearest point. Three points whose shares meet in a
  drawn triangle are a face. This made 301 points and 539 faces from the uneven cloak in 0.13 s. A second net at 10 cm,
  116 points, is for people farther off.
- **Held** are the points within 5 cm of a piece's highest, by the bones that carry them there, or what `_hold` says. A
  piece is what hangs together once gaps under 1 cm are closed, so cards of hair become one.
- **Joints that swing** are a net too: points at the joints, lengths down each chain and across to its neighbours, held
  at the first. Each joint then turns from its own point to the next. glTF's `VRMC_springBone` lists such chains and
  round limbs; read it when a game brings such a file.

## Drawing it
**A point is a joint.** Each carries a frame, the affine move that best takes its rest edges and normal to those it has
now, and each drawn vertex follows the four points nearest along the surface, each by `(1 - d / d5)²`, `d5` being the
fifth's distance. So cloth is one more skin for `ModelInstances`, with shadows, motion and cut-outs as they are, and it
looks as smooth as its own mesh. The frames of 208 points take 12 µs, and 320 points are 15 KB, twice for motion.
- The cooked skin takes at most 255 joints (`MAX_JOINTS`). Cloth is a product of its own with up to 1,024 points, and a
  third kind of `Geometry` in `instances/draw.rs`. A model with cloth is then two draws a material.
- Its box is not the model's: give the frame the points' own, or a cloak's shadow is cut off.
- **What is far follows the bones** by the weights in the file. A mesh that has none follows the joint that holds it.

## The rules' sheet
A sheet is up to 144 points with a mass, and springs between neighbours that pull at 5% stretch what its fabric is made
for. In each of the step's four sub-steps the pushes of all its points, and of each body that lies on it, come out of
one system, `(M + hD + h²K) Δv = h(f + hKv)`, by Cholesky in a band as wide as a row of points, with the bodies as a
border. It is [the joints'](joints.md) way, solved for the points because a sheet has more threads than points.

| Dropped from 0.6 m on a sheet of 6 kg, 4 m wide | 10 × 10 points | 14 × 14 points |
| --- | --- | --- |
| 10 kg; 400 kg; 4,000 kg: stretched at the end by | 6; 5; 5% | 8; 4; 4% |
| A tick, one sheet, Mac | 0.65 ms | 1.6 ms |

- **Contacts are rows of the same matrix:** a spring along the way out, and rubbing as a drag no greater than its share
  of the push. A point keeps the side of a body it came from. With points alone a ball of 11 cm went between points 27
  cm apart, so a body smaller than two gaps meets the triangles.
- A sheet is an island's member: it wakes, sleeps and is put in order with its bodies. Points are in `PhysicsParts3d`,
  24 bytes each, under the entity's `StableId` as a ragdoll's limbs are. A contact names the entity.
- **Standing on it.** `Space3d` takes its triangles, 2 cm thick, as the last step left them. A `Rider` on it weighs 75
  kg at its feet in the next step, and is carried by the face it stands on.
- **A cut** doubles the points along the threads nearest the line. The drawn sheet gives each square its own vertices,
  so the gap opens without a new mesh. Cooked for no file: only `Model::sheet` can be a `Cloth3d` at first.
- `Soft3d` is a cage of up to 4 × 4 × 4 points in the same solve, and `Soft` the same cage in the eye's kernel, pulled
  to the rigid pose at 160 a second squared and stopped by the planes in `PhysicsContacts3d`. A cube of a metre that
  fell 1.5 m was pressed to 0.75 of its height and 1.15 of its width and was calm in a second, for 65 µs.

## What it must not break
- **A game with no cloth ships none of it.** The generated catalogue installs the host when a model has cloth, and so
  does `Model::sheet` with `Cloth`, as `Figure` does. Prove it on an exported wasm, and on the figure's own path.
- **A windowless test sees cloth,** from the store, as it sees feet.
- **Matches.** `Cloth` and `Soft` are data that rules may change, a few bytes. Your own character's cloth follows the
  predicted body, and a `Cloth3d` is confirmed state and never runs ahead.
- **A saved model** cooks beside the running one. The cloth starts again in the new shape. A new `.cloth.ron` value that
  changes no part needs no build.

## Slices
Judged on the Mac and in Chrome, in motion, by somebody who did not build it, the whole look first.
1. **A cloak on the template's person.** After the people chapter's first slice. `person.py` writes one. The limbs, the
   net, the kernel, the host, the drawing, `game.screen().cloth` and `thrum cloth`. *Proof:* the page's test passes; the
   course above and a figure of eight show no leg through the cloak and no jump at a cut; one digest from one recorded
   run of poses on the Mac, in Chrome and on the simulator; two runs captured at one tick are the same picture.
2. **Anybody's clothes.** Joint chains, `Cloth` with parts and fabrics, `.cloth.ron`, `_hold`, a skirt, hair and a
   strap, and coarse nets. *Proof:* three models from different tools, one with a skirt and one with joints in its cape,
   need no file beside them; twenty people run for under 3 ms a tick in Chrome; an iPhone is timed.
3. **See it, and go back to it.** `cloth` and `show` in `thrum mcp`; bodies and cloths kept for a rewind. *Proof:* with
   the tools alone an agent finds a limb made too thin, and a rewind of 200 ticks shows the same picture, bit for bit.
4. **Flags, sails and curtains.** After the weather. `Model::sheet`, `held`, the wind, `meets`, `gust`. *Proof:* a flag,
   the trees and the flag's shadow answer one gust; a person walks through a curtain and it hangs again within three
   seconds.
5. **It looks like cloth.** The sheen along folds from `KHR_materials_sheen`, and light through thin stuff from
   `KHR_materials_diffuse_transmission`, by the lobe `synthetic/translucent.rs` has for leaves. *Proof:* silk, wool and
   canvas with one colour are told apart in a still, and a sail with the Sun behind it glows.
6. **`Soft`.** *Proof:* a slime hops down stairs, a ball bounces, and without `Soft` the rules end on the same digest.
7. **A net and a tarpaulin.** After the joints' third slice. *Proof:* a ball at 25 m/s stays out of the net's far side
   from 200 starts; ten crates of up to four tonnes come to rest on a tarpaulin and sleep; one digest everywhere, saved
   and rewound in the middle; no tick over 2 ms in Chrome with one sheet of 144 points.
8. **Stand on it, cut it, let it go.** *Proof:* a person walks over a tarpaulin and falls through where it was cut, in a
   match with dropped ticks. Somebody else plays with it for five minutes.
9. **`Soft3d`.** Leave it if no game has asked. *Proof:* a crate thrown on a cushion sinks, stops and sleeps.

## Considered and dropped
- **Bones that swing one by one** are cheap, but a cloak needs them tied to each other, and then it is this.
- **Vertex block descent, plain or augmented,** wins on a large mesh on a GPU. At eight small steps a cloak has no error
  to win back, and the rules' sheet wants the exact answer. **Learned cloth** is trained for one garment on one body.
- **A distance field of the body** fits closer than cones and must follow every pose. A **sphere behind each vertex**
  (Unreal, Jolt) suits tight clothes and does nothing for a cloak a hand's breadth away.
- **Offset geometric contact** keeps cloth out of cloth: for when layered clothes matter.
- **Cloth in the rules that the picture then smooths** would make every cloak cost every machine and match.

## Open
- **No bought character was tried.** The uneven cloak was made here. Clothes with two layers, millimetres apart, should
  become one net: join vertices that face opposite ways within 1.5 cm. Slice 2 finds out.
- **The net's folds** are a little lumpier than those of an even grid of the same size. Try an artist's own rows.
- **The pose at the tick** is one more for each near body: 13 to 75 µs by the people chapter, for slice 1 to time.
- **An iPhone** was not timed. If it is slow, take sub-steps from the crowd first, down to four, and then points.
- **A crate on a sheet kept rocking** after ten seconds, at 1 to 80 cm a second, as its contacts came and went, and it
  could slide but not turn. Slice 7 starts with the joints' push-out and their rule for sleep.
- **The flag** was judged in stills at 8 m/s, where it folds and its corner goes 1.6 m to and fro. Its beat was slow,
  0.6 a second, against 2 to 2.5 at 15 m/s. Slice 4 tunes the air by eye, and slice 2 `stiff`, which nobody has seen.
- **A sitting person's cloak** passes through the chair until slice 4 brings `meets`.
