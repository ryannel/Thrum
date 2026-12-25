# What is not built

What makers of games look for and Thrum does not have, under the names it has elsewhere, with what there is
instead. [How do I](howto.md) lists what is there. Ask about both at once, in any words:

```sh
thrum describe capabilities split screen
thrum describe capabilities water you can swim in
```

The answer is *yes*, with what to use and a line of code, or *no*, with a row of this page. A check holds this page to
the SDK, so a thing that has been built cannot stay here. A game may [add any crate](manifest.md#use-cargo-as-you-always-do)
for what the engine leaves out. Call it from a frame function: a [rule](multiplayer.md#what-rules-may-not-use) reads no
network, file or clock.

## Worlds and pictures

| Not built | What there is instead | Chapter |
|---|---|---|
| split screen, a viewport for each player, SubViewport | Everybody shares one picture that keeps them in view: `Split::shared()`, `Camera3d::keeping_us_in_view()` | [Play together at one screen](together.md) |
| render texture, render to texture, second camera, picture in picture, minimap, security camera, portal, mirror | One camera a scene. Smooth floors reflect by themselves. Draw a map with `Ui` or, in 2D, `Draw2d` | [Light a 3D scene](light3d.md#the-look) |
| virtual reality, VR, OpenXR, headset, augmented reality, AR, ARKit | Nothing | [Run on the Mac, in Chrome and on the simulator](run.md) |
| depth of field, bokeh, motion blur, lens flare, anamorphic | `Lens` darkens, grains, bends and dazzles the picture | [Make a 3D game feel good](feel.md#look-through-a-lens) |
| colour grading, color grading, LUT, custom post process, post processing shader, fullscreen shader | `Look`, `Sky` and `Lens` set how a 3D picture looks | [Light a 3D scene](light3d.md#the-look) |
| custom shader in 3D, 3D shader, material graph, shader graph, compute shader, vertex shader | In 3D a `Material` and a model's own textures. In 2D `scene.shader(..)` shades the sprites with WGSL of your own | [Add effects](effects.md#shade-a-scenes-sprites) |
| subsurface scattering, skin shader, clear coat, anisotropy, parallax occlusion | Colour, normal, roughness, metal, occlusion and what glows | [Show models from files](models.md#what-a-model-may-have) |
| toon shading, cel shading, outline shader, wireframe | Matte materials and `Look::plain()` | [Light a 3D scene](light3d.md#the-look) |
| glass, transparent material, alpha blended model, refraction | A model's cut-outs are drawn, and what is half transparent comes out solid or as a hole | [Show models from files](models.md#what-a-model-may-have) |
| light shafts, god rays, volumetric light, volumetric fog, fog volume, local fog | `Sky::haze` is the haze of a whole landscape | [Light a 3D scene](light3d.md#the-sky) |
| light baking, lightmap, light probe placement | Nothing to bake: light bounces by itself, also when it moves | [Light a 3D scene](light3d.md#light-that-bounces) |
| automatic LOD, level of detail, mesh simplification, Nanite, virtual geometry, impostors | Every model is drawn whole at any distance, and what is out of the picture is skipped. Bring models light enough | [Show models from files](models.md) |
| multiple scenes, scenes loaded at once, additive scene, open world, world streaming, level streaming, world partition, floating origin | One scene at a time, up to a terrain of 1,024 cells a side. Models are loaded ahead for the scenes that come next | [Hills with soils](worlds.md) |
| voxel, marching cubes, digging terrain, terrain deformation, caves in terrain, planet | A terrain is one height at each point and stands still. Add and remove level pieces while it runs with `LevelMut3d` | [Levels and character moves in 3D](levels3d.md) |
| trees that sway, foliage, forest, woods, SpeedTree, vegetation painting | Grass and flowers on a `Soil`. A tree is a `Model` that stands still | [Hills with soils](worlds.md#let-grass-stand-on-it) |
| falling rain, rain and snow, rain drops, snowfall, falling snow, lightning, thunder, hail, tornado | `Weather::storm()` brings clouds, wind and a number for the rain, which nothing draws. Throw drops with `Draw3d::emit` | [Weather, lakes and rivers](outdoors.md#choose-the-weather) |
| ocean, sea, ocean waves, breaking waves, beach, waterfall, underwater, underwater view, wet ground, puddles | Lakes and rivers with `Water::lake` and `Water::river` | [Weather, lakes and rivers](outdoors.md#pour-a-lake) |
| changing water level, flood, tide, fluid simulation, liquid, pouring liquid | A lake's brim stands still. Pour another by loading the level again | [Weather, lakes and rivers](outdoors.md) |
| sprites in 3D, billboard, 2.5D, 3D text, world space text, name plate, health bar over a head, floating damage number, text in the world | Particles always face the eye. Text and bars stand in the interface, at the picture's edges and in its middle | [Show a game's interface](interface.md#say-what-is-there-and-where) |
| mesh from code, procedural mesh, ArrayMesh, mesh builder, CSG, boolean | Shapes such as `Model::cuboid` and a `Terrain::shaped` ground. Write a mesh of your own to a `.glb` in `assets/` | [Make a 3D scene](scenes3d.md#shapes-and-materials) |
| y sort, depth sorting by foot, shadow in 2D, 2D shadow, LightOccluder2D | `Sprite::layer` sets who is in front. Lamps in 2D pass through everything | [Light a scene at night](lights.md) |
| parallax, parallax background, tilemap layers that scroll apart, isometric tiles, hexagonal tiles, autotile | One plane of square tiles. A frame function may move sprites against the camera | [Levels and character moves in 2D](levels.md) |
| Spine, skeletal animation in 2D, bones in 2D, cutout animation | Frames from a sheet, with parts attached to one another | [Add your first sprite](sprites.md) |

## People, physics and play

| Not built | What there is instead | Chapter |
|---|---|---|
| ragdoll, limp body, active ragdoll | Play a clip of falling, or set a `Body3d` loose in the person's place | [Doors, chains and cranes](joints.md#what-is-not-built) |
| rope, cable, soft body, jelly, squash physics, spring bones, hair physics | `Tether3d` holds a thing within a length, short links with `Ball3d` make a chain, and a cloak swings | [Doors, chains and cranes](joints.md) |
| destruction, destructible mesh, fracture, breakable walls, shatter | Joints that break, or a rule that puts pieces in the place of the whole | [Doors, chains and cranes](joints.md) |
| joint in 2D, HingeJoint2D, hinge 2D, PinJoint2D, spring 2D, rope 2D, vehicle in 2D, car 2D | Joints and cars are 3D. In 2D a rule moves the parts | [Rigid bodies](bodies.md#what-is-not-built) |
| mesh collider, trimesh, convex hull, convex decomposition, collider from mesh | A file's model is solid as the box around it. Build a closer shape with `Collider3d::compound` | [Rigid bodies](bodies.md#bodies-in-3d) |
| particle collision, particles that collide | Particles pass through everything. A `Body3d` for each piece that must land | [Make a 3D game feel good](feel.md#show-a-burst-a-stream-and-a-flash-of-light) |
| collision matrix, collision mask, collision layers between bodies, ignore collision | Every body meets every other. A query, a sensor and a character's move pick their layers | [Rigid bodies](bodies.md#what-is-not-built) |
| buoyancy, floating body, boat, sailing ship | `level.water(point)` gives a rule the height, depth and current to push a body with | [Weather, lakes and rivers](outdoors.md#wade-swim-and-float) |
| aircraft, airplane, aeroplane, plane physics, aerodynamics, helicopter, hovercraft, drone, flight model | Push a `Body3d` from a rule | [Rigid bodies](bodies.md#move-a-body-from-a-rule) |
| motorbike, bicycle, tank tracks, train | A `Car` has four wheels | [Drive a car](cars.md) |
| inverse kinematics, IK, IK chain, two bone IK, look at bone, hand IK, aim offset | A `Figure` plants its feet on slopes and steps by itself. Hands, eyes and other limbs follow the clip | [Make a person walk](figures.md) |
| animation graph, blend tree, animation layer, upper body mask, animation state machine, additive animation, animator controller | A `Figure` blends standing, walking and running by itself. A rule plays one clip at a time, blended out of the last | [Make a person walk](figures.md) |
| animation event, animation notify, root motion, motion matching, retargeting editor, animation retargeting | Read `Model::finished` or a `Timer` in a rule, which moves the person. A figure borrows clips from another file with the same bones | [Make a person walk](figures.md#borrow-motion-from-another-file) |
| facial animation, lip sync, blend shape, morph target, shape key | Joints in the head | [Show models from files](models.md#what-a-model-may-have) |
| character creator, body builder, avatar customisation | Models from files | [Get art and sound](art.md) |
| behaviour tree, behavior tree, GOAP, utility AI, planner, StateTree | `Walker3d` and `Senses3d` for walking and noticing, and an enum in a component for what somebody is doing | [Characters with a mind of their own](minds.md) |
| navigation in 2D, NavigationAgent2D, pathfinding in 2D, AStarGrid2D, flow field, flocking, boids | Walkers are 3D. In 2D a rule steers with `Space2d` queries | [Levels and character moves in 2D](levels.md#find-things-near-a-point) |
| nav link, ladder for characters, doors for characters, cover system | Walkers walk, climb steps and go round. They use no ladder and open no door | [Characters with a mind of their own](minds.md) |
| slow motion, time scale, bullet time, rewind time, time travel | `HitStop` holds the world for a moment, and rules may scale their own speeds | [Make a 3D game feel good](feel.md#stop-for-a-blow) |
| fog of war, unit selection, select units, building placement | Components, and rules that ask `Space3d` what is near | [Levels and character moves in 3D](levels3d.md#ask-what-is-near-in-sight-and-underfoot) |
| coyote time, jump buffering, double jump, wall jump, dash | A rule of your own beside the move, with a `Cooldown` or a count in a component | [Numbers, time and space](numbers.md#measure-time-with-tick-and-seconds) |
| inventory, quest system, ability system, crafting, stats system, loot table | Components, resources and records in content files, with rules of your own | [Write your first rule](rules.md#read-records-from-content-files) |

## Words, screens and sound

| Not built | What there is instead | Chapter |
|---|---|---|
| dialogue system, dialog, conversation, branching story, branching conversation, Yarn Spinner, Ink script | Lines in content files, shown with `ui.text`, and choices with an `Offer` | [Show a game's interface](interface.md) |
| localization, localisation, translated text, translate the game, string table, i18n, multiple languages | A `#[choice]` of language in the game's options, and text you pick by it | [Show a game's interface](interface.md#offer-the-games-own-options) |
| text field, text input, text box, typing a name, chat, text chat, on-screen keyboard | Buttons, cards, sliders, toggles and choices | [Show a game's interface](interface.md#make-a-menu-of-your-own) |
| right to left text, Arabic, Hebrew, emoji | The font has Latin, Greek and Cyrillic. Bring a font for another script that is read from left to right | [Show a game's interface](interface.md) |
| rich text, bold word, inline icon, BBCode, Markdown | One `Style` a line | [Show a game's interface](interface.md#style-a-line-and-fade-it-in) |
| drag and drop, box select, tooltip, tab view, tree view, grid layout, flexbox, custom widget, image in the interface | Texts, bars, buttons and cards in nine places of the screen and in pages | [Show a game's interface](interface.md#say-what-is-there-and-where) |
| custom cursor, mouse cursor picture | In 2D draw a sprite where the `Pointer` is | [Read the player's controls](input.md#read-the-pointer) |
| screen reader, text to speech, voice over accessibility | Text size, less shaking and flashing, held buttons that toggle, and remapped controls: `Accessibility` | [Show a game's interface](interface.md#give-the-game-its-options-menu) |
| timeline, cutscene, sequencer, cinematic, AnimationPlayer, tween, keyframes | A phase with a clock moves the camera and people: `PhaseClock`, `Camera3d::ease_to`, `Spring` | [Write your first rule](rules.md#split-a-scene-into-phases) |
| video, movie player, cutscene video, GIF, VideoStreamPlayer | Nothing plays a film inside a game | [Run on the Mac, in Chrome and on the simulator](run.md) |
| photo mode, screenshot by the player, replay camera, kill cam | `thrum shot frame.png` takes pictures and films for the maker | [Run on the Mac, in Chrome and on the simulator](run.md) |
| synthesizer, generated sound, audio effect bus, equalizer, compressor, sidechain, FMOD, Wwise | Recorded sounds, layers of music, a volume each for effects and music, muffling and the echo of a place | [Give a game sound](sound.md) |
| MP3, FLAC, AAC, MIDI | `.wav` and `.ogg` | [Give a game sound](sound.md#add-sounds-and-music) |
| microphone, voice input, speech recognition, webcam | Nothing | [Read the player's controls](input.md) |
| gyro, tilt, motion controls, accelerometer, pinch, swipe, gesture, stylus, phone vibration | Taps, drags, sticks and buttons on a touch screen, and a pad's rumble | [Read the player's controls](input.md#add-touch-controls) |

## Online, shops and players

| Not built | What there is instead | Chapter |
|---|---|---|
| matchmaking, ranked, skill rating, server browser, lobby list, public lobby | Friends join by an invite code or a link | [Invite friends to a match](invites.md) |
| hosted servers, game server hosting, cloud hosting, relay as a service | `thrum export --server` makes a host for a machine of yours | [Ship a game and host its matches](ship.md#host-matches-for-your-players) |
| host migration, spectator, massively multiplayer, MMO, persistent world | A match lasts as long as its host, and everybody in it plays | [Play the same game alone or together](multiplayer.md) |
| voice chat, VoIP | Nothing | [Invite friends to a match](invites.md) |
| Steam, Steamworks, achievements, trophies, Game Center, leaderboard, high score table online, cloud save, friends list, rich presence | Progress in a `Slot` on the player's own machine | [Save progress and replays](saves.md) |
| in-app purchase, microtransaction, advert, ads, analytics, telemetry | Nothing | [Ship a game and host its matches](ship.md) |
| crash report, crash handler, error reporting from players | The game's error goes to its standard error and is not kept | [When something goes wrong](errors.md) |
| HTTP request, REST API, web request, WebSocket, UnityWebRequest, fetch a URL, raw socket | A crate of your own, from a frame function. A page refuses crates that bring a `wasm-bindgen` | [Pin the SDK in your game](manifest.md#use-cargo-as-you-always-do) |
| database, SQL, SQLite | A `Slot` keeps what `#[derive(Save)]` names | [Save progress and replays](saves.md) |
| date and time, wall clock, daily reward | Rules know the game's own ticks and nothing of the day | [Numbers, time and space](numbers.md#measure-time-with-tick-and-seconds) |
| anti cheat, cheat detection | The host runs the rules, so a player sends only what they press | [Play the same game alone or together](multiplayer.md) |
| hidden information kept from a client, server-side secrets, wallhack protection, interest management | Each machine holds the whole world, and your picture leaves out what a player may not see | [Play the same game alone or together](multiplayer.md#what-every-guest-can-see) |
| mods, modding, user scripts, Steam Workshop, DLC, patching, asset bundle | An export is one sealed game | [Ship a game and host its matches](ship.md) |

## Machines and stores

| Not built | What there is instead | Chapter |
|---|---|---|
| export to Windows, Windows game, Windows build, Windows support, PC game, exe, DirectX | A page plays in Chrome on Windows: `thrum export --web` | [Ship a game and host its matches](ship.md) |
| export to Linux, Linux game, Linux build, Linux support, Steam Deck, Proton | A page, or a match host without a window: `thrum export --server` | [Ship a game and host its matches](ship.md) |
| export to Android, Android, APK, Google Play | A page: `thrum export --web` | [Ship a game and host its matches](ship.md) |
| console, Nintendo Switch, PlayStation, Xbox, Apple TV, tvOS, visionOS, Vision Pro | Nothing | [Ship a game and host its matches](ship.md) |
| Intel Mac, making games on Windows, making games on Linux | A Mac with Apple silicon | [Install Thrum](install.md) |
| Safari, Firefox, mobile browser | Chrome on a Mac is the browser that pages are checked in. Nobody has tried these | [Ship a game and host its matches](ship.md#the-web-folder) |
| WebGL, browser without WebGPU | The page says that the browser has no WebGPU | [Ship a game and host its matches](ship.md#the-web-folder) |
| app icon, signing, notarisation, notarize, installer, dmg, store upload | An ad-hoc signature. Sign and notarise the app with Apple's own tools | [Ship a game and host its matches](ship.md#the-mac-app) |

## Making a game

| Not built | What there is instead | Chapter |
|---|---|---|
| visual editor, scene editor, level editor, editor window, inspector window, gizmo, prefab editor | Levels are text and Rust, and a saved change shows in the running game. `thrum tools` reads and changes it | [Tune a running game](tools.md) |
| visual scripting, Blueprint, node graph, Lua, CSharp, GDScript, Python scripting, JavaScript | Rust, whose saved rules are in the running game about a second later | [Write your first rule](rules.md) |
| undo, redo | A paused game goes back to a marked tick: `time` with `mark` and `rewind`. Git keeps your files | [Look into a running game with an agent](agent.md) |
| printing from a rule, println, debug log, console log, log a message, Debug.Log | `thrum trace --live --tick 42` lists every rule of a tick with what it read and changed | [Find out why it did that](why.md) |
| show colliders, collision debug view, physics debugger, debug draw in a rule | `picture` with `show` draws joints, contacts and wheels, and a trace lists what a rule changed | [Find out why it did that](why.md) |
| FBX, OBJ, USD, Collada, Blender file, Alembic, OpenVDB | `.glb` or `.gltf`. Blender and the other tools write it | [Show models from files](models.md) |
| Tiled, LDtk, TMX, Aseprite file, Texture Packer | Levels as rows of characters, and PNG sheets with a small text file | [Levels and character moves in 2D](levels.md#write-a-level-as-a-content-record) |
| asset store, asset library, marketplace, package manager for assets | Files you put in `assets/`. A chapter names where to get them | [Get art and sound](art.md) |

[When something goes wrong](errors.md)
