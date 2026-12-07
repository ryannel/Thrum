# Forest fauna delivery (WP3)

Original, Thrum-authored editable masters, Blender 5.2.3 LTS build/retopology/rigging/bake recipes,
named clips, and exact portable pins for the adult woodland deer buck and woodland red-tailed hawk.
All delivered assets are MIT-licensed under the repository licence with zero external library bytes,
zero Tripo tasks, zero service credentials, and zero rights-limited candidates in either deliverable
closure (`mac-metal` or `chrome-webgpu`).

## Convention and named clips

- Coordinate frame: right-handed, +Y up, +X forward, metres.
- Root convention: `in_place` (root X/Z and ground heading stay fixed; vertical heave and body pitch/roll remain local; world translation and heading belong to the scene driver).
- **Woodland Deer Buck (`deer`)**: 27 joints, 7,032 vertices, 12,152 triangles, 1024×1024 sRGB `deer_coat.png` + 1024×1024 linear `deer_coat_normal.linear.png`.
  - Standalone clips (all bound to `deer/skeleton`): `deer_idle/clip` (2.4 s loop), `deer_walk/clip` (1.4 s loop, 0.46 m stride, 0.68 stance duty), `deer_drink/clip` (4.4 s cycle with muzzle at water height `0.0672 m`, jaw sipping up to `17.76°`, and `0.0000 m` hoof sole error).
  - Packed audition timeline: `deer/clip` (`idle` 0.0–2.4 s, `walk` 2.4–3.8 s, `drink` 3.8–8.2 s).
- **Woodland Red-Tailed Hawk (`bird`)**: 23 joints, 7,995 vertices, 12,968 triangles, 1024×1024 sRGB `bird_plumage.png` + 1024×1024 linear `bird_plumage_normal.linear.png`.
  - Standalone clips (all bound to `bird/skeleton`): `bird_takeoff/clip` (1.8 s: perched folded width `0.2403 m` → crouch → wing unfold → launch beats), `bird_flap/clip` (0.72 s loop, `1.2398 m` peak span with wrist-folded upstroke), `bird_glide/clip` (2.0 s loop, `1.2452 m` soaring wingspan with splayed primaries).
  - Packed audition timeline: `bird/clip` (`takeoff` 0.0–1.8 s, `flap` 1.8–2.52 s, `glide` 2.52–4.52 s).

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

```sh
git worktree add --detach tmp/forest-fauna-audition HEAD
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
