# VEGETATION specimen provenance

WP1's woody scaffold, wind masks, fern, grass, terrain, floor and granite were authored for Thrum and use
the repository licence. The background conifer uses an original, transparent bough master generated with ImageGen,
SHA-256 `94864490db61bb99dd971a37b0db0cfd1b0f35145490efb68d3a8bfb833a78a7`.
The [source and bake recipe](../../examples/v1-game/assets/vegetation-source/) sit outside the cooker input.
The recipe uses Python's standard library, a pinned seed and FFmpeg for Lanczos downsampling. It reuses mesh
and PNG writers from the [stand generator](../../examples/v1-game/assets/vegetation/make_stand.py).
The cutouts and the opaque tessellation share the master alpha and the same curled lobes. The West Elizabeth
forest is a visual reference only, not a source for textures, meshes or code.

The selected glTF streams, PNGs and composed planting list are retained cook inputs for the V1 game.
The planting list, including its crown assignments, has SHA-256
`0b2c64af103246aa19c6db6e33c559644cfe06c79f3ed8aa1da728d9571dbcc4`.
The close spruce and shoulder fir are the [FOREST-ASSETS WP4 delivery](FOREST-ASSETS.md)
at the retained root placements. The [target pins](../../examples/v1-game/assets/forest-crowns-source/walking-crown-pins.json)
hold the complete cooked publication and both representations' product identities.

The texture name `spray.cutout.png` opts into coverage-preserving half-alpha mips. The separate `.linear.png` masks
are sampled at the padded cooked UV0 address at mip zero. This proving ground pins the portable texture profile
on both devices. The distant impostor family is not part of this fixture.
