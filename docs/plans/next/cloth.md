# Cloth and soft things
Part 1 is the book page `docs/sdk/cloth.md` as it reads when the work is done. Part 2 is for the builder.

# Part 1. Cloaks, flags, nets and things that squash
There are two kinds of cloth, and they take the same words. **`Cloth`** is for the eye: a cloak, a skirt, hair, a strap,
a flag, a curtain, a sail. It swings, settles and streams in the wind on each screen. No rule can see it, and it costs
the rules nothing. **`Cloth3d`** is a thing in the world: a net that stops a ball, a tarpaulin to stand on, a sheet that
a sword cuts. It costs each tick on every machine. **`Soft`** and **`Soft3d`** are the same pair for things that squash:
a slime that flattens as it lands, and a cushion that sinks under whoever steps on it. Start with the one for the eye.

## Give somebody a cloak
Name the cloak in the model's file and it swings. There is nothing to write in the game:
```rust
use thrum::prelude::*;
mod art;
fn hero() -> impl Spawn {
    (Transform3d::ORIGIN, Model::new(art::PERSON), Figure::new())
}
```
Here `person.glb` has a mesh called `Cloak` beside the body. It hangs from its top edge, lifts when the hero runs, wraps
round when they turn, and stays outside the legs and arms. Any rigged model will do, [`Figure`](people.md) or not.

The tool reads the names of meshes and joints a word at a time, whatever the capitals and numbers: `cape_01` and
`LongCape` have the word Cape, and `Clothes` does not have the word Cloth.
| In the file | It becomes |
| --- | --- |
| A mesh called Cloak, Cape, Skirt, Ponytail or Braid | Cloth, held where it is highest |
| Two or more joints in a row with one of those names, or Hair, Robe, Scarf or Strap | The same, swung joint by joint |
| A mesh called Hair, Robe, Scarf, Strap or Cloth | It follows the bones, and the tool offers the line that frees it |
| Anything else, and any mesh that lies on the body all over | It follows the bones, as always |

A chain that a clip already moves is left to the clip. Make the cloak a mesh of its own, as detailed as you like, with
the skin under it left in. Thrum moves a coarse net of points, and the drawn cloak follows that. `thrum cloth person`
prints what was found, and why:
```text
part    from   held by          points  far   fabric
CLOAK   mesh   chest, top 5 cm  303     116   WOOL, by its name
Left to the bones: Scarf. The clip Walk moves it.
Left to the bones: Hair. To let it swing, put `"Hair": ()` under parts in person.cloth.ron.
```

## Choose the stuff it is made of
Each part the tool frees or offers is a constant in the module of its model:
```rust
use thrum::prelude::*;
mod art;
fn queen() -> impl Spawn {
    let dress = Cloth::new().part(art::queen::CLOAK, Fabric::SILK).part(art::queen::HAIR, Fabric::HAIR.stiff(0.6));
    (Transform3d::ORIGIN, Model::new(art::QUEEN), Figure::new(), dress)
}
```
| Fabric | Kilograms a square metre | It | Takes a drop of |
| --- | --- | --- | --- |
| `SILK` | 0.08 | Floats, and streams at a walk | 75 kg |
| `COTTON` | 0.2 | Flags, skirts and curtains | 400 kg |
| `CANVAS` | 0.4 | Sails and tents: keeps large folds | 1,000 kg |
| `WOOL` | 0.5 | Cloaks: heavy, soft | 75 kg |
| `LEATHER` | 0.9 | Straps and aprons: hardly bends | 1,000 kg |
| `NET` | 0.15 | Lets the wind through, and takes the pace off a ball | 75 kg |
| `HAIR` | 0.6 | Comes back to its shape | |

