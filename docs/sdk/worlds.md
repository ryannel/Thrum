# Hills with soils

A 3D scene can stand on hills: a grassy valley between cliffs, with snow on the tops and a muddy track along its floor.
You say how high the ground is at a point and where each soil lies. The ground is solid, a rule can ask what lies
underfoot, and it is drawn from the grass at your feet to the far end. Lengths are metres, `y` is up and `-z` is ahead.

## Shape the ground

`scene.ground` takes a `Terrain` as well as `Ground::flat()`. This one is a kilometre across with a height for every
metre:

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");
const LAND: Noise = Noise::new(44);

fn height(x: Num, z: Num) -> Num {
    LAND.hills(x, z, 300) * 30 + LAND.ridges(x, z, 700) * 80
}

fn valley(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(55.0, 150.0));
    let land = Terrain::shaped(1_024, 1, height)
        .material(SoilAsset::GRASS)
        .soil(Soil::new(SoilAsset::ROCK).steep(31, 41).repeats(4))
        .soil(Soil::new(SoilAsset::SNOW).above(80, 100));
    scene.ground(land.on(GROUND));
    scene.camera(Camera3d::looking_at([0.0, 90.0, 60.0], [0.0, 40.0, 0.0]));
}
```

- `Terrain::shaped(1_024, 1, height)` is 1,024 m across, with a height every metre, and the middle of the world is its
  middle. `height` is asked for each of those points, when the ground there is first needed.
- `height` must give the same answer to the same question, so it may use its arguments and constants and nothing else.
  Every player's machine makes the same ground from it.
- `hills` are round and `ridges` have crests. Both give -1 to 1, as wide as you say, with smaller shapes upon them.
  Another `Noise::new(seed)` is another country.
- A side is a multiple of 64 cells, up to 2,048 of them, and a cell is any size: `Terrain::shaped(2_048, 2, height)` is
  two kilometres at half the detail. Ground of another size is refused with [T0631](errors.md), which names the nearest
  that fits.
- The ground ends at its edge, and beyond it lies flat land in the first soil's colour. Raise hills along the edge if
  nobody should see that.

The ground goes on under everything [a level](levels3d.md) adds, and characters walk on it as on any other. To set
something down on it, ask `level.ground_height(x, z)`.

`level.load(&terrain, GROUND)` takes a shaped `Terrain` too, and one with soils from rows of heights. It is drawn the same
way as the scene's own.

## Say what it is made of

A soil is what the ground is made of. Six come with Thrum: `SoilAsset::GRASS`, `ROCK`, `MUD`, `SNOW`, `SAND` and
`GRAVEL`. A `Color` or a `Material` is a soil too, the same all over.

`.material(..)` is the first soil and lies everywhere. A later soil lies over the earlier ones where all this is true:

| Call | Where it lies |
|---|---|
| `.steep(24, 34)` | None on slopes under 24 degrees, more and more up to 34, and all above |
| `.above(220, 260)`, `.below(4, 2)` | By height, in the same way |
| `.painted(art::MUD_MAP)` | Where a grey picture laid over the whole ground is white |
| `.patchy(40, 0.3)` | On three tenths of the ground, in patches some 40 m wide |
| `.repeats(4)` | Changes no place: its picture covers 4 m, and 2.5 m unless you say |

Where a soil begins it lies in tongues and islands, not along a line. Where two meet they mix as they do outdoors, by how
high each stands: stones stay clear of the mud that fills the gaps. Where more than two would meet, the two with most of
it stay. A ground has at most 128 soils. At most 32 of them may have pictures of their own, which take 11 MB each of the
device's memory.

`.steep(SoilAsset::ROCK)` and `.shore(SoilAsset::SAND)` on the `Terrain` itself are short for the usual cliff and
waterside: rock from 30 to 42 degrees, and sand under and beside the water that a rule
[pours](outdoors.md#pour-a-lake).

A rule asks for the soil there is most of at a point, for a footstep's sound or a tyre's grip:

```rust
use thrum::prelude::*;

#[derive(Component, Default)]
struct Tyre {
    grip: Num,
}

fn grip(at: &Transform3d, tyre: &mut Tyre, level: Level3d) {
    tyre.grip = match level.soil_at(at.position) {
        Some(soil) if soil == SoilAsset::MUD => num(0.4),
        Some(_) => num(1.0),
        None => Num::ZERO,
    };
}
```

## Let grass stand on it

Where `SoilAsset::GRASS` lies, grass stands, with nothing to set: blades at your feet that thin out into a green hillside
of the same colour. It leans in the wind that [your rules read](outdoors.md), parts round whatever stands in it or walks
through it and rises again behind, and none stands on rock, on mud or on a steep face. A few words in a soil's line change it:

| Call | What stands there |
|---|---|
| `.grass(0.9)` | Grass 0.9 m tall, up to 2.5 m. It is 0.4 m until you say, and `.grass(0)` leaves none |
| `.thick(0.4)` | Four tenths of the blades there might be, with more of the soil showing |
| `.dry(0.8)` | Mostly dead straw. It is 0.2 until you say, and `.dry(0)` is spring |
| `.flowers(Color::hex(0xf0_c4_20), 8)` | Eight yellow flowers on a square metre, up to 60. At most one blade in four bears one, and `.thick(0.1)` leaves room for 20 |

A soil of your own grows grass too once you say how tall. Its blades take the soil's colour if that is green.

```rust
use thrum::prelude::*;

