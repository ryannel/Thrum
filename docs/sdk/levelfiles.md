# Make a level in Blender

A place that is made in Blender, or in any program that writes glTF, comes into a game as one file. Its houses,
streets, lamps, cameras and the empties that say where people stand are in the game where the file has them, and
Rust says what they are and never where. Save the file while the game runs and what you moved moves.

Export the whole scene to `assets/village.level.glb`. The `.level` in the name is what makes it a level: the same
file as `village.glb` is [one model](models.md).

```rust
use thrum::prelude::*;

mod art;

const WALLS: Layer = Layer::new("walls");
const GROUND: Layer = Layer::new("ground");

fn village(scene: &mut Scene) {
    scene.camera(art::village::OVERVIEW);
    scene
        .level(art::VILLAGE, WALLS)
        .layer("Street*", GROUND)
        .look_only("Ivy*")
        .leave_out("Reference*");
}
```

Everything in the file is drawn and is solid on `WALLS`, but for what the lines after it say. Each line takes
the name of an object, and holds for everything that hangs under it. `*` stands for any letters. The number that
Blender puts after the name of a copy, as in `House.003`, need not be written. Where two lines fit one object the
later one holds, and `thrum check` tells you of a name that fits none.

`thrum view assets/village.level.glb` shows [what the file brings in](view.md#look-at-a-level) and what it leaves out,
before a game names it.

## What comes in

| In Blender | In the game |
| --- | --- |
| A mesh object | A piece of the level, drawn and [as solid as it looks](models.md#say-how-solid-it-is) |
| Objects that share a mesh (Alt+D), instances of a collection | Copies of one model, which are drawn together and cost the memory of one |
| An empty | A [mark](levels3d.md) with its name: `level.mark(art::village::START)` |
| A point or a spot lamp | A lamp of the level with its colour, strength and reach |
| A camera | A constant to give the scene: `scene.camera(art::village::OVERVIEW)` |
| A custom property | A value for [the prefab that the object is spawned as](#people-and-chests) |

A sun is left out, because the scene [has one](light3d.md). So are meshes with bones and clips, because a level
stands still: give what moves [a file of its own](figures.md) and spawn it at an empty. `thrum view` and `thrum
check` name each object that is left out.

A mark that has a name of its own is a constant of the level's module, as a camera is. Several with one name,
such as `Post`, `Post.001` and `Post.002`, are one constant that `level.marks(art::village::POST)` gives one by one
and `level.mark_poses(..)` gives with the way each looks. An empty looks along its green arrow, which is Blender's `+Y`
and the game's `-Z`.

## Export it

In Blender's glTF exporter tick **Include: Custom Properties, Cameras** and **Punctual Lights**, leave **+Y Up** on, and
tick **Apply Modifiers** if the meshes have some. Turn animation off. Everything is in metres.

With **Lighting: Standard** a lamp comes out in candela and is as bright here as it says. Blender's watts are watts of
light and not of a bulb: a household bulb of 800 lumens is a point lamp of 1.2 W, and a street lamp of 5,000 lumens
is one of 7.3 W. **Custom Distance** sets how far a lamp reaches. Without it the game works a reach out from the
strength.

From the command line, so that a script or an agent can do it:

```sh
blender village.blend --background --python-expr "import bpy; bpy.ops.export_scene.gltf(filepath='assets/village.level.glb', export_extras=True, export_cameras=True, export_lights=True, export_apply=True, export_animations=False)"
```

A program can write the file as well. Any `.glb` whose name ends in `.level.glb` will do.

## People and chests

An object can be more than a wall. `spawns` makes a [prefab](prefabs.md) of each object whose name fits, where the object
stands and turned as it is. `property` hands a custom property of the object to a component:

```rust
use thrum::prelude::*;

mod art;

const WALLS: Layer = Layer::new("walls");

#[derive(Component)]
struct Guard {
    courage: Num,
}

#[derive(Component)]
struct Chest {
    gold: u32,
    locked: bool,
}

prefabs! {
    const GUARD: Prefab = "guard";
    const CHEST: Prefab = "chest";
}

fn things(game: Game) -> Game {
    let body = Collider3d::capsule(0.32, 1.7).standing();
    let guard = (Model::new(art::PERSON), Figure::new(), body, Guard { courage: num(0.5) });
    game.prefab(GUARD, PrefabDef::new(guard))
        .prefab(CHEST, PrefabDef::new((Chest { gold: 1, locked: false },)))
}

fn village(scene: &mut Scene) {
    scene
        .level(art::VILLAGE, WALLS)
        .spawns("Guard*", GUARD)
        .spawns("Chest*", CHEST)
        .property("courage", |guard: &mut Guard, courage: Num| guard.courage = courage)
        .property("gold", |chest: &mut Chest, gold: u32| chest.gold = gold)
        .property("locked", |chest: &mut Chest, locked: bool| chest.locked = locked);
}
```

`Guard` in the file is an empty, and its prefab has a model. `Chest` is a mesh, and its prefab has none: the
entity gets the mesh that the object has, and [a collider](models.md#say-how-solid-it-is) of its shape. Add a `Body3d` to the prefab and the
chest falls, tumbles and stacks. An object without a property keeps what the prefab says.

An object can also name its prefab itself, with a custom property `prefab` whose value is the prefab's name, such as
`chest`. That comes before what the scene says of its name, so whoever makes the place can put a chest anywhere and
call it what they like.

A property can be any type that a [content record](prefabs.md) can hold: a number, a word, a tick, a list, an enum by the
name of its variant. When the type cannot read it the scene is refused with [T0636](errors.md), which names the object as
Blender does and says what it has:

```text
T0636: object "Chest.002" of level "village": its property "gold" is "lots", which Chest cannot take
```

## Save it while the game runs

Under `thrum run` or `thrum mcp`, export the file again and the running game changes where the file did. A house that was
moved stands in its new place, drawn and solid, and those who walk find their way round it. A lamp that was dimmed
is dim. The players stand where they stood and play goes on.

- What play changed stays changed. A chest that somebody opened and emptied is not filled again by a save that moved
  a house, and a guard who has walked off is not called back. An object that itself changed is put where the file says.
- A new object is brought in and one that was deleted goes. What has a new name is a new object.
- Moving, turning, scaling, copying and deleting objects and changing lamps and properties needs no compiler, and
  shows in the time it takes to read the file. A new or reshaped mesh, and a mark or camera with a new name, changes `src/art.rs`,
  so the rules are built again as after an edit in Rust.

The level is part of the world. A replay, a rewind and a guest who joins a match have it as it stands, and
two players whose files differ are told so before they play, as they are of any other difference in the rules.

A scene has one level file. `on_enter` rules run after it is in, so they may ask for its marks and add
[pieces of their own](levels3d.md).

## A large place

Reading a file costs once, when it changes: each mesh is made ready for drawing and worked out as a solid, and what is
known of a mesh that did not change is kept. A copy costs almost nothing, so make a street of a few houses many times
over and not of many houses once: with Alt+D and not Shift+D in Blender, which makes a new mesh of each.

A level's file is made ready while the scene before it is played, so a street of two hundred houses is entered as fast as
a street of one. The [ground that people find their way over](minds.md) is made while the game runs, the nearest first.

What that street cost on an M3 Max that built other programs meanwhile, with 20 designs of house in a file of 6.7 MB:

| | |
| --- | --- |
| Read when all of it is new; when nothing is | 5 s; 2 s |
| Bring its 313 pieces into the world, once | 3 ms |
| A tick with one person and one guard; the same with walls that are not solid | 0.13 ms; 0.13 ms |
| A tick while the ground is still made, for the first minute | 2 to 4 ms |
| A ray of 40 m along the street; with walls that are not solid | 7 to 12 µs; 4 to 6 µs |
| One step of a walker along it | 16 to 47 µs |

Meshes that are far finer than their shape needs are the usual reason for a slow file, and `thrum view` lists how many
triangles each has.
