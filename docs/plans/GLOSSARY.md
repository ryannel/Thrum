# Thrum glossary

The agreed terms for planning and building Thrum.

### Goal

The one long-term aim Thrum is working toward, set in the vision and scope document.

- **Source** — orchestrate glossary.

### Vision and scope document

The document that sets Thrum's goal, what the current release covers, how it will be judged and the decisions
that guide the work. It lives in [VISION.md](VISION.md).

- **Source** — orchestrate glossary.

### Milestone

A significant point on the way to the goal that the user cares about. Thrum's [milestones](VISION.md#the-milestones)
include G0, G2S, G3a through G7 and the V1 exit. A milestone is reached when the work it depends on is complete.

- **Source** — orchestrate glossary.

### Work package

A piece of a module that one builder can finish in one session. Its done-when items specify what must be true
and how to prove it. Use the full phrase. Write the work package ID as `WP7` or qualify it by module,
as in `CLOUDS:WP7`. The third item in that work package is `WP7.3`.

- **Source** — orchestrate glossary.

### Task

What one agent session is asked to do. A builder's task names the work package to build. Planning and review
sessions also receive tasks.

- **Source** — orchestrate glossary.

### Game SDK

The public interface a game is written against: the crate `thrum`, its commands, guides and templates. A game
depends on it and on no other engine crate. Planned by the [GAME-SDK](GAME-SDK/DESIGN.md) and
[GAME-SDK-3D](GAME-SDK-3D/DESIGN.md) modules.

- **Source** — the owner's request of 25 November 2026; the field's term (software development kit).

Proposed: the planner chose the name and the crate's name, `thrum`.

### Scene

In a game written on the game SDK, one part of the game with its own setup, rules and look, such as a level, a
menu or a match. One scene runs at a time. A scene is a Rust type whose fields are what it is entered with, and a
function that describes it. Inside the engine, "scene" also names what the renderer draws (the 2D and 3D scene
kinds); say "render scene" for that when the two could be confused.

- **Source** — the field's term (Godot, Unity).

Proposed: the planner chose this meaning for game code.

### Rule

A function that moves a game's world on by one tick. Rules are the only code that changes the world. A scene's
rules run in the order the scene function writes them, and what one rule did is what the next one sees. Other
engines call it a system. A game's rules module (`src/rules.rs`) holds its rules and is checked against the
deterministic rules profile.

- **Source** — Thrum's own use since `SIM-2D` (rule package, rule set).

Proposed: the planner chose "rule" over "system" and "behaviour" for game code.

### Frame function

A function that runs once for each picture drawn. It reads the world as shown and sets what only this screen
shows: the camera, the interface, effects, how a look is dressed. It cannot change the world.

- **Source** — coined for the game SDK; other engines split the same way (Godot's `_process`, Unity's `Update`).

Proposed: the planner chose the name.

### Action

A named thing a player can do, such as move or dash: a field of an action map, bound to keys, the pointer,
touch and the pad. Rules read actions for each player and never read a key. A local action is one only the player's own
screen reads, such as pause.

- **Source** — the field's term (Godot's input map, Unreal's input actions).

Proposed: the planner chose it for the game SDK.

### Pad

A game controller: two sticks, a D-pad, face buttons named by position (south, east, west, north), shoulders,
triggers, start and select. An action binds a pad control as `Pad::SOUTH` or `Pad::LEFT_STICK`. A trigger is both
an axis by its travel and a button held past half travel.

- **Source** — the W3C Gamepad API's standard mapping, and SDL's position-named buttons.

Proposed: the builder chose the name for WP15.

### Binding

The key, pointer, touch or pad source an action field reads. A player may remap a binding, which replaces the
field's bindings from the same device and is kept on that machine with the player's look sensitivity and inversion.

