# 4. Add your first sprite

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
`src/art.rs`. See [Cooked sprite sheets](../SPRITE-SHEETS.md) for grid, clip and
tile options.

[Write your first rule](rules.md)
