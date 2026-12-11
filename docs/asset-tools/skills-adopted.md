# Adopted agent skills / MCPs for asset creation (read 11 Dec 2026)

Method: `gh api`/`gh search` for stars, forks, pushes and licences (all read 11 Dec 2026); a few README reads; one web search of skills.sh. Nothing installed, cloned or run. I did not audit skill source, so risk notes come from READMEs. Extends /Users/ryannel/Workspace/thrum/tmp/asset-research/skills-scan.md; its numbers still hold (EL4CTEO 5.6k -> 5,685 stars; ahujasid 38.4k; Meshy 102; Tripo Studio 54). Gaps: skills.sh/Smithery/MCP-registry install counts were only reachable through search snippets; Anthropic's and OpenAI's directories contain no 3D, Blender or asset plugin I could find (anthropics/skills, claude-plugins-official and openai/skills lists checked). Reddit not fetched. Star counts on 2026 skill repos are weak evidence (inflation is plausible).

## Verdict table

| Candidate | Adoption (11 Dec) | Verdict |
|---|---|---|
| EL4CTEO/blender-skills | 5,685 stars, 547 forks, 1 open issue, MIT, pushed 7 Dec, created 14 Oct | Adopt selectively (pin a commit) |
| scenario-labs/skills (vendor) | 5,021 stars, 484 forks, MIT, pushed 11 Dec | Read for patterns; avoid as a dependency |
| google-gemini/gemini-skills (vendor) | 5,271 stars, Apache-2.0, pushed 10 Dec | Adopt `gemini-api-dev` / `gemini-api-cli` as-is |
| gltf-transform / meshoptimizer / glTF-Validator | 2,132 / 9,457 / 493 stars; MIT / MIT / Apache-2.0; all pushed within 3 weeks | Adopt the tools (CLI), no skill needed |
| Meshy MCP (vendor) | 102 stars, 29 forks, MIT, pushed 11 Dec | Adopt only if we add Meshy; API key |
| ahujasid/mcp-for-blender | 38,366 stars, 3,561 forks, 68 issues, GPL-3.0, pushed 8 Dec | Patterns only (needs live Blender) |
| arjun988/blender-skills | 6,851 stars, 615 forks, MIT, pushed 10 Dec | Read for patterns only |
| Tripo Studio MCP (vendor) | 54 stars, no licence, pushed 10 Dec | Avoid (browser OAuth) |
| SFKislev/Flue | 115 stars, MIT, pushed 18 Oct; skills.sh ~2.3k installs (snippet) | Read for patterns |
| gemini-cli-extensions/nanobanana | 1,145 stars, 139 forks, Apache-2.0, pushed 25 Jun | Avoid (stale, Gemini CLI only) |
| Hunyuan3D / Rodin | no official MCP or skill | Nothing to adopt |

## Blender

**EL4CTEO/blender-skills** https://github.com/EL4CTEO/blender-skills. Community, individual maintainer (not vendor). 28 skills; the relevant ones are blender-core, -asset-qa (SKILL.md plus scripts, 30 commits in repo overall), -game-optimization, -texture-baking, -retopology-uv, -environment-kits, -pbr-materials, -export-pipelines, -pipeline-automation, -geometry-nodes, -weather-fx, -time-of-day. README: needs Blender 5.2 LTS or newer (verified 5.3); an MCP is optional and without one agents run Blender in the background, so it is headless-capable on a Mac. It ships headless Blender tests (`python tools/run_tests.py`, `BLENDER_EXE`). Installs via `/plugin marketplace add`, `codex plugin marketplace add`, or `npx @el4cteo/blender-skills --skills a,b` (can install a chosen subset; also has a `--project` mode). No API keys. Risk: runs Python in Blender and shell scripts on the host; the npx installer is unreviewed code; very young repo (7 weeks). Fork `patch-gg/cloud-blender-skills` (29 stars) points at a paid cloud Blender: skip. Need from us: Blender >= 5.2 (check against ours), a reviewed commit copied into the repo.

