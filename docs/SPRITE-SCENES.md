# Build a 2D sprite scene

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

The Crowd view is a runnable example. It maps the reference simulation's published bodies to sprite rows and follows
the first player when you select the close view. From the workspace root on a Mac, open it with the native shell.

```sh
rustup run stable cargo run --locked --offline --release -p crowd-2d-view
```

Use the same scene without a window to inspect a held close view. This captures the first player's view at
tick 360 on a 3456 × 2234 drawable. It writes `still.png` and the submission record in a new folder under `tmp/`.
The capture uses the repository's FFmpeg and zstd tools.

```sh
python3 scripts/render2d.py crowd-still --target mac-metal --output tmp/my-crowd-still
```

## Start a game from the example

From the workspace root, copy the example to a new folder.

```sh
cp -R examples/crowd-2d-view examples/my-crowd
```

Make these edits in the new package and at the workspace root.

1. In `examples/my-crowd/Cargo.toml`, change both the `[package]` and `[[bin]]` names to `my-crowd`.
2. In the copy's `src/main.rs`, `src/native.rs` and `src/native/band.rs`, change `crowd_2d_view` to `my_crowd`.
   Cargo derives that library name from the package name. In `src/main.rs`, also change the application ID
   passed to `thrum_app::Config::new` to `"my-crowd"` and the window title to `"My Crowd"`.
3. Add `"examples/my-crowd"` to `members` in the root `Cargo.toml`. Copy the `[packages.crowd-2d-view]`
   entry in `.config/architecture.toml` to `[packages.my-crowd]`, with
   `manifest = "examples/my-crowd/Cargo.toml"` and the same dependency entries.

Build once to update the workspace lockfile, then run the renamed package.

```sh
rustup run stable cargo build --offline --release -p my-crowd
rustup run stable cargo run --locked --offline --release -p my-crowd
```

The `My Crowd` window uses the copied scene. Try the frame row below before replacing the reference world
and scene. Keep the `thrum-app::Game` and `thrum-render::runtime::SceneSource` adapters for your game.
If you also build the copied browser page, have it import the generated `./my_crowd.js` in `web/index.html`.

## Prepare the scene and the sheets

Prepare a 2D host with the platform's configured drawable. In `Game::prepare`, build a `FrameConfig` with
`render_extent: gpu.surface.extent` and `surface: Some(gpu.surface)`. Pass it, your world, your scene source,
the available sheets, and `SpriteSceneRequests::default()` to `FrameHost::new_2d`. Return
`Prepared::inline(host)` for an inline world. This launch uses the 2D renderer with one output pixel per drawable
pixel. A 2D scene has no temporal reconstruction.

Return `true` from `Game::supports_edr` to receive the float surface on an eligible Mac display.
The Crowd view already makes this declaration in its library. A tint or additive sprite can produce channels
above SDR white (1.0). The float mode keeps those channels up to the display's current headroom. The 8-bit mode
clips them at white. Both use the same scene colours below white.

Start with an embedded sheet as in the example's `configuration` function. Give `EmbeddedSheet` its
physical texel extent, top-to-bottom straight-alpha RGBA8 sRGB bytes, frame rectangles and texels per world unit.
Each embedded pivot is the frame's top-left corner. As your art grows, use named cooked frames and a content lease.
The scene supports eight sheets in total, with embedded sheets registered first. [Scene preparation](../examples/crowd-2d-view/src/lib.rs) · [Embedded sheet example](../examples/crowd-2d-view/src/scene.rs) · [Cooked sheet guide](SPRITE-SHEETS.md)

## Map tick pages and sample the view

Set `world_capacity` to the world's physical slot capacity, including slots available for spawns. Set
`row_capacity` to the greatest number of frame rows you will submit at once. Select the components you need
in the world's publication, with temporal values enabled for poses that interpolate. Implement
`SceneSource::extract_sprites` by visiting the latest tick page. Read the game component, select the sheet and
frame and place it in world units. Pass each entity's physical slot, generation, stable identity and row to
`SpriteSink::push_pair`. Supply a previous pose only when the same entity occupied the same slot and generation
on the prior tick of the same timeline. With `None`, the engine shows the committed pose at every alpha.
Choose animated frames from the tick so they hold during pause and replay consistently.

