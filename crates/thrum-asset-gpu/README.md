# thrum-asset-gpu

An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.

A cooked mesh placement can opt into a shared detail normal.

```rust
MeshPlacement::new("meshes/rock", "textures/rock")
    .detail_normal("textures/rock_detail")
    .detail_relief(2.0, 1.35)
```

This spans two world metres per repeat, with a relief strength of 1.35. When not specified,
both values default to 1.0. Strength zero suppresses relief sampling without unbinding
the product. Omit the detail normal altogether to keep the default normal slot.
Author `textures/rock_detail.linear.png` in the cook source. The texture must encode linear
tangent-space directions in RGB, with green increasing along positive V and blue pointing
out of the surface. The loader selects a supported profile with the mesh and base colour
from one publication. A missing product or a texture without a complete mip chain refuses
that publication. Without a requested detail normal, the normal slot keeps its default.

`CookedStats::drawn_placements` reports the detail product hash and selected profile in
placement order once the publication is submitted. Slope-weighted charts use world axes
so neighbouring placements with the same binding share phase. Relief changes lighting,
not depth, motion or geometric shadow bias. See the
[cooked draw](../../docs/plans/COOKED-DRAW/DESIGN.md#close-rock-gets-its-detail-in-world-metres).

To record cooked entity meshes changing shape in motion, build the proving ground in release mode and run
`python3 scripts/capture_mesh_rows.py --output tmp/mesh-rows` under the GPU lock.