The last column is for [`Cloth3d`](#let-the-rules-touch-it): what may fall 60 cm onto a sheet of 4 by 4 metres and
stretch it by less than a tenth. `.weight(0.3)` sets the weight, and `.stiff(0.5)` how much it holds its shape, from 0
to 1. `.air(0.5)` is how much of the wind it catches, and `.strong(4)` makes it carry four times as much.
`Cloth::new().still(art::queen::CLOAK)` leaves a part to the bones.

What belongs to the file goes in `person.cloth.ron` beside it, every field optional. Naming a part frees it:
```ron
Cloth(parts: { "Shawl": (fabric: WOOL, held: Joint("chest")), "bag_strap": (fabric: LEATHER, held: Ends), "Hair": () },
    limbs: { "thigh_l": 1.1 }, reach: 0.02)
```
`limbs` makes a limb thicker, here by a tenth, and `reach` is how far cloth keeps from the skin, in metres. To choose by
hand what is held, give the mesh a colour attribute called `_hold` in Blender, white where the cloth must follow the
bones and black where it is free, and tick Attributes when you export. A number at each vertex, 0 to 1, does too.

## Fly a flag, hang a curtain
`Model::sheet(width, height)` is an upright rectangle, seen from both sides, and `.flat()` lays it down:
```rust
use thrum::prelude::*;
const PEOPLE: Layer = Layer::new("people");
fn harbour(mut entities: Entities) {
    let flag = Model::sheet(1.8, 1.2).material(Color::hex(0xb03020));
    entities.spawn((Transform3d::at(0.9, 5, 0), flag, Cloth::new().held(Hold::Left)));
    let curtain = Model::sheet(2, 2.4).material(Color::hex(0x355070));
    entities.spawn((Transform3d::at(-4, 1.2, 0), curtain, Cloth::new().held(Hold::Top).meets(PEOPLE)));
}
```
- **Wind** comes from the scene's [weather](world.md), so a gust that bends the trees lifts the flag. Indoors, or in
  front of a fan, `.wind(vec3(0, 0, 2))` gives a cloth its own.
- **What it touches.** Clothes meet their wearer and the floor. A sheet meets nothing until `.meets(layers)`, and then
  whatever is on those layers and close: a person who walks through the curtain parts it with their legs.
- **Held** is a `Hold`: `Top`, `Bottom`, `Left`, `Right`, `Ends` (left and right), `Corners`, `Edges` or `Nothing`. On a
  worn part, `Top` is its highest 5 cm, `Ends` the two places farthest apart, and `Joint("chest")` all that this joint
  carries. What is held goes with the entity, so a flag attached to a car streams from it.
- **`.slack(0.1)`** cuts it a tenth larger than its place, so a curtain hangs in folds. `Cloth` starts with none, and
  `Cloth3d` with 0.04, which is what lets a tarpaulin sag.
- **A puff of air** belongs to the screen: `shown.of(banner).gust(push)`, `shown` being a `Shown<Model>`.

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
fn pitch(mut entities: Entities) {
    let net = Cloth3d::new().held(Hold::Edges).of(Fabric::NET);
    entities.spawn((Transform3d::at(0, 1.2, -20), Model::sheet(4, 2.4), net));
    let ball = Body3d::dynamic().mass(0.43).bounce(0.6);
    entities.spawn((Transform3d::at(0, 0.2, 0), ball, Collider3d::sphere(0.11), Model::sphere(0.11)));
    let tarp = Cloth3d::new().held(Hold::Edges).of(Fabric::CANVAS).breaks_at(12_000);
    entities.spawn((Transform3d::at(8, 2, 0), Model::sheet(4, 4).flat(), tarp));
}
```
The net only stops the ball. To count goals, put a [sensor](../../sdk/bodies.md) behind the line and score the ball
once, since a keeper touches the net too and a ball in it bounces. The tarpaulin holds a crate of 400 kilos dropped from
60 cm and tears under a tonne. A character stands on it, and `Space3d` finds it as any collider. The deck of a rope
bridge is held at its `Ends`.
| Call in a rule | What it does |
| --- | --- |
| `cloth.cut(from, to)` | Parts the threads that the line crosses, both points in the world |
| `cloth.let_go(Hold::Left)`, `cloth.hold(Hold::Left)` | Frees an edge, or holds it where it is now |
| `cloth.push(impulse)` | Shoves all of it, in newton seconds |
| `cloth.at(0.5, 0.5)` | Where a point of it is, 0 to 1 from its left and top |
| `cloth.load()` | The most that any thread carries, in newtons |
| `.to(entity)` | Holds on to another body instead of the world, as a [joint](joints.md) does |
| `.breaks_at(12_000)` | A thread that carries more parts, and `Broke3d` says where |

A sheet for the rules has 144 points, 12 by 12, and `.points(8, 8)` makes it coarser and cheaper. **A single line** is a
[rope](joints.md): `Rope3d`. `Soft3d::by(0.3)` beside a body makes a cushion, a bed or a tyre that sinks where it is
pressed and carries what lies on it.

## Good to know
- **The same picture twice.** Played again or captured at a tick, a cloak hangs in the same folds, though each player in
  a match sees folds of their own. It stands still in a pause and in a [hit stop](feel.md#stop-for-a-blow), and goes
  along when its wearer is put elsewhere. When the camera cuts to people who run, their cloaks already stream.
- It feels at most 1.2 g of a character's start, stop or turn, for characters in games turn faster than people can. For
  a whip or a comet's tail, `.lively()` lets it feel everything.
- **How many.** The four largest in the picture get every point, the next sixteen a third, and the rest follow the
  bones: 3 to 4 milliseconds a tick with all twenty, and half a millisecond for one hero. The game's lower quality
  setting gives two and ten, for about half of it. `thrum mcp` says who got what.
- Cloth passes through itself and through other cloth. Give a cloak over a skirt a larger `reach`.

## When it looks wrong
In `thrum mcp`, `cloth` with an entity answers for the shown tick: each part, its points, how far it is stretched, and
the limb it is deepest inside. `picture` with `show` of `["cloth"]` draws the net and limbs. A test:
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
        assert!(cloak.inside < 0.01, "{cloak:?}");
    }
    Ok(())
}
```
| What you see | What to change |
| --- | --- |
| A knee shows through, or it stands off the body | Look with `show`. Change that limb under `limbs:`, or `reach` |
| It slides off, or is held in the wrong place | Say `held` in the `.cloth.ron`, or paint `_hold` |
| It looks like paper; it streams flat behind a running hero | Lower `.stiff`; lower `.air` or raise `.weight` |
| A sheet stretches like rubber | It carries more than its fabric is for: `.strong(4)` |

# Part 2. Build notes
"Measured" means a probe with this kernel on the template's person: 19 joints, its walk and run, and a cloak of 4,697
drawn vertices, uneven as an artist's. For eleven seconds it stands, starts at 25 m/s², runs at 5 m/s, turns back,
circles, walks and stops. Release builds on an M3 Max, one thread, load 20 to 75, and Node's V8, which is Chrome's.

`thrum-deformables` has a proved kernel of points, without moving pins, limbs or wind. Nothing draws cloth.
`ModelInstances` draws a skin of up to 255 joints from rows written for each picture, and the figure host
(`crates/thrum/src/game/figures.rs`, being built) walks each body by ticks.

## Two solvers, one set of words
| | For the eye | For the rules |
| --- | --- | --- |
| Who steps it | The figure host's neighbour, `game/cloths.rs`, in `ScreenState` | `physics3d::step` |
| How | Points and lengths, one pass a sub-step (XPBD) | All points and what lies on them in one matrix |
| Touches | Limbs, the floor, eight colliders near it, one way | Bodies and the level, both ways |
| Kept | Never | World state: saved, sent, rewound |

They are two components and not one with a switch, because a rule that asks an eye's cloth where it is must not compile:
`Cloth` has no `cut`, `at` or `load`. `Hold` and `Fabric` are one type each, in code and in the file; a worn part
refuses `Left`, `Right`, `Corners` and `Edges`. **One solver for both was tried and fails:** under a load, [lengths one
by one](#the-rules-sheet) never come to rest. For a cloak, which carries nothing, they are right and cost a fifth.

## The eye's kernel
It goes in `thrum-deformables` in place of the kernel and fixtures there, in the rules' arithmetic (`+ - * / sqrt` on
`Number`). That costs nothing, and the Mac and V8 end 600 ticks on one digest, for `scripts/deformables_conformance.py`
to go on proving. Each tick, in order:
1. **Carry.** What the wearer did beyond 12 m/s² and one turn a second is not felt: move all free points along by it, or
   a hard turn throws the cloak over the shoulders.
2. **Gather** the pairs of a point and a limb that can meet in this tick, by both their speeds: 6% of all pairs.
3. **Sub-steps** of 1/480 s, 8 in a tick of 1/60. In each: gravity; damping 0.4 a second; air; `stiff`; held points
   between their places at the two ticks; each length once, in cooked order; leashes; limbs, moved to this sub-step;
   then speeds from places.
- **Air** speeds a point up along its normal `n` by `air × 0.17 / weight × (|b| + 2) × b`, where `b = (wind - v)·n`, and
  by no more than half of `b` in a sub-step. The 2 m/s is the drag of still air. Without it a cotton curtain blown on
  for a second is 32 cm out three seconds later, and with it 1 cm. Plain damping would do that too, and deaden the flag.
- **`stiff`** speeds a point toward where the bones would have it by `900 stiff²` a second squared for each metre
  between, and damps its speed against that place's by `18 stiff` a second.
- **Rest.** A point slower than 3 cm/s loses `20 × (1 - speed / 3 cm/s)` of its speed a second. Ten seconds after a run,
  the wearer frozen, no point of a cooked net goes 1 mm in a second. Without this and the still air some go 1 cm.
- **Lengths** are the net's edges, rigid when stretched and soft when shortened (3,000 N/m, or the bend if that is
  more), as real cloth buckles where it is squeezed, and one across each pair of faces for the bend. A sheet's are the
  same. A bend between every second point of an even grid is no substitute: it crawls by 12 mm a second for ever.
