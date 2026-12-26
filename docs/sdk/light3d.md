# Light a 3D scene

This chapter is about a 3D scene, by day and by night. For a 2D one, read [Light a 2D scene at night](lights.md).

A 3D scene looks finished with nothing set: the Sun casts shadows, the sky fills the shade, edges are
smooth and the picture is exposed as an eye sees it. This page changes that light: the sky, the lamps
you put in the world, and which parts of the look are drawn.

## The sky

`scene.sky` says what light the scene stands in.

| Sky | What it gives |
| --- | --- |
| `Sky::clear()` | A clear day, and what a scene has with no sky set. |
| `Sky::dusk()` | The Sun has just set. Lamps begin to tell. |
| `Sky::night()` | Stars under a full Moon that casts shadows. |

`.sun(height, bearing)` puts the Sun anywhere, in degrees; below -10 it is night and the Moon takes
over. `.haze(amount)` fills the air: 0 is clear to 100 km, 0.15 a fair day and 1 all but hides a hill
5 km away. It is the haze of a whole landscape, not a fog that fills a street. `.land(color)` gives the
land out to the horizon a colour, which lights the scene from below; left out, it takes the colour of
the scene's `Ground`. A place that hangs in the air has no land: [what is below](#what-is-below) says what it has.

```rust
use thrum::prelude::*;

fn desert(scene: &mut Scene) {
    scene.sky(Sky::clear().sun(35.0, 200.0).haze(0.4).land(Color::hex(0xc9a066)));
}

fn moonless(scene: &mut Scene) {
    scene.sky(Sky { moon: 0.0, ..Sky::night() });
}
```

With `moon: 0.0` the sky is full of stars and the land under it is black wherever no lamp shines.
Clouds and wind are the scene's [weather](outdoors.md).

### What is below

A course in the sky, a floating island or a summit needs something to hang over. One word on the sky gives it:

| Sky | What is below the horizon |
| --- | --- |
| `Sky::clear()` | Land, out to the horizon. |
| `Sky::clear().open()` | Nothing but air. The sky goes on below: pale by day, dark at dusk, with stars at night, and grey under a closed deck of cloud. |
| `Sky::clear().over_clouds(-40.0)` | A sea of cloud whose highest billows stand 40 m below zero. |

```rust
use thrum::prelude::*;

const TRACK: Layer = Layer::new("track");

fn course(scene: &mut Scene) {
    scene.sky(Sky::clear().over_clouds(-40.0));
    scene.on_enter(|mut level: LevelMut3d| {
        level.add(Model::cuboid(8, 0.5, 30), vec3(0, 0, 0), TRACK);
    });
    scene.camera(Camera3d::looking_at([12.0, 14.0, 20.0], [0.0, 0.0, 0.0]));
}
```

Both hold for every Sun, haze and weather, from straight above to the horizon, and light the scene from below with what
is seen there. The clouds take the Sun's colour and the shadows of what stands over them, drift with the wind, and
swallow what goes into them: a pillar that runs down to -80 has no end to hide, and a marble that falls off is gone before
its fall is over. Leave 20 m or more between the lowest thing a player looks at and the clouds, or their billows look
small. A `Light3d` does not light them. They are for the eye alone, so a rule that catches a fall asks for a height. A scene with a flat `Ground` hides
what is below it.

`Screen<Sky>` changes all this too, as `sky.below = Below::Clouds(-60.0)`. A game draws the clouds if one of its scenes
starts over them.

### The time of day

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

## The eye

Every picture is exposed for its light, as an eye adapts. Noon and dusk both read well, and dusk still
reads as dusk. Walk under a roof by day and the room opens up over about a second while the window
goes bright; step out and the glare settles. A lamp at night does the opposite. A camera cut takes the
new light at once. `Look::exposure` makes every picture brighter or darker than that, in stops, by at most 8.

## Lamps

`Light3d` is a lamp on an entity, at its `Transform3d`. `Light3d::point` shines all round and
`Light3d::cone` ahead of its entity, as wide as the angle between its sides. Each takes a colour and a
reach in metres, at which its light has faded to nothing. A shorter reach costs less. An `Angle` counts
less than a whole turn, so for light all round use `point`, not a cone of 360 degrees.

`.lumens` is how much light it gives, as on a bulb's box. A cone holds the same light in a smaller
space, so it is brighter where it points.

| Lamp | Lumens |
| --- | --- |
| A candle | 12 |
| A table lamp | 450 |
| A household bulb, and a lamp that names none | 800 |
| A car's headlamp | 1,000 |
| A street lamp | 5,000 |

By day the Sun outshines every one of them, as it does outdoors.