**ahujasid/mcp-for-blender** (formerly blender-mcp) https://github.com/ahujasid/mcp-for-blender. By far the most adopted (38k). GPL-3.0, PyPI `blender-mcp`. Needs a live Blender GUI with an add-on over a socket, so it is not unattended. README says telemetry is opt-in (off by default; opting in sends prompts, generated code and screenshots). Built-in Poly Haven, Sketchfab, Hyper3D Rodin and Hunyuan3D calls with keys. Executes arbitrary Python. Use only for interactive debugging. Read it for its Rodin/Hunyuan/Poly Haven integration patterns.

**arjun988/blender-skills** https://github.com/arjun988/blender-skills. 94+ skills, fast-growing, MIT. MCP-centred; skills.sh page for one skill (blender-modeler) shows about 103 installs, so real use is far below the stars. Pattern reading only.

**SFKislev/Flue** https://github.com/SFKislev/Flue. `pip install flue`: a shell-to-bridge script runner for Blender, Unity, Photoshop etc, no MCP. Most-installed Blender skill on skills.sh that I saw (about 2.3k, snippet, unverified). Needs the app running. Read its bridge pattern; we already script Blender directly.

Other skills.sh Blender skills (davincidreams ~400-520 installs, howells 30, ptrthomas/blender-agent 13 stars): too small. https://www.skills.sh/sfkislev/flue/blender , https://skills.sh/arjun988/blender-skills/blender-modeler

Others from the earlier scan (mifsopo1/MifBlender 331 stars, mromidev/claude-blender-skills 352 incl. a forest skill, rust-blender-mcp 1,286, digitalkeed 50, kevinbadi 476, bpy-dev/blender-mcp 102, pflerman/blender-mcp-headless 1 star): none changes the picture. pflerman is the only "headless MCP" hit and is a one-star repo.

## Generator vendors

- **Tripo** https://github.com/Tripo-Developer/Tripo-Studio-MCP: official remote MCP, 54 stars, no licence, OAuth 2.1 in a browser, so not unattended. Keep our direct REST v3 calls. Tripo's repos with traction are models (TripoSR 7.6k, UniRig 2.5k), not agent tooling.
- **Meshy** https://github.com/meshy-dev/meshy-mcp-server: official, MIT, npm `@meshy-ai/meshy-mcp-server`, API key, pushed today. Headless fine; calls Meshy's cloud. Small adoption. Community Meshy MCPs have 0-3 stars: ignore.
- **Rodin / Hyper3D**: only DeemosTech/rodin3d-skills (23 stars, no licence, May) and the ahujasid integration. Use Rodin's REST API directly.
- **Hunyuan3D**: Tencent repos (Hunyuan3D-2 15.8k, last push Oct 2025, licence NOASSERTION/Tencent community) are models only; CUDA. No official MCP or skill. Treat the licence as a check before use.
- **Scenario** (scenario-labs/skills, vendor, MIT, 5,021 stars) https://github.com/scenario-labs/skills: 100+ skills for images, textures (`scenario-textures`), skyboxes, `scenario-3d`, `scenario-meshy`, `scenario-rodin`, `scenario-blender`, via the Scenario hosted MCP (https://mcp.scenario.com, paid account, likely OAuth/keys). Interesting orchestration patterns (price-before-spend, quality-gate, refine-loop, consistency). But it makes our pipeline depend on a commercial aggregator and the sheer size is a context cost. Read `scenario-quality-gate`, `scenario-refine-loop`, `scenario-textures`; do not install.

## Image models

