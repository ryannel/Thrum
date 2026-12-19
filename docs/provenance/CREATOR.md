# Creator witness provenance

## Contact grove

`examples/contact-grove/assets` holds byte-for-byte copies of the cooked basin's
`meshes/post`, `meshes/rock`, `meshes/ground` and `textures/white`; see
[the cooked basin's provenance](COOKED-DRAW.md#cooked-basin). The grove sinks the rocks into the
soil as boulders and lays the posts near flat, half buried, as roots.

`textures/rock_ao.linear.png` is the boulders' ordinary greyscale occlusion map (R = G = B, 0.45
to 1.0, darker creases on smooth value noise), written by
`python3 examples/contact-grove/source/generate_occlusion.py`. It is deterministic and needs no
download.
