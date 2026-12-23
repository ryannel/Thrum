# Make a 3D scene

A 3D game is a 2D game with a depth to it. Rules, players, input, interface, saves and the tool are
the same. A scene has a `Camera3d` in place of a `Camera2d`, an entity stands at a `Transform3d`, and it
shows a `Model` in place of a sprite. Sound plays too, but a [`Sound`](sound.md) on an entity has no
place in a 3D scene yet: it is heard at its full volume from anywhere.

Units are metres. `x` runs to the right, `y` runs up and `z` runs toward the camera, so ahead is
`-z`. An angle turns to the left.

```rust
use thrum::prelude::*;

fn yard(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(22.0, 235.0));
    scene.ground(Ground::flat().material(Color::hex(0x6f8f4a)));
    scene.camera(Camera3d::looking_at([4.0, 3.0, 8.0], [0.0, 1.0, 0.0]));
    scene.on_enter(build);
}

fn build(mut entities: Entities) {
    entities.spawn((
        Transform3d::at(0, 1, 0),
        Model::cuboid(2, 1, 2).material(Material::metal(Color::GOLD)),
    ));
}
```

`scene.sky` gives the sky's light by the Sun's height above the horizon and its compass bearing, in
degrees. Leave it out for a clear afternoon. `scene.ground` lays level ground at a height of zero;
without it the entities stand over the sky.

What stands still belongs in the scene's [level](levels3d.md) instead: a model that a rule adds there is
drawn and solid at once.

A game is 2D or 3D throughout. A scene with only an interface, such as a menu, needs no camera and
works in both. In a 3D game it stands before the sky. A game that has a `Camera2d` scene and a
`Camera3d` scene is refused at startup with T0215.

## Shapes and materials

`Model::cuboid(width, height, depth)`, `Model::sphere(radius)`, `Model::capsule(radius, height)`,
`Model::cylinder(radius, height)` and `Model::cone(radius, height)` are centred on their entity.
`.standing()` puts the entity at the foot instead, so a post at a height of zero stands on the
ground.

```rust
use thrum::prelude::*;

fn tree() -> impl Spawn {
    (Transform3d::at(4, 0, -6), Model::cone(1.4, 3).standing().material(Color::hex(0x3f7a35)))
}
```

A plain colour is a matte material. `Material::matte`, `Material::metal` and `Material::glowing` name
the others; `.roughness(0.2)` is polished and `.roughness(1.0)` is chalk. A material can first
appear at any tick. A glowing model is bright by itself and lights nothing around it.

Rules can change a `Model` as they change any component. Its colour, shape and size show from the
next tick.

A model from a glTF file is a `Model` too, with its own materials and clips:
[show models from files](models.md).

## Change a look on the screen alone

A frame function changes how one entity looks in this picture with `Shown<Model>`, as
[effects](effects.md) do with `Shown<Sprite>`. The world does not change, and the next picture starts
again from what the rules say.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Apple;

fn bob(apples: Query<Entity, With<Apple>>, mut shown: Shown<Model>, frame: Frame) {
    for apple in &apples {
        let mut apple = shown.of(apple);
        apple.turn_y(frame.seconds());
        apple.offset([0.0, 0.1 * frame.seconds().sin(), 0.0]);
    }
}
```

`shown.of(entity)` gives a `ShownModel`: turn it, offset it, scale it, give it another material, tint
it, flash it or hide it. In a test, `game.screen().model_look(entity)` returns the `ModelLook` the
last picture used and `model_pose(entity)` where it stood.

A frame function that dresses models or lights takes angles in radians, as it does in 2D. The camera's
and the sky's own numbers are in degrees.

`frame.my_character()` is the character of this screen's player. A view from its eyes hides its body
from that one screen:

```rust
use thrum::prelude::*;

fn no_own_body(mut shown: Shown<Model>, frame: Frame) {
    if let Some(me) = frame.my_character() {
        shown.of(me).hide();
    }
}
```

An entity that is [attached](prefabs.md#attach-and-detach-things) to another is drawn at its place on
it: it turns, moves and hides as its parent does, between ticks and after a frame function has dressed
the parent.

## Cameras

| Camera | What it does |
| --- | --- |
| `Camera3d::looking_at(eye, target)` | Stands at one point. |
| `Camera3d::following_my_character()` | Stays at `.offset(x, y, z)` from your character. |
| `Camera3d::following(entity)` | The same, for any entity. |
| `Camera3d::orbiting_my_character()` | Stays behind your character, at `.distance(m)` and `.height(m)`. |
| `Camera3d::eyes_of_my_character()` | Sees from your character's eyes, at `.height(m)`. |

`.look(Walk::LOOK)` turns the last two with the player's hand, in the picture that reads it. The rule
that walks the character reads the same [`Aim`](input.md#look-up-down-and-around), so both agree on
which way is ahead.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK)]
    #[aim(pitch = -70.0..=40.0)]
    look: Aim,
}

fn yard(scene: &mut Scene) {
    scene.camera(
        Camera3d::orbiting_my_character()
            .look(Walk::LOOK)
            .distance(5.0)
            .height(1.6)
            .damping(seconds(0.12)),
    );
}

fn walk(at: &mut Transform3d, walk: &Walk, tick: Tick) {
    let ahead = walk.look.direction_xz();
    at.position += (ahead * walk.go.y + ahead.right() * walk.go.x) * (tick.dt() * 5);
}
```

An orbiting camera never goes under the ground or into what the [level](levels3d.md) shows. While something
is behind it, it stands closer, and it goes gently back once the way is clear. Entities do not stop it, and
neither does a box from `level.add_box`, which nobody sees.

A frame function changes the camera through `Screen<Camera3d>`: its `fov` in degrees, `roll`,
`distance` and `near` are fields. So are `yaw` and `pitch`, the degrees it turns to the left and up on top
of the player's look, for a starting direction or a gun's kick. `shake`, `cut`, `ease_to` and `follow`
are the calls that [effects](effects.md) teach for a `Camera2d`. Teleport a character with
`Transform3d::teleport` and the camera lands with it.

`camera.ray(point)` gives the `Ray3d` under a point of the screen. `ray.at_height(0)` is where it
meets the ground. A [local action](input.md#keep-menu-keys-on-the-screen) says when to pick, and a
command carries the choice to the rules:

```rust
use thrum::prelude::*;

#[derive(Command)]
struct GoTo(Vec3);

#[derive(LocalActions)]
struct Pick {
    #[bind(Mouse::LEFT, Touch::tap())]
    pick: Button,
}

fn click(camera: Screen<Camera3d>, pick: MyInput<Pick>, pointer: Pointer, mut outbox: Outbox) {
    if pick.pick.pressed
        && let Some(place) = camera.ray(pointer.position()).at_height(0)
    {
        // A match that is over takes no more commands.
        let _ = outbox.send(GoTo(place));
    }
}
```

## Light

`Screen<Sky>` changes the light from a frame function. Keep the time of day in a resource, so every
player sees the same one:

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Light { sun: Num }

fn daylight(mut sky: Screen<Sky>, light: Res<Light>) {
    sky.sun_height = light.sun.f32();
}
```

A picture is exposed for its light, as an eye adapts. Dusk still reads as dusk. There is no Moon or
starlight yet: with the Sun far below the horizon, only a glowing model shows.

`Draw2d`, sprites, tile levels and 2D lights do not show in a 3D scene.