- **A leash** holds each point within 1.02 of its way along the cloth to the nearest held one, so none stretches.
- **A limb** is a cone with round ends. A point at `t` along it and `r` out is nearest to the ball at `t - r tan(a)`,
  where `sin(a)` is the difference of radii over the length: no search. Push out, then rub, at 0.3.
- **The middle of each face near a limb meets it too,** pushing its three points. This is what ends the cutting:

| Net, cloth 2 cm off the skin; 200 pictures | Deepest drawn vertex in a limb, points alone | With the middles |
| --- | --- | --- |
| 116 points, 4 sub-steps | 63 mm; 224 of the body's vertices show | 15 mm; none show |
| 303 points, 8 sub-steps | 11 mm; 1 shows | 6 mm; none show |

First values, seen on that cloak, for slices 2 and 4 to tune by eye. Bend is for points 6 cm apart:
| | SILK | COTTON | WOOL | CANVAS | LEATHER | NET | HAIR |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Bend, N/m | 20 | 200 | 1,000 | 5,000 | 20,000 | 20 | 200 |
| `stiff`; `air` | 0; 1 | 0; 1 | 0; 1 | 0; 1 | 0.3; 1 | 0; 0.3 | 0.4; 1 |
| Rules: stretch, kN/m; loss, ms | 50; 40 | 200; 40 | 100; 40 | 540; 40 | 540; 40 | 20; 300 | 100; 40 |

