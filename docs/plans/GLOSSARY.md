# Thrum glossary

The shared domain language across Thrum's vision, plans, SDK, and code. Subsystem-internal jargon belongs in its
owning module's `DESIGN.md`, not here.

## Planning and delivery

### Goal
The long-term aim Thrum is working toward, set in [VISION.md](VISION.md).

### Vision and scope document
The owner's page setting Thrum's goal, ambitions, and fixed boundaries ([VISION.md](VISION.md)).

### Milestone
A user-visible point on the way to the goal. The next ones are the items of [the roadmap](ROADMAP.md).

### Roadmap item
One outcome with one proof on [the roadmap](ROADMAP.md), which is where all work comes from.

### Work package
A slice of a module in the queue that closed on 23 December 2026, written `WP7` or `MODULE:WP7` (item `WP7.3`). Designs,
the maturity ledger and Git history still name them.

### Task
What one agent session is asked to do (build a work package, plan a change, or review a result).

### First release
What Thrum ships publicly first: River Bend, two teaching demos, and the working-loop film ([River Bend](NORTH-STAR.md)).

## Game SDK and authoring

### Game SDK
The public Rust interface a game is written against: the `thrum` crate, CLI tool, guides, and templates. A game
depends on it and on no other engine crate.

### Tool
The `thrum` CLI (`thrum-cli`) used to create, run, reload, inspect, check, export, and host a game without an engine
checkout (`cargo play` is its in-repo alias).

### Scene
One self-contained part of an SDK game (a level, menu, or match) with its own setup, rules, and look. Say
"render scene" when referring to the renderer's internal 2D/3D scene representation.

### Phase
One stage of a scene (countdown, wave, intermission) with its own rules and enter/exit functions; one phase runs at a
time.

### Rule
A function that advances committed world state by one tick (`src/rules.rs`, checked against the deterministic rules
profile). Rules are the only code that mutates world state.

### Frame function
A read-only function that runs once per drawn frame to set per-screen presentation (camera, UI, effects, look
dressing). It cannot mutate the world.

### Control function
A per-player step that turns what a player does into what their character does. In a crowd's match the engine can run it
ahead of the host by itself.

### Playing ahead
A guest's machine steps the whole world past the last tick the host confirmed, on its player's own input and a guess at
the others', and mends it when the host's word differs. A world too dear for that runs only the player's control function
ahead.

### Game's tick
The count of ticks a game's rules have lived through (`Tick`), which pauses during a game pause — distinct from the
engine's committed tick, which keeps counting for digests and recordings.

### Action
A named player intent (such as move or dash) in an action map, bound to keys, pointer, touch, or controller (`Pad`).
Rules read actions, never raw keys.

### Input context
A per-screen name selecting which action maps currently receive input (e.g., play vs. menu), unreadable by rules.

### Command
A one-shot ordered player message (such as a menu choice) delivered at most once in order to rules.

### Setting
A named value the maker tunes on the panel (slider, toggle, choice, text, readout). Shared settings are world state
changed via commands; local settings belong to one screen. A finished game carries no panel for them.

### Option
A named value the player chooses, declared as a setting is and registered with `Game::options` or
`Game::local_options`. It is kept on the player's machine and offered in the options menu.

### Look
A renderable component on an entity: sprite, shape, model, or light.

### Placement
A static 3D model placed directly in a scene without an entity (such as terrain or buildings).

### Soil
What ground is made of and where on a **terrain** it lies: grass, rock, a folder of pictures, one colour. A later soil lies
over earlier ones.

### Terrain
Ground with one height at each point, from a function or rows of heights, and the soils that lie on it.

### Prefab
A named, reusable Rust blueprint of components, defaults, children, and variants spawned by a game.

### Content
Immutable typed game records loaded from files by stable ID (waves, levels, tables), read by rules — distinct from
visual/audio **assets** consumed only by presentation.

### Pause
Shared world state halting game timers and rules while ticks continue committing — distinct from a local menu.

### Profile
Per-player local persistent save data (best score, unlocks) stored on that player's machine alongside any host match
save.

### Dev link
The `dev`-feature connection between a running game and `thrum` powering the **tools page**, MCP server, **committed
reads**, **dev edits**, and live reload. Absent from shipped games.

### Export
A distributable output built by `thrum export`: Mac app, static web folder, Xcode project, or Linux match host.

### Match service
The standalone allocator that starts a match host on demand and exchanges an **invite code** (or **invite link**) for
a match ticket, carrying no gameplay traffic.

## Simulation, physics, and AI

### Fixed collision
Immovable level geometry (solid mesh triangles, terrain heights, boxes) queried by rays, sweeps, and character moves.

### Level file
One glTF file, `<name>.level.glb`, that holds a whole place: its models, lamps, cameras and marks, and the objects that
rules spawn as prefabs. Not a model, which is one thing.

### Mark
A named place in a level, put there by a rule or by an empty of a level file, which rules ask for by its name.

### Kinematic move
A single slide-and-step character movement call (`move_shape`) through fixed collision that reports contacts without
applying dynamic impulses.

### Solid entity
An entity whose collider dynamically participates in fixed collision while standing (e.g., a door, wall, or tree).

### Rigid body
A dynamic, kinematic, or static 3D/2D body solved deterministically by the physics step.

### Compound shape
A rigid body's collision shape built from multiple primitives (spheres, capsules, boxes, convex hulls).

### Contact manifold
The small set of shared contact points (up to two in 2D, up to four in 3D) resolved between two touching bodies.

