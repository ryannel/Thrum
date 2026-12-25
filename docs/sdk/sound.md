# Give a game sound

Sound is on by default. A game plays its sounds on the Mac, in Chrome and on the iPhone simulator, and
a test hears what it played without a device. Put recordings under `assets/` and the tool cooks them
with the rest of the game's art.

## Add sounds and music

Save a `.wav` or an `.ogg` anywhere under `assets/`. `thrum check --cook` cooks it and writes a constant into
`src/art.rs`, so `assets/sounds/hit.wav` becomes `art::sounds::HIT`. `thrum run` and `thrum shot frame.png` do so
too. Without `--cook`, `thrum check` only checks that `src/art.rs` is current, and refuses with T0612.

Music is streamed, and it may have up to four layers that play in step. Put the layers' recordings in one
folder and a small file beside them that names them in order:

```text
assets/music/calm.wav
assets/music/hunt.wav
assets/music/boss.wav
assets/music/night.music.ron
```

```ron
Music(loop_from: 8.0, layers: ["calm.wav", "hunt.wav", "boss.wav"])
```

`loop_from` is the second the track loops back to when it ends, and `loop_from: 0.0` loops the whole
track. Leave it out for a track that plays through once and is then silent, such as a sting at the end
of a level. A track of one recording leaves out `layers` and names the recording after itself:
`assets/music/dusk.music.ron` plays `assets/music/dusk.wav`. The catalog gets `art::music::NIGHT`, and
one constant for each layer, `art::music::night::CALM`, `art::music::night::HUNT` and
`art::music::night::BOSS`, numbered in the file's order.

A layer that names a recording that is not there fails `thrum check` with the name it meant. Saving a new
recording while the game runs changes what plays next: the next hit plays the new hit, and the music changes
in place. A change to a track's list of layers changes the game's constants, so `thrum run` rebuilds the game
and starts it again, and the old game keeps its old music until then.

The examples in this chapter spell out what `src/art.rs` would hold, so each one stands alone.

## Play a sound when something happens

A rule says what happened with an event, and a frame function plays its sound. A frame function runs for
this screen only, so a sound is never played twice for one event, even when a match confirms what this
machine predicted.

```rust
use thrum::prelude::*;

const HIT: SoundAsset = SoundAsset::new("sounds/hit");
const CLICK: SoundAsset = SoundAsset::new("sounds/click");

#[derive(Event)]
struct Hit {
    at: Vec2,
}

fn arena(scene: &mut Scene) {
    scene.each_frame(hits);
}

fn hits(hits: Events<'_, Hit>, mut audio: Audio<'_>) {
    for hit in hits.read() {
        // Placed sounds fall off with distance from the camera and pan to their side.
        audio.play(HIT).at(hit.at).radius(20.0).pitch_between(0.9, 1.1);
    }
}

fn menu_click(mut audio: Audio<'_>) {
    // A sound with no place is heard as it is.
    audio.play(CLICK).volume(0.6);
}
```

`audio.play` returns a `PlaySound`, and each of its methods refines the play already said: `at` places
it, `radius` says how far it carries, `volume` and `pitch` set it, and `pitch_between` picks a pitch
between two values on this screen so repeated hits differ. A placed sound with no `radius` carries
`HEARD_WITHIN`, 32 world units. `radius(f32::INFINITY)` carries everywhere at full volume and still comes from
its side.

A footstep or a shot sounds false when the same recording repeats. `audio.play_any(&TAKES)` picks one of several
recordings, and never the same one twice running.

A sound played many times at once can be held to a number of voices. A play asked for while that many
are sounding is dropped, and one asked for after a voice ends plays. `limit(0)` turns a sound off.

```rust
use thrum::prelude::*;

const SPARK: SoundAsset = SoundAsset::new("sounds/spark");

fn sparks(mut audio: Audio<'_>) {
    for x in [-3, 0, 3] {
        audio.play(SPARK).at(vec2(x, 0)).limit(4);
    }
}
```