## What it costs, and who gets how many points
| Nets as the cook makes them, best and median, load 41 to 55 | Mac | V8 |
| --- | --- | --- |
| Full: 303 points, 8 sub-steps | 0.20, 0.26 ms | 0.24, 0.32 ms |
| Coarse: 116 points, 4 sub-steps | 0.04, 0.06 ms | 0.05, 0.07 ms |
| 4 full and 16 coarse; 2 and 10 | 1.7, 1.9 ms; 1.0, 1.1 | 2.1, 2.3 ms; 1.2, 1.3 |

**The budget for twenty is 4 ms a tick in Chrome:** 2.3 for the cloth, 0.3 to 1.5 for one more pose of each body, and
0.2 a picture for the points' frames. If slice 2 measures more, first the coarse go to ten, then the full to two, the
lower setting. Counts come from the setting and never from a clock, or two runs would differ.

**On the processor.** On the M3 Max's GPU one cloak took 0.23 ms and twenty as much. A crowd gains there and a hero
nothing, but here the pose is at hand, a windowless test sees the cloak and a rewind can start again.

Ranks are settled at a tick, as the figures' tiers are (`TierState`), by size in the picture. A body takes another's
place only when it is a fifth larger, and keeps a place for half a second at least.
- **Between the nets the state is copied.** The coarse net's points are the first of the full one's. Going down keeps
  those with their speeds; going up places the others by the drawing's own frames, in 30 µs. In that tick a drawn vertex
  moves 4.9 cm past the body at 95%, against 4.5 in any other. Two unrelated nets jump 15.
- **To and from the bones it is blended.** Keep each point's distance from its new place, in the wearer's frame, and let
  it die over 0.3 s; coming, start the coarse net as below. That moves 1.7 cm going and 6.1 coming, and without it 50.

