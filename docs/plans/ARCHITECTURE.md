# Where things live

Thrum is one Cargo workspace. Find the job in the first column, open the crates in the second, and read the design in the
third when you need the reasons. [The roadmap](ROADMAP.md) says what is being worked on, [CONTRACTS](../design/CONTRACTS.md)
owns the rules shared between crates, and `.config/architecture.toml` says which crate may use which.

## Making games

| Job | Crates | Design |
|---|---|---|
| The public Game SDK: scenes, rules, input, levels, looks, sound, saves, online play | `thrum`, `thrum-derive`; a game names `crates/sdk` | [GAME-SDK](GAME-SDK/DESIGN.md), [the book](../sdk/README.md) |
| The `thrum` tool: new, run, check, shot, view, takes, export, `thrum mcp`, the review page | `tools/thrum-cli` | [GAME-SDK](GAME-SDK/DESIGN.md), [PLAY-REVIEW](PLAY-REVIEW/DESIGN.md) |
| Opening a device, hosting a game, and the sky kit, controls and profiler the engine's own scenes use | `thrum-app`, `thrum-controls` | [HOST](HOST/DESIGN.md) |
| The Mac window, the browser page and the iPhone shell | `thrum-app`, `crates/thrum-app/web` | [PLATFORM-RUNTIME-MAC](PLATFORM-RUNTIME-MAC/DESIGN.md), [-WEB](PLATFORM-RUNTIME-WEB/DESIGN.md), [-IOS](PLATFORM-RUNTIME-IOS/DESIGN.md) |
| What `thrum mcp` asks a running game or engine scene, and how it answers | `thrum-link`, `thrum-app` (`dev-link`), `tools/thrum-cli` | [HOST](HOST/DESIGN.md#the-tools-reach-a-scene-through-one-link), [GAME-SDK](GAME-SDK/DESIGN.md#the-dev-link) |
| Interface and text | `thrum-ui` | [GAME-UI](GAME-UI/DESIGN.md) |
| Sound and music | `thrum-audio`, `thrum-audio-format`, `thrum-hearing` | [AUDIO](AUDIO/DESIGN.md) |

## The world and its rules

| Job | Crates | Design |
|---|---|---|
| Entities, ticks, publication, digests and numbers that agree on every device | `thrum-core`, `thrum-build-id` | [CONTRACTS](../design/CONTRACTS.md), [world storage](../design/decisions/WORLD-STORAGE.md) |
| 2D collision and bodies | `thrum-sim2d` | [SIM-2D](SIM-2D/DESIGN.md) |
| 3D collision, queries and the walking move | `thrum-sim3d` | [SIM-3D](SIM-3D/DESIGN.md) |
| 3D rigid bodies | `thrum-dynamics3d` | [DYNAMICS-3D](DYNAMICS-3D/DESIGN.md) |
| Cloth on people | `thrum-deformables` | [DEFORMABLES](DEFORMABLES/DESIGN.md) |
| Finding a way | `thrum-nav`, `thrum-nav-overlay`, `thrum-nav-fixtures` | [NAVIGATION](NAVIGATION/DESIGN.md) |
| Characters that notice, choose and act, and crowds that keep apart | `thrum-npc` | [NPC](NPC/DESIGN.md) |
| Poses, gaits and planted feet, and drawing animated bodies | `thrum-animation`, `thrum-asset-gpu` | [ANIMATION](ANIMATION/DESIGN.md) |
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
| How solid a model is, and what a level file holds | `thrum-cook` works it out, `thrum-scenery` keeps it | [CONTENT-LOOP](CONTENT-LOOP/DESIGN.md#what-the-rules-know-of-the-files) |
| Drawing cooked meshes, plants and terrain | `thrum-asset-gpu` | [COOKED-DRAW](COOKED-DRAW/DESIGN.md), [VEGETATION](VEGETATION/DESIGN.md), [TERRAIN](TERRAIN/DESIGN.md) |
| Hills with soils: heights, where soils lie, the grass on them, and their picture | `thrum-land`, `thrum-land-gpu` | [TERRAIN](TERRAIN/DESIGN.md#layered-ground) |
| Baked light, made outside the game | `thrum-lightbake` | [LIGHT-BAKING](LIGHT-BAKING/DESIGN.md) |

## Sky, weather and water

| Job | Crates | Design |
|---|---|---|
| Sky, Sun, haze, night and contact shade | `thrum-render` | [ATMOSPHERE](ATMOSPHERE/DESIGN.md) |
| Clouds and mist | `thrum-clouds`, `thrum-cloud-model` | [CLOUDS](CLOUDS/DESIGN.md) |
| Waves on open water | `thrum-sea`, `thrum-sea-model` | [SEA](SEA/DESIGN.md) |
| Every body of water: drawn, floated on, foaming, seen from beneath | `thrum-water`, `thrum-water-model` | [WATERS](WATERS/DESIGN.md) |
| Lakes and rivers that a game pours into a level: where they stand and run | `thrum`, in `src/level3d/` | [the world outside](next/world.md#water) |
| Rivers | `thrum-river-model`, `thrum-water` | [RIVERS](RIVERS/DESIGN.md) |
| Rain, wet ground and puddles | `thrum-rain-model`, `thrum-water` | [PUDDLES](PUDDLES/DESIGN.md) |

## Seeing and proving

| Job | Crates | Design |
|---|---|---|
| Takes, markers and comparison | `thrum-review` | [PLAY-REVIEW](PLAY-REVIEW/DESIGN.md) |
| Thousands of plays with no window | `thrum`, `thrum-cli`, `thrum-playtest` | [headless trials](PLAY-REVIEW/DESIGN.md#headless-trials) |
| Pictures and motion with nobody at the screen | `thrum-render`, `thrum-app` | [CAPTURE](../CAPTURE.md) |
| Costs and paired timing | `thrum-bench`, `scripts/paired_timing.py` | [PAIRED-TIMING](../PAIRED-TIMING.md) |
| Writing a test, and running the checks | `thrum-test-support`, `thrum-fixtures`, `tools/xtask` | [CONTRIBUTING](../../CONTRIBUTING.md), [GATE-TIME](GATE-TIME/DESIGN.md) |
| Rules on how the repository is laid out | `scripts/repo_check.py` | [the repository rules](GATE-TIME/DESIGN.md#the-guard-rules) |
| Reference pictures that must go on looking the same | `./dev pictures`, in `tools/xtask/src/pictures.rs` | [reference pictures](GATE-TIME/DESIGN.md#reference-pictures) |
| Whole scenes that test everything at once | `examples/v1-game`, `examples/v1-game-ios` | [SHOWCASE](SHOWCASE/DESIGN.md) |

## Examples

`examples/starter` is the first 3D scene written on the engine crates, and `examples/skylark` a whole 2D game on the public
SDK. `examples/v1-game`, `examples/water` and `examples/lighting` are where the renderer is tested on whole pictures. The
folders ending in `-run` drive a simulation without a window, for the checks on each target.

**`examples/v1-game` is not the V1 game.** It is test content that is kept from changing, so that a changed picture means a
changed engine. The game lives in the games repository, and no engine crate or example holds a type of it.

`site/` is [the website](../../site/README.md): its pages, the scripts that build and serve it, and in `site/games` three
games that no check of the engine builds. After a change to the public SDK run `thrum check --cook` in each.
`python3 scripts/game_gate.py v1-game` builds a copy of the game against this checkout and leaves both trees as they were
([where it looks for the game](GATE-TIME/DESIGN.md#games-outside-the-repository)).

## Where two modules meet

[CONTRACTS](../design/CONTRACTS.md) owns the rules that crates share and says who owns each kind of state. These are the
places where the renderer's own modules share one file or one frame, and which of them decides.

| Meeting place | Who decides what |
|---|---|
| Sun shadow maps | [ATMOSPHERE](ATMOSPHERE/DESIGN.md) owns the maps and how they are read. Models, plants and scene objects supply what casts into them |
| Contact shade and bounced light | One pass gathers both from the screen. ATMOSPHERE owns the shade and [LIGHTING](LIGHTING/DESIGN.md) the bounce. A traced version of the shade is [RAY-TRACING](RAY-TRACING/DESIGN.md)'s |
| Rays for the light probes | RAY-TRACING traces them in one batch, with hardware ray queries or [in a shader](RAY-TRACING/DESIGN.md#without-the-hardware-two-trees-in-a-shader) where there are none, and LIGHTING uses the answers |
| The last pass to the screen | [POST-PROCESS](POST-PROCESS/DESIGN.md) owns the curve, [APPLE-TILE](APPLE-TILE/DESIGN.md) the pass and [APPLE-PRESENTATION](APPLE-PRESENTATION/DESIGN.md) the brightness the display has to spare |
| Waves | [SEA](SEA/DESIGN.md) makes one field and does not know where water is. [WATERS](WATERS/DESIGN.md) scales, draws and floats things on it |
| A recorded turn of play | The SDK owns saves and recordings. [PLAY-REVIEW](PLAY-REVIEW/DESIGN.md) stores and points at them and has no format of its own |

## Reference pictures

A few scenes have reference pictures that a new drawing must look the same as. `./dev pictures` draws and compares them
([how](GATE-TIME/DESIGN.md#reference-pictures), [how to accept a change](../../CONTRIBUTING.md#reference-pictures)). Two
rules decide when a reference may change:

- **A new default never moves the proving ground's.** Its scenes name every setting they depend on. If a change to the
  standard look moves one, give the scene the missing setting and leave its reference alone. The pictures of Lamplight and
  of the templates are the standard look, and move with it.
- **A reference changes for a named reason.** Somebody looks at what moved, and the commit that accepts it says why it was
  meant. Otherwise the change is the fault.

## Thought through

Two shapes that are built and one that is not. [The roadmap](ROADMAP.md#next) says what comes next, and
[`next/`](next/) holds the designs that are settled.

**Particles in 3D** have no simulation to step. A particle's place is worked out from its birth and its age when it is drawn, as
2D particles do. So a pause, a hitch, a capture and a replay need no special case, and only births are kept. Its colour comes
from the light where it is. A lower quality draws fewer of the same births and never moves one. What this gives up is a
particle that bounces. A simulated pool would add two copies, a blend and a rule for catching up, for something no game has
asked for.

**Something held in the hands.** It is an ordinary model in the same scene and light, drawn with its own field of view and pulled
toward the eye, so a wall cannot cut it ([`frame/held.rs`](../../crates/thrum/src/frame/held.rs)). A second camera for it would
need its own light, shadow and motion. A `Spot3d` says where a point on it is seen in the world, so that a shot leaves from the
muzzle the player sees.

**Cheaper Sun shadows,** not built. Reading the shadow maps was the dearest part of drawing opaque surfaces: 2.2 ms in the valley scene
and about 4 ms in the exit scene, drawn at 1158 × 749 on an M3 Max in November 2026. Commit `474f1d82a` skips many of those
reads with a small map of the farthest depths. It was never merged and no branch holds it. Its reported gain, 8.77 to 7.08 ms,
came from runs that did not take turns, and in that work the order of the runs moved the result more than most changes did. So
time it with [paired runs](../PAIRED-TIMING.md) first. Keep it to Metal: it adds a texture to the forward shader, and Chrome's
fullest scenes already use all 16. Drawing the maps no longer costs much: they are kept between pictures
([the Sun's cascades](ATMOSPHERE/DESIGN.md#the-suns-cascades-round-the-camera)).
