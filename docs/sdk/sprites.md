# Add your first sprite

Put a 24×24 PNG in `assets/ship/ship.png` and describe the cell beside it in
`assets/ship/ship.sheet.ron`. The grid is the cell size in pixels. `unit` is
pixels per world unit. The frame name `ship` gives the asset its name `ship/ship`.

```ron
Sheet(
    grid: (24, 24),
    unit: 12.0,
    origin: Center,
    frames: ["ship"],
)
```

```sh
thrum run
```

The tool runs the cooker, publishes a cooked store, and writes the typed asset
catalog at `src/art.rs`. In your game call `Sprite::new(art::ship::SHIP)` for that
frame. The constant represents the same name as this explicit form.

```rust
use thrum::prelude::*;

fn ship() -> impl Spawn {
    (Transform2d::at(0, -6), Sprite::new(SpriteAsset::new("ship/ship")))
}
```

Keep images and sheet descriptions under `assets/` and let the tool update
`src/art.rs`. `thrum check --cook` cooks new or changed art, updates `src/art.rs` and checks the game, and opens
no window. `thrum run` and `thrum shot frame.png` cook too. Without `--cook`, `thrum check` never writes
`src/art.rs`: it refuses with T0612 while the file is older than the assets.

Draw the art with any image tool that writes PNG, or a small program of your own: the tool reads the
image and its sheet description and nothing else.

## Describe a sheet

A sheet is a PNG and a `name.sheet.ron` beside it. The folder and file name give
the sheet's name: `assets/hero/hero.png` is the sheet `hero`, and its frames are
`hero/idle`, `hero/run` and so on. Every field but `grid` is optional.

```ron
Sheet(
    grid: (16, 24),
    unit: 17.0,
    origin: BottomCenter,
    frames: ["idle", "stride", "cross", "stretch", "jump"],
    clips: {
        "stand": Clip(frames: ["idle"], fps: 1.0),
        "run": Clip(frames: ["stride", "cross", "stretch", "cross"], fps: 11.0),
    },
)
```

- `grid` is the size of one cell in pixels. The PNG is cut into cells, left to
  right and then top to bottom.
- `unit` is how many pixels make one world unit. It defaults to the cell width,
  so a cell is one unit wide.
- `kind` is how the sheet is sampled: `Pixel` (the default, sharp pixel art) or
  `Smooth` (filtered painted art).
- `origin` is the point of the cell that sits at the entity's position:
  `Center` (the default), `BottomCenter` for feet on the ground, or `TopLeft`.
- `frames` names the cells in order. Each name becomes a sprite asset.
- `clips` names animations: the frames in order and how many frames a second.
  Each clip becomes a clip asset in `src/art.rs`; [effects](effects.md) shows how
  to play one on a sprite.
- `tiles` names tiles for a tile level: `Tile(fill: 0, top: 1)` uses cell 0 for a
  tile and cell 1 for a tile with open space above it. [Levels](levels.md)
  draws a level with them.

```ron
Sheet(
    grid: (16, 16),
    unit: 16.0,
    tiles: {
        "brick": Tile(fill: 0, top: 1),
        "spikes": Tile(fill: 3),
    },
)
```

The cooker refuses a field it does not know and a frame name a clip uses but
`frames` lacks, naming the file and line. Run `thrum check` to see refusals
without opening a window.

### How sheets share a scene's slots

A scene has seven sprite-sheet slots for a game's art (the engine's shapes take
the eighth), and a game can use as many `.sheet.ron` sheets as it needs. The
cooker packs every sheet with the same sampling `kind` and `unit` into one
cooked product and one slot, keeping each sheet's folder, `origin`, gutter,
tiles and `src/art.rs` constants as authored. Sheets with different `kind` or
`unit` values take separate slots, and a group whose packed pages grow past the
cooker's size limit splits into another slot of the same `kind` and `unit`.

