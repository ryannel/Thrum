# Forest ground kit (FOREST-ASSETS WP7)

The forest floor kit: six ground materials and seven cover forms, with the 12 m audition patch the
proving ground draws as the `ground-kit-<view>` vegetation mode.

## Materials

Each material is one periodic 4096 × 4096 tile at 2 mm a texel, so it repeats every 8.192 m. `materials.py`
synthesises it from a pinned CC0 scan by height-blended random placements (offset and rotation) on a periodic
1.024 m lattice, then grades it to a measured forest-floor albedo. Products, per material:

- `textures/<name>-colour`: sRGB base colour.
- `textures/<name>-surface`: linear RGBA8; R and G the tangent normal X and Y in the detail slot's convention
  (+X along +U, +Y along +V), B the height for blending, A the perceptual roughness.

| Material | Scan (CC0) | Author |
|---|---|---|
| needle-litter | Poly Haven `forrest_ground_03` | Rob Tuytel |
| moss | ambientCG `Moss001` | ambientCG |
| damp-soil | Poly Haven `brown_mud_02` | Rob Tuytel |
| river-cobble | Poly Haven `ganges_river_pebbles` | Amal Kumar |
| granite-face | Poly Haven `lichen_rock` | Rico Cilliers |
| scree | Poly Haven `dry_river_pebbles` | Amal Kumar |

`inputs.json` pins every scan file by bytes and SHA-256 in the asset library
(`factory/environments/forest-floor/source/` and `factory/environments/forest-ground-kit/source/`).

## Cover forms

`cover.py` builds seven original low meshes (MIT): `hair-grass`, `woodrush` and `fescue` (three grass habits),
`wood-sorrel` (low herb), `bilberry` (shrub), `spruce-seedling` and `twig-cone-litter`. Each ships its mesh,
an sRGB colour texture and a linear branch-weight mask `textures/<form>-wind` (R stem sway, G tip motion,
both zero at the root). UV0 maps linearly to the (stem, tip) weight inside a padded region of the mask, so
weights interpolate along each blade. Every colour ramp starts from its root material's measured albedo,
so a plant has no ring where it meets the ground. Twig and cone litter lies on the ground and is static
(an all-zero mask).

## Audition patch

`patch.py` hand-places the 12 m patch: nine 4 m ground tiles baked at 2048 (1.95 mm a texel) from the six
materials at their 8.192 m repeat, a granite outcrop and boulder that bind `granite-face` directly, a litter
skirt, the cover forms at their auditioned densities in clumped colonies, the held views and the walk. The tiles
carry a soft contact darkening baked from the planted cover, so plants sit in shaded duff rather than on it. It writes
`assets/vegetation/ground-kit.json`, which `src/vegetation/ground_kit.rs` draws. The conifers around the
patch are proof context from `assets/vegetation`, not part of the kit.

## Restore and pins

```sh
python3 examples/v1-game/assets/forest-ground-kit-source/restore.py \
    --cooker target/release/thrum-cook --target mac-metal --output tmp/ground-kit-restore
```

`restore.py` verifies the scans, runs the three recipes in Blender 5.2.3 LTS into the empty `--output`,
stages the source with the context trees, cooks it, and writes `descriptor.json` (each material's products
and repeat; each form's mesh, mask, footprint, height, materials, auditioned density and mask landmarks) and
`restore.json`. It passes only if the scene equals `assets/vegetation/ground-kit.json`, the descriptor equals
the pinned one and the cooked root and products equal the target's pin in `ground-kit-pins.json`.
