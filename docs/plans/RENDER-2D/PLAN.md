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

## WP11 Every documentation example in the engine passes when run, and the sprites guide's test example works as printed

Main's `workspace-tests` failed at `b2d76f9f1`: the example on `TestScreen::sprite_look`, which WP9 added,
spawns a `Sprite` in a test game where no rule or frame function names `Sprite` and nothing registers it, so
the spawn is refused with T0301. `./dev check` let it through because it runs no documentation example: it
compiles the guides' Rust blocks and runs the changed packages' fast tests, doc tests run only in
`workspace-tests` on main every four hours, and WP9.4 asked only that the examples compile. The refusal is the
SDK's documented rule, which `GAME-SDK` owns, so it and the public names stay as they are and the example is
what changes. The planner ran every package's doc tests at `21b621539` without stopping at the first failure:
this example is the only one that fails, and it passes once the game registers `Sprite`. The sprites guide's
own test example has only ever been compiled in this repository, which is why WP11.2 asks for it to be run.
[WP11 items](DONE.json) · [handoff](DESIGN.md#proof-and-builder-handoff)
