# thrum-cook

An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.

Use the `.linear.png` infix for data textures such as a plant's wind mask. Use
`.cutout.png` for sRGB foliage colour whose alpha will be tested at 0.5. The cutout
recipe keeps each smaller mip as close as possible to the base level's fraction
of covered texels. Ordinary colour and data texture mips are unchanged.
