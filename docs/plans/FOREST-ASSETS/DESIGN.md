# Forest asset production and delivery

Give the running valley a forest floor, replacement conifer crowns, understory and forest animals that hold up at gameplay distance. FOREST-ASSETS owns source selection, authoring, retopology, baking, asset-specific validation and exact delivery pins. CONTENT-LOOP owns cooking/publication, COOKED-DRAW owns residency, and FAUNA and VEGETATION own their runtime extensions. A library turntable helps select candidates. Acceptance is the asset under Thrum's moving camera and changing light.

## A standing queue

When a builder has no eligible engine work, take the next needed asset family. First deliver the close spruce and distinct mid-distance crown blocking the walking stand (WP4). The standing queue continues with the CC0 bank kit (WP1), the shoulder fir revision for the backlit walk (WP5), the full trail-to-skyline plant family (WP2), a deer and a suitable bird (WP3), then the gaits and activities a herd and a flock need (WP6), once FAUNA WP3 may build. SHOWCASE WP15 named two more, which gate it: the ground kit (WP7) and close crowns for the climb (WP8). The library already has 42 tree forms, 28 understory forms and authored wind loops. Inspect those as inputs. Its coastal and garden wildlife supplies possible bird source material. The forest mammal is missing. Use material, species, life stage, silhouette and camera distance to select a small coherent set. One accepted tree shown in several real views is worth more than a catalogue of unreviewed variants.

Deliver the rock and deadwood at authored size in metres, Y up, with the intended ground-contact plane at local y = 0. Record that convention with the pinned kit. Both the proving ground and TERRAIN can seat either prop at unit scale by aligning its contact plane to the bank surface at the placement point. Judge the cleanly staged kit placed this way at walking distance in morning and grazing light.

The lead can assign distinct unclaimed packages in the owner's asset library alongside one another, even while the next engine integration is gated. Record the claimant, family ID, target shot, licence and expected retained output before generating. Only the assigned module builder changes its plan delivery and consumer pin. If a necessary family is holding a scene milestone, finish that delivery. After the planned deliveries, keep taking bounded improvements from the last running-scene review (crown against the sky, bank transition, bird silhouette, drink contact). Complete one visible improvement, record its old and new pins and nominate the next. Additional asset work never postpones acceptance of a qualifying scene.

## Walking-height crown delivery

