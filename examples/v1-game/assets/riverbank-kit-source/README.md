# Riverbank kit

This is FOREST-ASSETS WP1's recipe and exact delivery for the forest floor, a mossy rock and deadwood.
The consumer contract is metres, +Y up, and the intended ground plane at local `y = 0`. Place both props
at unit scale at the bank surface; do not use automatic lowest-vertex placement. Footprint geometry below
the plane is intentional. The retained floor scans cover 2 × 2 m for needles, 0.45 × 0.45 m for moss,
1.3 × 1.3 m for gravel and 3 × 3 m for settled leaf litter.
Each prop carries its own scan UVs.

[Provenance and recovery inputs](../../../../docs/provenance/FOREST-ASSETS.md#riverbank-kit) ·
[Input byte pins](kit.json) · [Cooked delivery](delivery.json) · [Proof scene and materials](audition.json)

## Restore a local delivery

Run from the root with the owner's local asset library available. The runtime has no library dependency.
With Python 3.15.2, FFmpeg 9.0.2 and Blender 5.2.3 LTS, the restore tool stages hash-checked inputs, rebuilds the meshes, and cooks into a fresh store. A strict restore
refuses any difference from the selected source and cooked bytes. It opens both fresh and reused cooked
publications with the runtime's HEAD and manifest reader before switching the atomic two-target selector.
Existing accepted stores are never edited in place.

```sh
kit=examples/v1-game/assets/riverbank-kit-source
work=tmp/riverbank-kit
library=/Users/ryannel/Workspace/asset-library
cargo build --release --locked --offline -p thrum-cook
python3 "$kit/stage.py" --library "$library" --staging "$work/restored"
python3 "$kit/publication_proof.py" --library "$library" \
  --restored "$work/restored" --output "$work/rejections"
```

To also exercise retention, add `--prior /path/to/earlier/restored-kit` to the proof. A prior
restore at commit `f008079f32f5` supplies the previous root. The proof copies both deliveries before
damaging only the inactive one, then opens the still-selected manifest after each refusal and after
a successful undamaged retry.

Read `accepted.json` in the staging directory for the two exact target pins. Both targets use the same
generation-one root containing the available texture profiles. Native Metal and Chrome resolve the profiles
their devices support. The floor labels are `bank-floor`, `floor-colour` and `floor-normal`, with corresponding
`bank-rock` and `bank-deadwood` meshes and material products. The `bank-floor-close` mesh and its baked `floor-close-colour` and `floor-close-normal` pair
show the transitions over the contextual bank. Place `bank-floor-loose` with that close floor at the
same origin and unit scale. It carries curled litter, needle sprays and fine gravel that sit in the
actual floor triangles, with `floor-loose-colour` as its matte material. The large gravel scatter, stand,
ground cover and loose branches are proof context only. [The proof scene](audition.json) shows the
binding and its constant roughness factors. TERRAIN owns the integrated bank, water and final ground composition.

## Repeat the submitted views

The [audition patch](audition.patch) substitutes the asset recipe in the existing V1 cooked valley only for
these builds. It also lets the existing Chrome T2 driver serve the already restored read-only store on localhost.
It shrinks the diagnostic grid to 32 rows, with all of it below the bank. It does not change ordinary
checkout behavior, render passes or shaders. Apply it in a clean local worktree,
then remove it when the audition is finished.

```sh
git apply "$kit/audition.patch"
cargo build --release --locked --offline -p v1-game
sh examples/v1-game/web/build.sh --proving
python3 "$kit/routes.py" "$work/routes"
root=$(jq -r '.cooked.root' "$kit/delivery.json")
store="$work/restored/deliveries/$root/store"
```

Use the Mac GPU lock for Mac runs and the Chrome lock for browser runs. For each of `morning` and `grazing`,
the matching route and parameter files hold the same light and share the same 1.66 m walking camera.

```sh
light=morning
python3 "$ORCHESTRATE_SCRIPT" lock gpu -- python3 scripts/capture_v1_runtime.py \
  --binary target/release/v1-game --case checkpoint --mode fixed --recipe portable --extent 1280 720 --overlay off \
  --params "$work/routes/$light.params.json" --store "$store" --output "$work/mac-$light-fixed"
python3 "$ORCHESTRATE_SCRIPT" lock gpu -- env THRUM_CAPTURE_ENCODING=raw python3 scripts/capture_v1_runtime.py \
  --binary target/release/v1-game --case route --mode realtime --admission wait --recipe portable --extent 960 540 \
  --params "$work/routes/$light.params.json" --route "$work/routes/$light.mac-route.json" \
  --store "$store" --output "$work/mac-$light-realtime"
mode=fixed
python3 "$ORCHESTRATE_SCRIPT" lock chrome -- node scripts/capture_v1_browser.mjs \
  --scene day --mode "$mode" --overlay off --web-root target/v1-game-web-proving \
  --route-file "$work/routes/$light.fixed.json" --riverbank-store "$store" \
  --output "$work/chrome-$light-$mode"
python3 scripts/package_v1_browser.py --output "$work/chrome-$light-$mode"
```

For Chrome realtime, set `mode=realtime`, select `$light.route.json` and add `--retain-raw on` to defer encoding until after capture. Restore the audition with
`git apply -R "$kit/audition.patch"`. The native realtime wait policy preserves readbacks
for visual inspection, not frame cadence or observer-cost measurements.
