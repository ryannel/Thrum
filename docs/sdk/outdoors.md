# Weather, lakes and rivers

A 3D scene can stand under a sky with clouds that drift and a wind that blows. Rules set the weather
and ask about it, so what a player sees is what the rules know. Speeds are metres a second.

```rust
use thrum::prelude::*;

fn field(scene: &mut Scene) {
    scene.ground(Ground::flat().material(Color::hex(0x6f8f4a)));
    scene.camera(Camera3d::looking_at([0.0, 2.0, 8.0], [0.0, 4.0, 0.0]));
    scene.weather(Weather::fair());
}
```

## Choose the weather

| Weather | Cloud | Wind | Rain |
|---|---|---|---|
| `Weather::clear()` | none | 2 | none |
| `Weather::fair()` | scattered heaps with flat bases, and thin ice high above | 4 | none |
| `Weather::cloudy()` | broad banks with blue between them | 6 | none |
| `Weather::overcast()` | a closed grey deck | 5 | none |
| `Weather::rainy()` | a closed deck, darker and rougher | 8 | 6 mm an hour |
| `Weather::storm()` | a low dark deck, torn into lobes | 16 | 30 mm an hour |

Each is a value to start from. `.wind(vec3(8, 0, 0))` is the way the air moves and how fast.
`.rain(mm_an_hour)` and `.cover(share)`, from 0 to 1, set the rest. The share is how much of the sky the
clouds cover: `Weather::cloudy()` covers 0.6 of it, and from there `.cover(share)` goes from a few banks to a closed
sky. `Weather::overcast().cover(0.5)` is a deck that ends half way across the sky, and `Weather::storm().cover(0.5)` is a
storm that is coming or going. Heaps stand apart, so `Weather::fair()` leaves most of the sky blue at any share. The
winds in the table blow toward `+x`. The picture does not show falling rain yet: `rain_now` and `wetness_now` are for your rules.

The weather is the resource `Weather`. `turn_to` changes it over a time. Say it every tick if that is
simplest: asking for the same weather again changes nothing, and the turn keeps the time it was first given.

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Boss { angry: bool }

fn mood(mut weather: ResMut<Weather>, boss: Res<Boss>) {
    let next = if boss.angry { Weather::storm() } else { Weather::fair() };
    weather.turn_to(next, seconds(40));
}
```

Give a turn 20 seconds or more. In a quicker one the ground is too dark for a second as the sky closes, because the
light that the deck gives follows a moment behind the deck.

`*weather = Weather::storm()` changes it at once, so do that behind a [camera cut](levels.md), with
`camera.cut()` or a change of scene. Without one the sky flares for a second, and a light band crosses it for
some seconds more while the light in the new clouds is worked out. `set_wind`, `set_rain` and
`set_cover` change one thing, at any tick, and leave the rest of a turn alone:
`weather.set_wind(weather.wind_now() + push * tick.dt())` is a staff that raises the wind while it is held.
None of these moves a cloud that is already there. Every game opens under the same clouds, and the wind
takes them from there.

## Call up a thunderhead

A rule can put one great cloud in the sky, in any weather. It grows over a place in the time you give, rides away on the
clouds' wind, stands for ten minutes and thins away in five. Under it it is dark, and it rains. A closed deck hides the
cloud itself: there the deck goes dark where it stands, and the dark comes over with it.

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Quest { cursed: bool }

fn omen(quest: Res<Quest>, mut weather: ResMut<Weather>) {
    if quest.cursed {
        weather.call_thunderhead(vec3(-6000, 0, 0), seconds(90));
    }
}
```

The clouds' wind is twice the wind at the ground, so call it up against the wind if it is to come overhead:
at `Weather::cloudy()`'s 6 metres a second, a cloud 6,000 metres away is there after 500 seconds. There is one at a time,
and calling another while it stands changes nothing. A rule may set or turn the weather and call one up in the same tick.

## Ask what the weather is doing

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Flag { lift: Num }

fn stream(weather: Res<Weather>, mut flags: Query<(&Transform3d, &mut Flag)>) {
    for (at, flag) in &mut flags {
        // A flag hangs in still air and stands straight out in a gale.
        flag.lift = (weather.wind_at(at.position).length() / 16).min(Num::ONE);
    }
}

