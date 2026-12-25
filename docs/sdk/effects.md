# Add effects

An effect shows what happened: a spark where a shot landed, a sprite flashing white when it is hit, a
tint over the whole scene. Effects belong to the screen, not the world. A rule says what happened with
an event, and a frame function draws the effect, so an effect never changes play and two screens of one
match may each draw their own.

The bursts, sprites and shapes of this chapter are drawn in 2D with `Draw2d`. For smoke, sparks and flashes in 3D, read
[Make a 3D game feel good](feel.md#show-a-burst-a-stream-and-a-flash-of-light). Screen effects and shaders serve both.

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

An `EffectAsset` names the effect, so the tools and traces can tell one burst from another. Without an
effect file of that name, a burst draws as a single small mark in the colour you give it. To play
many moving particles with gravity, drag, size and colour curves, save an `.effect.ron` file as
[Play particle effects from files](#play-particle-effects-from-files) shows.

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
for `&Transform2d`, which a frame function's query refuses. `cut` is true in the first picture after a jump, such as a teleport, when the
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

## Turn, squash, mirror and fade a sprite

`ShownSprite` has one call for each: `turn` adds a counterclockwise turn in radians about the
sprite's pivot, `scale_xy` stretches its width and height apart, `flip_y` mirrors it top to bottom
beside `flip_x`, and `alpha` multiplies its opacity by a number from 0 to 1. Like `tint`, they hold
for the current picture, and a moving sprite still glides between ticks while it is dressed. A colour
made with `Color::rgba` carries its own alpha, which a rule can set on the entity's `Sprite`.

```rust
use thrum::prelude::*;

#[derive(Component)]
pub struct Crate {
    pub landing: bool,
    pub fading: bool,
}

fn wobble(crates: Query<'_, (Entity, &Crate)>, mut shown: Shown<'_, Sprite>) {
    for (entity, item) in &crates {
        let mut sprite = shown.of(entity);
        sprite.turn(0.1);
        if item.landing {
            sprite.scale_xy(1.2, 0.8);
        }
        if item.fading {
            sprite.alpha(0.5);
        }
    }
}
```

## Draw a sprite that is no entity

`Draw2d::sprite` draws a frame of the game's sheets at a world place for one picture and returns a
`SpriteDraw`, whose calls set its `turn`, `scale` or `scale_xy`, `flip_x` and `flip_y`, `tint`,
`alpha` and `layer`. `lasting` keeps it for a stretch of screen time instead. It is drawn among the
world's sprites: a lower layer goes under the bodies and a higher one over them. To follow a thing,
draw it at the thing's `Pose2d`, and it stays on the thing between ticks.

```rust
use thrum::prelude::*;

const RING: SpriteAsset = SpriteAsset::new("marks/ring");
const SCORCH: SpriteAsset = SpriteAsset::new("marks/scorch");

#[derive(Component)]
pub struct Selected;

#[derive(Event)]
pub struct Blast {
    pub at: Vec2,
}

fn marks(
    selected: Query<'_, &Pose2d, With<Selected>>,
    blasts: Events<'_, Blast>,
    mut draw: Draw2d<'_>,
) {
    for pose in &selected {
        let [x, y] = pose.position;
        let _ = draw.sprite(RING, vec2(x, y)).layer(-1).alpha(0.8);
    }
    for blast in blasts.read() {
        draw.sprite(SCORCH, blast.at).layer(-2).lasting(seconds(2.0));
    }
}
```

A scene draws at least as many of these sprites in a picture as it holds entities. A draw past that is
dropped, and the screen's diagnostics name it.

## Draw rectangles, lines, discs and rings

`Draw2d` also draws simple shapes for one picture with one call each: `rect` for a filled rectangle,
`line` for a straight segment with square ends, `polyline` for a path through several points with no
gap at a corner, `circle` for a filled disc, `ring` for a circle's outline, and `shape` for a
`Shape2d`. Every shape is drawn as frame rows of the scene's one sprite draw, sorted among the
sprites of its layer.

`rect`, `circle` and `shape` return a `ShapeDraw`; `line` and `polyline` return a `LineDraw`; and
`ring` returns a `RingDraw`. All three set `color` (including opacity), `layer`, `sort`, `unlit`,
`glow` and `lasting`. `LineDraw` and `RingDraw` also set `width` in world units — without it, a line,
polyline or ring is one output pixel wide at any zoom. `LineDraw` also sets `dashed(on, off)` in
world units, drawing one row for each dash in view. A shape counts against the scene's frame-row
limit and is dropped whole if it does not fit, or if a point, width or radius is not finite.

```rust
use thrum::prelude::*;

#[derive(Component)]
pub struct Hero;

fn guides(
    hero: Query<'_, &Pose2d, With<Hero>>,
    camera: Screen<'_, Camera2d>,
    mut draw: Draw2d<'_>,
) {
    let [cx, cy] = camera.centre();
    let _ = draw
        .rect(Rect::centered(vec2(cx, cy), 16, 9))
        .color(Color::rgba(0.2, 0.4, 0.8, 0.5))
        .layer(-1);
    if let Some(pose) = hero.iter().next() {
        let [x, y] = pose.position;
        let at = vec2(x, y);
        let _ = draw
            .ring(at, 0.8)
            .width(0.08)
            .color(Color::rgb(0.4, 0.9, 1.0))
            .layer(2);
        let path = [at, at + vec2(2, 0.5), at + vec2(4, 0)];
        let _ = draw
            .polyline(&path)
            .width(0.1)
            .dashed(0.5, 0.35)
            .color(Color::WHITE)
            .layer(2);
    }
}
```

Use `draw.line`, `draw.circle` and `draw.shape` the same way:

```rust
use thrum::prelude::*;

fn markers(mut draw: Draw2d<'_>) {
    let _ = draw.line(vec2(-2, 0), vec2(2, 0)).color(Color::WHITE).sort(1.0);
    let _ = draw.circle(vec2(0, 1), 0.5).color(Color::rgb(1.0, 0.6, 0.2)).unlit().glow(0.5);
    draw.shape(Shape2d::triangle(1), vec2(2, 1)).lasting(seconds(0.4));
}
```

A test screen lists the shapes drawn in the last picture through `drawn_shapes`, returning a
`DrawnShape` for each with its `kind` (`DrawnShapeKind`), `at`, `size`, `color`, `width`, `dashed`,
`layer`, `sort`, `unlit`, `glow` and `rows`:

```rust
use thrum::{DrawnShape, DrawnShapeKind, prelude::*};

fn overlay(mut draw: Draw2d<'_>) {
    let _ = draw.rect(Rect::centered(Vec2::ZERO, 16, 9)).color(Color::rgba(0.2, 0.4, 0.8, 0.5));
    let _ = draw.ring(Vec2::ZERO, 0.8).width(0.08);
    let _ = draw.line(Vec2::ZERO, vec2(4, 0)).dashed(0.5, 0.35);
}

#[test]
fn guides_draw_each_shape() -> Result {
    let mut game = Game::new("Guides")
        .scene(|scene: &mut Scene| {
            scene.camera(Camera2d::exactly(16.0, 9.0));
            scene.each_frame(overlay);
        })
        .test()?;
    game.screen().picture(true)?;
    let shapes: Vec<DrawnShape> = game.screen().drawn_shapes();
    assert_eq!(shapes.len(), 3);
    assert!(matches!(shapes[0].kind, DrawnShapeKind::Rect));
    assert_eq!(shapes[0].rows, 1);
    assert!(matches!(shapes[1].kind, DrawnShapeKind::Ring));
    assert!(matches!(shapes[2].kind, DrawnShapeKind::Line { .. }));
    Ok(())
}
```

## Play particle effects from files

In a 3D scene the file says `Effect3d` and `Draw3d` plays it
([make a 3D game feel good](feel.md#show-a-burst-a-stream-and-a-flash-of-light)). This is the 2D kind.

A particle effect is a data file under `assets/effects/<name>.effect.ron`, named in `src/art.rs` as an
`EffectAsset`. For example, `assets/effects/dust.effect.ron` becomes `art::effects::DUST`.

```ron
Effect(
    count: 16,
    from: Circle(0.15),
    life: (0.25, 0.45),
    speed: (1.5, 4.0),
    direction: (0.0, 6.2831855),
    gravity: (0.0, -9.8),
    drag: 2.0,
    size: [(0.0, 0.22), (1.0, 0.0)],
    color: [
        (0.0, (1.0, 0.9, 0.5, 1.0)),
        (1.0, (1.0, 0.4, 0.1, 0.0)),
    ],
    glow: 0.4,
    unlit: true,
    layer: 2,
)
```

An effect file may name `sprite` (`Frame("sheet/frame")`, `Frames(["sheet/a", "sheet/b"])` or
`Clip("sheet/clip")`) — without it, each particle draws as the SDK's soft dot. `from` chooses where
particles are born about the given place (`Point`, `Circle(radius)`, `Rect(width, height)` or
`Line((x0, y0), (x1, y1))`). `life`, `speed`, `direction`, `spread` and `spin` are ranges `(min, max)`
or single numbers; `gravity` and `drag` shape the closed-form path; `size` and `color` are keys over
a life of `0.0` to `1.0` eased between; `glow`, `unlit` and `layer` work as on a drawn sprite; and
`follows: true` keeps particles attached to the emitter's moving place. Saving a change to an effect
file while the game runs updates the effect in the next picture.

Play an effect two ways from a frame function:

- `draw.burst(effect, at)` throws its `count` particles once and returns a `BurstDraw` with `color`,
  `scale`, `direction`, `rate`, `unlit` and `lasting`.
- `draw.emit(effect, at)` plays a continuous stream at its `rate` per second while the frame function
  keeps asking for it each picture, returning an `EmitDraw` with `color`, `scale`, `direction`,
  `rate` and `key` (to keep separate streams from the same call site). When it is no longer asked,
  births stop and live particles finish their lives. The first particle is born one interval of the
  `rate` after the first ask, and a skipped picture starts that interval again, so ask in every
  picture. A stream left unasked for longer than its particles live starts afresh. Asking one stream
  twice in a picture plays the first ask only, and the screen's diagnostics name the line: give each
  stream its own `key` when one line plays several.

```rust
use thrum::prelude::*;

const DUST: EffectAsset = EffectAsset::new("effects/dust");
const RAIN: EffectAsset = EffectAsset::new("effects/rain");

fn level(scene: &mut Scene) {
    scene.each_frame(landing_dust);
    scene.each_frame(weather);
}

#[derive(Event)]
pub struct Landed {
    pub at: Vec2,
}

fn landing_dust(landed: Events<'_, Landed>, mut draw: Draw2d<'_>) {
    for event in landed.read() {
        // The event gives the middle of a character 1.4 units tall. Dust rises from the feet.
        let feet = event.at - vec2(0, 0.7);
        let _ = draw.burst(DUST, feet).scale(1.0).rate(1.0);
    }
}

fn weather(camera: Screen<'_, Camera2d>, mut draw: Draw2d<'_>) {
    let [cx, cy] = camera.centre();
    let _ = draw
        .emit(RAIN, vec2(cx, cy + 6.0))
        .direction(-1.45)
        .rate(1.0)
        .key(1);
}
```

A game made with `thrum new runner --template platformer` already sends `Landed` when its hero meets
the floor. Save the `count: 16` effect above as `assets/effects/dust.effect.ron`, then copy `DUST` and
`landing_dust` into its `src/screen.rs` and add `scene.each_frame(landing_dust)` to its `level`.

Particles are for show: they belong to this screen alone, no rule reads them, and they never change
the world's digest or a save. Each particle is born once and evaluated from its birth by a closed form
so its path is the same at any frame rate, even across dropped pictures. A scene holds up to 4,096
live particles by default unless `Scene::max_particles` sets another limit; births past that limit are
skipped and counted without removing live particles, and one whose life is over takes no place. A
player can lower the local **Particle amount** setting (from `0.25` to `1.0`) to scale every burst
count and stream rate on their screen; the game does not read it.

In a headless test, `TestScreen::particles` returns a `DrawnParticle` for each live particle (with
`effect`, `at`, `turn`, `size`, `color`, `layer`, `glow`, `unlit`, `age` and `life`), and
`TestScreen::skipped_particles` counts births skipped at the scene's limit:

```rust
use thrum::{DrawnParticle, EmitDraw, prelude::*};

fn tune_stream(draw: EmitDraw<'_>) {
    let _ = draw.color(Color::WHITE).scale(1.0).direction(-1.5).rate(1.0).key(1);
}

#[test]
fn particles_limit_and_test_screen() -> Result {
    let mut game = Game::new("Effects")
        .scene(|scene: &mut Scene| {
            scene.max_particles(100);
        })
        .test()?;
    game.screen().picture(true)?;
    let live: Vec<DrawnParticle> = game.screen().particles();
    assert!(live.is_empty());
    assert_eq!(game.screen().skipped_particles(), 0);
    let _ = tune_stream;
    Ok(())
}
```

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
the pixel. Return a premultiplied colour. The engine gives the shader everything else it reads, below: a file
that declares its own bindings is refused.

Run `thrum run` to generate the catalog, then `thrum check` to verify it. The check leaves
`src/art.rs` unchanged. The catalog gives the shader a `ShaderAsset`. For example,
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

## Pulse a shader with the time

Every shader can read two clocks with no declaration of its own. `thrum.time` is this screen's
seconds, which run on through a pause, so a glow keeps pulsing on a pause menu. `thrum.scene_time` is
the scene's seconds at the picture's moment, which stand still in a pause, so a pulse that belongs to
the game freezes with it. They are the two clocks a frame function reads, `Frame::seconds` and
`Frame::in_scene`.

```wgsl
fn shade_sprite(sample: SpriteSample) -> vec4<f32> {
    let pulse = 0.75 + 0.25 * sin(thrum.scene_time * 6.0);
    return vec4<f32>(sample.color.rgb * pulse, sample.color.a);
}
```

## Give a shader numbers from the game

A shader can read numbers the game sets, such as how hurt the player is or how far the dusk has
come. Declare one struct named `Inputs` in the file, with up to sixteen fields, each an `f32`, a
`vec2<f32>`, a `vec3<f32>` or a `vec4<f32>`, and read a field as `inputs.<name>`. The engine binds the
struct, so the file declares no binding of its own.

```wgsl
struct Inputs {
    hurt: f32,
    dusk: vec3<f32>,
}

fn shade_sprite(sample: SpriteSample) -> vec4<f32> {
    let red = vec3<f32>(1.0, 0.3, 0.3);
    let rgb = mix(sample.color.rgb * inputs.dusk, red * sample.color.a, inputs.hurt * 0.5);
    return vec4<f32>(rgb, sample.color.a);
}
```

After changing `Inputs`, run `thrum run` again. It writes a typed constant for each field into `src/art.rs`, in a module
named after the shader: `assets/effects/night.wgsl` gives `art::effects::night::HURT`, a
`ShaderInput<f32>`, and `art::effects::night::DUSK`, a `ShaderInput<[f32; 3]>`. The Rust type of each
field is its `ShaderValue`: `f32`, or `[f32; N]` for a `vecN<f32>`. A frame function sets
a value through `Screen<ShaderInputs>`. A misspelt field, or a value of the wrong type, is a compile
error in the game rather than a silent zero.

```rust
use thrum::prelude::*;

mod art;
use art::effects::{NIGHT, night::{HURT, DUSK}};

#[derive(Resource, Default)]
pub struct Health(pub u32);

fn forest(scene: &mut Scene) {
    scene.shader(NIGHT);
    scene.each_frame(shade);
}

fn shade(health: Res<'_, Health>, frame: Frame, mut inputs: Screen<'_, ShaderInputs>) {
    let hurt = if health.0 < 3 { 1.0 } else { 0.0 };
    inputs.set(HURT, hurt);
    let dusk = (frame.in_scene() / 120.0).min(1.0);
    inputs.set(DUSK, [1.0 - 0.4 * dusk, 1.0 - 0.3 * dusk, 1.0]);
}
```

A value is this screen's, never the world's: no rule reads it and a save does not hold it. It stays
until a frame function sets it again or the scene is entered again, and a field never set reads zero.
The values a picture's frame functions leave are the values that picture is drawn with. Setting one
compiles and creates nothing, so set it in every picture if you like. When you save the shader with
a field added or taken away while the game runs, every field that kept its name and type keeps its
value.

A test screen reads a value as the last picture used it, with `shader_input`, and the two clocks
with `shader_clocks`:

```rust
use thrum::prelude::*;

mod art;
use art::effects::night::HURT;

fn flash(mut inputs: Screen<'_, ShaderInputs>) {
    inputs.set(HURT, 1.0);
}

#[test]
fn a_hurt_player_is_shaded_red() -> Result {
    let mut game = Game::new("Forest")
        .scene(|scene: &mut Scene| scene.each_frame(flash))
        .test()?;
    game.screen().picture(true)?;
    assert_eq!(game.screen().shader_input(HURT), 1.0);
    let [_time, scene_time] = game.screen().shader_clocks();
    assert!(scene_time >= 0.0);
    Ok(())
}
```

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

[Light a 2D scene at night](lights.md)
