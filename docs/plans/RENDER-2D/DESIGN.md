# 2D rendering: sprites, tiles, light and effects in one draw

RENDER-2D draws a 2D game. A game gives it sheets of art, rows that say where each sprite is, and a view. The module
draws thousands of sprites in one pass, sharp at any zoom, gliding between ticks, in the right order, with nothing 3D
prepared. It can darken the scene and light it with lamps, run a game's shader on its sprites, draw lines and rings, and
throw particles.

[The sprites](../../sdk/sprites.md), [effects](../../sdk/effects.md), [lights](../../sdk/lights.md) and
[levels](../../sdk/levels.md) chapters teach the public calls. [Build a 2D sprite scene](../../SPRITE-SCENES.md) uses the
renderer without the SDK. Text and menus belong to [GAME-UI](../GAME-UI/DESIGN.md), which reuses this pass. Paths below
are inside `crates/`. `sprite/` stands for `thrum-render/src/sprite/` and `hosted` for `thrum/src/game/play/hosted`.

## The shape

**`thrum-render` draws rows.** `SpriteScene` (`thrum-render/src/sprite.rs`) is what a game prepares once: up to eight
sheets, room for rows, and optional lighting and shaders. `SpriteView` is a centre in `f64` and pixels per unit. There
are two kinds of row, both written as a `SpriteRow`:

- A **world row** belongs to an entity. It has a slot and an identity, stays on the GPU until it changes, and is
  interpolated there between two ticks.
- A **frame row** belongs to one picture. It is given again for each picture, at its final place.

**`FrameHost::new_2d` runs it** (`thrum-render/src/runtime.rs`). A 2D host has its own small frame graph
(`sprite/graph.rs`). It refuses by name any 3D request: temporal sampling, culling, reconstruction, the camera chain,
and contributions that draw or add views (`runtime.rs`, `runtime/sprites.rs`). A contribution may only upload, compute or
simulate before the sprite pass.

**`thrum-cook` and `thrum-asset` make the sheets** (`thrum-cook/src/sheet.rs`, `sheet/`). They trim frames, pack them on
pages of up to 2,048 texels, add gutters and build mips. `thrum-asset-gpu` keeps the pages resident and offers changed
ones while the game runs.

**`thrum` turns a game into rows** (`hosted.rs`, `hosted/extraction.rs`, `hosted/shapes.rs`). Lights, shapes and
particles as a game asks for them live in `thrum/src/frame/`. Nothing in a game names a renderer type.

### A tick

`SceneSource::extract_sprites` reads the committed tick page and writes the world rows that changed. The renderer then
settles the drawing order (`sprite/world.rs`). In the SDK's host, entities are world rows, and so is every tile of the
level. Tiles are laid down once and rebuilt only when the level's recipe changes (`hosted/extraction.rs`).

### A frame

1. `sprite_picture` is called once for each encoded picture, with the published pair of ticks and the fraction between
   them. It returns the view, the frame rows, changes to world rows for this picture, the lights and the shader values.
2. Changed rows and the order list are uploaded (`sprite/pass.rs`, `sprite/pass/picture.rs`).
3. Contributions upload and compute.
4. A lit scene draws its lights into the light buffer (`sprite/light.wgsl`).
5. One render pass clears to black and draws every row with one instanced draw into a half-float target the size of the
   surface. The scene's background is itself a row, on the lowest layer.
6. The display transform writes the picture, the interface goes on top, and it is presented.

### Who owns each kind of state

| State | Owner |
|---|---|
| Entities, `Sprite`, `Shape2d`, `Light2d`, levels | the world, changed by rules on the tick |
| Dressing, drawn sprites and shapes, particles, ambient light, shader values | this player's screen (`thrum/src/frame/`); rules cannot read them |
| World rows and the kept order | `sprite/world.rs`; can be rebuilt from the tick page |
| Pages in memory and which version is shown | `thrum-asset-gpu`; the sprite pass switches when a publication arrives |
| Room for rows, lights and tiles | fixed when the host is prepared (`hosted.rs`) |

## Decisions that bind

### 2D has its own path

