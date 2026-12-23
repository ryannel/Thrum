# Forest asset provenance

## Walking crowns

Thrum authored the close spruce and shoulder fir for the walking-height proving ground.
The [editable master, Blender bake and exact portable delivery records](../../examples/v1-game/assets/forest-crowns-source/)
are versioned under the repository's [MIT licence](../../LICENSE). This applies to the two new
crowns, their bark, wind masks, geometry and cutout textures. There are no purchased models,
downloaded source images, attribution dependencies, account keys or remote generation tasks.
The shipped-game footage and GDC talk linked in the design informed form and technique.
No pixels, code or geometry from either went into the assets.

The Git sources are the durable recovery input for this small local delivery. Generated meshes
and textures are restored in fresh staging, not checked into both the library and Thrum.
The native and browser pins address products for staging in Thrum's local V1 proving ground or
the forest showcase package. The browser does not need Blender, the asset library or its
filesystem paths. The selected delivery uses Blender 5.2.3 LTS
(`e13b728c6880`) with NumPy 2.3.4, Python 3.13.13 and zlib 1.3.1, and `thrum-cook` at the retained foliage checkpoint
`d8f9af0579a84bd9ba93adde5a05113db8722dbb`. The audition-only patch changes placement bindings,
not cooking or rendering. Both devices selected the portable texture profile.

Rear trees, understory, ground and rocks were kept byte-for-byte from that checkpoint as
audition context. Their [separate provenance](../../.orchestrate/evidence/VEGETATION/WP1-handoff.md)
is not part of the new two-crown closure. No change was made to the owner’s external library
or to the external showcase manifest.

## Representation and scope

The close spruce bakes individual shoots from the complete 3D bough. The mid-distance fir
instead bakes larger lateral groups. This avoids the full-width sheets exposed by the walking
camera in earlier trials. Three close boughs have denser hanging growth and the bake uses local
shelter to distinguish their interiors from tips. The cutout streams contain 43,860 close and
4,176 mid-distance triangles before wood, compared with 386,484 and 176,520 opaque needle
triangles. Empty alpha borders are clipped around each distinct projection before export. The
foliage base-colour textures and their paired linear weight textures have base extents of
2048 × 2048 for the spruce and 1024 × 1024 for the fir. This is the authoring cost account,
not a device timing or canopy draw budget. VEGETATION still owns wind, caster and stand-cost
qualification. The two crowns are not a full far-view family.

## Backlit-grove shoulder fir