mod art;

const LAND: Noise = Noise::new(44);

fn height(x: Num, z: Num) -> Num {
    LAND.hills(x, z, 300) * 30
}

fn land() -> Terrain {
    Terrain::shaped(1_024, 1, height)
        .material(SoilAsset::GRASS)
        .soil(Soil::new(SoilAsset::GRASS).patchy(70, 0.3).grass(0.8).flowers(Color::hex(0xf0_c4_20), 6))
        .soil(Soil::new(SoilAsset::GRASS).above(25, 30).grass(0.25).dry(0.7))
        .soil(Soil::new(art::soils::PEAT).below(4, 6).grass(0.6).thick(0.4))
}
```

It keeps clear of the shapes that a rule [adds to the level](levels3d.md): no blade comes up through a floor or a wall,
and under a low deck it is as short as it must be. A model from a file may be a tree or a house, so grass stands
where the model does. Under a house, lay a soil that grows none, with a [map](#paint-a-map) of where the house is:
`.soil(Soil::new(SoilAsset::GRAVEL).painted(art::YARD_MAP))`.

It is what the ground looks like and no more: a rule cannot feel it, hide in it or cut it, and `soil_at` gives the soil
under it. It stands on the bed of a [lake](outdoors.md#pour-a-lake) too unless the ground has a `.shore`. The blades are
chosen for each picture, so they cost nothing to load. A device that cannot keep up
[draws fewer and wider ones](light3d.md#when-a-device-cannot-keep-up).

Blades stand for 110 cells round you and never farther than 105 m. So keep a meadow's cells at a metre: on cells of a
quarter of a metre the blades end 27 m off, and you can see where.

## Plant a wood

`level.plant` scatters one sort of tree over the ground, and a wood of two sorts is two calls:

```rust
use thrum::prelude::*;

mod art;

const TREES: Layer = Layer::new("trees");

fn oak() -> Plants {
    Plants::of(Model::cylinder(0.4, 4).material(Color::hex(0x5b_4a_38)))
        .with(Model::sphere(2.7).material(Color::hex(0x4a_6b_2a)), vec3(0, 5.6, 0))
}

fn grow(mut level: LevelMut3d) {
    level.plant(Plants::of(Model::new(art::SPRUCE)).apart(8).solid(0.3, TREES).keep_clear((0, 30), 12));
    level.plant(oak().apart(11).solid(0.4, TREES).seed(4));
}
```

Run it as the scene opens, `scene.on_enter(grow)`, and after whatever they must keep off. A tree is [a glTF
model](models.md) of your own, foot at its origin, or shapes put together with `.with`. Each is turned its own way, is from
0.78 to 1.24 times its size, and is a little lighter or darker than the next.

| Setting | Unless said | What it does |
|---|---|---|
| `.apart(metres)` | 6 | The least distance between two of them |
| `.keep_clear(place, radius)` | nowhere | None here. Say it again for each clearing |
| `.solid(radius, layer)` | not solid | An upright trunk, as tall as the plant and flat on top, that stops moves and rays |
| `.seed(number)` | 0 | Another scatter of the same wood |

- **None stands** in water or on its bank, on a face over 30 degrees, or in anything solid that the level holds when you
  plant. So plant after the river and the cabin. Nothing added or taken away later moves a tree, and neither does a new
  look: a model saved again, another colour or another crown stands where the last did. Water poured over some takes them
  away, and they are back when it goes.
- **A solid one is like any other solid piece.** Whoever lands on a planted stone stands on it, and `ground_height` over
  a trunk is the height of its top. For the ground under it, send
  [a ray](levels3d.md#ask-what-is-near-in-sight-and-underfoot) down `.on(GROUND)`.
- **The second sort** fills the gaps that the first left, and grows where that stood if it goes. Grass stays under both as
  the soil says.
- **They lean in the wind** that `weather.wind_at` reads, so the gust that lifts a kite crosses the trees under it.
- **Any detail will do.** The engine makes a picture of your model from every side as the game starts, and shows a tree far
  off by it. There is no simpler model to make, and none is ever left out: a wooded hill is wooded from the next one.
  So what costs is the leaves close to you, not how far the wood goes on. The pictures of one sort take 25 MB of
  graphics memory, so ten sorts take a quarter of a gigabyte.
- **The Sun throws their shadows, and a lamp may not.** Where the hardware traces rays, as on a Mac, the light of a
  lamp or a campfire goes through a planted tree. Elsewhere it is stopped, but not by a model of more than 24,000
  triangles. [Light that bounces](light3d.md#light-that-bounces) goes through one everywhere. Where a tree's shadow by
  firelight matters, spawn those round the fire as entities, as below.
- **At most 20,000** stand in one planting. `plant` returns one `LevelPiece`, and `level.remove` takes the whole wood away.

A planted tree is scenery: no rule can name it. For trees that can be felled, ask where they would stand and spawn them:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Tree { wood: u8 }

fn pine() -> Model {
    Model::cone(1.6, 7).standing().material(Color::hex(0x2f_5d_3a))
}

fn fellable(level: Level3d, mut entities: Entities) {
    for place in level.scatter(Plants::of(pine()).apart(12)) {
        entities.spawn((place, pine(), Tree { wood: 3 }));
    }
}
```

