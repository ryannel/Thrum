# SHOWCASE source provenance

## West exit cliff mesh

**Source ID:** `polyhaven/namaqualand_boulder_05`. Poly Haven credits Dario Barresi
for photography and Jenelle van Heerden for modeling. Its asset and license pages
identify it as CC0. We use only geometry. No photographs, albedo, normal maps or
derived textures are shipped from this package.
[Asset](https://polyhaven.com/a/namaqualand_boulder_05) · [CC0 license](https://polyhaven.com/license)

The project retains its editable, normalized geometry master at
[assets/exit/authored/namaqualand-boulder-05.json](../../examples/v1-game/assets/exit/authored/namaqualand-boulder-05.json).
It has 727 welded points and 1,450 triangles. Its SHA-256 is
`dc6481d28f4dcf9ec482cb173797447b0af016e1f66ea866575fcff0b41dc629`.
[The recipe](../../examples/v1-game/assets/exit/rock_sections.py) fits that geometry
to two oriented rock masses, keeps it outside the protected camera cone, and applies
the game's existing world texture along the rock faces.

To repeat source reduction, place the 1K glTF document and geometry buffer in
a scratch directory as `namaqualand_boulder_05.gltf` and `namaqualand_boulder_05.bin`.
Their SHA-256 digests are
`f8e5fd8fd981e889d621ba4e53170a52c47cd3053b8748ee7025ed1083f36a5f` and
`a60ade71de8612c873f9112159ed5d93dcba58979007a0915bc10d551a9ed03c`.
[glTF document](https://dl.polyhaven.org/file/ph-assets/Models/gltf/1k/namaqualand_boulder_05/namaqualand_boulder_05_1k.gltf) ·
[Geometry buffer](https://dl.polyhaven.org/file/ph-assets/Models/gltf/8k/namaqualand_boulder_05/namaqualand_boulder_05.bin)

With Node 24.16.0, use `npm pack meshoptimizer@0.25.0` in that directory and
unpack it as `package/`. The tarball's SHA-256 is
`dc81f04fda9e01efe4d46636b813b28a5376a72ab0628717f73c0a05eb465d5b`.
Copy [reduce-scan.mjs](../../examples/v1-game/assets/exit/authored/reduce-scan.mjs)
beside it and run `node reduce-scan.mjs . namaqualand_boulder_05 1450` from the
scratch directory. It welds identical positions, simplifies to the target, verifies
the closed shell and normalizes its bounds. No network or Node dependency is needed
for ordinary game or layout builds from the retained master.

## Exit scatter and balloons

The exit boulder, scrub, cactus, standing-rock and balloon meshes and the 10,000-entity layout
are authored in [generate_exit.py](../../examples/v1-game/assets/showcase/generate_exit.py).
The generator uses the shipped terrain's indexed triangles to place the props.
WP10's visual references guide the arrangement and silhouettes. No external meshes
or captures are embedded in these products. The close standing rocks alone sample a
texture derived from an external diffuse map.

### Standing-rock base colour

**Source ID:** `polyhaven/cliff_side`, the CC0 diffuse texture by Dario Barresi, James Ray Cock and
Jenelle van Heerden. Only the diffuse map is used, not the normal, roughness, displacement or AO maps.
[Asset](https://polyhaven.com/a/cliff_side) · [CC0 license](https://polyhaven.com/license) · [1K diffuse source](https://dl.polyhaven.org/file/ph-assets/Textures/jpg/1k/cliff_side/cliff_side_diff_1k.jpg)

The source JPEG SHA-256 is `5c6858541108fc34e5726ecf4d8d942d6301155c489e7341619260f2909570c5`.
The retained editable source at [cliff-side-diffuse-512.rgb.zlib](../../examples/v1-game/assets/exit/authored/cliff-side-diffuse-512.rgb.zlib)
is a 512 × 512 RGB8 raster, Lanczos-resized from that image with Pillow 12.2.0 and written in row-major
RGB bytes using zlib level 9. Its SHA-256 is `975ff1dfdc382d0e4f721f1d9d2d7208e1ee92dd4b7748b9d8c29e03674f5add`.
The [atlas baker](../../examples/v1-game/assets/showcase/standing_rock_albedo.py) projects and regrades
that raster over the standing rock's fracture geometry. It adds discontinuous mineral bands to
the shaded shoulder before writing `exit-standing-rock-albedo.png`. The shoulder's exposed beds
and chipped edges are modelled. Their lighting remains in the renderer. The retained source needs
only the Python standard library to rebake.
