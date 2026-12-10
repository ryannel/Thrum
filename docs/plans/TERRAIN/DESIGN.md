# The mountain valley and its riverbed

TERRAIN owns the bounded, authored height field in metres, its ground classes and planting masks, and the terrain drawn from ridge to bank. SHOWCASE composes the forest and chooses its viewpoints. RIVERS solves water levels and flow. VEGETATION places the plants and FAUNA reads the ground underfoot. One C05 valley manifest binds the source revision, origin, spacing and patch identities to the tile meshes, collision field, river survey, material classes, masks and target-specific bank kit. Save that binding and both camera routes for SHOWCASE WP15's external manifest. [C05 and C07](../../design/CONTRACTS.md)

## From ground contact to water and mist

The fine surface uses SIM-3D's 00–11 diagonal in each cell. Derive footing, ground normals and the finest mesh from those triangles. The outer row of vertices belongs to the valley. Beyond it there is no tile, ground contact, ground class or planting sample.

Sample the fine triangles at the world-space centres of the WATERS bed lattice. RIVERS surveys this same bed and supplies the solved chart. Within its supported reach WATERS reads the bed bilinearly and reports physical water where depth is positive. A bank-margin row may exist on dry ground. Beyond the bed's outer centres there is no bed sample, and the bounded forest river supplies no water there.

Preserve that wet footprint when preparing the bend. Align the bed lattice to the terrain grid and subdivide it where a folded cell needs an interior height sample. Where the solved waterline cuts through a bed quad, lay that part of the bank on one plane. Bilinear and triangular heights then agree throughout the crossing. A fold can remain to either side of the waterline where both representations keep the same wet footprint. If the coarse survey puts an interior point on the wrong side, refine the survey or reshape the authored bank and solve again before pinning it. Keep the fine bank triangles through mesh LOD changes. WATERS owns wet support for both the water draw and the game query.

A small folded-bank fixture makes the error visible. In a two-metre square with only corner 11 one metre high, the fine surface is 0.50 m high at the centre. Sampling only the four corners gives a bilinear bed of 0.25 m there. At a local chart level of 0.375 m the centre must be dry. Sampling the triangles on an aligned 0.25 m lattice preserves the centre and the shoreline in this fixture. On a cross-section at local z = 1.50 m, heights at x = 0.50, 0.75 and 1.00 m are 0.25, 0.375 and 0.50 m. The first point is wet, the second is the waterline and the third is dry.

Prepare the CLOUDS grid for the bound terrain and river state. Supply fine ground height at each node. Add the chart's solved level only where the WATERS sample has positive river depth. Dry nodes, including the line of zero depth, receive absent water. Refresh this input when the bound river state changes. CLOUDS interpolates its supporting height and shore distance for mist and extends the nearest edge value outside its grid. That extension belongs to the atmospheric field. Ground and water queries keep their own bounded domains. In the running bend, retain a short transect with a mist node on either side of the shore and compare its inputs with the water query at the same world positions.

## WP1 Walk from the riverbed to a mountain overlook

Preload cullable tiles with shared edge samples. Select progressively coarser triangle indices by screen-space error and match neighbouring edges. Key each tile's rendered surface to its selected indices and edge state in the history sample the view actually uses. If its topology or edge shape changes, mark its correspondence invalid for reconstruction on that submission, including a neighbour whose stitching changed. Resume rigid correspondence when the same surface recurs in the accepted history. Advance the saved state on successful submission. A preloaded tile follows the same rule.

At sunset the open approach follows the low bank with the bend visible ahead and successive ridges beyond it. The second approaches between near shoulders of ground at the planned opening in the trees. The near shoulder hides the far ridge until the walker clears it. Lay out both approaches in bare terrain and save their viewpoints. Cross a level transition in both directions. Inspect the joined edges and reconstructed ground at walking speed, and use the selected levels and history validity to identify the two submissions where the tile changes.