```rust
use thrum::prelude::*;

const WARM: Color = Color::rgb(1.0, 0.75, 0.45);

pub fn light_street(mut entities: Entities) {
    // A lamp on a post, shining down.
    entities.spawn((
        Transform3d::at(4, 5, -6).facing(vec3(0, -1, 0)),
        Light3d::cone(WARM, 12, Angle::degrees(140)).lumens(5000),
    ));
    // A lantern: the light leaves the glowing model, in its colour.
    entities.spawn((
        Transform3d::at(1, 1, -2),
        Model::sphere(0.12).material(Material::glowing(WARM)),
        Light3d::glow(8),
    ));
}
```

`Light3d::glow(reach)` makes a glowing model and its lamp one thing. It takes the model's colour, the
model shines as bright as the lamp is, and both go out together.

A lamp is world state. A rule moves it, changes its `lumens` and `reach` and removes it, the same on
every screen. A frame function makes it waver for one picture with `Shown<Light3d>`:

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Torch;

fn flicker(torches: Query<Entity, With<Torch>>, mut shown: Shown<Light3d>, frame: Frame) {
    for torch in &torches {
        shown.of(torch).strength(1.0 + 0.15 * (frame.seconds() * 11.0).sin());
    }
}
```

`of` returns a `ShownLight3d`: `strength` multiplies the light, `reach` replaces the reach and `hide` puts
the lamp out. In a test, `game.screen().lights3d()` returns the lamps the last picture showed, each a
`LightLook3d` with its place `at`, its `lumens`, its `reach` and its `entity`, which is `None` for a flash
from [`Draw3d::light`](feel.md#show-a-burst-a-stream-and-a-flash-of-light).

One picture shows at most 64 lit lamps; one that is out does not count. When a scene holds more, the
ones that matter least from the camera are left out, and the screen's diagnostics and the game's
output name the scene. `Look::lamps` raises the limit to at most 256.

The 32 that matter most cast shadows, on every device: a wall stops their light and a person who walks by
throws a shadow. A lamp past those 32 shines through walls, so in a large building keep each lamp's reach
inside its room. All of them may shine on one spot, but each pixel pays for every lamp that reaches it, so
where many stand together give each a short reach.

## Light that bounces

What the Sun or a lamp lights shines on, in its own colour, on what is round it. Somebody who stands before
a lamp is lit by the wall behind you, and a red wall warms the floor at its foot. A room takes the daylight
that comes in at its door and is dark once the door is shut. There is nothing to set.

- **A wall stops the light, however thin, and a gap lets the sky in.** For a dark room, let its walls, floor
  and ceiling meet.
- **It follows a change**, such as a door that opens or a lamp that goes out, within a few seconds. A camera
  cut to another place is lit from its first picture.
- **Solids, levels, terrain and models stop and colour it.** Walking people and plants take it, and what is behind
  them is lit as if they were not there. A lake and a river take only the light of the Sun and the sky.
- **The light of sixteen lamps bounces**, the ones that matter most from the camera. Any other lamp lights only
  what it shines on.
- **It reaches 80 m from the camera to each side, and 40 m up and down.** Past that the sky lights the shade.

It is the same on every device. Where the hardware traces rays it finds what each lights, and elsewhere, as in
Chrome, a shader does. A device that can trace rays and fails to make them ready draws as one that cannot, and
the game's output then says that it goes on without rays and why.

## The look

`Game::look` names how the game is drawn. `Look::standard()` is what a game has with nothing set. Turn
a part off for speed or style, or up:

```rust
use thrum::prelude::*;
use thrum::Contact;

