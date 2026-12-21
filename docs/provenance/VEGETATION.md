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
`89a2539d8f4f3d89278fa15dfc1c91fb487cd592b60e5dc81b8ec8628372da87`.
The [FOREST-ASSETS delivery](FOREST-ASSETS.md) supplies the WP4 close spruce and the WP5 shoulder fir
at the retained root placements. Two supporting plantings use the same pinned spruce family at distinct
scales and headings. The [WP5 target pins](../../examples/v1-game/assets/forest-crowns-source/walking-crown-v2-pins.json)
hold the complete cooked publication and both representations' product identities.

The texture name `spray.cutout.png` opts into coverage-preserving half-alpha mips. The separate `.linear.png` masks
are sampled at the padded cooked UV0 address at mip zero. This proving ground pins the portable texture profile
on both devices. The distant impostor family is not part of this fixture.

WP9's white two-sided card row is generated, not authored art: the
[card generator](../../examples/v1-game/assets/two-sided-card/make_card.py) writes the smooth, reversed and
flat-normal cards and their plain textures with Python's standard library. The
[two-sided proof tool](../../scripts/prove_vegetation_two_sided.py) stages those cards beside the WP1 stand,
cooks them, records the Metal orbit with its old-guard and sign-flip mutations, and captures the Mac and
Chrome walking routes and capture-off costs.

WP21's canopy proving ground is the seeded WP2 stand itself, with no new content: the eye stands on the
trail beside its close spruce under a 22.7° Sun. The
[canopy proof tool](../../scripts/prove_vegetation_canopy.py) captures fixed centimetre-step poses and
nudge, walk and look routes on Mac and Chrome for a build with the WP21 fix and one with it
reverse-applied, measures the lit floor and staged Sun casters of every take, and compares capture-off
look-around costs.

WP20's walk proving ground is the basin's near bank in the seeded WP2 stand, with no new content: banded
tufts of the WP1 grass clump, two-tier shrubs (the family's woodland fern near, the WP1 fern below), and the
stand's trees in Full, Reduced and Impostor tiers, beside the basin mirror. Its plants keep clear of the
mirror's render-scale aspect border by their exact culling boxes
([walk proving ground](../../examples/v1-game/src/vegetation/walk.rs)). The
[walk proof tool](../../scripts/prove_vegetation_walk.py) captures fixed poses at 100, 67 and 50 percent and
native, half and stepped realtime walks on Mac and Chrome, for this checkout and for a build whose
`thrum-asset-gpu` is the pre-WP19 revision with the WP20 counters applied by
[the before patch](../../scripts/prove_vegetation_walk.before.patch), and compares capture-off walk costs.

WP12's batch-material proving ground places four generated comparison cards (rigid, solid foliage, banded
cutout foliage and a patterned cutout foliage card over a flat shadow-receiver pad) beside the quiet
proving-ground basin water mirror and a generated conifer, fern and grass stand
([batch-material proving ground](../../examples/v1-game/src/vegetation/batch_material.rs)). The smooth-normal
card, shadow-receiver pad and plain/patterned/wind-gradient PNGs are procedurally generated with Python's
standard library by `.orchestrate/evidence/VEGETATION/WP12/prove_vegetation_materials.py`, which cooks them
alongside the WP1 vegetation assets, records the Metal device test and silent-failure control, captures fixed
and realtime takes on Mac Metal and Chrome WebGPU, and compares capture-off default and hooked stand costs.