`thrum check` reports how many of the seven scene slots your sheets fill, in
both plain text and `--message-format json`. If your sheets need more than
seven slots, `thrum check`, `thrum run`, `thrum shot frame.png` and
`thrum export --mac` stop before launching with `T0618`, naming each group by
its `kind`, `unit` and sheets and telling you which sheets to give one `unit`
to bring the count under the limit.

## Turn, squash, mirror and fade a sprite

Four calls cover what a 2D game does to a picture from one frame to the next: rotate it, squash or
stretch it, mirror it and change its opacity. Each works on a sprite that is an entity's, through
`Shown<Sprite>`, and on a sprite that is no entity, through `Draw2d::sprite`. No extra art is drawn
for a heading or a mirror, and no entity is kept for an effect.

| Call | What it does |
|---|---|
| `turn(radians)` | Rotates counterclockwise about the sprite's pivot. On an entity's sprite it adds to the entity's own turn. |
| `scale_xy(x, y)` | Squashes or stretches the width and the height apart, about the pivot. `scale(s)` is `scale_xy(s, s)`. |
| `flip_x(bool)`, `flip_y(bool)` | Mirrors left to right, or top to bottom, about the pivot. |
| `alpha(a)` | Multiplies the opacity by `a`, from 0 (see-through) to 1 (unchanged), clamped to that range. |

The pivot is the sheet's `origin`, so a figure cut with `origin: BottomCenter` squashes and turns
about its feet.

### Dress an entity's sprite

`shown.of(entity)` names one entity's sprite for the current picture. This frame function leans
each walker into its heading, squashes it as a step lands, mirrors it when it walks left and fades
a ghost to half opacity:

```rust
use thrum::prelude::*;

#[derive(Component)]
pub struct Walker {
    pub left: bool,
    pub landing: bool,
    pub ghost: bool,
}

fn dress(walkers: Query<'_, (Entity, &Walker)>, mut shown: Shown<'_, Sprite>) {
    for (entity, walker) in &walkers {
        let mut sprite = shown.of(entity);
        sprite.turn(0.1);
        sprite.flip_x(walker.left);
        if walker.landing {
            sprite.scale_xy(1.2, 0.8);
        }
        if walker.ghost {
            sprite.alpha(0.5);
        }
    }
}
```

Register it with `scene.each_frame(dress)`. A dressed sprite still glides between ticks: the dressing
changes the picture, not the entity.

### Draw a sprite that is no entity

`draw.sprite(asset, at)` draws a frame of the game's sheets with its pivot at a world place and
returns a `SpriteDraw`. Chain `turn`, `scale` or `scale_xy`, `flip_x`, `flip_y`, `tint`, `alpha` and
`layer` on it, and end the statement with `let _ =`, or with `lasting(duration)` to keep it on the
screen's clock for that long.

