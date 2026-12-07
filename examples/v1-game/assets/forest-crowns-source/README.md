# Walking crowns

The [editable crown master](crowns.json) describes two trees in right-handed Y-up metres, with each
trunk pivot on the local ground plane. A tier lists height at the trunk, length, pitch control,
breadth and the individual bough azimuths. Each tree has its own tier schedule, lean, palette and
seed. Neither tree is a resized copy of the other. The spruce also lists its bough clusters as axial
attachment, side sign, spread and vertical drop in normalized bough coordinates. Zero-based
`heavy_boughs` pairs select a tier and bough whose lower growth gets a deeper, wider interior.

The [Blender background recipe](bake.py) grows four variations of 3D boughs from curved shoots,
secondary forks and needles. It projects depth-tested colour and coverage from the needle geometry.
On the close spruce, each cutout pair represents one tightly clipped shoot at its own depth and
orientation. Several such shoots form a lobe, and lower lobes hang from selected old boughs.
The bake estimates shelter from neighbouring shoots in three dimensions before projecting each pair.
Younger distal needles carry lighter values so the dense bough body and lighter fringe read separately.
The shoulder fir groups several shoots in each cutout pair and leaves broader openings between its
upturned tiers. It uses fewer than one tenth of the close spruce's cutout triangles. Both representations
retain the same woody mesh, root pivot and principal axes for each tree.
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
fresh store. Create `tmp/` in that worktree and pass a fresh path under it, such as
`--output tmp/walking-crown-takes`. Supply the release binary for Metal with
`--binary target/release/v1-game`, or `--web-root target/v1-game-web-proving` for hardware Chrome.
Wrap just the native run in the `gpu` lock and the browser run in the `chrome` lock.
For each native take, run `python3 scripts/capture_v1_runtime.py --output <take-folder> --finalize`
outside the lock to unpack the submitted frames and make the elapsed preview.

The capture records 1280 × 720 SDR at the checkpoint's 17.28 solar hour, using still wind,
the original walking orbit and the portable cutout draw. Browser UI and display composition
are not evidence. Compare the generation-1 root in the target identity with the restore receipt
before inspecting the fixed view and 1× walk.

See the [redistribution and recovery record](../../../../docs/provenance/FOREST-ASSETS.md) and
the [walking-height delivery](../../../../docs/plans/FOREST-ASSETS/DESIGN.md#walking-height-crown-delivery).

## Version 2 for the backlit grove (WP5)

The [revised fir master](shoulder-fir-v2.json) keeps the original stem and pivot.
Its new tier schedule spaces the older boughs unevenly. An asymmetric fork near the
middle has two separately pitched, drooping limbs. Each limb's wood, opaque
needles and local cutout groups are placed on the same curved axes. The two
limbs also supply the contrasting tip samples in the restore receipt. The
WP4 spruce, bark and bark mask are unchanged, as are the original WP4 and
trail-to-skyline pins and restores.

The [version-2 pins](walking-crown-v2-pins.json) identify complete portable
publications for Mac Metal and hardware Chrome WebGPU. Restore them from a clean
checkout of the exact grove rather than applying the WP4 audition patch there.
The grove already binds the crown products and records the existing material,
plantings and camera. The restore checks those inputs against the pinned grove
and compares the full product inventory, source hashes and cooked UV0 samples
with the selected target pin.

If the unmerged grove is no longer in the local object store, recover its
[12 KiB incremental bundle](../../../../.orchestrate/evidence/FOREST-ASSETS/WP5/grove-34c61cd0c.bundle)
with `git bundle unbundle`. The bundle needs its base `d4ed42525ba1` from Thrum.

From the Thrum root, with the recorded Blender toolchain and retained cooker:

```sh
p="$PWD/examples/v1-game/assets/forest-crowns-source"
work="$PWD/tmp/walking-v2"
mkdir -p "$work"
git worktree add --detach "$work/grove" 34c61cd0c62e
git worktree add --detach "$work/cook" d8f9af0579a8
(
  cd "$work/cook"
  cargo build --locked --offline --release -p thrum-cook
)
for target in mac-metal chrome-webgpu; do
  python3 -B "$p/restore_walk_v2.py" --checkpoint "$work/grove" \
    --cooker "$work/cook/target/release/thrum-cook" \
    --target "$target" --output "$work/$target"
done
(
  cd "$work/grove"
  cargo build --locked --offline --release -p v1-game --features proving
  sh examples/v1-game/web/build.sh --proving
  mkdir -p tmp
)
```

From the grove, run `scripts/prove_vegetation_stand.py run` with
`--take fixed-still --take walk-crosswind` and the corresponding version-2 store.
Use `--binary target/release/v1-game` for Metal and
`--web-root target/v1-game-web-proving` for Chrome, with a new output under the
grove's `tmp/`. Use the same capture locks and native finalize command as above.
The replay keeps the fixture's 17.28 solar hour, 1280 × 720 extent, cutout
material, focal roots and orbit. Compare the drawn publication in both takes
with the target's restore receipt. The 4.8 and 5.6 s views show the turn,
and 7.6 s is after the camera settles. VEGETATION still owns wind, shadow and
stand-cost qualification.
