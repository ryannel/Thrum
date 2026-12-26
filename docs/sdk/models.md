# Show models from files

Put a glTF model, a `.glb` or a `.gltf` with its files beside it, anywhere under `assets/` and run
the game. The tool cooks it with its materials, images, skins and clips, and writes a `ModelAsset`
constant for it into `src/art.rs`: `assets/props/fox.glb` becomes `art::props::FOX`. One line shows it:

```rust
use thrum::prelude::*;

mod art;

fn build(mut entities: Entities) {
    entities.spawn((Transform3d::at(2, 0, -3), Model::new(art::props::CRATE)));
}
```

The compiler checks the name. Rename or delete the file and every use of it is a compile error, which
offers the nearest name there is:

```text
error[E0425]: cannot find value `CRAET` in module `art::props`
  |
9 |     entities.spawn((Transform3d::ORIGIN, Model::new(art::props::CRAET)));
  |                                                                 ^^^^^ help: a constant with a similar name exists: `CRATE`
```

Look at a file before anything names it: `thrum view fox.glb` draws it beside a person, by day, at dusk and by a lamp, and
says [what is wrong with it](view.md).

## Place and size

A model stands on its entity's `Transform3d` by the origin of its own file. Ahead is `-z`, for an entity and
for the file of its model, so `Transform3d::facing`, a child's place and a held gun all agree on where the
front is. The tool never turns a file, and many face the other way: glTF gives a model's front as `+z`, which
is what Blender's exporter writes for a model that faces you in the front view. Such a model shows its back.
Turn it where you name it, and rules need never know:

```rust
use thrum::prelude::*;

mod art;

fn duck() -> Model {
    Model::new(art::DUCK).turned_y(Angle::degrees(180))
}
```

A [`Figure`](figures.md) needs no turn: it finds the front of its file by the way the feet go. The turn is the
model's alone, so its `.collider()` and its solid in a level turn with it and the entity's own axes do not.

Everything a [shape](scenes3d.md) can do, a model can do:

| Call | What it does |
| --- | --- |
| `.standing()` | Puts the entity at the middle of the model's foot, wherever its file's origin is. |
| `.height(1.8)` | Grows or shrinks the whole model until it is that many metres tall. |
| `.size(3, 0.1, 0.3)` | Stretches it to a width, height and depth, along its file's own axes. |
| `.turned_y(angle)` | Turns it on its entity, for a file that faces another way than `-z`. |
| `.material(..)` | Paints the whole model in one material. Its relief and its cut-outs stay. |
| `.material(Material::own(color))` | Keeps the file's materials and multiplies their colours. |
| `.collider()` | Gives a `Collider3d` that fits the model where it is drawn. |

`art::props::CRATE.size()` is the size the model has in its file.

```rust
use thrum::prelude::*;

mod art;

fn oak(at: Vec3, autumn: bool) -> impl Spawn {
    let leaves = if autumn { Color::hex(0xffb060) } else { Color::WHITE };
    let oak = Model::new(art::OAK).standing().height(6).material(Material::own(leaves));
    (Transform3d::at(at.x, at.y, at.z), oak, oak.collider())
}
```

