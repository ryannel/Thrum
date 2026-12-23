# Where things live

Thrum is one Cargo workspace. Find the job in the first column, open the crates in the second, and read the design in the
third when you need the reasons. [The roadmap](ROADMAP.md) says what is being worked on, [CONTRACTS](../design/CONTRACTS.md)
owns the rules shared between crates, and `.config/architecture.toml` says which crate may use which.

## Making games

| Job | Crates | Design |
|---|---|---|
| The public Game SDK: scenes, rules, input, levels, looks, sound, saves, online play | `thrum`, `thrum-derive` | [GAME-SDK](GAME-SDK/DESIGN.md), [the book](../sdk/README.md) |
| The `thrum` tool: new, run, check, shot, takes, export, `thrum mcp`, the review page | `tools/thrum-cli` | [GAME-SDK](GAME-SDK/DESIGN.md), [PLAY-REVIEW](PLAY-REVIEW/DESIGN.md) |
| Windows, browser pages and the iPhone shell, and the kit the engine's own scenes use | `thrum-app`, `thrum-controls` | [HOST](HOST/DESIGN.md), [CREATOR](CREATOR/DESIGN.md) |
| Interface and text | `thrum-ui` | [GAME-UI](GAME-UI/DESIGN.md) |
| Sound and music | `thrum-audio`, `thrum-audio-format` | [AUDIO](AUDIO/DESIGN.md) |

## The world and its rules

| Job | Crates | Design |
|---|---|---|
| Entities, ticks, publication, digests and numbers that agree on every device | `thrum-core`, `thrum-build-id` | [CONTRACTS](../design/CONTRACTS.md) |
| 2D collision and bodies | `thrum-sim2d` | [SIM-2D](SIM-2D/DESIGN.md) |
| 3D collision, queries and the walking move | `thrum-sim3d` | [SIM-3D](SIM-3D/DESIGN.md) |
| 3D rigid bodies | `thrum-dynamics3d` | [DYNAMICS-3D](DYNAMICS-3D/DESIGN.md) |
| Ropes, cloth and soft bodies | `thrum-deformables` | [DEFORMABLES](DEFORMABLES/DESIGN.md) |
| Finding a way | `thrum-nav`, `thrum-nav-overlay` | [NAVIGATION](NAVIGATION/DESIGN.md) |
| Characters that notice, choose and act | `thrum-npc` | [NPC](NPC/DESIGN.md) |
| Poses, gaits and planted feet | `thrum-animation` | [ANIMATION](ANIMATION/DESIGN.md) |
| Sessions, prediction, sockets and invite codes | `thrum-network`, `thrum-transport`, `thrum-matches` | [SESSION](SESSION/DESIGN.md), [TRANSPORT](TRANSPORT/DESIGN.md), [MATCH-HOSTING](MATCH-HOSTING/DESIGN.md) |

## The picture

| Job | Crates | Design |
|---|---|---|
| Frame recipes, reconstruction and frame rate | `thrum-render` | [APPLE-TILE](APPLE-TILE/DESIGN.md), [APPLE-PRESENTATION](APPLE-PRESENTATION/DESIGN.md) |
| Bounced light, reflections, lamps and leaves | `thrum-render` | [LIGHTING](LIGHTING/DESIGN.md), [RAY-TRACING](RAY-TRACING/DESIGN.md) |
| Bloom, exposure and the display curve | `thrum-render` | [POST-PROCESS](POST-PROCESS/DESIGN.md) |
| Sprites, 2D light and particles | `thrum-render` | [RENDER-2D](RENDER-2D/DESIGN.md) |
| Effects that add their own passes to a frame | `thrum-render` | [EFFECT-GRAPH](EFFECT-GRAPH/DESIGN.md), [SCENE-VIEWS](SCENE-VIEWS/DESIGN.md) |
| Drawing only what can be seen | `thrum-render`, `thrum-asset-gpu` | [CULLING](CULLING/DESIGN.md), [MESH-SHADING](MESH-SHADING/DESIGN.md) |
| Cooking assets and reloading them live | `thrum-cook`, `thrum-asset` | [CONTENT-LOOP](CONTENT-LOOP/DESIGN.md) |
| Drawing cooked meshes, plants and terrain | `thrum-asset-gpu` | [COOKED-DRAW](COOKED-DRAW/DESIGN.md), [VEGETATION](VEGETATION/DESIGN.md), [TERRAIN](TERRAIN/DESIGN.md) |
| Baked light, made outside the game | `thrum-lightbake` | [LIGHT-BAKING](LIGHT-BAKING/DESIGN.md) |