## A picture that comes out the same
- **Ticks move it, never pictures.** Each near body with cloth is posed once more at the tick itself, from the sample
  the host has, and the cloth steps from there. A picture draws each point between its last two places, by its own share
  of the tick, so 60 and 120 pictures a second show the same cloth.
- **Only ticks in which the rules ran count.** A pause and a hit stop (`rules_wait()`, [feel](feel.md)) take no sample,
  so the cloth takes no step, and pictures hold the share of the tick they had, as the world's clips do.
- **The start.** The cook hangs each cloth over the idle's first frame for 90 ticks, runs it on the spot through each
  gait in the wind of its pace, and keeps the resting shape and each gait's mean over a cycle. A cloth that comes into
  view takes the shape of its gaits' weights, at the wearer's speed, one tick back, and steps that tick on the coarse
  net. A full one is then placed from it. It costs 0.1 ms each with its pose, so there is no queue.
- **A camera that cuts** to people running is that start for all of them in the first picture, with no blend. In the
  next three ticks a vertex moves 4.8 cm past the body at 95%, against 3.8 for a cloak that ran all along;  from the
  standing shape it is 12, and 7.6 with eight ticks back. The folds are its own, half the points within 6 cm.
- **So a rewind cannot guess.** In a `dev` build the host keeps every near body, its cloths and its rank once in 60
  ticks, for the 480 ticks it keeps samples: 8 KB a cloak each time. A rewind steps from the last one kept, and the same
  bits come out if the level under the feet is the same. Feet are then exact too, not close as [people](people.md) says.
- **A wearer put elsewhere** (`state.cuts`), a new model and a correction of your own character carry the points along
  whole. **A capture** at a tick has played the same ticks. In another view, or at another picture rate, a cloth may
  have come into view at another tick; test only one that stays in view.

## What the cook makes
- **Limbs,** a product of every rigged model that has cloth. For each joint, take the vertices it carries most, the
  cloth's own left out. A joint with one child runs a cone from itself to the child, or a bent elbow is bare, with the
  radius that covers 92% of the near and of the far half; at 85% the coat's hem showed. Any other takes the long axis of
  its vertices. [Ragdolls](joints.md) want the same limbs: find them once, and let either file correct them for both.
- **A point that stands closer to a limb in the file than `reach`,** or inside it, keeps that distance to that limb, and
  the middle of a face the least of its three. Without this, fat limbs push the cloak off the shoulders in spikes.
  `inside` counts from the same distance.
- **Two nets,** from any mesh. Weld it. Pick vertices, the rim first, each the farthest along the surface from those
  picked, until none is 10 cm away, and go on to 6 cm for the full net. Give each drawn vertex to its nearest point.
  Three points whose shares meet in a drawn triangle are a face. The uneven cloak took 0.2 s for 116 points and 303.
- **Held** are the points within 5 cm of a piece's highest, by the bones that carry them there, or what `_hold` says. A
  piece is what hangs together once gaps under 1 cm are closed, so cards of hair become one.
- **`_hold`** arrives as `_HOLD`: Blender's exporter writes such names in capitals. Take any capitals, a number or the
  red of a colour, and over a half as held. An attribute that begins so and cannot be read is a warning.
- **Names** are split at capitals, digits and punctuation, and a word must match whole. A mesh with no vertex over 3 cm
  from every limb, as a cap of hair or a strap across the chest, is not freed by its name: it would fall off.
- **Joints that swing** are a net too: points at the joints, lengths down each chain and across to its neighbours, held
  at the first. Each joint then turns from its own point to the next. Read glTF's `VRMC_springBone`, which lists such
  chains, when a game brings a file.

## Drawing it
**A point is a joint.** Each carries a frame, the affine move that best takes its rest edges and normal to those it has
now, and each drawn vertex follows the four points nearest along the surface, each by `(1 - d / d5)²`, `d5` being the
fifth's distance. So cloth is one more skin for `ModelInstances`, with shadows, motion and cut-outs as they are, and it
looks as smooth as its own mesh. The frames of 208 points take 12 µs, and 303 points are 15 KB, twice for motion. Each
net has its own shares; the two draw one shape within 4 mm at 95%.
- The cooked skin takes at most 255 joints (`MAX_JOINTS`). Cloth is a product of its own, up to 1,024 points, a third
  kind of `Geometry` in `instances/draw.rs` and one more draw a material. Its box is the points' own.
