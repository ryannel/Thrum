# Add effects

An effect shows what happened: a spark where a shot landed, a sprite flashing white when it is hit, a
tint over the whole scene. Effects belong to the screen, not the world. A rule says what happened with
an event, and a frame function draws the effect, so an effect never changes play and two screens of one
match may each draw their own.

## Show a burst where something happened

`Draw2d` draws short-lived marks in the 2D world from a frame function. `burst` starts one at a place
and returns a `BurstDraw`, which sets its `color` and how long it is `lasting`. A burst lasts a quarter
of a second unless you say otherwise.

```rust
use thrum::prelude::*;

const SPARK: EffectAsset = EffectAsset::new("spark");

#[derive(Event)]
pub struct Hit {
    pub at: Vec2,
}

fn arena(scene: &mut Scene) {
    scene.each_frame(sparks);
}

fn sparks(hits: Events<'_, Hit>, mut draw: Draw2d<'_>) {
    for hit in hits.read() {
        draw.burst(SPARK, hit.at)
            .color(Color::rgb(1.0, 0.8, 0.4))
            .lasting(seconds(0.4));
    }
}
```

An `EffectAsset` names the effect, so the tools and traces can tell one burst from another. Today every
burst draws as the same small mark in the colour you give it; choose the colour and the time to tell
effects apart.

## Flash a sprite when it is hit

`Shown<Sprite>` dresses the sprites this screen draws. `of(entity)` returns a `ShownSprite` for one
entity. `flash` lights it white for a stretch of screen time. `tint`, `scale`, `offset`, `flip_x` and
`hide` change only the current picture, so say them every frame for as long as they should hold.

```rust
use thrum::prelude::*;

#[derive(Component)]
pub struct Hero {
    pub facing_left: bool,
    pub shielded: bool,
}

#[derive(Event)]
pub struct Hurt {
    pub who: Entity,
}

fn arena(scene: &mut Scene) {
    scene.each_frame(dress);
}

fn dress(heroes: Query<'_, (Entity, &Hero)>, hurt: Events<'_, Hurt>, mut shown: Shown<'_, Sprite>) {
    for hurt in hurt.read() {
        shown.of(hurt.who).flash(seconds(0.15));
    }
    for (entity, hero) in &heroes {
        let mut sprite = shown.of(entity);
        sprite.flip_x(hero.facing_left);
        if hero.shielded {
            sprite.tint(Color::rgb(0.6, 0.8, 1.0));
            sprite.scale(1.1);
        }
    }
}
```

Notice that the flash outlives the picture that started it, while the tint and the scale must be said
again in the next picture.

## Play an animation on one screen

A sprite's own clip, set with `Sprite::looping`, is part of the world and runs on the tick clock. A
clip that only dresses the look belongs on the screen: `ShownSprite::play` starts a `ClipAsset` on the
screen's clock, and saying the same clip again keeps it playing rather than restarting it.

```rust
use thrum::prelude::*;

const IDLE: ClipAsset = ClipAsset::new("hero/idle");
const RUN: ClipAsset = ClipAsset::new("hero/run");

#[derive(Component)]
pub struct Hero {
    pub speed: Num,
}

fn animate(heroes: Query<'_, (Entity, &Hero)>, mut shown: Shown<'_, Sprite>) {
    for (entity, hero) in &heroes {
        shown.of(entity).play(if hero.speed == Num::ZERO { IDLE } else { RUN });
    }
}
```

`thrum run` writes a constant for each clip of a cooked sheet into `src/art.rs`, as
[Add your first sprite](sprites.md) shows; the examples here spell them out.

## Put an effect where a thing is drawn

A frame function sees where things are drawn as `Pose2d`: the place between the last two ticks that
the picture shows, in plain `f32`. Ask for `&Pose2d` in a frame function's query where a rule would ask
for `&Transform2d`. `cut` is true in the first picture after a jump, such as a teleport, when the
picture didn't slide the thing across.

```rust
use thrum::prelude::*;

const DUST: EffectAsset = EffectAsset::new("dust");

#[derive(Component)]
pub struct Runner;

fn dust(runners: Query<'_, &Pose2d, With<Runner>>, mut draw: Draw2d<'_>) {
    for pose in &runners {
        if pose.cut {
            let [x, y] = pose.position;
            draw.burst(DUST, vec2(x, y)).lasting(seconds(0.3));
        }
    }
}
```

`Pose2d` also gives `turn`, the rotation in radians, and `scale`.

## Shade a scene's sprites

A shader changes how every world sprite of a scene is coloured, for a night tint, a palette or a
damage pulse. Save a WGSL file under `assets/`, with one function, `shade_sprite`, that takes a
`SpriteSample` and returns the colour:

```wgsl
fn shade_sprite(sample: SpriteSample) -> vec4<f32> {
    let night = vec3<f32>(0.55, 0.6, 0.9);
    return vec4<f32>(sample.color.rgb * night, sample.color.a);
}
```

`sample.color` is the sprite's colour after its tint and flash, premultiplied by its alpha. The sample
also has `uv`, the place in the sprite's frame from 0 to 1, `tint`, and `world_xy`, the world place of
the pixel. Return a premultiplied colour. The shader takes nothing else: a file that declares its own
bindings is refused.

`thrum check` and `thrum run` check the file and write a `ShaderAsset` for it into `src/art.rs`:
`assets/effects/night.wgsl` becomes `art::effects::NIGHT`. A scene uses it with `Scene::shader`.

```rust
use thrum::prelude::*;

const NIGHT: ShaderAsset = ShaderAsset::new("effects/night");

fn forest(scene: &mut Scene) {
    scene.shader(NIGHT);
}
```

Notice that only world sprites are shaded. The interface keeps its own colours. A shader with a
mistake fails `thrum check` with the line and column of the mistake, and saving a fixed file while the
game runs changes the picture in place.

## Check an effect in a test

A test screen lists the places where a burst is visible. Step the tick that sends the event, then
draw a picture.

```rust
use thrum::prelude::*;

const SPARK: EffectAsset = EffectAsset::new("spark");

#[derive(Event)]
pub struct Hit {
    pub at: Vec2,
}

fn hit(mut hits: Emit<'_, Hit>) {
    hits.send(Hit { at: vec2(2, 1) });
}

fn sparks(hits: Events<'_, Hit>, mut draw: Draw2d<'_>) {
    for hit in hits.read() {
        draw.burst(SPARK, hit.at).lasting(seconds(0.4));
    }
}

#[test]
fn a_hit_sparks() -> Result {
    let mut game = Game::new("Arena")
        .scene(|scene: &mut Scene| {
            scene.rules(hit);
            scene.each_frame(sparks);
        })
        .test()?;
    game.step()?;
    game.screen().advance(seconds(0.02))?;
    assert_eq!(game.screen().bursts(), [vec2(2, 1)]);
    Ok(())
}
```

[Save progress and replays](saves.md)
