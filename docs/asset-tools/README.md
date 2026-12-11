# AI asset tools: context for the valley

**What we're after.** The forest valley should read as a shipped high-end game in motion, at real-time cost on Mac
and in Chrome. Assets are judged in our engine, at the game camera, under our light, against the module's
inspection list. How you get there is your call. Below is what the current tools can do, where they fall short,
and what people do about it. It was researched on 11 Dec 2026 and is untested, so check a tool's docs before
relying on it. Detail and sources are in [3D tools](tools-3d.md), [image and material tools](tools-image.md) and
[skills](skills-adopted.md).

## Tools

**3D generators: Tripo, Meshy, Rodin, Hunyuan (hosted).**
- What they do: turn an image or text into a textured mesh in minutes. Their APIs also offer delighting, quad
  remeshing, low-poly output with a baked normal map, part splitting, UV unwrapping and rigging, including
  quadrupeds.
- Where they fall short:
  - thin and many-part forms, such as foliage, needles and branches;
  - consistent scale and style across a set;
  - topology and UVs;
  - lighting baked into the textures.
- No public test covers rocks, cliffs or vegetation.
- Common mitigations: shared reference sheets and palettes across a set; delighting; remeshing and baking from
  the untouched high-poly; comparing generators on our own assets.

**Image models: Nano Banana 3 (Gemini API) and others.**
- What they do: reference and turnaround sheets, concept art, textures, edits and cut-outs with true
  transparency.
- Nano Banana 3 can also paint depth, normal and segmentation maps aligned with the image.
- Where they fall short:
  - Those maps come back as colour pictures encoded by your prompt, and normals are in camera space.
  - Relative depth is usable, but metric depth isn't.
  - Multi-view consistency is unproven.
- Common mitigations: spell out the encoding in the prompt; feed the clean colour image into each map request;
  combine depth for large forms with normals for fine detail in code.

**Material tools: PATINA, Material Maker, Substance Sampler.**
- What they do: turn an image or text into a PBR set, often tileable. PATINA does this on fal; Material Maker is
  open source; Substance Sampler converts images to materials and removes baked light.
- Where they fall short: tiling seams and visible repetition over large areas, and baked lighting in moss and
  litter.

**Blender 5.2, headless.**
- What it does: everything around the generators, including cleanup, retopology, UVs, baking, LODs, atlases,
  geometry nodes and glTF export.
- Where it falls short: geometry-nodes Python changed in 5.2.

**glTF command-line tools: gltf-transform, meshoptimizer/gltfpack, Khronos glTF-Validator.**
- What they do: inspect, optimise, simplify and validate glTF files.

## Pitfalls that fail silently

- Data maps (normals, roughness, height) handled as colour. They must be linear, lossless and in one agreed
  normal convention.
- Generative upscaling of data maps.
- Baking before cleanup.

## Skills

- **Gemini:** Google's `google-gemini/gemini-skills` (official).
- **Blender:** `EL4CTEO/blender-skills` (MIT, widely used, young). It runs headless; read and pin what you use.
- **Meshy:** an official MCP.
- **Tripo:** its MCP needs a browser sign-in, so its REST API suits unattended work better.
- **GUI-bound Blender MCPs** don't run unattended.

## Limits

- **Spending:** any API spend needs the owner's go-ahead.
- **Non-commercial tools:** Ubisoft CHORD, TRELLIS.2's dependencies and some depth and normal estimator
  checkpoints are research-only or non-commercial, fine for judging but not for shipped assets.
- **Hunyuan's open weights** exclude the UK and EU.
- **Commercial terms:** check before shipping.
