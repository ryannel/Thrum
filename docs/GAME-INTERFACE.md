# Draw an interface without the SDK

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

This page is for an engine scene that needs a status display or a menu, or one the SDK's `Ui` can't make: its own font,
images, or nodes placed by hand. It uses `thrum-ui` for the tree and the input, and `thrum-asset-gpu` for the font.
[The design](plans/GAME-UI/DESIGN.md) says why each part is as it is, and what is missing: typed text, scrolling, clipping
and any script but Latin.

`examples/v1-game/examples/interface_guide.rs` is the whole of this page as a program that compiles. Run it, then see the
same status display and a menu in a window:

```sh
./dev cargo run -p thrum-cook -- cook tests/fixtures/game-ui/font-source tmp/my-interface/store
./dev cargo run -p v1-game --example interface_guide -- tmp/my-interface/store

export THRUM_SCENE=interface THRUM_FONT_STORE="$PWD/tmp/my-interface/store"
THRUM_INTERFACE_TEXT=status ./dev cargo run -p v1-game
THRUM_INTERFACE_TEXT=menu ./dev cargo run -p v1-game -- --join-ticket 'coast/AB+42'   # M opens the menu
```

## Cook a font

Put the font, its licence and a `font.json` in one folder under the source root. The folder's path is the name you look the
font up by.

```json
{
  "kind": "outline",
  "file": "Roboto-Regular.ttf",
  "sizes": [{"points": 12}, {"points": 16, "outline": 1}, {"points": 24}]
}
```

A game can use only the sizes, scales and characters named here. Without `scales` you get 1, 2 and 3. Without `characters`
you get basic Latin, accented Latin and common punctuation. For a pixel font, copy
[this one](../tests/fixtures/game-ui/font-source/pixel/font.json): a grid image, a cell size, a baseline and an advance for
each character.

A game that would rather not name its sizes draws an outline font's letters as it needs them, as the SDK does: make an
`Atlas` of its `Face`s, lay text out with `TextRun::of_face`, put `Atlas::marks` on the tree as `NodeKind::Marks`, and
ask for `glyphs: true` in the `InterfaceConfig`.

## Draw

1. **Lease the font.** Before the host is prepared, make a `CookedConfig`, name the font with `lease_font`, choose a scale
   with `font_scale_request().set(scale)`, and keep the `ProductLease` of the `CookedAssets` it makes. If the scene already
   has cooked assets, add the font to those, so that one publication carries both.
2. **Ask for the stage.** Return an `InterfaceConfig` from `SceneSource::interface_config`: embedded sheets first, then
   leased ones, and a `row_capacity` for the largest paint list. After preparing, attach the `CookedAssets` to the host.
3. **Build one `Tree` and keep it.** Give nodes stable ids, and change values with `set_fraction` and `set_text`. A tree
   built anew each frame loses focus and uploads everything again. Use tabular digits for a timer.
4. **Lay it out** with `Tree::frame`, in the drawable's pixels and at a whole scale. Insets are in points: left, top, right,
   bottom. UIKit's insets are in screen points, so multiply by the density and divide by the scale. Pick the cooked scale
   nearest the display's density, the higher one on a tie.
5. **Return the committed and the candidate list** from `SceneSource::paint_lists`. When `lease.font_candidate()` offers a
   new font, lay out a second list with its stamp and answer with `answer_font(stamp, result)`. Keep drawing and
   hit-testing the old layout until a frame with the new stamp has been submitted.

## Take input

The router decides whether the game or the interface gets each press, and gives the release to the same one.

- Open a menu by showing a `NodeKind::Scope` and calling `Router::open`, with its focus policy and the time from which it
  may be answered. A short wait stops a player who is hammering a key from choosing by accident.
- After each submitted frame, give its `tree.input_layout()` to `Router::submitted`. Sooner, and a press can land on a
  button the player cannot see yet.
- Send every translated event through `Router::route` before the game sees it, and act on each answer:

| Answer | Do |
|---|---|
| Nothing | The interface took it |
| `Game(event)` | Pass it to the game |
| `Interrupted` | Let go of every key the game holds |
| `Resumed(held)` | Take back only the presses it lists |
| `Activated(id)`, `Cancelled(id)` | What your game means by them |
| `Text` | A whole dropped or pasted string, for the node that declared a `DropTarget` |

`Router::close` and `Router::advance` give answers too. Send `Event::Interrupted` when the window loses focus or the app
goes to the background. Convert positions to points with the scale that is on the screen.

Tints and edges blend in linear light. A half-opaque black over white leaves half the light, which looks like 0.74 and not
0.5, so choose a scrim against the real picture.