## Sky, weather and water

| Job | Crates | Design |
|---|---|---|
| Sky, Sun, haze, night and contact shade | `thrum-render` | [ATMOSPHERE](ATMOSPHERE/DESIGN.md) |
| Clouds and mist | `thrum-clouds`, `thrum-cloud-model` | [CLOUDS](CLOUDS/DESIGN.md) |
| Waves on open water | `thrum-sea`, `thrum-sea-model` | [SEA](SEA/DESIGN.md) |
| Every body of water: drawn, floated on, foaming, seen from beneath | `thrum-water`, `thrum-water-model` | [WATERS](WATERS/DESIGN.md) |
| Rivers | `thrum-river-model`, `thrum-water` | [RIVERS](RIVERS/DESIGN.md) |
| Rain, wet ground and puddles | `thrum-rain-model`, `thrum-water` | [PUDDLES](PUDDLES/DESIGN.md) |

## Seeing and proving

| Job | Crates | Design |
|---|---|---|
| Takes, markers and comparison | `thrum-review` | [PLAY-REVIEW](PLAY-REVIEW/DESIGN.md) |
| Thousands of headless runs | `thrum-playtest` | [PLAYTEST](PLAYTEST/DESIGN.md) |
| Pictures and motion with nobody at the screen | `thrum-render`, `thrum-app` | [T2-CAPTURE](T2-CAPTURE/DESIGN.md), [how to capture](../CAPTURE.md) |
| Costs and paired timing | `thrum-bench`, `scripts/paired_timing.py` | [BENCHMARKS](BENCHMARKS/DESIGN.md) |
| The test kit and the checks | `thrum-test-support`, `tools/xtask`, `scripts/` | [TEST-SUPPORT](TEST-SUPPORT/DESIGN.md), [GATE-TIME](GATE-TIME/DESIGN.md) |

## Examples

`examples/starter` is the first 3D scene, and `examples/skylark` a whole 2D game on the public SDK. `examples/v1-game`,
`examples/water` and `examples/lighting` are the renderer's proving grounds, with frozen reference pictures. The folders
ending in `-run` drive a simulation headlessly for the checks on each target.

A folder under `docs/plans/` that isn't in these tables belongs to work that is finished or closed. Its design still explains
why the code is as it is. Every `DONE.json` and `RECORD.json` is a frozen ledger that some checks read.

## Rulings between modules

Each kind of state has one owner. These rulings still bind; older ones are in Git history.

### Seam rulings for track 14

Lighting and camera ([LIGHTING-AND-CAMERA.md](../design/decisions/LIGHTING-AND-CAMERA.md)):
- **Screen-space bounce (`LIGHTING` WP1):** shares `ATMOSPHERE`'s occlusion gather (`synthetic/screen_occlusion`);
  `ATMOSPHERE` keeps occlusion value unchanged, `LIGHTING` owns bounce output, history, and light-step read.
- **Ray hit radiance & ray providers (`LIGHTING` WP2, `RAY-TRACING` WP11):** `raytrace/hit_radiance.wgsl` queries
  composed indirect light (probe volume when present, sky diffuse otherwise). Compute passes submit ray batches through
  `RAY-TRACING` (hardware ray queries when enabled, compute tracer elsewhere); per-pixel ray effects never fall back to
  the compute tracer.
- **Translucent cooked surfaces (`LIGHTING` WP3):** transmission amount/colour travel through `thrum-asset-gpu`
  placement/material records (`COOKED-DRAW` keeps ownership; existing hooks stay byte-identical).
- **Camera chain (`POST-PROCESS`):** sits between reconstruction and display pass reading scene-linear colour, depth,
  and motion without modifying frame contracts or history; WP4 adds the scene-luminance exposure meter.

### Seam rulings for track 15

Creative development, 3D physics, and optional non-blocking light baking
([NEXT-GOAL-CREATIVE-DEVELOPMENT.md](../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md)). Each state kind keeps one owner:

