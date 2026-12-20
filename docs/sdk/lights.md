# Light a scene at night

A lit scene is dark where no light falls: a night street, a cave, a ship with its power out. The scene
says how dark it is with one line, and each lamp is one component on an entity. A rule owns the lamps,
as it owns the world: it lights them, moves them and puts them out, the same on every screen. A frame
function only dresses what this screen shows, for a flicker, a flash or a light that belongs to no
entity.

## Make a scene night

`Scene::lighting` declares the scene lit, with `Lighting2d::ambient` giving the colour of the light that
falls everywhere. The whole picture, the background included, is darkened to it, so the background
colour is what a pixel shows where nothing else is lit. White leaves every colour as authored, and
`Color::NIGHT` is a deep blue dark.

```rust
use thrum::prelude::*;

fn rooftops(scene: &mut Scene) {
    scene.lighting(Lighting2d::ambient(Color::NIGHT));
}
```

## Put a lamp in the world

`Light2d` is a light on an entity, at the entity's place. `Light2d::point` makes a round light of a
colour that reaches a radius in world units. Its colour is at its brightest in the middle and falls
smoothly to nothing at its radius; `inner` keeps the full colour out to a smaller radius first, and
`strength` multiplies the colour, so a lamp may be brighter than white. A rule spawns a lamp like any
other entity.

```rust
use thrum::prelude::*;

const LAMP: Color = Color::rgb(1.0, 0.8, 0.5);

pub fn lamps(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::at(4, 2), Light2d::point(LAMP, 4).inner(1).strength(1.5)));
}
```

Register it with `scene.on_enter(lamps)`, as [Write your first rule](rules.md) shows. The lamp needs no
sprite; give it one to show the lamp itself.

`Light2d::cone` makes a beam instead, as wide as its angle between its sides. A cone points along its
entity's turn, so a rule turns the entity to aim it.

```rust
use thrum::prelude::*;

pub fn searchlight(mut entities: Entities<'_>) {
    entities.spawn((
        Transform2d::at(0, 6).turned(Angle::degrees(-90)),
        Light2d::cone(Color::WHITE, 12, Angle::degrees(30)),
    ));
}
```

## Give the player a light to carry

A light on the player's character goes where the character goes. Put the `Light2d` in the character's
prefab beside its sprite. Between ticks the light is drawn where the picture shows the character, so
it never trails behind.

```rust
use thrum::prelude::*;

#[derive(Component, Default)]
pub struct Hero;

prefabs! {
    const HERO: Prefab<Hero> = "hero";
}

const BODY: SpriteAsset = SpriteAsset::new("hero/idle");

pub fn prefabs(game: Game) -> Game {
    game.prefab(
        HERO,
        (
            Sprite::new(BODY),
            Light2d::point(Color::rgb(0.7, 0.8, 1.0), 3),
        ),
    )
}
```

## Light, change and put out a lamp

A `Light2d` is world state, kept in saves and the same on every machine. A rule changes it through a
query, and puts it out by removing it.

```rust
use thrum::prelude::*;

#[derive(Component)]
pub struct Fuse {
    pub left: Num,
}

pub fn burn_down(mut lamps: Query<'_, (Entity, &mut Light2d, &mut Fuse)>, mut entities: Entities<'_>) {
    for (lamp, mut light, mut fuse) in &mut lamps {
        fuse.left -= num(1.0);
        if fuse.left <= Num::ZERO {
            entities.remove::<Light2d>(lamp);
        } else if fuse.left < num(20.0) {
            *light = Light2d::point(Color::rgb(1.0, 0.4, 0.2), 2);
        }
    }
}
```

## Flicker a lamp on this screen

`Shown<Light2d>` dresses the lights this screen draws, as `Shown<Sprite>` dresses sprites in
[Add effects](effects.md). `of(entity)` returns a `ShownLight`, whose `strength` multiplies the lamp's
strength and whose `radius` replaces its reach, for this picture only; `hide` leaves the lamp out of
it. Say them every picture for as long as they should hold. The world never sees them.

```rust
use thrum::prelude::*;

#[derive(Component)]
pub struct Candle;

fn flicker(frame: Frame, candles: Query<'_, Entity, With<Candle>>, mut shown: Shown<'_, Light2d>) {
    let wobble = (frame.in_scene() * 23.0).sin() * 0.1;
    for candle in &candles {
        shown.of(candle).strength(1.0 + wobble).radius(3.0 + wobble);
    }
}
```

## Draw a light that is no entity

`Draw2d::light` draws a light at a world place for one picture and returns a `LightDraw`. `turn`
aims a cone, in radians counterclockwise, and `lasting` keeps the light for a stretch of screen time
instead, from the first picture it is drawn in. A muzzle flash or an explosion's light is one of
these: it shows what happened without changing play.

