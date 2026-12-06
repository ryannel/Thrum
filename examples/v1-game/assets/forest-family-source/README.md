# Trail-to-skyline plant family

WP2 adds reduced geometry, a woodland fern, the far-view colour and data atlases, and the octahedral view table to
the accepted WP4 close spruce and shoulder fir. The previous walking root and every existing crown
product are checked before the new family is pinned. The two targets deliberately use the portable
products. No absolute library path is needed for either target's delivery.

[Exact family pins](family-pins.json) · [Crown view table](crown-views.json) ·
[Redistribution and source record](../../../../docs/provenance/FOREST-ASSETS.md#trail-to-skyline-plant-family)

## Restore

From the repository root, in a shell with Blender 5.2.3 LTS, the repository toolchain, and FFmpeg
available for capture packaging:

```sh
repo="$PWD"
family="$repo/examples/v1-game/assets/forest-family-source"
work="$repo/tmp/forest-family"
mkdir -p "$work"
git worktree add --detach "$work/audition" d8f9af0579a8
(
  cd "$work/audition"
  git apply "$repo/examples/v1-game/assets/forest-crowns-source/walking-stand.patch"
  git apply "$family/audition.patch"
  git add -u
  git commit -m 'FOREST-ASSETS WP2: Restore the forest-family audition'
  cargo build --locked --offline --release -p v1-game -p thrum-cook --features v1-game/proving
  sh examples/v1-game/web/build.sh --proving
)
for target in mac-metal chrome-webgpu; do
  python3 -B "$family/restore.py" --checkpoint "$work/audition" \
    --cooker "$work/audition/target/release/thrum-cook" \
    --target "$target" --output "$work/$target" --proof
done
```

A strict restore requires an empty destination. It writes the publication under `store/`
and, after comparison with the selected pins, an accepted `restore.json` receipt. The receipt binds
the HEAD to the view-table SHA-256 and exact mesh, texture and mask products. Stage the matching
`crown-views.json` beside the publication. It is an admitted companion file, not a texture or an
arbitrary JSON file the cooker pretends to support. Do not copy the optional `proof-store/` to a
game. Keep the prior selection until the new delivery restores.

The full and reduced geometry share their trunk and wind mask. The reduced recipe groups
original needles by their attachment and tip in five-centimetre object-space cells. It
keeps the longest blade and the one with endpoints farthest from it in each group, and
preserves the two named branch tips intact. Removing overlapping needles this way keeps
sparse sprays and their openings without widening blades. The full needles and wood supply all 18 views. The 32 oriented
triangles are the faces of the subdivided octahedron. Adjacent faces share exact view indices
even at the fold. Each atlas tile is 256 × 256 plus a four-texel guard. RGB is source albedo,
not shaded output. Coverage is estimated from four offset BVH samples per texel with a center
ray retained for fine features and preferred when choosing depth. When the center misses,
the first covered offset samples supply the nearest surviving depth and its surface normal.
The decoded position is on the nominal centre ray, so offset samples can introduce up to
0.27 texel lateral error per axis. The retained bough landmarks require a center hit.
The visible-side normal uses the source triangle's winding and the foliage material's
front-face lift. It is not automatically flipped toward the eye.
Data is linear and must be sampled coverage-aware at the base level. Do not average its
depth/normal mips across disocclusions. Sample only inside each tile's declared rectangle.

## Repeat the submitted views

The [audition patch](audition.patch) only changes the retained proving ground. The same
camera and lighting controls run on Mac Metal and hardware Chrome. The baked arm materializes
covered texels from the **cooked** colour and data pair into tiny fixed-view quads.
It submits the decoded depth and normal to the existing lit foliage draw with the same
roughness as the other arms. The full trees remain in the Sun pass only while the
baked texels supply their visible surfaces. This fixes the source occlusion across
the full/baked comparison, so the change in light on the rendered surface can be
judged independently of the shadow representation. It does not qualify parallax outside the selected view,
shadow reconstruction, view interpolation, motion, wind, reflections or runtime cost.
VEGETATION owns the production consumer.

To repeat the private rejected-crown comparison, first copy one `proof-source/` into a fresh
scratch directory. Use `node "$family/rejected_control.mjs" <local-asset-library> <copy>` and
compare its printed input inventory with [the pinned original bytes](rejected-inputs.json).
Cook the copy into another fresh store. Pass that store as `--control-store`; it is not part
of the admitted family and must stay local. The control substitutes the static mid-profile
Douglas fir at the same planting and matched height. It preserves geometry, normals, bark
and needle colour, translates the alpha cutoff, and omits the original renderer’s
snow, wind, normal mapping and screen-door crossover. It compares crown form, not the
historical transition artifact.

From the audition worktree, use the appropriate lock for each run. Repeat with
`target=chrome-webgpu` and `resource=chrome` for the other target. The optional
`--take` flag limits a run to named shots.

```sh
cd "$work/audition"
mkdir -p tmp
target=mac-metal
resource=gpu
python3 "$ORCHESTRATE_SCRIPT" lock "$resource" -- caffeinate -d -i \
  python3 -B "$family/capture.py" run --target "$target" \
  --output "tmp/$target" --store "$work/$target/proof-store"
python3 -B "$family/capture.py" retain --target "$target" \
  --output "tmp/$target" --store "$work/$target/proof-store" --evidence "$work/$target-views"
```

To compare the decoded normal and depth with a fresh ray into each restored full master:

```sh
/opt/homebrew/bin/blender --background --factory-startup --threads 1 --python-exit-code 1 \
  --python "$family/audit_master.py" -- "$work/mac-metal" "$work/master-audit.json"
```

Keep full, reduced and baked arms at the same planting, camera and light. The east and west
takes use 07:36 and 16:24 solar time, so solar elevation is held and the east-west component
reverses. The 15:00 trail take uses an elapsed walking camera with still wind. Capture cadence is
not a performance result.