| State | Owner | Consumers |
|---|---|---|
| Dynamic body poses, velocities, contacts, joints, sleep | `DYNAMICS-3D` | `ANIMATION`, `SIM-3D` collider index, rules |
| Character kinematic pose | `SIM-3D` | `DYNAMICS-3D` (requested motion in same step), `ANIMATION` |
| Skeleton pose & ragdoll handoff | `ANIMATION` (hands pose/velocities to `DYNAMICS-3D` at tick boundary) | Renderer, `DEFORMABLES`, `GAME-SDK` |
| Contact & break events | `DYNAMICS-3D` | Rules, `GAME-SDK-3D`, `PLAYTEST` |
| Rope, cloth, and soft-body particles | `DEFORMABLES` | `DYNAMICS-3D` (applied once pre-step) |
| Recorded frame identity & drawn publication | `T2-CAPTURE`, `CONTENT-LOOP` WP6 | `PLAY-REVIEW` takes and markers |
| Recordings, saves, input traces | `GAME-SDK` | `PLAY-REVIEW` (points at them; no second format) |
| Retained experiments / headless trial results | `PLAY-REVIEW` / `PLAYTEST` | `BENCHMARKS`, `LIGHTING`, agents |
| Asset versions & bake products | `CONTENT-LOOP` / `LIGHT-BAKING` (`LIGHTING` admits per frame) | Streaming, breakables, takes, live lighting |

`DYNAMICS-3D` extends `thrum-sim3d` additively without altering existing vectors or query order. Capability modules add
their own public SDK surface and `docs/sdk/` chapters through `GAME-SDK`'s agreed extension points. External creation
repos (`thrum-characters`, `thrum-environments`, `thrum-assets`) remain outside active delivery.

### Rulings on defaults and pictures

