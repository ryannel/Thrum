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
- `TextRun` (`ui/text.rs`) turns a string into placed glyphs, from a cooked font or an outline face at any size.
- `Atlas` (`ui/atlas.rs`) draws an outline face's letters and packs them on one page.
- `Router` (`ui/input.rs`) decides whether the game or the interface gets each press, and holds focus.

**`thrum-cook` cooks fonts** for a game that uses the parts without the SDK (`thrum-cook/src/font.rs`, `font/`). A font
becomes tables of glyphs, advances and kerning, and one pixel sheet for each scale.

**`thrum` hides all of it behind `Ui`.** A frame function describes the interface afresh for each picture
(`thrum/src/frame/ui.rs`), and `layout::place` (`hosted/interface/layout.rs`) says where everything stands. `Display`
(`hosted/interface.rs`) compares that with what it holds. It changes what a node draws when its box is the same, and
builds a new tree when a box moved. An SDK game never sees a node.

### A frame

1. Frame functions describe groups in nine places, and perhaps a modal or a page.
2. `Display::paint` lays them out, updates the tree and asks for a paint list. If nothing changed it does neither, and
   gets the list it had.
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
| The look: colours, corners, border, padding and fonts | `Theme`, set on the game |
| Letters drawn so far | `Atlas`; can be redrawn from the font. A cooked font's are its product's |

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

### Letters are drawn once, at the size they are shown

An SDK game carries its font as the outline file (`ui/face.rs`). The first time a letter is needed at a size it is
rasterised on the CPU, hinted lightly if small, and packed on one page of coverage (`ui/atlas.rs`), which the stage
uploads a letter at a time (`thrum-render/src/sprite/pass/typeset.rs`). Any size is sharp, a game can bring any
TrueType or OpenType file, and the program carries a 260 KB font in place of a 980 KB one at two sizes. A letter costs
some tens of microseconds once and nothing after.

- Sizes, advances and kerning are whole output pixels. A letter is never resampled, and the same word always looks the
  same. A letter's edge is let out or drawn in by its brightness, so dark text on a pale key is as heavy as pale text on
  a dark panel (`sprite/interface.wgsl`).
- Distance-field fonts lost: they soften small text, which is most of an interface, and round the corners of large text.
- When the page is full it starts again with only what is on the screen. Should one screen ask for more than a page
  holds, it is set smaller.
- Titles are the text face made heavier, so one file gives a game both.
- A letter's soft shadow is a tile of its own, small and stretched. Text on a panel has none.
- A character the font lacks draws as an empty box and is counted. The arrows are drawn for a font without them. A
  letter and an accent typed apart become one glyph when the font has it.
- Tabular digits all take the widest digit's width, so a running timer neither shakes nor needs a new layout.

`thrum-cook` still cooks fonts to exact tables and pages for a game with its own renderer glue, which then names its
sizes and scales when cooking. A pixel font is a grid image drawn at whole multiples only.

### Panels, buttons, bars and caps are one shape

A **plate** is a rectangle with round corners, a border and perhaps a blur, drawn from its distance field (`Plate`,
`sprite/interface.rs`). It is sharp at every size and takes one row and no texture. Every part of the SDK's interface is
plates and letters, so a `Theme` can change all of them in one place.

### A point is a share of the picture

`Canvas` (`hosted/interface/layout.rs`) says how many pixels a point is: a 720th of a wide picture's height, or a 420th
of a tall one's width, and never less than a point of the display itself, so the interface keeps its proportion on a
laptop and a 4K screen and still reads on a phone. Ordinary text is rounded to a whole number of pixels and everything
else follows it. Touch controls stay in the display's own points, because a thumb has one size.

### Text is never cut without a word

`layout::place` sets each group in the width it needs, up to a measure of about sixty letters. What does not fit gives
way in turn: a line wraps, a banner is set smaller, a group moves up or down past one that has its place (the corners
settle first and the middle last), and groups that would still cover each other are set smaller step by step. Only
then does a text pass the safe area or stand under another group, and `Placed::cut` names it: on the console, in the
interface's witness and in `TestScreen::cut_text`, which a game's tests hold at every size and density they name. It
also names a text past the last row an interface may draw.

### What is there to be pressed scrolls, and is not shrunk

A menu or a page may be set a little smaller to fit, to 84 per cent. A taller one keeps its size and its title, and its
rows scroll in a **band** (`hosted/interface/layout/scroll.rs`). Lists of buttons over play that would cover each other
have a part of the picture each and scroll there (`layout/lanes.rs`). A sideways phone is 420 points tall and a finger
needs 44 of them, so a menu at half size was one that could be read and not pressed.

The display owns how far each band is scrolled (`hosted/interface/reach.rs`), as it owns the focus: neither belongs in
the game's values. A wheel, a drag and a fling move the band, and a focus that moves takes the band with it. There is no
clipping, so a row fades out within the space between two rows as it leaves its band.