The collider is what a ray from the pointer meets, so a model with one can be picked:
`space.ray(..)` with [`camera.ray(point)`](scenes3d.md#cameras) finds it as it finds a shape
([3D levels](levels3d.md)).

### Say how solid it is

A model is as solid as it looks. What looks open is open, for those who walk, for the camera, for rays and shots, for
bodies and for the light that bounces.

- **In a level,** where it stands still, a model is solid by its own triangles, or by fewer where fewer lie as
  close. `level.add(Model::new(art::GATE), place, WALLS)` is a gate that people walk through, and any number of copies share one
  surface.
- **As an entity,** `.collider()` is made of up to eight hulls, worked out from the model: solids with flat faces and
  no hollows, which can be [a body](bodies.md#bodies-in-3d) that rolls, stands on its legs and stacks. A barrel rolls, a table has
  room under it and a ring can be thrown over a post.
- **As a box** either is solid when you ask: `Model::new(art::OAK).as_box()`.

The file can say it too, by the names that other engines have taught:

| Name of an object in the file | What it is |
| --- | --- |
| `UCX_House`, `UCX_House_01`, `UBX_House`, `USP_House`, `UCP_House` | A hull that `House` is solid by. It is not drawn. Several make one shape |
| `House-colonly`, `House-convcolonly` | Solid and not drawn: by its triangles, or as a hull |
| `House-col`, `House-convcol` | Drawn, and what the model is solid by: by its triangles, or as a hull |
| `House-noimp` | Not in the game |

Where a file marks something solid, that alone is solid, and what is drawn is not. A custom property `solid` says
it without a name: `false` lets everything through an object, as for leaves, and `"box"`, `"hull"` and `true` make it
solid as a box, as a hull and by its triangles.

`thrum view gate.glb` draws [what is solid](view.md#see-what-is-solid) beside the model, with how far it lies from what is seen.

### Draw many

A thousand copies of one model take one draw for each of its materials, so a forest of one tree costs
little more to draw than its triangles.

## Play a clip

Each clip in the file is a constant in the model's own module: `Run` in `fox.glb` is
`art::fox::RUN`. A model stands still until something names a clip. A person or an animal that walks
needs no clip named: give it a [`Figure`](figures.md), which chooses its gait and plants its feet, and
[plays clips over its walk](acting.md).

For a thing that always moves, name the clip where you make it:

```rust
use thrum::prelude::*;

mod art;

fn mill() -> impl Spawn {
    (Transform3d::ORIGIN, Model::new(art::MILL).playing(art::mill::TURN.speed(0.5)))
}
```

`playing` counts from the start of the game and not from when the entity was made, so all mills turn
together. For a clip that begins with its entity, such as `.once()` on a thing that appears later, use
`play` below instead.

A rule changes what a model plays with `play`. Say in every tick what should play: a clip that plays
already goes on, and a new one blends out of the old.

```rust
use thrum::prelude::*;

mod art;
use art::fox;

#[derive(Component)]
struct Fox {
    speed: Num,
    bites: Timer,
}

fn move_foxes(mut foxes: Query<(&Fox, &mut Model)>, tick: Tick) {
    for (fox, mut model) in &mut foxes {
        if fox.bites.running(tick) {
            model.play(fox::BITE.once().blend(seconds(0.05)), tick);
        } else if fox.speed > 0.1 {
            model.play(fox::RUN.speed(fox.speed / 4), tick);
        } else {
            model.play(fox::IDLE, tick);
        }
    }
}
```

| Call on a clip | What it does |
| --- | --- |
| nothing | Plays over and over, after a blend of 0.2 seconds. |
| `.once()` | Plays once and holds its end. `model.finished(tick)` then turns true. |
| `.speed(1.5)` | Plays faster. Under zero, it plays backwards. |
| `.restart()` | Plays from the start even if it plays already or holds its end. |
| `.starting_at(seconds(0.3))` | Starts that far into the clip, so a crowd that plays one clip is out of step. With `.speed(0)` it holds that pose. |
| `.blend(seconds(0.5))` | Takes that long to blend out of the clip before it. `Seconds::ZERO` cuts. |

A clip with any of these calls on it is a `thrum::Play`, and a `ModelClip` alone turns into one.
`clip.length()` is a clip's own length, for a timer or a cooldown that lasts as long. `model.rest()`
stops the model and stands it as its file has it. The clip and its moment are part of the world, so
every player, save and replay sees the same pose.

A clip played once holds its end for as long as a rule asks for it, however often. To play it again, as
when a second hit lands, ask for it with `.restart()` in the tick where that happens and in no other:

```rust
use thrum::prelude::*;

mod art;
use art::fox;

#[derive(Event)]
struct Hit {
    who: Entity,
}

fn flinch(hits: Events<Hit>, mut foxes: Query<&mut Model>, tick: Tick) {
    for hit in hits.read() {
        if let Some(mut fox) = foxes.get_mut(hit.who) {
            fox.play(fox::BITE.once().restart(), tick);
        }
    }
}
```

A frame function plays a clip on one screen alone, in place of the world's:

```rust
use thrum::prelude::*;

mod art;

#[derive(Component)]
struct Clerk;

fn greet(clerks: Query<Entity, With<Clerk>>, mut shown: Shown<Model>) {
    for clerk in &clerks {
        shown.of(clerk).play(art::clerk::WAVE);
    }
}
```

`shown.of(entity)` also turns, offsets, scales, tints, paints, flashes and hides a model, as it does a
[shape](scenes3d.md#change-a-look-on-the-screen-alone). In a test, `model_look(entity)` has the
`clip` the last picture showed and the seconds into it.

## Edit while the game runs

Save a model or one of its images while the game runs and the picture changes by itself. An edit that
keeps the model's size and its clips needs no build. One that changes either, or adds or renames a
file, changes `src/art.rs`, so the tool builds the game and puts it into the same window.

An entity keeps the scale it was made with, so a crate whose file grew taller stands taller.

## What a model may have

Thrum draws triangles with one set of texture coordinates for each image, the metal and rough
materials of glTF with normal, occlusion and emissive maps, cut-outs, and two-sided surfaces. It plays
clips that move, turn or scale nodes, and skins of up to 255 joints.

When the tool cooks a file that asks for more, it says so once, by the name of the model, with what to
do about it:

```text
props/fox: vertex colours are ignored; bake them into the base colour texture
```

| In the file | What Thrum does |
| --- | --- |
| Blended transparency | Cuts it out where it is less than half opaque. Glass comes out as a hole or a solid. |
| Morph targets (shape keys) | Leaves them out, in clips too. Use joints. |
| Vertex colours | Leaves them out. Bake them into a texture. |
| Mesh compression (Draco, meshopt), or numbers cut short by a packer (`KHR_mesh_quantization`) | Refuses the file with T0619. Export it without, or open it in Blender and write a new `.glb`. |
| Lights, cameras, empties and copies of one mesh | Leaves them out of a model. A [level file](levelfiles.md) has them all. |
| Animated materials and other properties | Leaves them out. Animate a node instead. |
| Extensions Thrum does not know | Leaves them out, and names each. |
| Images other than PNG and JPEG | Refuses a file whose textures are WebP, AVIF, Basis or DDS alone, with T0619. |
| Points and lines | Leaves them out. |

A file that cannot be read is refused with [T0619](errors.md), which names it and says what to do. A game
that runs already keeps the last model that could be read. A name with no file, or a clip of another model, is
[T0614](errors.md) when it can be known at startup; a rule that makes the mistake later is told once in
the tool's output, and the model stands at rest. So is a clip on a plain shape such as `Model::cuboid`, which
has none. A test game says both in its screen's `diagnostics`.

## When a model is loaded

A scene holds the models it shows, and gives their memory back when the game goes on to a scene that does
not show them. The engine finds most of them itself:

- what stands in the scene as it begins, as an entity or a piece of the level;
- what a prefab shows. A rule may spawn one at any time, so every scene holds it, until a scene names its
  model as below and has it to itself;
- what the scene has shown before, when the game comes back to it.

Name any other model that a rule shows later:

```rust,no_run
use thrum::prelude::*;
# mod art { pub mod props { use thrum::ModelAsset; pub const BOSS: ModelAsset = ModelAsset::new("props/boss", [-1.0, 0.0, -1.0], [1.0, 2.0, 1.0]); } }

fn cave(scene: &mut Scene) {
    scene.models([art::props::BOSS]);
}
```

A model that nobody named still loads when it is first shown. It is missing until it has, and the tool's
output names it once.

The game waits for its scene's models before the first tick. A wait too long to miss is covered with the
game's name and a bar in the colours of its [theme](interface.md). Once the scene runs, the models of the
scenes that may follow are fetched behind it: the scene described next in `Game::scene` order, those its
screen `accepts`, and any that the game has gone to from it before. Name what those scenes show, and going
there needs no wait. A match goes on under the cover, since its other players do not wait.

A page fetches every model's file while it loads, and holds on the graphics device only what its scene
needs.

A game with no models in `assets/` carries none of the code that draws them.
