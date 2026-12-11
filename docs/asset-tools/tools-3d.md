# 3D asset generation and processing tools: capability map, 11 Dec 2026

Scope: what each tool does today, how it is driven, where it fails, cost and licence. Not a recipe. Web research only; nothing installed, bought or tested, so every quality statement is a source claim. Source tiers: [official] vendor docs or changelogs, [vendor] vendor marketing or blog, [3rd] aggregator or press, [community] write-ups. Extends `tmp/asset-research/tools-scan.md` (the "earlier scan").

## Corrections and updates to the earlier scan
- Meshy is now at **7.5** (4 Dec 2026), not 7.1. `latest` resolves to 7.5. `meshy-7` as a generator retires 31 Dec 2026. [official changelog]
- Tripo has **H3.5** (full release 8 Dec 2026, preview 25 Nov): up to about 5M faces, local regeneration of regions, 8K textures. API availability and price not stated. [3rd pocketgamer.biz]
- Tripo's API price is partly resolved: P2 is 100 credits (110/120/130 with standard/detailed/extreme texture) [official]; a Tripo blog says API credits are $1 per 100, so about $1 to $1.30 per P2 model [vendor, unverified against the pricing page].
- **TRELLIS.2 does run on Apple Silicon** via community ports (see entry); the earlier "unsupported" guess was too strong, but the results are poor today.
- Hunyuan3D: confirmed open weights are still only 2.x (2.1, June 2025). The 3.x hosted line has no weights found. Licence excludes EU, UK and South Korea (see entry).
- Blender is at **5.2 LTS** (14 Jul 2026, supported to Jul 2028); 5.3 was in alpha in Sep. The earlier scan did not cover Blender.

## 1. Hosted generators (image or text to 3D)