### Contact event
A deterministic event emitted to rules when bodies begin, sustain, or end contact during the physics step.

### Joint
What holds a rigid body to another or to the world: a hinge, a slide, a ball, a weld or a tether, with optional stops,
spring, motor and a load that breaks it.

### Sleeping island
A connected group of dynamic rigid bodies that settles to rest together and wakes atomically on disturbance.

### Non-player character (NPC)
An entity whose intent game rules drive (animal, enemy, townsperson). Never call an NPC an "agent" — in Thrum,
"agent" always means an AI coding agent.

### Driven character
An entity holding an action map driven by rules through the same control function players use (e.g., an AI racer),
occupying no player seat.

### Input trace
The causal record of what became of a player's input at a committed tick (admission, prediction, correction).

## Rendering, lighting, and world

### Shader hook
An optional game-authored WGSL function customising surface shading or effects within an engine-owned pass contract.

### Quality setting
One named toggle or level controlling a costly rendering feature (e.g., water reflections, cloud steps).

### Quality preset
A named tier (`Low`, `Medium`, `High`, `Ultra`) setting all of a module's quality settings together.

### Day clock
World-state time of day with a configurable rate driving physical sky, Sun, and lighting.

### Cast width
Diameter of the largest sphere that a mesh fills or holds (scaled per instance), used to omit thin casters from coarse
Sun shadow cascades. A cup holds one far wider than its wall, and casts by it. A curved mesh that is not watertight takes
the largest ball its triangles nearly close around, or the middle side of its bounding box when they enclose nothing that
closely.

### Profile choice
The ordered texture/volume compression profiles a device generation's loader can sample (`thrum_asset::ProfileChoice`).

### Profile notice
Notification from the browser shell to a hosted game when a replacement WebGPU device publishes new compression
capabilities (`thrum_app::web::DeviceProfiles`).

### Canopy drip
Rainwater intercepted by shelter (tree canopy or eaves) and released as delayed falling drops.

### Overland runoff
Surface rainwater exceeding local infiltration and micro-relief capacity that routes downhill into hollows and puddles.

### Moving receiver
A moving rigid body or vessel (such as a boat deck) carrying its own local wetness slice and rain splash response.

### Wet footfall
A bounded world- or moving-receiver-anchored wetness mark left by a walker's sole that evolves as surfaces wet and dry.

### Bake job / bake product
An offline, low-priority lighting precomputation (`Bake job`) publishing directional lightmaps or irradiance probes
(`Bake product`) bound to a lighting revision; interactive editing and play never wait for it.

## Audio

### Mix
The single engine audio mixer summing all active **voices** into stereo frames, pulled by a **sound output** (Mac/iOS
Audio Unit, Chrome AudioWorklet) or a test buffer.

### Emitter
A looping sound source (placed or ambient) that holds an active voice when within radius and priority, or advances
silently in phase as a **virtual voice** when crowded out.

### Listener
The position and orientation from which the mix hears spatialised sounds (normally the active camera).

### Stand-in (sound)
A sound computed from a few numbers in a `.standin.ron` file, until a recording of its name takes its place.

### Coming through
The share of a sound that a listener can tell from everything else that sounds with it, estimated by `thrum-hearing`
pitch by pitch and ear by ear. What takes the most of the rest **hides** it.

### Layer (music)
One of up to four length-matched recordings in a music track played in lockstep with independent gain.

## Creative iteration, capture, and release

### Take
A retained record of one turn of play: build, rules, content, settings, start state, seed, inputs, events, and capture
references.

### Marker
A short plain-text reference to a specific moment (and optional screen point) in a take, pasted into any agent chat
and resolved directly by `thrum`.

### Sent play
One small file with a take's recording up to a marked tick, for another copy of the same game to open.

### Variant
A named set of source edits, or of settings, paired with the takes or plays recorded under it for side-by-side comparison.

### Scenario
A function in a game that says who plays, when a play is over and which numbers to read, for `thrum playtest`.

### Search
What `thrum playtest --explore` does: a player that needs no scenario tries the declared actions, goes back to every place
it reached and says what is wrong.

### Word
One countable thing a game says of itself, such as `phase` or `Run.coins`, by which a search tells how far a play is.

### Trial
One play of a scenario with no window, settled by the rules, a seed and the settings.

### Sampled still
A paused committed-tick frame (`older_tick == newer_tick`) retained from a take for exact visual comparison.

### Fixed playback
A take's deterministic one-frame-per-tick motion sequence (`fixed` mode).

### Realtime capture
A take's elapsed-time motion sequence (`realtime` mode) recorded from actual host frame pacing.

### Camera descriptor
Comparable camera view parameters stored on a take's frame record so paired views stay matched.

### Paired comparison
Aligning two takes at the same turn tick offset to compare rules, visuals, or outcomes side by side.

### Held pair
Two settled captures of an identical held camera/Sun view differing in exactly one setting.

### Paired timing
Timing two scene versions by alternating them frame by frame (or run by run) under the same device conditions.

### Release page
The visitor-facing web page for a published scene: immediate opening picture, download progress, quality selector, and
fallback handling.

### Release folder
A self-contained static directory holding a scene's built assets, licences, and release page ready for hosting.

### Start file
A file inside a release folder required before the scene can draw its first frame.

### Teaching demo
A small interactive web/native scene demonstrating one focused engine phenomenon with a few clear controls.

### Fallback film
A short silent video shown by a release page on browsers that cannot run WebGPU.

### Working-loop film
The short film showing the AI-native creative loop: a designer marks a moment of play and an agent reproduces and
improves the exact frame.
