# RAY-TRACING plan

Ray-traced shadows and ambient occlusion on the Mac, and the lit colour a reflected ray sees, through wgpu's
ray queries, with the portable methods as fallback and reference. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-5-ray-tracing-and-mesh-shaders-on-the-mac)

Before any work package, read [Proof](DESIGN.md#proof), [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the seam rulings for track 5](../ARCHITECTURE.md#seam-rulings-for-track-5),
[Exact baselines](../ARCHITECTURE.md#exact-baselines) and
[the planning probes](../../../.orchestrate/evidence/RAY-TRACING/planning-probe/README.md), whose source shows the wgpu calls
that work on this Mac.

## Open for the human

- Assumption: "ray tracing" is planned as shadows from the Sun and from lamps, soft Sun shadows, ambient occlusion and, from 12 December 2026, what a reflected ray sees, which water uses for its reflections. Global illumination and reflections on glossy props and ground are `LIGHTING`'s, from 20 December 2026.
- Assumption: what a reflected ray hits off screen shows in one flat colour for each object, rightly lit and shadowed, with no texture and no lamp light. So at dusk and at night, something lit only by lamps and off screen reflects nearly black. Water shows the real picture for whatever is also on screen. Full materials would be a later, costlier level.
- Assumption: nothing here is on the road to the V1 exit, and no piece earns a place on it. Every effect is off unless a scene asks, the exit's three rows are not touched, and the last work package waits for `SHOWCASE` WP8.
- Assumption: nothing ray-traced is on by default, on this Mac or any other. A person turns it on with one launch setting, and on a machine that cannot trace rays the same launch draws shadow maps and says why. That setting gives traced, soft Sun shadows; lamp shadows and traced ambient occlusion are separate settings. The last work package records how the valley looks as that setting launches it on this Mac, and with every effect on, and what it costs beside shadow maps, timed while other builders work, and claims no measured win. The other choice is to make traced Sun shadows the default on this Mac, in the showcase too. That changes the V1 exit and needs the measured win.
- Assumption: ray effects exist only on the Apple tile recipe, so the one setting also moves a launch that names no recipe from the portable recipe, today's default, to Apple tile, on a Mac that traces rays and supports that recipe. The portable recipe stays the reference on this Mac: a launch that names it draws shadow maps with the setting on, and reports why.
- Assumption: lamp shadows have no portable version. Chrome, and a Mac on the portable recipe, show the scene without them. Ambient occlusion has one from `ATMOSPHERE` WP14, by the owner's amendment of decision 34 on 27 November 2026: where rays cannot run, a scene that asked for traced occlusion shows the screen-space method.
- Assumption: with soft shadows on, a moving shadow's body is traced in the frame it is drawn, at the cost of one more ray for each lit pixel. Its soft edge, and ambient occlusion, follow a moving caster a few frames late, the edge a fast shadow has just left shows for one more frame, and ground that has just come into view has a hard-edged shadow for one frame. The other choice is a depth prepass, a second draw of the scene's geometry every frame.
- Assumption: the structure holds everything in the scene, on screen or off, so that lamps and a low Sun are shadowed by what the camera cannot see. Its cost grows with the scene, not the view.
- Assumption: the air's shafts, fog and clouds keep reading shadow maps, so their shadows are as they are today.
- Assumption: a material's alpha does not cut a hole in a shadow. It does not today either.
- Assumption: a coarse rounded prop is lit wherever its smooth shading faces the Sun, so it shows no dark facets where its flat triangles turn away first. The cost is one narrow case: at the open rim of a single-sided shell, a thin part of the same mesh lying within the few centimetres between the flat triangles and the smooth surface they stand for may cast no shadow on that strip.
- Assumption: when frames run late with ray effects on, the governor lowers the resolution first, then turns traced ambient occlusion off, then makes the Sun's shadows hard-edged, and brings each back when there is room. A warm Mac shows no traced occlusion. The other choice drops occlusion and soft edges together at the last step.
- Assumption: the governor does not lower lamp shadows, so a night scene with many lamps is relieved only by lower resolution.
- Assumption: these work packages take a builder only when no V1 work package can start. Their order among the other work that is off the exit (water, clouds, the 2D engine, the review's fixes) is the lead's to choose.
- Assumption: wgpu's ray tracing is marked experimental. A fault in wgpu that Thrum cannot work around stops the work package until `APPLE-PRESENTATION` WP10 brings a pinned copy of wgpu's Metal backend, and nothing is reported upstream without the owner.
- Assumption: under the owner's bar of 17 November, every shadow and occlusion is judged by eye, and no ray is held to a CPU reference. Tests keep to rays whose answer is plain from how their scene was built, and to what the structure holds.

## WP1 On the Mac, the moving 10,000-entity scene is held in a ray-tracing structure, rebuilt every frame at the poses that frame draws: done

[review](../../../.orchestrate/evidence/RAY-TRACING/WP1-review.md)

## WP2 The whole valley is in the ray-tracing structure, terrain and cooked meshes included, on screen or off, and an edited mesh is replaced there in the frame it changes on screen: done

[review](../../../.orchestrate/evidence/RAY-TRACING/WP2-review.md)

## WP3 The Sun and lamps cast ray-traced shadows in the valley on the Mac: right at contact and at any distance, with hard edges: done

[review](../../../.orchestrate/evidence/RAY-TRACING/WP3-review.md)

## WP4 Sun shadows soften with distance from what casts them, and the Sun dims smoothly as it sets behind a ridge: done

[review](../../../.orchestrate/evidence/RAY-TRACING/WP4-review.md)

## WP7 The renderer's tests type-check for Linux and Windows again with its counters on, so the cross-target check on main passes: done

[The log](LOG.md) has the cause.

## WP10 When frames run late with ray effects on, the governor turns traced occlusion off, then makes the Sun's shadows hard, and brings each back when there is room: done

[review](../../../.orchestrate/evidence/RAY-TRACING/WP10-review.md)

## WP8 A ray sent by another module's pass comes back with the lit colour of what it hit: a view of the valley made only of such rays shows its ridges, props and movers under this frame's Sun, shadow and sky: done

[review](../../../.orchestrate/evidence/RAY-TRACING/WP8-review.md)

## WP9 A scene with water in it can trace rays on this Mac: with the water, its craft and its floats in the scene, a ray request resolves as asked, and a failed attempt leaves the water as it was: done

[review](../../../.orchestrate/evidence/RAY-TRACING/WP9-review.md)

## WP5 Props and terrain are grounded: sky light is dimmed in creases and where things stand close together: done

[Metal proof](../../../.orchestrate/evidence/RAY-TRACING/WP5/README.md)

## WP6 A person turns ray-traced shadows on for this Mac with one launch setting, the record shows how the valley looks with them and what they cost beside shadow maps, and where rays cannot run the same launch draws shadow maps: done

[review](../../../.orchestrate/evidence/RAY-TRACING/WP6-review.md)

## WP11 Where a device cannot trace rays in hardware, a compute tracer answers a module's batch of rays with the same lit colour at each hit, in Chrome and on any Mac recipe

[The compute tracer](DESIGN.md#the-compute-tracer-wp11). Its first caller is `LIGHTING`'s probe volume, which
WP2 of that module builds on hardware rays first, so the batch interface exists before this work package and
the probe tests are ready to run against a second provider. WP8.2's fixture is the equality's ground.