An effect starts from an event. A rule sends `Swung` when the hero swings, and the frame function
keeps when it started in a `Screen` value, which lives on the screen between pictures and starts as
its `Default`. A frame function reads each event once, in
[the picture that shows its moment](rules.md#tell-later-rules-what-happened). This sweep turns to one of eight headings and fades from opaque to see-through over half a
second; the ring goes under the hero and the mark over it:

```rust
use std::f32::consts::FRAC_PI_4;
use thrum::prelude::*;

const SWEEP: SpriteAsset = SpriteAsset::new("hero/sweep");
const RING: SpriteAsset = SpriteAsset::new("marks/ring");
const MARK: SpriteAsset = SpriteAsset::new("marks/mark");

#[derive(Component)]
pub struct Hero;

#[derive(Event)]
pub struct Swung {
    pub heading: u8,
}

#[derive(Default)]
pub struct Swing {
    pub since: Option<f32>,
    pub heading: u8,
}

fn sweep(
    frame: Frame,
    swung: Events<'_, Swung>,
    heroes: Query<'_, &Pose2d, With<Hero>>,
    mut swing: Screen<'_, Swing>,
    mut draw: Draw2d<'_>,
) {
    for event in swung.read() {
        swing.since = Some(frame.seconds());
        swing.heading = event.heading;
    }
    let Some(since) = swing.since else { return };
    let life = (frame.seconds() - since) / 0.5;
    if life >= 1.0 {
        swing.since = None;
        return;
    }
    for pose in &heroes {
        let [x, y] = pose.position;
        let _ = draw
            .sprite(SWEEP, vec2(x, y))
            .turn(f32::from(swing.heading) * FRAC_PI_4)
            .alpha(1.0 - life)
            .layer(2);
    }
}

fn marks(heroes: Query<'_, &Pose2d, With<Hero>>, mut draw: Draw2d<'_>) {
    for pose in &heroes {
        let [x, y] = pose.position;
        let _ = draw.sprite(RING, vec2(x, y)).layer(-1);
        let _ = draw.sprite(MARK, vec2(x, y + 1.5)).flip_y(true).layer(3);
    }
}
```

The prelude has its own `Player`, the one `Player::FIRST` names, so give your own component
another name, as `Hero` is here. Drawing at the hero's `Pose2d` keeps a drawn sprite on the hero in
every picture, between ticks too. `Pose2d` gives plain `f32`, and `vec2` takes `f32`, whole numbers
or `Num`. A `Vec2` doesn't turn back into `f32`, so keep a place from an event as a `Vec2` and add
offsets made with `vec2`.

A burst of motes is the same call in a loop. The rule that removes a body sends where it was, and
the frame function keeps each burst in a `Screen` value until its motes have faded. Directions, how
far they drift and how fast they fade are the game's to choose:

```rust
use std::f32::consts::TAU;
use thrum::prelude::*;

const MOTE: SpriteAsset = SpriteAsset::new("marks/mote");

#[derive(Event)]
pub struct Removed {
    pub at: Vec2,
}

#[derive(Default)]
pub struct Bursts {
    pub live: Vec<(Vec2, f32)>,
}

fn motes(frame: Frame, removed: Events<'_, Removed>, mut bursts: Screen<'_, Bursts>, mut draw: Draw2d<'_>) {
    let now = frame.seconds();
    for event in removed.read() {
        bursts.live.push((event.at, now));
    }
    bursts.live.retain(|(_, since)| now - since < 0.6);
    for (at, since) in &bursts.live {
        let life = (now - since) / 0.6;
        for mote in 0..12 {
            let angle = TAU * mote as f32 / 12.0;
            let offset = vec2(angle.cos() * 2.0 * life, angle.sin() * 2.0 * life);
            let _ = draw.sprite(MOTE, *at + offset).alpha(1.0 - life).layer(2);
        }
    }
}
```

### What lasts one picture

Everything a frame function dresses or draws lasts the picture it ran for. `turn`, `scale_xy`,
`flip_x`, `flip_y`, `alpha`, `tint` and `hide` on `shown.of(entity)` hold for that picture only, so
call them again in each picture you want them. A drawn sprite is gone in the next picture unless it
was drawn with `lasting(duration)`, which keeps it as drawn for that long on the screen's clock,
starting at the first picture that shows it, and through a pause. Only a clip that `play` starts and
a `flash` outlast their picture.

### How alpha blends

Sprites blend over what is under them with premultiplied alpha. `alpha(0.5)` lets half of what is
under the sprite through, and the edges of a turned or scaled sprite blend the same way as its
middle. The opacity drawn is the tint's opacity times `alpha`, so `Color::rgba(1.0, 1.0, 1.0, 0.5)`
with `alpha(0.5)` draws at a quarter. A sprite at `alpha(0.0)` draws nothing but still takes its
place in the order.

### How a drawn sprite is ordered

A drawn sprite is drawn in the same draw as the world's sprites and ordered as they are: a lower
`layer` under a higher one, and within a layer by its place, as entity sprites are. Its layer
defaults to a `Sprite`'s. Put a ring or a decal on a layer under the bodies and a mark that must
cover a body on a layer over them. A child of a sprite is drawn over its parent, wherever it hangs
([families of parts](prefabs.md#build-a-thing-from-named-parts)). Drawn sprites at one place and layer keep the order they were
drawn in.

### Past the scene's limit

A scene draws at least as many sprites in a picture as `Game::max_entities` allows it entities. A
draw past that is dropped for that picture: it never panics, the rest still draw, and the screen's
diagnostics name the number dropped and the limit. Draw fewer, give lasting sprites shorter times,
or raise `Game::max_entities`.

### Read them in a test

The test screen reports each picture's looks. `sprite_look(entity)` gives an entity's sprite as a
`SpriteLook` with the `turn`, `scale`, `flip_x`, `flip_y`, `tint`, `alpha` and `layer` the picture
gave it, and `drawn_sprites()` each sprite drawn with no entity as a `DrawnSprite`, its place `at`
and its `look`.

```rust
use thrum::prelude::*;

const GHOST: SpriteAsset = SpriteAsset::new("hero/ghost");
const MOTE: SpriteAsset = SpriteAsset::new("marks/mote");

#[derive(Component)]
pub struct Ghost;

fn haunt(ghosts: Query<'_, (Entity, &Pose2d), With<Ghost>>, mut shown: Shown<'_, Sprite>, mut draw: Draw2d<'_>) {
    for (entity, pose) in &ghosts {
        let mut sprite = shown.of(entity);
        sprite.scale_xy(1.2, 0.8);
        sprite.alpha(0.5);
        let [x, y] = pose.position;
        let _ = draw.sprite(MOTE, vec2(x, y + 1.0)).flip_y(true).layer(2);
    }
}

#[test]
fn the_ghost_is_squashed_and_faded() -> Result {
    let mut game = Game::new("Haunt")
        .component::<Ghost>()
        .scene(|scene: &mut Scene| {
            scene.each_frame(haunt);
        })
        .test()?;
    let ghost = game.spawn((Transform2d::at(0, 0), Sprite::new(GHOST), Ghost))?;
    game.step()?;
    game.screen().advance(seconds(0.02))?;
    let look = game.screen().sprite_look(ghost).expect("the ghost has a sprite");
    assert_eq!(look.scale, [1.2, 0.8]);
    assert!((look.alpha - 0.5).abs() < 1e-6);
    let drawn = game.screen().drawn_sprites();
    assert_eq!(drawn.len(), 1);
    assert!(drawn[0].look.flip_y);
    Ok(())
}
```

## Shade the world sprites

Save this function in `assets/tint.wgsl`. It swaps red and blue while keeping alpha and green.

```wgsl
fn shade_sprite(sample: SpriteSample) -> vec4<f32> {
    return sample.color.bgra;
}
```

Attach the generated `art::TINT` in the scene. The explicit form works too.

```rust
use thrum::prelude::*;

fn play(scene: &mut Scene) {
    scene.shader(ShaderAsset::new("tint"));
}
```

`color` is the pass's premultiplied linear colour, including the sprite tint. Return a
premultiplied linear `vec4<f32>`. The other inputs are `uv` in the frame, `tint` as a
`vec4<f32>`, and `world_xy` at this fragment. The hook shades the retained
world sprites, tiles and shapes. Per-frame paint such as the background,
camera bars and interface keeps its own colours.
The hook can use helper functions and constants. It cannot add bindings, globals, overrides
or entry points.

`thrum check` checks every WGSL asset against this interface and the complete sprite
shader. A refusal names the asset, line and column with `T0617`. A live replacement
takes effect between frames on the same device. If validation fails, the last accepted
shader keeps drawing.

[Write your first rule](rules.md)
