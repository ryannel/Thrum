# Cooked sprite sheets

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

This page is for a scene built on the engine crates. A game on `thrum` writes a `name.sheet.ron` beside its PNG instead.

## Describe a sheet

Put PNGs and a `sheet.json` in a folder below the cooker's source root. The folder's relative path is the sheet's name,
and the PNGs directly inside it belong to the sheet. A PNG becomes a frame with its file name. A PNG with a grid becomes
one frame for each cell, numbered from zero along each row: `walk.png` gives `walk.0`, `walk.1` and so on.

```json
{
  "kind": "pixel",
  "density": 24,
  "grids": { "walk.png": [24, 24] },
  "pivots": { "idle": [12, 22], "walk.0": [12, 22], "walk.1": [12, 22] },
  "tiles": ["floor"]
}
```

- **kind** is `pixel` or `smooth`. Pixel sheets are never compressed. Smooth sheets are, where the device supports it.
- **density** is how many texels make one world unit.
- **grids** gives a cell size that divides its image exactly.
- **pivots** are points in the untrimmed image or cell, right and down from its top-left corner. The default is the
  middle. Give every frame of an animation the same landmark, such as the foot.
- **tiles** keep their full size, and their edge colours run into the gutter so that neighbours join.
- **page_size** limits a page's width and height: a multiple of four from 12 to 2048, which is the default.

Colour is read as sRGB with straight alpha, then filtered and blended in linear light. A half-transparent edge can
therefore look different from an image editor.

## Draw it

1. Call `config.lease_sheet("actors")` on the `CookedConfig`, then make `CookedAssets`.
2. Add any embedded sheets to the `SpriteScene`, then call `scene.set_sheet_source(assets.lease())` and
   `scene.add_cooked_sheet("actors")?`. A scene holds at most eight sheets.
3. Keep the sheet's `slot()` and its `frame("walk.0")`, and put them in `SpriteRow::sheet` and `SpriteRow::frame`.
4. Prepare the host with the scene, and attach `assets` as a scene contribution.

A row's position is the frame's pivot, and scale and rotation turn around it. An embedded sheet's frame uses its
top-left corner instead. A frame handle follows its name through edits. While a sheet is loading, or if a frame has
gone, the sprite is not drawn and the frame's statistics count it. A save switches pages and frame table together
([how](plans/CONTENT-LOOP/DESIGN.md#one-publication-switches-in-one-frame)).

## Try it

Make a sample sheet and watch it.

```sh
python3 scripts/sprite_sheet_fixture.py tmp/my-sheets/source tmp/my-sheets/edits
cargo run --locked --offline -p thrum-cook -- watch tmp/my-sheets/source tmp/my-sheets/store --serve 127.0.0.1:7878
```

In another terminal, open the sprite field on the Mac.

```sh
THRUM_SCENE=sprites THRUM_SPRITE_ROWS=500 THRUM_SPRITE_SHEETS_STORE=tmp/my-sheets/store \
  cargo run --locked --offline -p v1-game
```

Copy `edits/recolour.png` or `edits/repack.png` over `source/field/walk.png` to see it change.

In Chrome, run `sh examples/v1-game/web/build.sh --proving`, serve `target/v1-game-web-proving` on port 8765, and open
`http://127.0.0.1:8765/?scene=sprites&rows=500&assets=http%3A%2F%2F127.0.0.1%3A7878`.

To record two live switches on the Mac, build `v1-game` and `thrum-cook`, then run these under the GPU lock. The second
saves the frames around each switch.

```sh
python3 scripts/prove_sprite_sheets_mac.py tmp/my-sheet-mac
python3 scripts/review_sprite_sheet_capture.py tmp/my-sheet-mac/capture tmp/my-sheet-review
```
