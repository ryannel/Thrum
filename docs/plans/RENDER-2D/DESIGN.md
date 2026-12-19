# RENDER-2D: thousands of crisp sprites, drawn without paying for anything 3D

13 November 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md) ·
[the brief](../VISION.md). C01, C04, C05, C06, C07 and C12 in [CONTRACTS](../../design/CONTRACTS.md) and
[mechanism 2 of the module list](../ARCHITECTURE.md#mechanisms-settled-here) govern.

## The request

The owner's words weren't passed on with this task; this design answers the lead's task, "Plan module RENDER-2D.
It needs: SHOWCASE, APPLE-TILE, CONTENT-LOOP", which is row 18 of the module list. What the owner asked for is on
[the page they set on 10 November 2026](../../design/NEXT-GOAL-SWARM-GAME.md), which [the brief](../VISION.md) carries
as decision 7:

> - **A swarm survivor.** One or more players hold out against ever-growing crowds of enemies, with automatic
>   attacks and upgrades between waves. It's an original game: its own name, characters, art and rules.
> - **2D support in the engine.** The engine supports 2D games as well as 3D, and this game proves it.
> - **Multiplayer.** Several players play together over the network.

That page also sets two defaults, which are an agent's and not the owner's: "Top-down 2D with sprites, on V1's
targets: Mac, Chrome and the iOS simulator" and "Thousands of enemies and projectiles on screen at once".

The module list settled that [2D is its own scene half](../ARCHITECTURE.md#mechanisms-settled-here), not sprites in
the 3D forward pass, and left four choices to this planner. They are settled here:

| Choice the module list left open | Settled as | Where |
|---|---|---|
| How order is resolved: sorted rows or depth | Sorted rows, on the CPU, in an order kept from tick to tick: two rows near each other exchange places only when one has passed the other by more than a band | [Mechanism 4](#4-order) |
| Frame reconstruction for sprites | None. A 2D scene is drawn at the surface's own pixel size, with no jitter and no history, as C07's no-reconstruction form | [Mechanism 2](#2-the-view-and-the-output-pixel) |
| Whether bright effects use EDR | The frame keeps values above white and hands them to the output half. The 8-bit display mode clips them at white, and the float mode keeps them up to the display's headroom, for a game that declares itself eligible for the EDR surface. How they look on an EDR panel is not judged here | [Mechanism 7](#7-colour) |
| How text shares the sprite path with `GAME-UI` | A glyph is a frame on a sheet and a line of text is a list of rows. `GAME-UI` runs the same pass at its own stage | [Interfaces](#interfaces) |

This design reconciles the code on main at `54ab55bb`; it is not a blind study. Read for it: `thrum-render`'s
`runtime.rs`, `extract.rs`, `contribution.rs`, `synthetic/{scene_graph,view,display,upload}.rs` and
`synthetic_display.wgsl`; `thrum-app`'s `game.rs`, `offscreen.rs` and `web.rs`; `examples/v1-game/src/content.rs`;
the designs of `APPLE-TILE`, `EFFECT-GRAPH`, `CONTENT-LOOP` and `SIM-2D`; and
[a planning probe](../../../.orchestrate/evidence/RENDER-2D/planning-probe.md) run for it.

**This module is planned before the code it builds on is finished.** `APPLE-TILE` WP10 to WP12,
`APPLE-PRESENTATION` WP3 to WP11, `CONTENT-LOOP` WP1 to WP3 and `EFFECT-GRAPH` WP3 are still to be built. So this design
names the behaviour it needs from them and never one of their APIs, and the builder of each work package first reads
what was actually built ([handoff](#proof-and-builder-handoff)).

**Built beside V1 (14 November 2026).** The owner said: "Let's move the 2d engine side of things to before v1
and decouple them. But we don't want to start working on the swarm game till v1 lands." So this module no
longer waits for the V1 exit. A work package waits only for what it uses: WP1 for `EFFECT-GRAPH:WP3`, whose
after-opaque stage it refuses in a 2D scene, and `APPLE-PRESENTATION:WP3`, whose reconstruction a 2D scene
declares none of; WP4 for `CONTENT-LOOP:WP1`, whose lease and publication a sheet uses; WP5 for `SIM-2D:WP1`, whose
crowd it draws. `APPLE-TILE` WP10 to WP12, `APPLE-PRESENTATION` WP4 to WP12 and `CONTENT-LOOP` WP2 and WP3 are built
in the same files at the same time. Whichever lands second builds on the first and keeps its tests passing; in
particular a governor or a reconstructor that lands after WP1 gives a 2D scene no scale, no jitter and no
history, as [C07's no-reconstruction form](#2-the-view-and-the-output-pixel) says.

**Sprite essentials (19 December 2026).** The first game built on the SDK from outside the engine, the swarm
game, worked round five gaps and reported them in its `ENGINE-FEEDBACK.md`. The lead's task, from the owner:

> The owner wants 2D sprite essentials planned and built now. The swarm game […] asked for them in its
> ENGINE-FEEDBACK.md (around entries R18 to R30): sprites that rotate, scale, flip and fade (alpha), and sprites
> drawn without being entities, such as effects, decals and UI-like world marks. […] Write the work packages
> that give a 2D game these through the SDK's public API on Mac and Chrome, at the 10,000-sprite crowd's cost or
> better. Coordinate with GAME-SDK where the public API surface lives, keeping one authority per kind of state.
> Done means a game maker, or an agent, can do each of these from the SDK without a workaround, proven in the
> engine's own tests or kit games, never in the swarm game's repository.

What the game wanted, and what it did instead because the SDK had no call:

| Entry | Wanted | Did instead |
|---|---|---|
| R20 | Turn one swing picture to any of eight headings, and lean a figure into its run | Five pictures drawn by hand, three of them mirrored. Figures do not lean |
| R18 | Squash a walking figure wider and shorter about its feet | One scale for both axes, and a lift |
| R21 | Mirror a picture top to bottom | Two more pictures drawn by hand |
| R30 | Fade a sweep from opaque to see-through | A darkening tint, so the bodies under the sweep stay hidden |
| R22, and R1 for the interface | Draw motes, sparks, trails, a ring under the hunter and marks beside it with no entity | 96 world entities kept in reserve and moved each picture, a one-colour rectangle for anything past them, and about 260 entities for marks and text |

[Mechanism 9](#9-what-a-game-reaches-through-the-sdk) and WP8 to WP10 answer it. The renderer already draws
most of it: a row has a rotation, a signed scale on each axis and an alpha in its tint, and frame rows are
sprites with no entity. What was missing is a turn and a vertical mirror on a picture's change, proof that
frame rows hold at a crowd's count, and every call in the SDK.

<a id="what-the-story-led-game-asked-for"></a>

**Light and darkness (19 December 2026).** The second game built on the SDK from outside the engine is a
story-led 2D platformer, "Last Light at Gull Point", pinned at `08d8d3124`. Its `ENGINE-FEEDBACK.md` lists
twelve gaps, and the lead's task carried the first five with the owner's words of that day:

> be careful to assess each feature request and test to see if it belongs in the Thrum engine. Test this against
> whether it belongs in the game or in the engine, use leading game engines as your reference for how to decide
> and lean on a planner to help you make the call.

[The module list](../ARCHITECTURE.md#track-13-what-the-story-led-2d-game-asked-for) says which module answers
each of the five. Entry 3 is this module's: "the whole game is a dark storm night lit by lamps and a small
ember. Light must fall off around each light source and change as lamps are lit." The game found no lights, and
a scene shader that "cannot be given light positions, a time or any value from the game" and "shades only
sprites, one at a time, so it cannot darken empty sky between them". It drew "a grid of half-unit black sprites
over the view, each given an alpha from the nearest lights", which "costs hundreds of sprite draws a frame and
gives a blocky edge". Each part of the entry is put to the test the owner set: engine or game, by what Godot,
Unity, Unreal and Bevy do.

| Asked | Godot 4 | Unity | Unreal | Bevy | The call |
|---|---|---|---|---|---|
| 2D lights with an ambient level | `PointLight2D`, `DirectionalLight2D`, and `CanvasModulate` for the ambient colour | The 2D renderer's `Light2D` and its Sprite-Lit material | Paper2D sprites take a lit material under the engine's lights | None in the engine at 0.18; a game takes a crate such as `bevy_light_2d` or writes a `Material2d` | **Engine.** Three of the four ship it and the fourth's users reach for a crate. Darkness with moving holes of light needs a pass before the sprites and a term in the sprite draw, and a game can add neither. [Mechanism 10](#10-light-and-darkness), WP12 to WP14 |
| Values the game gives its shader, and the time | Shader uniforms set from script, and `TIME` | `Material.SetFloat` and `SetVector`, and `_Time` | Material parameters and the time node | `Material2d` uniforms and `Globals` | **Engine.** All four. [Mechanism 11](#11-values-a-game-gives-its-shader), WP15 |
| Which lamps are lit, and what light means in play | A script | A script | A blueprint | The game | **Game.** No engine answers a rule that asks how bright a place is. A rule that needs it reads its own lights and measures the distance; what is drawn is for show |
| Shadows cast by walls, sprites lit by a normal map, a light that reaches only named layers (a "light mask") | `LightOccluder2D`, normal maps, light masks | `ShadowCaster2D`, normal maps, target sorting layers | Through its 3D lights | None | **Engine, and not planned now.** The game asked for none of them: falloff and an ambient level light its night. Each is an addition to mechanism 10's light buffer, designed here when a game asks |
| Blend modes beyond alpha and additive | `CanvasItemMaterial` blend modes | A shader's blend state | A material's blend mode | A custom material | **Engine, and not planned now.** The game wanted multiply so it could cut darkness by hand, which ambient light now does. Additive, which the pass has had since WP1, gets its SDK call in WP13 |
| A shader or a colour grade over the whole screen (the title of entry 4) | A full-screen `ColorRect` with a shader | Renderer features and volumes | Post-process materials | A post-process node, written by hand | **Engine, and not planned now.** Lights, [the fade](../GAME-SDK/DESIGN.md#a-fill-over-the-whole-screen-wp101) and shader values cover what the game reported. A stage over the whole picture is designed here when a game shows what it cannot reach without one |
| More than seven sheets (entry 1) | No count | Sprite Atlas packs sprites into shared pages | No count | No count | **Engine.** [`GAME-SDK` WP100](../GAME-SDK/DESIGN.md#a-games-sheets-are-packed-wp100) packs a game's sheets into shared products, so the eight slots of [mechanism 5](#5-one-pass-one-draw) stay and no longer count a game's images |

<a id="what-the-three-demo-games-asked-for-wp16-and-wp17"></a>

**Shapes and particle effects (20 December 2026).** Three games were built on the SDK from outside the
engine, pinned at `08d8d3124`: the story-led platformer (S), the systems game "Waterbearer" (W) and the swarm
game "Emberline" (E). [The module list](../ARCHITECTURE.md#the-second-batch-from-all-three-games) says which
module answers each of their later entries, under the same words of the owner. Two are this module's. S15:
"each dark cell is a sprite", about 1,100 a frame, where "a `Draw2d::rect(rect, colour)` or a gradient quad
would replace hundreds of sprites". S16 and W7: "every burst draws as the same small mark", with "no emitter,
no velocity, gravity, lifetime curve or texture per particle", so each game kept "the game's own particle
list ... drawn as individual `Draw2d::sprite` calls each picture (hundreds per picture)", and drew its
dotted path and its rings the same way.

| Asked | Godot 4 | Unity | Unreal | Bevy | The call |
|---|---|---|---|---|---|
| A filled rectangle, a line, a line through many points, a circle and a ring, drawn for one picture | `draw_rect`, `draw_line`, `draw_polyline`, `draw_circle`, `draw_arc`; `Line2D` | `LineRenderer`; `GL` and mesh draws | Canvas and debug draws | `Mesh2d` with a `ColorMaterial`; gizmos for debugging | **Engine.** All four draw a shape with one call. `GAME-SDK`'s reference named `line` and `shape` on 27 November and nothing built them. [Mechanism 12](#12-drawn-shapes), WP16 |
| A particle effect: many small sprites born at a place with a speed, a spread, gravity, and a size and colour that change over a life | `GPUParticles2D`, `CPUParticles2D` | The Particle System; VFX Graph | Niagara | Not shipped; games take `bevy_hanabi` | **Engine.** Three of the four ship it and the fourth's users reach for one crate. Three games each wrote one. [Mechanism 13](#13-particle-effects), WP17 |
| What an effect looks like, and when it plays | A scene's data, a script | An asset, a script | An asset, a blueprint | The game | **Game.** An effect is a file of the game's, and a frame function plays it |
| Particles that collide with the level, trails, particles that give birth to others, forces that pull them | Collision, trails and sub-emitters | The same | The same | In the crate | **Engine, and not planned now.** No game asked. Each is designed here when one does |
| A gradient across a rectangle (S15) | A gradient texture | A gradient texture | A material | A mesh's vertex colours | **Not planned.** The game wanted it for darkness with holes of light, which [mechanism 10](#10-light-and-darkness) now draws |

Particles in a 3D scene, lit by the sky, are [`PARTICLES`'](../PARTICLES/DESIGN.md). A 2D scene prepares
nothing of that module's, and these are sprite rows.

## Purpose and scope

A game declares a 2D scene, hands over sheets of sprites and maps its simulated entities to sprite rows. The
engine draws thousands of them crisply at the display's refresh, and prepares and runs nothing 3D.

**Consumers.** The SDK draws 2D game scenes with it. `GAME-UI` draws text and panels with the same pass at its own
stage. `SESSION` uses the crowd view to look at each peer.

**What exists.** A 3D scene only. `FrameHost` holds one prepared 3D scene with its sky tables, Sun cascades, light
clusters, depth, motion and reactive targets. Its instance field uploads only changed rows and interpolates
translation between tick endpoints on the GPU, which the V1 game uses for 10,000 entities. The output half tones
one bound scene-linear colour into an 8-bit intermediate and presents it. Engine capture, device generations and
the tentative-frame rule are built. The content loop cooks meshes, textures and volumes and residency draws
them; lending them to another module is `CONTENT-LOOP` WP1, not built yet. There is no
orthographic view, no sprite and no sheet product. Both tone operators change colours below white, and the 8-bit
output is dithered.

**Commissioned.** The eight mechanisms below, proved by a sprite scene inside the V1 game on `mac-metal`,
`chrome-webgpu` and `ios-sim`, and by a view of `SIM-2D`'s reference crowd on `mac-metal` and `chrome-webgpu`.

**Commissioned on 19 December 2026.** [Light and darkness](#10-light-and-darkness) and
[values a game gives its shader](#11-values-a-game-gives-its-shader), mechanisms 10 and 11, proved by an SDK
game on `mac-metal` and `chrome-webgpu`.

**Commissioned on 20 December 2026.** [Drawn shapes](#12-drawn-shapes) and
[particle effects](#13-particle-effects), mechanisms 12 and 13, proved by an SDK game on `mac-metal` and
`chrome-webgpu`.

**Not built.** Shadows cast in 2D, sprites lit by a normal map, and a light that reaches only named layers
([why not now](#what-the-story-led-game-asked-for)). Tile-map tools. Skeletal 2D animation. Particles that collide, leave trails or give birth to others. Sprites inside a
3D scene, or one run that switches between a 2D and a 3D scene. A view that rotates. Culling of rows that are off
screen: every row is ordered and submitted, and the GPU clips. Snapping of positions to a pixel grid. Blend modes
other than alpha and additive. Multisampling. Nine-slice panels, text layout and the interface stage, which are
`GAME-UI`'s. For the sprite essentials: a clip that plays on a drawn sprite; the scene's sprite shader on drawn sprites (additive drawn sprites
came with [WP13's `glow`](#10-light-and-darkness)); and what else the swarm game asked of sprites (R19, R23, R29, R31,
R34 within one layer, R36), which is `GAME-SDK`'s to plan. An iOS app for a second game, which is
[`GAME-UI` WP6](../ARCHITECTURE.md#seam-rulings-for-game-ui), and a one-command 2D starter, which nobody plans.
Any change to the 3D scene's output.

Off-screen rows are still the GPU's to clip, but a level's tiles no longer arrive as rows of the whole
level: from [`GAME-SDK` WP56](../GAME-SDK/DESIGN.md#a-level-draws-every-tile-it-has-within-a-limit-the-scene-sets-wp56)
the SDK gives each picture frame rows for the cells in view.

**Words used here.** A **scene kind** is 2D or 3D. A **sheet** is a set of sprite images cooked together: its
**pages** are the layers of one array texture, and a **frame** is one named rectangle on a page. A **sprite row**
is one sprite to draw: a **world row** comes from the tick page and a **frame row** from the game each frame. An
**output pixel** is one pixel of the surface. To **dress** a sprite is to change how one screen shows an
entity's sprite for one picture. A **drawn sprite** is a sprite a frame function draws at a place for one
picture, with no entity behind it; it reaches the renderer as a frame row. A **lit scene** is a 2D scene that
declares an **ambient light**, the light that falls everywhere. Its **light buffer** is the image of the light
reaching each place in view for one picture. An **unlit** sprite is drawn at its own colours in a lit scene.

## What a player must see

| Cue | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **C1 A crowd.** Thousands of sprites on screen, smooth at the display's refresh | 2,000, 5,000 and 10,000 moving rows, packed three deep, with spawn and despawn churn; the built-in display's full 3456×2234 pixels and 1920×1080; Chrome | A sparse crowd, a small window or the V1 sprite field. Rejected by timing the rendered replay of `SIM-2D`'s packed Crowd trace, with shaded pixels recorded beside each time. Times are baselines ([cost](#cost-account)) |
| **C2 Crisp and still.** Pixel art stays legible through a scroll, with clean edges and no visible contrast pulse or crawl | Pixel art from 1 to 6 output pixels per texel, with exact aligned whole scales, and smooth art from 0.25 to 2. Subpixel scroll and rotation use the WP3 motion scales. The output follows window size and both densities | Crisp stills can hide a pulse in motion. Too much softening can erase fine marks. Judge the same one-texel stripes and checker at normal size in elapsed-time motion and fixed stills |
| **C3 Order holds still.** Where two world rows with history overlap on one layer, the same one stays in front until one has passed the other by more than the band | Equal sort values; slots reused; rows that jitter inside the band, standing and while travelling together; three or more rows overlapping at once; sheets and blends mixed | An unstable sort. An order that only looks stable because nothing overlaps. A band on each row's own value, which lets two rows that travel together swap. A band so wide that nothing reorders. Rejected by overlapping rows of known colours read back at the overlap, by [the travelling pair](#4-order), and by a row that passes its neighbour and must exchange |
| **C4 Smooth between ticks.** Sprites glide when the display runs faster than the simulation | 60 Hz ticks on a 120 Hz display; a repeated tick; a pause; a spawn into a reused slot; a new timeline | The same pose shown twice, or a new sprite sliding in from where the slot's last owner died. Rejected by positions at known alphas, and by a reused slot that must not move |
| **C5 Sprite effects.** Frame animation in step with the world, tint, hit flash, transparency, additive glow | Any mix, interleaved in one pass | Additive drawn in a second pass, out of order. Rejected by a normal sprite over an additive one over a normal one, compared with a CPU blend |
| **C6 Nothing 3D is paid for.** | Every pass, resource and pipeline of a 2D scene | A flag that hides the 3D output while its work continues. Rejected by the compiled pass list, the generation's storage and the creation counters, with the 3D scene as a control |
| **C7 Art edits appear live.** Saving a sprite's source switches the art in one frame while the game keeps moving | A changed image; frames added, removed or repacked; a bad save | New pixels under old rectangles, or an atomic switch after a visible freeze. Rejected by all-old and all-new comparisons and elapsed-time motion through the edit |
| **C8 It survives the lifecycle.** | Resize, a change of density, a discarded frame, a capture frame, a replaced device | A target left at the old size and scaled. Rejected by equality with a fresh scene at the new size |
| **C9 A second game builds on it.** | The sprite scene in the V1 game and the crowd view | An engine crate that names a game's type. Rejected by a question on the code |
| **C10 Sprites turn, squash, mirror and fade, and effects need no entity.** A sweep turns with its wielder and fades, a figure squashes on a step, motes burst where a body died, a ring lies under a figure and a mark floats over it | Any angle; a scale on each axis; a mirror on either axis; alpha from 0 to 1; on a sprite gliding between ticks; one sprite to all 10,000 in one picture; drawn sprites from one to a crowd's count, under, among and over the entities; Mac and Chrome | More art drawn by hand, entities kept in reserve for effects, or a second pass for effects. A dressed sprite that stops gliding and steps at the tick rate. A drawn mark that trails its body by a picture. A fade that darkens and never shows what is under it. Rejected by pixels read at pictures between ticks, by the one draw and its counts, and by the scene in motion |

| **C11 A dark scene lit by its lamps.** A night is dark everywhere, the sky and the empty ground between sprites included. Each lamp, and the ember the player carries, lights what is round it: brightest at the source and fading smoothly into the dark, with no edge and no bands. A lamp a rule lights comes on for every player. A light glides with whatever carries it. The flame and its halo stay bright in the dark | Ambient light from black to white; 1, 16 and 256 lights in one picture; a radius from one tile to wider than the view; lights that overlap, and that enter and leave the view; a light on a sprite gliding between ticks; light colours above white; pixel and smooth sheets; a cone as well as a round light; both display modes on the Mac, and Chrome; a resize and a replaced device | The game's own workaround: dark sprites laid in a grid over the view, blocky and hundreds of rows. A dark tint that leaves the background or the gaps between sprites bright. A vignette fixed to the screen. A light that steps at the tick rate or trails its lamp. Bands along a falloff in the 8-bit mode. Rejected by pixels read on the background and between sprites, at pictures between ticks and along a falloff, by the pass list of a scene that is not lit, and by the scene in motion |
| **C12 A shader that follows the game.** A game's sprite shader changes with the time and with numbers the game sets: a pulse that quickens as health falls, a tint that follows the chapter | A time that runs through a pause and one that stands in it; values set in one picture and kept until set again; scalars and vectors; a shader file saved while the game runs; Mac and Chrome | A shader recompiled for each value. A value that arrives a picture late. Rejected by pixels read in the picture that set the value, with the pipeline creations counted |
| **C13 Shapes drawn for a picture.** A rectangle, a line, a dotted path, a disc and a ring appear where a frame function draws them, with clean edges, among the sprites of their layer | One output pixel wide to the whole view; any angle; half alpha; 1 to 2,000 shapes in a picture; a lit scene; zoom 0.5 to 2 | A sprite stretched until its edge blurs, or one row for each cell of a filled area. Rejected by an edge read within one output pixel at 400 pixels across, and by the row count of a rectangle over the whole view |
| **C14 Particle effects.** Rain that slants with a gust, sparks thrown from a hit, a tail behind a fast mover: each a file of the game's, played with one call | 1 to 4,096 live particles; bursts and streams; a stream on a mover at 60 units a second; pictures at 120, 60 and 15 a second and a dropped frame; glow and a lit scene | Particles stepped each picture, whose paths change with the frame rate, or a tail born in clumps. Rejected by equal particles at one moment from two picture rates, and by the spacing of births along a mover's path |

The bar is crowd legibility as in Vampire Survivors and Halls of Torment, and pixel stability as in Celeste. For
C11 it is the lamplit dark of Hollow Knight (the lumafly lamps of the Forgotten Crossroads, and Deepnest by
lantern) for how light falls and glows: darkness that reads as night and not as a grey filter, pools of light
with soft edges and no cast shadows, and sources that glow. For pixel art under light it is the dark rooms of
Celeste's Mirror Temple, where the art stays crisp inside the light. For C14 it is the rain of Hollow
Knight's City of Tears, which fills the view evenly and never shows where it starts, and the dust and sparks
of Celeste's dash and landing, which spread, slow and are gone in a moment. It is judged in words, in the
running scenes.

## Research and selection

- **A separate 2D path is current practice.** The module list cites Bevy's `core_2d`, Godot and Unity's URP. This
  design takes that as settled.
- **Bevy draws sprites as instanced quads and breaks a batch at every texture change.** Its sprite renderer
  uploads 80 bytes an instance, sorts the phase by `z` and starts a new batch whenever the image handle changes
  (`if batch_image_handle != extracted_sprite.image_handle_id`, in
  [`bevy_sprite_render` 0.18.1](https://docs.rs/crate/bevy_sprite_render/0.18.1/source/src/render/mod.rs); read 13
  November). Sprites from two images that alternate in depth order therefore cost a draw each. Godot's guide gives
  the same rule and the same remedy, an atlas
  ([batching](https://docs.godotengine.org/en/3.5/tutorials/performance/batching.html)). A crowd sorted by height
  on screen interleaves its sheets, so Thrum binds every sheet of a scene at once and the draw never breaks.
- **Premultiplied alpha is what makes edges and mixed blends right.** Filtering and premultiplied blending are both
  linear, so a filtered edge has no dark fringe, and one blend state covers alpha and additive: "It is a superset
  of both conventional and additive blending"
  ([Hargreaves](https://www.shawnhargreaves.com/blog/premultiplied-alpha.html)).
- **The pixel-art filter depends on scale and subpixel position.** The original sharp bilinear
  sample ([d7samurai](https://gist.github.com/d7samurai/9f17966ba6130a75d1bfb0f1894ed377)) implements a
  one-output-pixel box and preserves an aligned integer image. At 1.5× it also preserves high-frequency
  content that aliases on the output grid. One bright texel in a repeating three-output-pixel stripe period
  contributes weights `[0.75, 0.75, 0]` or `[0.25, 1, 0.25]` at two phases. Both sum to 1.5. The SDR reds
  are respectively `[215, 215, 21]` and `[132, 244, 132]`. The same cause is visible in the submitted
  Metal and Chrome strips and checker in [WP3's first review](../../../.orchestrate/evidence/RENDER-2D/WP3-review.md).
  A bounded, positive prefilter lowers the aliased harmonics before output sampling and blends transparent edges
  without ringing. A tent gives this roll-off with compact support. [Turkowski, Filters for Common Resampling Tasks](https://people.csail.mit.edu/ericchan/bib/pdf/ResamplingFilters.pdf)
  Pixel snapping or an integer-scaled intermediate would step motion or change the requested framing.
  Frame accumulation would add history and lag to a view drawn directly at its output extent.
  At 2× the retained Metal pan shows thinning stripes and a checker that fades to dots. The compact tent
  sharpens phases that already have strong contrast. At the texel-edge crossing a symmetric footprint
  confined to half an output pixel still gives the two texels equal weight. A 2× correction needs to
  handle those crossings as well as the phases between them.
  [2× phase crops and review](../../../.orchestrate/evidence/RENDER-2D/design-review.md)
- **Shipped games order by height with a fixed tie-break, and nothing published goes further.** The usual advice
  for two sprites that flicker is to sort on the feet and break ties with a unique identity, so equal keys never
  fall in an arbitrary order (for example
  [a Construct thread](https://www.construct.net/en/forum/construct-2/how-do-i-18/order-properly-88434) and
  [GameDev.net](https://www.gamedev.net/blog/1480/entry-2259786-flickering-overlapping-objects-common-bug/); searched
  13 November). That cures equal keys and does nothing for neighbours pushed back and forth across each other. No
  source was found for hysteresis in sprite order, so the band of [mechanism 4](#4-order) is this design's own,
  with its argument written there and [a probe](../../../.orchestrate/evidence/RENDER-2D/planning-probe.md#4-does-a-kept-order-with-a-band-stop-reversals-and-what-does-it-cost) behind it.
- **2D light is drawn into a buffer and multiplied in.** Unity's 2D renderer draws its lights into light
  textures at a fraction of the screen, half by default, and its lit sprites sample them. Godot gives a scene
  its ambient colour with `CanvasModulate`, "the final lighting color in areas that are not reached by any 2D
  light", and warns that "larger lights have a higher performance cost as they affect more pixels on screen"
  ([2D lights and shadows](https://docs.godotengine.org/en/stable/tutorials/2d/2d_lights_and_shadows.html)).
  Bevy has no 2D light of its own at 0.18, and its users take a crate such as
  [`bevy_light_2d`](https://docs.rs/bevy_light_2d/). All read 19 December 2026.
  [Mechanism 10](#10-light-and-darkness) takes the buffer, because its cost does not multiply with a crowd's
  overdraw.
- **Limits.** WebGPU's defaults allow 16 sampled textures and 8 storage buffers in a stage, 256 array layers and
  8192 texels a side ([limits](https://www.w3.org/TR/webgpu/#limits), read 13 November). The capability record is
  the authority; WP1 records what Chrome reports.
- **What would change the selection.** If the full-size scene-linear target and the two output passes cost too
  much in Chrome, a 2D recipe that writes display-encoded colour directly is designed here before anyone builds
  it. If a packed crowd's overdraw is the cost, an opaque-core pass with depth is designed here first. If WP5.3
  finds overlapping rows visibly out of order through [a chain](#4-order), a repair that moves such a row past the
  chain is designed here first; it gives up the pair rule for the rows it moves. If a real scene gives most of its
  rows new sort values in one tick often enough to show in the ordering times, an exact rebuild for such a tick,
  counted in the frame record, is designed here first.

## Mechanisms

### 1. The scene kind

A frame host is created for one scene kind, 2D or 3D, chosen at launch or page load like the culling mode. It is
not switched while the game runs. Everything around the scene is the one host as it stands: slots, the encoded
frame token, submission and completion, device generations, engine capture, timing, the output half.

A 2D scene's compiled graph holds its own passes and the output half's. With no contribution attached that is
one render pass named for the sprites, then tone, capture and present, and nothing else; in
[the float display mode](#7-colour) it is the sprite pass, then present, which applies the transfer, and capture.
A contribution that
declares only upload and simulate stages attaches through
[the existing seam](../EFFECT-GRAPH/DESIGN.md#effects-and-stages-wp2-wp3) and adds its own passes at those two
stages, before the sprite pass; no second way to declare passes is built.

The scene's generation allocates the sprite target, the row, order and frame-table buffers, and a view record. It
allocates no sky table, cascade, cluster, depth, motion, reactive, mesh, star or reconstruction resource and
creates none of their pipelines. The registry resolves no reconstruction, frame-interpolation or denoising
provider for it, on any device, and the resolved selections say so.

A request that only a 3D scene can meet is refused when the scene is prepared, with an error that names it: a
contribution that declares a shadow, opaque or after-opaque stage, a cooked placement, temporal sampling, a
culling mode, a provider of the frame contract asked for by name. It is never accepted and ignored.

The game learns the kind that was prepared, with the other
[resolved selections](../ARCHITECTURE.md#interfaces).

### 2. The view and the output pixel

The world is the plane of C01: X to the right, Y up, in world units. A 2D view is a centre, a scale in output
pixels per world unit, and the output's extent. It does not rotate. The game supplies it for each presented
frame, at that frame's interpolation alpha, as it supplies a 3D camera today; the engine keeps positions relative
to the view's origin, as 3D views do. A view whose centre or scale is not finite, or whose scale is not above
zero, refuses the frame, as an invalid 3D view does.

**One output pixel is one pixel of the surface.** The sprite target has the surface's pixel extent. There is no
render scale, no jitter, no history and no reconstruction pass, and present copies one to one. This is the
no-reconstruction form of [C07](../../design/CONTRACTS.md#c07-render-scene-views-and-temporal-data--v2-with-p4v3v4):
the view publishes one unjittered projection, its exposure and its output extent, and none of the inputs a
provider needs. When the window is
resized or moves to a display of another density, the extent changes through the frame runtime's ordinary extent
transition and the game is asked for a view at the new extent. The governor has no scale to lower for a 2D scene,
and this module registers no quality knob.

A sheet declares its density in texels per world unit, so a sprite's scale on screen is the view's scale divided
by its sheet's density. The policy is the game's: fit a fixed height of world into any window, or keep a whole
number of output pixels to a texel and show more world. The engine rounds nothing. When the scale is a whole
number and the view and a row put texel corners on pixel corners, the output is the source texels, each repeated
as a block ([mechanism 6](#6-sampling-two-kinds-of-sheet)). That is claimed for whole scales from 1 to 6, frames
up to one page and any extent a surface can have: a pixel centre is then at least a twelfth of a texel from any
texel edge, far outside the error of interpolating across a quad.

### 3. Sprite rows

A row says: where (position, rotation, scale on each axis, where a negative scale flips), what (a frame of a
sheet), in what order (a layer and a sort value), and how (a tint, a flash colour and amount, and how additive).

**World rows** are extracted from the tick page at each committed tick by the game's scene source, as 3D
instances are, and carry the entity's stable identity and slot. Rows are stored in slot order and only rows that
changed are uploaded. The vertex stage interpolates position, rotation (by the shorter arc) and scale between the
previous and the committed endpoint at the frame's alpha. The tick supplies the row's base appearance and order.

A world row interpolates only when the same identity, at the same slot generation, was extracted at the previous
tick of the same timeline. Otherwise it is drawn at its committed pose. So a sprite that spawns into a reused
slot, or a world that was rewound, never slides.

**Frame animation** is the game changing a row's frame by tick. It is therefore in step with the world: it holds
during a pause and replays after a rewind.

**Appearance for one picture (WP7).** An opting-in scene source supplies a view alone for host creation, resize
and device replacement. The host validates that view at the requested extent without invoking frame functions.
When encoding a picture, the host calls the source's picture callback once with the published pair and alpha
used for the draw. That call runs the frame functions and supplies the resulting view, frame rows and appearance
changes together. An encoded picture that is later discarded counts as one call. Submission and discard do not
call it again. Both operations default to the existing `SceneSource::sprites` method. Validation takes the
view from its `SpriteFrame`, and encoding uses that frame with an empty list of appearance changes.

At extraction the source marks the world rows whose appearance a picture may change, so the renderer can bound
their art before ordering them. A change addresses a marked row of this publication by slot, generation and
stable identity. A missing or stale target is skipped and counted. A source supplies at most one change per row.
For a cooked clip the SDK supplies the sheet slot and the stable handle obtained from the frame name. The
picture may also supply tint, horizontal flip, visibility, flash colour and amount, a scale multiplier and
a pivot offset in world axes. The renderer passes the slot and handle to the same resolver as a base row.
The sheet publication bound for this draw supplies the packed frame index, rectangle, density and trim offset
from the pivot, including after a repack. A missing name takes the base row's missing-frame path.
Unspecified fields take their values from the extracted row.
The picture pivot is the interpolated position at the host's alpha plus the world-axis offset. The final
signed scale is the interpolated scale times the picture multiplier on each axis, with a horizontal flip
reversing the X sign. The quad uses this pivot and signed scale to place the selected frame. The defaults
are unit multiplier and zero offset. The fragment stage uses the row's existing flash mix after tinting,
with the picture's flash colour and amount when supplied. This lights an opaque black texel and preserves
the silhouette's alpha. Hiding a sprite omits its draw for this picture and preserves its place in the retained order.
The base row, its order key and its history belong to extraction. The next picture starts from that base even
when the tick holds or the host dropped the preceding picture. The SDK owns the playback clock and asks again
for persistent effects. T2 reads the composed draw through its existing submitted-output taps.

Keep reusable storage bounded by world capacity. While the tick and sheet publications hold, visit the supplied
changes and the rows whose prior appearance needs restoring. Upload only changed packed values and update the
visible order when membership changes. Styling one row requires neither a new extraction nor a sort of the
retained world order.

**Turn, mirror and alpha for one picture (WP8).** A picture's change may also carry a turn and a mirror on
each axis, and its tint already carries alpha.

- *Turn.* An angle, counterclockwise, added to the row's rotation for this picture about the picture pivot.
  On a row the GPU interpolates it adds to the rotation interpolated by the shorter arc, so the row still
  glides and turns between ticks. On a row whose pose the picture replaced it adds to that pose's rotation.
- *Mirror.* The art is reversed on the frame's own X or Y axis about the pivot, before the turn. Both
  together are a half turn. The horizontal flip of WP7 is the X mirror.
- *Alpha.* The tint's alpha multiplies the sprite's own coverage. At 1 the sprite is as authored, at 0 it
  draws nothing, and between them it blends in linear light as [mechanism 7](#7-colour) says, so white at half
  alpha over black is code 188. The row keeps its place in the retained order at any alpha. A flash colours
  the silhouette first and alpha then fades it, and on an additive row alpha scales the light added.

A turn, a mirror and an alpha need no mark for picture transforms. The circle [mechanism 4](#4-order) gives a
marked row already covers any rotation and either mirror about the committed pivot, and alpha moves nothing.
So a row marked for art changes alone takes all three and keeps its ordinary near test. A scale multiplier on
each axis and a pivot offset still need the transform mark, as in WP7. A turn that is not finite drops the
change and counts it, as the other fields do.

They cost what a WP7 change costs. The turn and the mirrors are folded on the CPU into values the row already
uploads for a picture: a turn into both rotation endpoints, a mirror into the sign of the final scale. So the
packed row record does not grow, the pass keeps its one pipeline, its bindings and its one draw, and the next
picture starts from the extracted base. A picture that changes N rows visits and uploads N rows, and a row
nobody changed costs nothing.

**Frame rows** are a list the game gives with each frame, for things that are not simulated: a cursor, a damage
number, a mark. They have the same fields, no identity and no interpolation, and are drawn in the same pass and
interleaved with world rows by [mechanism 4](#4-order).

**Frame rows at a crowd's count (WP8).** A game's drawn sprites are frame rows
([mechanism 9](#9-what-a-game-reaches-through-the-sdk)), so a picture may carry as many frame rows as a crowd
has bodies. They stay in the one draw. For each picture the renderer orders the frame rows it was given, merges
them into the kept world order and uploads them, and it keeps nothing of them afterwards. Up to the declared
capacity it creates no buffer, texture or pipeline for them after the scene's first pictures, whatever their
count. A frame row names a cooked frame by the handle a world row uses and is placed by that frame's pivot
([mechanism 8](#8-sheets)), with its own rotation, signed scale on each axis, tint and alpha.

Both capacities are declared when the scene is prepared. A row beyond capacity, and a row with a value that is
not finite or a position the view's origin cannot represent, is dropped and counted, as a 3D instance is.

### 4. Order

Layers draw in increasing order. The exact world-row key within a layer is sort value then stable identity.
The sort value defaults to minus Y, so a sprite lower on the screen draws in front in exact order. A game may
supply its own value, in world units. Frame rows on a layer are sorted by value, with input list order breaking
ties.

**The band.** In a packed crowd, neighbours at nearly the same height push each other back and forth, and an exact
sort would swap them every few ticks. So the order is not rebuilt from the key at each tick. It is **kept**: one
list of every world row, back to front, carried from tick to tick and changed only by two rows that are next to
each other in it exchanging places. Which two exchange depends on whether they are **near**, which means that
their bounding circles at the committed pose, each grown by `b`, touch:

- Two near rows on one layer exchange only when the sort value of the one moving in front is more than `b` above
  the other's.
- Other world-row pairs exchange on the exact key. Layers always draw in increasing order.

For an ordinary row the circle encloses its base frame. For a row marked for art changes alone it encloses every
frame the picture can select from the scene's sheets, about the committed pivot. Cache the greatest absolute
corner offsets on each axis across those frames in world units, using each frame's pivot, trim, sheet density
and the draw's maximum filter margin. The two axis maxima, multiplied by the absolute committed scales, give
the half-extents of a box whose half-diagonal is the circle radius. It covers either horizontal flip and any
rotation, so a picture's turn and its mirror on either axis (WP8) need no wider bound. A large frame can therefore keep two neighbours inside the band even on a picture that selects the
small base frame. Compute the maxima when preparing the sheets and
refresh them with a changed sheet publication before settling order for its draw. With the same tick and sheets,
changing, hiding or restoring art reuses the retained list.

At extraction the source distinguishes rows a picture may scale or displace from rows it may only change
the art on. For the former, permitted picture offsets and scales have no declared maximum. Treat such a
row as near every world row on its layer when settling order. This conservative bound covers the transformed
art even on a held tick when the next picture first moves it. It takes one flag in the existing neighbour
comparison. The layer, sort value and exchange threshold still come from extraction. The SDK uses this
mark for sprites a frame function can scale or offset, without asking the game author for a bound.

WP7.1 reads a shared opaque pixel in two cases. With changes to art alone the selectable frame reaches
beyond the base circle. With picture transforms allowed, the scaled and displaced frame reaches beyond
the entire art-only bound. In both cases the same neighbour stays in front until the sort values cross the band.

Exchanges go on until no two neighbours in the list should exchange. A world row with no valid history (a spawn,
a reused slot, a new timeline) enters the list in exact key order with the rows on either side of it.
`b` is a value of the scene, in world units. At 0 the world list follows the exact key at every tick. The kept
order is presentation memory and never reaches the simulation. How the exchanges are found is the builder's.

**Frame rows.** Each frame row goes immediately before the first world row being drawn on its layer with a
strictly greater sort value, or at the end of its layer if there is none. The world order is kept and frame rows
at the same insertion point follow their sort and tie order. At zero band this puts every equal-value world row
before the frame row. With a positive band, an earlier greater value can put the frame row behind a later
equal-value world row. For example, with band 1, overlapping world rows A and B can keep order A, B as their
values move from 0 and 1 to 0.75 and 0.25. A frame row F at 0.25 then draws in order F, A, B. A mark that must
cover a body through jitter goes on a higher layer. The public row documentation and 2D guide explain this rule.

**What that guarantees**, for any `b` above 0, any number of rows and any motion, within one timeline:

1. *One total order.* The order is a list, so however many rows overlap there is no cycle and no tie.
2. *The pair rule.* Two rows with history that are near at a tick change their relative order at that tick only
   if the one moving in front is more than `b` above the other. Relative order changes only when that pair
   exchanges, and that is the only exchange the list allows a near pair.
3. *No reversal and return without real movement.* If two rows overlap at three ticks, in one order, then the
   other, then the first again, one of them moved, or changed its sort value or size, by more than `b` in
   between. Rows that overlap have circles that touch. If the two stayed near throughout, the two reversals
   needed the difference of their sort values above `b` and then below minus `b`, a swing of more than `2b`, so
   one value changed by more than `b`. If at some tick they were not near, their centres were more than `2b`
   further apart than circles that touch allow, so one moved more than `b`. So a crowd whose rows each stay
   within a range of `b` never shows an overlap flip and flip back, whatever else moves through it.
4. *It still reorders.* After every tick no two neighbours in the list are waiting to exchange: near neighbours
   are within `b` of true order and other neighbours are in exact order. A row that passes the row beside it by
   more than `b` exchanges with it at that tick.

**The travelling pair.** The design review of 13 November gave the case that broke an earlier draft, which held a
band around each row's own sort value. With `b` at 1, overlapping rows A and B have sort values 0.0 and 0.1, then
2.0 and 2.1, then 2.2 and 2.1, then 2.1 and 2.3. Each row's own band is used up by the journey, so held values
follow the true ones and the pair swaps at the third tick and back at the fourth. Under the pair rule A stays
behind B throughout, because A is never more than 0.1 above B. No filter on one row's value can do this: the rule
has to be about the pair.

**What it does not guarantee.** Rows that are not neighbours in the list can be more than `b` out of true order,
through a chain. Take three rows that all overlap, kept in the order A, B, C, with A 0.9 `b` above B and B 0.9 `b`
above C. No pair may exchange, yet A is drawn behind C from 1.8 `b` above it. No total order avoids this: putting
A in front of C means exchanging a pair that has not passed, which is the flicker the band exists to stop. This
design keeps the pair rule and gives up a bound on rows further apart. In the probe's packed crowd of 10,000,
with `b` at the range of the jitter, 0.04% of overlapping pairs were more than `b` out of order at a tick, about
one in a million more than `2b`, and the worst was 2.4 `b`. Without the near test, with the band between every
two rows, those were 1.2%, 0.18% and 4.6 `b`, and they grew with the size of the crowd, because every row at
nearly the same height joins the chain whether or not it is anywhere near. That is why the near test is part of
the rule. WP5.3 records the same figures for `SIM-2D`'s crowd.

The order is updated on the CPU at each tick and uploaded as a list of row indices. A depth buffer was not
chosen: blended edges need back-to-front drawing whatever a depth test does, so depth would add a second path for
the opaque parts only. A GPU sort was not chosen: the kept order of 10,000 rows took 121 µs a tick in the probe
([probe 4](../../../.orchestrate/evidence/RENDER-2D/planning-probe.md#4-does-a-kept-order-with-a-band-stop-reversals-and-what-does-it-cost)).

### 5. One pass, one draw

The sprite pass has one pipeline with one blend state, source plus destination times one minus source alpha, on
colour and alpha, and no depth. Texels are premultiplied. A row's tint multiplies the texel; its flash replaces
the colour with the flash colour inside the sprite's own alpha, by the flash amount; its additive value scales the
alpha it writes toward zero, so a fully additive sprite adds its colour and hides nothing.

A scene declares up to eight sheets, and all of them are bound for the whole pass: each is one array texture of
pages, with its frame table. The count is a design constant, half of WebGPU's default for sampled textures, and a
ninth sheet is refused at preparation. Every row of the frame, whatever its sheet, layer and blend, is drawn by
one instanced draw that walks the order list. Unused slots hold a placeholder, so the pipeline and its layouts
never change when a sheet arrives, changes or leaves.

The eight count sheet products, not a game's images. A game written on the SDK had one product for each
image, so it could hold seven beside the SDK's own, and its eighth stopped it at startup
([what the story-led game asked for](#what-the-story-led-game-asked-for)). From `GAME-SDK` WP100 the SDK's
cook [packs a game's sheets](../GAME-SDK/DESIGN.md#a-games-sheets-are-packed-wp100) of one kind and density
into one product, which the source form of [mechanism 8](#8-sheets) already allows: many images, each with
its own grid. So the count, the pass and its layouts stay as they are, and a lit scene has room for
[its ninth texture](#10-light-and-darkness).

### 6. Sampling: two kinds of sheet

A sheet is **pixel** or **smooth**.

- **Pixel** sheets use spatial filtering in the sprite's projected local axes in the existing sprite
  draw. The base kernel in each axis is a one-output-pixel box. Near 1.5×, convolve it with a unit-area
  tent. Start with a tent radius of `20 (s - 1)² (2 - s)²` output pixels for axis scale `1 < s < 2`.
  Integrate the kernel over the source texel intervals for normalized, nonnegative weights. Keep this
  filter's support within 1.25 source texels on either side in each magnified axis.

  Near 2×, map the output pixel centre back into the selected frame by inverting the same transform that
  placed its quad. Both the source texel and the phase within it use the final picture pivot and signed scale,
  with the quad's rotation, density and trim. Reconstruct over the resulting frame-local neighbourhood.
  Cover the full off-grid transition, including the phases where output sample centres cross texel
  edges on one or both axes. The builder can vary the weights with subpixel phase or neighbouring
  texels, consider both axes jointly and use a wider footprint within the existing gutter. The
  reconstruction meets the authored sample continuously at alignment and transitions smoothly in scale
  to the surrounding filters. The draw interpolates through each projected edge across a symmetric
  shoulder. The weights compose in the sprite's two local axes to preserve the checker pattern through
  crossings on both axes. Pairwise transfers between the weights temper brightness changes in high-contrast marks.
  Reconstruction retains coverage alpha and fades to ordinary coverage colour as its contributing
  texels become transparent. The CPU overdraw estimate and the emitted standalone quad use the same
  pixel-filter support radius. Judge the original stripes and checker through repeated crossings in
  WP3.8 and tune against the still and motion inspections. Fade the magnification corrections as the
  smaller axis approaches minification, from full strength at 1.25× to zero at 1×.

  Aligned whole scales retain the original texels at 1× through 6× at every backing extent. Pixel
  sheets are never block-compressed.
- **Smooth** sheets are sampled trilinearly from mip levels, and may take the profile's compressed format as
  other textures do.

Filter premultiplied scene-linear RGBA. At 1× the finest alternating pattern lies at the output grid's
Nyquist limit. The byte guarantee is for grid alignment, and the visual claim for scrolling is judged
at the scales and viewing conditions in WP3.

Below one output pixel a texel, both kinds read mip levels, which are box-filtered in linear light from the
premultiplied texels. Frames are separated by a gutter wide enough that no mip level the sheet holds reaches a
neighbour, and the shader keeps a sample inside its own frame. The smallest scale claimed is 0.25. Below it a
sprite is still drawn, from its smallest level, and no claim is made for how it looks.

A standalone sprite's quad covers the support of the filter past its frame into the transparent gutter,
so its outline is antialiased by the same sampling. The widened magnification filter fits the existing
gutter. A frame marked as a **tile** has no expanded geometry. Filter taps past a tile edge use that frame's
extruded edge. Adjacent tiles keep their shared vertices and ownership of the output pixels along the join.

### 7. Colour

Sheets are sRGB. The cooker, or the engine for an embedded sheet, premultiplies in linear light. The sprite
target is scene-linear half-float at the output's extent, and it is the pre-tone input that
[`APPLE-TILE:WP3`](../APPLE-TILE/DESIGN.md#mechanisms) lets a producer bind, with a fixed exposure of 1.

A 2D scene selects a **display-referred transfer** in the output half: a value from 0 to 1 is sRGB-encoded with
no tone curve and no dither. An opaque texel therefore leaves the frame as the 8-bit code it was authored with.
All 256 codes survive the half-float target with 0.46 of a code to spare
([probe](../../../.orchestrate/evidence/RENDER-2D/planning-probe.md#3-do-authored-8-bit-colours-survive-the-half-float-scene-target)).

Blending is in linear light, which is the engine's one colour contract (C07). Soft art therefore looks lighter
over dark than in a paint tool that blends in display space. White at half alpha over black is code 188.
An opaque, aligned texel passes through at its authored colour.

Tints and additive sprites may push a value above 1. The target keeps it, and what leaves the frame depends on
the display mode.

**The two display modes.** The output half resolves one display mode for a generation, the 8-bit mode or the
float mode, as [APPLE-PRESENTATION](../APPLE-PRESENTATION/DESIGN.md#techniques-and-evidence) designs them. The
display-referred transfer has a form for each. WP1 built the first. WP6 builds the second, because the EDR
surface landed after WP1 and gave a 2D scene only the 8-bit form's codes, decoded onto the float drawable.

| | The 8-bit mode | The float mode |
|---|---|---|
| **Where** | Chrome, the simulator, a Mac with no EDR display, and a Mac with SDR forced | A Mac whose surface is the `Rgba16Float` EDR surface |
| **The transfer writes** | sRGB codes into the `Rgba8Unorm` display image, each channel clipped at white. Present copies the image to the surface | The sprite target's linear values into the float target, in the present pass, with 1.0 at SDR white. The target is the drawable, or the texture that stands for it in a test or a capture. A value from 0 to 1 is written as it is. A value above 1 is kept up to the stored ceiling of the display's current headroom H and clipped there, channel by channel. There is no tone curve and no dither |
| **An opaque texel leaves as** | Its authored 8-bit code | The linear value that the sRGB curve rounds back to that code |
| **Capture reads** | The display image | By default, the float target the surface was given, through engine capture's tap as for a 3D host, with its encoding in the capture's record. A capture that names the 8-bit stage reads [that stage](#an-8-bit-capture-of-a-float-mode-host) |

**The stored ceiling.** H is the frame host's display headroom. The platform publishes it as a float, and it
takes any value from 1 up, not only whole ones. The float target stores half-floats, so the clip is at the
**stored ceiling**: the greatest half-float that is not above H. Clipping at H itself would not do, because the
write then rounds H to the nearest half-float, which can be above it. At H = 1.7 the nearest half-float is
1.7001953125 and the stored ceiling is 1.69921875. At 1, 2 and 8 the stored ceiling is H. So no submitted value
is above H, whatever H is. The EDR present pass already receives the stored ceiling beside H for a 3D host, and
the float form uses that one value.

At H = 1 the float mode clips at white as the 8-bit mode does, so its frame, encoded to 8 bits, is the 8-bit
mode's to within one code at every pixel. A change of H reaches the next frame and creates nothing.

The float form reads the sprite target itself. A float-mode generation therefore holds no 8-bit display image
and runs no 8-bit transfer, except while [a capture of the 8-bit stage](#an-8-bit-capture-of-a-float-mode-host)
is enabled: the mode costs one full-screen pass, not two. Both forms' pipelines are made when the
host is prepared, wherever the float mode can be selected, so a generation build that changes the mode compiles
nothing. A 2D host changes mode through the generation transition a 3D host uses, in each direction the output
half offers.

<a id="an-8-bit-capture-of-a-float-mode-host"></a>

**An 8-bit capture of a float-mode host.** A capture that asks by name for the 8-bit stage on a float-mode 2D
host is served, as it is on a float-mode 3D host. It is never refused for the mode and never answered with
another stage's pixels. The existing capture-stage change builds the 8-bit display image for it, and while that
capture is enabled a frame also runs the 8-bit form of the transfer into that image, which the capture reads.
The frame it reads is the one the 8-bit mode submits for the same scene state, to within one code. The surface
is still given the float frame, with the values it has when nothing is captured, and the display mode does not
change. The capture can be disabled and enabled again, as a recorder does after it replaces a surface or a
device. The Mac window's qualification observer records this way: its recording is 8-bit, and it asks for the
8-bit stage by name when it starts and each time it restarts. So a 2D game on the float surface runs the same
with the observer recording as without it.

*The 8-bit stage is the 8-bit mode's output, whole.* While that capture is enabled the frame has two outputs,
and each is a target the display transfer wrote. The display image is not a copy of the float frame: the 8-bit
form of the transfer writes it from the sprite target, and capture reads it at the point of the frame where the
8-bit mode's capture reads its own, after every stage the output half draws between the transfer and that read.
Today there is none. [`GAME-UI`'s interface stage](../GAME-UI/DESIGN.md#1-the-interface-stage) is the first, and
this is the handoff to it: in such a frame the stage draws its paint list into both outputs, in its float form
into the float target and in its 8-bit form into the display image, each blended in its own target's colour
space. The recording then shows the interface the player sees, and it is still the frame an 8-bit-mode host
with that interface submits, to within one code. A recording made by converting the finished float frame would
not be: black at half alpha over a sprite channel of 2 leaves 1 on the float target, which converts to code 255,
where the same row over the 8-bit scene's clipped white is code 188. So no recorded pixel is made from the
float target. WP6 builds the stage this way, with no interface to draw. `GAME-UI:WP1` builds the paint list's
draw into the display image and compares a recording with a visible overlay against the 8-bit mode's frame,
because the interface first exists there. Where the two designs meet, this paragraph governs.

*When the capture stops.* Disabling the capture ends the stage's work and gives its storage back. Every frame
the host starts after the disable, with no 8-bit capture enabled again, runs the sprite pass and the present
pass and no other full-screen pass. The 8-bit display image and the capture's readback storage are released
once the frames that were in flight at the disable have retired, and the host then holds what a host never
asked for the stage holds. Nothing waits for that: the disable returns at once, as it does today. A capture
enabled again before the host starts another frame, as the observer's restart does, finds the stage in place
and is accepted with frames in flight. So a float-mode host with no 8-bit capture enabled, whether none was
ever asked for or the last one has been disabled, holds no 8-bit display image and runs no 8-bit transfer, as
above.

**Which games get the float surface.** The shell chooses the surface when it creates the window, before the
scene is prepared, so it cannot read the scene kind and asks the game. The game contract has one EDR
declaration, which `APPLE-PRESENTATION:WP6` added for a 3D game and which is off unless a game makes it. A 2D
game makes the same declaration, and nothing else about the game changes with it: every 2D host can draw both
forms of the transfer. A game that makes it and prepares a 2D scene is given the float surface wherever the
shell gives a 3D game one, and a game that does not make it keeps the 8-bit surface on every display. The
declaration's own documentation covers both scene kinds, and the 2D creator guide says what it does. The Crowd view, which
the guide has a game maker copy, makes the declaration, so a copied game gets the float surface on an EDR
display without its author learning of the declaration first. The V1 game makes it for its sprite selection.
The Crowd view's retained proofs run without a window and a display record, so they stay in the 8-bit mode.

Clipping at the stored ceiling, not a highlight curve, is this design's choice: it is what the 8-bit mode does
at white, it keeps every value below the ceiling exact, and at H = 1 the two modes agree. It shifts the hue of
a saturated highlight brighter than the display can show. How the float frame looks on the panel is the
output half's, and no item here judges it.

### 8. Sheets

**Source.** A sheet is a folder in the scene's assets: PNG files and one description. Each PNG is one frame, named
by its file name, or a grid of equal cells named by file name and cell number. The description gives the kind,
the density in texels per world unit, the pivot of each frame (the centre if it says nothing), which frames are
tiles, and grid cell sizes. Its syntax is the builder's.

**Product.** The cooker trims each frame's transparent border, packs the frames into pages of one size, and
writes one product: the pages as one array texture, for each profile, and a frame table with each frame's name,
page, rectangle, trim, source size, pivot and tile mark. A frame larger than a page is refused by name. This is
the sprite-sheet product the module list asks of `CONTENT-LOOP`.
The cooker produces the same mip levels, transparent gutters and extruded tile edges as the embedded path.
Both products use the sampling rules in [mechanism 6](#6-sampling-two-kinds-of-sheet).

**Placement.** A row's position anchors the pivot. A cooked pivot is in original, untrimmed frame texels
(each cell is its own frame), measured from the top-left corner, X right and Y down. The default is half the
original width and height. For a corner or sample at `q` relative to the trimmed rectangle, its offset from
the pivot is `trim_origin + q - pivot`, where `trim_origin` is the rectangle's top-left in the original frame.
Convert that offset to world units using the sheet density, apply the row's signed scale and the Y-axis
conversion, then rotate counterclockwise and translate by the row position. World rows use the interpolated
pose and the frame selected for this picture, defaulting to the committed frame. Frame rows use the supplied
pose. The order bounds in mechanism 4 use this pivot convention, and texture sampling stays relative to the
packed rectangle. Existing embedded frames keep their top-left anchor.

**Residency.** A sheet is a [lease](../CONTENT-LOOP/DESIGN.md#leases-wp1): residency uploads the pages under its
own budget and lends them after the frame that recorded the last copy is submitted. In a 2D scene residency runs
with leases only. The frame table is read from the product the lease names, by its content hash.

**One switch.** An edited sheet's pages and its frame table change in one submitted frame, under
[the content publication](../CONTENT-LOOP/DESIGN.md#one-publication-one-switch-wp1-wp2). No frame shows new pixels
under old rectangles. A discarded switch frame commits nothing. On Mac and Chrome, the game keeps updating and
submitting frames with the old sheet while the edit cooks, the changed product loads and the budgeted upload
stages it. Fetch and preparation must let the frame loop advance while the replacement is pending. WP4 records
the moving scene on elapsed time from before the save through first use and checks for a visible pause against
the same run's pre-save motion. The reload has no separate numerical timing budget.

**Frames by name.** A game asks a sheet for a frame by name and keeps the handle. The handle stays valid across
edits and shows whatever the current sheet gives that name, wherever the cooker packed it. A name the current
sheet lacks draws nothing and is counted in the frame's record. A sheet that is not resident yet, at first load
or after device loss, is absent: its rows draw nothing, and they all appear in one frame when it arrives.

**Embedded sheets.** A game may also hand over a sheet's images as bytes when the scene is prepared, with the
same kinds, frames and names. Tests, tools and a fallback use this, and it is how WP1 to WP3 draw before the cooked
product exists. An embedded sheet is rebuilt from its retained bytes after device loss.

### 9. What a game reaches through the SDK

A game maker never names a sprite row. They write against `thrum`, the SDK's crate, and
[its design](../GAME-SDK/DESIGN.md#9-frame-functions-looks-and-the-interface) already says how a screen changes
what it shows: a frame function dresses a look through `Shown<L>` and draws through `Draw2d`, for one picture,
and can never change the world. The sprite essentials are more words on those two and on `Color`. They add no
frame parameter, no look and no second way to draw.

**One owner for each kind of state.**

| State | Example | Owner | Lasts |
|---|---|---|---|
| The world's: which sprite an entity has, its base tint with its alpha, its layer, its transform | `Sprite`, `Transform2d` | The game's rules, on the tick page. The same on every machine, saved and replayed | Until a rule changes it |
| This screen's dressing of a sprite: turn, scale on each axis, mirrors, tint, alpha, offset, hiding | `Shown<Sprite>` | The SDK's screen state in `thrum` (`GAME-SDK`) | One picture. The next starts from the world's values |
| This screen's drawn sprites | `Draw2d` | The SDK's screen state in `thrum` | One picture, or the lasting time the call names, on the screen's clock |
| Sprite rows, the kept order, a picture's changes as packed for the GPU | | This module (`thrum-render`) | It keeps nothing of a picture's dressing or frame rows once the picture is encoded, beyond what restores a changed row |
| The public names a game writes | | `GAME-SDK`'s design, in its reference | |

**Dressing a sprite.** Each call acts on one entity's sprite, on this screen, for the picture being made:

| A frame function | Does | Swarm entry |
|---|---|---|
| Turns it by an angle | The sprite is drawn turned by that angle, counterclockwise, on top of the entity's own rotation, about its pivot, or about the pivot as the picture's offset moved it | R20 |
| Scales it on each axis | The sprite's width and height are multiplied separately about the pivot, in the sprite's own axes. The existing one-number scale is the same on both | R18 |
| Mirrors it on either axis | The art is reversed left to right or top to bottom about the pivot | R21 |
| Sets its alpha | The sprite's opacity is multiplied by a number from 0 to 1, whatever its tint. The SDK clamps a number outside that range | R30 |

They compose with each other and with the calls that exist (a clip, a tint, a flash, an offset, hiding), in
one change for the row ([mechanism 3](#3-sprite-rows)). A dressed sprite still glides: the SDK hands the
renderer the turn, the scales, the mirrors and the alpha, and the GPU goes on interpolating the pose between
ticks. The SDK replaces a pose on the CPU only where it already did, for a predicted character in a match.

A colour takes an alpha wherever a sprite takes a colour. On the entity's own `Sprite` it is world state: a
rule sets it, every screen shows it and a save holds it. On a picture's tint it is this screen's. The alpha a
frame function sets multiplies whichever tint the picture has.

**Drawing a sprite that is no entity.** A frame function draws a named frame of the game's catalog at a world
place, with its own turn, scale on each axis, mirrors, tint, alpha and layer. This is the `sprite` call
`GAME-SDK`'s reference already gives `Draw2d`, built for the first time.

- *It is a frame row.* The frame's pivot is put at the place. It is drawn in the one sprite draw, among the
  world's sprites, and it has no identity, no history and no interpolation.
- *It is where the function puts it, in every picture.* To follow an entity the function reads that entity's
  pose, which is the pose this picture shows, between ticks and predicted. A sprite drawn there lies on the
  entity's own sprite in that picture and never trails it. To move by itself it is drawn again at a new
  place by the next run. An effect is therefore a few lines of a frame function that keep its start in a
  `Screen<T>` value, and no emitter is built.
- *It lasts one picture*, or the time the call names, as everything drawn does. A lasting sprite stays as
  it was drawn, starts its time at the first picture that is submitted, and its time runs on the screen's
  clock, through a pause.
- *Its order is a sprite's order.* Its layer defaults to a `Sprite`'s default, and within a layer it sorts by
  its place as [mechanism 4](#4-order) orders a frame row among world rows. A decal or a ring goes on a layer
  below the bodies, and a mark that must cover a body goes on a layer above. Drawn sprites at one place and
  layer keep the order they were drawn in.
- *The scene's limit.* A scene can draw at least as many sprites in a picture as it can hold entities. A draw
  past the scene's limit is dropped, counted in the frame's record and reported in the screen's diagnostics.
  It never panics and never allocates in the frame.
- *It is per-frame paint.* The scene's sprite shader shades retained rows only, so it leaves a drawn sprite
  as drawn, as it leaves the background. The sprites guide says so.

**Names.** `GAME-SDK`'s design is the authority for what a game writes, and its reference already has
`shown.of(entity)` with `.flip_x(bool)`, `.tint(colour)` and `.scale(s)`, and `draw.sprite(asset, at)` with
`.tint(c)`, `.scale(s)` and `.lasting(seconds)`. This design proposes the missing words to it, in the SDK's
own vocabulary and close to what the swarm game looked for:

| Proposed | On | The swarm game looked for |
|---|---|---|
| `.turn(angle)` | A dressed sprite and a drawn sprite. `Pose2d` and `Transform2d` already say "turn" | `rotate(..)` |
| `.scale_xy(x, y)` | Both | `scale_xy([1.1, 0.9])` |
| `.flip_y(bool)`, and `.flip_x(bool)` on a drawn sprite | Both | `flip_y` |
| `.alpha(a)` | Both | "an alpha, as most 2D engines' tints do" |
| `Color::rgba(r, g, b, a)` | Wherever a sprite takes a colour | `Color::rgba(1.0, 1.0, 1.0, 0.5)` |
| `.layer(n)` | A drawn sprite, as `Sprite::layer` | |

The builder uses these names unless `GAME-SDK`'s reference names the calls first, and the guide says
"rotate", "squash" and "opacity" in its prose so a search finds them. The test screen answers what a picture
dresses and draws, as it answers bursts today; those calls are the builder's to name.

**Built in `GAME-SDK`'s crate, by this module's builder.** The calls, their play-host mapping, the test
screen's answers, the sprites guide and the kit scene are built in WP9 and WP10 under
[seam ruling 4](../ARCHITECTURE.md#seam-rulings-for-render-2d), and belong to `GAME-SDK` once built. No name
or invariant of the SDK's core changes, no renderer type appears in what a game writes, and a game that makes
none of the calls submits the same bytes as before.

### 10. Light and darkness

**A lit scene.** A scene that declares an ambient light is a lit scene. The declaration is part of what is
prepared: the pass, the target and the pipelines below are made when the scene is prepared, and nothing is
compiled or created when a light first appears. A scene that declares none is what it was: the same passes,
the same resources and the same submitted bytes, with no light work on the CPU or the GPU.

**The light buffer.** A lit scene holds one colour target, scene-linear half-float, at the view's extent times
a scale. In each picture a **light pass**, before the sprite pass, clears it to this screen's ambient colour and
adds every light in view into it, as one instanced draw of quads with additive blending. So the buffer holds,
for each place in view, the ambient light plus every light that reaches it. The sprite pass then multiplies
what it draws by the buffer at that pixel.

This is the technique Unity's 2D renderer ships: lights drawn into light textures, which its lit sprites
sample ([2D renderer reference](https://docs.unity.com/en-us/engine/current/manual/unity2d/2d-urp/2drenderer-data-overview),
read 19 December 2026). It is chosen over a loop over the lights in each sprite's own fragment, because the
buffer's cost is the pixels the lights cover, once, whatever the crowd's overdraw, where a loop pays for every
light again at each layer of overdraw. Shadows, if a game asks for them, are drawn into the same buffer for
each light, so this choice does not have to be made again.

The scale is a quality setting of the scene, never a cut: one half of the view's extent on each axis by
default, which is the default of Unity's light textures, and the view's own extent for a scene that wants a
cone's edge as sharp as its pixels. Light is smooth, so the buffer is sampled with linear filtering. Sprite
texels are sampled exactly as before and only multiplied, so pixel art stays as crisp lit as unlit at either
scale.

**A light** is given for one picture: a place in the world, a colour whose channels may be above white, a
radius in world units, an inner radius inside which it has its full colour, and for a cone a direction and an
angle. Its brightness falls smoothly, never rising, from the inner radius to exactly zero at the radius, and
a cone's sides are as soft. So a light has no visible edge and a quad of its radius bounds it. The renderer
keeps no light between pictures. Lights are few beside sprites, so whoever supplies the picture gives each
light where that picture shows it, and a light carried by a gliding sprite lies on that sprite in every
picture. A scene declares how many lights one picture may hold, 256 unless it says otherwise. A light past
that count is dropped, counted in the frame's record and reported, and it never panics or allocates in the
frame. A light whose quad is wholly outside the view costs no pixels.

**What is lit.** Everything the scene's sprite pass draws: the background, tiles, world rows and frame rows.
The background of a lit scene is drawn as a fill that reads the buffer, so the empty sky between sprites
darkens with the rest. A row carries an **unlit** amount, and a row that is unlit is drawn at its own colours
whatever the buffer holds, so a flame, a glow or a mark over a character stays bright in the dark. A row's
additive value works as before, lit or unlit. Light is applied after
[the game's sprite shader](#11-values-a-game-gives-its-shader), to the colour it returns, so a shader needs
to know nothing of light. The interface is drawn at its own stage afterwards and is never lit, and the bars
beside a camera's exact rectangle are no part of the scene and stay as they were.

**Colour.** The multiplication is in scene-linear light, and a lit value above 1 is kept as a tint's is
([mechanism 7](#7-colour)). In the float mode the frame leaves in floats. In the 8-bit mode a falloff across
a dark floor would show bands, so a lit scene's transfer adds a dither of less than half a code before it
rounds. A value that is exactly a code, which is every opaque aligned texel that is unlit or under white
light, still leaves as that code: the half-float target leaves 0.46 of a code to spare
([probe](../../../.orchestrate/evidence/RENDER-2D/planning-probe.md#3-do-authored-8-bit-colours-survive-the-half-float-scene-target)),
and the dither stays inside it. So mechanism 7's promise holds wherever the light is white, and a scene that
is not lit has no dither, as before.

**Lifecycle and cost.** The light pass is a named, timed pass. The buffer follows the view's extent through a
resize and a change of density, and is rebuilt with the generation after a replaced device. It has no
history, so a discarded frame has nothing to roll back. A lit scene binds nine textures in the sprite pass,
the eight sheet slots and the buffer, inside WebGPU's default of sixteen.

**What a game writes.** `GAME-SDK`'s design is the authority for the names, as for the sprite calls, and
[its reference](../GAME-SDK/DESIGN.md#r5-looks-cameras-the-interface-and-assets) carries them from
19 December 2026. Each kind of state keeps one owner:

| State | The call | Owner | Lasts |
|---|---|---|---|
| That the scene is lit, its ambient colour as the scene starts, and the buffer's scale | `scene.lighting(Lighting2d::ambient(Color::NIGHT))`, which takes `.sharp()` for a buffer at the view's own extent and `.lights(n)` for the count a picture may hold | The scene's description | The scene |
| This screen's ambient colour | `Screen<Lighting2d>`, as `Screen<Sky>` is: a frame function sets `lighting.ambient`, for a flash of lightning or a dawn | The SDK's screen state | Until set again, or the scene is entered again |
| A light in the world | `Light2d`, a look: `Light2d::point(colour, radius)`, `::cone(colour, radius, angle)`, with `.strength(s)` and `.inner(radius)`. It is at its entity's transform, and a cone points along the entity's turn | The game's rules, on the tick page: lit, moved and put out by a rule, the same on every machine, saved and replayed | Until a rule changes it |
| This screen's dressing of a light | `Shown<Light2d>`: `.strength(s)`, `.radius(r)`, `.hide()`, for a flicker | The SDK's screen state | One picture |
| A light with no entity | `draw.light(light, at)`, with `.lasting(seconds)`, for a muzzle flash or a strike of lightning | The SDK's screen state | One picture, or the time named |
| A sprite that light does not touch | `.unlit()` on `Sprite`, on a drawn sprite and on a burst | With the sprite: the world's on an entity, the screen's on a drawn sprite | As its sprite |
| A sprite that adds its colour, for a halo | `.glow(amount)` on `Sprite` and on a drawn sprite, which is the additive value the pass has had since WP1 and the name the SDK's reference already gave it | With the sprite | As its sprite |

The SDK gives the renderer each picture's lights at the pose that picture shows, between ticks and
predicted, as a frame function reads a `Pose2d`. The test screen answers a picture's ambient colour and its
lights. In a scene that is not lit, a `Light2d` draws nothing, the first one is reported once in the screen's
diagnostics with the scene's name, and `.unlit()` changes nothing.

What a light means in play stays the game's. A rule that asks whether a place is lit reads its own `Light2d`
entities and measures, and the SDK offers no query of the buffer, which is this screen's picture and not the
world.

**Built in `GAME-SDK`'s crate, by this module's builder.** The calls, their play-host mapping, the test
screen's answers, a chapter of the book and the lit kit scene are built in WP13 and WP14 under
[seam ruling 5](../ARCHITECTURE.md#seam-rulings-for-render-2d), and belong to `GAME-SDK` once built. A game
that declares no lighting submits the same bytes as before.

### 11. Values a game gives its shader

[The sprite shader](../GAME-SDK/DESIGN.md#an-agents-change-and-see-loop-wp90-with-wp30-and-wp93) is one
WGSL function of the game's, `shade_sprite`, which `GAME-SDK` WP90 added to this module's pass under
[ruling 19 of track 8](../ARCHITECTURE.md#seam-rulings-for-track-8). It could read a sprite's colour, its
place on the sprite, its tint and its place in the world, and nothing the game knows. Two additions.

- **The time, with no declaration.** Every shader can read `thrum.time`, this screen's clock in seconds,
  which runs through a pause, and `thrum.scene_time`, the scene's clock at the picture's own moment, which
  stands in a pause. They are the two clocks a frame function reads from `Frame`.
- **The game's own values.** A shader file may declare one struct named `Inputs`, of up to sixteen fields,
  each an `f32`, a `vec2<f32>`, a `vec3<f32>` or a `vec4<f32>`, and reads them as `inputs.pulse`. The engine
  gives the struct its binding: a file that declares a binding of its own is still refused. The tool writes
  a typed constant for each field into the game's catalog, beside the shader's own, so a misspelt field or
  a value of the wrong type is a compile error in the game and never a silent zero.

A value is this screen's state. A frame function sets it through `Screen<ShaderInputs>`, as
`inputs.set(art::dusk::PULSE, 0.4)`, and it stays until it is set again or the scene is entered again. A
field never set is zero. The values a picture's frame functions leave are the values that picture is drawn
with. They reach the GPU as one small uniform written whole when a value has changed, so setting a value
compiles nothing and creates nothing, and a scene with no shader, or a shader with no `Inputs`, pays nothing.
`thrum check` refuses a field of another type, a seventeenth field and a second struct, each with its file,
line and column, as it refuses a bad shader today. When a saved shader changes its `Inputs`, the reload keeps
the value of every field that kept its name and type.

The shader still shades retained rows only. It leaves drawn sprites and the background as drawn, and in a
lit scene [light is applied after it](#10-light-and-darkness). The sixteen fields are a design constant, as
the eight sheet slots are, and unlike them it is reported before the game runs.

**Built under [seam ruling 6](../ARCHITECTURE.md#seam-rulings-for-render-2d)** in WP15: the binding and the
time are this module's, in the pass; the catalog's constants, `Screen<ShaderInputs>`, the check, the reload
and the chapter are `GAME-SDK`'s, in its crate and tool, built by this module's builder.

### 12. Drawn shapes

`Draw2d` gains the shapes a frame function draws for one picture. They are words of the SDK
([ruling 7](../ARCHITECTURE.md#seam-rulings-for-render-2d)) over what this module has: every shape is frame
rows of the one draw, from frames of the SDK's own sheet, so the pass, its pipeline and its slots do not
change.

| A game writes | What is drawn | Rows |
|---|---|---|
| `draw.rect(rect)` | The rectangle, filled | One, whatever its size |
| `draw.line(a, b)` | A straight line with square ends | One |
| `draw.polyline(&points)` | A line through the points, with no gap at a corner | One for each segment |
| `draw.circle(at, radius)` | A filled disc | One |
| `draw.ring(at, radius)` | A circle's outline | Its segments: enough that no edge is more than half an output pixel from the true circle, and at most 128 |
| `draw.shape(shape, at)` | A `Shape2d`, as the look draws it on an entity | As that look |

- **Each takes** `.color(c)`, whose alpha blends as [mechanism 7](#7-colour) says; `.layer(n)` and
  `.sort(v)`, ordered as any frame row is; `.unlit()` and `.glow(a)`, as a drawn sprite takes them; and
  `.lasting(seconds)`. A line, a polyline and a ring take `.width(w)` in world units, and without it are one
  output pixel wide at any zoom. A line and a polyline take `.dashed(on, off)` in world units, which draws
  one row for each dash in view.
- **Edges.** A rectangle and a line whose edges fall on output pixels cover exactly those pixels. Any other
  edge, and a disc's, is blended over at most one output pixel on each side of the true edge, at any size:
  the disc's frame is sampled so that its edge stays that sharp from 4 output pixels across to the whole
  view.
- **They are this screen's and last one picture,** unless they say `.lasting`. They count against the
  scene's frame-row capacity as drawn sprites do, and a shape past it is dropped and counted, never drawn
  in part.
- **A scene that draws no shape** submits the bytes it did.

A rectangle over the whole view is one row. That is what S15 asked for.

### 13. Particle effects

A **particle effect** is a file of the game's, `assets/effects/<name>.effect.ron`, cooked with its art and
named in the catalog as an `EffectAsset`. It says what one particle is and how particles are born.

| The file says | Meaning |
|---|---|
| `sprite` | A frame, a list of frames to pick among, or a clip, of one of the game's sheets. Without it, the SDK's soft dot |
| `count`, `rate` | How many a burst throws at once, and how many a second a stream gives |
| `from` | Where they are born about the place given: a point, a circle, a rectangle or a line |
| `life`, `speed`, `direction`, `spread`, `spin` | Each a range a particle draws its own value from |
| `gravity`, `drag` | An acceleration, and how fast a particle slows |
| `size`, `color` | Keys over a particle's life, the colour's alpha included, eased between |
| `glow`, `unlit`, `layer` | As a drawn sprite takes them |
| `follows` | Whether particles stay where they were born or move with the place they were born from |

A frame function plays one two ways. `draw.burst(effect, at)` throws its `count` once, as today's call
does for its one mark. `draw.emit(effect, at)` is a stream: asked again in each picture it should go on, it
gives its `rate`, and when it is no longer asked its particles live out their lives. Each takes `.color(c)`,
`.scale(s)`, `.direction(angle)` and `.rate(scale)`, and a stream takes `.key(k)` where one call site plays
several.

- **A particle is born once and never stepped.** Its place, turn, size and colour at any moment are worked
  out from its birth (place, velocity, time and a seed) by a closed form of the file's gravity, drag and
  keys. So a picture at a given moment shows the same particles wherever the pictures before it fell, a
  dropped frame bends no path, and a replayed capture shows what the first run showed. The seed comes from
  the stream and the particle's number in it, and the clock is the screen's, as a burst's is today.
- **A stream's births are spread along its path.** A stream keeps the place it was last asked at and the
  fraction of a particle it has not yet given, so its births in a picture are spaced in time and along the
  line from that place to this, at any picture rate. A fast mover's tail has no clumps and no gaps.
- **Particles are this screen's and for show.** No rule reads one, and the world's digest does not depend
  on one.
- **Each live particle is a frame row of the one draw,** worked out on the CPU for each picture. That is
  the portable path, and it is the only one built. Working the closed form out in the vertex stage from one
  record for each stream is the accelerated path, added only if WP17's record shows the CPU path costing a
  picture more than it should ([the hardware-native decision](../../design/decisions/HARDWARE-NATIVE-ENGINE.md)).
- **A scene holds a fixed number of live particles,** 4,096 unless `scene.max_particles(n)` says otherwise,
  added to its frame-row capacity. Past it a birth is skipped and counted; no live particle is removed.
- **A person can ask for fewer.** The particle amount is a local setting from 0.25 to 1 that scales every
  count and rate on this screen. A game reads nothing of it.
- **A scene that plays no effect** allocates nothing for particles and submits the bytes it did.

A looping effect that is a look on an entity, as a sprite is, is not built: a frame function that asks for a
stream at an entity's pose does the same, and the first game that wants the look gets it designed here.

### Check that it can work

- **A second producer for the output half.** The tone stage already consumes "one explicitly bound scene-linear
  colour plus its matching exposure and extent/sample identity" (`APPLE-TILE:WP3`). A 2D scene is another producer
  of that one input. The graph is already compiled per generation and variant.
- **Rows.** The 3D instance field is the precedent: 10,000 rows of 192 bytes, changed-row upload and GPU
  interpolation, in the V1 game today.
- **Order.** The four guarantees of [mechanism 4](#4-order) follow from the rule by the arguments given there.
  The probe ran the rule on the travelling pair, on 144,000 ticks of random motion with spawns and despawns, and
  on a packed crowd. Every change of relative order obeyed the pair rule. Of 8,229 times an overlapping pair
  reversed and returned, none did so without a move of more than `b`, where the earlier draft's band on each
  row's own value did so 2,805 times on the same motion. In the crowd of 10,000, overlapping pairs that reversed
  and reversed back within 30 ticks fell from 844 a tick to 7. The kept order cost 121 µs for 10,000 rows,
  against 76 µs for an exact sort.
- **One draw with eight sheets.** Eight array textures and one sampler fit WebGPU's defaults. WGSL forbids an
  implicit-derivative sample inside a branch on the sheet number; coverage sampling already computes the
  footprint itself, so derivatives are taken before the branch and the sample inside it is explicit.
- **Magnification.** The original coverage probe measured texel weight and agreed with a texel-area reference.
  WP3's first review showed why that missed the visible defect. The widened kernel retains the weight identity
  and attenuates the alias before the SDR transfer. The planning calculation in the log checks that direction.
  The device captures decide whether the retained detail and residual motion meet the visual bar.
- **Lifecycle.** A 2D scene has no history, so a resize, a discarded frame and a capture frame have nothing to
  carry or roll back beyond what the host already does for uploads.
- **The essentials.** Read at `4fe460209`. `SpriteRow` has `rotation`, `scale` on two axes and an RGBA `tint`,
  for world rows and frame rows alike. `SpriteAppearanceChange` has a tint with alpha, a scale multiplier on
  two axes, a pivot offset and `flip_x`, which is applied on the CPU as the sign of the multiplier; it lacks a
  turn and a vertical mirror. The SDK's play host fills both axes of the multiplier from one number, hands
  bursts over as frame rows, and declares a frame-row capacity of the world's capacity plus 2,048. `Color`
  stores four components and offers only `rgb`. `Draw2d` has only `burst`. So the renderer's part is two
  fields folded into values it already uploads, and the SDK's part is words on types that exist.

## The system as it runs

| State | Owner |
|---|---|
| The 2D scene: its pass, view record, rows, the kept order, frame tables on the GPU, sheet slots | This module (`thrum-render`) |
| Scene-kind selection in the frame host and the split graph; the display-referred transfer's 8-bit form | `APPLE-TILE`'s frame runtime, extended under [ruling 1](#interfaces) |
| The transfer's float form in the EDR present pass, a 2D host's change of display mode, engine capture's tap on a 2D host's float frame and its 8-bit stage on a float-mode 2D host, and the wording of the game contract's EDR declaration | `APPLE-PRESENTATION`, with `T2-CAPTURE` for the tap, extended under ruling 1 in WP6 |
| Render extent, reconstruction, the governor, and the refusal of a provider asked for a 2D scene | `APPLE-PRESENTATION`, extended under ruling 1 so a scene can declare none |
| The sheet product, its cooker and runtime view; pages as a lease; residency in a 2D scene | `CONTENT-LOOP` (`thrum-cook`, `thrum-asset`, `thrum-asset-gpu`), extended under ruling 2 |
| The contribution list and the tentative-frame protocol | `EFFECT-GRAPH`, extended under ruling 2 |
| The sprite scene in the V1 game | `SHOWCASE`'s `examples/v1-game`, extended under ruling 3 |
| The crowd view | This module (`examples/crowd-2d-view`, game content) |
| A screen's dressing and its drawn sprites, the calls a game writes for them, the test screen's answers, the sprites guide and the kit scene | `GAME-SDK` (`crates/thrum`, `docs/sdk`, a kit game), extended under [ruling 4](#interfaces) in WP9 and WP10 |
| The light pass, the light buffer, a picture's lights as packed for the GPU, the unlit amount on a row, the dither of a lit scene's 8-bit transfer; the shader's `Inputs` binding and its two clocks | This module (`thrum-render`), from WP12 and WP15 |
| That a scene is lit, a screen's ambient colour, `Light2d` on the tick page, a screen's dressing of a light and its drawn lights, the calls a game writes for them, the test screen's answers, the lights chapter and the lit kit scene; a screen's shader values, their catalog constants, their check and their reload | `GAME-SDK` (`crates/thrum`, `tools/thrum-cli`, `docs/sdk`, a kit game), extended under [rulings 5 and 6](#interfaces) in WP13 to WP15 |
| The reference crowd, its rules and traces | `SIM-2D` |
| The tick, committed state, the tick page | `thrum-core` |

**A lit frame.** In a lit scene the game also supplies the picture's ambient colour and its lights in that
one call, the light pass draws the buffer before the sprite pass, and the sprite pass reads it. Nothing else
in the order below changes.

**A frame, in order.** The host reads the tick page. On a new tick the game's scene source extracts world rows.
The game supplies the view, frame rows and appearance changes in one call for this picture's pair and alpha.
The engine settles the retained order when the tick or sheet publication changes, using the bounds in mechanism 4.
It resolves the selected art for this draw and uploads the changed rows and order entries. Residency's upload
pass copies. The sprite pass clears the target to the scene's background colour and draws once. Tone encodes it,
capture reads it if asked, and present copies it to the surface. In
the float mode present writes the transfer into the float target and capture reads that target. While a capture
of the 8-bit stage is enabled on a float-mode host, the 8-bit transfer also writes the display image, and that
capture reads it where the 8-bit mode's would. On
submission residency commits and a sheet switch takes effect; on discard nothing commits.

**An artist's journey.** Put PNG files and a description in a folder; the cooker packs them and the game shows
them. Save a changed PNG: the watcher cooks that sheet, residency uploads its pages, and one frame later every
sprite shows the new art. Add a frame: handles to the other names still show the same pictures.

**A game's journey.** Declare a 2D scene with its sheets and capacities. Map components to rows in the scene
source. Return a view each frame. Make the game contract's EDR declaration if colours above white should go
brighter than white on an EDR display. Nothing else in the game names a renderer type.

## Interfaces

Provided, as [the module list](../ARCHITECTURE.md#interfaces-track-3) names them:

| Interface | To | What it is |
|---|---|---|
| **Sprite rows** | `GAME-SDK`, 2D scenes | Mechanisms 2 to 5 cover the view, world rows, frame rows and their order. WP7 lets a source style a retained world row for one picture, and WP8 adds a turn and a mirror on either axis to that change. Both are additions: a source that sets neither draws as before. |
| **Sheets** | `GAME-SDK`, `GAME-UI` | Mechanisms 6 to 8: the source folder, the two kinds, frames by name, embedded sheets |
| **The sprite pass at another stage** | `GAME-UI` | The pass takes its target, view and rows as inputs. `GAME-UI` runs a second instance at the interface stage with a view in output pixels and its paint list as rows. A glyph is a frame, so a font product cooks to a sheet. This module proves only the scene's instance |
| **Crowd view** | `SESSION` | A program that draws `SIM-2D`'s reference crowd, as a diagnostic |
| **2D light** | `GAME-SDK`, 2D scenes | [Mechanism 10](#10-light-and-darkness): a scene prepared as lit, and for each picture an ambient colour and a list of lights, with an unlit amount on any row. An addition: a scene that is not lit prepares, draws and costs what it did |
| **Shader values** | `GAME-SDK` | [Mechanism 11](#11-values-a-game-gives-its-shader): the two clocks every sprite shader reads, and one block of the game's own values for each picture. An addition: a shader that declares no `Inputs` is composed as before |

Asked of other modules. Each is new work inside state another module owns, settled as a
[seam ruling in the module list](../ARCHITECTURE.md#seam-rulings-for-render-2d): this module's builder builds it,
on what the owning module has landed by then, with the behaviour defined here, and it then belongs to the owner.

1. **The frame runtime** (`APPLE-TILE`, `APPLE-PRESENTATION`): scene-kind selection, the display-referred
   transfer, and a scene that declares no reconstruction. Built in WP1. The transfer's
   [float form](#7-colour), a 2D host's change of display mode and its capture, by default and at the 8-bit
   stage, are built in WP6. [The 8-bit stage of a float-mode host](#an-8-bit-capture-of-a-float-mode-host) is
   the 8-bit mode's output up to capture's read, held only while its capture is enabled. `GAME-UI`'s interface
   stage draws into it in its 8-bit form as well as into the float target, and `GAME-UI:WP1` builds that draw
   and proves it with a visible overlay. WP6 also words the game contract's EDR declaration for either scene
   kind; what the shell does with the declaration does not change.
2. **Content** (`CONTENT-LOOP`, `EFFECT-GRAPH`): the sheet product, pages as a lease, and residency and the
   contribution list in a 2D scene. WP4 extends the texture cooker in `thrum-cook` and runtime views in
   `thrum-asset`. The game connects `thrum-asset-gpu` residency to the sprite scene, so `thrum-render` can
   consume the views without a residency dependency.
3. **The V1 game and its shells** (`SHOWCASE`, `T2-CAPTURE`, `PLATFORM-RUNTIME-IOS`): a `sprites` scene
   selection, off by default, that the window, the page, the iOS shell and the capture scripts accept. Built in
   WP1, and for the simulator in WP5.
4. **The SDK's sprite calls** (`GAME-SDK`): the words of
   [mechanism 9](#9-what-a-game-reaches-through-the-sdk) on `Shown<Sprite>`, `Draw2d` and `Color`, their
   mapping in the play host, the test screen's answers, the sprites guide and one kit scene. Built in WP9 and
   WP10. `GAME-SDK`'s design keeps the authority for the names, and its reference is asked to carry them
   ([log](LOG.md), 19 December 2026).
5. **The SDK's light calls** (`GAME-SDK`): the calls of [mechanism 10](#10-light-and-darkness) on the scene,
   `Screen<Lighting2d>`, `Light2d`, `Shown<Light2d>`, `Draw2d`, `Sprite` and a burst, their mapping in the
   play host, the test screen's answers, the report of a light in a scene that is not lit, a chapter of the
   book and one lit kit scene. Built in WP13 and WP14. `GAME-SDK`'s reference carries the
   names.
6. **The SDK's shader values** (`GAME-SDK`): the catalog's constants for a shader's `Inputs`,
   `Screen<ShaderInputs>`, the check of the struct, the reload that keeps values, and the chapter's section.
   Built in WP15, on the hook `GAME-SDK` WP90 built in this module's pass.

**Contracts.** One contract changed for this design, on 13 November 2026, settled in the module list under
ruling 1. C07 and [the hardware-native frame contract](../../design/decisions/HARDWARE-NATIVE-ENGINE.md#frame-contract)
required every view to publish jittered and previous projections, motion vectors, depth, a reactive mask and
reset flags, which a 2D scene never makes. They now name two forms:

| Form | Declared by | Publishes | Providers |
|---|---|---|---|
| Full | Every view of a 3D scene, as before | Everything C07 listed | Selected through the registry, as before |
| No reconstruction | A view of a 2D scene, when the scene is prepared | One unjittered projection, exposure and output extent. No jitter, previous projection, motion, depth, reactive mask, reset flag or guide buffer, and none is allocated. No history key and no render scale | None is resolved, on any device. One asked for by name is refused by name at preparation, never ignored and never fed made-up inputs |

The frame runtime (`APPLE-TILE`) produces the declaration and `APPLE-PRESENTATION` consumes it, in its registry
and governor; both sides are built in WP1 under ruling 1. No 3D view's obligations change, so nothing a V1 module
builds or has built changes. No other contract's text changes. The scene kind is a load-time selection in C04's
sense, not a live change. C05's preview clause is met as `CONTENT-LOOP` meets it. E08 of the architecture brief
still puts pure 2D outside scope, which the owner's page overrides; rewording it is the owner's.

## Cost account

No budget is set (brief, decision 3). Estimates, to be replaced by measurements:

| Work | Estimate |
|---|---|
| Row storage | About 64 bytes a row (Bevy's is 80): 640 KB at 10,000 |
| Upload a tick | Changed rows only. A crowd where everything moves uploads all of them, about 38 MB a second at 60 Hz, and a 40 KB order list |
| Order a tick | 121 µs at 10,000 natively for the kept order in the probe's crowd, where an exact sort is 76 µs; Chrome not measured. The worst case is a tick that gives every row with history a new value: about 25 million exchanges and 10 ms at 10,000. Rows without history are sorted, not exchanged in, so a rewind or a wave of spawns does not pay it |
| Draw | One call; four vertices a row |
| Fill | The sprite target at 3456×2234 is 7.7 million pixels: 62 MB as half-float, plus the output half's 31 MB intermediate. The float mode holds no intermediate, and its drawable is half-float; while an 8-bit capture of it is enabled it holds the intermediate and runs both output passes, and it gives the 31 MB back once the capture is disabled and the frames in flight have retired. A crowd three deep shades about three times its own area |
| Pixel filter | The widened 1.5× footprint meets at most four source texels per axis. Pair adjacent positive weights for up to four hardware bilinear samples per affected fragment. The aligned and base box paths can use one sample. The off-grid 2× cost depends on the chosen neighbourhood and scales with shaded pixels and overdraw. Reuse level zero, the sampler and the sheet bindings, and derive scale-dependent terms once per quad where possible |
| A sheet | 16 MiB a 2048² page uncompressed, a third more with mips |
| 3D work | None |

**The essentials against the crowd's cost (WP8, WP10).** The owner's bar is "at the 10,000-sprite crowd's
cost or better". The crowd's cost is what the Crowd view records for the packed Crowd replay at 10,000 bodies
(WP5.4, WP5.5): one sprite draw, its upload bytes, its ordering time, the sprite pass's GPU time and the whole
frame, at its shaded pixels. WP5's records went when its evidence was cleared, so the bar is measured afresh
beside the work, in one run: a **plain arm**, the replay as WP5 drew it, and each arm under test, in takes
that alternate so every arm meets the same load.

| Arm | What it draws | What it costs by design |
|---|---|---|
| Plain | The 10,000 bodies as world rows, nothing dressed, no frame row of the game's | A tick's extraction, ordering and upload of the rows that changed. A picture between ticks uploads nothing |
| Dressed | The same, and every body's row takes a change in every picture: a turn, a mirror on each axis, a scale of 1.25 by 0.8, which keeps its area, and an alpha of 0.5 | One visit and one row upload for each changed row in each picture: at most what a tick uploads. The same GPU work, because the pixels shaded are the plain arm's |
| Drawn | The same bodies with no world row drawn, each given as a frame row at the pose the picture shows | One ordering of the frame rows and one upload of them in each picture. The same GPU work |

*What must be equal, and fails the work if it is not.* Every arm is one sprite draw in the same passes with
the same pipeline. It creates no GPU resource after its first pictures, drops no row and no change, and ends
at the digests `SIM-2D` retained. The packed row record is the size it was before this work, so the plain arm
uploads what it uploaded before.

*What is timed.* No picture of an arm under test should cost more than the crowd's own dearest picture, the
one that carries a new tick. So the median CPU time to prepare a picture of the arm is set against the plain
arm's median over pictures that carry a new tick, and the median GPU time of the sprite pass against the plain
arm's over all pictures. A ratio above 1.25 is flagged and investigated in the work package, which is decision
3's measure of a comparable regression. A ratio above 2 fails, because that is a collapse and not the load of
a shared machine, and so does a missing measurement. This follows
[the settings' rule for timing](../../../ORCHESTRATE.md#targets): nobody is paused for it, and the figures are
called taken under load.

WP10 measures the same three arms one level up, in a scene written on the SDK with 10,000 sprite entities,
because the SDK's own work in a picture is where a cost could hide: a frame function calls once for each
sprite it dresses or draws, and the play host builds the changes and the rows from what it was told. That
work has to stay in proportion to the calls made, with storage kept from picture to picture and nothing
allocated for a call once the scene is warm. Today a dressing is an entry in an ordered map keyed by entity,
which is right for tens of sprites and is the first thing to measure at 10,000.

| Work | Estimate |
|---|---|
| A dressed row | No bytes added to the row record. One row upload in a picture that changes it |
| 10,000 drawn sprites | About 640 KB uploaded in each picture, 77 MB a second at 120 Hz, against the crowd's 38 MB a second at 60 Hz ticks; one ordering of 10,000 rows a picture, about the 76 µs of an exact sort natively |
| The SDK's picture at 10,000 calls | Not measured. WP10 records it |

**Light (WP12, WP14).** Estimates, to be replaced by measurements:

| Work | Estimate |
|---|---|
| The light buffer | At half the built-in display's 3456×2234 on each axis, 1.9 million pixels: 15 MB as half-float. At the view's own extent, 62 MB |
| The light pass | One draw. It shades the pixels its lights cover at the buffer's scale, summed over the lights, so 256 small lamps cost less than four lights that each fill the view |
| The sprite pass in a lit scene | One more texture sample for each fragment it already shades, and one fill of the view for the background |
| A picture's lights | 256 small records gathered and written whole each picture, with storage kept from picture to picture |
| A scene that is not lit | Nothing: the same passes, pipelines, resources and bytes |

WP14 measures a lit scene beside the same scene not lit, in takes that alternate, at 1, 16 and 256 lights.
Light is work the plain scene does not do, so no ratio to the plain arm is a pass mark. What must hold: equal
digests and counts, no light dropped, one light pass and one sprite draw, and no GPU resource created after
the first pictures. What is flagged and investigated: a lit arm whose frame, CPU and GPU together, is longer
than the display's refresh interval, and a light pass that grows faster than the pixels its lights cover.
What fails: a missing measurement, or a lit arm whose median frame is longer than two refresh intervals of
the 120 Hz display, which is a collapse and not the load of a shared machine.

**Tripwires**, flagged in the record and investigated while building goes on; none is a pass condition:

- a frame whose CPU and GPU time together exceed the display's refresh interval at 10,000 rows on the Mac;
- cost that grows faster than rows times shaded pixels;
- a row about a quarter slower than the last comparable one;
- about 25% paired regression on the valley route with no 2D scene.

Whether motion is smooth on the built-in panel itself is not measured here. That needs an attended run, which
`PLATFORM-RUNTIME-MAC` owns for the 3D path; for 2D it is owed and the ledger says so.

## Risks

1. **A 2D change moves a 3D image or breaks a lifecycle rule.** The 3D kind is the default and must compile
   to the same passes and bytes. Fix a regression before continuing with 2D work.
2. **A mechanism needs a change to the shared runtime.** Reuse the frame host, presentation path and content
   loader. If the shared runtime cannot support the mechanism, record the gap in the log and end `BLOCKED`.
3. **The full-size target is the cost in Chrome.** Early sign: WP1's cost rows. The answer is under research.
4. **Overdraw of a packed crowd.** Early sign: WP2's and WP5's rows. The answer is under research.
5. **Jitter is larger than a band that still looks right, or chains leave overlapping rows visibly out of
   order.** Early sign: WP5.3's reversal and out-of-order figures and the inspected crowd. The band is set from the
   measured jitter; if no value serves, the order is redesigned here, starting from the repair under
   [research](#research-and-selection).
6. **Exact colour fails by a code on one target**, from the GPU's sRGB decode or a fast-math `pow`. Early sign:
   WP1.5. Stop and diagnose; do not widen the comparison silently.
7. **The lease is not the shape a sheet needs.** `CONTENT-LOOP` WP1 is unbuilt. Early sign: WP4's first reading.
8. **C2 can appear to pass** in crisp stills of an aligned card or in a scroll that washes away the checker.
   Compare the original one-texel patterns in motion and keep isolated marks legible.
9. **A convincing fake of C4:** frames captured at the tick rate. The proof reads positions at alphas between
   ticks.
10. **Linear-light blending surprises an artist.** The guide describes how soft edges blend over dark backgrounds.
11. **A convincing fake of C10:** dressing that replaces the row's pose on the CPU, so a dressed sprite steps
    at the tick rate, or a drawn mark placed at the committed pose, which trails a gliding body. Both proofs
    read pixels at pictures between ticks.
12. **Two authorities for a sprite's look.** A turn or an alpha written into the world from a frame function,
    a copy of the dressing kept in the renderer, or a renderer type in a game's code. WP9 asks a question on
    the code, and compares the world's digest with and without the frame functions.
13. **The SDK's picture is the cost, not the renderer's.** Early sign: WP10's dressed arm against its plain
    arm. The storage a dressing uses is the builder's to change.
14. **The names are not `GAME-SDK`'s yet.** Its reference lacks the proposed words until its planner adds
    them. If it names them differently before WP9 lands, WP9 uses its names; after, a rename is `GAME-SDK`'s.

15. **A convincing fake of C11:** a dark tint on sprites that leaves the background bright, a vignette
    fixed to the screen, or a light placed at the committed pose, which trails a gliding lamp. The proofs read
    the background and the gaps between sprites, move the view under a light that stands still, and read
    pictures between ticks.
16. **Lighting costs a game that has none.** A light term compiled into every scene's sprite shader, or a
    buffer every 2D host allocates. WP12 compares the pass list, the creation counts and the submitted bytes
    of a scene that is not lit with main's.
17. **The dither moves an authored colour.** Early sign: WP12.2's exact-code reading under white light. The
    amplitude stays inside the 0.46 of a code the half-float leaves.
18. **Light bands or shimmers at half scale**, on a cone's edge or as the view scrolls. Early sign: WP14's
    inspection in motion. The scene's `.sharp()` is the answer a game has, and the default scale is this
    design's to change.
19. **The dark is a grey filter.** Ambient light multiplied in display space, or applied to the interface.
    Early sign: WP14's whole-look question.

## Proof and builder handoff

- **Targets.** `mac-metal`, on both native recipes where an item says so. `chrome-webgpu` through
  `scripts/check_v1_browser.mjs` for the sprite scene and through this module's own script for the crowd view;
  both need a browser launch the Codex sandbox grants per run. `ios-sim` for function only, in WP5, through the
  existing iOS shell.
- **Scenes.** The **sprite scene** is a selection in `examples/v1-game`, off by default: a test card of static
  rows, and the game's 10,000 simulated entities as world rows. It reaches all three shells and their capture
  scripts, as the other modules' diagnostics do. The **crowd view** is a new package beside `SIM-2D`'s rule
  package, on `thrum-app`'s window and page.
- **Art.** Test cards are generated in code. The few sprites the scenes need are drawn by the builder, original
  and simple. Nothing is lifted from another game or from Broadsides.
- **Generation inventory.** WP3.12 lands first. Its one-frame sheet has a 12×12 atlas with gutters and one
  32-byte frame record. Keep the existing 64×48 Metal witness and 3D control. The device run observes live
  allocations, actual pipeline creation and submitted pass timings at the point this test guards.
  The checkpoint uses the focused inventory check. The scheduled `long-tests` run on main covers the merged
  work.
- **Exact sprite checks.** The aligned image, resize, tile and mip witnesses use expectations taken from
  the source texels and this design's rules. No sprite image is registered as an exact baseline. These tests
  are this module's under [rule 1 of exact baselines](../ARCHITECTURE.md#exact-baselines).
- **Mac window resize (WP3.6).** The unattended check records AppKit points, scale and backing extent for the
  three requested window sizes and the resize transition. When the surface supplies drawables, join each
  window's presented submission and the first presented submission after resize to the engine-captured pixels
  by submission ID. Check extents, one-to-one present and the aligned card. A run with observed surface
  occlusion and no drawable for a required sample can report geometry only for that sample.
  A timeout, renderer error or missing geometry is a check
  failure. Console state is recorded as metadata. The reviewer needs a complete presented-window record covering
  the landed path, from a run with a drawable. Use a retained record if it covers that path. For a new run,
  preflight for a visible window before taking the GPU lock. This uses the engine tap and the shell's presentation
  record, with no desktop capture or panel claim. Density 1 is exercised in the extent and Chrome proofs.
- **The float mode (WP6).** In `crates/thrum-render/src`, read `synthetic/display/edr.rs`,
  `runtime/presentation.rs`, `runtime/submitted_capture.rs` and `runtime/extent.rs` first. The 3D host's EDR present, its late copy of the
  drawable and its change of display mode are the route to reuse, and each stops at a 3D host today. Build no
  second present path and no second tap. In a GPU test a float texture given to the frame host as its surface
  stands for the EDR drawable, as `APPLE-PRESENTATION`'s capture tests do it, and the V1 game's and the Crowd
  view's proofs force the display record as that module's arms do, so nothing needs the panel awake. New tests
  go in the sprite and 2D scene test binaries that exist. No item of `APPLE-PRESENTATION` or `T2-CAPTURE`
  changes, and a 3D host compiles the same passes and draws the same bytes in both modes.
  - *The stored ceiling.* `write_headroom` in `synthetic/display/edr.rs` already writes it beside H. Clip with
    it, and compute no second one.
  - *The declaration.* It is `Game::supports_edr` in `crates/thrum-app/src/game.rs`, which the shell reads in
    `app.rs` before it attaches the display record. Its documentation speaks of a 3D scene only: reword that
    sentence, and change nothing the shell does. The Crowd view overrides it in `examples/crowd-2d-view`, and
    the V1 game's window setup stops excluding its sprite selection. The 2D creator guide is
    `docs/SPRITE-SCENES.md`.
  - *The observer.* `crates/thrum-app/src/app/qualification.rs` asks the frame host for the 8-bit stage at
    start and in its restart after a replaced surface or device, and its writer takes 8-bit frames. It stays as
    it is: the frame host serves the request. The window entry points that take a display override and an
    observer are public in `thrum-app`, and the V1 game already reads both from its launch settings.
  - *The 8-bit stage.* `enable_submitted_capture_at` in `runtime/submitted_capture.rs` replaces the host's frame
    targets when a capture names a stage they lack, and refuses that change while frames are pending.
    `disable_submitted_capture` clears the taps and leaves those targets in place, so a float-mode host that
    reused it unchanged would keep the display image and the 8-bit transfer for the rest of the session.
    Mechanism 7 says [what a disable does](#an-8-bit-capture-of-a-float-mode-host) on a float-mode 2D host,
    and the observer's restart, a disable and an enable in one call, must still be accepted with frames in
    flight. Reuse the 8-bit mode's transfer pass and its point of capture for the stage. Convert nothing from
    the float target, because `GAME-UI:WP1` draws its interface between that transfer and that read.
- **The essentials in the renderer (WP8).** The change's handling is `crates/thrum-render/src/sprite/pass/picture.rs`
  and its fields are in `sprite.rs`. `flip_x` there shows how a mirror becomes a sign. The fixture to grow is
  the one `appearance_on_retained_world_row` uses in the `sprite_rows` tests, and the cooked Metal fixture has
  named frames with pivots. The three arms are launches of the Crowd view, off by default.
- **Records (WP8 to WP10).** A check that closes with `Record:` runs a script kept in the work package's
  evidence folder, as [the settings](../../../ORCHESTRATE.md#what-is-proved-and-how-hard) ask, so nothing is
  tracked for a run that happens once. It may call the takes and the validation `scripts/render2d.py` already
  has for `crowd-costs`, and it writes the game it needs into scratch space.
- **The essentials in the SDK (WP9).** The looks are `crates/thrum/src/frame/look.rs`. The play host builds a
  picture's changes and frame rows in `crates/thrum/src/game/play/hosted.rs`, and its Metal test of a dressed
  sprite is `hosted/appearance_tests.rs`. The test screen is `crates/thrum/src/game/screen.rs`. Every public
  item there carries a doc comment with an example that compiles and passes when run, and the new words do
  too. `GAME-SDK`'s builders work in the same crate: integrate on what has landed and keep their tests
  passing, as [ruling 4](../ARCHITECTURE.md#seam-rulings-for-render-2d) says.
- **Documentation examples (WP11).** `./dev check` runs no documentation example: it compiles the guides'
  Rust blocks and runs the changed packages' fast tests. `workspace-tests` on main runs them every four hours,
  with `cargo test --workspace --doc`, which stops at the first package that fails. So a work package that
  writes or changes a doc example in `crates/thrum` runs that package's doc tests itself before it merges. A
  component that no rule or frame function names and the game did not register is refused at its first spawn
  with T0301. That rule is `GAME-SDK`'s, and an example follows it. The record of the guide's example is a
  script in the work package's evidence that runs the block as the guide prints it, in scratch space.
- **The sweep scene (WP10).** One top-down scene of a kit game written on `thrum`'s public API alone: a figure
  walks among a crowd, swings a sweep toward its heading about once a second from one picture turned to that
  heading and fading over its life, bodies the sweep reaches are removed with a burst of motes drawn with no
  entity, a ring is drawn under the figure and a mark over it, and the figure squashes as it steps. A setting
  gives it 10,000 sprite entities and the three arms of [the cost account](#cost-account). Whether an
  existing kit game gains the scene or a new one is registered in `.config/architecture.toml` is the
  builder's. `examples/crowd-sdk` keeps its rules as they are, because its retained digests are `SIM-2D`'s
  conformance. The art is the builder's own and simple.
- **The fresh reader (WP10).** The lead commissions a new session, never the builder or the reviewer, with
  this task and nothing else: "In an empty folder, with the installed `thrum` tool and the SDK guides under
  `docs/sdk` and no other file of the engine, make a 2D game with `thrum new` and add, from the guides alone:
  one sweep picture shown at each of eight headings, fading from opaque to see-through over half a second; a
  figure that is drawn wider and shorter about its feet for the picture after it stops; a picture mirrored
  top to bottom; twelve motes that burst from the place a body was removed, drift apart and fade, with no
  entity for any of them; and a ring drawn under the player and a mark drawn over it, both following the
  player. Add a headless test that checks each through the test screen, run `thrum check`, and take a
  `thrum shot`. Report every place the guides left you guessing." The builder keeps the session's transcript,
  its file-access log and the game as evidence.
- **Light in the renderer (WP12).** The pass is `crates/thrum-render/src/sprite/pass.rs` with
  `pass.wgsl`, the 2D graph is `sprite/graph.rs`, and `sprite/hook.rs` shows how a second entry point left
  the built-in shader and its pipeline byte for byte as they were: a lit scene is a variant in the same way.
  The picture callback of WP7 is where a source gives a picture's frame rows and changes, and where it gives
  the ambient colour and the lights. Data shared with WGSL follows the adopted shape, a `Pod` struct with a
  naga test of its layout. The 8-bit transfer is the display-referred transfer of mechanism 7. New device
  tests go in the sprite test binaries that exist, on the smallest scene that shows the behaviour, and what
  a CPU can decide (which lights are in view, the count, the packing) is tested with no device. No registered
  exact baseline moves, because no scene that exists is lit.
- **Light in the SDK (WP13).** Looks are `crates/thrum/src/frame/look.rs`, the scene's description is
  `crates/thrum/src/scene.rs`, the play host builds a picture in `crates/thrum/src/game/play/hosted.rs` and
  the test screen is `crates/thrum/src/game/screen.rs`. `Screen<Camera2d>` is the built example of a value
  the scene's description sets and a frame function then changes, which `Screen<Lighting2d>` follows. The chapter is a new page of the book, listed in `docs/sdk/README.md`, and the docs guard
  (`scripts/test_sdk_guides.py`) holds it to the built crate. Every new public item carries a doc comment
  with an example that passes when run. `GAME-SDK`'s builders work in the same crate: integrate on what has
  landed and keep their tests passing, as [ruling 5](../ARCHITECTURE.md#seam-rulings-for-render-2d) says.
- **The lit scene (WP14).** One side-on scene of a kit game written on `thrum`'s public API alone, in the
  engine's own repository and never in the story game's: a night street of tiles under a dark sky, lamps on
  posts that a rule lights as a figure carrying an ember reaches them, each lit lamp with a halo that is an
  unlit glow, a cone that sweeps like a lighthouse beam, a flicker on the ember from a frame function, and a
  strike of lightning that raises the ambient light for a few pictures and draws one light with no entity. A
  setting gives it 1, 16 or 256 lights and the arm that is not lit, for the cost record. Whether an existing
  kit game gains the scene or a new one is registered in `.config/architecture.toml` is the builder's. The
  art is the builder's own and simple.
- **The fresh reader (WP14).** The lead commissions a new session, never the builder or the reviewer, with
  this task and nothing else: "In an empty folder, with the installed `thrum` tool and the SDK guides under
  `docs/sdk` and no other file of the engine, make a 2D game with `thrum new --template platformer` and make
  its level a dark night, from the guides alone: the whole picture dark, the sky included; three lamps that
  each light the ground round them and come on one at a time as the player touches them; a small light the
  player carries, which flickers; a halo on each lit lamp that stays bright in the dark; and one flash of
  lightning that lights the whole level for a moment. Add a headless test that checks each through the test
  screen, run `thrum check`, and take a `thrum shot` with one lamp lit. Report every place the guides left
  you guessing." The builder keeps the session's transcript, its file-access log and the game as evidence.
- **Shader values (WP15).** The hook's composition and its naga check are `sprite/hook.rs`. The catalog the
  tool writes is `tools/thrum-cli/src/catalog.rs`, the shader's reload is the dev link's `reload_shader`,
  and the effects chapter (`docs/sdk/effects.md`) teaches the shader today.
- **Shapes and particle effects (WP16 and WP17).** `Draw2d` is in `crates/thrum/src/frame/look.rs`, where
  `burst` draws its one mark today and `Shape2d` is the look whose frames a drawn shape reuses. The effect's
  file is cooked by the SDK's cook and named by the catalog (`tools/thrum-cli/src/catalog.rs`), and the
  effects chapter (`docs/sdk/effects.md`) teaches a burst. Both work packages are built in `GAME-SDK`'s crate
  under [ruling 7](../ARCHITECTURE.md#seam-rulings-for-render-2d); `thrum-render` should need no change, and
  if one is needed it is this module's own. WP17's effects scene is one scene of a kit game written on
  `thrum`'s public API: rain over the whole view whose slant a frame function changes, a burst of sparks on
  a hit, and a stream on a thing that crosses the view at 60 units a second.
- **Capture.** Inspected items use T2 engine capture and name their mode. Motion is judged from `realtime`
  captures at 1920×1080 as consecutive frames at 1x; the display's full 3456×2234 is captured as `fixed` stills
  and timed in the cost records, because twenty seconds of it would not fit capture's output bound.
- **Camera proof and diagnostics.** WP3.2 and WP3.7 step the camera over retained rows and test that the
  submitted pixels follow it. Scene-linear texel sums and phase contrast can help diagnose a capture.
  The old Metal and Chrome coverage-error limits belong to the box-filter run and are retired as checks.
- **Filter cost.** Use the existing profile record for the WP3.1 comparison of sprite-pass timings before
  and after the change at 1920×1080 on Metal and Chrome for the 1.5× scroll. Include recipe, device, shaded
  pixels, overdraw and load. The timings are tripwires. WP5 measures the packed crowd.
- **Cost records.** WP5.4 and WP5.5 launch the crowd view with `SIM-2D`'s packed Crowd trace at 2,000, 5,000 and
  10,000 bodies. In each timed take and size, match retained digests at ticks 120 and 240, and link timing and
  overdraw samples in that interval to the submissions and tick publications of that same replay. Record build,
  revision, backing extent and machine load. Keep the trace's packing and the view's sprite size when
  investigating a tripwire. Record the observed cost and finding, then continue the build. The V1 sprite field
  keeps its WP2 cost command.
- **Exact baselines.** This module edits `crates/`, `examples/v1-game/` and `scripts/`, which are covered paths,
  and moves no retained image. Each work package uses the shared main-branch verifier. Diagnose a failed
  source-texel comparison against its original expectation. If another module owns a failing test, baseline
  or witness that requires a change, retain it and log the proposed fix before ending `BLOCKED`.
  [Project proof rules](../../../ORCHESTRATE.md#targets)
- **GPU.** Every GPU check holds the `gpu` lock. Scratch goes in `tmp/render-2d-<work-package>/`; selected evidence
  in `.orchestrate/evidence/RENDER-2D/`.
- **Creator guide and maturity.** WP5 updates [the creator guide](../../design/ENGINE-EXPERIENCE.md) and adds
  2D rows to [the maturity ledger](../../design/maturity.json) for implementation, correctness, visuals and
  device results.

## Open questions

| Question | Settled by |
|---|---|
| What do the full-size target and the two output passes cost on the Mac and in Chrome? | WP1 records it |
| Is the widened filter sharp enough with no visible contrast pulse? | WP3.8–WP3.10 inspect the submitted images |
| How much does `SIM-2D`'s crowd jitter, what band hides it, and how far out of order do chains leave overlapping rows? | WP5.3 measures all three and sets the band |
| Does a packed crowd of 10,000 fit the refresh interval at the display's full size? | WP5 records it; a miss is a finding, not a stop |
| What does it cost to dress every sprite of 10,000 in every picture, and to draw 10,000 sprites with no entity, in the renderer and through the SDK? | WP8 and WP10 record it beside the plain crowd |
| Do the proposed words read naturally to someone who has only the guides? | WP10's fresh reader |
| What does a lit scene cost beside the same scene not lit, at 1, 16 and 256 lights, on the Mac and in Chrome? | WP14 records it |
| Is light at half the view's extent soft enough to pass and sharp enough on a cone's edge? | WP14's inspection; the default scale is this design's to change |
| Do the light calls read naturally to someone who has only the guides? | WP14's fresh reader |