## Give a thing its own sound

A `Sound` on an entity loops while the entity exists and is enabled, and follows it as it moves. It waits
while the game is paused. `Shown<Sound>` turns one entity's sound up, down or off on this screen. Say it
each frame, as the engine's speed does here. `of(entity)` returns a `ShownSound`, whose `volume`,
`pitch` and `off` take the place of the sound's own for this picture.

```rust
use thrum::prelude::*;

const ENGINE: SoundAsset = SoundAsset::new("sounds/engine");

#[derive(Component)]
struct Car {
    speed: Num,
}

fn car() -> impl Spawn {
    (Transform2d::at(0, 0), Car { speed: num(0.0) }, Sound::looping(ENGINE).radius(14.0))
}

fn engines(cars: Query<'_, (Entity, &Car)>, mut shown: Shown<'_, Sound>) {
    for (entity, car) in &cars {
        let speed = car.speed.to_i32() as f32;
        shown.of(entity).volume(0.3 + speed * 0.05).pitch(0.8 + speed * 0.04);
    }
}
```

## Hear a 3D scene

```rust
use thrum::prelude::*;

const SHOT: SoundAsset = SoundAsset::new("sounds/shot");
const STEPS: [SoundAsset; 2] = [SoundAsset::new("sounds/step_1"), SoundAsset::new("sounds/step_2")];
const ROCK: Layer = Layer::new("rock");

#[derive(Event)]
struct Step {
    at: Vec3,
}

#[derive(Event)]
struct Bang {
    at: Vec3,
}

#[derive(Component)]
struct Engine {
    covered: bool,
}

fn quarry(scene: &mut Scene) {
    scene.acoustics(Acoustics::valley().walls(ROCK));
    scene.each_frame(noises);
}

fn noises(
    steps: Events<'_, Step>,
    bangs: Events<'_, Bang>,
    engines: Query<'_, (Entity, &Engine)>,
    mut shown: Shown<'_, Sound>,
    mut audio: Audio<'_>,
) {
    for step in steps.read() {
        audio.play_any(&STEPS).at(step.at).radius(15.0).pitch_between(0.95, 1.05);
    }
    // A shot across the valley arrives late, and the slopes answer it.
    for bang in bangs.read() {
        audio.play(SHOT).at(bang.at).radius(900.0).travels();
    }
    // Each engine has a `Sound`, and sometimes a hood over it.
    for (entity, engine) in &engines {
        shown.of(entity).muffled(if engine.covered { 0.7 } else { 0.0 });
    }
}
```

In a 3D scene `at` takes a `Vec3`, three numbers for a place only this screen knows, or a
`Spot3d::on(gun, MUZZLE)` for a point of a model, and a `Sound` on an entity follows its `Transform3d`.
The camera hears, wherever it is, and a shake or a kick does not move what is heard. Without a word from
you a sound falls off with distance, comes from its side, loses treble as it gets farther away, and is
muffled while the level stands in between. The 48 loudest loops within reach sound at once, where a 2D
scene has 16.

- Every layer of the level muffles. `.walls(ROCK)` names the ones that do, so glass and hedges let sound through.
  A shut [door](doors.md) takes 0.7 of what sounds behind it, and less as it opens.
- `.muffled(0.7)`, on a play or a `Shown<Sound>`, takes the place of what the level says; 0 is clear. Use it for a
  crate or anything else that is an entity, which the level does not know.
- `.travels()` makes a sound arrive late, as thunder does: 343 metres take a second. At most 128 wait at once, and
  they go with the scene. One played at more than twice its radius is out of range at once.
- A scene that does not say `scene.acoustics` is open, with every layer a wall and no echo. `Screen<Acoustics>` changes
  it while a scene that says it runs.

## Give a place its echo

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Ground {
    indoors: bool,
}

fn farm(scene: &mut Scene) {
    scene.acoustics(Acoustics::valley().size(150));
    scene.each_frame(indoors);
}