### Tripo (VAST-AI)
- Versions [official models-and-versions, changelog]: `P2-20260801` (native quads via `quad=true`; face_limit 48-50,000 tri, 48-25,000 quad; omit for adaptive), `P1-20260311` (best low-poly, 50-20,000 faces, no quad), `v3.1-20260211` (H series, `geometry_quality=detailed`), `v3.0-20250812`. H3.5 is new (Dec) and not yet in the docs I could read. `v2.5` retired 1 Dec 2026. `model_version`/`model` is mandatory in the V3 API (no default).
- Texturing: `texture_version` pins texture model independent of geometry; `v3.5-20260815` adds `texture_quality=fast` and `delight`. Delight is notable for baked-lighting problems but unproven here.
- Post-processing endpoints [official changelog]: retopology `mesh/decimate` v3.0 (500-20,000 tri / 500-10,000 quad; 35/40 credits; smart_uv), Smart UV `mesh/uv` (20 credits, input <= 80k tris), `mesh/segment` v2.0 and smartsegment (part split, conversational mask sessions), rigging `animations/rig` v3.0 (humanoid plus `rig_type=others`, specs for unity/unreal/vrm/actorcore), animation retarget, Format Convert with `scale_mode` (resize costs 10 credits, so scale is fixable server-side). Outputs retained 7 days.
- Drive: REST API (`developers.tripo3d.com`), Python/Rust client libs, ComfyUI API nodes, plugins for Blender/Unreal/Maya (H3.5 launch claim). Formats include GLB, FBX (texture zip option), OBJ, STL, USDZ.
- Strengths: in a Meshy-employee-authored test (Apr-May 2026, 5 prompts, Tripo v3.1) Tripo led on geometry and part separation; success 98-100% [community, conflicted source]. DigitalProduction (29 Sep) warns quad does not mean good edge flow and did not test texture or vegetation.
- Weaknesses: foliage, thin parts, LOD and wind preparation remain manual (Tripo's own blogs say so [vendor]). "Quad" outputs may still triangulate on GLB export [earlier scan, unverified].
- Cost: about $1/model P2 [vendor-derived]; third-party hosts (fal, WaveSpeed, Krea) price differently.
- Licence: commercial rights on paid plans, none on free [vendor]. I could not read the actual API terms (page returned 403): open question.

### Meshy
- Models [official changelog + pricing, to 10 Dec 2026]: `meshy-7.5` (`latest`), 7.1, 6, 6-lite; Smart Topology `meshy-t2`, `meshy-t2.5` (triangle, 100-30,000 faces, `auto_polycount`); **`meshy-t3-preview` (7 Dec, quad by default)**. `add_low_poly` (7.5 only, +10 credits) returns a low-poly mesh with UVs and baked normal map from the high-poly. Geometry resolution up to 4K (`geometry_resolution`, +5 credits). Textures 2K/4K/8K; `meshy-n1` retexture gives 2K base colour only (no PBR).
- Other endpoints: Retexture (10), Remesh (5), UV Unwrap (5), Model Edit (20, untextured only), Convert/Resize (1), Auto Split (10), Multi-Image to 3D (top/bottom views accepted in 7.5), Text/Video to Motion.
- Rigging (5 credits), Rigging Check (1), Animation (3 per action, up to 10 per request). Skeleton templates `mixamo`, `ue5_mannequin`, `include_fingers`; **quadruped rigging with walk/run since 18 Nov**; unriggable models fail with `model_not_riggable` and refund. Text-to-Motion `prime` is blocked in EU/UK/South Korea.
- Drive: REST API v2 (v2 is main since 2 Dec; v1 endpoints stop 15 Mar 2027), CLI (13 Nov per earlier scan, not rechecked), Blender and engine plugins. API needs Pro plan or above.
- Cost: 7.x mesh+2K texture is 30 credits, mesh only 20; t-series 5-15. Dollar rate depends on plan; the Meshy employee test cited $0.20/call for Meshy 6 [community].
- Weaknesses: complex structures merge adjacent small parts and develop holes [same test, author's employer is Meshy, so this is an admission against interest]. Consistency across assets untested.
- Licence: not on the pricing page; check ToS (open question).

### Rodin Gen-2.5 (Hyper3D / Deemos)
- [official fal.ai doc] Up to 5 input images plus optional prompt. Tiers Minimum to Extreme-High; quad mesh options 4K-200K, raw triangle 2K-2M; materials PBR / Shaded (baked lighting) / All / None; `texture_delight`, `hd_texture`, `TAPose`, `bbox_condition` (size limit), seed; formats GLB, USDZ, FBX, OBJ, STL. "Smart Low-Poly" was claimed in the earlier scan; I did not see it in this doc.
- Cost: $0.40/generation on fal and Krea, +$0.80 HighPack [fal, Krea, WaveSpeed]. Direct Hyper3D credit pricing is unclear.
- Weakness (single biased test): inconsistent part separation, plausibility errors, strong fine detail.
- Licence: Business plan carries commercial rights per Hyper3D's pricing page [vendor]; fal shows a "commercial use" tag. Terms unread.

### Hunyuan3D (Tencent)
- Open weights: **2.1 only (June 2025)**; shape 3.3B, texture 2B; about 10 GB VRAM shape, 21 GB texture, 29 GB both; README claims Mac support but the install steps are CUDA [official GitHub]. Licence (Tencent Hunyuan 3D Community) defines territory as worldwide **excluding EU, UK, South Korea**; also usage-threshold clauses I did not read. [3rd + licence mirrors]
- Hosted: 3.0 and 3.1 (Pro/Rapid) on Tencent Cloud and third parties (Replicate, fal, Artlist, WaveSpeed); fal part-splitting endpoint $0.45 per earlier scan. Scenario marks Hunyuan 3.0 and 2.1 deprecated in its catalogue [3rd], signalling the field moved on. Prices about $0.30-1.20 per request [earlier scan, third party].
- Open question: whether 3.x weights exist; the earlier scan's "reference use only" wording on the Tencent global site is unresolved.

### TRELLIS.2 (Microsoft, 4B, 16 Dec 2025)
- Open, MIT code and weights; PBR output (base colour, metallic, roughness, opacity), up to 1536^3; needs about 24 GB NVIDIA. Dependencies nvdiffrast/nvdiffrec carry NVIDIA source-code licences that are non-commercial per a GitHub issue and CGWorld; DINOv3 has a separate Meta licence; the NVIDIA NIM container has its own agreement. ComfyUI says its native integration removes the NVIDIA dependencies (a vendor claim, not a legal ruling).
- Mac: community port `trellis-mac` (PyTorch MPS), reported on M1 Max 64 GB [community lilting.ch]: shape in about 3 min, peak about 18 GB, but only the 512 pipeline works, textured bakes took 75-229 min (pure-PyTorch bake loop), and baked textures were noise. No-texture (vertex colour) shape quality was the good part. An MLX port (`trellis2mlx`) is incomplete. Treat as shape-only on Mac.
- ComfyUI has native TRELLIS.2 and Pixal3D nodes (Comfy blog).

### Other entrants
- **Tripo H3.5**: above.
- **Pixal3D** (TencentARC and Tsinghua, SIGGRAPH 2026, open weights, TRELLIS.2-based). HF card lists a custom licence; earlier scan said MIT. Conflict, read the LICENSE.
- **Meta SAM 3D Objects** (Nov 2025, custom SAM licence): single image to mesh/Gaussians; not re-researched.
- **Meshii** (MIT, v0.1.0): community wrapper adding topology, UV and LOD around TRELLIS.2 for game workflows; immature.
- **Hi3D v1.0 / Sparc3D**: mesh refiners, geometry only; Hi3D has its own open licence (earlier scan).
- **Stable Fast 3D** (old, fast, about 27k tris, PBR scalars); Stability community licence has a revenue threshold.
- **Unity/Epic/Roblox-style built-in generators**: not covered.

### Cross-cutting failure modes to expect (from vendor guides and the independent-ish tests I could find)
Topology (dense triangle soup unless a remesher or quad mode is used), UVs (generator UVs often poor; Meshy, Tripo and Blender all offer re-unwrap), baked lighting (Rodin "Shaded" and Tripo `delight` exist because it happens), scale (arbitrary units; Tripo and Meshy offer server resize), thin parts and foliage (merged or missing; no source reports success on conifer needles or grass), view consistency (looks right from one angle only [All3DP review]), asset-to-asset style consistency (no benchmark found). I found no independent test of rocks/cliffs or conifers; Tripo's own rock guide only claims segmentation can split rubble.

## 2. Blender (headless processing core)
- **Version**: 5.1 (Mar 2026) then **5.2 LTS (14 Jul 2026, support to Jul 2028)**; 5.3 alpha Sep. Python 3.13 since 5.1. 5.2 notes: Geometry Nodes Python property access changed (retest scripts), Texture Cache for Cycles, Thin Wall in Principled BSDF (leaves), geometry bundles, experimental XPBD hair/cloth. Details of modeling/bake/glTF changes in 5.2 could not be read (developer.blender.org returned 403). [official-derived via 3rd]
- **Drive**: `blender -b file.blend --python script.py` (standard); `bpy` module via pip for in-process use [community says version must match]. Community MCP servers (ahujasid/blender-mcp and several forks, some headless) exist; the main one needs the GUI and exposes arbitrary Python execution. No official Blender MCP found. Nothing here beyond the CLI/bpy basics was re-verified against 5.2 docs; the operators below are long-standing (`bpy.ops.object.bake`, Decimate and Remesh modifiers, `bpy.ops.object.quadriflow_remesh`, `uv.smart_project`, `uv.pack_islands`, glTF exporter) and agents should check signatures on 5.2.
- Capabilities: Cycles bake (normal, AO, diffuse, from high to low poly with cage), geometry-nodes procedural scattering and instancing, voxel/QuadriFlow remesh, Decimate (collapse, planar), modifiers as scripted passes, glTF/FBX/OBJ export. GPU Cycles bake is headless-capable on Mac Metal [general knowledge, untested here].
- Weaknesses: bake artefacts from bad cages and overlapping UVs; Decimate breaks UVs and sharp edges unless configured; QuadriFlow is slow and weak on thin or non-manifold meshes [community]; no good built-in impostor or LOD-chain tool.
- Licence: GPL; outputs are yours.

## 3. Retopology and UV tools
- **QuadriFlow** (in Blender), **Instant Meshes** (free, standalone, field-aligned, CLI exists), **AutoRemesher** (Dust3D, free): free options; community says Quad Remesher is best for organic work, free tools lag on detail [community, partly sponsored]. No 2026 head-to-head benchmark found. **Quad Remesher** is paid, add-on/GUI-oriented, headless use unclear.
- Hosted alternatives: Tripo `mesh/decimate` v3.0 (with smart_uv), Meshy Smart Topology and Remesh, Rodin quad modes. Retopo invalidates UVs, so re-unwrap and rebake normals from the high-poly.
- UV: Blender smart project and pack; Tripo Smart UV (20 credits); Meshy UV Unwrap (5). xatlas is a known open library but I did not research it in 2026.

## 4. Auto-rigging
- Hosted: Meshy rigging (biped, quadruped, skeleton templates) and Tripo rigging v3.0 (humanoid plus "others"). Both documented above.
- **UniRig** (VAST-AI, open): about 5 s per model; paper compares AccuRIG as semi-automated about 11 min. Weights availability is unclear in its README. **Puppeteer** (ByteDance, research): rigging plus animation; an independent paper (SPRig, 2026) reports missing hands and blocky skinning, from a competitor.
- **AccuRIG** (Reallusion, free, GUI, semi-automated, mostly humanoid): not headless.
- No 2026 quadruped benchmark found; birds no source. Blender Rigify/manual weight transfer is the deterministic fallback [general].

## 5. LOD, impostors, compression
- **meshoptimizer / gltfpack** (zeux): simplification, LOD generation, vertex/index optimisation, Meshopt compression, CLI and library; current line v0.2x [official GitHub]. Fits glTF-in, glTF-out agents.
- Octahedral impostors: technique from Ryan Brucks (2018); implementations in Godot, three.js (agargaro/octahedral-impostor paired with meshoptimizer LODs). No tool for a custom Rust engine; baking is a render-from-hemisphere job, scriptable in Blender or in-engine. Limits: static only, artefacts at close range.
- Blender Decimate is the simple LOD path; no AI LOD tool found.

## 6. Photogrammetry and splats
- **RealityScan** (Epic, ex-RealityCapture): 2.0 June 2025, 2.1 Nov 2025, 2.1.1 Mar 2026; a "2.2" with AMD support is mentioned on the site, unconfirmed. Free for individuals and companies under $1M revenue, otherwise $1,250/seat/year [3rd]. Relevant for rocks, cliffs, stumps and bark only if someone photographs them; GUI-driven with some CLI (not verified).
- Splat to mesh: still research-grade (2DGS/TSDF, MeshSplatting); no production tool found.

## 7. Common combination patterns (seen across sources, not one workflow)
1. Concept or reference image, then generator for base mesh, then Blender or a remesher for cleanup, re-UV and rebake, then gltfpack for LODs. Seen in Tripo and Meshy guides, Meshii, community write-ups.
2. Treat generator output as a high-poly sculpt: retopo first, bake normals back (Tripo landscape guide, general game-art practice).
3. Segment a generated rubble or cluster into separate pieces (Tripo segment, Meshy Auto Split, Hunyuan part split), then place instances.
4. Run two or three generators on the same input and pick (the Meshy-authored test itself concludes there is no overall winner).
5. Use hosted rigging for animals, check with a rig-check call first (Meshy Rigging Check, Tripo rig-check).

## Open questions needing hands-on tests
- Which generator gives usable rocks, cliffs, deadwood, stumps at game scale; how many retries.
- Whether any generator yields acceptable conifer branches, grass or flowers (expect no).
- Tripo `delight` and Rodin `texture_delight` versus baked-light in albedo.
- Actual Tripo API per-model price and whether H3.5 is in the API; terms for commercial output of Tripo, Meshy, Rodin API.
- Meshy `add_low_poly` and T3 quad quality versus a Blender remesh and rebake.
- Quadruped rig quality (Meshy, Tripo, UniRig) on a deer-like mesh.
- Cross-asset consistency of scale and style across a batch.
- Whether Blender 5.2 headless bake on Metal works as expected; GN modifier Python API break in 5.2.
- Pixal3D licence; TRELLIS.2 dependency licence on a non-NVIDIA path; Hunyuan 3.x weights and territory terms.
- Instant Meshes CLI versus QuadriFlow on organic, thin or noisy generator meshes.

## Sources
Official: https://docs.meshy.ai/api/changelog (10 Dec 2026), https://docs.meshy.ai/api/pricing, https://developers.tripo3d.com/en/docs/changelog, https://developers.tripo3d.com/en/docs/models-and-versions, https://fal.ai/models/fal-ai/hyper3d/rodin/v2.5/llms.txt, https://github.com/Tencent-Hunyuan/Hunyuan3D-2.1, https://huggingface.co/microsoft/TRELLIS.2-4B, https://www.blender.org/releases/5-2/, https://github.com/zeux/meshoptimizer.
Other: https://www.pocketgamer.biz/tripo-ai-launches-h35-model-for-high-poly-game-asset-generation/, https://digitalproduction.com/2026/07/21/blender-5-2-lts-lands-with-node-physics/, https://digitalproduction.com/2026/09/29/tripo-p2-0-put-quad-mesh-generation-to-the-test/, https://lilting.ch/en/articles/trellis2-m1-max-hands-on, https://github.com/microsoft/TRELLIS/issues/298, https://cgworld.jp/flashnews/01-202601-TRELLIS2.html, https://hackernoon.com/lang/uk/how-i-stress-tested-3-ai-3d-generators-on-the-same-inputs-what-the-numbers-actually-show (author works for Meshy), https://arxiv.org/html/2504.12451 (UniRig), https://arxiv.org/html/2602.12740v1 (SPRig), https://github.com/ahujasid/blender-mcp, https://www.cgchannel.com/2025/11/epic-games-releases-realityscan-2-1/, https://open.windriver.com/info/uni-license-list/licenses/tencent-hunyuan-3d-2.0-cla.html, https://blenderartists.org/t/automatic-retopology-battle-comparison-of-five-auto-retopo-tools-for-blender/1332618, https://www.tripo3d.ai/blog/ai-3d-model-limitations.
Could not fetch (403): Tripo pricing doc, developer.blender.org 5.2 notes, Tripo commercial-use blog.