`trace` in [`thrum mcp`](agent.md) lists for each planting how many stand, and how many places it left out for water, a
slope, a clearing, a solid piece or another planting. If trees lean over a path, keep a wider strip of it
clear: `apart` and `keep_clear` measure from trunk to trunk, not from leaf to leaf. In a model's leaves, a material with
`alphaMode` `MASK` that is `doubleSided` is lit as a leaf is, with the Sun coming through it from behind.

## Bring your own soils

Put a folder with a soil's pictures in a folder named `soils`, with the names the free libraries give them: a colour, and
any of a normal, a roughness, an occlusion and a height or displacement. `assets/soils/rock/Rock030_Color.png` and the
pictures beside it become `art::soils::ROCK`. PNG and JPEG files of any size do. Each soil is cooked to 1,024 pixels a side.

| In the name | What it is |
|---|---|
| `color`, `albedo`, `diff`, `basecolor` | The colour, which a soil must have |
| `normal`, `nor`, with `dx` for one whose green points down | How the surface leans |
| `roughness`, `rough` | How rough it is |
| `ao`, `ambientocclusion` | Where the sky does not reach |
| `height`, `displacement`, `disp` | How high it stands where soils meet |
| `arm`, `orm` | Occlusion, roughness and metal in one picture |

A picture with none of these in its name is left out. Without a height, what is lighter stands higher.

## Paint a map

A grey PNG in `assets/` whose name ends in `.map.png` is a map: `assets/mud.map.png` becomes `art::MUD_MAP`, a
`MapAsset`. It is laid over the whole ground with north, which is `-z`, at its top. White is all of the soil and black is
none, and a few metres of grey between them make a soft edge. Its size is up to you: 512 pixels over a kilometre are one
every two metres.

```rust
use thrum::prelude::*;

mod art;

const LAND: Noise = Noise::new(44);

fn height(x: Num, z: Num) -> Num {
    LAND.hills(x, z, 300) * 30
}

fn land() -> Terrain {
    Terrain::shaped(1_024, 1, height)
        .material(SoilAsset::GRASS)
        .soil(Soil::new(art::soils::ROCK).steep(31, 41))
        .soil(Soil::new(art::soils::PEAT).painted(art::MUD_MAP))
}
```

A map is part of the rules, because `soil_at` reads it. It is compiled into the game, so keep it small.

## See it change

Save a soil's picture, the function, a soil's line with what is said of its grass, or a map, and the running game shows it
where you stand. A picture is only cooked, so it is there in well under a second. The others are part of the program and take
as long as any [saved rule](run.md).

Near by, each pixel mixes the soils that lie at its corners, and blades stand on them for some hundred metres around you. Far
off, whole pages of ground are painted once and drawn like a photograph. Ground that has just come into view may be coarse for
a moment and then sharpens; nothing jumps, and there is never a hole. A
[still picture](run.md#take-a-picture-of-the-game) waits for all of it.

A long lens keeps the ground fine farther out: up to four times as far on 1,024 cells, and a third farther on 2,048, where
there is room for no more. Beyond that a scope shows soft ground.

Stand in a new valley at noon and again with the Sun low, `Sky::clear().sun(9.0, 230.0)`: a low Sun shows every bump and
every place where a picture repeats. If one soil looks like a printed carpet, let its picture cover more with `.repeats(4)`,
or lay a second soil over it with `.patchy(30, 0.4)`.

## What it leaves out

- It has one height at each point. A cave or an overhang is [a model](models.md) that you add to the level.
- Light that comes back from the ground, and a reflection of ground outside the picture, have the first soil's colour all
  over. Only a lake on a Mac mirrors that ground as it is, green where grass grows but with no blades.
- A `Terrain` in one plain material that a rule loads is drawn whole, as one mesh in that material.