A 2D scene is a second kind of host, not a 3D scene with parts turned off. So it holds no depth, history, jitter, motion
vectors or render scale, and a change for 3D cannot soften a sprite. The cost is that nothing from the 3D path comes for
free: bloom, exposure and ray tracing are not available to a 2D game. `thrum-render/tests/scene_2d.rs` checks that a 2D
host prepares only its own resources.

### One pass, one draw

All eight sheets are bound for the whole pass, and one draw walks the order list. The usual design starts a new draw at
each change of texture. A crowd sorted by height mixes its sheets, so that design breaks into many draws exactly when a
game is busy. Eight is half of WebGPU's default sixteen sampled textures and leaves room for the light buffer. A ninth
sheet is refused when the scene is prepared (`SHEET_SLOTS`, `sprite/pass.rs`). The sheets have fixed bindings, 4 to 11,
with the sampler, the light buffer and the shader values after them. So another slot also changes `sprite/pass.wgsl`,
`sprite/lit.wgsl`, `sprite/hook.rs` and `sprite/values.rs`, and the tool's own count, `SCENE_SHEET_SLOTS`
(`tools/thrum-cli/src/catalog.rs`).

The eight are cooked products, not images. The SDK's cook packs all sheets with the same sampling and pixels per unit
into one product (`thrum-cook/src/sheet/sdk.rs`). The engine's own shapes take one slot, so a game has seven.

Texels are premultiplied and there is one blend state. It covers ordinary, additive and in-between sprites, because
`additive` only lowers the alpha that a row writes. Filtering premultiplied texels leaves no dark fringe on an edge.

### Order

Rows sort by layer, then by sort value, then by identity. The sort value defaults to minus Y, so a sprite lower on the
screen is in front. A frame row goes before the first world row on its layer with a greater value (`merge_order`,
`sprite/world.rs`).

An exact sort flickers in a packed crowd: neighbours push each other back and forth and swap every few ticks.
`SpriteScene::order_band` is the cure. With a band above zero the order is **kept** from tick to tick, and two
neighbours in the list swap only when one has passed the other by more than the band. The band applies only to rows that
are near, meaning their bounding circles, each grown by the band, touch. Other pairs swap on the exact value. The proof
is `thrum-render/tests/sprite_band.rs`.

- The band must not depend on what a picture shows. A row whose art may change uses a box round every frame it could
  show, and a row that a picture may move or scale counts as near everything on its layer (`refresh_bounds`).
- A frame row can fall behind a body it should cover, because the kept order may be out by up to the band. Put a mark
  that must cover a body on a higher layer.
- The kept order is only for show. It never reaches the simulation.
- A depth buffer lost because soft edges need back-to-front drawing anyway. A GPU sort lost because the CPU is quick
  enough: 121 µs a tick for 10,000 rows, against 76 µs for an exact sort (planning probe outside the engine, Apple M3
  Max, 13 November 2026).

### Motion between ticks

The GPU interpolates a world row's place, turn and scale between two ticks. Each place is stored as a coarse and a fine
float and the view's centre is taken off first, so a far corner of a large level does not shake. A row glides only if
the same identity, in the same slot and timeline, was there on the tick before. Otherwise it appears at its committed
place (`sprite/world.rs`).

A picture may change a world row without touching the tick: another frame, tint, flash, turn, mirror, scale or offset
(`SpriteAppearanceChange`). The change is laid over the interpolated pose on the GPU, so a dressed sprite still glides.
The next picture puts the row back. Each row takes one change a picture, and a stale or second one is counted and
dropped. The source must mark the rows it may change. The lighter mark allows other art, a colour, a turn or a mirror.
Scale, offset and a new pose need the heavier one, `allow_picture_transform`.

Frame rows are not interpolated. To follow an entity, draw at the `Pose2d` the picture shows.

### Two kinds of sheet

**Pixel** sheets stay sharp at any zoom without steps. Each output pixel takes the average of the texels under it, worked
out along the sprite's own axes (`sprite/pass.wgsl`). At whole scales on the pixel grid the art comes back exactly.