fn hud(mut ui: Ui, weather: Res<Weather>) {
    if weather.rain_now() > 0 {
        ui.top_left(|ui| { ui.text("Rain"); });
    }
}
```

| Question | Call |
|---|---|
| The wind here, with its gusts | `weather.wind_at(point)`, a `Vec3` |
| The wind without gusts | `weather.wind_now()` |
| How much of the sky is cloud, 0 to 1 | `weather.cover_now()` |
| How hard it rains, in mm an hour | `weather.rain_now()` |
| How hard it rains here, with a thunderhead's own rain | `weather.rain_at(point)` |
| Where a thunderhead stands, and how far it has grown, 0 to 1 | `weather.thunderhead()`, a `Thunderhead` with `position` and `grown`, if there is one |
| How wet open ground is, 0 to 1, from the weather's own rain and not a thunderhead's | `weather.wetness_now()` |

There is one wind, and it is the wind that moves the clouds. A gust is 0.6 to 1.4 of it and rides with the
air. Wetness rises in minutes of rain and takes longer to dry, which makes it a good number for how a tyre
grips. The Sun, haze, dusk and stars stay with [`Sky`](light3d.md).

A few clouds leave the picture as bright as a clear sky does. A deck darkens it, by half a stop under an
overcast sky and by nearly two in a storm, by day and at sunset alike, and dusk under one is dim and blue. Things
under a deck get the light of the deck above them: a white card on the ground is about as bright as the sky, one that
stands is half as bright, and a porch is dark on a Mac or a phone that traces rays.

Weather belongs to a scene, so a cabin that is a scene of its own needs its own `scene.weather`. To carry a
storm through the door, keep it in a resource of the game, `Game::resource(Outside(Weather::fair()))`. Give
both scenes `scene.on_enter(resume)` and `scene.rules(remember)`, and the storm goes on while the player is
indoors.

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Outside(Weather);

fn remember(weather: Res<Weather>, mut outside: ResMut<Outside>) {
    outside.0 = *weather;
}

fn resume(mut weather: ResMut<Weather>, outside: Res<Outside>) {
    *weather = outside.0;
}
```

The weather is part of the world. A recording, a rewind and a player who joins a match late all have the same
clouds in the same places, and a rule you edit and save leaves the sky as it is.

A [run save](saves.md) holds what you put in it. Put the `Weather` in, and write it back as the scene
opens: the clouds, the gusts and the wet ground come back with it, and so does a turn that was under way. A
save without it opens under the scene's own weather, with new clouds and dry ground.

```rust
use thrum::prelude::*;

#[derive(Save)]
struct Checkpoint {
    weather: Weather,
}

fn capture(weather: Res<Weather>) -> Checkpoint {
    Checkpoint { weather: *weather }
}

fn go_on(save: Restored<Checkpoint>, mut weather: ResMut<Weather>) {
    if let Some(save) = save.get() {
        *weather = save.weather;
    }
}
```

## Pour a lake

Water goes into a level as a box or a model does, and it needs a [`Terrain`](worlds.md) to lie on: the scene's own
ground, or one a rule loads. `Terrain::flat(128)` is level ground 128 m across.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

fn park(scene: &mut Scene) {
    let ground = Terrain::flat(128).material(SoilAsset::GRASS).shore(SoilAsset::SAND);
    scene.ground(ground.on(GROUND));
    scene.weather(Weather::fair());
    scene.on_enter(dig);
}

fn dig(mut level: LevelMut3d) {
    level.pour(Water::lake((0, 0)).dug(20, 3));
}
```

`Water::lake((x, z))` fills the hollow around a place, to 0.3 m short of where it would run over. `.height(y)` puts
its surface at a height you choose. `.dug(radius, depth)` digs the hollow first, on ground that has none, with a beach
that slopes gently in and a shore that wanders. A dug lake has to be over 0.3 m deep, and wider than a few of the
terrain's cells.

Anywhere water asks for a place it takes an `(x, z)` or a `Vec3`, whose height it ignores. A function of yours that
passes one on takes a `GroundPoint`:

```rust
use thrum::{GroundPoint, prelude::*};

