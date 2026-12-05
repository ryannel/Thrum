# VEGETATION specimen provenance

WP1's conifer scaffold, needle geometry, spray cutouts, wind masks, fern, grass, terrain, floor and granite are
self-authored in [the stand generator](../../examples/v1-game/assets/vegetation/make_stand.py) and use the repository
licence. The generator uses Python's standard library and a pinned seed, with no asset-library or network dependency.
Its glTF streams, PNGs and planting list are retained source inputs for the existing Thrum cooker. The branch outline
source is common to the explicit needle triangles and the cutout bake. The West Elizabeth forest is a visual reference
only, not a source for textures, meshes or code.

The texture name `spray.cutout.png` opts into coverage-preserving half-alpha mips. The separate `.linear.png` masks
are sampled at the padded cooked UV0 address at mip zero. This proving ground pins the portable texture profile
on both devices. A production plant family and its impostor views are FOREST-ASSETS work, not this fixture.