That average alone looks wrong at two zooms, so it has two corrections. Between 1× and 2×, fine stripes beat against the
pixel grid and pulse as the view scrolls, so the footprint is widened. Near 2×, a checker fades to grey whenever a pixel
centre crosses a texel edge, so the shader works out exactly where the pixel falls in the frame and rebuilds the
contrast.

**Smooth** sheets use ordinary filtering with mips and may be block-compressed. Pixel sheets never are.

- Pixel art that has been shrunk uses mips too. Mips stop at a quarter of full size, and a smaller sprite is still drawn
  from that level.
- A quad reaches past its frame into the gutter so that its outline is smooth. A **tile** does not. Tiles share their
  corners, so each pixel on a join belongs to one tile, and their gutters repeat the edge texels.
- Rectangles and discs can be drawn from their equations, with no texture (`SPRITE_BOX_KIND`, `SPRITE_DISC_KIND`).

### Colour

Sprites blend in linear light. The display transform for a 2D scene only clamps and encodes: no tone curve and no
dither (`synthetic/display/display_referred.wgsl`). So a texel drawn opaque, unscaled and untinted reaches an 8-bit
display as the code the artist wrote (`thrum-render/tests/sprite_colour.rs`). The price is that soft edges differ from
a paint tool that blends encoded values. White at half opacity over black is 188 of 255, not 128.

A host that declares EDR gets a float surface on a display that has headroom. White stays at 1.0, and brighter colours
are kept up to the headroom (`synthetic/display/edr.rs`). An 8-bit capture of such a host runs the 8-bit transform
separately. It is never converted from the float picture, which may hold values an 8-bit one clips.

### Light and darkness

A lit scene multiplies every sprite by a **light buffer**: the ambient colour plus each light, added in one instanced
draw (`sprite/light.rs`, `sprite/light.wgsl`). The buffer is half the view on each axis, or full size when a scene asks
for sharp light. The alternative was a loop over lights in the sprite shader, whose cost grows with overdraw, and
overdraw is what a crowd has most of.

- The background is a row, so it goes dark too. The interface and the bars beside a fixed view do not.
- A row can be partly or wholly unlit. The game's own shader runs first and light comes after it.
- Light falls as `(1 − t²)²`, flat at both ends, so neither a lamp's middle nor its edge shows a ring.
- A lit picture has long gradients, so its 8-bit transform adds a fixed dither too small to move an authored code
  (`LIT_DITHER_CODES`).
- Lit or not is fixed when the host is prepared, and an unlit scene prepares no buffer, pass or dither. The SDK prepares
  one host for the whole game, so one lit scene makes the host lit (`scene_lighting`, `hosted.rs`). Its unlit scenes
  then get white ambient light and pay for the same passes.

### Values a game gives its shader

A game may supply one WGSL function, `shade_sprite` (`sprite/hook.rs`, `sprite/values.rs`). It runs on world rows only,
so a drawn mark or a particle keeps its colour. It gets the sprite's colour with tint, flash and glow already applied,
its place on the sprite and in the world, two clocks and one `Inputs` struct. It may not
declare its own bindings, globals or entry points: the engine owns the layout, so one pipeline shape fits every hook and
a bad shader is refused by the file's own line number. A changed file compiles beside the old one, and the old one draws
until the new one is ready.

### Sheets change while the game runs

A game names frames, never page positions, so a repack does not break it. A sheet's frame table and its pages switch
together, in one publication (`sprite/pass/cooked.rs`). A sheet that has not arrived draws nothing and is counted as
pending. A name that is not in the sheet is counted as missing. Neither is an error, because half-made art is normal
while someone is drawing it.

### Drawn shapes

Lines, polylines, rings and dashes become frame rows, not a second pipeline (`thrum/src/frame/shape.rs`,
`hosted/shapes.rs`). They therefore sort among the sprites and take light like them. A line with no width is one output
pixel at any zoom. A ring uses as many segments as keep it within half a pixel of round, up to 128. A shape that would
pass the row limit is dropped whole, never cut short.

### Particle effects

A particle is born once and never stepped (`thrum/src/frame/particle.rs`). Its place at any moment is worked out from
its birth, its seed and the file's gravity and drag. So a dropped frame bends no path, and the same screen clock gives
the same picture. A stream spreads its births in time and along the path its source travelled, so a fast mover leaves no
clumps. When the scene is full, new births are skipped and no live particle is removed.

