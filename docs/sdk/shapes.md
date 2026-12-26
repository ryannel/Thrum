# Make things without an artist

A scene made of plain boxes looks like boxes. This chapter makes a cup, a lantern, a bent pipe, a rag and
a papered wall, each in a line or two and with no file. All of it works in rules, in prefabs and in a
[level](levels3d.md), and lights, shadows, colliders and saves know it as they know any model.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

fn cellar(mut level: LevelMut3d) {
    let brick = Material::brick(Color::hex(0x8a4634)).aged(0.5);
    let boards = Material::planks(Color::hex(0x6b4a2f)).aged(0.4);
    level.add(Model::cuboid(6, 3, 0.2).standing().material(brick), vec3(0, 0, -3), GROUND);
    level.add(Model::cuboid(6, 0.1, 6).material(boards), vec3(0, -0.05, 0), GROUND);

    let cup = Model::lathe([[0.03, 0.0], [0.04, 0.09]]).hollow(0.004).standing();
    level.place(cup.material(Color::hex(0xb8c4bd)), vec3(1, 0, -1));

    let iron = Material::rust(Color::GREY).aged(0.4);
    let pipe = Model::pipe([[0, 0, 0], [0, 2, 0], [3, 2, 0]], 0.05);
    level.add(pipe.material(iron), vec3(-2.5, 0, -2.8), GROUND);
}
```

## Shapes

| Call | What it is for |
| --- | --- |
| `Model::ring(radius, thickness)` | A ring that lies flat: a handle, a hoop, a tyre. The radius is to its outside. |
| `Model::lathe(outline)` | Anything turned: a cup, a vase, a bottle, a lamp, a chess piece. Each point is how far out it is and how high, from one end to the other. |
| `Model::pipe(points, radius)` | A round bar bent at each point: a pipe, a rail, a hose, a branch. |
| `Model::band(points, width, thickness)` | A strip that curves through its points: a rag, a banner, a rug, a strap. |
| `Model::arch(width, height, depth, side)` | A block with a round-headed way through it: a gate, a window, a bridge. |
| `Model::stairs(width, height, depth, steps)` | Steps that climb ahead, solid to the ground. |
| `Model::ellipsoid(width, height, depth)` | A ball with three sizes: an egg, a pebble, a cushion. |

These words change a shape, and more than one can follow another:

| Call | What it does |
| --- | --- |
| `.rounded(0.01)` | Rounds the edges by a radius. An edge with none never catches the light, and real things have none. |
| `.tapered(0.7)` | Narrows it toward its top, to that share of its foot. A box with 0 is a pyramid, and 1.3 makes a bucket. |
| `.hollow(0.004)` | Opens the top and leaves a wall and a floor that thick. |
| `.smooth()` | Curves a lathe or a pipe through its points. |
| `.lying()` | Lays it down, its top toward ahead. |
| `.leaning(angle)` | Leans it that far from upright, its top toward ahead. |
| `.turned_y(angle)` | Turns it, and so points where it lies or leans. |

`.rounded`, `.tapered` and `.hollow` work on a box, a cylinder, a cone and a lathe. Whatever way a shape lies,
`.standing()` puts its lowest point on its entity, so a log lies on the ground with no sum:

```rust
use thrum::prelude::*;

fn log() -> Model {
    let bark = Material::wood(Color::hex(0x4a3524)).aged(0.8);
    Model::cylinder(0.2, 3).lying().standing().turned_y(Angle::degrees(30)).material(bark)
}

/// A rag over a rail, which its points are counted from.
fn rag() -> Model {
    let over = [[0.0, -0.3, 0.05], [0.0, 0.0, 0.03], [0.0, 0.0, -0.03], [0.0, -0.4, -0.06]];
    Model::band(over, 0.3, 0.004).material(Material::cloth(Color::hex(0x9c8560)))
}
```

A thing of several parts is a [prefab](prefabs.md). This lantern hangs from its ring:

```rust
use thrum::prelude::*;

