# VEGETATION specimen provenance

WP1's woody scaffold, wind masks, fern, grass, terrain, floor and granite were authored for Thrum and use
the repository licence. The selected spruce uses an original, transparent bough master generated with ImageGen,
SHA-256 `94864490db61bb99dd971a37b0db0cfd1b0f35145490efb68d3a8bfb833a78a7`.
The [source and bake recipe](../../examples/v1-game/assets/vegetation-source/) sit outside the cooker input.
The recipe uses Python's standard library, a pinned seed and FFmpeg for Lanczos downsampling. It reuses mesh
and PNG writers from the [stand generator](../../examples/v1-game/assets/vegetation/make_stand.py).
The cutouts and the opaque tessellation share the master alpha and the same curled lobes. The West Elizabeth
forest is a visual reference only, not a source for textures, meshes or code.

The selected glTF streams, PNGs and composed planting list are retained cook inputs for the V1 game.
The planting list has SHA-256 `478cef150eae23a1d40bd0ee056bce96e46ec3cf41ce95ca2c147967c575ddca`.

The texture name `spray.cutout.png` opts into coverage-preserving half-alpha mips. The separate `.linear.png` masks
are sampled at the padded cooked UV0 address at mip zero. This proving ground pins the portable texture profile
on both devices. A production plant family and its impostor views are FOREST-ASSETS work, not this fixture.