WP4 supplies two separately authored crown forms. Build the close spruce from high-detail 3D branch components grouped into compact, uneven masses around its leader. Author the mid-distance tree’s overall outline and branch openings at its projected size. It must remain distinguishable among the rear trees when the foreground spruce overlaps it. On the Mount Shann approach, backlit outer boughs break up the skyline while adjoining shaded interiors can read as one mass. On the walking approach, tips of the close spruce should pass across its trunk or farther foliage as the camera moves. Once the camera stops, the overlapping middle boughs should still give the crown volume, even where adjoining boughs share a patch of shade. [Evening walk up to Mount Shann](https://www.youtube.com/watch?v=Du84P1o9l4o)

FOREST-ASSETS owns bough geometry, mesh normals and baked ambient occlusion. The retained spruce estimates shelter from neighbouring shoots and bakes it into the cutout’s base colour. The existing draw accepts authored vertex normals, including normals shaped around a bough or crown. Coverage remains in alpha and the paired linear mask carries wind weights. A material that lights foliage by thickness would split ownership at the product boundary. FOREST-ASSETS would author the thickness values and VEGETATION would own their runtime use with the scene Sun on both targets. WP4 uses the retained material. The transmission trial brightened the rear trees along with the spruce and left the late overlap in place, so it supplies no reason to gate WP4 on that renderer feature. [Guerrilla’s foliage production notes](https://media.gdcvault.com/gdc2018/presentations/gilbert_sanders_between_tech_and.pdf) · [Controlled depth and lighting trials](../../../.orchestrate/evidence/FOREST-ASSETS/WP4/depth-studies/index.md) · [VEGETATION shading design](../VEGETATION/DESIGN.md#from-planted-tree-to-shaded-crown)

Use the walking-stand proving ground at retained checkpoint `d8f9af0579a8` for the WP4 audition before VEGETATION WP1 merges. In the audition fixture, bind the restored close spruce and mid-distance crown to separate foliage batches at their respective planting positions. Keep the rear trees, walking-height camera, spacing and low Sun from the checkpoint. On Mac Metal and hardware Chrome select its alpha-tested `cutout` foliage path with still wind and the target’s restored cutout meshes and base-colour textures. Frame a rear tree’s edge behind a transparent patch between two painted boughs of the mid-distance crown. At normal viewing size that edge must show through the patch and disappear behind the adjacent bough. Retain the target pins with the new held view and short walk so the reviewer can repeat the audition. The earlier held view and 4.7-second frame show the radial sprays and merged silhouettes that prompted the replacement. VEGETATION owns wind, caster and stand-cost qualification. [Checkpoint handoff](../../../.orchestrate/evidence/VEGETATION/WP1-handoff.md) · [Walking stand inspection](../../../.orchestrate/evidence/VEGETATION/WP1/window-stand-inspection.md)

For each form, derive the comparable opaque geometry and tightly clipped, coverage-preserving cutout from the same master. Keep the principal silhouette and root pivot across both. Bound the work at authoring time by removing hidden geometry and empty card area where overlapping boughs would shade the same pixels repeatedly in colour and shadow. Deliver the meshes, foliage and bark textures, and their paired wind masks by target pin with the recovery and rights record below. WP2 reuses accepted source work and owns the reduced meshes, far-view atlases and understory delivery.

### Shoulder fir on the backlit walk (WP5)

In the retained grove the same shallow tiers appeared in opaque geometry and cutouts on the turn. Changing haze separated the trees in colour but weakened the ground shadows. Shape the shoulder fir’s middle and lower boughs in depth so that projecting shoots cross the foliage behind them in motion and the overlap still reads when the camera stops. Use the existing draw and cutout material. The accepted spruce, planting roots, camera and evening light anchor the comparison. Judge the fir as part of the stand on Mac Metal and hardware Chrome. The earlier WP4 walking publication and WP2 plant family each retain their own pins and restore paths. WP5 hands the revised walking publication to VEGETATION under the same plant weights and recovery contract. [Grove comparison](../../../.orchestrate/evidence/VEGETATION/WP1/backlit-grove-open-34c61cd0c/inspection.md)

## Ground kit (WP7)

SHOWCASE WP15's forest floor is one orange soil with two plant forms standing apart on it
([run record](../../../.orchestrate/evidence/SHOWCASE/WP15/run.md)). WP7 delivers what the ground and its cover are made of, as one kit authored
together so that a plant's colour at its root is the colour of the material under it. TERRAIN WP3 draws the
materials and VEGETATION WP4 the plants.

- **Ground materials.** Needle litter with twigs and cones, moss, damp soil, river cobble, weathered granite face
  and scree. Each tiles without a visible repeat over 8 m, carries base colour, normal and roughness at a recorded
  size in metres per repeat of at most 2 mm a texel, and a height channel for blending. The granite and scree
  must hold up on a vertical face as well as on the level.
- **Cover forms.** At least three grass clumps of different height and habit, a low herb or moss cushion, a
  bilberry-like shrub, a conifer seedling, and loose twig and cone litter, beside the woodland fern WP2 delivered.
  Each is a low mesh that reads from above as well as from the side, with the family's
  [branch weights](#plant-family-format) in its paired mask and zero weight at the root.
- **The kit's descriptor.** For each material its products and size per repeat; for each form its mesh, mask,
  footprint radius and height in metres, the materials it belongs on, and the density per square metre at which it
  was auditioned. VEGETATION and the scene read the densities as a starting point, not a rule.

Prefer CC0 scans for the materials and the library's 28 understory forms and Blender for the cover. The
[rights and recovery rules](#exact-pins-rights-and-recovery) apply to every input.

Audition it in the proving ground on both targets as one hand-placed patch of forest floor, about 12 m across,
with each material and every form at its auditioned density, a kit rock and a trunk in it, in morning and grazing
light and from standing height looking down and along. The existing foliage batches draw a patch this size; the
running carpet is VEGETATION WP4's.

The audition judges what the kit owns: each material and each form reading as what it is when seen close, the
granite on a cut face, the plants distinct from each other and agreeing in colour with the material at their roots,
and their form in grazing light. The reference for those is Red Dead Redemption 2's forest floor in Tall Trees and
on the Mount Shann approach. The patch can't show whether the whole floor reads as that reference, because it has
no foliage shadows on the ground, no conifer stand over it and plain ground round it. That judgement, including
whether the litter knits with its cover from 2 to 10 m, is made first in the full scene: question 1 of VEGETATION
WP4.1 and WP4.2, on the TERRAIN WP3 valley with this kit under the proving ground's conifers, and again on SHOWCASE
WP15's walk. The bar is the same there. When that judgement names something the kit must change, such as a
material's contrast at distance or small debris geometry, the lead commissions it as the next numbered package here.

## Close crowns on the climb (WP8)

The WP2 family's near representation is the cutout pair, one clipped shoot to a card. From the walking stand's
distance it passed. On SHOWCASE WP15's climb the camera passes within a few metres of a crown and looks along the
boughs, and the cards read as flat fans of one green. WP8 revises the family's two crowns for that distance and
keeps everything farther out.

The crown must hold between 2 m and 15 m, from below, alongside and looking down a bough: needles with depth
across a shoot, no shoot that turns edge-on into a line, and tone that varies from the shaded interior to the
lighter tips. How is the builder's choice among what the [walking-height delivery](#walking-height-crown-delivery)
already holds and the draw already takes: the needle geometry as a near tier cut to what a few close trees can
afford, shoots crossed or cupped so none is one plane, normals shaped round the bough, and the baked shelter
carried further. A material that lights needles through their thickness stays VEGETATION's, as that section says;
propose it in the log if the audition shows it is what is missing.

Deliver it as a new family root in the [plant family format](#plant-family-format), with the reduced meshes, both
atlases and the view table baked again from the revised masters wherever the silhouette changed, so the handoff
from near crown to reduced mesh to far view holds as VEGETATION WP2 proved it. The WP2 root stays restorable and
its consumers keep it until they move. Triangle counts and cutout coverage for each tier go in the pins, because
VEGETATION's canopy cost reads them.

Audition it in the proving ground's forest on the climb, on both targets, at the held sunset and with the Sun
overhead, passing a spruce and a fir at 2 to 4 m and looking up through them, then backing away through each
handoff. The reference is the on-foot approach to Mount Shann.

## Sources and tools

For what the current AI asset tools can do, where they fall short and what people do about it, see [the AI asset tools guide](../../asset-tools/README.md). It is context, not a method: the choice of tools and route is the builder's.

Use procedural or hand-authored branches and crown structure for trees. Recover characteristic leaders, irregular branching, gaps and old and young silhouettes from multiple angles. Produce the full and reduced meshes and bake the octahedral impostor views once from the selected crown. Deliver them together in the plant family format below. In the proving ground, select each representation individually at the same projected size. Hold the skyline or overlook camera fixed and light the crown from opposite sides with the scene Sun. Its lit side should move as it does on the full geometry while the leader, silhouette and branch gaps hold.

Stage the selected understory alongside the crowns for a walking-distance inspection. Restore the selected masters by pin into clean staging, run the Blender recipes and cooker, and compare the resulting native and web deliveries with their pins.

For a hero prop or animal use Tripo3D's v3 REST generation, retopology, rig-check, matching quadruped or avian rig, and retargeted clips as applicable. Record actual generator, model versions, authorized input, task IDs and credit use. Resume an existing task after a timeout. Download selected stages during the vendor retention window. Pin the result itself because a repeated generation can differ. The owner's key is injected as `TRIPO_API_KEY` in the authoring process environment only. Keep credentials and signed URLs out of commands recorded in logs, files, manifests, evidence and bundles. Work against existing licensed credits and authorized inputs. Request new spend or unresolved redistribution terms from the owner. If access or rights are pending, continue Blender/CC0 work, including a hand-authored animal if needed.

Use `/opt/homebrew/bin/blender --background` with versioned scripts for scale/orientation, mesh cleanup, retopology, UVs, PBR bakes, normals, LODs, weights and clip export. Review feet, muzzle, wings and loop boundaries after retargeting. Author or repair idle, walk, drink and flight where presets fall short. Validate exported glTF and its required extensions against the actual cooker. Resolve unsupported compression in the authoring step. Supply named clips and their root convention. Compare the selected source and cooked silhouette in the engine at intended distances. [Tripo API v3](https://developers.tripo3d.ai/en/docs/introduction), [rig support](https://developers.tripo3d.ai/en/docs/animations-rig), [Blender glTF export](https://docs.blender.org/manual/en/latest/addons/scene_gltf2.html).

### Animals for a herd and a flock (WP6)

FAUNA WP3 poses its herd and flock through [ANIMATION](../ANIMATION/DESIGN.md)'s rig, which needs more of an
animal than WP3 delivered: several gaits as in-place loops on one skeleton, named feet, and a clip for each
activity. WP6 extends WP3's deer and hawk from their own masters and recipes, with no new species.

- **The deer's locomotion set.** An idle, the walk, a trot and a gallop, each an in-place loop on the deer's
  skeleton. A turn on the spot to each side is welcome and not required.
- **The deer's rig.** Four named hooves, each with its leg chain, of two segments in front and three behind; the
  spine and neck joints that bend into a turn; and a look chain of neck and head. Each is declared as ANIMATION's
  cooker admits it.
- **The deer's activities.** Graze, as a loop. Drink, which WP3 delivered. Lie down, played once and followed by
  lying, a loop. Get up, played once.
- **A hind.** A second skin on the same skeleton, without antlers, so a herd is not nine bucks. FAUNA draws a
  fawn as a hind at a smaller scale, so the hind must hold up at that size.
- **The hawk's activities.** Perched, as a loop with folded wings. Take-off, flap and glide, which WP3
  delivered. Land, played once, from spread wings to folded.

The cooker finds each gait's stride, contacts and matching phases from the loops. A hoof that the cooker reads as
planted while it swings will lock in the air, so author contacts cleanly and override one only with the reason
recorded. The delivery's descriptor states a gait's stride as the distance covered in one cycle, which is what
the cooker derives. WP3's `walk_stride_m` gave the stance sweep, which is shorter.

Audition the delivery in the lit animation scene with the rig posing the animals from committed motion,
activities and a look target, and no pose written for the audition. Publish it beside WP3's publication, under
its own pins. FAUNA WP2 and the external showcase keep using WP3's until they choose to switch.

## Plant family format

FOREST-ASSETS WP2 delivers one pinned family descriptor per target through the existing publication. It identifies the full and reduced meshes, the linear wind mask paired with each deforming mesh, and the two crown atlas textures with their view table. The earlier WP4 delivery uses the same mesh and branch-weight convention for both walking-height crowns. VEGETATION WP1 can load those products before the WP2 view atlases exist.

- **Branch weights.** Bake red for trunk or stem sway and green for branch or tip motion, both in [0, 1] and both zero at the root. Give corners with different weights distinct, padded UV0 mask addresses at the base level on each deforming mesh. UV0 participates in the cooker's weld key and travels with the cooked vertex on reorder. A vertex at that UV therefore recovers its own weights even at a split branch seam.
- **View selection and orientation.** All views use the cooked mesh's right-handed, Y-up frame in metres. Record a common crown pivot. For each orthographic capture give the unit direction from pivot to eye, camera right and up, width and height in metres centred on the pivot, and the interior tile rectangle in atlas pixels (origin top left, columns right, rows down). Both atlases use the same rectangles. Identify neighbouring tiles by triangles of capture directions on the octahedral map, including the seam. Cover the direct and reflected eyes, the above-canopy overlook and the directions from which the Sun casts crown shadows on the route.
- **Texels.** The colour atlas holds unlit sRGB base colour in RGB and linear coverage in alpha. The data atlas is linear. Its RGB stores the visible surface's unit normal in mesh-local XYZ, encoded as half the normal plus 0.5 in each channel. Decode and renormalise before lighting. Alpha stores the frontmost covered surface's depth, normalised from 0 at the tile's near plane to 1 at its far plane. The table gives both plane offsets in metres from the pivot, measured along the eye-to-crown direction. For a covered texel, interpolate those offsets and move that distance along the eye-to-crown direction from its position on the pivot plane. A gap has zero coverage and contributes no surface.

Use the same asymmetric crown for the restore and consumer proofs. Identify two branches with different authored tip weights, a skyline gap and a pair of overlapping boughs in the master. These give both builders landmarks for checking weights, view orientation and front-to-back order against full geometry.

## Exact pins, rights and recovery

The owner's library at `/Users/ryannel/Workspace/asset-library` is the authoring home. Use its existing `factory/environments`, `factory/materials`, `factory/props` and `factory/wildlife` packages for selected masters, recipes and package records. Keep heavy selected deliveries beside their package in the library's declared storage. Record byte lengths, content hashes, dependency hashes, tool versions, source/author, URL or task, licence evidence, attribution and permitted destinations per asset, including baked inputs. Prefer CC0. Raw and derived redistribution-limited assets stay outside Thrum, its fixtures, the distributed game and public web bundles. A private candidate can be auditioned from local staging. The final reproducible route uses a fully cleared closure. [Poly Haven](https://polyhaven.com/license), [ambientCG](https://docs.ambientcg.com/license/).

Thrum tracks small recipes, permitted test fixtures and its import record at `docs/provenance/FOREST-ASSETS.md`. The external showcase owns the scene manifest and exact pins with selected distributable products staged into its local native/web package. When a delivery has different cooked products for native and web, supply the content pin and intended target for each so the game can declare both variants in that manifest. Neither host resolves an absolute library path or fetches from Tripo at runtime. Validate the entire staged closure, including hashes and rights, before atomically switching the game pin. Keep the prior pin usable until the new delivery restores and runs in a clean staging directory. Record master recovery status and test a restore from versioned storage or a declared durable store before claiming recovery. There is no assumed remote backup, upload or publishing step.

Use an owned, space-budgeted `tmp/<task>/` for candidates and caches. Keep compact review records and selected T2 captures in `.orchestrate/evidence/FOREST-ASSETS/`. Use the evidence manifest/store for necessary bulk review recordings only. Verify retained sources and dependencies before removing owned scratch and rejected variants. [Asset lifecycle](../../ASSET-LIFECYCLE.md).