- **What is far follows the bones** by the weights in the file, and with none, the joint that holds it.

## The rules' sheet
A sheet is up to 144 points with a mass, and threads between neighbours, cut longer than their gap by `slack`. A thread
pulls by its fabric's stretch, damped by its loss, and a slack one keeps a fiftieth of both. In each of the step's four
sub-steps the pushes of its points and of the bodies on it come out of one system, `(M + hD + h²K) Δv = h(f + hKv)`, by
Cholesky in a band as wide as a row of points, with the bodies as a border. That is [the joints'](joints.md) way, but
for points, as threads are more.
| Worst stretch, 4 by 4 m, 12 by 12 points | 10 kg | 75 kg | 400 kg | 1,000 kg | 4,000 kg |
| --- | --- | --- | --- | --- | --- |
| `CANVAS`, and the pull of its tightest thread | 0.6%, 1.3 kN | 1.8, 3.6 | 3.9, 7.9 | 8.3, 17 | 19, 40 |
| `CANVAS.strong(4)` | 0.3% | 0.9 | 1.4 | 2.4 | 8.3 |
| `COTTON`; `NET` | 0.9%; 1.6 | 2.4; 7.6 | 8.9; 21 | 15; 40 | 37; 115 |
| `CANVAS`, lengths one by one; still moving at | 1.1%; 0.02 m/s | 3.8; 1.8 | 10; 3.9 | | 46; 5.1 |

Each is a crate of 0.8 m dropped from 0.6 m. On the matrix all come to rest, on canvas in one to four seconds, for 1.0
ms a tick, and 0.3 with 8 by 8 points. The last row had 64 sub-steps, no bounce at the contact and 1.1 ms; with 8 of
four passes (0.4 ms) four tonnes fall through. **Slack and loss make the matrix work.** Without slack a canvas is a
board: 10 kg sinks 7 cm, and with it half a metre. With a loss of 4 ms in place of 40 a crate rocks for ten seconds and
more. Two sub-steps came to the same rest for half the time: slice 7 tries them.
- **Contacts are rows of the same matrix:** a spring along the way out, and rubbing as a drag no greater than its share
  of the push. A point keeps the side of a body it came from. A body smaller than two gaps meets the triangles, its push
  shared by their three points: a ball of 3.5 to 11 cm at 25 to 60 m/s then stayed out of a net from each of 200 starts,
  and with points alone it goes through. A football at 25 m/s came back at 5.6 at most.
- A sheet is an island's member: it wakes, sleeps and is put in order with its bodies. Points are in `PhysicsParts3d`,
  24 bytes each, under the entity's `StableId` as a ragdoll's limbs are. A contact names the entity.
- **Standing on it.** `Space3d` takes its triangles, 2 cm thick, as the last step left them. A `Rider` weighs 75 kg at
  its feet in the next step, and is carried by the face it stands on.
- **A cut** doubles the points along the threads nearest the line. The drawn sheet gives each square its own vertices,
  so the gap opens without a new mesh. Cooked for no file: only `Model::sheet` can be a `Cloth3d` at first.
- `Soft3d` is a cage of up to 4 × 4 × 4 points in the same solve, and `Soft` the same in the eye's kernel, pulled to the
  rigid pose at 160 a second squared and stopped by the planes in `PhysicsContacts3d`. A cube of a metre that fell 1.5 m
  was pressed to 0.75 of its height, 1.15 of its width, and was calm in a second, for 65 µs.

## What it must not break
- **A game with no cloth ships none of it.** The generated catalogue installs the host when a model has cloth, and so
  does `Model::sheet` with `Cloth`, as `Figure` does. Prove it on an exported wasm, and on the figure's own path.
- **Matches.** `Cloth` and `Soft` are data that rules may change, a few bytes. Your own character's cloth follows the
  predicted body, and a `Cloth3d` is confirmed state and never runs ahead.
- **A saved model** cooks beside the running one, and the cloth starts again in the new shape.

## Slices
Judged on the Mac and in Chrome, in motion, by somebody who did not build it, the whole look first.
1. **A cloak on the template's person.** After the people chapter's first slice. `person.py` writes one. The limbs,
   nets, shapes, kernel, host and drawing, `game.screen().cloth` and `thrum cloth`. *Proof:* the page's test passes; the
   course above and a figure of eight show no leg through the cloak and no jump when the wearer is put elsewhere; it
   holds still in a pause and in a hit stop of half a second; ten seconds after the wearer is frozen no drawn vertex
   moves 1 mm in a second; one digest from one recorded run of poses on the Mac, in Chrome and on the simulator; two
   runs captured at one tick are the same picture. Time both nets and the pose at the tick in Chrome.
2. **Anybody's clothes, and many of them.** Joint chains, `Cloth` with parts and fabrics, `.cloth.ron`, `_hold`, a
   skirt, hair and a strap; ranks, copies and blends. *Proof:* three models from different tools, one with a skirt and
   one with joints in its cape, need no file beside them, and none loses its hair, strap or clothes; `_hold` painted in
   Blender arrives; a walk past twenty people and a cut to eight who run show no cloak that jumps and no late picture;
   twenty run within the 4 ms in Chrome; an iPhone is timed.
3. **See it, and go back to it.** `cloth` and `show` in `thrum mcp`; bodies and cloths kept for a rewind. *Proof:* with
   the tools alone an agent finds a limb made too thin, and a rewind of 200 ticks shows the same picture, bit for bit.
4. **Flags, sails and curtains.** After the weather. `Model::sheet`, `held`, `slack`, the wind, `meets`, `gust`.
   *Proof:* a flag, the trees and the flag's shadow answer one gust; a person walks through a curtain; three seconds
   after a gust of 5 m/s a cotton curtain hangs within 5 cm of where it did, and silk and canvas after six.
5. **It looks like cloth.** Sheen from `KHR_materials_sheen`, and light through thin stuff from
   `KHR_materials_diffuse_transmission`, by the leaves' lobe (`synthetic/translucent.rs`). *Proof:* silk, wool and
   canvas of one colour are told apart in a still, and a sail with the Sun behind it glows.
6. **`Soft`.** *Proof:* a slime hops down stairs, a ball bounces, and without `Soft` the rules end on the same digest.
7. **A net and a tarpaulin.** After the joints' third slice. *Proof:* a ball at 25 m/s stays out of the net's far side
   from 200 starts; on one tarpaulin of `CANVAS` crates of 10, 75, 400 and 1,000 kg, each dropped alone from 0.6 m,
   stretch it under a tenth and sleep, and one of 4,000 kg does on `.strong(4)`; ten crates of 75 kg sleep on it
   together; one digest everywhere, saved and rewound in the middle; no tick over 2 ms in Chrome with one sheet.
8. **Stand on it, cut it, let it go.** *Proof:* a person walks over a tarpaulin and falls through where it was cut, in a
   match with dropped ticks. Somebody else plays with it for five minutes.
9. **`Soft3d`.** Leave it if no game has asked. *Proof:* a crate thrown on a cushion sinks, stops and sleeps.

## Considered and dropped
**Bones that swing one by one** are cheap, but a cloak needs them tied to each other, and then it is this. **Vertex
block descent** wins on a large mesh on a GPU; at eight small steps a cloak has no error to win back. **Learned cloth**
is trained for one garment on one body. **A distance field of the body** fits closer than cones and must follow every
pose. **A sphere behind each vertex** (Unreal, Jolt) suits tight clothes, and not a cloak a hand's breadth away.
**Offset geometric contact** is for layered clothes. **Smoothing the rules' cloth** costs every machine.

## Open
- **No bought character was tried.** Clothes with two layers, millimetres apart, should become one net: join vertices
  that face opposite ways within 1.5 cm. No hair or strap was drawn, and `stiff` only on a cloak.
- **The net's folds** are a little lumpier than an even grid's, which itself creeps 5 to 8 mm a second at rest.
- **The pose at the tick** is an estimate, for slice 1 to time. **An iPhone** was not timed: start with two and ten.
- **A crate on a sheet** lay alone in the probe and could slide but not turn. Slice 7 finds out about heaps.
- **The flag** beats 1.5 times a second at 8 m/s and 2.7 at 15, its corner going a metre to and fro. Nobody has seen it
  move. **A sitting person's cloak** passes through the chair until slice 4 brings `meets`.