fn lantern() -> PrefabDef {
    let iron = Material::rust(Color::hex(0x6b5f50)).aged(0.3);
    let cap = Model::lathe([[0.05, 0.0], [0.05, 0.01], [0.014, 0.05], [0.014, 0.08]]).rounded(0.003);
    let foot = Model::cylinder(0.05, 0.02).rounded(0.004);
    PrefabDef::new((Model::ring(0.03, 0.01).lying().material(iron),))
        .child((Transform3d::at(0, -0.07, 0), cap.material(iron)))
        .child((Transform3d::at(0, -0.21, 0), foot.material(iron)))
        .child((
            Transform3d::at(0, -0.15, 0),
            Model::ellipsoid(0.02, 0.05, 0.02).material(Material::glowing(Color::hex(0xffb060))),
            Light3d::glow(6),
        ))
}
```

A shape has as many triangles as its size in the picture needs, and nobody has to choose. `.collider()` fits
the shape with up to eight boxes or bars: somebody can walk through an arch and up the stairs, and drop a
ball in a hollow box. Make a stair's steps lower than 0.3 m, which is as high as a walk climbs by itself. Stairs
steeper than 45 degrees with more than eight steps are climbed only in a [level](levels3d.md), which is solid as
it is drawn. With `.as_box()` a shape is as solid as [the box around it](models.md#say-how-solid-it-is) and no more.

A scene draws up to 384 different shapes at once. Other numbers make another shape, so a box with rounded edges
in two sizes is two, while `.size(..)` and an entity's scale stretch one. Beyond that, or with many that are large
and finely bent, shapes are drawn with fewer sides or as boxes, and the log says so. A scene that ends gives its
room to the next. The program remembers each different shape for as long as it runs, so make a shape where a
scene begins and not a new one in every tick.

## Surfaces

Each of these is a [`Material`](scenes3d.md#shapes-and-materials), so it goes wherever a colour does. It lies on
the shape at its true size in metres, whatever the shape and however it is stretched, and it has a relief that
takes the light.

| Call | What it is | Its second colour |
| --- | --- | --- |
| `Material::paper(color, second)` | Wallpaper with a figure of flowers | the figure |
| `Material::stripes(color, second)` | Upright stripes | every other stripe |
| `Material::checks(color, second)` | Polished squares, as in a hall | every other square |
| `Material::planks(color)` | Boards, each with its own tone and grain | the gaps |
| `Material::wood(color)` | One piece of wood, its grain along the longest side | the dark of the grain |
| `Material::tiles(color)` | Glazed tiles | the joints |
| `Material::brick(color)` | Bricks | the mortar |
| `Material::stone(color)` | Hewn stones of many sizes | the mortar |
| `Material::plaster(color)` | Plaster as a trowel left it | the bricks where it came away |
| `Material::cloth(color)` | A weave, and checked with a second colour | the other squares |
| `Material::rust(color)` | Metal that rusts | the rust |

Four words fit any of them:

- `.and(color)` sets the second colour.
- `.sized(0.3)` sets how wide a stripe, a board or a tile is, and how long a brick or a stone, in metres.
- `.aged(0.6)` goes from new at 0 to worn out at 1: stains, scratches, worn edges, open joints, cracks and rust. A
  plain material ages too.
- `.turned(Angle::degrees(90))` turns it on its shape. Boards lie level until then.

`.roughness(0.3)` and `.glow(..)` work as on any material.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

/// A papered wall over a panelled one, in pieces that read as one wall.
fn wall(level: &mut LevelMut3d) {
    let paper = Material::paper(Color::hex(0x5c2f33), Color::hex(0x8f5a45)).aged(0.2);
    let panels = Material::planks(Color::hex(0x3b2417)).turned(Angle::degrees(90));
    for i in 0..4 {
        let at = vec3(i * 3, 0, -4);
        level.add(Model::cuboid(3, 3, 0.2).standing().material(paper), at, GROUND);
        level.place(Model::cuboid(3, 0.9, 0.24).standing().material(panels), at);
    }
}
```

In a level a pattern belongs to the place and not to the piece: two pieces side by side go on from each other,
and a wall round a door needs no thought. On an entity the pattern belongs to the shape, starts at its foot and
moves with it. Pieces of a level that turn against each other meet at a corner as real walls do.

From far off a pattern becomes its mean colour, so a long wall neither speckles nor crawls. A room of them
that fills a picture of 1920 by 1080 costs an M3 Max two milliseconds more than the same room in plain colours. The
room in plain colours takes no longer to draw because patterns could have been there.

The [soils](worlds.md) that Thrum makes lie on shapes too: `Model::sphere(1).material(SoilAsset::ROCK)` is a
boulder. `Ground::flat()` takes any of these surfaces for its floor.

## A picture of your own

A frame of a [sheet](sprites.md) hangs on a shape at its true size, and nothing is unwrapped:

```rust
use thrum::prelude::*;

mod art;

fn gallery(mut level: LevelMut3d) {
    let portrait = Material::picture(art::paintings::PORTRAIT).sized(0.6).and(Color::hex(0xc79a45));
    level.place(Model::cuboid(0.7, 0.9, 0.04).rounded(0.01).material(portrait), vec3(0, 1.6, -3));

    let vines = Material::picture(art::paintings::VINES).sized(0.5).repeated();
    level.place(Model::cuboid(6, 3, 0.2).standing().material(vines), vec3(0, 0, -4));
}
```

`.sized(..)` is the picture's width in metres, and its height follows from the file. It hangs once in the middle of each
side that is large enough, and the second colour is what is round it and where the file is clear.
`.repeated()` lays it over and over, as a paper or a tile of your own. A picture is kept at 1,024 pixels a side,
and 64 different ones show at once.

## What is not built

A shape has one material. Words cut in relief, a shape with a hole anywhere and one shape taken from another are
not there: put parts beside each other, or write a [model](models.md) to a file. A mirror and glass are not
surfaces. An asset's model takes the colour of a surface and not its pattern, because its file says how pictures
lie on it. So does a [planted](worlds.md#plant-a-wood) tree.
