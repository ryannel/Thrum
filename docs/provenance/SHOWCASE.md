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
WP10's visual references guide the arrangement and silhouettes. No external meshes,
textures or captures are embedded in these products.

The two standing rocks share an original [sandstone atlas recipe](../../examples/v1-game/assets/showcase/standing_rock_albedo.py).
It unwraps the retained fracture geometry and bakes object-space bedding, mineral rind, chipped faces
and dust into `exit-standing-rock-albedo.png`. No lighting or third-party image is baked into the atlas.
