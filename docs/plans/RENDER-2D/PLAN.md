# RENDER-2D plan

A game draws thousands of crisp sprites through a dedicated 2D scene. The done-when file owns the acceptance
criteria. [Design](DESIGN.md) · [Done-when file](DONE.json) · [Log](LOG.md) · [Module list](../ARCHITECTURE.md)

Before building, read the [module interfaces](DESIGN.md#interfaces),
[proof guidance](DESIGN.md#proof-and-builder-handoff) and
[seam rulings](../ARCHITECTURE.md#seam-rulings-for-render-2d).

## Open for the human

- Assumption: RENDER-2D and V1 can share the frame runtime and content code while they build in parallel.
- Assumption: The engine supports both pixel art and painted sprites for top-down and side-on games. The
  current scene limit is eight sheets.
- Assumption: The packed crowd proofs cover 2,000, 5,000 and 10,000 moving sprites. Engine capture and frame
  records establish the refresh result here.
- Assumption: Sprites blend in linear light. The output half handles SDR clipping and receives
  highlights above white for EDR.
- Assumption: On an EDR display a 2D colour above white is shown as it is up to the display's headroom and
  clipped there, channel by channel, as SDR clips at white. A very bright saturated sprite can shift hue at
  the clip. The other choice is a highlight curve like the 3D scene's, which changes colours below the clip.
- Assumption: A 2D game gets the EDR surface only when it says so, with the one declaration a 3D game makes. The
  guide's example game says so, so a game copied from it gets the surface. A game that says nothing stays 8-bit
  on every display.
- Assumption: Stable overlap matters more than exact height order for sprites within the sort band.
- Assumption: The lead treats a visible pulse in fine patterns during ordinary scrolling as a shipped-game
  defect. WP3 judges the original patterns at normal viewing size and speed. The owner has yet to rule on this
  specific trade-off.
- Assumption: The sprite essentials are the five the task names: a sprite that turns, scales on each axis,
  mirrors on either axis and fades, and sprites drawn with no entity (the swarm game's R18, R20, R21, R22 and
  R30). Its other sprite requests (R19, R23, R29, R31, R34 within one layer, R36) stay with `GAME-SDK`.
- Assumption: "At the 10,000-sprite crowd's cost or better" means the same one draw and the same row record,
  and no picture that costs more to prepare than a picture of the plain crowd that carries a new tick,
  measured beside the plain crowd in one run. Timings are taken under load: a ratio above 1.25 is investigated
  and only one above 2 fails.
- Assumption: The new calls are named `turn`, `scale_xy`, `flip_y`, `alpha`, `Color::rgba` and `layer`, beside
  `draw.sprite`, which `GAME-SDK`'s reference already names. `GAME-SDK`'s design is the authority for them,
  and its reference does not carry them yet.
- Assumption: A turn, a squash or a fade set by a frame function is one screen's, for one picture. A fade
  every player must see is the alpha of the entity's own sprite colour, which a rule sets.
- Assumption: Of what the story-led game asked of light, the engine builds lights with an ambient dark now,
  and values a game gives its shader. Shadows cast by walls, sprites lit by a normal map, lights that reach
  only named layers, more blend modes and a shader over the whole screen are engine work that waits for a
  game to ask. Whether a place counts as lit in play stays the game's own rule.
- Assumption: A lamp is world state, a `Light2d` a rule lights, the same on every machine and in a save. The
  ambient dark is each screen's, as the sky is, so a frame function can flash it. A picture holds 256 lights
  unless the scene says otherwise, and light is drawn at half the view's size on each axis unless the scene
  says `.sharp()`.
- Assumption: The new calls are named `scene.lighting`, `Lighting2d`, `Light2d`, `.unlit()`, `.glow()`,
  `draw.light` and `Screen<ShaderInputs>`, in `GAME-SDK`'s reference.
- Assumption: The look of a lit 2D scene is judged against Hollow Knight's lamplit dark and the dark rooms
  of Celeste's Mirror Temple.
- Assumption: Of what the three demo games asked, drawn shapes and particle effects are this module's
  (WP16 and WP17). Particles that collide, leave trails or give birth to others, a gradient rectangle and
  a looping effect as a look on an entity wait for a game to ask.
- Assumption: A particle is born once and worked out from its birth for each picture, on the CPU. A scene
  holds 4,096 live particles unless it says otherwise, and a local setting lets a person ask for fewer.
- Assumption: Particle effects are judged against the rain of Hollow Knight's City of Tears and the dust of
  Celeste's dash and landing.

## WP1 A game selects a 2D scene, and sprites reach the screen through the game's own frame with no sky, shadow or light work, on the Mac and in Chrome: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP1-review.md)

## WP2 Ten thousand sprites follow the simulation, gliding between ticks in an overlap order that holds still: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP2-review.md)

## WP3 Sprites stay crisp at every window size and pixel density, and nothing shimmers when the view scrolls: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP3-review.md)

## WP4 An artist saves a sprite sheet and the running game shows the new art in one frame, on the Mac and in Chrome: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP4-review.md)

## WP5 The reference crowd of 10,000 is drawn on the Mac and in Chrome, the sprite scene works on the iPhone simulator, and a game maker can start a 2D scene from the guide: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP5-review.md)

## WP6 A 2D game's colours above white go brighter than white on an EDR display, and a capture records the frame the display was given: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP6-review.md)

## WP7 A frame function can dress a moving world sprite while the GPU interpolates its pose: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP7-review.md)

## WP8 A picture can turn, mirror, squash and fade a gliding sprite, and ten thousand sprites that are no entity are drawn among the crowd in the one draw, at the crowd's cost: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP8-review.md)

## WP9 A game maker turns, squashes, mirrors and fades a sprite from a frame function, and draws sprites that are no entity, with one call each on the Mac and in Chrome: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP9-review.md)

## WP10 A kit game shows sweeps that turn and fade, figures that squash, bursts of motes and marks with no entity among ten thousand sprites, at the plain scene's cost, and a newcomer builds the same from the guide: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP10-review.md)

## WP11 Every documentation example in the engine passes when run, and the sprites guide's test example works as printed: done

[Review](../../../.orchestrate/evidence/RENDER-2D/WP11-review.md)

## WP12 A dark 2D scene is lit by its lamps: light falls off round each one, the sky between sprites darkens with them, and a scene with no lighting draws what it drew

WP12 to WP15 answer [the story-led game](DESIGN.md#what-the-story-led-game-asked-for). WP12 is
`thrum-render`'s alone: [mechanism 10](DESIGN.md#10-light-and-darkness) as far as a picture's ambient colour
and lights given to the renderer, with no SDK call yet. `GAME-SDK` WP79 and WP80, which read the sprite pass's
rows as they are submitted, may be built at the same time: keep what a row submits for a scene with no
lighting as it is. [WP12 items](DONE.json) · [handoff](DESIGN.md#proof-and-builder-handoff)

## WP13 A game maker makes a scene night with one line and a lamp with one component: lamps a rule lights, a flicker, a flash and a glow that stays bright, on the Mac and in Chrome, taught by a chapter of the book

Built in `GAME-SDK`'s crate under [seam ruling 5](../ARCHITECTURE.md#seam-rulings-for-render-2d), with the
names [its reference](../GAME-SDK/DESIGN.md#r5-looks-cameras-the-interface-and-assets) gives. The story game
moves its pin here, so the chapter lands with the calls. [WP13 items](DONE.json)

## WP14 A night street reads as night: lamps come on as an ember passes, a beam sweeps and lightning flashes, at a recorded cost, and a newcomer lights a level from the book alone

Ask the lead to commission the fresh reader once the scene is built, with
[the task in the handoff](DESIGN.md#proof-and-builder-handoff). The landing writes the capability's row in the
maturity ledger. [WP14 items](DONE.json)

## WP15 A game's sprite shader pulses with the time and follows numbers the game sets in each picture, on the Mac and in Chrome

[Mechanism 11](DESIGN.md#11-values-a-game-gives-its-shader), on the hook `GAME-SDK` WP90 built, under
[seam ruling 6](../ARCHITECTURE.md#seam-rulings-for-render-2d). [WP15 items](DONE.json)

## WP16 A frame function draws a rectangle, a line, a dotted path, a disc and a ring with one call each

WP16 and WP17 answer [the three demo games](DESIGN.md#what-the-three-demo-games-asked-for-wp16-and-wp17), in
`GAME-SDK`'s crate under [seam ruling 7](../ARCHITECTURE.md#seam-rulings-for-render-2d).
[Mechanism 12](DESIGN.md#12-drawn-shapes) · [WP16 items](DONE.json) · [handoff](DESIGN.md#proof-and-builder-handoff)

## WP17 A game plays particle effects from files of its own, the same at any frame rate

[Mechanism 13](DESIGN.md#13-particle-effects) · [WP17 items](DONE.json) · [handoff](DESIGN.md#proof-and-builder-handoff)
