# Forest fauna delivery (WP3)

Original, Thrum-authored editable masters, Blender 5.2.3 LTS build/retopology/rigging/bake recipes,
named clips, and exact portable pins for the adult woodland deer buck and woodland red-tailed hawk.
All delivered assets are MIT-licensed under the repository licence with zero external library bytes,
zero Tripo tasks, zero service credentials, and zero rights-limited candidates in either deliverable
closure (`mac-metal` or `chrome-webgpu`).

## Convention and named clips

- Coordinate frame: right-handed, +Y up, +X forward, metres.
- Root convention: `in_place` (root X/Z and ground heading stay fixed; vertical heave and body pitch/roll remain local; world translation and heading belong to the scene driver).
- **Woodland Deer Buck (`deer`)**: 29 joints (3-segment hindlegs, flat-sole hooves, welded mandible, pinned Laplacian-smoothed skinning), 8,711 vertices, 16,640 triangles, 1024×1024 sRGB `deer_coat.png` + 1024×1024 linear `deer_coat_normal.linear.png`.
  - Standalone clips (all bound to `deer/skeleton`, exact 60 Hz loop cadence without duplicate closing frames): `deer_idle/clip` (2.4 s, 144 frames), `deer_walk/clip` (1.4 s, 84 frames, 0.46 m stride, 0.68 stance duty, `0.553 mm` engine-sampled loop-wrap slip), `deer_drink/clip` (4.4 s, 265 frames, muzzle at `0.097 m`, welded mandible sipping up to `9.15°`, braced foreleg carpus `>= 146.14°`, `0.00059 m` max hoof sole error).
  - Continuous audition timeline: `deer/clip` (8.6 s, 516 frames: idle → staggered 4-beat grounded walk with `>= 2` planted hooves at every frame → smooth brake/settle → drink, `<= 11.52°/frame` max joint step, `<= 3.063×` max edge stretch).
- **Woodland Red-Tailed Hawk (`bird`)**: 23 joints, 8,446 vertices, 14,894 triangles, 1024×1024 sRGB `bird_plumage.png` + 1024×1024 linear `bird_plumage_normal.linear.png`.
  - Standalone clips (all bound to `bird/skeleton`, exact 60 Hz loop cadence): `bird_takeoff/clip` (1.8 s, 109 frames: flush flank-folded perched wings `0.1824 m` deformed width, `y in [0.1604, 0.3391] m`, rear `max_y = 0.2832 m` over dark-umber dorsal rump → crouch → slerp wing unfold → launch beats), `bird_flap/clip` (0.7 s, 42 frames, `1.2591 m` peak span with solid cambered secondary web, slotted primary tips, flush flight leg tuck, and `<= 3.292×` max flight edge stretch), `bird_glide/clip` (2.0 s, 120 frames, `1.2519 m` soaring wingspan with overlapping fanned rufous tail).
  - Continuous audition timeline: `bird/clip` (8.6 s, 516 frames: takeoff → 4 wingbeats → smooth 0.50 s level-out → soaring glide, `<= 10.16°/frame` max joint step).

## Clean local restore

From the repository root, without any service credential or external asset library:

```sh
cargo build --locked --offline --release -p thrum-cook
for target in mac-metal chrome-webgpu; do
  python3 -B examples/v1-game/assets/forest-fauna-source/restore.py \
    --cooker target/release/thrum-cook \
    --target "$target" \
    --output "tmp/forest-fauna-$target"
done
```

`restore.py` refuses an existing staging directory, runs Blender 5.2.3 LTS (`--background --factory-startup --threads 1`)
to generate the editable `.blend` masters, validated glTF 2.0 exports, PBR textures, and `.thanim` clips, cooks
a fresh generation-1 store with `thrum-cook`, runs `verify_fauna.py` (root convention, footing/jaw/wing geometry,
and skeleton/clip binding checks), and verifies every product hash and generation root against `fauna-pins.json`.

## Reproduce the T2 lit animation audition

The patch belongs to the tree that recorded the audition, so check that tree out.

```sh
git worktree add --detach tmp/forest-fauna-audition 5e77a22a3
git -C tmp/forest-fauna-audition apply --index examples/v1-game/assets/forest-fauna-source/audition.patch
(cd tmp/forest-fauna-audition && cargo build --locked --offline --release -p fauna-clearing)

# Mac Metal (under gpu lock)
THRUM_ASSET_STORE="$PWD/tmp/forest-fauna-mac-metal/store" \
THRUM_CLEARING_INSPECT="$PWD/tmp/forest-fauna-metal-raw" \
  tmp/forest-fauna-audition/target/release/fauna-clearing
python3 -B examples/v1-game/assets/forest-fauna-source/package_audition.py \
  metal tmp/forest-fauna-metal-raw .orchestrate/evidence/FOREST-ASSETS/WP3/mac-metal

# Hardware Chrome WebGPU (under chrome lock)
(cd tmp/forest-fauna-audition && \
  THRUM_SCENE_ASSETS="$PWD/../../tmp/forest-fauna-chrome-webgpu/source" \
  THRUM_MIRROR_OUTPUT="$PWD/../../tmp/forest-fauna-chrome-raw" \
  node scripts/check_mirror_browser.mjs --case clearing)
python3 -B examples/v1-game/assets/forest-fauna-source/package_audition.py \
  chrome tmp/forest-fauna-chrome-raw .orchestrate/evidence/FOREST-ASSETS/WP3/chrome-webgpu
```