Each live particle is a frame row made on the CPU. Working them out on the GPU would save that, but no measurement has
asked for it. Particles belong to the screen and no rule can read them.

## Rules and numbers

| Rule | Where it is held |
|---|---|
| Eight sheets, one of them the SDK's | `SHEET_SLOTS`, `sprite/pass.rs`; `thrum check` refuses a game's eighth |
| Gutter of 4 texels, three mip levels | `SHEET_GUTTER`, `SHEET_MAX_MIP`, `thrum-asset/src/layout.rs` |
| Pixel filter reaches at most 1.25 texels | `PIXEL_FILTER_RADIUS`, `sprite.rs`; it must stay inside the gutter |
| Frame rows for one scene: entity capacity + 2,048 + most particles | `hosted.rs` and `hosted/reload.rs`, which must match |
| Tiles use that same count, with their own slots after shapes and sprites | the same two and `hosted/content.rs`; T0317 counts what was dropped |
| 256 lights and 4,096 live particles unless a scene says otherwise | `thrum/src/frame/light.rs`, `frame/particle.rs` |
| `Inputs` holds up to 16 fields, each `f32` or a vector | `sprite/values.rs` |

Four rules have no single place to enforce them:

- **Never drop silently.** Rows, changes, lights and names that cannot be drawn are counted in `SpriteFrameStats`. When a
  game passes a limit, the SDK says so once, and again only after everything has fitted.
- **`sprite_view` must run no game code.** It is called on resize and device loss as well as before pictures.
- **`sprite_picture` runs for pictures that are later thrown away.** Do not count shown pictures there.
- **`sprite/pass/coverage.rs` repeats the quad's size from `pass.wgsl`** to count shaded pixels. Change them together.
  It already leaves out the 1.5-pixel margin of rectangles and discs.

## What was tried and failed

- **A band held round each row's own sort value.** Two overlapping rows that travel together use up their bands at
  different ticks, swap, and swap back. The rule has to be about the pair.
- **A band between every two rows, near or not.** Rows at the same height far across the screen link into long chains,
  and more overlapping pairs end up out of order as the crowd grows.
- **Nearest sampling, or snapping sprites to whole pixels.** Texels change width as the view scrolls, or motion steps.
- **The plain one-pixel average at 1.5×.** It keeps every texel's weight and still pulses, because the pattern is finer
  than the pixels. Judge pixel filters on moving stripes and checkers, never on a still.
- **Averaging over frames to hide that pulse.** It adds lag to a view that is otherwise drawn directly.

## Known limits

- **The SDK never sets `order_band`.** Its crowds use the exact sort and can flicker. `examples/crowd-2d-view` sets it.
  The SDK also marks every sprite as one a picture may move (`update_slot`, `hosted/extraction.rs`), which would make all
  of them near each other. Fix both together.
- **A chain can leave overlapping rows out of order by more than the band.** Any fix brings back the flicker for the rows
  it moves.
- **Nothing is culled.** Each picture visits every world row on the CPU and submits all of them, off-screen tiles
  included (`SpritePass::upload`). Cost follows the size of the level, not the view. Any culling must act on the drawn
  list there, not on the kept order, which must not depend on the view.
- **Saving a data file can drop tiles.** `hosted/content.rs` then counts tile room without the particles' share.
- **Moving everything at once is slow with a band.** Swaps between neighbours grow with the square of the rows moved.
- **SDK games get no EDR.** The SDK's host does not declare it, so glow and lamps above white clip.
- **The light limit counts lamps the view cannot see**, in slot order, so far lamps can crowd out near ones.
- **An entity's circle or triangle is a 16-texel picture** and shows steps when large (`shape_row`, `hosted/shapes.rs`).
  `Draw2d::circle` is smooth, but its disc equation draws only round discs: a stretched one stays a circle.
- **Not built:** cast shadows, lit normals, lights that touch only some layers, a turning view, skeletal animation, other
  blend modes, effects over the whole picture, particles that collide, and sprites inside a 3D scene.
