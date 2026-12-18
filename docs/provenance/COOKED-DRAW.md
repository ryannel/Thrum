# Cooked cliff witness provenance

The shoulder and cliff combine fractured beds and joints with scan-derived height
variation on two matching glTF grids. They span X = −7 to +7 metres with a shared
edge at X = 0. The cut uses two scales of individually tilted, bevelled plates,
with offset joints and variable depths. Both tiles sample the same world coordinates.
The separate unbound outcrop and white base texture are the original witness assets
from `0d4ec70e0`. Geometry, base colour and G6 surface factors stay fixed across
binding comparisons.

The periodic 256 × 256 source `examples/cooked-cliff/assets/textures/strata.linear.png` mixes
authored strata and fractures with the existing terrain experiment's projected residual from
Dario Barresi's [Rock Face 01](https://polyhaven.com/a/rock_face_01) ([CC0](https://polyhaven.com/license)).
The retained scan derivative is `examples/cooked-cliff/source/rock-face-front.i16.zlib`, SHA-256
`686622da52280a6d8c211864e503039947cdf5c5162f976dac14a703f6b3e9b9`.
The original projection used the official 1K glTF (SHA-256
`96c332c01d173a2431115f3bac29be101fba341e5500e2a08e384f4edd17299e`) and geometry buffer (SHA-256
`873eac0319333e92bc96ddeedf8ebf69dc3c68ff1dfe32d8c14ddc165cdb20ac`). It rasterized the
front-most scan depth over 4.7 × 3.35 metres, subtracted its local mean, then stored metres as
signed little-endian i16 at 2,048 units per metre on a 65 × 65 grid.

`python3 examples/cooked-cliff/source/bake.py` reproduces the two joined tiles and their normal map.
The retained derivative is enough for the bake, so it needs no network download. The bake
crops and mirrors the scan residual, samples it obliquely with a periodic warp and
adds it to two scales of offset plates. The joints turn and end within the tile.
Height derivatives wrap at the texture boundary at a two metre reference repeat.
The chart uses linear RGB with flat encoded as (128, 128, 255), green toward +V.
The runtime placement can change metres per repeat without recooking or changing strength.

## Cooked basin

`examples/cooked-basin/assets` holds byte-for-byte copies of the mirror example's
`meshes/post`, `meshes/rock`, `meshes/ground` and `textures/white`. The post and ground come
from `examples/mirror/generate_meshes.py`. The rock and white texture are the lighthouse
example's originals, which the mirror example copied. The basin uses them unchanged and needs
no download.
