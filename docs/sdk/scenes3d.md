# Make a 3D scene

A 3D game is a 2D game with a depth to it. Rules, players, input, interface, saves and the tool are
the same. A scene has a `Camera3d` in place of a `Camera2d`, an entity stands at a `Transform3d`, and it
shows a `Model` in place of a sprite. A `Sound` on an entity is heard where the entity stands, from where the
camera is: see [Hear a 3D scene](sound.md#hear-a-3d-scene).

To start from something that plays, use `thrum new island --template 3d` or
`thrum new cloister --template first-person`. [Put a 3D game together](first3d.md) makes a smaller one from
nothing.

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
without it the entities stand over the sky. [Light a 3D scene](light3d.md) has the rest of the light. A 3D
scene with no `scene.camera` is seen from `Camera3d::default()`, which stands still 8 m from the origin.

What stands still belongs in the scene's [level](levels3d.md) instead: a model that a rule adds there is
drawn and solid at once.

A game is 2D or 3D throughout. A scene with only an interface, such as a menu, needs no camera and
works in both. In a 3D game it stands before the sky. A game that has a `Camera2d` scene and a
`Camera3d` scene is refused at startup with T0215.

## Shapes and materials

`Model::cuboid(width, height, depth)`, `Model::sphere(radius)`, `Model::capsule(radius, height)`,
`Model::cylinder(radius, height)`, `Model::cone(radius, height)` and `Model::ellipsoid(width, height, depth)`
are centred on their entity. `.standing()` puts the entity at the foot instead, so a post at a height of zero
stands on the ground. A quarter turn lays one down: `Transform3d::at(0, 0.1, 0).turned_z(Angle::degrees(90))`
lays a cylinder along `x`, and `.turned_x(..)` along `z`.

```rust
use thrum::prelude::*;

fn tree() -> impl Spawn {
    (Transform3d::at(4, 0, -6), Model::cone(1.4, 3).standing().material(Color::hex(0x3f7a35)))
}
```

A plain colour is a matte material. `Material::matte`, `Material::metal` and `Material::glowing` name
the others; `.roughness(0.2)` is polished and `.roughness(1.0)` is chalk. A material can first
appear at any tick. A glowing model is bright by itself; `Light3d::glow`
makes it [a lamp](light3d.md#lamps) that lights what is round it.

Rules can change a `Model` as they change any component. Its colour, shape and size show from the
next tick.

Rounded edges, rings, cups, pipes and arches, and walls of brick, paper, tiles or boards, are a word each:
[make things without an artist](shapes.md). A model from a glTF file is a `Model` too, with its own materials and clips:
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

`Me` is this screen's player, and `me.character()` its character. A view from its eyes hides its body
from that one screen, and [shows what it holds](feel.md#hold-something-in-first-person):

```rust
use thrum::prelude::*;

fn no_own_body(mut shown: Shown<Model>, me: Me) {
    if let Some(me) = me.character() {
        shown.of(me).hide();
    }
}
```

An entity that is [attached](prefabs.md#attach-and-detach-things) to another is drawn at its place on
it: it turns, moves and hides as its parent does, between ticks and after a frame function has dressed
the parent. A lamp or a sound on it is there too, and a camera can follow it.

## Read where a thing is drawn

A frame function sees where things are drawn as `Pose3d`: the place between the last two ticks that the
picture shows, on its parent if it has one, in plain `f32`. Ask for `&Pose3d` in a frame function's query where
a rule would ask for `&Transform3d`, which a frame function's query refuses. Here a sign shines while the
camera is near and in front of it:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Sign;

fn shine(
    signs: Query<(Entity, &Pose3d), With<Sign>>,
    camera: Screen<Camera3d>,
    mut shown: Shown<Model>,
) {
    let [x, y, z] = camera.eye();
    let eye = vec3(x, y, z);
    for (sign, pose) in &signs {
        let [x, y, z] = pose.position;
        let away = eye - vec3(x, y, z);
        let in_front = pose.rotation.forward().dot(away) > 0;
        if in_front && away.length() < 4 {
            shown.of(sign).material(Material::glowing(Color::GOLD));
        }
    }
}
```

| Of a `Pose3d` | What it is |
| --- | --- |
| `position` | Three numbers in metres, in the world. |
| `rotation` | A `Rot3`, as a transform has: `forward()` is ahead, and `rotate(v)` takes a direction of the thing's own into the world. |
| `scale` | How large it is drawn. |
| `cut` | True in the first picture after a jump, such as a teleport, which nothing should be drawn across. |

A rule never sees a pose, which differs from one screen to the next. A lamp, a sound or a camera that only has
to be on the thing needs none: give each the entity.

## Cameras

| Camera | What it does |
| --- | --- |
| `Camera3d::looking_at(eye, target)` | Stands at one point. |
| `Camera3d::looking_at(eye, target).keeping_us_in_view(30.0)` | Looks from the same side at everybody who [plays at this screen](together.md), further back while they are apart. |
| `Camera3d::following_my_character()` | Stays at `.offset(x, y, z)` from your character. |
| `Camera3d::following(entity)` | The same, for any entity. |
| `Camera3d::orbiting_my_character()` | Stays behind your character, at `.distance(m)` and `.height(m)`. |
| `Camera3d::chasing_my_character()` | Keeps up behind your [car](cars.md#show-it), at `.distance(m)` and `.height(m)`. |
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
    at.position += walk.look.walk(walk.go) * (tick.dt() * 5);
}
```

`look.walk(push)` is the level way that a push of the stick means to a player who looks that way.

An orbiting camera never goes under the ground or into a piece of the [level](levels3d.md) that is both drawn
and solid. While something is behind it, it stands closer; under a low roof it looks at the middle of the
character's `Collider3d` instead of at its `.height(m)`; and it goes gently back once the way is clear. Where a
ledge or a crate hides the character's legs for longer than a moment, it comes up to half as near to show them.
Entities do not stop it, and neither does a piece from `level.place`, which is only drawn, or from
`level.add_box`, which is only solid.

A frame function changes the camera through `Screen<Camera3d>`: its `fov` in degrees, `roll`,
`distance` and `near` are fields. So are `yaw` and `pitch`, the degrees it turns to the left and up on top
of the player's look, for a recoil that moves the aim. `kick` and `nudge` are
[only seen](feel.md#kick-the-camera). `shake`, `cut`, `ease_to` and `follow` are the calls that
[effects](effects.md) teach for a `Camera2d`. Teleport a character with `Transform3d::teleport` and the
camera lands with it.

### Say where a look starts, and take the view for a moment

`.first_look(left, up)` after `.look(..)` says in degrees which way the player looks when the scene begins. It
turns the `Aim` itself, so the rule that walks the character needs no sum for it.

`camera.look_at(place, over)` turns the view to a place for as long as a frame function says so, and
`camera.look_from(eye, place, over)` also moves the camera there. The view takes `over` to go, and the same to
come back once nothing says so any more. Meanwhile the player's hand turns nothing, so it comes back to where
they were looking.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Mouse::look(), Pad::RIGHT_STICK)]
    look: Aim,
}

#[derive(Phase)]
enum Hours { Walking, Caught }

#[derive(Component)]
struct Face;

fn night(scene: &mut Scene) {
    scene.phases(Hours::Walking);
    // The bed is behind you, and the door is to the right.
    scene.camera(Camera3d::eyes_of_my_character().look(Walk::LOOK).first_look(-72.0, 0.0));
    scene.each_frame(caught);
}

fn caught(hours: Phase<'_, Hours>, faces: Query<'_, &Pose3d, With<Face>>, mut camera: Screen<'_, Camera3d>) {
    for face in &faces {
        if hours.is(Hours::Caught) {
            camera.look_at(face.position, seconds(0.3));
        }
    }
}
```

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

A function that sets up scenes of both kinds takes `impl Into<SceneCamera>`, which a `Camera2d` and a
`Camera3d` both are, and hands it to `scene.camera` as it came:

```rust
use thrum::prelude::*;
use thrum::SceneCamera;

fn stage(scene: &mut Scene, camera: impl Into<SceneCamera>) {
    scene.camera(camera);
    scene.rules(keep_score);
}

fn table(scene: &mut Scene) {
    stage(scene, Camera2d::fit_height(14.0));
}

fn valley(scene: &mut Scene) {
    stage(scene, Camera3d::looking_at([0.0, 6.0, 12.0], [0.0, 1.0, 0.0]));
}

fn keep_score() {}
```

## Light

`scene.sky` lights a scene, from a clear noon to a night of stars, and `Light3d` puts lamps in it.
[Light a 3D scene](light3d.md) teaches both, how a picture is exposed, and how to turn parts of the
look off.

Sprites, shapes, tile levels and 2D lights do not show in a 3D scene. A scene setting or a frame function
that is only for them, such as `scene.background` or `Draw2d`, is refused in a 3D game with
[T0221](errors.md), and an entity with a `Sprite` is named once in the game's log.
