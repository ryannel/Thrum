# Interface: status displays, prompts and menus in the game's own frame

GAME-UI draws health bars, timers, prompts, menus and a join screen over a 2D or 3D game, in the same frame as the game.
Text is exact to the pixel. A menu works with keys, a pad, a mouse or a finger, and while one is open the game does not
act on the player's keys.

[The interface chapter](../../sdk/interface.md) teaches the public calls. [Draw an interface in a game
frame](../../GAME-INTERFACE.md) shows the parts used without the SDK. Paths below are inside `crates/`. `ui/` stands for
`thrum-ui/src/` and `hosted/interface.rs` for `thrum/src/game/play/hosted/interface.rs`.

## The shape

**`thrum-render` has an interface stage** (`thrum-render/src/sprite/interface.rs`). It is a second use of
[the sprite pass](../RENDER-2D/DESIGN.md#one-pass-one-draw), with its own sheets and rows. It takes a `PaintList`: sprite
rows in drawing order, placed in output pixels from the top left. It knows nothing of nodes or fonts.

**`thrum-ui` makes the list and routes input.** It holds no game state and no GPU objects.

- `Tree` (`ui/tree.rs`) keeps the nodes, lays them out and writes the paint list.
- `TextRun` (`ui/text.rs`) turns a string into placed glyphs from a cooked font.
- `Router` (`ui/input.rs`) decides whether the game or the interface gets each press, and holds focus.

**`thrum-cook` cooks fonts** (`thrum-cook/src/font.rs`, `font/`). A font becomes tables of glyphs, advances and kerning,
and one pixel sheet for each scale.

**`thrum` hides all of it behind `Ui`.** A frame function describes the interface afresh for each picture
(`thrum/src/frame/ui.rs`). `Display` (`hosted/interface.rs`) compares that with what it holds. It sets values when only
values changed, and builds a new tree when the structure did. An SDK game never sees a node.

### A frame

1. Frame functions describe groups in nine places, and perhaps a modal.
2. `Display::paint` updates the tree and asks for a paint list. If nothing changed it gets the list it had.
3. The stage uploads only rows that differ and draws them once, after the picture's display transform.
4. When the frame has been submitted, the host calls `Display::submitted`. Only then does the router take the new layout.

### An input event

The shells turn keys, buttons, pointers and touches into `Event`s (`thrum-app/src/interface.rs`, `app/interface.rs`,
`ios/interface.rs`, and `thrum/src/game/play/web.rs` in the browser). The router answers each with nothing, a control
activated or cancelled, or the event handed on to the game.

### Who owns each kind of state

| State | Owner |
|---|---|
| What the interface says, whether a menu is open | the game, in `Screen` values and the world |
| Boxes, text runs, the current paint list | `Tree`; can be rebuilt from the description |
| Focus, who holds each press, open scopes | `Router` |
| Scale and safe area | the shell reports them; `Display` turns them into points |
| Font tables and pages | the cooked product. The SDK embeds its own in the program |

## Decisions that bind

### Drawn last, in the output's own pixels

The interface is drawn after the display transform, at the drawable's size. So a scaled or reconstructed 3D scene never
blurs its text, and exposure never dims a menu. A game that asks for no interface has no pass and no storage for one
(`thrum-render/tests/interface_absent.rs`).

- On an 8-bit surface it is a pass of its own through an sRGB view, so blending is still in linear light. White at half
  opacity over black is 188 of 255.
- On a float surface it is drawn inside the present pass, with white at 1.0. A second pass there would load and store
  the whole drawable. While such a host records in 8 bits, the interface is drawn into both pictures.
- Captures include it, because it is in the frame. An HTML or AppKit overlay lost for that reason, and because it would
  be a different interface on each target.
- A layer of its own, blended over the scene afterwards, lost because it costs a full-screen target in every frame. The
  price is a known limit: over a very bright EDR highlight, white text behind a scrim looks grey.

### Fonts are cooked, not drawn while the game runs

Cooking gives exact glyphs, and a shipped game carries no font code. The price is that a game can use only the sizes,
characters and scales named when the font was cooked. Any other size is refused by name (`TextError`). Distance-field
fonts scale freely but soften small text, which is most of an interface, and they would add a third kind of sampling to
the sprite shader.

- Advances and kerning are whole output pixels at each scale. A glyph is therefore never resampled, and the same word
  always looks the same.
- A character the font lacks draws as an empty box and is counted. A letter and an accent typed apart become one glyph
  when the font has it.
- Tabular digits all take the widest digit's width, so a running timer neither shakes nor needs a new layout.
- A pixel font is a grid image drawn at whole multiples only.

### Points are whole numbers of pixels

Layout works in points, and one point is 1, 2 or 3 output pixels. Edges are rounded to pixels only when painted
(`ui/tree/paint.rs`), so neighbours share an edge and rounding never adds up. The SDK chooses the scale from the
display's density. A scale between whole numbers would mean resampled text.

### One small layout

A node has a size on each axis: fixed, fitted to its content, a fraction of its parent, or a share of what is left. It
sits in a stack or on an overlay. Widths are settled first and heights second, so text can wrap (`ui/tree/layout.rs`).
Flexbox and grid libraries lost: status displays and menus need about a page of rules.

A fraction of a parent that fits its children has no answer, so it is refused when the tree is made.

There is no clipping, so nothing may be drawn outside its parent. A box that does not fit is cut to the room left, down
to nothing, and `Tree::overflows` names it. Text that does not fit loses its end to an ellipsis, and `Tree::elisions`
names it instead. A button cut to nothing still takes focus and touches.

### An unchanged interface costs nothing

A tree returns the same list, by pointer, until something moves or changes. The stage then uploads nothing. A setter
asks for layout only if a box could move. The tests make random edits, compare them with a fresh layout and check that
only what changed was rebuilt (`thrum-ui/tests/layout_properties.rs`).

### One owner for each press, from press to release

Whoever gets a press gets its release: the game or the interface, never both and never neither (`ui/input.rs`). An open
modal is an **exclusive scope**. When it opens, the game's held keys are interrupted, so a character does not run on
behind the menu. When it closes, keys still down go back to the game, except those that worked the menu: the key that
chose "Resume" must not also jump. `thrum-ui/tests/routing.rs` mixes presses and scopes at random and checks this after
every event.

- A pointer or finger activates a button on release inside it. A key or pad button activates on press. A pointer over a
  control focuses it, so keys and pointer never disagree.
- A control smaller than 44 points still accepts touches over 44. Where two such areas overlap, the nearer drawn box
  wins.
- A direction key moves to the nearest control beyond the focused one, first among those in line with it. Tab follows
  the tree. When a modal closes, focus returns to where it was.
- **The router uses the layout the player can see.** It changes with the submitted frame, never when the tree does. If
  it changed sooner, a click could land on a button that is not on the screen yet.

**An SDK game's keys and pad buttons take another path.** `Display::route` gives every key to `ScreenInput` before it
asks the router. What keeps a menu's keys from the game is the input context, which changes to `InputContext::MODAL`
with the submitted picture (`thrum/src/game/screen.rs`, `thrum/src/frame/input.rs`). A key held across the change must
be pressed again, unless its action map has no context. The router's `Interrupted` and `Resumed` answers on opening and
closing go unused. A change to one path needs a look at the other.

### Text drops and the clipboard

There is no text field. A **text drop** is a whole string that arrives at once, such as an invite code. Typing would
need an input method, a cursor, selection and a phone keyboard, and a join screen needs none of them.

| Target | From a link | From a paste |
|---|---|---|
| Mac | a launch argument, `--thrum-join`, which joins at once (`thrum/src/game/play/mac.rs`) | Command-V (`thrum-app/src/app/interface.rs`) |
| Chrome | the part of the page's address after `#` | the page's paste event (`thrum/src/game/play/web.rs`) |
| iPhone | the address the app is opened with (`thrum/src/game/play/ios.rs`) | not built |

A node may accept drops up to a length. A longer one, or one with control characters, is refused. In an SDK game no node
does: the host recognises a match ticket or code itself and gives it to the session (`thrum/src/game/play/hosted.rs`).
The Mac and the browser can also copy a ticket out.

### A list and its sheets change together

New glyph widths with old pages, or the reverse, would show a frame of nonsense. So a paint list can carry a **stamp**
naming the font publication and scale it was laid out for. While a new font arrives, a game offers two lists, and the
stage draws the one whose stamp matches the pages in use. If neither matches it draws nothing and counts it
(`stamp_mismatch`). The game may refuse the new font, and the old one stays (`thrum-asset-gpu/src/lease.rs`).

`examples/v1-game` and `examples/crowd-2d-status` use this. The SDK does not need it, because its font is embedded and
all three scales are already loaded. An embedded sheet has no trim or pivot, though, so the SDK moves each glyph into
place itself (`place_embedded_glyphs`). A cooked game font must skip that step.

## Rules and numbers

| Rule | Where it is held |
|---|---|
| A paint list is for one output size; a list for another size is drawn unscaled and flagged | `sprite/interface.rs` |
| Interface colours are clamped to 0–1, and flash and glow are ignored | `paint_row`, `thrum-render/src/sprite/pass.rs` |
| The interface has eight sheets of its own; the SDK uses five | `Display::new`, `hosted/interface.rs` |
| Scales 1, 2 and 3; up to 2,048 characters; outline sizes up to 256 points | `thrum-cook/src/font.rs`, `font/outline.rs` |
| The SDK's paint list holds 4,096 rows | `Display::new`, `hosted/interface.rs` |
| The SDK's text is 16 points and its titles 24 | `Size`, `thrum/src/frame/ui/style.rs`; the embedded font has no other |
| SDK columns are 214 points wide, and a modal 348 | `hosted/interface.rs` |
| `thrum-ui` uses only `thrum-asset` and `thrum-render`'s row types, and links no session or rule code | `.config/architecture.toml` |

Give a control that comes and goes a key of its own, made from its value. Without one, its identity is its position, and
focus lands on whatever takes that place.

## Known limits

- **The SDK reaches a small part of this.** An SDK game cannot use its own font, a third size, an image, or text placed in the
  world. Column widths are fixed, so long text wraps, and a button's label, which has one line, ends in an ellipsis.
- **Some wrapped text loses its last words on a dense display.** `text_lines` counts lines at scale 1 and fixes the
  height. Advances are rounded for each scale, so at scale 2 or 3 the same text can need one line more.
- **The SDK does not report overflow.** In a menu taller than the window, the last choices shrink to nothing. The player
  cannot see them but can still choose them, and nothing tells the maker.
- **A modal can be answered at once.** The router can hold a new scope closed for a moment, but the SDK opens its modals
  with no delay (`Display::submitted`), so a player hammering a button may choose a card before seeing it.
- **Two copies of the menu keys.** `TestScreen` moves focus with its own short rule (`Interface::key`,
  `thrum/src/frame/ui.rs`), not the router. The two agree only while SDK menus are single columns.
- **Latin only.** There is no right-to-left text, no joined scripts and no Chinese, Japanese or Korean, and no support
  for translated strings.
- **Not built:** scrolling, clipping, animation, text entry, and links to screen readers.
