# Walking crowns

The [editable crown master](crowns.json) describes two trees in right-handed Y-up metres, with each
trunk pivot on the local ground plane. A tier lists height at the trunk, length, pitch control,
breadth and the individual bough azimuths. Each tree has its own tier schedule, lean, palette and
seed. Neither tree is a resized copy of the other.

The [Blender background recipe](bake.py) expands four variations of the 3D shoot, secondary forks
and needles into each tree. It projects depth-tested colour
and coverage from the 3D needle and shoot geometry, rather than painting branch fans.
The close spruce keeps each lateral shoot's relative depth and orientation. Two tightly
clipped layers per shoot retain parallax and build the overhanging bough from within.
Short, turned packets cover the inner bough, while an offset outer packet carries the airy
extension. The shoulder fir keeps one paired projection per complete bough and broader
gaps between the upturned tiers. It uses fewer than one sixth of the close spruce's
cutout triangles. Both representations of each tree retain the same woody geometry
and branch transforms.
For this two-tree audition the remaining trees, controls, shadow paths and environment are unchanged.

Each cutout texture uses the cooker's `.cutout.png` mip path. The default RGB is filled even outside
coverage so texture filtering does not pull in black. UV0 resolves a paired linear RG mask at mip
zero. Bough weights are authored at 16 steps in each channel. Opaque foliage uses one padded texel
slot per pair, while the cutout atlas stores the same pairs along its axial coordinates. Both arms
share a zero-weight contact plane on the wood. Trunk UVs follow the continuous bark
and read the broad bend from the left half of the same wind atlas. The branch half
keeps padded 16-step slots. The generated landmark document identifies a wood
root and two contrasting needle tips with coordinates, UVs and expected mask bytes.

## Clean restore

The asset source is the recipe and master in Git. The scenery and draw path for the audition are
at the retained VEGETATION checkpoint. Use that checkpoint with the provided patch. Do not merge
its renderer from FOREST-ASSETS. If the checkpoint is no longer in the local object store,
unbundle the retained audition checkpoint in the WP4 evidence directory before building.
From the Thrum root:

```sh
p="$PWD/examples/v1-game/assets/forest-crowns-source"
work="$PWD/tmp/forest-crowns"
mkdir -p "$work"
git worktree add --detach "$work/audition" d8f9af0579a8
git -C "$work/audition" apply --index "$p/walking-stand.patch"
git -C "$work/audition" commit -m 'FOREST-ASSETS WP4: Audition restored walking crowns'
(
  cd "$work/audition"
  cargo build --locked --offline --release -p v1-game -p thrum-cook --features v1-game/proving
  sh examples/v1-game/web/build.sh --proving
)
for target in mac-metal chrome-webgpu; do
  python3 -B "$p/restore.py" --checkpoint "$work/audition" \
    --cooker "$work/audition/target/release/thrum-cook" \
    --target "$target" --output "$work/$target"
done
```

The restore refuses an existing staging directory, a changed checkpoint asset or a mismatch
against the [selected target pins](walking-crown-pins.json). It writes one generation-1 store per target and a JSON receipt. The receipt includes
the cooked UV0 and exact linear mask texel for each landmark, the complete source inventory and
the portable products shared by both targets.

## Reproduce the submitted-output audition

From the audition worktree, use the checkpoint's `scripts/prove_vegetation_stand.py run` with
`--take fixed-still --take walk-still`, `--target <target>`, and `--store` set to that target's
fresh store. Supply the release binary for Metal with `--binary target/release/v1-game`, or
`--web-root target/v1-game-web-proving` for hardware Chrome. Wrap just the native run in the
`gpu` lock and the browser run in the `chrome` and `gpu` locks. The capture records 1280 × 720
SDR at the checkpoint's 17.28 solar hour, using still wind, the original walking orbit and the
portable cutout draw. Browser UI and display composition are not evidence.

See the [redistribution and recovery record](../../../../docs/provenance/FOREST-ASSETS.md) and
the [walking-height delivery](../../../../docs/plans/FOREST-ASSETS/DESIGN.md#walking-height-crown-delivery).