WP5 adds the [version-2 shoulder-fir master and restore](../../examples/v1-game/assets/forest-crowns-source/README.md#version-2-for-the-backlit-grove-wp5)
under the repository's MIT licence. The retained original stem, new tier schedule and
two separately authored shoot groups are procedural Thrum work. The recipe uses no external
geometry, textures, private library assets or paid generation. The original WP4 spruce and
shared bark products restore byte-for-byte, and the WP4 and WP2 pins are unchanged.

The fork's woody limbs, opaque foliage and cutouts share one placement origin and use the same
bent bough axes. Each cutout atlas is baked from the same foliage geometry as its opaque mesh.
The two limb samples use separately authored weights and both match the same base-level
linear RG bytes in opaque and cutout. The fir's shared wood has 3,930 triangles. Its foliage has
186,198 opaque or 7,944 cutout triangles, with 2048 × 2048 cutout colour and wind
atlases. These are asset counts, not measured frame or canopy budgets.

The selected Blender and cooker toolchain is the one recorded for WP4 above.
The version-2 pins include the complete portable publication plus the source hashes for the
fixture's existing material binding and defaults, which are compiled into the grove rather
than stored as a separate cooked material. No external showcase manifest changed.

## Trail-to-skyline plant family

WP2 retains the exact WP4 spruce and fir geometry, cutouts, wood and masks. The
[plant family source and delivery records](../../examples/v1-game/assets/forest-family-source/)
add reduced geometry, an original folded woodland fern, two atlases per crown and the
matched octahedral view table. All additions to the admitted delivery are Thrum-owned and use the repository's
[MIT licence](../../LICENSE). No external flora geometry or pixels went into any admitted
product. The retained grass, stand and terrain remain the provenance-scoped VEGETATION
proving-ground context. The proof-only mountain layers and atlas validation meshes are
also Thrum-owned. They are not a dependency of the family.

The prior portable walking root is
`2542a3f5393815154bf108377461cfa3de59ff3998dde4e91b9b3cf77b52feff`.
The original rejected comparison is the secondary mature mid-detail Douglas fir in
the owner's clearing-conifers library. The local archive and each base-colour dependency
are identified in the [private control input record](../../examples/v1-game/assets/forest-family-source/rejected-inputs.json).
They are only comparison inputs, with no redistribution grant assumed. No library bytes
or control meshes are tracked or present in the two published family closures.

The deterministic Blender background recipe runs with Blender 5.2.3 LTS
(`e13b728c6880`), its bundled Python 3.13.13, NumPy 2.3.4 and zlib 1.3.1.
It recovers the first visible surface by orthographic BVH rays from the full WP4 geometry
and cooks the results with the same retained cooker source as WP4. The two cleared target descriptors resolve to portable root
`6bf1be47ae395d3cb0d8b1892c1b1cba42750aba842c3bf51e9c088171ab4551`. The fir
and spruce reductions supersede the original WP2 root
`002c85d6afa13cd64617c2756853291ab315c177b019e6bdaa15a4c4821da160`.
Only the two reduced needle mesh products changed. The new meshes have 299,786 spruce and
161,444 fir triangles before wood, compared with the full meshes’ 386,484 and 176,520.
The restored descriptors carry the product lengths, hashes and sampled UV and atlas landmarks. Git is the durable
recovery source for the admitted family. The owner's library is only the recovery source
for the rejected control. The local native and web packages use the same portable
variant. No external showcase manifest changed.

## Riverbank kit

WP1 uses [CC0 1.0 scans from Poly Haven](https://polyhaven.com/license) and
[ambientCG](https://docs.ambientcg.com/license/). Credit is recorded
here but is not a condition of redistribution. The selected derivatives and their dependencies may be
used in Thrum and in the local native and web forest showcase packages. This is a staged delivery,
not a public deployment or an edit to the external showcase manifest.

| Selected input | Source and author | Retained master and preparation |
| --- | --- | --- |
| Forest floor | [Forest Ground 03](https://polyhaven.com/a/forrest_ground_03), Rob Tuytel | Exact 2K diffuse and GL normal in `factory/environments/forest-floor/source`. The audition's metres-based UVs preserve the scan's 2 m scale. |
| Rock | [Rock Moss Set 01](https://polyhaven.com/a/rock_moss_set_01), Kless Gyzen | The library's selected `mossy-rock-a` LOD and two maps under `game/public/models/environments/ground-cover`, with its source scan under `factory/environments/ground-cover/source/rock_moss_set_01`. WP1 retains the selection's positions, normals and UVs, except for seating its pivot 0.07 m deeper. |
| Deadwood | [Dead Tree Trunk 02](https://polyhaven.com/a/dead_tree_trunk_02), Jenelle van Heerden (photography) and Rico Cilliers (processing) | The retained original scan, buffer and 2K diffuse/GL normal under `factory/environments/clearing-deadwood/source/scan`. The library's support orientation comes from `clearing-deadwood/recipes/rest.json`. WP1 centres the horizontal footprint, keeps the full scan selected for the close view and bakes 0.216 m of soil seating into the contact plane, not the placement. Species is unspecified. |
| Moss in floor transitions | [Moss 001](https://ambientcg.com/a/Moss001), ambientCG | Original colour and GL normal under `factory/environments/forest-floor/source/moss_001`. The audition preserves the 0.45 m tile. |
| Exposed gravel in the channel and bank pockets | [Brown Mud Rocks 01](https://polyhaven.com/a/brown_mud_rocks_01), Rob Tuytel | Original colour and GL normal under `factory/environments/forest-floor/source/brown_mud_rocks_01`. The audition preserves the 1.3 m tile. |
| Settled leaf litter | [Forest Leaves 02](https://polyhaven.com/a/forest_leaves_02), Rob Tuytel | Original colour and GL normal under `factory/environments/forest-floor/source/forest_leaves_02`. The audition uses the original 3 m scale and grades the colour for damp litter. |
| Loose branches in the audition | [Dry Branches Medium 01](https://polyhaven.com/a/dry_branches_medium_01), Rico Cilliers | Two selected branch meshes and their diffuse/GL normal under `game/public/models/environments/ground-cover`, posed on the same soil as the two props. They are contextual assets, not replacements for the deadwood. |

[The exact input closure](../../examples/v1-game/assets/riverbank-kit-source/kit.json) records every
dependency's local path, byte length, hash and rights. The retained library at
`/Users/ryannel/Workspace/asset-library` is the declared local recovery store. The retained bytes, not a
fresh vendor download or an unverified remote copy of the library, are the recovery source. The Thrum-owned
bank audition terrain, bare trunks, fronds, coarse cover and restore recipe are in Git under the repository licence.
The backdrop trunks sample the licensed deadwood texture, with no other art dependencies. No Tripo tasks, purchased
inputs or Broadsides code were used.

The restore tool packages a glTF mesh and standalone colour/linear normal textures per surface for
`thrum-cook`. The deadwood and contextual branch texture pairs are area-reduced to 1024 px with FFmpeg 9.0.2.
The deadwood colour receives a restrained lift in the bark midtones.
The rock retains the library's original 2K map pair.
The recorded cook used Python 3.15.2 and the locked release cooker at recipe revision 3.
The near floor bakes the four world-scaled scans into a 3072 × 3072 colour and
linear-normal pair in Blender 5.2.3 LTS and its NumPy 2.3.4. The mix feathers back to the
2 m duff at the adjoining floor's vertices. The geometry is one surface at that join.
The Thrum-authored near floor supplement uses a deterministic mesh and opaque pigment strip
for curled dry leaves, diverging pine needles and embedded gravel. It adds no library input.
Its contact heights are sampled from the actual triangulated close floor so the millimetre-scale
details lift out of the soil instead of hovering over the pre-mesh height field.
The runtime binds the existing cooked detail-normal path. The audition uses the source
recipes' measured mean roughness factors, not per-texel roughness maps. The area-weighted roughness factors stay explicit. The baked ground places dry litter,
moss around the prop margins and damp exposed stone along the runnel.
Both props are authored at unit size in metres with +Y up and the intended ground plane at local Y = 0.
[Restore, product pins and target replay](../../examples/v1-game/assets/riverbank-kit-source/README.md).

## Forest fauna (WP3)

WP3 delivers an adult woodland deer buck (`deer`) and a woodland red-tailed hawk (`bird`).
The [editable master specs, Blender 5.2.3 LTS build/retopology/rig/bake recipes, verification checks and exact portable pins](../../examples/v1-game/assets/forest-fauna-source/)
are original Thrum-authored work under the repository's [MIT licence](../../LICENSE).
No external asset-library bytes, Tripo3D tasks, remote generation credits, or service credentials
(`TRIPO_API_KEY`) were used or are required to restore either target closure. Rights-limited candidates
(`owner-library-coastal-wildlife`) are explicitly excluded from both `mac-metal` and `chrome-webgpu`
deliverables.

The deterministic Blender 5.2.3 LTS (`e13b728c6880`, Python 3.13.13, NumPy 2.3.4) recipe generates
editable `.blend` masters (with bound Blender vertex groups and `Armature` modifiers), validated glTF 2.0 exports (no Draco compression), 1024 × 1024 sRGB base-colour
and linear tangent-space detail-normal PNGs, and `in_place` `.thanim` rigs/clips:
- **Deer:** 29 joints (including 3-segment hip→stifle→hock→pastern→hoof hindlegs and seated jaw), 9,020 vertices, 17,158 triangles; standalone named clips `deer_idle/clip` (2.4 s, 144 frames),
  `deer_walk/clip` (1.4 s, 84 frames, 0.46 m stride), `deer_drink/clip` (4.4 s, 265 frames), and continuous audition timeline `deer/clip` (8.6 s, 516 frames).
- **Bird:** 23 joints, 8,446 vertices, 14,894 triangles; standalone named clips `bird_takeoff/clip` (1.8 s, 109 frames),
  `bird_flap/clip` (0.7 s, 42 frames), `bird_glide/clip` (2.0 s, 120 frames), and continuous audition timeline `bird/clip` (8.6 s, 516 frames).

Both targets restore deterministically from Git into clean staging via `restore.py` and `thrum-cook` to
portable generation-1 root `474d60a031d6c74d1cfc3c84b5a1b594d31aa71c8c809e8ac7c3cb860ddebd44`.
The audition uses the existing `examples/clearing` contextual floor, pines, tufts and water pool plus a
Thrum-authored contextual perch stump (`perch.gltf`) via `audition.patch`; no external showcase manifest
or `examples/clearing` sources on `main` changed.
[Restore, clips and target replay](../../examples/v1-game/assets/forest-fauna-source/README.md).

## Forest herd (WP6)

WP6 delivers a buck, a hind on the buck's skeleton and a red-tailed hawk with a joint for each flight
feather, each with a cooked rig: gaits, hooves, look chain and activities. Forms, fur, coats, skeletons and
motion are code authored for Thrum under the repository's [MIT licence](../../LICENSE). Nothing came from the
owner's library, a generation service or a download, and a restore needs no credential. The two
rights-limited candidates WP3 rejected stay out of both targets' deliveries.

It was built with Blender 5.2.3 LTS (`e13b728c6880`), NumPy 2.3.4 and Python 3.13.13. It reuses WP3's
[mesh tools](../../examples/v1-game/assets/forest-fauna-source/mesh_utils.py) unchanged and replaces its forms
and coats, which did not hold up beside a shipped game's deer. WP3's own publication is unchanged and still
restores from its own commit, `ead990baa`.

[Recipes, descriptor, pins, both restores and the lit scene](../../examples/v1-game/assets/forest-herd-source/README.md).

## Forest ground kit (WP7)

WP7 synthesises six ground materials from [CC0 1.0](https://polyhaven.com/license) scans from Poly Haven and
[ambientCG](https://docs.ambientcg.com/license/). Credit is recorded here but is not a condition of
redistribution, so the materials, their cooked products and the audition may go into Thrum, its test data,
cooked stores and the local native and web showcase packages without limit.

| Material | Source and author | Retained scan in the asset library |
| --- | --- | --- |
| Needle litter with twigs and cones (`needle-litter`) | [forrest_ground_03](https://polyhaven.com/a/forrest_ground_03), Rob Tuytel | `factory/environments/forest-floor/source`, 2.0 m a scan tile |
| Moss (`moss`) | [Moss001](https://ambientcg.com/a/Moss001), ambientCG (Lennart Demes) | `factory/environments/forest-floor/source/moss_001`, 0.45 m a scan tile |
| Damp soil (`damp-soil`) | [brown_mud_02](https://polyhaven.com/a/brown_mud_02), Rob Tuytel | `factory/environments/forest-ground-kit/source/brown_mud_02`, 1.3 m a scan tile |
| River cobble (`river-cobble`) | [ganges_river_pebbles](https://polyhaven.com/a/ganges_river_pebbles), Amal Kumar | `factory/environments/forest-ground-kit/source/ganges_river_pebbles`, 2.16 m a scan tile |
| Weathered granite face (`granite-face`) | [lichen_rock](https://polyhaven.com/a/lichen_rock), Rico Cilliers | `factory/environments/forest-ground-kit/source/lichen_rock`, 2.0 m a scan tile |
| Scree (`scree`) | [dry_river_pebbles](https://polyhaven.com/a/dry_river_pebbles), Amal Kumar | `factory/environments/forest-ground-kit/source/dry_river_pebbles`, 2.0 m a scan tile |

[The input pins](../../examples/v1-game/assets/forest-ground-kit-source/inputs.json) give each scan file's
library path, byte length and SHA-256. Needle litter and moss reuse the `environments/forest-floor`
package; the other four scans were downloaded at 2K on 11 December 2026 into the new
`environments/forest-ground-kit` package, whose `asset.json` also keeps Poly Haven's published URL and
MD5 for each file. The retained library at `/Users/ryannel/Workspace/asset-library` is the declared local
recovery store; no vendor download is needed to restore.

The seven cover forms (`hair-grass`, `woodrush`, `fescue`, `wood-sorrel`, `bilberry`, `spruce-seedling`,
`twig-cone-litter`), their colour textures and branch-weight masks, the audition patch, its granite
outcrop and boulder, and every recipe are original Thrum work under the repository's [MIT licence](../../LICENSE).
The trees around the patch are the walking stand's own proof-context conifers from `assets/vegetation`,
not part of the kit. No Tripo tasks, purchased inputs, credentials or Broadsides code were used.

The recipes ran in Blender 5.2.3 LTS with its NumPy, and the release `thrum-cook`.
`restore.py` verifies every input hash, regenerates the kit and patch into clean staging, cooks them and
requires the scene, descriptor, cooked root and portable products to equal
[the target pins](../../examples/v1-game/assets/forest-ground-kit-source/ground-kit-pins.json).
[Recipes, descriptor and restore](../../examples/v1-game/assets/forest-ground-kit-source/README.md).