### A value is worked where it stands

A slider, a toggle and a choice are controls like a button (`thrum/src/frame/ui/value.rs`): one row, the label on the
left and the value on the right, at least 44 points tall. Up and down move the focus and left and right change the value,
on keys and pad alike, so nothing has to be opened first. The value belongs to whoever described it, and the control
hands back the new one. A test and `thrum mcp` set one by its words, as a player would read them.

### The options menu is a description like any other

`PauseMenu` and `Options` (`thrum/src/frame/menu.rs`) describe their rows to a `Ui` and know nothing of where a screen
or a view stands. They ask the game for what can be offered: the options types it registered, every action map its
rules and frame functions take (`frame/actions.rs`), and what the window said it can do (`frame/window.rs`). A page
with nothing to change is not shown, because a control that does nothing is worse than none.

- **An option is the player's and a setting the maker's.** Both derive `Settings`. `Game::options` and
  `Game::local_options` say that a type is kept and offered, `Game::settings` and `Game::local_settings` that it is tuned
  and never leaves the tools. One word for both had put the maker's sliders on an exported page.
- **Its pages share one frame.** The panel, the names of the pages and the two buttons at the foot stand in the same
  place on every page, at one size of words, and the rows scroll between them. A panel that grew and shrank with its
  page moved the next thing to press from under the player's finger. Everything else of the interface waits until the
  menu is closed.
- **What a player needs is carried out by the engine,** so that no game has to think of it: the interface is laid out
  larger, a shake and a flash are scaled as they are drawn, and a button marked `#[hold]` is latched before the rules see
  it.
- **A window is asked, not told.** The menu keeps what the player wants. The host does it when it can, and says how the
  window stands; that answer is what the menu shows. A browser that refuses full screen leaves the toggle off.

### One small layout

A node has a size on each axis: fixed, fitted to its content, a fraction of its parent, or a share of what is left. It
sits in a stack or on an overlay. Widths are settled first and heights second, so text can wrap (`ui/tree/layout.rs`).
Flexbox and grid libraries lost: status displays and menus need about a page of rules.

A fraction of a parent that fits its children has no answer, so it is refused when the tree is made.

The SDK's interface settles its boxes before the tree, in pixels, and uses only the overlay.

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
- A control smaller than 44 points of the display still accepts touches over 44. Where two such areas overlap, the nearer drawn box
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

`examples/v1-game` and `examples/crowd-2d-status` use this. The SDK does not need it: its paint list carries the letters
it was laid out with (`PaintList::glyphs`), and the stage adds those it lacks before it draws the list.

## Rules and numbers

| Rule | Where it is held |
|---|---|
| A paint list is for one output size; a list for another size is drawn unscaled and flagged | `sprite/interface.rs` |
| Interface colours are clamped to 0–1, and flash and glow are ignored | `paint_row`, `thrum-render/src/sprite/pass.rs` |
| The interface has eight sheets of its own; the SDK uses one, its page of letters | `Display::config`, `hosted/interface.rs` |
| The page is 2,048 pixels square, one byte each, and holds 2,048 letters | `GlyphSheet`, `sprite/interface.rs` |
| A cooked font has scales 1, 2 and 3; up to 2,048 characters; outline sizes up to 256 points | `thrum-cook/src/font.rs`, `font/outline.rs` |
| The SDK's paint list holds 8,192 rows | `ROWS`, `hosted/interface.rs` |
| The SDK's sizes are 13, 16, 20, 28, 56 and 96 points | `Size`, `thrum/src/frame/ui/style.rs` |
| A line is at most 480 points long | `MEASURE`, `hosted/interface/layout.rs` |
| `thrum-ui` uses only `thrum-asset` and `thrum-render`'s row types, and links no session or rule code | `.config/architecture.toml` |

Give a control that comes and goes a key of its own, made from its value. Without one, its identity is its position, and
focus lands on whatever takes that place.

## Known limits

- **The SDK reaches a small part of this.** An SDK game cannot put an image in its interface, choose a column's width, or
  place text in the world.
- **A modal can be answered at once.** The router can hold a new scope closed for a moment, but the SDK opens its modals
  with no delay (`Display::submitted`), so a player hammering a button may choose a card before seeing it.
- **Two copies of the menu keys.** `TestScreen` moves focus with its own short rule (`Interface::key`,
  `thrum/src/frame/ui.rs`), not the router. The two agree while SDK menus are single columns.
- **Letters stand one after another, from left to right.** There is no right-to-left text and there are no joined
  scripts. The SDK's font has Latin, Greek and Cyrillic; another script needs a font that has it. There is no support for
  translated strings.
- **Not built:** clipping, animation, text entry, and links to screen readers. The words of the SDK's own menu are
  English.
