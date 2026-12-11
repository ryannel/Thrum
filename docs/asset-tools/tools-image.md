# Image, texture and material tools: capability map, 11 Dec 2026

Scope: what each tool can do today and how agents drive it. Not a recipe. Web research only (official docs and model cards weighted highest); nothing installed, bought, signed up for or tested. Reddit not read. Tags: **[official]** vendor doc or model card, **[repo]** project repo or HF card, **[3rd]** third-party or secondary, **[mem]** from my own knowledge, not re-checked today. Prices are list prices on the date shown.

## 0. Corrections to the earlier scan (tools-scan.md, overview.md)

- **Nano Banana 3 API is real and documented.** Model id `gemini-nano-banana-3`, Interactions API, `Api-Revision: 2026-05-20`, several features `v1beta` only. The earlier tools-scan said the API was unconfirmed; overview.md had it right. [official: [Gemini API image docs](https://aistudio.google.com/docs/image-generation)]
- **The earlier "visual perception guide" URL returns an empty shell to fetchers.** The depth/normal/segmentation facts below come from the image-generation docs page, the fal endpoint page, VentureBeat, AlphaSignal and the Sulat test. The exact colour legends and decoder live in Google's Cookbook, which I could not read.
- **Resolution is up to 8K** (1K/2K/4K/8K), not 4K. 0.5K exists only on Nano Banana 2.
- **Multi-view for NB3 is still not documented.** The docs only suggest feeding earlier outputs back for 360 degree character consistency.
- **CHORD licence is now confirmed: research-only, copyleft, gated.** The earlier "unconfirmed" should become "not usable for shipped assets without a separate agreement" (section 3).
- **Adobe removed the Firefly text-to-texture features from Sampler** (5.1.3, 6 Jan 2026 release notes). Sampler's non-generative AI filters remain.
- **The overview's cost figure of ~$0.05/image for NB3 dense perception is low**: 5 to 29 cents measured by one tester, ~$0.12 by Roboflow, thinking tokens billed on top.

## 1. Gemini family

### Nano Banana 3 (`gemini-nano-banana-3`) [official]
- Launched 8 Dec 2026 in the Gemini app ([blog](https://blog.google/innovation-and-ai/products/gemini-app/nano-banana-3-gemini-app/)); model card says adapted from Gemini 3.6 Flash ([card](https://deepmind.google/models/model-cards/nano-banana-3/)). Paid API tier only, no free tier, proprietary.
- **Drive:** Gemini API Interactions endpoint (google-genai SDK), `response_format.{image_size, aspect_ratio, mime_type, background}`, `generation_config.thinking_level` = minimal / medium (default) / high (cannot be disabled; thinking billed). Chain edits with `previous_interaction_id`. Also via fal (`google/nano-banana-3/edit`, `/dense-perception`), Vercel AI Gateway, Vertex, AI Studio, Antigravity.
- **Resolution/price (VentureBeat, 2026-12):** 1K $0.0336, 2K $0.0504, 4K $0.113, 8K $0.3402 per image; batch is half. Input $1.50/M tokens, text+thinking out $7.50/M. Slow: 10 s to 3 min per call; use 300 s+ timeouts for 4K/8K.
- **Transparency:** `background:"transparent"` gives native alpha PNG (v1beta; JPEG returns 400). Model card transparency score 0.93 vs 0.429 for NB 2.1 (vendor eval). Docs warn that mentioning "checkerboard" or a solid colour can leave fringes; treat alpha<16 as empty. Edits keep alpha of an RGBA input PNG.
- **Dense perception (v1beta):** instance segmentation, "metric" depth, camera-space surface normals, returned as lossless PNG pixel-aligned with the input. Not tensors: the model paints an ordinary RGB image and you decode it locally with a colour legend you define in the prompt (Sulat) or Google's Cookbook decoder. fal's wrapper documents depth as a rainbow gradient 0 m to infinity and normals as camera-space RGB; segmentation as flat colours. `thinking_level` high is recommended. Keep source dimensions and request PNG; resizing or colour-profile changes corrupt values.
  - Accuracy, vendor numbers (via [OrcaRouter summary](https://www.orcarouter.ai/blog/nano-banana-3-segmentation-and-depth-benchmarks), [3rd]): segmentation beats SAM-style baselines on its chosen benchmarks. Normals mixed (wins on Sintel, loses on ScanNet: 16.6 vs 12.1 deg mean error). Aligned (scale and shift) depth competitive (delta1 95 to 99%); **metric depth weak (36 to 66% delta1)**. Google's own limitations: metric scale trails specialists, mask colour can drift from the legend, faint input texture can persist, "flying pixels" at edges.
  - Independent smoke test ([Sulat, 10 Dec](https://news.sulat.com/2026/12/10/nano-banana-3-visual-perception/), single runs): normals error 12.1 deg (minimal) to 5.8 deg (high thinking), mostly gains on flat surfaces; relative depth good, metric poor and *worse* at high thinking.
  - Roboflow test: 61 s/image, ~$0.12, third place on segmentation ([AlphaSignal](https://alphasignal.ai/news/google-s-nano-banana-3-adds-pixel-perfect-depth-and-segmentation-maps)).
  - Normals are not a PBR-ready tangent-space map: they are camera-space view normals of the photographed scene. For a flat material photo that is a near-constant-blue field plus relief, so a tangent-space map needs the 2D relief only (see section 9 on conventions).
- **Other documented v1beta features:** direct upsampling `image_config.task:"upscale"` to 2K/4K/8K (image-only input, no aspect_ratio; 8K needs a 2K-tier input); layer decomposition (3 to 6 full-canvas PNG layers, layer 0 is regenerated so untouched pixels can shift); object-level cut-outs by prompt or red-box second image; hard-mask editing (PNG mask, same size, white = editable); layered SVG (`task:"svg_layering"`); exact HEX colours; Google Search and Image Search grounding.
- **Reference images:** up to 14 (10 object + 4 character); Pro allows 6/5/3 object/character/style [official].
- **Known weaknesses:** blurry small text at 1K, imperfect character consistency, partial instruction following in doodle/mask edits, left/right confusion, limited 3D reasoning, slow, timeouts. Trails GPT-Image-2.5 Sunburst on colour/font control benchmarks and NB 2.1 on stylisation (VentureBeat). SynthID and C2PA on all outputs.
- **Licence:** Gemini API terms; generated output usable commercially under them [mem, not re-checked]. Paid-tier data not used for training (VentureBeat quoting docs).

### Nano Banana 2.1 / 2 / 2 Lite / Pro / 2.5 [official table, same docs page]
- 2.1 `gemini-nano-banana-2.1` (1K/2K/4K, search grounding); 2 `gemini-3.1-flash-image` (0.5K to 4K, optimised for multi-reference consistency); 2 Lite `gemini-3.1-flash-lite-image` (not for multi-reference or multi-turn; docs call it the migration path off 2.5); Pro `gemini-3-pro-image` (thinking; 6/5/3 refs); legacy `gemini-2.5-flash-image`.
- Docs recommend NB3 for new projects. For a set that must stay consistent, the reference-image mechanism (up to 14) is the documented lever; no tool documents seam or tile correctness.
- No model in the family documents seamless tiling, orthographic accuracy or multi-view guarantees. Hands-on test needed.

### Open reproductions
- Vision Banana (the research behind NB3 perception) and Open Vision Banana ([arXiv 2611.15844](https://arxiv.org/pdf/2611.15844), fully open recipe; I could not fetch it: file too large). Check it for weights and licence if local depth/normal from a generator is wanted.

## 2. Other image models (what matters for this job)

| Model | State (Dec 2026) | Drive | Notes |
|---|---|---|---|
| OpenAI GPT Image | `gpt-image-2.6-sunburst` labelled Latest; docs also recommend `gpt-image-2.5-sunburst` (editing precision) and `-flare` (fast). GPT Image 1 retired 23 Oct 2026 per a Japanese docs page. Docs pages disagree about which is current. | `/v1/images/generations`, `/v1/images/edits`; Responses API for the guide examples | Image out $30/M tokens, image in $8/M, text in $5/M (2.6 page). 2.6 adds markup-guided edits (annotation layer), SVG and animated GIF output, `complexity` low/medium/high. Multi-image edits (examples use 4). Mask edit is prompt-guided, shape not guaranteed. Org verification may be required. **Transparent background, max size and reference cap for 2.x not confirmed in what I could read** (page truncated). [official: [2.6](https://developers.openai.com/api/docs/models/gpt-image-2.6-sunburst), [guide](https://developers.openai.com/api/docs/guides/image-generation)] |
| FLUX (BFL) | FLUX.2 family; "FLUX 3 Image Klein" (5.6B, open weights) and FLUX 3.1 Image named on bfl.ai. Names inconsistent across pages. | BFL API, fal, local weights | FLUX.2 [klein] 4B is Apache 2.0 [3rd]; 9B and [dev] non-commercial; FLUX 3 Klein weights under the Kommunity licence, free commercial use under $5M revenue [3rd VentureBeat]. bfl.ai/open-weights lists commercial self-host tiers (10K to 100K images/month, no external-facing API endpoint). Multi-reference editing. Matters mainly because PATINA is built near this family and local LoRAs (tileable textures) are possible. [[BFL](https://bfl.ai/open-weights)] |
| Midjourney | V8.1 default since 10 Jun 2026; no official API [3rd Atlas Cloud]. | Discord/web only | Aesthetics reference only; V8.1 lacks Omni/Character Reference [3rd]. Not scriptable. |
| Seedream 5.0 Pro | 8 Jul 2026, from $0.054/image, edit mode up to 10 references [3rd]. | Hosted APIs | Single-source detail; licence terms not checked. |
| Qwen-Image / -Edit | Open weights (Apache 2.0 for earlier releases [mem]); Marigold V2 is fine-tuned from Qwen-Image-Edit-2509 [3rd]. | local, fal | Useful as an open, fine-tunable base; current version and licence not checked. |

No source tested any of these on tileable textures, foliage-card alpha edges, or orthographic accuracy.

## 3. Image to PBR and material generation

### Ubisoft CHORD [repo]
- Paper/SIGGRAPH Asia 2025; weights `chord_v1.safetensors` on HF (gated), trained on MatSynth; ComfyUI-Chord nodes, `test.py`, Gradio demo. Nodes pull SD 2.1 base on first run (separate licence). Output set and normal convention are not stated on the HF card (the Ubisoft article describes base colour, normal, height, roughness, metalness [3rd, not re-fetched]).
- **Licence: Ubisoft Machine Learning License, Research-Only, Copyleft** ([HF card](https://huggingface.co/Ubisoft/ubisoft-laforge-chord)). Treat as unusable for shipped output; useful as a measuring stick or as inspiration for training our own. The seamless-tile model it was paired with is not released.
- Trained at modest resolution on flat material photos, so expect weaker results on input with strong perspective or baked lighting (inference, check).

### PATINA (fal.ai) [3rd/fal docs]
- Three endpoints: `fal-ai/patina/material` (text to seamless PBR: normal, roughness, base colour, height, metalness, up to 8K), `fal-ai/patina` (image to PBR maps), `fal-ai/patina/material/extract` (pull a material from a photo, flatten, make tileable via image-to-image, predict maps). Seed returned. Also in ComfyUI partner nodes and Scenario.
- Price: pages disagree; roughly $0.08 (1K, 5 maps), $0.10 (2x upscale), $0.61 (8K); image-to-PBR $0.01 + $0.01/MP per map. Re-check before relying. Listings say modified FLUX.2 klein backbone (unconfirmed). Commercial licence for outputs: not read; check fal and PATINA terms.
- Strengths claimed: tileable by construction, all maps from one model so they agree with each other. Weaknesses unknown: repetition at large scale, height range scaling, conifer-litter style plausibility. Hands-on needed.
- Docs: [fal](https://fal.ai/models/fal-ai/patina/material/api), [blog](https://blog.fal.ai/introducing-patina), [Comfy](https://docs.comfy.org/tutorials/partner-nodes/patina/material-generation.md).

### Substance 3D (Adobe) [official]
- **Sampler** 6.0 (6.0.4 on 24 Sep 2026): OpenPBR adoption, templates for fuzz/coat/subsurface. Firefly text-to-texture and image-to-texture **removed** (5.1.3 notes, Jan 2026). Still present per release notes: AI Image to Material (since 4.2), AI Upscale, Delight (AI powered). Desktop, GUI first; batch/CLI use unconfirmed (Substance has a Python/CLI toolchain for Designer and Painter, Sampler less clear). Subscription licence; commercial use of output permitted [mem]. Image to Material help page returned 403, details unread. [[Sampler 6](https://blog.adobe.com/en/publish/2026/05/20/faster-workflows-precise-creative-control-more-connected-3d-pipeline-whats-new-substance-3d)]
- **Designer 16:** procedural node graphs, Shape Splatter v2, SDF toolkit. Deterministic, scriptable via sbsar; the main tool for tile-safe procedural height/normal/AO if agents are allowed licences.

### Material Maker 1.7 (Jul 2026) [3rd]
- Free, MIT, Godot 4.7 based, node graph, 32-bit baking, exporters for Unity/UE and basic glTF static PBR (1.6). Tile-safe procedural materials and filters (normal to height, curvature, AO from height). Headless/CLI export exists [mem, unchecked]. Best fit as a scriptable open tool for derived maps and procedural variation, not for photoreal generation. [[DP 1.7](https://digitalproduction.com/2026/07/23/material-maker-1-7-improves-graph-workflow/)]

### Others
- **Marigold intrinsic models** (appearance: albedo, roughness, metallicity; lighting: albedo, diffuse shading, residual), v1.1 checkpoints May 2025, Apache-2.0 code, **RAIL++-M** weights (use restrictions apply, commercial use allowed with conditions [mem]). diffusers pipelines. [[repo](https://github.com/prs-eth/Marigold)]
- **Terrabanana** (open demo): chains NB3 edit (shadow-free top-down image) then NB3 dense-perception (depth, normals, water mask) via fal, fuses depth (large forms) with normals (fine relief), calibrates depth scale from normal slopes, erosion, then tileable PBR placement. A pattern example, not a library. [[repo](https://github.com/xikhar/terrabanana)]
- **Meshy / Tripo texture-from-image-set** appear in section 7.
- Scenario hosts several of the above; not otherwise checked.

## 4. Delighting and albedo recovery
- No single dedicated, well-documented tool found. Options seen: (a) Sampler Delight filter [official name, details unread]; (b) Marigold intrinsic lighting model, albedo + shading split [repo]; (c) Meshy `remove_lighting` (default true, meshy-6 at 2K/4K) and Tripo `delight` flag for 3D texturing [official]; (d) prompting a generator for flat, shadowless, overcast "texture scan" capture; NB3 edit is documented for object edits, not for delighting. (e) CHORD albedo (licence blocks shipping).
- Recent albedo-estimation papers (IntrinsicReal 2026, SAIL 2025) have no confirmed weights found. Known failure mode: baked shadow and sky colour leaking into albedo, particularly in moss and needle litter with deep self-shadow. Needs a test.

## 5. Upscaling, tiling, seams, height from normals
- **Upscaling:** NB3 `task:"upscale"` to 8K (generative, may invent detail, colour drift risk; test on normal maps is a bad idea, treat as colour only). Topaz Gigapixel/Photo/Bloom (fidelity, desktop, subscription ~$29/mo or $149/yr [3rd]); Magnific (rebranded from Freepik 28 Apr 2026, hallucination-style, plans reshuffled [3rd]); SUPIR and Real-ESRGAN/Upscayl (local, open; check licence per checkpoint). PATINA has built-in 2x/4x upscale. Rule seen widely: upscale colour maps with generative tools; derive normal/height from the upscaled colour or regenerate, never upscale data maps generatively.
- **Tiling:** methods in the literature: circular padding in the denoiser (DreamPBR), noise rolling plus inpainting (ControlMat), Tiled Diffusion ([2412.15185](https://arxiv.org/pdf/2412.15185)), sliding-window wrap, and DiT tiling (arXiv 2606.22945, Jun 2026, abstract only). Productised: PATINA (tileable by construction), Substance/Material Maker tile filters (offset-and-blend, make-it-tile). The generic seam fix is offset by half, inpaint the cross, check at 3x3. NB3 mask editing (hard PNG mask) can do the inpaint step [official]. Macro-repetition is the unresolved failure.
- **Height from normals:** Frankot-Chellappa (Fourier) and Poisson solvers; both treat normals as an integrable field and distort at sharp discontinuities (cliff-like steps); self-tiling variants exist (gist example). Multi-scale or weighted Poisson recommended in the literature. Material Maker / Substance have normal-to-height nodes (not verified in docs here). Height from a generator's *depth* is an alternative; NB3 depth is weak on absolute scale, so Terrabanana calibrates depth range against normal slope [repo].

## 6. Depth and normal estimators (non-Gemini)
| Tool | State | Licence | Notes |
|---|---|---|---|
| Depth Anything 3 | 14 Nov 2025; `-1.1` retrained checkpoints (Dec 2025) | **Apache-2.0: DA3-Small, Base, Metric-Large, Mono-Large. CC BY-NC 4.0: Large, Giant, Nested** [repo] | Relative/metric depth, pose, sky mask, multi-view depth+pose. **No normals output.** Metric needs `focal * out / 300` conversion. [[repo](https://github.com/ByteDance-Seed/Depth-Anything-3)] |
| Marigold v1.1 / V2 | v1.1 May 2025: depth, normals, intrinsics; V2 announced for SIGGRAPH Asia 2026 on social posts only (DiT, single step, 2K, Qwen-Image-Edit-2509 base, depth/normals/albedo) [3rd] | code Apache-2.0, weights RAIL++-M for v1.x; V2 licence unknown | diffusers support. V2 claims unverified. |
| Lotus-2 | Dec 2025 paper ([2512.01030](https://arxiv.org/abs/2512.01030)); weights on HF | not found | Depth and normals from a generative prior; few training samples. |
| MoGe-2 | 2025 | Code MIT; Meta HyDen normal checkpoint is FAIR non-commercial | Metric-scale geometry with sharp detail, normal-output checkpoints exist. [[repo](https://github.com/microsoft/moge)] |
| Others named in vendor benchmarks | Depth Pro 2, UniDepth(V2), MoGe-3, StableNormal, WorldMirror 2.0 | not checked | Appear as best-in-class baselines in the NB3 comparison [3rd]. |
- Vendor tables put specialists well ahead of NB3 on metric depth; NB3 is competitive on relative depth and normals. Orientation conventions differ per model; verify against a known surface (see section 9).

## 7. Texture from mesh (texturing a generated or existing mesh)
- **Meshy Retexture v2** (`POST /openapi/v2/retexture`) [official]: input GLB/glTF/OBJ/FBX/STL (no Draco GLB); style by text (800 chars), one image, or 1 to 4 multiview images (needs meshy-7 or n1); `enable_pbr` (metallic, roughness, normal), `texture_resolution` 2k/4k/8k (meshy-6/7), `enable_original_uv`, `remove_lighting`. meshy-n1: 2K base colour only, reference images only. v1 API dies 15 Mar 2027. Meshy 7 retires for generation 31 Dec 2026; remains for texturing. Pro plan needed to download (earlier scan). [[docs](https://docs.meshy.ai/en/api/retexture)]
- **Tripo Texture** (`POST /v3/models/texture`) [official]: model default `v3.5-20260815`; text, image or multi-angle images; PBR on by default; `texture_seed` reproducible; quality fast/standard/detailed/extreme (**8K**); `part_names` for part-targeted texturing from a segmentation task; `delight`; `texture_alignment` original_image vs geometry; inputs up to 150 MB; source tasks expire after 7 days. Commercial rights need paid plan (earlier scan). [[docs](https://developers.tripo3d.com/en/docs/models-texture.md)]
- **Hunyuan3D-Paint 2.1** (open weights, 13 Jun 2025) [repo]: mesh-conditioned multi-view diffusion, PBR (albedo, metallic, roughness), ~21 GB VRAM for texture, 512/768 view resolution, `max_num_view=6`, CUDA-centric install (so not Mac-practical), Tencent Community licence (check territory exclusions). Hosted Hunyuan texture-edit exists via Comfy Router; fal lists Hi3D texturing (`fal-ai/hitem3d/texture`) [3rd].
- **Hi3D / TRELLIS.2 / others:** see tools-scan.md section 2.
- Common limits: multi-view stitching seams, view-dependent baked lighting, texel density and UV efficiency not controlled, PBR often generated as a plausible guess, not measured. Retexture is a good alternative to baking tricks if the mesh is clean and the UV is kept (`enable_original_uv`).

## 8. Patterns seen across sources (not a recipe)
1. **Generate colour, then derive data maps.** Image model (flat light) -> PBR estimator or procedural filters -> engine check. Fully generated sets (PATINA) are the shortcut; mixed sources drift in scale and colour between maps.
2. **Use a perception model on a synthesised image to get structure.** NB3 edit makes a clean top-down or frontal image; dense-perception gives depth/normals; classical code fuses them (Terrabanana).
3. **Cut-outs for cards:** native alpha generation (NB3 `background:"transparent"`), or object segmentation then matting; inspect fringes at multiple zoom levels and check alpha under mip-mapping.
4. **Sets stay consistent through references,** not seeds: feed accepted outputs back as references (NB up to 14; Seedream 10; GPT multi-image), chain `previous_interaction_id`, keep a fixed palette in HEX.
5. **Re-derive, do not upscale, data maps;** generative upscale only colour.
6. **Treat the tile as a test object:** 3x3 repeat render, cross-check lit with the target shader, and compare against a reference shot.
7. **3D generators now ship their own texturing and delighting;** retexture an existing mesh by image set rather than inventing a bake.

## 9. Encoding tricks for data maps
- **Normals:** glTF/Metal/WebGPU tangent-space maps are +Y up (OpenGL style, "green up") [mem: glTF 2.0 spec]; DirectX style flips green. Encode `n*0.5+0.5`, store **linear** (no sRGB decode), RGB 8 or 16 bit; Z points out of the surface. Renormalise after resize or filtering. Never JPEG a normal map; generator output is "lossless PNG" for NB3 dense perception for this reason.
- **Camera-space vs tangent-space:** NB3 normals are camera-space (+x right, +y up, +z towards the viewer per the Vision Banana description [3rd DataCamp]). For a flat material shot facing the camera, tangent space ~ camera space, but flip green if the legend or example shows image-space y down. Verify with a lit sphere.
- **Colour legends:** NB3 decodes by colour. Define the legend in the prompt (hex per class or per axis), request PNG, keep source size and colour profile, and decode with the Cookbook code; expect colour drift (listed failure) so snap to nearest legend colour.
- **Depth:** NB3 returns a colour map (rainbow 0 m to infinity on fal); decode via the colormap's inverse, use as *relative*; re-scale with a known anchor. Specialists' depth is normalised near/far or inverse depth; store height in 16-bit linear.
- **Roughness/metallic/AO packing:** glTF uses G=roughness, B=metallic in one texture, occlusion in R if packed ORM; colour maps sRGB, everything else linear. Mismatch between sRGB flags is a classic silent error.
- **Alpha:** premultiplied vs straight and edge colour bleed: dilate RGB under alpha=0 (NB3 docs suggest treating alpha<16 as empty).
- **Dense output sizes:** 8K PNG is ~100 MB (fal); don't request 8K for tests.

## 10. Licence and cost flags
- CHORD: research-only copyleft. DA3 Large/Giant/Nested: CC BY-NC. Marigold weights: RAIL++-M. MoGe HyDen normal: non-commercial. Hunyuan 2.1: Tencent Community licence. FLUX [dev]/9B: non-commercial; Klein 4B Apache-2.0; FLUX 3 Klein: Kommunity licence (<$5M revenue).
- NB3 per-image cost 3 to 34 cents plus thinking; dense perception $0.04 to $0.29 observed per map. A material with colour + normals + depth ~= 3 calls.
- SynthID and C2PA metadata on Google outputs; stripped or preserved by re-encode, no known impact on engine use.

## 11. Open questions for hands-on tests
1. NB3 normal and depth maps on a flat, orthographic material swatch: do they decode to usable tangent-space normals and height? Axis convention, banding, thinking level effect, consistency between runs.
2. NB3 `background:"transparent"` on conifer foliage cards: alpha fringe, soft needles, mip behaviour.
3. NB3 multi-view / orthographic tree or rock sheets from references: consistency of scale and silhouette across views.
4. Tileability of NB3 vs PATINA vs FLUX klein + wrap tricks at 3x3 and 8x8, and macro-repetition.
5. Colour and scale agreement between maps from a single model (PATINA) vs mixed sources.
6. Delighting quality for moss, needle litter, wet rock: Sampler Delight vs Marigold intrinsic vs prompting.
7. Does GPT Image 2.x support transparent output and how strong is its edit precision for sets? (docs truncated)
8. Marigold V2 real release status, weights, licence; Lotus-2 licence.
9. Meshy retexture vs Tripo texture on a conifer trunk with fixed UVs: alignment, seams, delight, 8K.
10. Substance Sampler 6 batch/CLI access and Image to Material output set (page 403).
11. CHORD: is a commercial agreement obtainable, or does an open alternative (MatSynth-trained, own fine-tune) beat PATINA?
12. NB3 cost and failure rate at high thinking (retry cost dominated).

## Sources (primary first)
[NB3 blog](https://blog.google/innovation-and-ai/products/gemini-app/nano-banana-3-gemini-app/) | [NB3 model card](https://deepmind.google/models/model-cards/nano-banana-3/) | [Gemini API image docs](https://aistudio.google.com/docs/image-generation) | [VentureBeat NB3 API](https://venturebeat.com/ai/googles-nano-banana-3-is-here-and-now-lets-you-spot-edit-ai-images-upscale-to-8k-and-export-svgs-via-api) | [fal dense-perception](https://fal.ai/models/google/nano-banana-3/dense-perception/llms.txt) | [Sulat test](https://news.sulat.com/2026/12/10/nano-banana-3-visual-perception/) | [OrcaRouter](https://www.orcarouter.ai/blog/nano-banana-3-segmentation-and-depth-benchmarks) | [AlphaSignal](https://alphasignal.ai/news/google-s-nano-banana-3-adds-pixel-perfect-depth-and-segmentation-maps) | [Terrabanana](https://github.com/xikhar/terrabanana) | [OpenAI 2.6](https://developers.openai.com/api/docs/models/gpt-image-2.6-sunburst) | [OpenAI guide](https://developers.openai.com/api/docs/guides/image-generation) | [BFL](https://bfl.ai/open-weights) | [CHORD HF](https://huggingface.co/Ubisoft/ubisoft-laforge-chord) | [PATINA fal](https://fal.ai/models/fal-ai/patina/material/api) | [Sampler 6 / Substance](https://blog.adobe.com/en/publish/2026/05/20/faster-workflows-precise-creative-control-more-connected-3d-pipeline-whats-new-substance-3d) | [Sampler notes](https://helpx.adobe.com/substance-3d-sampler/release-notes/all-changes.html) | [Material Maker 1.7](https://digitalproduction.com/2026/07/23/material-maker-1-7-improves-graph-workflow/) | [DA3](https://github.com/ByteDance-Seed/Depth-Anything-3) | [Marigold](https://github.com/prs-eth/Marigold) | [Lotus-2](https://arxiv.org/abs/2512.01030) | [MoGe](https://github.com/microsoft/moge) | [Meshy retexture](https://docs.meshy.ai/en/api/retexture) | [Tripo texture](https://developers.tripo3d.com/en/docs/models-texture.md) | [Hunyuan3D-2.1](https://github.com/Tencent-Hunyuan/Hunyuan3D-2.1) | [Tiled Diffusion](https://arxiv.org/pdf/2412.15185) | [DreamPBR](https://arxiv.org/pdf/2404.14676) | [ControlMat](https://arxiv.org/pdf/2309.01700)
