# Set the weather outdoors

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

Drawing the weather takes the SDK's `outdoors` [feature](manifest.md). The 3D templates turn it on. In a
game made another way, the `play` line of `Cargo.toml` reads
`play = ["thrum/play", "thrum/ui", "thrum/sound", "thrum/outdoors"]`, and the next run builds the engine
once more. Rules and tests need no feature.

## Choose the weather

| Weather | Cloud | Wind | Rain |
|---|---|---|---|
| `Weather::clear()` | none | 2 | none |
| `Weather::fair()` | scattered heaps | 4 | none |
| `Weather::cloudy()` | broken banks with blue between them | 6 | none |
| `Weather::overcast()` | a closed grey deck | 5 | none |
| `Weather::rainy()` | a closed deck, darker and rougher | 8 | 6 mm an hour |
| `Weather::storm()` | a low dark deck, torn into lobes | 16 | 30 mm an hour |

Each is a value to start from. `.wind(vec3(8, 0, 0))` is the way the air moves and how fast.
`.rain(mm_an_hour)` and `.cover(share)`, from 0 to 1, set the rest. The winds in the table blow toward
`+x`. The picture does not show falling rain yet: `rain_now` and `wetness_now` are for your rules.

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
| How wet open ground is, 0 to 1 | `weather.wetness_now()` |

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

## When something goes wrong

| What you see | Why, and what to do |
|---|---|
| `T0201` for `Weather` | A rule asks for the weather in a scene that has none. Add `scene.weather(Weather::fair())` to the scene. |
| `T0623` when the game starts | The game is built without the part of the SDK that draws weather. Add `"thrum/outdoors"` to the `play` line of `Cargo.toml`. |
| The first start takes some seconds longer than the next | The computer is compiling shaders, with clouds or without. It keeps them, so the next start takes a second or two. |
| A new turn starts at every tick and never arrives | The rule asks for a different weather each tick, such as one with a new `.wind`. Ask for one weather, and use `set_wind` for the wind. |
| The storm is over at once | Another rule still says `turn_to(Weather::fair(), ..)`. One rule should choose the weather. |

[Save progress and replays](saves.md)