Return a `SpriteFrame` from `SceneSource::sprites`. Its `SpriteView` gives the camera centre and
physical output pixels per world unit. X points right and Y points up. A borrowed `&[SpriteRow]` supplies
frame rows for a cursor, damage numbers or other presentation marks. Frame rows have no entity identity and
do not interpolate. The example follows a player by mixing its adjacent published positions at the frame alpha.
[Tick-page mapping and camera](../examples/crowd-2d-view/src/scene.rs)

For a frame function that styles a moving world sprite, call `SpriteSink::allow_picture_appearance` after
pushing that row. Implement `SceneSource::sprite_view` to supply the camera during host creation, resize and
device replacement. Implement `SceneSource::sprite_picture` to return the view, frame rows and a borrowed
list of `SpriteAppearanceChange` values. The host calls it once per encoded picture, including a picture
it later discards, with the publication and alpha used to draw. Each change identifies its row by physical
slot, generation and stable identity. To select cooked art, pass the sheet slot and the stable handle from
`CookedSpriteSheet::frame`. You can also replace the tint or flash, hide the row, rotate it and mirror it.
`turn` rotates the sprite counterclockwise by an angle in radians about the picture pivot, on top of the
rotation the GPU interpolates between ticks, so a turned sprite still glides. `flip_x` and `flip_y` mirror
the art left to right or top to bottom about its pivot, before the turn; both together are a half turn. A
tint's alpha sets opacity: at 0.5 the sprite blends with what is under it in linear light, and at 0 it draws
nothing while keeping its place in the order. The art-only mark allows all of these. A turn that is not
finite drops the change and counts it. Call `SpriteSink::allow_picture_transform` in place of the art-only
mark when a frame function can scale (squash or stretch) each axis about the interpolated pivot or offset
that pivot in world axes. None of these adds a draw or a buffer: a picture that changes N rows uploads N
rows. The next picture starts from the extracted appearance, so supply a change again for as long as it
should apply.

A frame row draws the same way with no entity: give it a rotation, a negative scale on either axis to
mirror it, and a tint alpha. A frame row that names a cooked frame is placed by that frame's pivot. Declare
`row_capacity` for the most frame rows a picture can carry; rows beyond it are dropped and counted.

To put a mark in the copied game's scene, edit `examples/my-crowd/src/scene.rs`. Change the final argument to
`SpriteScene::new` from `0` to `1`. Add this constant using the existing glow frame and replace
`rows: &[]` in `SpriteFrame` with `rows: &MARKS`.

```rust
const MARKS: [SpriteRow; 1] = [SpriteRow {
    layer: 2,
    additive: 0.6,
    ..SpriteRow::new(4, [6.0, 6.0])
}];
```

Run `my-crowd` again to see the glow at world position (6, 6).

## Choose order and scale

Layers draw in increasing order. Within a layer world rows sort by value, then stable identity at equal values.
The default value is minus Y. A body lower on the screen therefore draws later in exact order. Use an explicit
value for a different anchor, such as the base of a tall sprite. A positive `order_band` in world units retains
the previous order of nearby bodies until one has passed the other by more than the band. Start at zero. Measure
swaps where bodies overlap before choosing a band for your game.
For a world row marked for art changes, the order band uses a circle about the committed pivot that covers
every selectable frame. A row marked for picture transforms counts as near every row on its layer. Hiding
the row keeps its place in the retained order.

Frame rows sort by value within their layer, with input list order breaking ties. Each goes immediately before
the first world row on that layer with a strictly greater value, or at the end of the layer. With a zero band,
world rows of equal value draw before frame rows. With band 1, overlapping world rows A and B can retain order
A, B as their values move from 0 and 1 to 0.75 and 0.25. A frame row F at 0.25 then gives F, A, B. Use a higher
layer for a mark that must cover a body through jitter.

For a view that always shows a fixed world height, divide the drawable height by that height. For integer pixel
art, set the view scale to the sheet's density times a whole-number zoom. Align texel edges to drawable pixel
edges and show more world when the window grows. The engine receives the physical extent, so the same calculation
works after a Retina resize. When a drawable dimension is odd, shift the view centre by half an output pixel
along that axis to keep an integer-aligned sprite centred to the nearest pixel.

The blend happens in **linear light**. The renderer decodes the sheet's sRGB texels, applies linear tint and
flash and composites the resulting premultiplied colour before encoding the image for SDR. Midway through an
alpha blend, the encoded colour can look brighter than the arithmetic midpoint of the original RGBA8 codes.
