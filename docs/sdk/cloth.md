# Give somebody a cloak

Name a cloak in the model's file and it swings. It hangs from its top edge, lifts when the hero runs,
wraps round when they turn and stays outside the legs and arms. There is nothing to write in the game:

```rust
use thrum::prelude::*;

mod art;

const GROUND: Layer = Layer::new("ground");

fn hero() -> impl Spawn {
    (Transform3d::ORIGIN, Model::new(art::PERSON), Figure::new().on(GROUND))
}
```

Here `person.glb` has a mesh called `Cloak` beside the body, and the model walks as a
[`Figure`](figures.md). `thrum new island --template 3d` starts with one.

A cloak is for the eye. It moves on each screen by itself: no rule can see it, it is never saved or
sent, and the world is the same with it and without.

## Name it in the file

The tool reads the names of meshes a word at a time, whatever the capitals and numbers. `cape_01` and
`LongCape` have the word Cape, and `Escape` does not.

| In the file | It becomes |
|---|---|
| A mesh called Cloak or Cape | Cloth of wool, held where it is highest |
| One of those that lies on the body all over, or hangs in hundreds of loose pieces | It follows the bones, and the tool says why |
| Any other mesh | It follows the bones, as always |

Make the cloak a mesh of its own, as detailed as you like and seen from both sides, with the skin under
it left in. Make it one sheet and not a thick one: a cloak with an inside and an outside swings too, but
the two pull at each other. Weight it to the bones as you would without cloth. Its top 5 cm follow those weights at all
times, and the rest does from far away. Thrum moves a coarse net of points, and the drawn cloak follows that.
`thrum cloth person` prints what was found:

```text
part   from  held by          points  far  fabric
CLOAK  mesh  chest, top 5 cm  227     101  WOOL, by its name
```

`points` is how many move it, and `far` how many it starts with as it comes into view.

- **Model it as it hangs on somebody who stands.** A point that the file has close to the body, or in it,
  may stay that close. Everything else keeps 2 cm off the skin.
- **The limbs are found from the body.** Each joint that carries skin is a limb, as thick as what it
  carries, so there are no shapes to place by hand. Past 32 of them the smallest, such as fingers, count as
  part of what they hang from.
- **Leave it open in front,** or wide enough for a stride. Cloth passes through itself.

The template's `assets/person.py` writes a cloak as a sheet of points. Change its hoops, run the script,
and the running game shows the new cut.

## Good to know

- **The same picture twice.** Played again or captured at a tick, a cloak hangs in the same folds. On
  another kind of device the body's pose is rounded another way, so after a few seconds the folds differ.
- It stands still in a pause, and goes along when `at.teleport(point)` puts its wearer elsewhere.
- **When the camera cuts** to somebody who runs, their cloak already streams.
- It feels at most 0.6 g of a character's start, stop or turn. Characters in games turn faster than people
  can, and a cloak that felt it all would fly over their shoulders.
- **It follows the bones** while its wearer is small in the picture, and while a clip has the whole body.
  It swings again after that from the shape it has in the wearer's gait.
- A cloak costs about a fifth of a millisecond a tick on an M3 Max, on the Mac and in Chrome, for every
  figure near the camera that wears one. Give it to a few heroes and not to a crowd.
- A game whose models have no cloth carries none of its code.

What it does not do yet: skirts, hair, straps and flags, other fabrics, wind, cloth on a model without
legs, and cloth that a rule can touch.

## Test that it stays outside the body

`game.screen().cloth(entity, part)` reads how a cloth hung in the last picture, with no window. Each
cloth is a constant in the module of its model. A cape beside a clip called Cape is `CAPE_CLOTH`, and
`thrum cloth` prints the name:

```rust
use thrum::{ClothLook, TestGame, prelude::*};

mod art;

fn stays_out_of_the_legs(game: &mut TestGame, hero: Entity) -> Result {
    for _ in 0..60 {
        game.step()?;
        game.screen().picture(true)?;
        let cloak: ClothLook = game.screen().cloth(hero, art::person::CLOAK).expect("the hero wears it");
        assert!(cloak.inside < 0.03 && cloak.stretch < 0.3, "{cloak:?}");
    }
    Ok(())
}
```

Call it after each `game.steer(Walk::GO, vec2(0, 1))`, with a few hard turns and a stop among them. The
constant is a `ClothPart`, and a `ClothLook` has:

| Field | What it says | The template's cloak |
|---|---|---|
| `inside` | How far its deepest vertex is inside a limb, in metres, and `limb` which one. The edge that the bones hold does not count. At up to 2 cm next to none of the body shows | Under 0.5 cm in a run, up to 1.9 in quick turns and on steps |
| `stretch` | How much longer its threads are than in the file, as a share. One in twenty is stretched further, mostly over a shoulder | 0.01 standing, 0.08 in a run, up to 0.22 when turned about three times a second |
| `lowest` | Where its lowest vertex hangs, in the scene | 0.3 m over the floor |
| `points` | How many move it | 227 |

## When it looks wrong

| What you see | Usual cause |
|---|---|
| It does not swing | `thrum cloth` says why. Its mesh is not named Cloak or Cape, it lies on the body all over, or the model does not walk as a `Figure`: that takes a clip called Idle and one such as Walk. |
| It looks strained or lumpy | It has an inside and an outside. Leave one sheet, seen from both sides. |
| It stands off the body at the shoulders | The file has it further out there. It is held as it is in the file for its top 5 cm. |
| A knee shows through | The skin under it was taken out, so the limb was found too thin. Leave the skin in. |
| It hangs like a board | It is narrow, or closed in front. Give it a wider hem. |
| It snaps when a clip begins | A clip that has the whole body has the cloak too. |