fn puddle(at: impl Into<GroundPoint>) -> Water {
    Water::lake(at).dug(6, 1)
}
```

`.shore(SoilAsset::SAND)` on the terrain is the soil under the water and along its edge. Where there is no water there
is no shore, so a hollow without a lake keeps its grass.

## Run a river

A river is the line it follows, from its source to its end. You give the course and not the height.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

fn valley(x: Num, z: Num) -> Num {
    let sides = x * x / 200;
    let fall = (z - 60).abs() / 100;
    let hollow = (Num::ONE - (x * x + (z - 60) * (z - 60)) / 2000).max(Num::ZERO) * 4;
    sides + fall - hollow
}

fn brook(scene: &mut Scene) {
    let ground = Terrain::shaped(256, 1, valley)
        .material(SoilAsset::GRASS)
        .steep(SoilAsset::ROCK)
        .shore(SoilAsset::GRAVEL);
    scene.ground(ground.on(GROUND));
    scene.on_enter(fill);
}

fn fill(mut level: LevelMut3d) {
    level.pour(Water::lake((0, 60)));
    level.pour(Water::river([(6, -120), (-8, -70), (8, -20), (0, 20)]).width(6).depth(0.6));
}
```

The river cuts its own bed. It finds its level from the ground under the line, falls all the way and meets the lake
flush. It runs fast and white where the ground is steep and slow where it is flat, and the outside of a bend is deeper.
`.width` is 6 m and `.depth` 0.6 m unless you say, and a deeper river runs faster. Cells of a quarter of the width or
less are needed to cut it, and smaller ones give a rounder bank.

A river ends in a lake, in a river poured before it, or at the edge of the ground. It may start in a lake. Pour what a
river ends in before the river. One river goes no further than the first water it meets, so for a river through a lake
pour two: one that ends in the lake and one that starts there.

`pour` returns a `LevelPiece`, and `level.remove(river)` takes the river out: its bed closes, because the ground you gave
is kept as it was. Water is saved, rewound and sent to a player who joins late with the rest of the level. Pouring and
removing work the whole ground out again. That takes 10 ms on ground of 256 cells a side and over half a second on 1,024,
so do them as a scene opens or behind a cut.

A [content record](rules.md) can hold a `Water`, as `Lake(at: (0, 60))` or
`River(along: [(6, -120), (0, 20)], width: 6)`.

## Wade, swim and float

`level.water(place)` takes a point or an `(x, z)` and gives `None` on dry land, or a `WaterAt`:

| Field | What it is |
|---|---|
| `height` | The height of the still surface |
| `depth` | From the surface to the bed |
| `flow` | The current, a `Vec3`. Zero in a lake, but before a river's mouth |

Water stops nothing and pushes nothing by itself. A character walks along the bed until a rule lifts them:

```rust
use thrum::prelude::*;

/// What water makes of a walker's pace: it slows a wader, and the current pushes.
fn wade(pace: Vec3, at: Vec3, water: WaterAt) -> Vec3 {
    let drag = ((water.height - at.y) / 2).max(Num::ZERO).min(num(0.7));
    pace * (Num::ONE - drag) + water.flow * drag
}

/// How fast a swimmer rises: up to 1.5 m a second, until 1.3 m of them are under water.
fn lift(at: Vec3, water: WaterAt) -> Option<Num> {
    let under = water.height - at.y;
    (under > 1.3).then(|| ((under - 1.3) * 3).min(num(1.5)))
}

#[derive(Component)]
struct Leaf;

fn drift(level: Level3d, mut leaves: Query<&mut Transform3d, With<Leaf>>, tick: Tick) {
    for at in &mut leaves {
        if let Some(water) = level.water(at.position) {
            at.position += water.flow * tick.dt();
            at.position.y = water.height;
        }
    }
}
```