fn game() -> Game {
    Game::new("Cellar")
        .look(Look::standard().reflections(false).contact(Contact::Traced).bloom(2.0))
        .scene(|scene: &mut Scene| {
            scene.sky(Sky::night());
        })
}
```

What each part costs depends on the picture's size and on the scene. These are milliseconds of an M3 Max's
graphics time for each picture at 1920 by 1080, in a yard by day, a street of 12 lamps and a room of
four. A part's row is what the picture saves without it.

| Part | Yard | Street | Room | Without it |
| --- | --- | --- | --- | --- |
| Everything | 6.5 | 8.5 | 9.4 | |
| `bounce` | 1.8 | 2.2 | 2.4 | A room is lit only by its lamps and the sky. |
| `reflections` | 0.8 | 1.9 | 1.9 | A smooth floor shows only the sky. |
| `edges` | 1.9 | 1.8 | 2.2 | `Edges::Rough` is jagged. |
| `lamp_shadows` | 0.1 | 0.7 | 1.1 | A lamp shines through walls. |
| `bloom` | 1.2 | 1.1 | 1.6 | A lamp has no glow round it. |
| `contact` | 0.1 | 0.3 | 0.4 | Things seem to float a little. |
| `Look::plain()` | 1.5 | 1.5 | 1.9 | What is left with every part off. |

Chrome on the same Mac takes 5.5, 6.6 and 7.6 ms for everything. It rebuilds the picture with TAAU, where a
window on the Mac takes MetalFX for 0.8 to 1 ms more, and it draws maps for the shadows of lamps, which the Mac traces
with rays.

What nobody sees costs little: a solid outside the picture is not drawn. The Sun's shadow maps are kept from one
picture to the next, and only the part where something moved is drawn again. So a scene that mostly stands still
pays little for its shadows, and one with thousands of moving bodies pays for each of them.

### When a device cannot keep up

A game with `Edges::Smooth`, as every 3D game has unless it says otherwise, holds the rate of the screen
it is on: 120 pictures a second on a fast Mac or iPhone, 60 on most others, and the same in Chrome. When
the graphics chip takes too long, parts of the picture give way one after another, each as far as it goes,
and come back when there is room.

| `GivesWay` | What a player sees |
| --- | --- |
| `Size` | The picture is drawn at 85, 75 and then 67 parts of a hundred of the screen's size in each direction and rebuilt to fit it. It is a little softer in motion. It never goes lower. |
| `Outdoors` | Grass has fewer and wider blades. A tree shows by its picture a little nearer. The edge of a cloud is a little softer while the camera turns. |
| `Water` | Foam and the ripples of a current follow in small steps, and the net of light on the bed is softer and ends sooner. |
| `Air` | The light of the sky and the haze follow a moving Sun in small steps. |
| `LampShadows` | The shadow of something quick beside a lamp lags. |
| `BouncedLight` | A room takes longer to fill with light when its door opens. |
| `Contact` | Shade in corners is coarser. |
| `Particles` | New bursts and streams throw 60 and then 30 parts of a hundred of their particles. |
| `Reflections` | A dull floor loses its reflections, then a smooth one too. A lake then mirrors only what the camera sees. |

That is the order with nothing set. `Look::gives_way` sets another. What it leaves out never gives way,
and an empty list gives nothing up:

```rust
use thrum::prelude::*;
use thrum::GivesWay;

fn game() -> Game {
    // A puzzle told in mirrors: keep them, and give up size last.
    Game::new("Looking glass")
        .look(Look::standard().gives_way(&[GivesWay::Air, GivesWay::Contact, GivesWay::Size]))
        .scene(|_: &mut Scene| {})
}
```

A slow rule or a slow frame function costs no quality, because a plainer picture would not make it
quicker. When nothing is left to give and pictures still miss refreshes of a screen of more than 90 Hz,
the game shows every second refresh, evenly, until its pictures would fit again.

This is where an M3 Max stands on its own screen with `Look::standard()`, at 67 parts of that screen's size. 120
pictures a second leave 8.3 milliseconds for each.

| Scene | Only size given up, ms | Everything given up, ms | Pictures a second |
| --- | --- | --- | --- |
| Yard | 7.8 | 7.0 | 120, with little to spare: not while the Mac compiles something beside it. |
| 5,000 solids | 8.8 | 7.7 | 60. At 120 one refresh in 16 would get no picture of its own. |
| Street | 11.0 | 8.3 | 60. At 120 it would be one in 16. |
| Room | 12.3 | 9.9 | 60. At 120 it would be one in 6. |

`bounce` is about a quarter of each of these, and the most that a game or its player can save by leaving one part out.

#### Make up every second picture

In [the settings](menus.md) a player can have every second picture made up from the two on either side of it. A game that
settles at 60 pictures a second then shows 120. It is off to begin with, for two reasons:

- **Everything is seen one refresh later**, 8 ms at 120 a second, because what lies between two pictures can only be shown
  once the second is drawn.
- **It guesses.** Behind something quick the edge of the background can wobble. Texts and menus are drawn over it and stay
  as they are.

It needs macOS 26, a screen of more than 90 Hz that can show light brighter than white, and a chip that offers it, as an
M3 Max does. The settings leave the option out elsewhere.

The `status` tool of `thrum mcp` says what gave way. In its `look`, `rate` has the screen's rate, the
`order`, what `gave_way` and how far, what the pictures are `limited_by` (the graphics chip, the rules,
making pictures ready, or something outside the game) and `why`. An offscreen picture always has its full
size and quality.

To see that a finished game holds the rate, run its release build with `--thrum-full-screen 60`. It
covers the screen for a minute, prints every picture that came late and what held it up, and fails if one
did.

Each device draws what it can. The `status` tool of `thrum mcp` answers with a `look`: what the game
asked for of each part, what this device chose, and why when they differ. It also counts the lamps
shown and left out.