```rust
use thrum::prelude::*;

#[derive(Event)]
pub struct Shot {
    pub at: Vec2,
}

fn muzzle_flashes(shots: Events<'_, Shot>, mut draw: Draw2d<'_>) {
    for shot in shots.read() {
        draw.light(Light2d::point(Color::rgb(1.0, 0.9, 0.6), 3).strength(2), shot.at)
            .lasting(seconds(0.08));
    }
}
```

## Flash the whole screen

A frame function sets this screen's ambient colour through `Screen<Lighting2d>`, for lightning, a
dawn or a dark that deepens. The colour lasts until a frame function sets it again, and the scene's
own colour comes back when the scene is entered again.

```rust
use thrum::prelude::*;

#[derive(Event)]
pub struct Thunder;

fn lightning(thunder: Events<'_, Thunder>, mut lighting: Screen<'_, Lighting2d>) {
    if thunder.read().next().is_some() {
        lighting.ambient = Color::WHITE;
    } else {
        lighting.ambient = Color::NIGHT;
    }
}
```

## Glow, or ignore the dark

`Sprite::unlit` draws a sprite at its own colours whatever light falls on it: a flame, a lit window,
a mark over a character. `Sprite::glow` adds the sprite's colour to what is under it instead of
covering it, by an amount from 0 to 1, for a halo. A glow is not a light: it brightens only its own
pixels and lights nothing around it, and in the dark it is darkened like any sprite unless it is also
unlit. So a glow that stays bright at night is both.

```rust
use thrum::prelude::*;

const FLAME: SpriteAsset = SpriteAsset::new("lamp/flame");
const HALO: SpriteAsset = SpriteAsset::new("lamp/halo");

pub fn street_lamp(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::at(6, 3), Sprite::new(FLAME).unlit()));
    entities.spawn((Transform2d::at(6, 3), Sprite::new(HALO).glow(1.0).unlit()));
}
```

A drawn sprite takes the same calls, `SpriteDraw::unlit` and `SpriteDraw::glow`, and a burst takes
`BurstDraw::unlit`, so a spark stays bright in the dark.

```rust
use thrum::prelude::*;

const SPARK: EffectAsset = EffectAsset::new("spark");
const RING: SpriteAsset = SpriteAsset::new("marks/ring");

fn marks(mut draw: Draw2d<'_>) {
    let _ = draw.sprite(RING, vec2(0, 0)).glow(0.5).unlit();
    let _ = draw.burst(SPARK, vec2(1, 0)).unlit();
}
```

In a scene that is not lit, `unlit` changes nothing, and a glow still adds its colour.

## How many lights, and how sharp

One picture holds 256 lights unless the scene says otherwise with `Lighting2d::lights`. A light past
that count is not drawn, the others stand, and the screen's diagnostics name the scene and how many
were left out. The scene's light is kept at half the picture's size on each axis, which is soft and
cheap; `Lighting2d::sharp` keeps it at the picture's own size, for a cone whose edge must be as sharp as
the pixels, at four times the cost.

```rust
use thrum::prelude::*;

fn cave(scene: &mut Scene) {
    scene.lighting(Lighting2d::ambient(Color::rgb(0.02, 0.02, 0.03)).lights(32).sharp());
}
```

## A scene that is not lit

A scene without `lighting` draws as it always did, and its `Light2d`s draw nothing: the picture is the
same as with no light at all. The first time such a scene holds one, the screen's diagnostics name the
scene once, so a lamp that seems to do nothing says why. Declare the scene lit to see it.

## Check lights in a test

A test screen reports each picture's lighting. `TestScreen::ambient` is the ambient colour, or `None` in
a scene that is not lit. `TestScreen::lights` lists every light the picture draws as a `LightLook`: its
`entity`, or `None` for a drawn light; its place `at`, where that picture shows it; its `color`,
`strength`, `radius` and `inner` radius; and for a cone, a `LightCone` with its `direction` and `angle`
in radians. A `SpriteLook` says whether a sprite is `unlit` and how much it `glow`s.

```rust
use thrum::prelude::*;

const LAMP: Color = Color::rgb(1.0, 0.8, 0.5);

pub fn lamps(mut entities: Entities<'_>) {
    entities.spawn((Transform2d::at(4, 2), Light2d::point(LAMP, 4)));
}

#[test]
fn the_street_is_dark_but_for_its_lamp() -> Result {
    let mut game = Game::new("Street")
        .scene(|scene: &mut Scene| {
            scene.lighting(Lighting2d::ambient(Color::NIGHT));
            scene.on_enter(lamps);
        })
        .test()?;
    game.step()?;
    game.screen().advance(seconds(0.02))?;
    assert_eq!(game.screen().ambient(), Some(Color::NIGHT));
    let lights = game.screen().lights();
    assert_eq!(lights.len(), 1);
    assert_eq!(lights[0].at, [4.0, 2.0]);
    assert!(lights[0].cone.is_none());
    Ok(())
}
```

[Save progress and replays](saves.md)
