# GAME-UI plan

A game draws health bars, timers, menus and a join screen in its own frame. [Design](DESIGN.md) ·
[done-when file](DONE.json), which owns the criteria · [log](LOG.md) · [module list](../ARCHITECTURE.md)

Read [Mechanisms](DESIGN.md#mechanisms), [Interfaces](DESIGN.md#interfaces),
[Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[Limits on every work package](DESIGN.md#limits-on-every-work-package) and
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-game-ui) before starting any work package, and
[Exact baselines](../ARCHITECTURE.md#exact-baselines) before landing.
[The planning probe](../../../.orchestrate/evidence/GAME-UI/planning-probe.md) says what was calculated before the design was
written; its code was thrown away on purpose, so build from the design.

## Open for the human

- Assumption: GAME-UI waits for all of `RENDER-2D`, because its first work package runs the sprite pass a second time and checks itself against the sprite scene `RENDER-2D` leaves in the shells, in both display modes. It also waits for `APPLE-PRESENTATION` WP6, because the interface is drawn inside the EDR present pass that work package builds.
- Assumption: an iPhone app for a second game is engine work, so it is built here (WP6) with the crowd view, and not later inside the game.
- Assumption: "2D support in the engine" includes text and interface drawn in the frame, and this module builds the smallest part of that the game uses: text in Latin letters with accents (the languages of Western and Central Europe), bars, panels, buttons, one level of modal, and a join screen. WP10 extends this to localised prompts and right-to-left text. Translation tools, typed text, screen readers, scrolling lists and animated transitions stay out.
- Assumption: keys, pointer and touch only. No gamepad.
- Assumption: nobody types a join ticket, because it is about a hundred characters. It is pasted, or it arrives in a link that opens the game. There is no text field and no on-screen keyboard. On an iPhone it arrives by link only.
- Assumption: text is made crisp by rasterising each font ahead of time at the sizes the game names, for displays of 1×, 2× and 3×. On a display in between (Windows at 125% or 150%, a zoomed browser) the interface takes the nearest of those, so it stays crisp and is a little larger or smaller than the system's own. The other choice rasterises text while the game runs, at any size, which puts font code in the shipped game and changes `RENDER-2D`'s approved design.
- Assumption: the interface blends in linear light, as sprites do. A half-transparent black panel is lighter than in Photoshop or Figma (black at half alpha over white is 188, not 128), and light text over a dark scene is slightly heavier. If you overturn `RENDER-2D`'s assumption on this, both change together.
- Assumption: on an EDR display the interface's white is ordinary white, not the display's peak, and the interface is drawn straight over the finished picture. A highlight brighter than white, such as the Sun, still shows through a half-transparent panel at its share of that brightness, so text over a panel over it can be hard to read. The other choice draws the interface to a layer of its own and dims the scene beneath it, at the cost of a full-screen target and a composite in every frame.
- Assumption: test fonts are public domain, CC0 or Apache-2.0. Most free fonts are under the Open Font License, which requires changed versions of the font to keep that licence, and the project's rule is no share-alike data.
- Assumption: the interface is proved from 320×320 to 3456×2234 points, at 1×, 2× and 3×, with safe-area insets up to 64 points, and on the iPhone simulator for function only.
- Assumption: on the Mac, proofs feed key and pointer events to the game's window in code, since posting real ones needs a permission and an unlocked screen. Chrome and the simulator get real events.
- Assumption: test panels and menus are plain and made by the builder.
- Assumption: of what the three demo games asked, styled text, images, a game's own fonts and text in the world are engine work, built here (WP7 to WP9). A fade or a credit roll over time is the game's. Sizes that change continuously, rich text, text on a path and themes for controls wait for a game to ask.
- Assumption: a game's font is cooked at the sizes its description names; another size is drawn at the nearest cooked size and reported, never resampled.
- Assumption: titles and credits in a game's font are judged against Hollow Knight's area titles and Celeste's chapter cards and credits.
- Assumption: the four changes GAME-UI needs inside other modules (a stage for the interface in the frame runtime, a second use of the sprite pass, a font product in the content loop, input and an interface scene in the shells and the V1 game) are built by GAME-UI's own builder under rulings in the module list. No work package is added to those modules.

## WP1 Panels and marks a game draws appear over its own frame, exact to the pixel, on the Mac and in Chrome, and a game with no interface pays nothing: done

[Items](DONE.json)

## WP2 Text is drawn from a cooked font, every glyph crisp at 1×, 2× and 3×, and an edited font shows in the running game: done

[Items](DONE.json)

## WP3 A status display of a health bar, a timer and counters stays readable and in place at every window size, density and safe area: done

[Items](DONE.json)

## WP4 A modal choice and a join screen are worked by key, pointer and touch, and nothing the interface consumes reaches the game: done

[Items](DONE.json)

## WP5 The status display, the modal choice and the join screen work on the iPhone simulator, and a game maker can build an interface from the guide: done

[Items](DONE.json)

## WP6 A second game, the crowd view with a status display, runs on the Mac, in Chrome and as its own app on the iPhone simulator, through the shells the V1 game uses: done

[Items](DONE.json)

## WP7 A game gives its interface text a colour, an opacity, an alignment and no panel, so a story line fades in over the scene

WP7 to WP9 answer [the three demo games](DESIGN.md#what-the-three-demo-games-asked-for-wp7-to-wp9), under
[seam ruling 6](../ARCHITECTURE.md#seam-rulings-for-game-ui). The SDK's `Ui` is `crates/thrum/src/frame/ui.rs`
and its adapter over this module's tree is `crates/thrum/src/game/play/hosted/interface.rs`, which embeds one
font and gives a text one of two looks. `GAME-SDK`'s builders work in the same crate: integrate on what has
landed and keep their tests passing. See the [WP7 items](DONE.json).

## WP8 A game shows images in its interface and sets its text in its own font, so its title card, chapter cards and credits look like its own

Waits for `GAME-SDK` WP100, which packs a game's sheets and reports slots. The font cook is WP2's, in
`thrum-cook`; the catalog is `tools/thrum-cli/src/catalog.rs`. See the [WP8 items](DONE.json).

## WP9 A game draws text in the world: a number over a hit, a name over a door, lettering that scrolls with the level

Waits for `RENDER-2D` WP13 for `.unlit()`, and for `GAME-SDK` WP100, which builds the slot report of
`thrum check` that WP9 adds the font's sheet to. See the [WP9 items](DONE.json).

## WP10 A prompt changes language, direction, font and scale without losing focus
