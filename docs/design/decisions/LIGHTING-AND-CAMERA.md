# Light first, then reconstruction, then the camera

**The choice.** Light reaches the picture in four steps, and every effect belongs to exactly one of them.

1. **The surface** says what a material is: colour, roughness, normal, glow, how much light a thin leaf passes.
2. **The light** adds the Sun, the lamps and one evaluation of the indirect light.
3. **Reconstruction** turns the drawn size into the output size.
4. **The camera** does what a lens and a film do; bloom and an eye that adapts are built. Then exposure, the tone curve and encoding.

[LIGHTING](../../plans/LIGHTING/DESIGN.md) and [POST-PROCESS](../../plans/POST-PROCESS/DESIGN.md) say how each is built. An
effect that fits two steps gets built twice, and the two then disagree.

**The rules that are easy to undo:**

- **A surface has one source of indirect light.** Ask `ambient_irradiance` and `indirect_radiance`, by position and pixel. A
  term that knows a direction better replaces the coarser answer. It is never added on top, or corners glow.
- **The sky is asked by direction alone.** `environment_diffuse`, `environment_reflection` and `ambient_source` describe a
  source at infinity. Water, cloud and other media read those. Bounced light changes what reaches a surface, not what the
  sky sends.
- **Camera effects come after reconstruction and enter no history.** Blur put before it gives the upscaler pixels whose
  motion is wrong, and each upscaler then smears them in its own way.
- **Exposure is one sample for each view.** Lens values may shape blur and never brightness, or a wide aperture darkens the
  game.
- **An effect a scene did not ask for costs nothing:** no pass, texture, binding or shader text.

**What a game decides, and the engine does not:** what is in focus, where one look gives way to another, which lamps are
lit, and any stylised filter.

**What is left out, and why:**

- **Light volumes and voxel cones** leak through walls. Probes that know how far they see do so much less.
- **Baked light that a scene must have.** An edit would wait for it. Bakes are allowed as an extra
  ([LIGHT-BAKING](../../plans/LIGHT-BAKING/DESIGN.md)).
- **A buffer of normals and roughness.** Light traced for each pixel would need one before shading. It would come from a
  depth prepass, not a fourth colour target, because every pipeline that draws in the forward pass matches its three.
- **Blurred light under skin,** in screen space, because it too needs another colour target.
- **Clusters that change detail by themselves, and virtual shadow maps.** No scene has needed them. The first needs a
  hierarchy from the cooker and the second needs depth before shading.
