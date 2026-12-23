# Give a game sound

Sound is on by default. A game plays its sounds on the Mac, in Chrome and on the iPhone simulator, and
a test hears what it played without a device. Put recordings under `assets/` and the tool cooks them
with the rest of the game's art.

## Add sounds and music

Save a `.wav` or an `.ogg` anywhere under `assets/`. `thrum run` or `thrum shot frame.png` cooks it and writes a
constant into `src/art.rs`, so `assets/sounds/hit.wav` becomes `art::sounds::HIT`. `thrum check` only
checks that `src/art.rs` is current, and refuses with T0612 until one of them has run.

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
`HEARD_WITHIN`, 32 world units.

A sound played many times at once can be held to a number of voices. A play asked for while that many
are sounding is dropped, and one asked for after a voice ends plays.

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

**This places a sound in 2D scenes only**, by the entity's `Transform2d`. On an entity with a `Transform3d`
a `Sound` is heard at its full volume from anywhere, and `radius` does nothing.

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

The volumes are a local setting, `Mix`, kept on this machine across a restart and never part of the world.
It has `master`, `music` and `effects`, from 0 to 1, and starts at 1, 0.8 and 1. It is on the tools page's
settings panel. An options menu sets it through `Screen<Mix>`, and the change is heard in the same picture.

```rust
use thrum::prelude::*;

fn options(mut ui: Ui<'_>, mut mix: Screen<'_, Mix>) {
    ui.modal("Options", |ui| {
        if ui.button("Quieter music").clicked() {
            mix.music = (mix.music - 0.1).max(0.0);
        }
        if ui.button("Louder music").clicked() {
            mix.music = (mix.music + 0.1).min(1.0);
        }
    });
}
```

A rule can't take `Screen<Mix>`: the compiler refuses it, since the mix belongs to one screen.

## Hear sound in a test

A test needs no device. After a picture, the test screen reports what it said:

- `screen.sounds()` lists each `PlayedSound` the pictures started since the last read, in order, with
  its `sound`, its place `at` (`None` for a sound heard as it is), `radius`, `volume`, `pitch` and
  `limit`.
- `screen.sounding()` lists each `SoundingEntity`: the `entity`, its `sound`, where it is heard `at`,
  the `volume` and `pitch` this screen hears after `Shown<Sound>`, and whether a pause `held` it.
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

A game built without the `sound` feature keeps these types and plays nothing, and links no sound code.

[Ship a game and host its matches](ship.md)
