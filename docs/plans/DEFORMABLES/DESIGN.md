# Deformables: cloth that hangs on somebody and stays out of them

`thrum-deformables` moves the points of a cloth: a cloak that hangs from its wearer's chest, streams when they run and
settles when they stand. [The book's page](../../sdk/cloth.md) is what a game maker reads, and
[the design for cloth](../next/cloth.md) has the numbers behind each choice and what comes next: other clothes, flags, and
cloth that rules can touch, which is another solver.

General terms are in [the glossary](../GLOSSARY.md). It computes in
[the rules profile](../SIM-2D/DESIGN.md#the-rules-profile), so one recorded run ends on one digest on every machine, though
no rule sees cloth and no world holds it. In a game the wearer's pose is each platform's own floating point: the same run
shows other folds in Chrome than on the Mac after a few seconds.

## The shape

- **`Net`** (`src/net.rs`) is what the cook makes of a mesh: points, the lengths between them, the ways across a fold, leashes
  to the nearest held point, faces, the held points and how close each point may come to each limb.
- **`Wearer`** (`src/cloth.rs`) is how its wearer stands at a tick: how far it went, its limbs, where it takes the held
  points, the wind and the floor. A **`Limb`** (`src/limb.rs`) is a cone with round ends.
- **`Cloth::step`** brings the points through a tick in sub-steps of 1/480 s, or 1/240 s for the coarse net: fall and air,
  held points, each length once, leashes, then out of the limbs and off the floor. Speeds come from the places.
- **`Cloth::frames`** gives the affine move of the cloth round each point, which draws a detailed mesh with a coarse net.

`thrum-cook` finds the cloth, the limbs and the two nets (`crates/thrum-cook/src/cloth.rs`) and writes a `ClothRig`
(`crates/thrum-asset/src/animation/cloth.rs`). `thrum_animation::cloth::Worn` is one on one body: it puts the rig on the
body's pose at each tick. The figure host steps it (`crates/thrum/src/game/figures/cloths.rs`), and `thrum-asset-gpu` draws
the points' frames as more joints of the wearer's own skin.

## Decisions that bind

- **Points and lengths, many sub-steps, one pass each** (XPBD). It is cheap, it cannot blow up, and a cloak carries nothing.
  Under a load lengths solved one by one never come to rest, so cloth that carries things needs
  [the rules' sheet](../next/cloth.md#the-rules-sheet).
- **Ticks move it and never pictures.** A picture draws between the last two ticks. So a capture repeats, a pause holds, and
  60 or 120 pictures a second show the same folds.
- **Places are from where the wearer stands, along the world's axes.** A cloak a kilometre away hangs as still as one at the
  origin, and a wearer put elsewhere takes it along by doing nothing.
- **What a wearer does beyond 6 m/s² and one turn a second is not felt.** Characters in games start and turn harder than
  people can. With twice that, a runner's cloak still flew over the shoulders inside out for half a second.
- **What the cook cannot make a net of follows the bones.** A name never costs a game its model, and `thrum cloth` and the
  cook's notes say why.
- **Faces keep out of limbs as well as points.** Points alone let a knee through between them.
- **A point that the file has close to a limb may stay that close to it.** Else fat limbs push a cloak off the shoulders.
- **The held part lies on the body as in the file.** Its points' frames are the bones' own, so free cloth beside it cannot
  tip the collar into the neck.
- **Slow points come to rest, and they do so after the lengths have pulled.** Before them, the pull went on creeping by 5 mm a
  second.

## Known limits

- It passes through itself, through other cloth and through everything that is not its wearer or the floor.
- A tick in which a limb jumps far pushes cloth as far. Bodies that are put elsewhere go on in their stride for that reason.

`scripts/deformables_conformance.py` wears both nets through one recorded run of poses
(`examples/deformables-run/tests/fixtures/cloak.bin`) and compares the digests, tick by tick, on the Mac, in Chrome and on the iPhone
simulator. `costs` times them. `tests/cloth.rs` holds the kernel's own tests, and `crates/thrum-animation/tests/cloak.rs`
those of the template's cloak on its person.
