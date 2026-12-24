# Forest herd delivery (WP6)

A buck, a hind and a hawk that ANIMATION's rig can pose: walking, trotting, galloping, grazing,
drinking, bedding down and getting up, and perching, taking off, flying and landing. Everything here
is authored for Thrum as code under the repository's MIT licence. It uses no library bytes, no
generated task and no credential.

[`herd.json`](herd.json) describes the delivery: clips, strides, feet, chains, activities, the contacts
authored by hand with their reasons, and the candidates left out for their rights.
[`herd-pins.json`](herd-pins.json) pins it.

| File | Holds |
|---|---|
| `deer_motion.py`, `hawk_motion.py` | Skeletons, every clip, and the rig sources the cooker reads |
| `deer_form.py`, `form.py` | The deer's body as one sculpted form, muscle and bone under the skin, and the distance field it is built in |
| `deer_skin.py`, `hawk_skin.py` | Skin weights, fur, features and painted coats; the hawk's form |
| `rig.py`, `sculpt.py` | Pose maths; mesh, fur, unwrapping, painting and `.blend` tools |
| `glade.py` | The ground, pool, grass, spruces and snags of the audition |
| `build_herd.py`, `verify_herd.py`, `restore.py` | Blender entry, checks, and the clean restore |

## The deer's coat

Each deer wears about 30,000 blades of fur over a body of about 28,000 triangles. A blade is one triangle that
moves with the skin under its root and its tip, so the coat stays on skin that folds or stretches. Together they
break the outline; the paint carries the markings and the light that catches raised muscle.

## What the rig holds

- **Deer** (`herd/deer/locomotion`): the default set is exactly idle, walk, trot and gallop. The
  activities are graze (loops), drink, lie-down (then lying) and get-up. There is no turn on the spot, so
  a deer turns by walking an arc.
- **Hind** (`herd/hind/skin`): her own skin on the deer's skeleton. Drawn at 0.6 she is the fawn-sized hind.
- **Hawk** (`herd/hawk/locomotion`): perched, take-off (then flap), flap, glide and land (then perched). The
  world moves its root: its feet leave the perch 0.42 s into take-off and meet it 0.80 s into land.

The cooker finds every stride, contact and matching phase from the clips, except the contacts of
lie-down and get-up, which `herd.json` lists with the reason.

`verify_herd.py` holds the poses to what a deer does: a foreleg stays within 15 degrees of straight while it carries
weight, a planted hoof does not slip, and the flank never covers a bedded thigh.

## Restore

```sh
cargo build --locked --release -p thrum-cook
for target in mac-metal chrome-webgpu; do
  python3 -B examples/v1-game/assets/forest-herd-source/restore.py \
    --cooker target/release/thrum-cook --target "$target" --output "tmp/forest-herd-$target"
done
```

This runs Blender 5.2.3 LTS, cooks a fresh store, runs every check in `verify_herd.py` and compares the
generation root, each product and each source with the pins. Two builds on one machine give the same bytes.

The earlier [WP3 delivery](../forest-fauna-source/README.md) restores to its own pins with the recipes and
cooker of its own commit. ANIMATION WP13 has since changed how the cooker packs skin normals, so today's
cooker gives WP3's skins other bytes:

```sh
mkdir -p tmp/wp3 && git archive ead990baa | tar -x -C tmp/wp3
(cd tmp/wp3 && CARGO_TARGET_DIR="$PWD/target" cargo build --locked --release -p thrum-cook &&
  python3 -B examples/v1-game/assets/forest-fauna-source/restore.py --cooker target/release/thrum-cook \
    --target mac-metal --output out-mac-metal)
```

## See it in the lit scene

On the Mac, `thrum mcp` opens it off-screen: `start` with `folder` `examples/clearing` and `options`
`{"THRUM_FAUNA": "1", "THRUM_ASSET_STORE": "tmp/forest-herd-mac-metal/store"}`, set `clearing.shot` and
`clearing.sample`, and take a picture. In hardware Chrome:

```sh
THRUM_FAUNA=1 THRUM_SCENE_ASSETS="$PWD/tmp/forest-herd-chrome-webgpu/delivery/source" \
THRUM_MIRROR_OUTPUT="$PWD/tmp/herd-chrome" node scripts/check_mirror_browser.mjs --case clearing
```

`THRUM_CLEARING_TAKES` picks takes by name. `examples/clearing/package_inspection.py` packages the output.