fn indoors(ground: Res<Ground>, mut place: Screen<Acoustics>) {
    *place = if ground.indoors { Acoustics::room() } else { Acoustics::valley().size(150) };
}
```

| Place | What comes back |
|---|---|
| `Acoustics::open()` | Nothing |
| `Acoustics::room()` | A furnished room of six metres: short and close, half a second |
| `Acoustics::hall()` | A hall or a church, two seconds |
| `Acoustics::cave()` | Loud, dull and long, three and a half seconds |
| `Acoustics::valley()` | The first slope after 0.7 seconds, then the others from their own sides, each duller |

- `.echo(0.5)` makes it half as loud, and `.echo(0.0)` silences it.
- `.size(150)` is how many metres off the nearest wall or slope is, up to 170. The first echo comes when a sound has
  gone there and back, 343 metres in a second, and a larger place rings for longer.
- Every sound with a place echoes, loops too. One without a place, such as a menu's click, stays dry. A far shot is
  mostly echo, as it is outdoors.
- A change takes half a second, so walking through a door needs no care.
- The place is yours to say. The engine does not measure the level.

## Make the music follow the fight

The music is this screen's: a frame function says the track and each layer's volume, every frame. A change
of track cross-fades over `fade` seconds, and saying the same track again does nothing. Every layer starts
at full volume, and a layer's change of volume takes the same fade.

```rust
use thrum::prelude::*;

const NIGHT: MusicAsset = MusicAsset::new("music/night", &["calm", "hunt", "boss"]);
const HUNT: MusicLayer = MusicLayer::new("music/night", 1);
const BOSS: MusicLayer = MusicLayer::new("music/night", 2);

#[derive(Resource, Default)]
struct Fight {
    enemies: u32,
    boss: bool,
}

fn score(fight: Res<'_, Fight>, mut music: Screen<'_, Music>) {
    music.track = NIGHT;
    music.fade = 1.5;
    music.layer(HUNT, if fight.enemies > 0 { 1.0 } else { 0.0 });
    music.layer(BOSS, if fight.boss { 1.0 } else { 0.0 });
}
```

Say `music.track = MusicAsset::SILENCE` to fade the music out.

## Let the player set the volume

The volumes are an option of the player's, `Mix`, kept on this machine across a restart and never part of the
world. It has `master`, `music` and `effects`, from 0 to 1, and starts at 1, 0.8 and 1.
[The options menu](interface.md#give-the-game-its-options-menu) has a page for it, and it is on the tools page.
A menu of your own draws the page with `options.sound(ui)` or sets a volume through `Screen<Mix>`. A change is
heard in the same picture.

```rust
use thrum::prelude::*;

fn quiet(mut ui: Ui<'_>, mut mix: Screen<'_, Mix>) {
    ui.modal("Radio", |ui| {
        ui.slider("Music", &mut mix.music, 0.0..=1.0).step(0.1);
        if ui.button("Silence").clicked() {
            mix.master = 0.0;
        }
    });
}
```

A rule can't take `Screen<Mix>`: the compiler refuses it, since the mix belongs to one screen.

## Find out why a sound was not heard

The first time a sound does not play for one of these reasons, the game says so in its output, or in the page's
console in a browser, once for each sound and reason:

| Reason | What to do |
|---|---|
| `NotLoaded` | The game had only just started, or the store has no such recording. A loop and the music start as soon as theirs is there, and say so when they have waited two seconds. |
| `TooMany` | The play is past its `limit`, or 48 louder sounds are playing. Play fewer, or give the sound a smaller radius. |
| `OutOfRange` | The camera is outside its radius. Usually that is what you want. |
| `NoDevice` | No device plays the mix: the Mac has none, the app is hidden, or a browser's page has not had its first press. |

`thrum mcp`'s `status` tool counts them under `sound`, with the output's state (`muted` in a run without a window,
which mixes for nobody), the music, and how many loops would be
heard if each had a voice and how many have one. A test reads them with `screen.unheard()`:

```rust
use thrum::prelude::*;