- **Source** — the common input-map term (Godot, Unity's Input System).

Proposed: the builder chose the name for WP15.

### Prompt

A glyph in the interface that shows how to do an action on the device the player last used: a key's name, or the
pad button's face glyph.

- **Source** — the common term for controller button prompts in shipped games.

Proposed: the builder chose the name for WP15.

### Command

A message a player sends once, such as a menu choice. A command that is admitted reaches the rules once, after
the same player's earlier commands, and none reaches them twice. One on its way when a link drops may be lost.
In a match it is the session's ordered command. It is not a deferred spawn, which other engines call a
command.

- **Source** — `SESSION`'s term.

Proposed: the planner carried it into the game SDK.

### Look

A component the engine draws: a sprite, a shape, a model, a light.

- **Source** — coined for the game SDK.

Proposed: the planner chose the name.

### Mix

The one place in the engine where every sounding voice is summed into the stereo frames that are heard. It is
pulled, by a sound output or by a test, and never runs by itself. The game SDK's `Mix` setting holds the three
volumes a player sets, and is not this. Planned by the [AUDIO](AUDIO/DESIGN.md) module.

- **Source** — the field's term (the mix, a mixer).

Proposed: the planner chose it for the engine, as the module list already wrote it.

### Voice

One sounding instance of a sound in the mix. Playing a sound twice makes two voices.

- **Source** — the field's term.

Proposed: the planner chose it for AUDIO.

### Emitter

A looping sound that a thing makes, with a place or none, a volume and a pitch. It lasts until it is ended.
Only some emitters hold a voice at a time: the loudest of those inside their radius or with no place, and a
held one keeps its voice while it is silent. The game SDK's `Sound` look becomes one.

- **Source** — the field's term (Unreal, FMOD).

Proposed: the planner chose it for AUDIO.

### Virtual voice

An emitter in the crowded mix that holds no voice slot — because it is outside its radius or outranked in a full
share — and runs no per-frame work in the pull, while its loop phase advances by elapsed mix frames and pitch so it
returns in phase when it wins a voice. Defined in [AUDIO](AUDIO/DESIGN.md#a-crowd-wp10).

- **Source** — the field's term (FMOD, Wwise, Unreal Audio).

Proposed: the planner chose the field's term for AUDIO WP10.

### Listener

The position and facing that a mix hears placed sounds from, normally the screen's camera. A mix has one.

- **Source** — the field's term (Unity, Web Audio).

Proposed: the planner chose it for AUDIO.

### Layer (music)

One named recording in a music track. All layers share a playback position and loop point. A layer
has its own gain and stays in step while muted.

- **Source** — [AUDIO’s layered music design](AUDIO/DESIGN.md#13-music-in-layers).

Proposed: used for AUDIO's music track recordings.

### Sound output

What connects a mix to one device and pulls frames from it: an audio unit on the Mac and iOS, an audio worklet
in Chrome. A mix with no sound output is pulled into a buffer by a test.

- **Source** — coined for AUDIO; the field says "audio backend" or "audio device".

Proposed: the planner chose the name.

### Output epoch

One stretch of a sound output pulling. The count goes up each time pulling stops: a suspend, a hidden tab, an
interruption, a lost device. A sound that happens is heard only in the epoch its play was called in.

- **Source** — [C11](../design/CONTRACTS.md#c11-input-audio-and-ui-lifecycle--p1a1u1-with-f1)'s "audio-device epoch".

Proposed: the planner chose it for AUDIO.

### Outcome

What became of one play of a sound: its play number, its event identity, its tick, its output epoch and its
fate, which is started or the one cause it never started. A game reads outcomes from the mix's handle and
matches each to its play by the play number.

- **Source** — coined for AUDIO, for C11's "rendered-or-expired" bookkeeping.

Proposed: the planner chose the name.

### Play number

The count the mix's handle gives one call to play a sound: 1 for its first play and one more for each after,
never used twice. The call returns it, and the play's outcome carries it. It names the call, where C11's
event identity names the event, which may make several plays.

- **Source** — coined for AUDIO.

Proposed: the planner chose the name.

### Output tap

A copy of the frames a silenced sound output wrote into its device's own buffers, taken before they are
zeroed. A check reads it to prove what the device was handed without making a sound. It is not T2's engine
capture, which reads pictures.

- **Source** — the field's term (an audio tap).

Proposed: the planner chose it for AUDIO.

### Placement

In a 3D game written on the game SDK, a model a scene stands somewhere once, with no entity, such as a valley or
a building. It has no gameplay identity and nothing moves it. It has the same model and material an entity's
look has, so giving the model to an entity is how it comes to move.

- **Source** — the field's term (static mesh in Unreal, static body in Godot), in plain words.

Proposed: the planner chose the name, in place of "scenery".

### Fixed collision

What a level is made of that stops things and never moves: the triangles of its solid models, its terrain's
heights and its boxes. It is not made of entities. Rules ask it what a ray meets, where a moving shape is
stopped and how high the ground is. Other engines call it static collision. Defined in
[SIM-3D's design](SIM-3D/DESIGN.md#5-fixed-collision); the game SDK's `Level2d` and `Level3d` are a game's way
to it.

- **Source** — the game SDK's design; the field's term is static collider or static geometry.

Proposed: the planner chose "fixed" over "static", which in Rust means something else.

### Contact tolerance

The small distance within which two shapes count as touching. The engine's numbers cannot hold most places of
exact contact, so a moving shape stopped at a thing stands within the tolerance of it, and a contact that close
has no depth. It is one stated value of a rule set, the same on every device. Defined for 3D in
[SIM-3D's design](SIM-3D/DESIGN.md#2-shapes-and-the-pair-tests) and for a game in
[the game SDK's](GAME-SDK/DESIGN.md#7-space-and-the-level).

- **Source** — SIM-3D's design; the field's terms are contact tolerance and linear slop (Box2D).

Proposed: the planner carried SIM-3D's name into the game SDK.

### Kinematic move

One call that moves a character's shape through the level by a motion, slides it along what it meets, climbs a
step, keeps it to the ground downhill and reports every contact. The move alone applies no impulses.
Interaction with a dynamic body belongs to the [physics step](VISION.md#first-class-3d-physics).
Defined in [SIM-3D's design](SIM-3D/DESIGN.md#6-the-kinematic-move); in
game code it is `move_shape`.

- **Source** — the field's term (kinematic character controller; move and slide in Godot).

Proposed: the planner chose the name.

### Path box

The box around every place a collider's shape stood along its path in one tick, widened by the contact
tolerance and cut back to the query domain. The game SDK indexes one for each collider that moved, so a sweep
finds two things that crossed where neither began nor ended. Defined in
[SIM-3D's design](SIM-3D/DESIGN.md#4-the-collider-index).

- **Source** — SIM-3D's design; the field's term is a swept bounding box (swept AABB).

Proposed: the planner chose the name.

### Setting

A named value a game shows on the tuning panel, in the Mac window and on the Chrome page: a slider, a toggle, a
text or a readout. `CREATOR` calls the same thing a typed control. A shared setting is part of the world, read
by rules and changed by a command; a local setting belongs to one player's screen and no rule reads it.

- **Source** — the field's term.

Proposed: the planner chose "setting" for game code, and keeps "action" for what a player does.

### Control function

A function that is one player's character's whole movement step. A scene names it on the line that gives each
player a character, and it runs there in the scene's written order, once for each player's character, with that
player's input. In a match the engine runs it ahead for the local player when everything it reads can be
predicted, so their character answers before the host confirms the input. `SESSION` calls what it is handed to
a predicted controller.

- **Source** — coined for the game SDK; the field's term for the technique is client-side prediction.

Proposed: the planner chose the name, in place of "per-player rule".

### Phase

In a game written on the game SDK, one stage of a scene, with its own rules and its own enter and exit
functions, such as a countdown, a wave or an intermission. A scene is in one phase at a time.

- **Source** — the field's term (a state, in Bevy and in state machines), in plain words.

Proposed: the planner chose "phase" over "state", which here means everything the world holds.

### Prefab

A named, reusable thing a game spawns: its components with their defaults, its children and its variants.
Written in Rust, with no editor.

- **Source** — the field's term (Unity).

Proposed: the planner chose it for the game SDK.

### Content

Typed records a game's rules read and cannot change, such as waves, levels and enemies' numbers. Each is loaded
from a file and named by a stable ID. Assets are what a screen shows and plays, sounds and music among them;
content is what the rules read.

- **Source** — the field's term (data tables in Unreal, resources in Godot).

Proposed: the planner chose the name and the split from assets.

### Offer

A question a game's rules put to one player or to all of them, answered once, such as a choice of upgrade or a
vote. It is world state, so it survives a lost connection.

- **Source** — coined for the game SDK.

Proposed: the planner chose the name.

### Input context

In a game written on the game SDK, a name for which action maps a player's keys, pointer and touches drive at
the moment, such as play or a shop. One key can then do one thing in play and another in a menu while the
world keeps ticking. A screen has one input context at a time, and it is that screen's own state: no rule
reads it.

- **Source** — the field's term (Unreal's input mapping context, Unity's action map switching).

Proposed: the planner chose it for the game SDK.

### Pause

In a game written on the game SDK, the game's clock standing for everyone in it, as world state: timers and
rules wait while ticks still commit. Asking for one and ending one are input, so a pause is the same alone and
in a match. It is not a menu: the key that asks for a pause is a local action, and a menu a player opens
without one is their own screen's and stops nothing.

- **Source** — the field's term, narrowed to the shared state.

Proposed: the planner chose this meaning, to keep a paused game apart from one player's open menu.

### Pause hold

In a game written on the game SDK, one player's part in a pause while their pausing modal is open, kept in the
world's pause record beside the pause switch (what `Pause::on()` and `off()` work). The game is paused while
the switch is on or any player holds, so a match plays on only when the last pausing modal closes.

- **Source** — Unreal's list of pausers, each of which says whether it may be cleared.

Proposed: the GAME-SDK WP114 builder chose it, after the design's own words "who holds the pause".

### Game's tick

In a game written on the game SDK, the count of ticks the game's rules have lived through, which is what `Tick`
gives a rule. It stands still through a [pause](#pause). The engine's committed tick goes on counting every tick
the world commits, and a digest and a recording go by that one.

- **Source** — the planner's term. The field says simulation time or game time for the same thing.

Proposed: the planner chose it, to keep the clock a rule reads apart from the engine's committed tick.

### Profile

In a game written on the game SDK, the saved value each player keeps on their own machine, such as a best
score or an unlock, beside whatever the match saves on the host's. In the world it is one value for each
player, which rules write and each machine saves for its own player alone. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#10-content-assets-saves-and-settings).

- **Source** — the field's term (a player profile, Unreal's local-player save).

Proposed: the planner chose the name, to say whose a save is.

### Profile choice

The ordered texture and volume profiles one device generation's loader can sample,
worked out once from the device's enabled features and the game's preferences (`thrum_asset::ProfileChoice`).
The download choice and the loader read the same value, and a fetch made for another device generation is refused.
Not the game SDK's player [profile](#profile). Defined in
[CONTENT-LOOP's design](CONTENT-LOOP/DESIGN.md#browser-texture-selection-wp24).

- **Source** — the builder's term; the cooker's profiles are its "texture profiles".

Proposed: the CONTENT-LOOP WP24 builder chose it, to name the one value both download and residency use.

### Profile notice

What the browser shell gives a hosted game once for each replacement device it publishes: the new device
generation and the texture compression families that device enabled (`thrum_app::web::DeviceProfiles`), from
which the game works out its next [profile choice](#profile-choice) and fetches again. A replacement that fails
or is abandoned before it publishes gives none. Defined in
[PLATFORM-RUNTIME-WEB's design](PLATFORM-RUNTIME-WEB/DESIGN.md#browser-profile-choice-through-the-shell-wp4).

- **Source** — the design's "notice"; the field has no standard term for it.

Proposed: the PLATFORM-RUNTIME-WEB WP4 builder chose it, after the design's word.

### Extension map

The part of [the game SDK's design](GAME-SDK/DESIGN.md#the-extension-map) that says how each feature the SDK
does not build yet would be added: where it plugs in, the names it adds and the game code it allows. An
**extension point** is one of the eight kinds of place a feature may plug in, such as a parameter a rule may
take or a line of a scene. An entry adds names and changes none of the design's core.

- **Source** — coined for the game SDK; "extension point" is the field's term.

Proposed: the planner chose the names, in place of "reserved shapes".

### Output scale

At full screen on a fast display, the share of the display's pixel size, on each axis, at which the engine
reconstructs and presents the picture: one of 100, 85, 75, 67 and 50%. The display scales that picture up to
fill the panel. The **output extent** is the pixel size it gives. It is not the render scale, which is the
governor's and sets how many pixels are drawn inside the output extent before reconstruction. Defined in
[APPLE-PRESENTATION's design](APPLE-PRESENTATION/DESIGN.md#the-output-scale-wp18).

- **Source** — the owner's "the 120 upscale for full screen", 27 November 2026; the field's terms are output
  resolution and render resolution.

Proposed: the planner chose the name.

### Puff

One of the spheres a procedural cloud is built from. A weather cell's **cluster** of puffs gives a heaped
cloud its form: a few stacks of them rising from one level base, with smaller ones on their upper sides.
Defined in [CLOUDS' design](CLOUDS/DESIGN.md#one-weather-field-in-the-air-frame).

- **Source** — cloud modelling practice, where a cumulus is built from spheres and then given noise; a puff
  stands for what meteorology calls a thermal's turret.

Proposed: the planner chose "puff" over "sphere", "lobe" and "turret", which the design used for the form
this replaces.

### Heaped profile

The scalar from 0 to 1 that describes the weather's own heaped cloud form at a point before erosion.
It is zero at the surface and outside. A cluster of puffs supplies its depth inside the cluster as a
share of the fade length. A baked bank supplies the profile sampled in the bank's local coordinates.
Each formation scales its value by its **strength**, and the greatest value wins where formations
overlap. A voxel of the weather volume holds this profile. The model combines it with noise to
obtain density. [Puff construction](CLOUDS/DESIGN.md#one-weather-field-in-the-air-frame) ·
[Baked bank profile](CLOUDS/DESIGN.md#form-selected-from-shipped-skies).

- **Source** — Nubis's dimensional profile, the gradient that shipped voxel clouds erode with noise.

Proposed: the planner chose the name, to keep "profile" for one cell's and for the deck's.

### Weather volume

The 3D grid near the camera that holds where the weather's own clouds stand, beside the 2D weather map that
holds how much cloud is over each point out to the horizon. Defined in
[CLOUDS' design](CLOUDS/DESIGN.md#the-weather-volume).

- **Source** — the field's terms are a voxel grid and a clipmap.

Proposed: the planner chose the name, after the weather map.

### Coarse level

A level of the weather volume beyond the fine ones, reaching the horizon, whose voxel is finer in height
than across and holds every key of the weather volume, so that one filtered read returns both keys. Its fill
resamples each formation's filtered profile at the voxel's size. A coarse level is sparse: it keeps voxels
only in its resident **bricks**. The **formation walk**, which samples the
formations listed for a point's bin directly, is kept as a diagnostic selection for comparison. Defined in
[CLOUDS' design](CLOUDS/DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29).

- **Source** — a clipmap's coarser rings, as in *Horizon*'s cloud voxel grids.

Proposed: the CLOUDS WP43 builder chose the names, after the design's "coarse levels".

### Brick

A block of a coarse level's voxels, with an apron, that is **resident** (held in the **brick pool** and
filled) only where a formation's support reaches it. Each coarse level's **page table** maps a brick to its
slot in the pool, or marks it empty. Defined in
[CLOUDS' design](CLOUDS/DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29).

- **Source** — the bricks and page table of sparse voxel grids and virtual textures.

Proposed: the planner chose the field's names.

### Local light cache

The light a cloud sample needs from its surroundings, held in the weather volume's levels and resident
**bricks** and read by a lit sample, so the view march evaluates no density for light: the local optical depth
toward the Sun, the sky access and neighbouring density of the sky probes, and the depth through the bank at
low Sun. It is filled a bounded amount each frame by the **local light taps**, the short density marches that
computed the same quantities at every sample and remain as a diagnostic selection. Defined in
[CLOUDS' design](CLOUDS/DESIGN.md#gameplay-cost-structure-wp43-wp44-and-wp29).

- **Source** — a cached light volume, as in Nubis³'s accelerated light sampling.

Proposed: the planner chose the name, after the design's "local light taps".

### Shown tick

The tick whose weather the weather volume shows. Subtract the presentation delay from the committed
tick and clamp at the last reset. The first cloud profile has a 30-tick presentation delay and a
regular spacing of 15 ticks between snapshots. The whole volume blends the two published **key ticks**
according to where the shown tick falls between them. Defined in
[CLOUDS' design](CLOUDS/DESIGN.md#the-weather-volume).

- **Source** — animation's keyframes, and the render delay a networked game interpolates snapshots behind.

Proposed: the planner chose the names.

### Apron

The ring of a neighbour's voxels that a part of the weather volume keeps beside its own, at its own key
ticks, so that a filter at any point inside the part reads one part's keys and never two. Defined in
[CLOUDS' design](CLOUDS/DESIGN.md#the-weather-volume).

- **Source** — the apron voxels a sparse voxel grid keeps round each brick so that filtering stays inside
  it. Parallel solvers call the same thing ghost cells or a halo.

Proposed: the planner chose "apron" over "halo", "ghost cells" and "border".

### Cast width

How wide a thing is for casting a shadow: the diameter of the largest ball that fits inside its mesh, scaled
with the instance. It is the width of the thing's thickest part, such as a cactus's trunk, and not the span of
its bounds. The Sun's shadow maps leave a caster out of a cascade whose texels are too coarse for its cast
width. Defined in [ATMOSPHERE](ATMOSPHERE/DESIGN.md#the-suns-cascades-round-the-camera-wp13).

- **Source** — close to the field's inscribed-sphere diameter and local thickness.

Proposed: the planner chose the name.

### Held pair

Two captured images of one view that differ in one setting: a settled image from a route whose camera and Sun
are both held, and one from a copy of that route with the setting changed. Their difference is what the setting
adds, which two realtime takes of a moving route cannot show, because they do not submit the same poses.
Defined in [ATMOSPHERE](ATMOSPHERE/DESIGN.md#what-occlusion-adds).

Proposed: the planner chose the name.

### Material occlusion

The occlusion a cooked surface supplies itself: a placement's occlusion factor, an optional greyscale occlusion
texture and `CookedSurface.occlusion` from a `cooked_surface` hook. It dims only the surface's indirect (ambient)
light, leaving base colour, roughness, metalness and direct light unchanged, so contacts deepen in shade without
a dark ring in sunlight. Ambient occlusion is the renderer's screen-space or traced estimate of the same effect
from the scene's geometry; the two multiply. Defined in
[CREATOR](CREATOR/DESIGN.md#ambient-and-material-occlusion-on-skygame-wp7).

- **Source** — the field's term (glTF `occlusionTexture`, Unreal's material ambient occlusion).

Proposed: the builder of CREATOR WP7 chose the name.

### Tool

The one program a game maker installs and runs to make, run, check, export and host a game written on the
game SDK: `thrum`, with commands such as `thrum new`, `thrum run` and `thrum export`. It needs no engine
checkout. `cargo play` was its first form, inside the engine's checkout, and stays an alias for it there.
Defined in [the game SDK's design](GAME-SDK/DESIGN.md#the-tool).

- **Source** — the field's term (a command-line tool, as Bevy's and Flutter's).

Proposed: the planner chose `thrum` for the program and `thrum-cli` for its package, in place of `cargo play`.

### Dev link

The connection from a running game to the tool that started it, in a game built with the SDK's `dev` feature
and in no other. The tools page, the MCP server and a code reload all reach the game through it. It reads the
world by a committed read, and what it changes in the world enters as input at a tick. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#the-dev-link).

- **Source** — coined for the game SDK; the field has a debugger connection (Godot) and a remote protocol (Bevy).

Proposed: the planner chose the name.

### Dev edit

A change to the world asked for through the dev link: a component or a resource set, a prefab spawned, an
entity taken out. It is a kind of admitted input, so a recording holds it and every machine of a match admits
the same. Defined in [the game SDK's design](GAME-SDK/DESIGN.md#the-dev-link).

Proposed: the planner chose the name.

### Tools page

The page a key press opens beside a game run by the tool: its entities, the tick's and the frame's profile,
its settings and its network conditions. It is served by the tool and is a client of the dev link. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#the-tools-page).

Proposed: the planner chose the name.

### Export

What the tool makes for a player or an operator from a game: a Mac app, a folder for a static website, an
Xcode project, or a host for a Linux machine. Defined in [the game SDK's design](GAME-SDK/DESIGN.md#export).

- **Source** — the field's term (Godot's export).

Proposed: the planner chose it over "build" and "bundle".

### Match service

The program an operator runs so that friends can find a match: it starts a host for each match it is asked
for and gives the match's ticket to a game that has its invite code. It carries none of a match's traffic.
It is not the lobby, which is the scene players wait in. Owned by
[MATCH-HOSTING](MATCH-HOSTING/DESIGN.md#1-the-match-service).

- **Source** — coined; the field says "directory", "matchmaker" or "allocator" for parts of it.

Proposed: the planner chose the name, to keep "lobby" for the scene and "host" for the process that runs a match.

### Invite code

Eight characters that name one running match. A player gets one when they host through a match service, and
a friend's game exchanges it for the match's ticket. It holds no address. Defined in
[MATCH-HOSTING](MATCH-HOSTING/DESIGN.md#3-the-invite-code).

- **Source** — the owner's word, 2 December 2026; the field also says "join code" and "room code".

Proposed: the planner chose "invite code" over "join code", and keeps "ticket" for the address and certificate hash it stands for.

### Invite link

The address of a game's page, where its web build is served, with an invite code as its fragment. Opening it
in a browser loads the game and joins that code's match. A game's lobby makes it from the page address the
game itself names, `Multiplayer::page`, and never from the match service's address. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#hosted-play-and-invite-codes).

Proposed: the planner chose "invite link" to go with "invite code", and "page" for the address the web build is served at.

### Launch contract

What a host with no window owes the program that starts it: binding the address and port it is given, the
one line it reports its ticket and rule-set identity in, ending itself when its match ends, when it has stood
empty or when it has run for the longest time it is given, and ending its match when its standard input
closes, whether or not its output is still read. It carries no seat count: a game's seats are built into its host. A host is empty when no player is
connected and no seat is kept for one who is away. A host started under it reads no save an earlier host
wrote and leaves none for a later one. Defined in
[MATCH-HOSTING](MATCH-HOSTING/DESIGN.md#2-the-launch-contract).

Proposed: the planner chose the name.

### Operator's package

The one folder a person who hosts a game is given, and the folder the hosting recipe runs from: the match
service built for Linux with the files that make and run its container image, and a folder `host/` that holds
the game's host as `thrum export --server` writes it. Nothing in it reaches the engine's checkout or the
game's folder. Defined in
[MATCH-HOSTING](MATCH-HOSTING/DESIGN.md#6-the-recipe-the-operators-package-and-a-host-on-linux).

Proposed: the planner chose the name.

### Surface layer

A repeating patch of colour, normal and roughness at a scale in metres. A surface mixes these
patches by coverage. A collision layer determines which objects interact.

- **Source** — the owner's valley request.

### Layer

In music, one of up to four recordings of a single piece, cut to one length, that a track plays in step while
a game turns each up and down. Elsewhere in Thrum "layer" keeps its other meanings: a collision layer in the
game SDK, and a tile layer. Defined in [AUDIO](AUDIO/DESIGN.md#13-music-in-layers).

- **Source** — the field's term (vertical layering; stems).

Proposed: the planner chose "layer" over "stem", and "music layer" where a collision layer could be meant.

### Committed read

A copy of world state taken between ticks, from the world as last committed, for a client of the dev link. It
gives every registered component and resource, including one that only a rule uses and no frame function is
shown, and says the committed tick it was read at. It runs in no tick and changes nothing. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#the-dev-link).

- **Source** — coined for the game SDK; a save's capture reads the world the same way.

Proposed: the planner chose the name.

### Octahedral impostor

A distant object's representation baked from directions on an octahedral map. The renderer selects or blends nearby views as the camera moves. Forest crowns use the term in VEGETATION. [Epic's impostor baker](https://dev.epicgames.com/documentation/en-us/unreal-engine/impostor-baker-plugin-in-unreal-engine).

Proposed: the planner chose the established rendering term.

### Tier dissolve

The continuous hand-over between two detail tiers of one plant, such as Full and Reduced geometry or
geometry and its crown impostor. Across a crossover each tier keeps a complementary share of a steady
screen-pixel noise, so every pixel is drawn by exactly one tier and the blend moves smoothly with the
plant's projected size. Defined in [the vegetation design](VEGETATION/DESIGN.md#continuous-terminal-root-sink-and-complementary-tier-dissolve-wp19).

- **Source** — the field's dithered (screen-door) LOD cross-fade.

Proposed: the builder chose the name (VEGETATION WP19).

### Terminal root-sink

How a plant leaves its last detail tier: below a cutoff dispersed by plant ID it sinks into its root over a
short range of projected size, instead of switching off in one frame. Defined in
[the vegetation design](VEGETATION/DESIGN.md#continuous-terminal-root-sink-and-complementary-tier-dissolve-wp19).

- **Source** — the module design's term.

Proposed: the builder chose the name (VEGETATION WP19).

### Whole drop

A plant that stopped drawing in one frame while still in view and at least half drawn (its kept tier share
times its root-sink weight): a whole plant switching off rather than dissolving or sinking. Foliage
staging counts whole drops (`FoliageDraws::whole_drops`); a stable stand has none.

- **Source** — the module's term for the pop that tier dissolve and terminal root-sink remove.

Proposed: the builder chose the name (VEGETATION WP20).

### Skinning

Deforming a mesh's vertices with weighted joint transforms from a skeleton pose. The animal's movement through the world and its choice of activity are separate from skinning. [Blender glTF exporter](https://docs.blender.org/manual/en/latest/addons/scene_gltf2.html).

Proposed: the planner chose the animation term.

### Joint palette

The ordered per-instance model-space skinning transforms used by a draw. Palette order comes
from the shared skeleton binding, while the matrices come from that instance's sampled pose.
Defined in [FAUNA](FAUNA/DESIGN.md#from-cooked-clip-to-draw).

- **Source** — the established rendering term for the set of matrices used for palette skinning.

Proposed: the builder uses “joint palette” to distinguish draw transforms from the authored hierarchy.

### Non-player character (NPC)

An entity whose intent a game's rules write: an animal, an enemy, a townsperson. Use this, never "agent", which in
Thrum's documents means an AI coding agent. A bot is different: it is a player's seat whose input a rule writes.
The engine's part is in [NPC](NPC/DESIGN.md).

- **Source** — the field's standard term.

Proposed: the planner chose the name for the module and its crate, `thrum-npc`.

### Driven character

An entity that holds an action map a rule writes and that the players' own control function moves, such as a
racer's AI rival. It takes no seat, so a game has as many as it spawns. Not a bot, which is a player's seat whose
input a rule writes. Defined in
[the game SDK](GAME-SDK/DESIGN.md#driven-characters-and-moves-resolved-together).

- **Source** — coined for the game SDK; Unreal's AI-controlled pawn is the nearest term.

Proposed: the planner chose the name, from the racer's dogfood report.

### Solid entity

An entity whose collider is part of the level's fixed collision while the entity stands, such as a wall a player
built, a door or a tree that can be felled. The entity is the authority and the level's piece follows it.
Defined in [the game SDK](GAME-SDK/DESIGN.md#solid-entities).

- **Source** — coined for the game SDK; Godot's navigation obstacle and Unity's carving obstacle are the nearest
  terms.

Proposed: the planner chose the name, from the colony game's dogfood report.

### Group

What a scene declares for NPC's neighbour pass: which bodies are its members, how many neighbours each gathers
and within what radius. Fixed for the scene. A herd, a band or a squad that forms and breaks while the game runs
is not a group: it is an entity of the game's own. Defined in
[NPC](NPC/DESIGN.md#1-one-neighbour-pass-shared).

- **Source** — coined for NPC; Detour's crowd is the nearest term.

Proposed: the planner chose this meaning, to keep the scene's declaration apart from a game's herd.

### Navigation mesh

The polygons that cover everywhere one nav agent can stand in a level, joined where it can walk from one to the
next. Paths are found over it. Defined in [NAVIGATION](NAVIGATION/DESIGN.md#mechanisms).
[Recast Navigation](https://github.com/recastnavigation/recastnavigation).

Proposed: the planner chose the established term.

### Nav agent

The body a navigation mesh is built for: radius, height, step height and steepest slope, the same numbers its
kinematic move is given. Always "nav agent", never a bare "agent". The game SDK writes it `Nav::agent(..)`.

- **Source** — Recast's "agent", qualified to keep it apart from AI coding agents.

Proposed: the planner chose the qualified form.

### Nav tile

One square of the grid a level's navigation mesh is cut into. A tile is built, stored, streamed and rebuilt on its
own, and is a pure function of its place, its nav agent and the collision that reaches it.

- **Source** — Recast and Detour's tiled mesh.

Proposed: the planner chose the name.

### Tile input

The collision a nav tile is built from: the primitives whose own bounds reach the tile's padded bounds, in an
order that depends on their own values alone. A tile's bytes, admitted cost and identity come from it and from
nothing else of the level. Defined in [NAVIGATION](NAVIGATION/DESIGN.md#2-tiles-built-by-voxelising-collision).

- **Source** — coined for NAVIGATION; a build system's "action inputs" is the nearest term.

Proposed: the planner chose the name.

### Stored tile

A nav tile's bytes as a tile store holds them and a nav tile product carries them: the tile's byte form behind a
header that names its tile identity, so bytes filed under another identity are refused when decoded. In code,
`NavTile::to_stored` and `NavTile::from_stored`. Defined in [NAVIGATION](NAVIGATION/DESIGN.md#8-the-cooked-tile-store).

- **Source** — coined for NAVIGATION WP3.

Proposed: the WP3 builder chose the name.

### Nav link

A way between two places that the navigation mesh does not join and a character crosses by a move of its game's
own, such as a jump, a drop or a ladder. A scene declares it, with a kind the game chooses. Always "nav link",
never a bare "link", which is also a network connection. Defined in [NAVIGATION](NAVIGATION/DESIGN.md#6-nav-links).

- **Source** — Unreal's nav link and Godot's navigation link; Recast calls it an off-mesh connection.

Proposed: the planner chose the name.

### Route

A character's standing wish to reach a place, which the engine follows for it: the engine holds the path, asks
again when it goes stale or runs out, and says each tick where to walk next. The game sets the goal and reads
the next step. Never a Dormant character's authored points, which are its itinerary. Defined in
[NAVIGATION](NAVIGATION/DESIGN.md#11-routes).

- **Source** — coined for NAVIGATION; Unreal's path following component and Godot's navigation agent do the same
  work.

Proposed: the planner chose the name, which four of the six dogfood games guessed.

### Nav area

A small number on the navigation mesh's polygons that says what kind of ground it is, such as a road, a garden
or a marsh, so that a query filter can make it cost more or refuse it. Always "nav area". Defined in
[NAVIGATION](NAVIGATION/DESIGN.md#12-nav-areas-and-the-query-filter).

- **Source** — Recast's area and Unreal's nav area.

Proposed: the planner chose the established term, qualified.

### Query filter

The data a path query or a route is given that says what its asker may cross and at what cost: each nav area,
each kind of nav link, and shut nav gates. One navigation mesh serves many filters. Defined in
[NAVIGATION](NAVIGATION/DESIGN.md#12-nav-areas-and-the-query-filter).

- **Source** — Detour's query filter.

Proposed: the planner chose the established term.

### Nav gate

A doorway in the navigation mesh that is open or shut as nav state, so that a door swinging rebuilds no nav
tile. Its lock is state a rule sets, as open and shut are. A query filter says who may plan a way through a shut or locked one. Always "nav gate", never a bare
"gate", which is any piece of the level a rule closes. Defined in
[NAVIGATION](NAVIGATION/DESIGN.md#13-nav-gates).

- **Source** — coined for NAVIGATION; Detour's polygon flags and Unreal's smart links are the nearest terms.

Proposed: the planner chose the name, from the stealth game's dogfood report.

### Gate stop

The corner a shut nav gate puts in a path that crosses it: the point where the path enters the gate's ground.
A route gives it as a corner to walk to, and says the character is at the nav gate only once it stands there.
Defined in [NAVIGATION](NAVIGATION/DESIGN.md#11-routes).

- **Source** — coined for NAVIGATION.

Proposed: the planner chose the name.

### Local avoidance

Adjusting the velocity a character wants so that it does not run into the characters near it this tick. It is
separate from finding a path. NPC uses [reciprocal avoidance](NPC/DESIGN.md#3-local-avoidance).
[ORCA](https://gamma.cs.unc.edu/ORCA/).

Proposed: the planner chose the established term.

### Smart object

A set of spots with one owner, an entity or a piece of the level, that characters find by tag, claim, use and
release, one character to a spot. Defined in [NPC](NPC/DESIGN.md#4-smart-objects).
[Unreal's Smart Objects](https://dev.epicgames.com/documentation/en-us/unreal-engine/smart-objects-in-unreal-engine---overview).

Proposed: the planner chose the established term.

### Spot

One place on a smart object that one character at a time holds: a place and facing relative to its owner, with
tags that say what it is for. Never "slot", which in the game SDK is a save slot.

- **Source** — coined for NPC; Unreal's Smart Objects call it a slot.

Proposed: the planner chose "spot" over "slot", as all six dogfood games did.

### Approach

The point on the navigation mesh from which a character steps to a spot the mesh does not reach, such as a drinking
spot at the water's edge below a steep bank, and back to which it steps when it leaves.

- **Source** — coined for NPC WP4; Unreal's Smart Objects call the equivalent an entry location.

Proposed: the builder chose the name for NPC WP4.

### Waiting place

A spot beside a busy spot where a character that wants the busy one stands back until it comes free, one character
to a waiting place, so the queue never crowds the spot itself.

- **Source** — coined for NPC WP4.

Proposed: the builder chose the name for NPC WP4.

### Percept

One thing a character has sensed: who or what, where and when it was last sensed, by which sense and how strongly.
A character's percepts are its memory. They age and are forgotten. Defined in
[NPC](NPC/DESIGN.md#8-senses-and-memory).

- **Source** — the term used in agent research; Unreal calls it a stimulus.

Proposed: the planner chose the name.

### Navigation overlay

The drawing of a level's navigation mesh, portals, tile grid, nav links and paths over the running game, for finding out why
a character went wrong. It reads the mesh and changes nothing. Never a "look", which is a drawn component on an
entity. Defined in [NAVIGATION](NAVIGATION/DESIGN.md#7-seeing-it).

- **Source** — Unreal's navigation mesh view; "overlay" is the engine's word for a diagnostic drawing.

Proposed: the planner chose the name.

### Navigation selection

The proving ground's selection of the forest valley that NAVIGATION is judged on: a fixed level of its own built from
the valley's heightfield piece, a solid piece at each bank boulder, a stand of posts, a fallen-log gate and a piece
only navigation sees over the deep river, with a reference walker crossing it under the navigation overlay. It
changes nothing the valley's other selections see. Defined in [NAVIGATION](NAVIGATION/DESIGN.md#the-valley-in-the-proving-ground).

- **Source** — the proving ground's word for one of its scenes.

Proposed: the builder added the entry; the design names it.

### Point of interest

An entity a game marks as where simulation effort should be spent, normally each player's character. Distance to
the nearest one decides how much a non-player character thinks and where nav tiles are built. It is world state. A
camera is never one.

- **Source** — coined for NPC and NAVIGATION; Unreal's navigation invoker is the nearest term.

Proposed: the planner chose the name.

### Itinerary

The points, speed and waits a game gives a character so that the engine can work out where it is while it is
Dormant, by arithmetic and without stepping it. Not a route, which the engine follows over the navigation mesh
for a character that is awake. Defined in [NPC](NPC/DESIGN.md#6-simulation-level-of-detail).

- **Source** — coined for NPC, from the colony game's dogfood report; Assassin's Creed Origins' virtual
  characters move the same way.

Proposed: the planner chose the name, to keep "route" for NAVIGATION's.

### Edge source

What the host connects so that local avoidance can read the fixed edges near a point: NAVIGATION's boundary-edge
query, or a plain list of segments. A source says whether its edges are wall edges, the surfaces of solid things
that a body's centre keeps its radius from, or boundary edges, which mark where a body's centre may stand, as
NAVIGATION's do. It keeps `thrum-npc` from depending on `thrum-nav`. Defined in
[NPC](NPC/DESIGN.md#what-the-host-connects).

- **Source** — coined for NPC, after NAVIGATION's tile store, which a host connects in the same way.

Proposed: the planner chose the name.

### Ground source

What the host connects so that a flow field has its nodes, the edges between them and each node's cost: a grid
over SIM-2D's fixed collision in a 2D level, and NAVIGATION's mesh sampled on a grid in a 3D one, a node for
each floor. Defined in
[NPC](NPC/DESIGN.md#what-the-host-connects).

- **Source** — coined for NPC, beside the edge source.

Proposed: the planner chose the name.

### Flow field

A set of nodes, each a grid cell on one walkable floor, that holds for each node the cost of the cheapest way
to the nearest of a few shared goals and the direction to take. Every character with those goals reads it and none searches for a path. Defined in
[NPC](NPC/DESIGN.md#7-flow-fields).

- **Source** — the field's established term, as in Photon Quantum's navigation.

Proposed: the planner chose the established term.

### Racing line

The offset across a course that a rival holds at each distance along it. It is the game's data. Defined in
[NPC](NPC/DESIGN.md#9-bots-and-rivals).

- **Source** — motor racing's term.

Proposed: the planner chose the established term.

### Ambient swarm

Distant birds, fish or insects that no rule reads, simulated and drawn by the GPU alone. It is an effect, never a
set of non-player characters. Defined in [NPC](NPC/DESIGN.md#10-ambient-swarms).

- **Source** — coined for NPC; the technique is ABZÛ's schools of fish.

Proposed: the planner chose the name.

### Locomotion set

A cooked product naming one skeleton's gaits, with each gait's stride, foot contacts and phase, from which the
engine poses a body from the motion it achieved. Defined in
[ANIMATION](ANIMATION/DESIGN.md#2-the-locomotion-set).

- **Source** — coined for ANIMATION.

Proposed: the planner chose the name.

### Activity

What a character is doing other than travelling, chosen by the game and written by a rule as world state: drink,
sit, hammer, sleep. The rig says which clip an activity plays. Defined in
[ANIMATION](ANIMATION/DESIGN.md#8-activities-stances-and-the-pose-stack).

- **Source** — coined for ANIMATION, whose first design already used the word.

Proposed: the planner chose the name.

### Stance

Which of a rig's locomotion sets a character moves by: upright, crouched, stalking. Chosen by the game and
written by a rule as world state. Defined in
[ANIMATION](ANIMATION/DESIGN.md#8-activities-stances-and-the-pose-stack).

- **Source** — the field's term for a character's posture while it moves.

Proposed: the planner chose the name.

### Clip mark

A named moment a clip carries, such as a footfall, which a game's frame function reads once for the committed
moment the playing clip passed it. Authored on the clip or derived by the cooker from a gait's foot contacts.
Not a level's `Mark`, which names a place. Defined in [ANIMATION](ANIMATION/DESIGN.md#7-marks).

- **Source** — Unreal's animation notify and Unity's animation event are the nearest terms; "marks" is the word
  the game SDK's skeletal animation entry already uses.

Proposed: the planner chose the name.

### Pose texture

A texture holding a clip's joint matrices, one row for each sampled moment, so the GPU can animate a far instance
from its clip and phase with no work on the CPU. Defined in
[ANIMATION](ANIMATION/DESIGN.md#4-cost-that-follows-the-view).

- **Source** — the technique known as animation textures or vertex animation textures.

Proposed: the planner chose the name.

### Routine

What a character does about its choice, as an ordered list of steps that unfold over time: walk to the water,
drink, lift the head, leave. A game writes it in Rust and gives it to an option of the scored choice. Its
progress, the cursor, is world state. Not a daily schedule, which is a game's own data, and not a behaviour
tree. Defined in [NPC](NPC/DESIGN.md#11-routines).

- **Source** — coined for NPC; the task list of a state in Unreal's StateTree is the nearest term.

Proposed: the planner chose the name. The second dogfood round kept it.

### Step

One part of a routine, with a lifetime: it begins, runs each tick and ends exactly once, as succeeded, failed,
timed out or interrupted, and its ending gives back what it set. The exceptions are a spot the step claimed
and reached and a thing it picked up: its routine holds those until a "leave the spot" or "put down" step or
the routine's own end, however it ends. A
step is the engine's, such as go to or wait, or a function of the game's. Not a tick, and not `physics::step`. Defined in
[NPC](NPC/DESIGN.md#11-routines).

- **Source** — Unreal's StateTree calls it a task, which in Thrum's documents means what an agent session is
  asked to do.

Proposed: the planner chose the name.

### Standard order

The one order of the engine's NPC passes in which each reads what the one before it wrote this tick: tiers,
neighbours, senses, think, act, routes, steer, avoid, walk. NPC gives it as data, and the game SDK places the passes from
it and refuses a list that breaks it. Defined in
[NPC](NPC/DESIGN.md#the-standard-order-of-the-passes).

- **Source** — coined for NPC.

Proposed: the planner chose the name.

### Advice

A typed message from a slow source outside the tick, admitted to the world as input at a tick as a player's
command is, and read once by a rule. It leans a character and never commands the tick: the scored choice
still decides. Defined in [the game SDK](GAME-SDK/DESIGN.md#advice-from-outside-the-tick).

- **Source** — coined for the game SDK.

Proposed: the planner chose the name.

### Adviser

Whatever answers an ask with advice, outside the tick and on one machine: a language model, a planner on
another thread, a person at a console. The game owns it, and the engine ships none. Never "agent", which in
Thrum's documents means an AI coding agent. Defined in
[the game SDK](GAME-SDK/DESIGN.md#advice-from-outside-the-tick).

- **Source** — coined for the game SDK.

Proposed: the planner chose the name.

### Motion database

A cooked product holding one rig's captured motion as a feature row for each sampled moment, which motion
matching searches for the moment that best fits how the body moved and where it means to go. A rig's motion
source is this or a locomotion set. Defined in
[ANIMATION](ANIMATION/DESIGN.md#6-motion-matching-for-a-body-with-dense-motion).

- **Source** — the field's term in motion matching.

Proposed: the planner chose the name.

### Motion library

The captured clips a motion database is cooked from, taken from a named source set with its licence on
record. The walker library is the engine's own, from 100STYLE. Defined in
[ANIMATION](ANIMATION/DESIGN.md#10-the-motion-library-and-what-it-may-hold).

- **Source** — coined for ANIMATION.

Proposed: the planner chose the name.

### Wanted motion

Where a body is being told to go this tick: a wanted velocity, a wanted facing and, where whoever steers it
knows one, the stop ahead, the point it means to halt at. World state with one writer for each entity: the
host for a character the engine steers, a control function for a player's own, a rule for any other. In the
SDK it is `Intent`. Not the achieved motion, which is what the body did. Defined in
[ANIMATION](ANIMATION/DESIGN.md#the-wanted-motion-and-the-wanted-path).

- **Source** — coined for ANIMATION; the field says desired velocity.

Proposed: the planner chose the name.

### Wanted path

A body's predicted place and facing over the next second, which ANIMATION builds from the wanted motion and
the achieved motion and motion matching searches against. No game or other module writes it. Defined in
[ANIMATION](ANIMATION/DESIGN.md#the-wanted-motion-and-the-wanted-path).

- **Source** — the field's term is the predicted or future trajectory; "path" keeps it apart from a
  projectile's trajectory in the SDK.

Proposed: the planner chose the name.

### Gesture

A clip played over the gait on some of a body's joints while the legs carry on: a wave, a swing, a throw.
Written by a rule as world state. Not an activity, which takes the whole body while it stands, and not an
action, which is a player's input. Defined in [ANIMATION](ANIMATION/DESIGN.md#9-gestures-and-reach).

- **Source** — coined for ANIMATION, in place of "action over the gait"; Unreal's layered montage is the
  nearest term.

Proposed: the planner chose the name.

### Reach

A hand, a paw or a muzzle brought to a target by solving its chain of joints, after the ground has placed the
body. It never pulls the body. Defined in [ANIMATION](ANIMATION/DESIGN.md#9-gestures-and-reach).

- **Source** — the field's term for an inverse-kinematics reach.

Proposed: the planner chose the name.

### Exit activity

What a body does on the way out of a step, for a stated time, however the step ended: a lying deer gets up
before the next thing begins. A step names it, and it is written like any activity. Defined in
[NPC](NPC/DESIGN.md#11-routines).

- **Source** — Unreal's StateTree runs exit tasks when a state is left; the wildlife dogfood report asked for it.

Proposed: the planner chose the name.

### Mover

Whichever one thing writes a body's place on a tick: the engine's walk, the game, a control function, or the
holder of a held body. It is
world state, and "moved by the game" is the steering want a rule, a step or a crossing sets to take the body.
Defined in [NPC](NPC/DESIGN.md#2-steering).

- **Source** — coined for NPC, from the horde and wildlife dogfood reports; Unreal calls the nearest idea
  possession, which here is a player taking a character.

Proposed: the planner chose the name.

### Crossing

The routine a character runs to get over a nav link or through a shut nav gate, inside the step that met it.
A game declares one for a kind of link or gate, and without one the default carries the body straight across
or opens the gate. Defined in [NPC](NPC/DESIGN.md#11-routines).

- **Source** — coined for NPC, from the stealth and horde dogfood reports; Unity calls the move an off-mesh
  link traversal.

Proposed: the planner chose the name.

### Carried thing

An entity a character has picked up: it is claimed before the walk to it, rides its carrier, has one carrier,
and is put down when the routine
that picked it up ends or its carrier despawns. A character that is carried is a held body. Not a part, which belongs to its parent for good. Defined in
[NPC](NPC/DESIGN.md#4-smart-objects).

- **Source** — coined for NPC, from the colony dogfood report; RimWorld's jobs carry a thing the same way.

Proposed: the planner chose the name.

### Overlay

A second, light choice on a character, beside the one that picks its routine. Its steps may look, gesture,
reach, make a noise and wait, and never move, claim or carry, so it never ends what the character chose. Not
the navigation overlay, which is a drawing. Defined in [NPC](NPC/DESIGN.md#11-routines).

- **Source** — the town dogfood report's "overlay lane"; animation systems call a clip over the base pose an
  overlay.

Proposed: the planner chose the name. It shares a word with the navigation overlay, and "aside" is the
alternative if that reads badly.

### Pace

A named speed in a character's limits, which a steering want moves at: walk and run are the engine's, and a
game adds its own, such as amble and trot. Not a gait, which is the clip ANIMATION plays at a speed. Defined in
[NPC](NPC/DESIGN.md#2-steering).

- **Source** — the wildlife, stealth and horde dogfood reports each guessed the word.

Proposed: the planner chose the name.

### Known target

What a choice is about when it is about a percept: its place is where the character last sensed the thing, not
where the thing truly is, and a step that gets there without sensing it fails as lost. It is the same target for
as long as the percept is in the character's list, with a subject or without one. A percept of a place is
reached and not lost, and a percept that is forgotten ends the choice about it as lost. Defined in
[NPC](NPC/DESIGN.md#5-choosing).

- **Source** — the stealth dogfood report; stealth games call the place the last known position.

Proposed: the planner chose the name.

### Course want

What a craft on a course is told to do: hold the racing line, tuck in behind a craft, pass it on a side, cover
a side or hold an offset. The game sets it and the engine turns it into a course answer. Defined in
[NPC](NPC/DESIGN.md#9-bots-and-rivals).

- **Source** — the racer's dogfood report, which called it `CourseSteer`.

Proposed: the planner chose the name.

### Course answer

The wanted speed and offset the engine gives for a course want, kept inside the corridor and clear of other
craft. The game's rule turns it into stick and throttle. Defined in [NPC](NPC/DESIGN.md#9-bots-and-rivals).

- **Source** — coined for NPC.

Proposed: the planner chose the name.

### Step view

What every function of the game's that a step calls is given, read-only: the character, what the routine is
about with its place, what the routine holds, the link or gate at a crossing, when the step began and the
routine value. A condition, a place function, an event function and an ending function all take the same one.
Defined in [NPC](NPC/DESIGN.md#11-routines).

- **Source** — the town dogfood report of the third round, which guessed `StepView`; Unreal's StateTree calls
  the nearest thing the execution context.

Proposed: the planner chose the name.

### Routine value

One small plain value of the game's that a routine's steps share, kept in the cursor for as long as the routine
runs: the lamp chosen, the moves made. Not a blackboard: a routine has one, of one type, and only its own steps
write it. Defined in [NPC](NPC/DESIGN.md#11-routines).

- **Source** — the racer, town and colony dogfood reports; Unreal's StateTree calls them parameters.

Proposed: the planner chose the name.

### Held body

A character's body that another character or a rule holds: pinned where it is, carried, or led by the engine's
walk. Its own movers stand aside, a player's control function included, and every ending of the hold gives it
back. Not a carried thing that is no character, and not `possess`, which is a player taking a character.
Defined in [NPC](NPC/DESIGN.md#2-steering).

- **Source** — coined for NPC, from the horde, stealth and wildlife dogfood reports of the third round, which
  called it a restraint, a lend and a ride.

Proposed: the planner chose the name.

### Steering answer

The wanted velocity and facing the engine works out for a character a control function moves, for the rule
that writes its input to follow. The same values as an intent, under a name of their own so the intent a
control function writes for motion matching keeps one writer. Defined in [NPC](NPC/DESIGN.md#2-steering).

- **Source** — the horde dogfood report, which called it `SteerAnswer`, after the course answer.

Proposed: the planner chose the name.

### Leaf

The solid part of a door: collision wholly inside a nav gate's box, which stops a body and a ray while the
gate is shut and changes no nav tile when it moves. In the game SDK a door is one solid entity that is the leaf
and the nav gate together. Defined in [NAVIGATION](NAVIGATION/DESIGN.md#13-nav-gates).

- **Source** — the joiner's word for the part of a door that swings.

Proposed: the planner chose the name.

### Game speed

How many ticks a game played alone commits for each tick's length of real time: 1x, 2x, 3x. Every tick is an
ordinary tick, so no rule knows the speed. Not time-lapse, which is a camera's, and not a tick's length, which
never changes. Defined in [the game SDK](GAME-SDK/DESIGN.md#game-speed-and-a-day-clock).

- **Source** — the colony dogfood report; RimWorld and Factorio both step more ticks.

Proposed: the planner chose the name.

### Day clock

A scene's time of day, as world state with a rate: a day lasts a length the game gives, and hours and minutes
are parts of it. A wait may be a span of it or last until an hour of it. Not the game's clock, which is the
count of ticks that are not paused, and not a phase's clock. Defined in
[the game SDK](GAME-SDK/DESIGN.md#game-speed-and-a-day-clock).

- **Source** — the town and colony dogfood reports; the Creation Engine calls its rate the timescale.

Proposed: the planner chose the name. "World clock" is the alternative if a game with no days reads it badly.

### Pace scale

A number on a craft that scales the racing line's speed before the course want is made safe: below one for a
rookie, above one for catch-up. Not a pace, which is a named speed of a walker. Defined in
[NPC](NPC/DESIGN.md#9-bots-and-rivals).

- **Source** — the racer's dogfood report of the third round, which called it `CoursePace`.

Proposed: the planner chose the name.

### Line bias

An offset on a craft added to the racing line's, so rivals on one line do not drive as a train. Defined in
[NPC](NPC/DESIGN.md#9-bots-and-rivals).

- **Source** — the racer's dogfood report of the third round.

Proposed: the planner chose the name.

### Module build cache

One module's build output, kept outside every checkout and reused by that module's builder runs: a builder's
`target` is a link to it, one checkout owns it at a time, and it has a size cap. Not the merge cache, which
serves merge verification alone. Orchestrate's name for the root is build output. Defined in
[GATE-TIME](GATE-TIME/DESIGN.md#module-build-cache-for-builder-checkouts).

- **Source** — the owner's request of 11 December 2026 for "a shared build cache per module".

Proposed: the planner chose the name.

### Virtual-display lease

One unattended run's hold on a **run area** of the **shared virtual display**, taken through
`scripts/background_launch.py` so a real Mac window can open without touching the owner's screen. A lease always
ends: when its command exits, when its launcher dies, when its **lease limit** passes, or when the run that
launched it is gone. Ending it stops the run's processes and frees the area. A check that tests no window takes
no lease and renders off-screen. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#bounded-leases-and-a-display-that-can-sleep-wp9).

- **Source** — the field's term (a lease is a hold that expires), as WP6 and WP7 already use it.

Proposed: the planner carried the name from the Mac runtime's design, so other modules' callers share it.

### Shared virtual display

The one virtual display every unattended Mac window opens on, whichever builder, main check or tool launched
it. It has one **display identity**, is created only by the **display host**, and once created stays until
logout or restart, within the **display creation budget**. Not a display made for one run, which the tools no
longer create. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#one-shared-virtual-display-wp10).

- **Source** — the owner's words of 12 December 2026: "1 virtual display that's shared".

Proposed: the planner chose the name.

### Display host

The one process per user that creates the **shared virtual display** and grants its **run areas**. The first
lease that finds none starts it, and it keeps the display until logout or restart. Not a service or
a login item, and not the per-lease helper, which watches one run. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#one-shared-virtual-display-wp10).

- **Source** — the field's term: a host process owns a resource that clients share.

Proposed: the planner chose the name.

### Run area

The part of the **shared virtual display** one **virtual-display lease** holds, the size of a whole display a
run used to get, where that run's windows are placed so another run's windows cannot cover them. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#one-shared-virtual-display-wp10).

- **Source** — the planner's name; window managers call a like region a tile, which the engine already uses for
  Apple GPU tiles.

Proposed: the planner chose the name.

### Display identity

The vendor, product and serial numbers a virtual display reports to macOS, which keeps a record for each one it
has ever seen. The **shared virtual display** has one, fixed in the source, so the records on a Mac stop
growing. Not the display's name, which only selects it, and not its display ID, which macOS assigns anew each
time. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#one-shared-virtual-display-wp10).

- **Source** — the field's term: macOS and EDID identify a display by vendor, product and serial.

Proposed: the planner chose the name.

### Display creation budget

The most times the **display host** may create the **shared virtual display** in one boot of the Mac, five.
Each creation loads macOS's display services until the next restart, so past the budget the host creates
nothing and every **virtual-display lease** is refused with a clear reason. Not the number of leases or runs,
which is unlimited once the display exists. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#a-display-kept-for-the-boot-and-a-creation-budget-wp11).

- **Source** — the owner's words of 12 December 2026: "a small per-boot budget".

Proposed: the planner chose the name.

### Quality setting

One named choice for a costly part of how an engine module draws, with ordered levels from least to most, such
as the water's Reflections or Caustics. A person or a game sets it for a machine. It changes how much is
drawn and never the world: no level changes what a query returns. Not a setting on a game's tuning panel,
which is a [setting](#setting). Defined for water in
[the water design](WATERS/DESIGN.md#quality-settings-and-presets-wp36).

- **Source** — the field's term (graphics settings, as in Red Dead Redemption 2's water settings on PC).

Proposed: the planner chose the name and the seven water settings.

### Quality preset

A named level that sets every quality setting of a module at once: Low, Medium, High or Ultra. Ultra holds
every setting at its highest level and withholds nothing. Defined for water in
[the water design](WATERS/DESIGN.md#quality-settings-and-presets-wp36). A scene may have presets of its own that set several modules
together, such as its water and its clouds, and it chooses their names. Those are what a [release page](#release-page) offers.

- **Source** — the field's term.

Proposed: the planner chose the four names, and widened the entry to a scene's presets, 2026-12-22.

### Thrown water

Water that leaves the surface as spray or a splash and falls back: a hull's bow spray and rooster tail, spray
from a breaking crest, the splash of something dropped in. `WATERS` states its causes and `PARTICLES`
draws it. Defined in [the water design](WATERS/DESIGN.md#thrown-water-spray-and-splashes-wp38).

- **Source** — coined for the water design; the field says spray and splash for its kinds.

Proposed: the planner chose the name.

### Particle kind

The data that says how one sort of particle moves, looks and takes light, with the most of it alive at once:
water's drops and its mist are two kinds. The module whose look it is declares it when a scene is prepared.
Defined in [the particles design](PARTICLES/DESIGN.md#kinds-and-births).

- **Source** — coined; engines say emitter or effect for a kind together with its source, which are apart here.

Proposed: the planner chose the name.

### Particle birth

One record that says this many particles of a kind leave this place with this velocity on this tick, for a
stable cause ID. A module or a game posts births with the tick, and a particle's whole life follows from its
birth. Not a [cause](#thrown-water), which is what the owning module knows before it makes births. Defined in
[the particles design](PARTICLES/DESIGN.md#kinds-and-births).

- **Source** — the field's term (spawn, birth).

Proposed: the planner chose the name.

### Birth field

Particle births held as a texture on the GPU, with its mapping to the world: a rate and a velocity at each
texel. The provider writes it and `PARTICLES` samples it there, with nothing read back. Defined in
[the particles design](PARTICLES/DESIGN.md#kinds-and-births).

- **Source** — coined, after the water's foam births.

Proposed: the planner chose the name.

### Particle budget

The [quality setting](#quality-setting) of `PARTICLES`: how many of a scene's particles are drawn, from none to
full. A lower budget draws a subset of the same particles and moves no birth. Defined in
[the particles design](PARTICLES/DESIGN.md#the-budget).

- **Source** — the field's term.

Proposed: the planner chose the name.

### Radiance at a hit

What a ray sent by a module's own pass sees: whether it hit, how far, and the light leaving the hit toward the
ray's origin. `RAY-TRACING` provides it and water's reflection by ray calls it. Defined in
[the ray tracing design](RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8).

- **Source** — the field's terms (radiance; hit shading, hit lighting).

Proposed: the planner chose the name.

### Candidate preparation

How a scene contribution prepares its resources for a new scene apart from the state it is drawing with, so
the host can drop the attempt and leave the live scene untouched, or commit it without failure. A scene is
given a ray effect only if every contribution in it supports this. Defined in
[the ray tracing design](RAY-TRACING/DESIGN.md#scene-preparation-and-maps-fallback-wp3).

- **Source** — coined, after two-phase commit's prepare and commit.

Proposed: the planner chose the name.

### Hit table

One record for each ray instance, written with the scene structure each frame: the instance's
[reflection colour](#reflection-colour) and what finds its triangles' normals. The
[radiance at a hit](#radiance-at-a-hit) reads it. Defined in
[the ray tracing design](RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8).

- **Source** — coined; the field's nearest term is a hit group's shader record.

Proposed: the planner chose the name.

### Traced reflection view

A diagnostic picture of a scene made of primary rays from the camera, each shaded by the
[radiance at a hit](#radiance-at-a-hit): what a reflection will be given. Not the traced view, which shows
what the structure holds. Defined in [the ray tracing design](RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8).

- **Source** — coined.

Proposed: the planner chose the name.

### Reflection colour

The one linear colour a ray instance gives to stand for its material where a ray hits it, in place of its
textures. Defined in [the ray tracing design](RAY-TRACING/DESIGN.md#radiance-at-a-hit-wp8).

- **Source** — coined; Unreal's surface cache holds the like for a whole card.

Proposed: the planner chose the name.

### Reflection by ray

Water's reflection of the scene found by tracing a ray from each water pixel, on a device that traces rays:
the upper levels of water's Reflections setting. Called ray-traced reflection in the field. Defined in
[the water design](WATERS/DESIGN.md#reflection-by-ray-wp39).

- **Source** — the field's term is ray-traced reflection; the short form follows this plan's "by ray".

Proposed: the planner chose the name.

### Pass record

The store in which a check command notes each commit it passed on: one entry for a run that exited 0 on a clean
committed tree. A later run of the same command judges only what differs from the nearest such commit. Defined
in [the gate-time design](GATE-TIME/DESIGN.md#the-pass-record-and-a-checkout-that-equals-main-wp39).

- **Source** — coined for the checks' tooling; build systems call the idea a test-result cache.

Proposed: the planner chose the name.

### Held-out test

A test that the main-tier list keeps out of the tier its speed puts it in, for a failure and not for its
length: a binary listed as not run, or a fast test kept in the long tier because it failed under load. Its line
names the open work package that will return it. Called a quarantined test in the field. Defined in
[the gate-time design](GATE-TIME/DESIGN.md#a-test-held-out-of-its-tier-names-the-work-that-returns-it-wp47).

- **Source** — the field's term is quarantined test; "held out" says where the test is and avoids a status word.

Proposed: the planner chose the name.

### Case cut

One long device case replaced by several that together make its assertions, each short enough for one GPU
hold. Its record in the cut list makes the device-case count treat those cases as the one they replaced, so
reshaping a test adds no device case. Defined in
[the gate-time design](GATE-TIME/DESIGN.md#the-cases-of-a-cut-count-as-one-device-case-wp50).

- **Source** — coined for the test tiers; the field's "test splitting" and "sharding" mean dividing a suite across machines.

Proposed: the planner chose the name.

### Panel sitting

One bounded, recorded, attended run on the Mac's built-in panel, opened through `scripts/panel_sitting.py`. It
is the only way a builder's or reviewer's run reaches the built-in panel: the sitting wakes the panel, holds
the display awake for its own length and ends as a **virtual-display lease** does. Not a lease, which keeps a
window off the owner's screen, and not the quiet window, which a sitting may or may not ask for. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#the-built-in-panel-is-for-panel-sittings-only-wp13-to-wp16).

- **Source** — the project's own word since November 2026 for a measurement taken on the built-in panel.

Proposed: the planner gave the existing word one meaning.

### Sitting grant

The lead's or owner's recorded, time-limited permission for a builder or reviewer to open a **panel sitting**.
Only a session the orchestrate script did not start can give one. It wakes and holds nothing itself.

- **Source** — the field's term for a permission given for a purpose and a time.

Proposed: the planner chose the name.

### Display hold

A bounded, watched display-sleep assertion taken through `scripts/background_launch.py` by an unattended run
that needs the display awake but opens no window. It has a **virtual-display lease**'s limit and ends, and no
**run area**. Not a script's own `caffeinate`, which no tracked script may use.

- **Source** — the owner's phrase "display holds" (19 November 2026).

Proposed: the planner chose the name.

### Panel watch

The one per-user process that looks for a display-sleep hold, or a window off the **shared virtual display**,
owned by a builder's, reviewer's or planner's run outside a lease and a **panel sitting**. It reports each
finding and, once the lead turns that on, ends it. Separate from the **display host**.

- **Source** — the field's term is a watchdog; "watch" avoids confusion with the lease helper, which the design
  already calls the lease's watchdog.

Proposed: the planner chose the name.

### Pointer guard

The one per-user process that keeps the owner's mouse pointer off the **shared virtual display**: it places
that display so it meets the owner's screens at a single corner point, and moves a pointer that reaches it back
to the owner's screen. Any **virtual-display lease** starts it while the display is online. Separate from the
**display host** and from the **panel watch**, and it needs no permission. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#whether-the-shared-display-is-needed-and-the-owners-pointer-wp18-and-wp19).

- **Source** — X11's term for a line the pointer cannot cross is a pointer barrier; this one also brings the
  pointer back, so "guard".

Proposed: the planner chose the name.

### Display sleeper

The one per-user process that puts the Mac's display back to sleep when nothing holds it and the owner is
away, instead of leaving it lit until macOS's own timer runs out again after each run's wake or release. It
waits the **sleep margin** (30 seconds with nothing holding the display) and acts only once the owner's last
input is older than the **owner-away time**, which is macOS's own display-sleep time unless a per-user setting
names another. It writes no system setting. Separate from the **display host**, the **pointer guard** and the
**panel watch**. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#the-display-goes-back-to-sleep-when-no-run-needs-it-wp20-to-wp22).

- **Source** — the planner's name; macOS calls the event display sleep.
- **Avoid** — "sleep-back", "display daemon".

Proposed: the planner chose the name, with "sleep margin" and "owner-away time".

### Wake gate

The one per-user lock that every wake of the Mac's built-in panel by a **virtual-display lease** and every
sleep by the **display sleeper** passes through, so no run starts into a panel that is going dark. Leases that
find the panel asleep wait at it for the **gather time** (60 seconds from the first that asked) and start
together on one wake, which is **gathering**. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#the-display-goes-back-to-sleep-when-no-run-needs-it-wp20-to-wp22).

- **Source** — the planner's name. Not a wake lock, which on the web and on Android is a hold that keeps a
  display awake; Chrome's "Video Wake Lock" appears in this Mac's power log under that name.

Proposed: the planner chose the name, with "gathering" and "gather time".

### Lit with no cause

Time in which the Mac's display is on while the system reports display sleep not prevented and no user
activity declared. The night report measures it from the power log, and a night holds when its longest such
stretch is at most the **sleep margin** plus 30 seconds.

- **Source** — the planner's name.

Proposed: the planner chose the name.

### Keyed draw

The deterministic rules profile's random number for a rule: `random_u64(seed, tick, entity, stream)` and the
fraction made from it. The same key gives the same number on every device, in any order and on any thread, and
two keys that differ anywhere are different inputs to the generator. The code and the code review of 12 December
also say "keyed random function". The "folded draw" is the function as it was before `SIM-2D` WP5, kept under a
`folded_` name until WP9 deletes it. Planned by [SIM-2D](SIM-2D/DESIGN.md#the-keyed-draw-takes-every-bit-of-its-key-wp5-to-wp9).

- **Source** — the field's term (counter-based random numbers, Random123).

Proposed: the planner chose "keyed draw" and "folded draw".

### Two-word generator

Philox2x32-10 as published, offered by `thrum-core` under its own name: a 64-bit counter and a 32-bit key give
two 32-bit words. It is for a caller that owns its whole key and fits it in 96 bits, as the game SDK's `Random`
does; a rule with a seed, a tick, an entity and a stream uses the keyed draw.

- **Source** — Random123's name for the generator's shape (2x32).

Proposed: the planner chose the name.

### Shader hook

An optional game-authored WGSL function that customises how a scene shades a sprite (`shade_sprite`) or a 3D
cooked surface (`cooked_surface`) without changing lighting authority, collision or world state. Checked before
play and replaced live over the dev link in a running `dev` session with no Rust rebuild. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#an-agents-change-and-see-loop-wp90-with-wp30-and-wp93).

- **Source** — extends `COOKED-DRAW` and `CREATOR`'s "material hook" to 2D and 3D scenes on the game SDK.

Proposed: the planner chose the name.

### Input trace

The causal account of what became of an input at one committed tick of a replay: which interface control,
frame-function handler or action binding consumed or suppressed it, which rules read it and what each changed in
the world, and what changed on screen between the preceding tick and that tick. Produced by `thrum trace` and
`thrum mcp`'s `trace_input` over [the game SDK's recordings](GAME-SDK/DESIGN.md#tracing-one-input-through-a-replay-wp91-and-wp92).

- **Source** — the field's term (input tracing / causal replay debugging, as in Talos).

Proposed: the planner chose the name.

### Ground selection

The terrain faces one view chose on one recorded frame: for each ground page (a terrain tile's resident geometry,
named by a stable page identity and generation) its level and stitch. The cooked draw submits it and a client pins
the same value to read the ground the viewer sees without a device. Code: `thrum_asset_gpu::ground::GroundSelection`.
Defined by [TERRAIN WP5](TERRAIN/DESIGN.md#the-drawn-ground-wp5).

- **Source** — the field's terms (terrain LOD selection; page as in virtual texturing and terrain streaming).

Proposed: the builder chose the name.

### Stitch

A placement drawn instead of a coarse level's plain placement where a neighbour is drawn finer, carrying that
neighbour's edge samples so the shared edge has no crack. Changing a stitch changes the page's drawn surface
without changing its level.

- **Source** — the field's term (terrain edge stitching).

Proposed: the builder chose the name.

### Drawn sprite

A sprite a frame function draws at a place in the world for one picture, with no entity behind it: an effect,
a decal, a mark over a character. It is this screen's alone and is drawn among the world's sprites. In the
renderer it is a frame row. Defined in
[RENDER-2D's design](RENDER-2D/DESIGN.md#9-what-a-game-reaches-through-the-sdk).

- **Source** — the game SDK's `Draw2d`; other engines call the same thing immediate-mode or custom drawing
  (Godot's `_draw`, MonoGame's `SpriteBatch.Draw`).

Proposed: the planner chose the name.

### Frame cost report

What one submitted frame of a game cost, for an agent: host time by rule and by step, GPU time by pass, sprite
work, uploads and the memory the scene holds, each joined to that frame's session and submission. A
measurement that is missing gives its reason and is never a zero. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#what-a-frame-cost-wp85).

- **Source** — the field's terms (frame timings in RenderDoc; the performance panel in Chrome DevTools).

Proposed: the planner chose the name.

### Identity picture

A second picture of a held frame in which each thing is drawn in a flat code in place of its colour, by the same
GPU pass and with the same coverage and order, so a pixel names what drew it. It comes with a table from each
code to its entity, tile or burst. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#the-layers-of-a-2d-frame-wp79).

- **Source** — the field's term is an ID buffer or picking buffer (Unity's scene picking, RenderDoc's pixel history); "picture" is the game SDK's word for a submitted image.

Proposed: the planner chose "identity picture" over "ID buffer", because it is a submitted picture and no extra render target.

### Reference-only list

The names of the game SDK's public surface that no chapter of the book teaches, each with a reason, kept in the
book's folder. The docs guard accepts a public name that a chapter names or that is on this list, and refuses
an entry that names nothing. Defined in [the game SDK's design](GAME-SDK/DESIGN.md#the-book).

- **Source** — coined for the game SDK's docs guard.

Proposed: the planner chose the name.

### Book

What a game maker reads: the chapters that `docs/sdk/README.md` lists, in order, which stand on their own and
match the SDK of their commit. The installed tool prints it with `thrum docs`, and `llms.txt` and `llms-full.txt`
are generated from it. Defined in [the game SDK's design](GAME-SDK/DESIGN.md#the-book).

- **Source** — the field's term (The Rust Programming Language is "the book").

Proposed: the builder of `GAME-SDK` WP25 wrote the entry for the design's existing word.

### Engine page

A page in the book's folder that teaches engine crates beneath the SDK, such as `water.md`, and so is no chapter:
the contents, `llms.txt` and `llms-full.txt` leave it out and the docs guard lists it. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#the-book).

- **Source** — coined for the game SDK's docs guard.

Proposed: the builder of `GAME-SDK` WP25 chose the name.

### Maturity ledger

The one file that says where each of the engine's capabilities stands, `docs/design/maturity.json`, with its rules
in `docs/design/MATURITY.md`. It keeps implementation, correctness, visuals and device status apart. From
`DEAD-TOOLS` WP7 it holds one [capability row](#capability-row) for each capability and no history. Write "the
ledger" once the full name has been given. Defined in
[DEAD-TOOLS' design](DEAD-TOOLS/DESIGN.md#the-compact-maturity-ledger-wp7).

- **Source** — the name `AGENTS.md` and the designs already use.

Proposed: the planner wrote the entry for the existing word.

### Capability row

One row of the maturity ledger: one thing a game or a contributor can use, with one word for each of its four
statuses, the work packages or commit those rest on, and the open work packages a status waits on. It is not a
row for a work package, a landing or a review. Each row names its responsibility, one of the 32 parts of the
engine that [the engine requirements](../design/ARCHITECTURE-BRIEF.md) list. Write "row" where the ledger is the
subject. Defined in [DEAD-TOOLS' design](DEAD-TOOLS/DESIGN.md#mechanisms-of-the-compact-ledger).

- **Source** — coined for the compact ledger; "capability" is the ledger's own word for what it tracks.

Proposed: the planner chose the name.

### Lit scene

A 2D scene that declares an ambient light. Only a lit scene has a light buffer and draws lights; a scene that
declares none draws and costs what it did before lights existed. Defined in
[RENDER-2D's design](RENDER-2D/DESIGN.md#10-light-and-darkness).

- **Source** — the field's terms (Unity's Sprite-Lit and Sprite-Unlit materials; Godot's unshaded light mode).

Proposed: the planner chose the name.

### Ambient light

The light that falls everywhere in a lit scene, as a colour: what a place shows where no light reaches it. A
dark ambient colour makes a night. It belongs to each screen, as the sky does. Defined in
[RENDER-2D's design](RENDER-2D/DESIGN.md#10-light-and-darkness).

- **Source** — the field's term (Godot's `CanvasModulate` sets it; Unity's global `Light2D`).

Proposed: the planner chose "ambient light" over "canvas modulate" and "global light".

### Light buffer

The image, made again for each picture of a lit scene, that holds the light reaching each place in view: the
ambient light plus every light drawn into it. The sprite pass multiplies what it draws by it. Defined in
[RENDER-2D's design](RENDER-2D/DESIGN.md#10-light-and-darkness).

- **Source** — the field's term is a light texture (Unity's 2D renderer) or a light map; "buffer" because it
  is made again for each picture and never authored.

Proposed: the planner chose "light buffer" over "light texture".

### Unlit

Of a sprite in a lit scene: drawn at its own colours, whatever light reaches it. A flame, a halo and a mark
over a character are unlit. Defined in [RENDER-2D's design](RENDER-2D/DESIGN.md#10-light-and-darkness).

- **Source** — the field's term (Unity's Sprite-Unlit; Godot's unshaded).

Proposed: the planner chose the name.

### Dead zone

A rectangle of the world, centred in a 2D camera's view, in which the followed thing moves without moving the
view. Defined in [the game SDK's design](GAME-SDK/DESIGN.md#the-2d-camera-rig-wp99).

- **Source** — the field's term (Cinemachine's dead zone; Godot calls it the drag margin).

Proposed: the planner chose "dead zone" over "drag margin".

### Look-ahead

How far a 2D camera's view leads the thing it follows, in the direction that thing is moving, given as a time.
Write "the lead" where the camera is the subject. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#the-2d-camera-rig-wp99).

- **Source** — the field's term (Cinemachine's lookahead time).

Proposed: the planner chose the name.

### Backdrop layer

One picture drawn behind a 2D level, which moves across the screen at a fraction of the level's speed, its
parallax: 0 is fixed to the screen and 1 moves with the level. A scene lists its layers from the farthest to
the nearest. Defined in [the game SDK's design](GAME-SDK/DESIGN.md#backdrop-layers-wp102).

- **Source** — the field's terms (Godot's `Parallax2D` and its scroll scale); "backdrop" is the name the game
  SDK's design gave it on 27 November 2026.

Proposed: the planner chose "backdrop layer" over "parallax layer".

### Fade

One colour drawn over the whole screen at an opacity, for one picture, by `ui.fade`. A fade over time, and a
flash, are a frame function setting the opacity from a clock. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#a-fill-over-the-whole-screen-wp101).

- **Source** — the field's term (Unreal's camera fade); the game SDK's design named the call on 27 November 2026.

Proposed: the planner wrote the entry for the design's existing word.

### Particle effect

In a 2D scene: a file of the game's that says what one small sprite is and how many are born, where, how fast
and for how long, with a size and a colour that change over each one's life. A frame function plays it as a
burst, all at once, or as a stream, which goes on for as long as it is asked for. Its particles are for show
and belong to the screen. Not a [particle kind](#particle-kind), which is `PARTICLES`' data for a 3D scene.
Defined in [RENDER-2D's design](RENDER-2D/DESIGN.md#13-particle-effects).

- **Source** — the field's term (Unity's Particle System, Godot's `GPUParticles2D`, Unreal's Niagara effect).

Proposed: the planner chose "particle effect", and "stream" over "emitter", which the glossary gives to a
looping sound.

### Text style

The font, size, colour, opacity, alignment and panel of a piece of interface text or of text drawn in the
world, as one value a game passes with the text. It lasts for the picture that describes it. Defined in
[GAME-UI's design](GAME-UI/DESIGN.md#styled-text-wp7).

- **Source** — the field's terms (Godot's `LabelSettings`, Unity's text styles).

Proposed: the planner chose the name; the game SDK's design used `Style` on 27 November 2026.

### Rigid body

An object whose shape stays fixed as it moves and rotates in 2D or 3D. A static body stays in place,
a kinematic body follows prescribed motion and a dynamic body responds to forces and impulses according
to its mass and inertia. In 2D the game SDK writes a static body `Body2d::fixed()`, because `static`
is a Rust keyword. See [2D dynamics](SIM-2D/DESIGN.md#rigid-bodies-in-2d-wp10-to-wp13) and the
[owner's 3D scope decision](VISION.md#first-class-3d-physics). `SIM-2D`'s older use of "body" for a
circle in its index stands: say "rigid body" for this.

- **Source** — the field's term (Box2D, Godot's `RigidBody2D`, Unity's `Rigidbody2D`).

Proposed: the planner chose the name.

### Local seat

A seat of a game held by a player on this machine, with a device of its own: the keyboard and pointer, or one
gamepad. Several local seats share one screen. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#several-players-on-one-machine-wp112-and-wp113).

- **Source** — the field's terms (Unreal's local player; Unity's player input by device).

Proposed: the planner chose "local seat" over "local player", since a `Player` already names one stay in a seat.

### Pause hold

One player's part in keeping a game paused: their pausing modal is open on their screen. The world keeps
every hold, and a match stays paused while any player has one. Only the modal's closing, or its player
leaving, lets a hold go. It is apart from the pause switch, which `Pause::on()` and `off()` work and any
player who may pause may turn off. Defined in
[the game SDK's design](GAME-SDK/DESIGN.md#a-match-stays-paused-while-any-screen-holds-it-wp114).

- **Source** — the field's term (Unreal's pausers, each of which says whether it may be cleared).

Proposed: the planner chose "hold" over "pauser", since the player is already named by `Player`.

### Global illumination

Light that reaches a surface after leaving another surface, and the sky's light as the surfaces round a point
let it in: why shade has colour and a room is darker than a field. A scene asks for it as off, the
[screen-space bounce](#screen-space-bounce) or the [probe volume](#probe-volume). Often written GI. Defined in
[the lighting design](LIGHTING/DESIGN.md#the-requests-and-how-each-resolves).

- **Source** — the field's term.

Proposed: the planner chose the two levels' names.

### Screen-space bounce

The bounced light a surface takes from surfaces near it that are on screen, found by the same search of the
depth buffer that finds ambient occlusion. It answers the directions a nearby surface blocks, within the
occlusion radius, so it shows as colour near where surfaces meet; light carried across metres is the
[probe volume](#probe-volume)'s. Called
screen-space global illumination or screen-space indirect lighting in the field. Defined in
[the lighting design](LIGHTING/DESIGN.md#the-screen-space-bounce-wp1).

- **Source** — the field's terms are SSGI (Unity) and SSIL (Godot); "bounce" says what a person sees.

Proposed: the planner chose the name.

### Probe volume

Nested grids of points round the camera, each holding the light arriving there from every direction and how
far it sees, lit by a few rays a frame. A surface reads the points round it by position, so light from what is
off screen and the sky's light indoors are right. Defined in
[the lighting design](LIGHTING/DESIGN.md#the-probe-volume-wp2-and-wp5-in-chrome).

- **Source** — the field's terms (irradiance probes; dynamic diffuse global illumination, Majercik and
  others 2019).

Proposed: the planner chose "probe volume" over "irradiance field".

### Ray provider

What answers a module's rays: hardware ray queries, or the [compute tracer](#compute-tracer) where a device
has none. The capability registry selects one, and the same tests hold both. Defined in
[the ray tracing design](RAY-TRACING/DESIGN.md#the-compute-tracer-wp11).

- **Source** — coined, after the frame contract's reconstruction providers.

Proposed: the planner chose the name.

### Compute tracer

Ray tracing done by a compute pass over a bounding-volume hierarchy the engine builds, for a device with no
ray hardware. It answers a batch of rays, never a ray for every pixel. Called software ray tracing in the
field. Defined in [the ray tracing design](RAY-TRACING/DESIGN.md#the-compute-tracer-wp11).

- **Source** — the field's term is software ray tracing; "compute" says where it runs, since both providers
  run on the GPU.

Proposed: the planner chose the name.

### Reflection probe

A point in a scene where the engine captures the surroundings in all six directions for nearby surfaces
to reflect. The [probe volume](#probe-volume) supplies diffuse light instead.

- **Source** — [Unity HDRP](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@14.0/manual/Reflection-Probe.html).

Proposed: the planner chose the field's name.

### Screen-space reflection

A smooth surface's reflection of the scene, taken from the scene's own last picture by following the
reflected ray through its depth. It fades to a local reflection or the sky where the picture cannot supply it. Defined
in [the lighting design](LIGHTING/DESIGN.md#screen-space-reflection-wp4).

- **Source** — the field's term (SSR).

Proposed: the planner chose the field's name.

### Closure

How a surface answers light: the part of the light step a material selects. The first is the
metallic-roughness closure, and the second the [thin translucent](#thin-translucent-surface) one. Defined in
[C08](../design/CONTRACTS.md#c08-light-materials-and-transport--v3-with-e1-and-v4).

- **Source** — the field's term (a shading closure; Unreal calls it a shading model, Unity a material type).

Proposed: the planner chose "closure", which C08 and the render specification already use.

### Thin translucent surface

A surface thin enough that light falling on its far side lights its near side at the same place: a leaf, a
blade of grass, cloth, paper, a sail. A material gives it a transmission amount and colour. Not subsurface
scattering, which is light travelling sideways inside something thick. Defined in
[the lighting design](LIGHTING/DESIGN.md#the-thin-translucent-closure-wp3).

- **Source** — the field's terms (glTF's diffuse transmission; Unreal's Two Sided Foliage).

Proposed: the planner chose the name.

### Transmission map

A texture that says how much of a plant's transmission each part of it has: most through the blade, less
through a vein, none through wood. It scales the amount and colour of a
[thin translucent surface](#thin-translucent-surface). Defined in
[the vegetation design](VEGETATION/DESIGN.md#what-the-game-supplies).

- **Source** — the field's term (glTF's diffuse transmission texture; Unity's transmission map).

Proposed: the planner chose the name.

### Camera chain

The ordered stages that turn a view's reconstructed picture into the one the display shows: depth of field,
motion blur, bloom, then chromatic aberration, vignette and the grade in the display pass. Those last three
are the chain's **lens stage**: text composed into the display pass, with no pass of their own. Called the
post-process stack in the field. Defined in
[the post-process design](POST-PROCESS/DESIGN.md#the-chain-and-its-order).

- **Source** — the field's term is post-processing; "chain" because the order is fixed and each stage reads
  the one before.

Proposed: the planner chose the name.

### Camera effects

The values a game gives for one view with each picture, beside the camera: focus distance and aperture,
shutter angle, bloom, a [grade](#grade), vignette and chromatic aberration. Plain numbers, so a game blends
them itself. Defined in
[the post-process design](POST-PROCESS/DESIGN.md#camera-effects-and-who-sets-them).

- **Source** — the field's terms (Unreal's post process settings, Godot's camera attributes).

Proposed: the planner chose the name.

### Scene-luminance meter

Exposure set from how bright the picture itself is, adapting over a moment as an eye does: the third meter,
beside fixed gain and the incident meter, which measures the light falling on the scene. "Scene meter" for
short. Called auto exposure or eye adaptation in the field. Defined in
[the post-process design](POST-PROCESS/DESIGN.md#the-scene-luminance-meter-wp4).

- **Source** — photography's reflected-light meter; the field's term is auto exposure.

Proposed: the planner chose the name, to sit beside "incident meter".

### Grade

The colour look a game gives its whole picture: one table that maps every scene colour to another, baked from
named controls or supplied by the game. With none, the picture is unchanged. Defined in
[the post-process design](POST-PROCESS/DESIGN.md#the-grade-vignette-and-chromatic-aberration-wp5).

- **Source** — the field's term (colour grading; a LUT is the table).

Proposed: the planner chose "grade" for the thing and keeps "LUT" for its table.

### Physics step

The one function that advances every rigid body of a world by a tick: it finds what touches, solves contacts
and joints, and leaves each body's new place, turn and velocities. A game places it as a rule among its own,
so forces applied before it act in that tick and contacts are read after it. In 2D it is
[SIM-2D's](SIM-2D/DESIGN.md#how-bodies-work), and in 3D [DYNAMICS-3D's](DYNAMICS-3D/DESIGN.md#3-bodies-the-step-and-contacts-wp3-to-wp5).

- **Source** — the field's term (Box2D's `b2World_Step`, Godot's physics step).

Proposed: the planner carried the owner's glossary wording of 20 December 2026 into the designs.

### Joint

A constraint between two rigid bodies that leaves them some ways to move and removes the rest: fixed, ball,
hinge, slider, or swing-and-twist, with limits, a drive and a break threshold. Defined in
[DYNAMICS-3D's design](DYNAMICS-3D/DESIGN.md#5-joints-wp8). A [joint palette](#joint-palette) is a different
thing: the bones of a skin.

- **Source** — the field's term (Jolt's and PhysX's constraints; joints in Box2D, Godot and Unity).

Proposed: the planner chose "joint" over "constraint", which the solver uses for every row it solves.

### Ragdoll rig

A cooked product beside a skeleton that says how the body falls: a simple solid and a share of the mass for
each mapped bone, a limited joint between neighbours, and the pairs that do not collide. Defined in
[ANIMATION's design](ANIMATION/DESIGN.md#11-the-ragdoll-rig-and-the-fall-wp12-and-wp16). The bodies and
joints made from it are DYNAMICS-3D's.

- **Source** — the field's term (ragdoll; Unreal's physics asset).

Proposed: the planner chose "ragdoll rig" for the product, and keeps "ragdoll" for a body while physics holds
its pose.

### Breakable

A model cooked ahead of time into pieces that can come apart: each piece with an identity, a collision shape
and a mass, joined by bonds. Defined in [CONTENT-LOOP's design](CONTENT-LOOP/DESIGN.md#breakable-models-wp25),
and broken by [DYNAMICS-3D](DYNAMICS-3D/DESIGN.md#7-destruction-wp12).

- **Source** — the field's terms are destructible (Unreal's Geometry Collection, NVIDIA Blast).

Proposed: the planner chose "breakable" as the plain word.

### Bond

What joins two pieces of a breakable: the two pieces, the area they share and the strength at which it gives.

- **Source** — the field's term (NVIDIA Blast's bonds).

Proposed: the planner chose the name.

### Deformable

A thing whose shape changes as it moves: a rope, cloth or a soft body, made of particles and the constraints
between them. Defined in [DEFORMABLES' design](DEFORMABLES/DESIGN.md#1-particles-and-constraints-solved-by-position-with-small-steps).
A rigid body's shape does not change.

- **Source** — the field's term (deformable and soft bodies in PhysX and Jolt).

Proposed: the planner chose "deformable" for all three, and keeps "soft body" for the one with volume.

### Shape weight

A named number that moves a set of a mesh's vertices by a stored offset, such as a blink or a smile. Defined
in [ANIMATION's design](ANIMATION/DESIGN.md#12-faces-wp14-and-wp15).

- **Source** — the field's terms are morph target weight (glTF, Unreal) and blend shape (Maya, Unity, ARKit).

Proposed: the planner chose "shape weight", which says what a game sets, over two names that mean the same.

### Corrective

A shape whose weight is worked out from other shape weights, to repair what two shapes do badly together,
such as a smile with an open jaw.

- **Source** — the field's term (corrective shapes; combination shapes).

Proposed: the planner chose the name.

### Face rig

A cooked product beside a head's skeleton and skin: its joint names, its shape weights with the vertices each
moves, its correctives with the weights that drive them, and its clips' channels. Defined in
[ANIMATION's design](ANIMATION/DESIGN.md#12-faces-wp14-and-wp15).

- **Source** — the field's term (ARKit's and Maya's face rigs).

Proposed: the builder of ANIMATION WP14 chose "face rig", beside "ragdoll rig".

### Take

The kept record of one turn of play: its build, rules, content, settings, start state, seed, timed actions,
events, readings and the pictures taken of it, named by the hash of what it holds. Defined in
[PLAY-REVIEW's design](PLAY-REVIEW/DESIGN.md#1-a-take-wp1). A recording is the SDK's record of inputs, which
a take points at.

- **Source** — film's term for one recorded attempt; the brief's "retained take".

Proposed: the planner chose "take" over "retained turn".

### Marker

One short line of plain text that names a moment in a take, with an optional point in the frame. A designer
copies it and pastes it beside their own words, and an agent resolves it through the tool. Defined in
[PLAY-REVIEW's design](PLAY-REVIEW/DESIGN.md#2-a-marker-wp2). Not a mark, which is a moment a clip carries.

- **Source** — the owner: "a copy and paste reference to a point in the simulation".

Proposed: the planner took "marker" from the vision and scope document.

### Variant

A named set of source changes with the takes made under it, so that alternatives can be played and compared
without overwriting source. Defined in [PLAY-REVIEW's design](PLAY-REVIEW/DESIGN.md#4-variants-wp4).

- **Source** — the field's term (A/B variant).

Proposed: the planner chose the name.

### Scenario

Everything that decides one run of a game with no window: the rule set, a seed, a start state, an input plan
or a player, parameter values and a stop condition. Defined in
[PLAYTEST's design](PLAYTEST/DESIGN.md#1-a-scenario-and-a-trial-wp1).

- **Source** — the field's term in simulation testing.

Proposed: the planner chose the name.

### Trial

One run of a scenario, and its result: the game's own metrics at the stop condition, or a failure of the
worker that ran it, which is never counted as a result.

- **Source** — the field's term in experiments.

Proposed: the planner chose "trial" over "run", which the tool already uses for starting a game.

### Command table

The one list the tool's commands and `thrum mcp`'s tools come from. A module adds a command by adding an
entry in its own folder. Defined in [the game SDK's design](GAME-SDK/DESIGN.md#the-tools-command-table-wp119).
A [command](#command) is a different thing: what a player or a tool asks of a running game.

- **Source** — the planner; Cargo and Git find subcommands the same way.

Proposed: the planner chose the name.

### Bake job

One run of the lighting baker: a worker process started for one scene snapshot, which the requester never
waits for. Defined in [LIGHT-BAKING's design](LIGHT-BAKING/DESIGN.md#1-the-worker-is-another-process-and-nothing-joins-it-wp1).

- **Source** — the field's term (a bake; Unreal's Swarm job).

Proposed: the planner chose the name.

### Bake product

What a bake job publishes: directional lightmaps or baked probes, bound to the lighting revision that made
them and carrying a coverage record.

- **Source** — the field's terms (lightmap, baked probes); "product" as CONTENT-LOOP uses it.

Proposed: the planner chose the name.

### Coverage record

The list, carried by a bake product, of which sources' direct and indirect diffuse light it holds for which
receivers. It is what lets the renderer answer each contribution once. Defined in
[LIGHT-BAKING's design](LIGHT-BAKING/DESIGN.md#2-what-a-bake-may-cover-and-the-coverage-record-wp2).

- **Source** — the planner; Unity's mixed lighting modes and Unreal's light mobility make the same split by
  setting.

Proposed: the planner chose the name.

### Lighting revision

The hash of everything a bake read: geometry, transforms, lightmap coordinates, materials, lights,
environment, settings and the solver's version. A bake product is used only while the scene's lighting
revision is the product's.

- **Source** — the planner, after CONTENT-LOOP's cache identity.

Proposed: the planner chose the name.

### Lightmap layout

A second set of coordinates on a static surface in which no two surfaces share a texel, with its atlas. An
optional product made outside the ordinary cook. Defined in
[CONTENT-LOOP's design](CONTENT-LOOP/DESIGN.md#lightmap-layout-wp26).

- **Source** — the field's terms are lightmap UVs and UV2 (Unity, Godot).

Proposed: the planner chose "layout" for the product, which holds the atlas as well as the coordinates.

### Benchmark record

One row for each measured run: what was changed, cold or warm, the device, the scene and a span for each
stage, with the load on the machine beside it. Defined in
[BENCHMARKS' design](BENCHMARKS/DESIGN.md#1-the-record-wp1). A baseline or a tripwire, never a gate.

- **Source** — the planner.

Proposed: the planner chose the name.

### Contact manifold

The small set of shared contact points (up to two in 2D, up to four in 3D) and one outward normal between
two touching shapes or a shape and a primitive of the [fixed collision](#fixed-collision), matched from
tick to tick by feature identities so the solver can warm-start their impulses. A body with a
[compound shape](#compound-shape) or a piece made of many triangles can hold several contact manifolds in
world state while reporting one [contact event](#contact-event) for the interacting partner. Defined in
[DYNAMICS-3D's design](DYNAMICS-3D/DESIGN.md#3-bodies-the-step-and-contacts-wp3-to-wp5).

- **Source** — the field's standard term (Box2D, Jolt, PhysX).

Proposed: the planner chose the field's term ("manifold" where collision is already the subject).

### Compound shape

A rigid body's collision shape made of several simple parts (spheres, capsules or cuboids), each carrying
a stable part identity and a local offset and turn in the body's frame, moving together with one composite
mass, centre of mass and inertia tensor. Defined in
[DYNAMICS-3D's design](DYNAMICS-3D/DESIGN.md#3-bodies-the-step-and-contacts-wp3-to-wp5).

- **Source** — the field's standard term (Jolt's `CompoundShape`, Bullet's `btCompoundShape`, Unity's compound collider).

Proposed: the planner chose the field's term ("compound" or "compound body" for a body carrying one).

### Contact event

What the [physics step](#physics-step) reports to rules for an interacting partner — two bodies, or one
body and one piece of the [fixed collision](#fixed-collision) (reported with `b` as `None` in the game
SDK) — never for an individual part of a [compound shape](#compound-shape) or triangle of a piece:
`Begin` (`Began` in the game SDK) on the pair's first touching tick, `Pressed` on each touching tick of a
non-sensor pair whose total solved normal impulse across the pair exceeds the report threshold, and `End`
(`Ended`) when the pair's last touch separates or an endpoint is removed. Defined in
[SIM-2D's design](SIM-2D/DESIGN.md#how-bodies-work) and
[DYNAMICS-3D's design](DYNAMICS-3D/DESIGN.md#3-bodies-the-step-and-contacts-wp3-to-wp5).

- **Source** — the field's term (Box2D's contact events, Unity's collision and trigger callbacks).

Proposed: the planner chose the name.

### Sampled still

One of the selected paused committed-tick pictures (`older_tick == newer_tick`, `fraction == 1.0`) kept by
an experiment or [take](#take) at chosen offsets such as `[0, 3, 6, 12]`, shown as discrete checkpoints and
never played back as continuous motion. Defined in
[PLAY-REVIEW's design](PLAY-REVIEW/DESIGN.md#3-seeing-it-wp3).

- **Source** — the planner, distinguishing sparse experiment stills from recorded motion takes.

Proposed: the planner chose the name.

### Fixed playback

A [take](#take)'s deterministic one-frame-per-tick motion sequence (`fixed`), recorded by stepping a paused
development session one committed tick per submitted picture over a contiguous span `T_start..=T_end`
(`T_start >= 1`, `older_tick == newer_tick == T`, `fraction == 1.0`, zero omitted ticks). It plays back at
the game's simulated tick rate with no runtime pacing claim, and is distinct from `T2-CAPTURE`'s unpaused
`--capture-fixed` proof-harness flag, which interpolates on an active clock. Defined in
[PLAY-REVIEW's design](PLAY-REVIEW/DESIGN.md#3-seeing-it-wp3).

- **Source** — the brief's "fixed playback" (R3).

Proposed: the planner took the brief's name and narrowed it to paused one-frame-per-tick turn capture.

### Realtime capture

A [take](#take)'s elapsed-time motion sequence (`realtime`), recorded from `T2-CAPTURE`'s submitted-output
tap while the world runs on monotonic host or browser elapsed time, keeping each frame's elapsed timestamp,
`older_tick`, `newer_tick` and interpolation `fraction` alongside the total elapsed span, submitted frame
count and omitted opportunities. Playback holds across real gaps without claiming physical display swaps or
panel refresh. Defined in [PLAY-REVIEW's design](PLAY-REVIEW/DESIGN.md#3-seeing-it-wp3).

- **Source** — `T2-CAPTURE` and the brief's "realtime capture" (R3).

Proposed: the planner carried the name into `PLAY-REVIEW`.

### Camera descriptor

The comparable view parameters stored on a [take](#take)'s frame record beside the view slot name and pixel
extent — in 2D, the camera's world `centre` and `pixels_per_unit`; in 3D, the camera's pose and projection
— used to decide whether two frames share the same framing for a [paired comparison](#paired-comparison).
Defined in [PLAY-REVIEW's design](PLAY-REVIEW/DESIGN.md#3-seeing-it-wp3).

- **Source** — the planner.

Proposed: the planner chose the name.

### Paired comparison

The result of aligning two [takes](#take) at the same turn tick offset and fraction: **Paired** (shown side
by side at equal scale) when both takes supply that offset and fraction with known, matching
[camera descriptors](#camera-descriptor) and pixel extents, and **Unpaired** (never shown as matched
before-and-after stills, with the reason named) whenever a camera parameter or extent differs, camera
parameters are absent, or one take lacks that moment. Defined in
[PLAY-REVIEW's design](PLAY-REVIEW/DESIGN.md#3-seeing-it-wp3).

- **Source** — the brief's "compare matched stills" and "Keep mismatched cameras visibly unpaired" (R3).

Proposed: the planner chose the names (`Paired` and `Unpaired`).

### Canopy drip

Water that an intercepting shelter (such as a tree crown or roof eave) holds in its interception store from
incoming rain and releases onto the receiver below during and after a shower, distinct from unintercepted
throughfall that passes straight through canopy gaps. Defined in
[PUDDLES' design](PUDDLES/DESIGN.md#canopy-and-eave-interception-and-post-shower-drips-wp13).

- **Not:**
  - **Throughfall**: rain that passes directly through gaps in a crown during the shower without being held.
- **Source** — hydrology's canopy interception and leaf drip (Rutter 1971).

Proposed: the planner chose the name for connected weather in PUDDLES, 2026-12-22.

### Overland runoff

Surface water exceeding a patch's infiltration and micro-relief capacity that travels downslope along the
bed's drainage paths at finite overland speed before entering a hollow, water body or boundary sink,
concentrating into swales and rills by drainage area. Defined in
[PUDDLES' design](PUDDLES/DESIGN.md#overland-runoff-down-a-slope-into-pools-wp12).

- **Not:**
  - **River flow**: a solved channel or waterfall chart owned by `RIVERS`.
- **Source** — hydrology's kinematic overland flow (sheet and rill runoff).

Proposed: the planner chose the name for connected weather in PUDDLES, 2026-12-22.

### Moving receiver

A rigid body or vessel (such as a motor launch's deck and cabin) that carries a body-local shelter grid and
surface wetness stores through a world-space precipitation and wind field, evaluating exposure, wetting,
overboard drainage and impacts along the rain's velocity relative to the body while casting a slanted rain
shadow onto water beneath it. Defined in
[PUDDLES' design](PUDDLES/DESIGN.md#moving-receivers-boat-decks-and-open-water-impacts-wp11).

- **Source** — coined for connected weather exchange on moving craft and platforms in PUDDLES.

Proposed: the planner chose the name for connected weather in PUDDLES, 2026-12-22.

### Wet footfall

A bounded, world- or [moving receiver](#moving-receiver)-anchored surface wetness and micro-relief record
stamped where a walker's sole plants, transferring water picked up from pools, [overland runoff](#overland-runoff)
or wet ground onto drier receptive surfaces, or displacing film and pressing tread relief on wet ones, and
evolving under the same local rain and drying step as the surrounding surface. Defined in
[PUDDLES' design](PUDDLES/DESIGN.md#sole-moisture-and-evolving-wet-footfalls-wp14).

- **Source** — game rendering's dynamic footprint and surface-track systems.

Proposed: the planner chose the name for connected weather in PUDDLES, 2026-12-22.

### Sleeping island

A connected group of dynamic [rigid bodies](#rigid-body) joined by touching non-sensor contacts or intact
[joints](#joint) that enters and leaves sleep together. Static bodies, kinematic bodies,
[fixed collision](#fixed-collision) and sensors never bridge two groups, so two stacks standing apart on
the same floor are two sleeping islands. While asleep, an island skips narrow-phase contact and constraint
solving, retains its [contact manifolds](#contact-manifold) and joint warm-start impulses in world state
and emits no [contact events](#contact-event), waking whole in the same tick on an awake touch, a rule's
mutation or `wake` call, or movement or removal of what supports or constrains it. Defined in
[SIM-2D's design](SIM-2D/DESIGN.md#how-bodies-work) and
[DYNAMICS-3D's design](DYNAMICS-3D/DESIGN.md#3-bodies-the-step-and-contacts-wp3-to-wp5).

- **Source** — the field's standard term (Box2D's sleeping islands, Jolt's and PhysX's simulation islands).

Proposed: the planner chose the field's term ("island" where sleep or partitioning is already the subject), 2026-12-22.

### Material stack

An ordered bottom-to-top list of procedural layers — such as weathering, a masked scuff decal and material
wetness — evaluated over a cooked [placement](#placement)'s base surface with typed parameters and per-placement
overrides before C08 lighting, published as one atomic revision at a frame boundary with the prior revision
kept for undo. Defined in [COOKED-DRAW's design](COOKED-DRAW/DESIGN.md#editing-a-layered-material-wp11).

- **Not:**
  - **[Surface layer](#surface-layer)**: a repeating world-scale patch of colour, normal and roughness mixed by
    coverage to form terrain's base surface before a material stack runs.
  - **[Layer (music)](#layer-music)** or collision layer: unrelated sound and physics concepts.
- **Source** — the field's term (Unreal Engine's Material Layers stack, Substance's layer stack).

Proposed: the planner chose "material stack" to keep procedural per-material layers apart from terrain's world-scale surface layers, 2026-12-22.

### First release

What Thrum shows the public first: River Bend, two teaching demos and a short film. Its list, order and date are in
[the north star](NORTH-STAR.md).

- **Source** — the owner's decision of 22 December 2026.

### Kept place

One of the [first release](#first-release)'s 40 places held for a fix nobody can name yet, such as the largest cost a measurement finds.

- **Source** — the north star draft the owner adopted on 22 December 2026.

### Paired timing

Timing two versions of a scene by letting them take turns, frame by frame, so that the machine's other work slows both alike.
The answer is faster or slower when the whole 95% interval of the median paired difference lies beyond what the run can resolve, and
"cannot tell" otherwise. What it can resolve is the far end of the same interval for a version timed against a second copy of
itself. It says which draws faster, and never how steadily frames reach a display. Defined in
[BENCHMARKS' design](BENCHMARKS/DESIGN.md#6-two-versions-in-turns-wp9).

- **Not:** a **[Paired comparison](#paired-comparison)**, which lines up pictures of two takes.
- **Source** — the field's term for a matched-pairs measurement.

Proposed: the planner chose the name, 2026-12-22.

### Porosity

How far a surface's own small parts, such as blades, needles or grains, shadow its reflection. 0 is a closed surface and 1 is loose litter or
grass. Water fills the gaps, so wetting a surface lowers it. Defined in
[LIGHTING's design](LIGHTING/DESIGN.md#porous-ground-and-leaves-wp19).

- **Source** — the soil and rendering literature's word for open space in a material.

Proposed: the planner chose the name, 2026-12-22.

### Ground colour

The one colour a scene gives the land it doesn't draw, which lights shade from below the horizon. Defined in
[ATMOSPHERE's design](ATMOSPHERE/DESIGN.md#the-ground-below-the-horizon-and-ordinary-air-wp33).

- **Source** — the field's term (Unreal's ground albedo on its sky atmosphere).

Proposed: the planner chose the name, 2026-12-22.

### Release page

The page a visitor opens to see a scene: a picture at once, the download's size, a start button, progress, the scene with its
[quality presets](#quality-preset), and a film where the scene can't run. Defined in
[PLATFORM-RUNTIME-WEB's design](PLATFORM-RUNTIME-WEB/DESIGN.md#the-release-page-wp5).

- **Not:** the developer's page of `./dev scene --web`, or the page of an SDK game's **[Export](#export)**.
- **Source** — the north star's word for the page of the [first release](#first-release).

Proposed: the planner chose the name, 2026-12-22.

### Release folder

The files of one scene and its [release page](#release-page), ready for any static host: the Wasm, the scripts, the products and data files it
can fetch, a poster, a film and the list of sizes. Defined in
[PLATFORM-RUNTIME-WEB's design](PLATFORM-RUNTIME-WEB/DESIGN.md#the-release-folder).

- **Source** — coined for the first release.

Proposed: the planner chose the name, 2026-12-22.

### Teaching demo

A small scene for visitors that teaches one thing: two or three controls, a few sentences, and a picture that answers at once. The
[first release](#first-release) has two, Light on a lake and A boat in the water. Defined in
[SHOWCASE's design](SHOWCASE/DESIGN.md#the-two-demos-wp19).

- **Not:** a starter or proving scene, which teaches or tests the engine's own makers.
- **Source** — the north star's "two small teaching demos".

Proposed: the planner chose the entry, 2026-12-22.

### Fallback film

The short silent film a [release page](#release-page) shows where its scene can't run. Each scene's owner supplies its own.

- **Not:** the **[working-loop film](#working-loop-film)**.
- **Source** — the web's word for what a page shows in place of something a browser can't run.

Proposed: the planner chose the name, 2026-12-22.

### Working-loop film

The [first release](#first-release)'s film for makers: a designer marks a moment of play and an agent finds the same frame. Defined in
[SHOWCASE's design](SHOWCASE/DESIGN.md#the-working-loop-film-wp21).

- **Not:** a **[fallback film](#fallback-film)**.
- **Source** — the north star's "short film of the working loop".

Proposed: the planner chose the name, 2026-12-22.

### Source record

One row for one published file: its path and hash, who made it, where it came from, its licence and the notice it requires. Defined in
[SHOWCASE's design](SHOWCASE/DESIGN.md#licences-wp20).

- **Source** — coined for the release's licence check, from "provenance record".

Proposed: the planner chose the name, 2026-12-22.

### Build list and cook list

What a [release folder](#release-folder) was made from. The build list names every file the compiler read for its Wasm. The cook list names the source files
of each cooked product. Defined in [SHOWCASE's design](SHOWCASE/DESIGN.md#licences-wp20).

- **Source** — coined for the release's licence check.

Proposed: the planner chose the names, 2026-12-22.

### Start file

A file of a [release folder](#release-folder) that the scene's first picture waits for: the Wasm, its scripts, the store's files and the data
the scene's owner lists. The [release page](#release-page) states their total size and shows progress through them. A **later file** is one the
scene may fetch as the visitor moves, such as a cell of ground cover. Defined in
[PLATFORM-RUNTIME-WEB's design](PLATFORM-RUNTIME-WEB/DESIGN.md#what-the-visitor-sees).

- **Source** — coined for the first release.

Proposed: the planner chose the names, 2026-12-22.

### Frame thread

A thread the next picture or tick waits on: on the Mac, the main thread, the render thread, the world thread and the query workers a tick
shares its work with. macOS runs each thread at a **class** (its quality of service), and a visible attended window
raises its frame threads' class. Defined in
[the Mac runtime's design](PLATFORM-RUNTIME-MAC/DESIGN.md#the-windows-frame-rate-on-a-busy-mac-wp23).

- **Source** — the planner's name; "class" is Apple's quality-of-service class.
- **Avoid** — "hot thread", "priority thread".

Proposed: the planner chose the name, 2026-12-23.

### Held model

A model a first-person game draws close to the eye, such as a gun or a lantern in the hands. It shares the scene's light and
shadow, and has its own field of view and depth so that a wall can't cut it. Planned in
[the 3D SDK's design](GAME-SDK-3D/DESIGN.md#4-follow-and-sequenced-3d-cameras-wp4-and-wp5-briefs-k1-and-k2).

- **Source** — the field's term is view model, avoided here because "view" already means a camera's picture.

Proposed: the planner chose the name.