Use `wade` on the pace of [the walker](levels3d.md#move-a-character), and set their fall to what `lift` gives. The current
near a bank turns gently away from it, so what drifts on a river comes to its end, and in a lake it spreads out and fades.

The surface a rule reads is still. The picture draws waves on it, higher as the weather's wind rises, up to 0.3 m in a
storm. They are only seen, and a body from [`Body3d`](bodies.md) falls through water as through air. Water is drawn
through an open hull.

`Look::water` says how much of the water a picture draws, and means the same on every device:

| `WaterDetail` | What is drawn |
| --- | --- |
| `Simple` | Waves, colour and foam. The water mirrors what the camera sees of the shore, and the sky. `Look::plain()` has this. |
| `Standard` | It also mirrors land that the camera does not see, and the Sun draws a net of light on the bed. A game has this with nothing set. |
| `Fine` | Every ripple, a sharper mirror and a finer net, for water that is looked at from near by. |

A page has as many images for its light as its browser gives it. Chrome on a Mac gives 48, which is enough for
everything. Every browser gives at least 16, and beside a lake that the Sun lights those run out: the net of light
takes some, and a smooth floor there then mirrors only the sky. The `status` tool says so, and `WaterDetail::Simple`
gives the floor its reflections back.

```rust
use thrum::prelude::*;
use thrum::WaterDetail;

fn game() -> Game {
    Game::new("Cove")
        .look(Look::standard().water(WaterDetail::Fine))
        .scene(|scene: &mut Scene| {
            scene.ground(Terrain::flat(128));
            scene.on_enter(|mut level: LevelMut3d| {
                level.pour(Water::lake((0, 0)).dug(20, 3));
            });
        })
}
```

Water that covers little of the picture costs little, and what a hill hides costs almost nothing. A device that cannot
draw it in time [gives way](light3d.md#when-a-device-cannot-keep-up) in parts of it that nobody looks for.

`examples/valley` in Thrum's repository is this valley with leaves on its river and somebody to wade in.

## Test it

A test reads the weather as it reads any resource, with no window and no feature.

```rust
use thrum::prelude::*;

fn worsen(mut weather: ResMut<Weather>) {
    weather.turn_to(Weather::storm(), seconds(40));
}

#[test]
fn a_storm_takes_forty_seconds() -> Result {
    let mut game = Game::new("Field")
        .scene(|scene: &mut Scene| {
            scene.weather(Weather::fair());
            scene.rules(worsen);
        })
        .test()?;
    game.step_for(seconds(20))?;
    let half = game.resource::<Weather>()?.wind_now().x;
    assert!(half > 4 && half < 16);
    game.step_for(seconds(21))?;
    assert_eq!(game.resource::<Weather>()?.wind_now(), vec3(16, 0, 0));
    Ok(())
}
```

Water is there in a test too.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

fn bowl(x: Num, z: Num) -> Num {
    (x * x + z * z) / 100
}

fn fill(mut level: LevelMut3d) {
    level.pour(Water::lake((0, 0)).height(2));
}

#[test]
fn the_pond_is_two_metres_deep() -> Result {
    let game = Game::new("Pond")
        .scene(|scene: &mut Scene| {
            scene.ground(Terrain::shaped(64, 1, bowl).on(GROUND));
            scene.on_enter(fill);
        })
        .test()?;
    let water = game.level3d().water((0, 0)).expect("the middle is wet");
    assert_eq!((water.height, water.depth), (num(2.0), num(2.0)));
    assert!(game.level3d().water((20, 0)).is_none());
    Ok(())
}
```

## When something goes wrong

`trace_input` in [`thrum mcp`](why.md) lists each lake with its brim and each river with its level, slope and speed at the
points you gave.

| What you see | Why, and what to do |
|---|---|
| `T0201` for `Weather` | A rule asks for the weather in a scene that has none. Add `scene.weather(Weather::fair())` to the scene. |
| The first start takes some seconds longer than the next | The computer is compiling shaders, with clouds or without. It keeps them, so the next start takes a second or two. |
| A new turn starts at every tick and never arrives | The rule asks for a different weather each tick, such as one with a new `.wind`. Ask for one weather, and use `set_wind` for the wind. |
| [`T0620`](errors.md) | The lake has no hollow to fill, or would run over. The message gives the highest `.height` that holds. Use it, or `.dug`. A dug one is refused when it is no deeper than the 0.3 m its water stands under the ground. |
| [`T0621`](errors.md) | The river is under four cells wide, falls more than 1 m in 8, would cut over 6 m into a hill, or goes on past other water that it meets. The message names the place: move that point, widen the river, use smaller cells or pour a second river. |
| [`T0622`](errors.md) | There is no `Terrain`, it has over 1,024 cells a side, or a rule pours and then loads. The message says which. |
| Water was removed and the ground still shows it | Keep the `LevelPiece` that `pour` returned, and give that one to `remove`. |
| The storm is over at once | Another rule still says `turn_to(Weather::fair(), ..)`. One rule should choose the weather. |

[Save progress and replays](saves.md)