- **Exact scenes keep their old settings.** A change to what a new scene gets by default never moves a
  [registered exact scene](#exact-baselines): that scene names its setting.
- **Sun shadow passes.** `ATMOSPHERE` owns the cascades. `COOKED-DRAW` supplies the casters of each pass and marks a skipped
  layer as not drawn, never as empty.
- **The display curve.** `POST-PROCESS` owns the curve, `APPLE-TILE` the display pass and `APPLE-PRESENTATION` the headroom.

## Exact baselines

Exact-image verification runs on `main` via `exact-images`; pre-merge checks run `scripts/exact_baselines.py guard`
against [.config/exact-baselines.json](../../.config/exact-baselines.json). See
[CONTRIBUTING.md](../../CONTRIBUTING.md#exact-image-baselines-and-the-reference-guard) for refresh rules. Active
pinned rulings:

<a id="ruling-on-the-filtered-sun-shadow"></a>

- **Filtered Sun shadow (`APPLE-TILE` WP21, 23 Dec 2026):** `exact-images` failed on `bbd50d17b` after Sun shadow
  filter edits (`914071927`). Only reductions of proven direct-Sun leakage on fully occluded receivers may refresh
  references (sunlit/unoccluded regions stay byte-identical; rounding alone authorises no change). Held exclusively for
  the visual-battery Codex session outside the 40 release places; repair, references, and registry merge together.

<a id="ruling-on-the-shared-receiver-light"></a>

- **Shared receiver light (`APPLE-TILE`, 20 Dec 2026):** commit `33d0b7320` unified opaque shading into `opaque_radiance`
  (minor Metal rounding differences on 43 approach-checkpoint pixels and dune-crest grazing angles). Authorised as a
  planned refresh rather than a revert.

<!-- Preserved historical anchors (full pre-cleanup history lives in Git) -->
<a id="a-fixed-capture-that-stalls"></a>
<a id="a-frame-that-varies-under-load"></a>
<a id="build-order-after-the-v1-exit"></a>
<a id="faunas-boundary-revised"></a>
<a id="free-exploration-culling-skygame-contact-light-canopy-shadow-continuity-and-medium-rock-contact"></a>
<a id="ground-contact-for-shared-instances"></a>
<a id="held-open-for-after-v1"></a>
<a id="held-open-for-after-v1-cluster-level-of-detail-dynamic-gi-and-virtual-shadow-maps"></a>
<a id="interfaces"></a>
<a id="interfaces-track-11"></a>
<a id="interfaces-track-3"></a>
<a id="interfaces-track-5"></a>
<a id="interfaces-track-7"></a>
<a id="later-track-11"></a>
<a id="left-for-a-later-planner-track-14"></a>
<a id="left-for-a-later-planner-track-15"></a>
<a id="mechanisms-settled-here"></a>
<a id="module-planning-input-track-7"></a>
<a id="not-planned-in-track-6"></a>
<a id="observations-for-the-parked-sdk-packages"></a>
<a id="off-the-v1-path-track-7"></a>
<a id="proofs-run-once-on-main"></a>
<a id="river-bend-priority"></a>
<a id="rulings-for-the-first-release"></a>
<a id="the-first-release"></a>
<a id="owner-decisions"></a>
<a id="active-seam-rulings"></a>
<a id="rivers-and-puddles"></a>
<a id="row-base-colour"></a>
<a id="ruling-on-a-capture-that-drops-frames"></a>
<a id="ruling-on-atmosphere-m9"></a>
<a id="ruling-on-atmosphere-wp13"></a>
<a id="ruling-on-atmosphere-wp14"></a>
<a id="ruling-on-atmosphere-wp15"></a>
<a id="ruling-on-culling-m3"></a>
<a id="ruling-on-culling-wp6"></a>
<a id="ruling-on-exact-images-and-realtime-motion"></a>
<a id="ruling-on-native-mip-bias"></a>
<a id="ruling-on-relocated-references"></a>
<a id="ruling-on-the-chrome-day-sun-filter"></a>
<a id="ruling-on-the-exit-light"></a>
<a id="ruling-on-the-exit-sun"></a>
<a id="ruling-on-the-valley-fix"></a>
<a id="ruling-on-the-wasm-a-chrome-capture-runs"></a>
<a id="ruling-on-the-wp8-retake"></a>
<a id="scene-views"></a>
<a id="seam-ruling-for-atmosphere-wp12"></a>
<a id="seam-ruling-for-atmosphere-wp13"></a>
<a id="seam-ruling-for-atmosphere-wp14"></a>
<a id="seam-ruling-for-effect-graph-m4"></a>
<a id="seam-ruling-for-effect-graph-wp6"></a>
<a id="seam-rulings-for-clouds"></a>
<a id="seam-rulings-for-game-sdk"></a>
<a id="seam-rulings-for-game-ui"></a>
<a id="seam-rulings-for-puddles"></a>
<a id="seam-rulings-for-render-2d"></a>
<a id="seam-rulings-for-rivers"></a>
<a id="seam-rulings-for-scene-views"></a>
<a id="seam-rulings-for-sea"></a>
<a id="seam-rulings-for-session"></a>
<a id="seam-rulings-for-track-10"></a>
<a id="seam-rulings-for-track-11"></a>
<a id="seam-rulings-for-track-4"></a>
<a id="seam-rulings-for-track-5"></a>
<a id="seam-rulings-for-track-6"></a>
<a id="seam-rulings-for-track-8"></a>
<a id="seam-rulings-for-waters"></a>
<a id="session"></a>
<a id="sim-2d"></a>
<a id="the-atmosphere-as-a-whole"></a>
<a id="the-forest-valley-showcase"></a>
<a id="the-fourth-batch-from-river-gun"></a>
<a id="the-owners-request"></a>
<a id="the-second-batch-from-all-three-games"></a>
<a id="the-second-dogfood-round"></a>
<a id="the-third-dogfood-round"></a>
<a id="track-10-game-ai"></a>
<a id="track-11-water-to-the-bar-of-grand-theft-auto-vi"></a>
<a id="track-12-the-code-review-of-12-december"></a>
<a id="track-13-what-the-story-led-2d-game-asked-for"></a>
<a id="track-14-lighting-and-the-camera-as-one-design"></a>
<a id="track-15-creative-development-and-first-class-3d-physics"></a>
<a id="track-4-the-code-review-and-the-games-separation"></a>
<a id="track-5-ray-tracing-and-mesh-shaders-on-the-mac"></a>
<a id="track-6-the-cleanup-of-20-november"></a>
<a id="track-7-the-game-sdk"></a>
<a id="track-8-what-the-first-outside-game-asked-for"></a>
<a id="track-9-the-engine-for-the-racer"></a>
<a id="transport"></a>
<a id="v1-frame-cost"></a>
<a id="walking-scale-terrain-materials"></a>
<a id="water-as-one-system"></a>
<a id="where-each-candidate-goes-track-15"></a>
<a id="where-sea-and-clouds-are-finished"></a>
<a id="where-the-ports-readiness-conditions-are-met"></a>
<a id="who-judges-frame-cadence"></a>
