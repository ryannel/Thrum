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
`src/art.rs`.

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