const HORN: SoundAsset = SoundAsset::new("sounds/horn");

#[test]
fn a_ship_900_metres_off_is_out_of_earshot() -> Result {
    let mut game = Game::new("Sea")
        .scene(|scene: &mut Scene| {
            scene.each_frame(|mut audio: Audio<'_>| {
                audio.play(HORN).at(vec2(900, 0));
            });
        })
        .test()?;
    game.screen().advance(seconds(0.1))?;
    assert_eq!(game.screen().unheard()[0].why, Unheard::OutOfRange);
    Ok(())
}
```

## Hear sound in a test

A test needs no device. After a picture, the test screen reports what it said:

- `screen.sounds()` lists each `PlayedSound` the pictures started since the last read, in order, with
  its `sound`, its place `at` or, in a 3D scene, `at3d` (both `None` for a sound heard as it is), `radius`,
  `volume`, `pitch`, `limit`, and `muffle` for what a wall takes.
- `screen.unheard()` lists each `UnheardSound` since the last read: a play that was not heard, with its `sound` and
  `why`. A test has no recordings, so it knows of a play that was out of range, past a limit of
  zero or on an entity with no place.
- `screen.sounding()` lists each `SoundingEntity`: the `entity`, its `sound`, where it is heard `at` or `at3d`,
  the `volume`, `pitch` and `muffle` this screen hears after `Shown<Sound>`, and whether a pause `held` it.
- `screen.music()` returns the `PlayingMusic`: the `track` said and each layer's volume in `layers`.

```rust
use thrum::prelude::*;
use thrum::{HEARD_WITHIN, PlayedSound, PlayingMusic, SoundingEntity};

const HIT: SoundAsset = SoundAsset::new("sounds/hit");
const HUM: SoundAsset = SoundAsset::new("sounds/hum");
const NIGHT: MusicAsset = MusicAsset::new("music/night", &["calm", "boss"]);
const BOSS: MusicLayer = MusicLayer::new("music/night", 1);

#[derive(Event)]
struct Hit;

fn hit_once(mut hits: Emit<'_, Hit>, tick: Tick) {
    if tick.number() == Tick::test(2).number() {
        hits.send(Hit);
    }
}

fn hits(hits: Events<'_, Hit>, mut audio: Audio<'_>) {
    for _ in hits.read() {
        audio.play(HIT).at(vec2(4, 0));
    }
}

fn score(mut music: Screen<'_, Music>) {
    music.track = NIGHT;
    music.layer(BOSS, 0.0);
}

#[test]
fn heard_once() -> Result {
    let mut game = Game::new("Hit")
        .scene(|scene: &mut Scene| {
            scene.rules(hit_once);
            scene.each_frame(hits);
            scene.each_frame(score);
        })
        .test()?;
    let lamp = game.spawn((Transform2d::at(0, 0), Sound::looping(HUM)))?;
    game.step_ticks(3)?;
    let mut screen = game.screen();
    screen.advance(seconds(0.02))?;

    let played: Vec<PlayedSound> = screen.sounds();
    assert_eq!(played.len(), 1);
    assert_eq!(played[0].sound, HIT);
    assert_eq!(played[0].at, Some(vec2(4, 0)));
    assert_eq!(played[0].radius, HEARD_WITHIN);

    let sounding: Vec<SoundingEntity> = screen.sounding();
    assert!(sounding.iter().any(|sound| sound.entity == lamp && sound.sound == HUM));

    let music: PlayingMusic = screen.music();
    assert_eq!(music.track, NIGHT);
    assert_eq!(music.layers, [1.0, 0.0]);
    Ok(())
}
```

Notice that the sound is read after `advance`: a rule's event is heard only once a picture's frame
function plays it.

[Ship a game and host its matches](ship.md)