- **google-gemini/gemini-skills** https://github.com/google-gemini/gemini-skills: official Google, Apache-2.0, 5,271 stars, pushed 10 Dec. `gemini-api-dev` documents current Gemini API patterns including Nano Banana 3 image generation and editing; `gemini-api-cli` covers shell use (`image` command, `--jq` scripting) via google-gemini/gemini-api-cli. Plugin manifests for Claude, Codex and Cursor. Needs a Gemini API key; fully headless. Low risk (documentation plus CLI). Best fit: install these two as-is so agents use current model names and parameters rather than stale ones.
- **gemini-cli-extensions/nanobanana** 1,145 stars, last push 25 Jun, defaults to Nano Banana 2 / 3 Pro previews: stale for Nano Banana 3, tied to Gemini CLI. Avoid.
- bananahub-ai/bananahub-skill (113, May), ShinChven (72), prompt libraries (awesome-nano-banana-pro-prompts 14k stars): prompt galleries, not tooling. Skim for prompt ideas only.

## Texture / PBR

Nothing mature as an agent skill. linknimiball1974/ai-texture-forge (685 stars, MIT, Windows Blender add-on, local or cloud diffusion) is GUI/Windows: avoid. lovisdotio/fal-texture-pbr-generator (28) and ScarlettStudios/PlaneToPBR (22): reading only. Best available: EL4CTEO's pbr-materials/texture-baking skills plus a Nano Banana albedo and our own derivation of normal/roughness.

## glTF validation and optimisation

No skill with adoption wraps these; the tools themselves are the trusted, actively maintained pieces and all run headless from a CLI.
- **gltf-transform** https://github.com/donmccurdy/glTF-Transform: 2,132 stars, MIT, pushed 10 Dec, 83 issues; CLI for optimise, meshopt/draco, KTX2 textures, LOD scripts. Run via a pinned npm version.
- **meshoptimizer** https://github.com/zeux/meshoptimizer: 9,457 stars, MIT, pushed today; the standard simplification and compression library (also a Rust binding, `meshopt`, which fits our engine).
- **glTF-Validator** https://github.com/KhronosGroup/glTF-Validator: 493 stars, Apache-2.0, pushed 24 Nov; Khronos official, CLI or npm.
Small skills like hec-ovi/glb-buildings-skill (8 stars) are not adoption evidence.

## General game-asset / 3D QA skills

Only EL4CTEO's `blender-asset-qa` is credible (Z-fighting, floating parts, normals, weights, textures). Hzeryo-OS/blender-asset-qa-toolkit (0 stars, GPL-3.0) and 3d-asset-inspector (1 star): ignore. Engine MCPs (CoplayDev/unity-mcp 16.6k stars, MIT) are irrelevant to a Rust engine. Our own validation (gltf-validator plus engine budget checks) stays ours.

## Marketplace check

anthropics/skills (207k stars) has no 3D or asset skill; its `claude-plugins-official` (49.6k stars) lists no Blender or 3D plugin; openai/skills (29k) not found to either. So no vendor-curated directory endorses a Blender or 3D pipeline: everything above is community or vendor-own repos, which is why pinning and review matter.

## Security

All Blender skills and MCPs execute arbitrary Python in Blender and shell on the host. Pin commits, read every script and `allowed-tools`, copy the chosen skills into our repo, never run `npx` installers blind, scope API keys to env vars per script. Remote MCPs (Tripo, Scenario) ship our images and models to third parties. Spam repos with 3D-asset-pipeline names and ~125 stars exist (see earlier scan).

## Recommendation

Adopt as-is: google-gemini/gemini-skills (gemini-api-dev, gemini-api-cli); gltf-transform, meshoptimizer, glTF-Validator as CLI/library tools.
Adopt after review, subset only, vendored: EL4CTEO blender-core, asset-qa, game-optimization, texture-baking, retopology-uv, environment-kits, pbr-materials, export-pipelines.
Adopt on demand: Meshy MCP (if a second generator is added).
Patterns only: Scenario quality-gate/refine-loop, arjun988, Flue, mcp-for-blender integrations, mromidev blender-forest.
Avoid: Tripo Studio MCP (browser OAuth), gemini-cli nanobanana (stale), live-Blender MCPs for unattended runs, ai-texture-forge (Windows GUI), the spam repos, patch-gg cloud fork.