Use the [cooked rock shading normal](../COOKED-DRAW/DESIGN.md#wp2-shading-normals-on-cooked-rock) on the close shoulder. Pin the detail product, projection scale and strength in the valley binding for the wider rounded approaches. Preserve the fine triangles and shared edges that supply contact, the silhouette and geometric shadow positioning. Judge the foreground relief and recession together with the existing ridge reveal under sunset light. WP2 owns the later forest-floor and prop dressing.

## WP2 Follow a small running river through the dressed valley

Blend scree, exposed rock, soil and needles by authored coverage, height and slope. The C05 binding exposes a world-space planting weight for the stand and a ground class at the same location. Mark a soil slope with positive planting weight and earth class, and the stony river margin with zero planting weight and rock class. VEGETATION can read both samples before a tree is placed. PUDDLES takes the fine bed geometry (heights and slope), surface relief and ground classes for drainage. It derives exposure from the scene's shelters and owns the resulting runoff and wetness.

Dress the bend with FOREST-ASSETS WP1's accepted CC0 forest-floor material, granite and deadwood. Resolve the cooked products for each target through CONTENT-LOOP and seat both props at unit scale with local y = 0 against the ground. On Mac and hardware Chrome compare the product hashes bound by the material and prop draws with the accepted target pins. The walk follows detail travelling through the rough shallows to the quieter pool, then turns uphill toward the planting area. The waterfall remains a separate island commission.

## WP3 Stand on a bank of litter, moss and weathered rock beside a riffle that breaks white

SHOWCASE WP15 walked the WP2 valley three times and stopped on what only this module can change: the riffle never
whitens, the bank soil is one flat orange-brown, and the cliffs are flat grey with stretched horizontal bands.
[Its run record](../../../.orchestrate/evidence/SHOWCASE/WP15/run.md) has the takes. WP3 changes the bed in the riffle reach and the ground's
material, and nothing else about the valley.

**The riffle breaks because the bed drops, not because a threshold moves.** Foam is born where a chart's loss
passes the breaking band RIVERS set, 24 to 40 W/m² (`CHART_LOSS_BREAKING` in `thrum-water`), and the WP2 solve
stays under it at every gauge. That band, the flows' wave gains and the solver are RIVERS' and WATERS' and stay as
they are: lowering the band would whiten every calm reach on the island too. Reshape the authored bed inside the
riffle reach instead, as a short run of cobble steps and a chute between emergent rocks, so the solved loss at
the binding's default gauge passes 40 W/m² on the steps and stays under 24 W/m² through the pool.
[RIVERS' whitewater from the flow](../RIVERS/DESIGN.md#whitewater-from-the-flow) gives the scale: a 12% chute loses
about 66 W/m² and a 0.4 m ledge several hundred. Keep the drop low enough that no brink forms, because a fall is
the island's waterfall work and not this river. Solve again with `solve_forest_river`, and keep every rule of
[the bank's wet footprint](#from-ground-contact-to-water-and-mist): the bed lattice, the single plane where the
waterline cuts a quad, and the CLOUDS transect. The emergent rocks are bed geometry or the bank kit's granite
seated in the water; either way the water query stays dry on top of them.

**Steep ground is textured along its own face.** The WP2 surface projects its detail from above, so a cliff
stretches each texel down its height, which is the banding. Project the material on steep faces along the two
horizontal axes, weighted by the fine normal, and from above on level ground, with one blend between them. Texel
density then stays within a factor of two from the bank to a vertical face.

**Each ground class is a material, and no class is one colour.** The classes stay scree, exposed rock, soil and
needles, still blended by authored coverage, height and slope, and the C05 binding still exposes the class and
planting weight VEGETATION and PUDDLES read. What changes is what a class draws:

- Each class draws base colour, normal and roughness from the [ground kit](../FOREST-ASSETS/DESIGN.md#ground-kit-wp7)
  FOREST-ASSETS WP7 delivers: needle litter with twigs and cones, moss, damp soil, river cobble, weathered granite
  and scree. A class may mix two of them by a world-space mask, as moss over litter in hollows and on north faces.
- Classes meet by height blending, so cobble shows through soil at a transition and no boundary is a straight
  gradient.
- A low-frequency world-space variation shifts tone and roughness within each class over 5 to 40 m, so no stretch
  of bank or cliff repeats visibly or reads as one flat colour from walking height or from the overlook.
- Ground within reach of the river darkens and smooths as damp, from the solved level at the default gauge. This is
  authored into the binding, not PUDDLES' live wetness, which still lies over it in rain.

The kit's materials share bindings, as layers of one array per channel or one atlas, so the terrain surface with
Ground weather bound stays inside WebGPU's portable 16 sampled textures a stage whatever the number of classes.
SHOWCASE WP18 met that limit on the river. Count the samples each shading path takes in the route cost, as WP1
and WP2 did.

**A new binding beside WP2's.** Publish the WP3 valley as its own C05 root. WP2's root and river key stay
restorable, and FAUNA, NAVIGATION and CLOUDS keep the pin they hold until each chooses to move. Outside the riffle
reach the heights, landmarks, both camera routes and the planting mask are unchanged, so a consumer that moves
re-reads the riffle and nothing else. The proving ground's forest selection moves to the new root in this work
package, and the `terrain_bank` checks run on it.

Judge it in the proving ground on both targets with the WP2 dressing in place: from the bank at eye height across
the riffle to the pool, turned to the soil slope and the cliff above it, and from the overlook back down. The
reference is Red Dead Redemption 2's mountain rivers and their banks: white water strung between rocks at a
riffle, dark damp cobble at the waterline, litter and moss under the trees and fractured, lichen-streaked rock
above.

## Route cost

For each package, sample the bank and ridge on the same recorded walk on native Mac and hardware Chrome. Retain the build, target recipe, render extent and concurrent load with whole-frame times, visible tile counts by selected level, submitted triangles, material samples per terrain shading path and uploaded bytes. Before preload, enumerate the pinned resident set for that package and target and compute its expected logical bytes from product dimensions, formats and counts, including tile levels, shared products counted once and simultaneous decode/upload staging. Record expected resident and staging bytes separately. Compare the measured peak on the same accounting basis and reconcile the difference by allocation. A second resident copy must show up as excess bytes. Missing measurements or a performance collapse fail the tripwire. SHOWCASE WP17 qualifies full-display refresh. High-speed streaming stays with CONTENT-LOOP WP10.

The bounded route and existing cooked mesh path favour fixed tiles. Epic documents per-component LOD and authoring linear landscape features. [Landscape documentation](https://dev.epicgames.com/documentation/en-us/unreal-engine/landscape-manage-mode-in-unreal-engine)
