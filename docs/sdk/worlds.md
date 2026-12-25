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
