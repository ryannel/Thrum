# Lighting and the camera, designed as a whole

20 December 2026. **Selected; two new modules and work packages in four existing ones. Nothing is on by default.**

The owner, 20 December 2026, in chat:

> I think we're post V1 already. Let's get GI in now and just start fleshing out and polishing up Thrum. Please
> look at each of these feature requests holistically. Assess what fits in a modern powerful game engine,
> compare it to how unreal and unity or other major engines implement it and build in a cohesive design.
> Rejecting a feature as something the game will need to develop is a viable answer.

So the deferral of global illumination in [the post-V1 foundations decision](POST-V1-FOUNDATIONS.md) is lifted,
and the plans treat V1 as behind us. Cluster level of detail and virtual shadow maps stay where that decision
left them: nobody has asked for them.

The requests came from a Codex session working on water, air and weather, which found five things missing from
the general 3D renderer: local diffuse bounce or probe global illumination; bloom, a colour-grading LUT, depth of
field, motion blur, chromatic aberration and vignette; a subsurface or thin-translucent material; eye adaptation
from scene luminance; and glossy screen-space reflections. This record judges each against what Unreal, Unity,
Godot and Bevy ship, says what Thrum builds and what a game builds, and fits what stays into one design.
[The module list](../../plans/ARCHITECTURE.md#track-14-lighting-and-the-camera-as-one-design) holds the modules,
rulings and order; [LIGHTING](../../plans/LIGHTING/DESIGN.md) and
[POST-PROCESS](../../plans/POST-PROCESS/DESIGN.md) hold the mechanisms.

## The design in one page

Light reaches the picture in four stages, and each request belongs to exactly one of them.

| Stage | Where it runs | What it owns | Module |
|---|---|---|---|
| 1. **The surface** | The surface step of the forward shader (C08) | What a material is: base colour, metalness, roughness, normal, occlusion, emission, and from this design how much light a thin surface passes | `LIGHTING` for the closure; `COOKED-DRAW` and the scene's material records for the values |
| 2. **The light** | The light step of the forward shader, at render extent | Direct light (Sun, lamps) and the one indirect-light query of C08, which now has four answers: the sky, ambient occlusion, bounced light and glossy reflection of the scene | `ATMOSPHERE` for the sky, the Sun and occlusion; `LIGHTING` for bounced light and reflections; `RAY-TRACING` for rays |
| 3. **Reconstruction** | Between render extent and output extent | One sharp scene-linear image for each view, with its exposure sample | `APPLE-PRESENTATION`, unchanged |
| 4. **The camera** | After reconstruction, at output extent, in scene-linear colour | What a lens and a film do to that image: depth of field, motion blur, bloom, the grade, vignette and chromatic aberration, and a meter that reads the image to set the next frame's exposure. Then the display's tone response and encoding, as today | `POST-PROCESS` for the chain and the meter; the display's operators stay where they are |

Five rules make it one design and not five additions.

1. **One query for indirect light, each direction answered once.** C08 already says that nothing lights a
   surface indirectly outside one query by position, normal, view, roughness and pixel. This design gives it
   its answers and their order. For diffuse light: a nearby surface that blocks a direction answers with its
   own lit colour (the screen-space bounce); an open direction answers from the far field, which is the probe
   volume where a scene has one and the sky where it has not. Ambient occlusion is the fraction of directions
   that are blocked, so the two parts never overlap. For glossy light: the scene's own image where a reflected
   ray finds it on screen, and otherwise the environment's reflection product, dimmed by how much of the open
   sky the diffuse answer says the point sees.
2. **A ray hit is lit by the same query.** A probe's ray and water's reflected ray shade what they hit through
   the light step (C08). The hit's indirect term becomes the query by position, so a hit inside a room is lit
   by the room, light bounces more than once without a second mechanism, and water's reflection by ray shows
   bounced light with no change to water.
3. **The camera chain reads one image and enters no history.** Every camera effect runs after reconstruction
   on the scene-linear image, so MetalFX and TAAU see sharp input with true motion vectors, and a camera effect
   can never contaminate a temporal history. The chain reads the frame contract's depth and motion and adds
   nothing to it.
4. **Exposure stays one sample for each view.** The scene-luminance meter is a third meter beside fixed gain
   and the incident meter. It writes the same exposure sample by the same path, a frame late as today, with no
   readback. Aperture and shutter shape blur and never brightness.
5. **A scene asks, a person chooses how much.** Each capability is a request fixed when the scene is prepared
   (C04): a scene that does not ask prepares no pass, texture, binding or shader text for it and draws the bytes
   it drew. A [quality setting](../../plans/GLOSSARY.md#quality-setting) chooses the level, a preset sets them
   together, and the governor may lower the runtime values. No level changes what a query returns to a game.

## Each request, judged

| Request | Unreal | Unity | Godot, Bevy | The call |
|---|---|---|---|---|
| **1. Diffuse bounce, probe GI** | Lumen: screen traces, then a world-space surface cache, by hardware rays or distance fields. Baked lightmaps and volumetric lightmaps elsewhere | HDRP: screen-space GI, ray-traced GI, and baked Adaptive Probe Volumes with sky occlusion. URP: baked probes | Godot: SDFGI, VoxelGI, SSIL, baked LightmapGI. Bevy: baked irradiance volumes, Solari by hardware rays | **Engine.** Two methods behind C08's query: a screen-space bounce on every device, and a probe volume lit by rays, with hardware rays on Metal and a compute tracer where a device has none. No bake |
| **5. Glossy screen-space reflections** | Lumen reflections; screen-space reflections before it, faded out by roughness | HDRP and URP ship SSR over reflection probes | Godot ships SSR; Bevy ships SSR on its deferred path | **Engine.** Traced in the light step against the last submitted frame, as id Tech 6 did in its forward pass. Wet ground needs no change: wetness lowers roughness in the surface step and the query does the rest |
| **3. Thin translucency, leaves** | The Two Sided Foliage shading model | HDRP's Translucent material type; SpeedTree shaders in URP | Godot's backlight and transmittance; glTF's `KHR_materials_diffuse_transmission` | **Engine.** A second closure of the light step: a thin surface passes diffuse light from its far side, with the Sun's shadow, lamps and the indirect query all honoured |
| **3. Subsurface (skin, wax, snow)** | Subsurface Profile: a screen-space diffusion blur over a separate diffuse target | HDRP diffusion profiles, the same way | Godot: screen-space, on its clustered renderer | **Engine, sequenced later.** The screen-space form is rejected for now: it needs a diffuse-only colour target, and the forward triple stays three (C07). A pre-integrated closure fits the forward shader and is planned as a heading that waits for the first close-up that needs it |
| **2. Bloom** | A threshold-free downsample and upsample chain before the tone curve | The same chain in HDRP and URP | Godot's glow; Bevy's bloom, the same chain | **Engine.** The Call of Duty: Advanced Warfare chain, energy-conserving, no threshold |
| **2. Colour-grading LUT with identity** | Every grade control bakes into one LUT sampled once per pixel; an authored LUT can be blended in | The same in HDRP and URP, in a log space ahead of the tone curve | Godot: adjustments and a 3D LUT. Bevy: grading parameters | **Engine.** One scene-referred 3D LUT ahead of the tone response, so SDR and EDR share it. The engine bakes it from named controls or takes a game's table. No grade selected is no pass |
| **2. Depth of field** | Gather-based, from aperture, focal length and focus distance | HDRP: physically based, after TAA | Godot and Bevy: bokeh blur | **Engine**, from lens values. **Game:** what to focus on. The engine reads no depth back to choose a focus distance |
| **2. Motion blur, object and camera** | Tile-based reconstruction filter after temporal upscaling | The same family in HDRP | Bevy the same; Godot ships none | **Engine.** It needs the motion vectors and a pass after reconstruction, which only the engine has |
| **2. Chromatic aberration, vignette** | In the tone-mapping pass | In the final pass of HDRP and URP | Bevy ships chromatic aberration; Godot neither | **Engine**, off by default, as text in the display pass: a game cannot add a pass there, and both cost almost nothing |
| **4. Eye adaptation from scene luminance** | Histogram auto exposure with bounds, speeds and metering weights; the default | HDRP: automatic and histogram modes. URP: none | Godot and Bevy: auto exposure | **Engine**, beside the incident meter and bounded by it where a game asks |

## What a game builds itself

- **Which thing is in focus, and when.** A game sets the focus distance each picture from its own rule or a
  query. Unreal's tracking focus and Unity's Cinemachine are camera-rig features; the game SDK's rig may offer
  one later, on the same value.
- **Where a look applies.** Unreal and Unity blend post-process volumes by where the camera stands. Thrum takes
  one set of camera effects for each picture, and a game blends its own values between a cave and a field. The
  values are plain numbers and a grade baked from numbers, so the blend is arithmetic in a frame function.
- **Lens dirt, flares, letterboxing and stylised screen filters.** Art or taste, and nobody asked. A game that wants one
  uses its own full-screen stage. River Gun asked for that stage, film grain and a lens that bends, and
  [`POST-PROCESS` WP9](../../plans/POST-PROCESS/DESIGN.md#what-a-game-draws-in-the-chain-wp8-and-wp9) takes them after the first release.
- **Which lamps are lit and what light means in play.** As for 2D light in track 13.

## What the engine does not build, and why

- **Baked lightmaps and baked probes, as anything a scene needs or waits for.** Thrum's scenes change the
  Sun, the weather and their content while they run, are built by generators and streamed, and are edited by
  agents in a loop that a bake would stall. Unity's and Unreal's baked paths exist for hardware that cannot
  afford anything else; the compute tracer is the answer here for that hardware.
  **Amended 20 December 2026.** The owner, later the same day: "Yes, let's get baked and hybrid lighting into
  the plan as well. Dynamic by default and let the agents bake where it makes sense. I don't want baking to
  slow down the development experience at all." [Decision 12](../../plans/VISION.md#decisions) supersedes the
  exclusion. Dynamic lighting stays the default and everything this record selects is unchanged. Baked and
  hybrid lighting are optional products made apart from the game
  ([`LIGHT-BAKING`](../../plans/LIGHT-BAKING/DESIGN.md)) and sampled under one rule
  ([`LIGHTING`](../../plans/LIGHTING/DESIGN.md#baked-and-hybrid-lighting-wp10-to-wp13)). The reason above is
  why the rule is strict: no edit, run, cook or capture waits for a bake, and a stale bake is never shown.
- **Light propagation volumes and voxel cone tracing.** Older answers to the same question, with leaks the probe
  volume's visibility test does not have.
- **A per-pixel traced final gather** (Lumen's, ReSTIR). The next tier up on Metal, and a later plan: it needs the
  guide buffers and a denoiser.
- **The guide-buffer prepass.** C07 keeps the ruling, and nothing selected here needs it: occlusion and the
  bounce work from depth, reflections trace inside the light step where the material is known, and the probe
  volume is read by position. It is built when a per-pixel traced effect or screen-space subsurface is.
- **Exposure tied to aperture and shutter.** Both large engines leave it off by default, because opening the
  aperture for blur would darken the game.

## Coverage of what is already on main

The session asked for the general renderer's existing coverage to be checked. Each line is what `main` at
`fb8f9f8fe` has.

| Capability | On main | Gap, and where it goes |
|---|---|---|
| Linear HDR and sRGB | One Rec.709 scene-linear basis, pre-exposed `Rgba16Float`, colour textures decoded once, one sRGB encode in the display pass, EDR output on the Mac | None |
| Metallic-roughness lighting | Lambert with GGX, height-correlated Smith and Schlick; four texture slots; material occlusion on indirect light only | Single scattering only: no energy compensation for rough metals, no coat, sheen or anisotropy. Not asked; named closures when a game needs one |
| Diffuse SH and prefiltered sky | Sky diffuse as spherical harmonics, a prefiltered reflection cube and a split-sum table, all from the one sky | They are the sky as seen from the camera, with no local occlusion beyond AO. This design's query answers it |
| Cascade filters | Sun cascades with a blocker search, a contact filter and a height-map horizon beyond the cascades; ray-traced Sun shadows on Metal by request | **Lamps cast no shadow without rays.** A lamp behind a wall lights through it on the portable recipe. `LIGHTING` WP8 is a heading for lamp shadow maps |
| Clustered lights | A compute-built cluster grid of point and spot lights read by the light step | No area lights; lamps do not light the air, and at most sixteen light a ray's hit. Recorded in `LIGHTING`'s design as not built |
| Volumetric air | A joint view volume for air, haze and a provider's medium, with the Sun's shadow | It reads the sky as a source by direction, so mist in a room is lit as if outdoors. `ATMOSPHERE` WP32 is a heading, held |
| Ambient occlusion | Screen-space on every recipe, ray-traced on Metal by request, one value behind the query | None |
| Temporal reconstruction | TAAU on every recipe and MetalFX on the Apple tile recipe, one frame contract | None |
| Tone mapping | Reinhard, neutral highlights and the EDR transform; a filmic response in the merge queue | No grade and no local tone mapping. The grade is `POST-PROCESS` WP5; local tone mapping is not asked |

## Order, and what is seen first

`LIGHTING` and `POST-PROCESS` share no file and build side by side. Within each, the order puts a visible result
first: the screen-space bounce on both targets, then probes on the Mac, then leaves, reflections and probes in
Chrome; bloom, then depth of field and motion blur, then the meter and the grade. The work packages that edit the
exposure resolve and the display pass wait on a hold the lead lifts, because the Codex session's filmic response
and its weather exposure work are in those files.

## Sources

- Unreal Engine: [Lumen](https://dev.epicgames.com/documentation/en-us/unreal-engine/lumen-global-illumination-and-reflections-in-unreal-engine),
  [Lumen technical details](https://dev.epicgames.com/documentation/en-us/unreal-engine/lumen-technical-details-in-unreal-engine),
  [auto exposure](https://dev.epicgames.com/documentation/en-us/unreal-engine/auto-exposure-in-unreal-engine),
  [shading models](https://dev.epicgames.com/documentation/en-us/unreal-engine/shading-models-in-unreal-engine),
  [colour grading and the filmic tonemapper](https://dev.epicgames.com/documentation/en-us/unreal-engine/color-grading-and-the-filmic-tonemapper-in-unreal-engine).
- Unity HDRP 17: [execution order](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/rendering-execution-order.html)
  (TAA, depth of field, upsample, motion blur, bloom, grade),
  [exposure](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/Override-Exposure.html),
  [screen-space GI](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/Override-Screen-Space-GI.html),
  [Adaptive Probe Volumes](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/probevolumes.html).
- Godot 4: [environment and post-processing](https://docs.godotengine.org/en/stable/tutorials/3d/environment_and_post_processing.html),
  [SDFGI](https://docs.godotengine.org/en/stable/tutorials/3d/global_illumination/using_sdfgi.html).
- Bevy: [0.14 release notes](https://bevy.org/news/bevy-0-14/) (depth of field, motion blur, auto exposure,
  screen-space reflections).
- Majercik, Guertin, Nowrouzezahrai and McGuire, [Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields](https://jcgt.org/published/0008/02/01/),
  JCGT 2019; Majercik and others, [Scaling Probe-Based Real-Time Dynamic Global Illumination for Production](https://jcgt.org/published/0010/02/01/),
  JCGT 2021.
- Therrien, Levesque and Gilet, [Screen Space Indirect Lighting with Visibility Bitmask](https://arxiv.org/abs/2301.11376), 2023.
- Koshlo, [Ray Tracing in Snowdrop: Scene Representation and Custom BVH](https://gdcvault.com/play/1034404/Ray-Tracing-in-Snowdrop-Scene),
  GDC 2024. Avatar: Frontiers of Pandora traces its lighting by a software fallback on GPUs without ray
  hardware, as [TechPowerUp's review](https://techpowerup.com/review/avatar-fop-performance-benchmark/6.html) reports.
- Courrèges, [DOOM (2016) graphics study](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/):
  reflections traced in the forward pass against the previous frame.
- Jimenez, [Next Generation Post Processing in Call of Duty: Advanced Warfare](https://www.iryoku.com/next-generation-post-processing-in-call-of-duty-advanced-warfare),
  SIGGRAPH 2014: bloom, depth of field and motion blur.
- McGuire, Hennessy, Bukowski and Osman, [A Reconstruction Filter for Plausible Motion Blur](https://casual-effects.com/research/McGuire2012Blur/index.html), I3D 2012.
- Khronos, [KHR_materials_diffuse_transmission](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_materials_diffuse_transmission).
