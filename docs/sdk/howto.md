# How do I

Short answers by task. Each names what to use and the chapter that teaches it.
[What is not built](not-built.md) lists what is not there, with what there is instead.
`thrum describe capabilities` answers from both, in your own words.

## Start and run

| I want to | Do this | Chapter |
|---|---|---|
| Read this book offline for my SDK version | `thrum docs`, `thrum docs rules --full`, `thrum docs --full` | [Install Thrum](install.md) |
| Look up a type, an error code or a command | `thrum docs Query`, `thrum docs T0305`, `thrum docs trace` | [Install Thrum](install.md) |
| Find where the book explains something | `thrum docs --search save slots` | [Install Thrum](install.md) |
| See whether Thrum can do something at all | `thrum describe capabilities split screen`, in any words | [What is not built](not-built.md) |
| Read a command's flags, or its result in a script | `thrum check --help`, `thrum check --message-format json` | [When something goes wrong](errors.md) |
| Start a game | `thrum new arena --template 2d`, then `thrum check` and `thrum run` | [Make a game from a template](new.md) |
| Start from a platformer, a crowd or a match | `--template platformer`, `--template top-down` or `--template multiplayer` | [Make a game from a template](new.md) |
| Start a 3D game | `--template 3d`, seen from behind, `--template first-person`, `--template stealth`, with guards to sneak past, or `--template 3d-empty` for a floor and one body | [Make a game from a template](new.md) |
| Run in Chrome or on the iPhone simulator | `thrum run --web` or `thrum run --ios` | [Run on the Mac, in Chrome and on the simulator](run.md) |
| Run without a window and still see pictures | `thrum run --offscreen`, or `thrum shot target/shot.png` for one picture | [Run on the Mac, in Chrome and on the simulator](run.md) |
| Bring changed art and sound into the game with no window | `thrum check --cook` | [Add your first sprite](sprites.md) |
| Check the game without opening a window | `thrum check`, then `cargo test` | [Write your first rule](rules.md), [Test a game with no window](testing.md) |

## Make the game

| I want to | Do this | Chapter |
|---|---|---|
| Draw a sprite | Put a sheet under `assets/`, run the game to cook it, spawn a `Sprite` | [Add your first sprite](sprites.md) |
| Change the world every tick | `scene.rules(..)`, with the function in `src/rules.rs` | [Write your first rule](rules.md) |
| Keep game-wide state | A `Resource`, read with `Res` and changed with `ResMut` | [Write your first rule](rules.md) |
| Run rules only in one part of a round | Declare phases with the `Phase` derive | [Write your first rule](rules.md) |
| Roll dice the same way on every machine | Take `Random` in a named rule | [Write your first rule](rules.md) |
| Read keys, the mouse, a pad or touch | An action map with `#[derive(Actions)]` and `#[bind(..)]` | [Read the player's controls](input.md) |
| Give the game a pause and an options menu | `Scene::pause_menu` | [Make menus and pages](menus.md#give-the-game-its-options-menu) |
| Offer the player a difficulty or another choice of the game's own | `Game::options`, `#[choice]` | [Make menus and pages](menus.md#offer-the-games-own-options) |
| Let the player remap a key | `Scene::pause_menu`, or `Bindings` in a menu of your own | [Read the player's controls](input.md#let-the-player-remap-controls) |
| Send a choice from a menu to the rules | `#[derive(Command)]`, `Outbox` on the screen and `Commands` in a rule | [Read the player's controls](input.md) |
| Make many things of one kind | A `Prefab`, spawned with `Spawn` | [Make things from prefabs](prefabs.md) |
| Attach a thing to another | `Attach` and `Detach`; read the hierarchy with `Family` | [Make things from prefabs](prefabs.md) |
| Build a level from a text map | A `Tilemap` in a content record | [Levels and character moves in 2D](levels.md) |
| Move a character without passing through walls | `Move2d` and its `Moved2d` result | [Levels and character moves in 2D](levels.md) |
| Make a small whole 3D game | `thrum new dale --template 3d`, or piece by piece: a level, a walk, a camera, a Sun and a test | [Put a 3D game together](first3d.md) |
| Draw ground, walls and steps that are solid too | `LevelMut3d::add` with a `Model` | [Levels and character moves in 3D](levels3d.md) |
| Make hills with grass, rock and snow | `Terrain::shaped` and `Soil` in `scene.ground` | [Hills with soils](worlds.md) |
| Make a meadow: taller or shorter grass, dry grass, flowers, or none | `.grass(0.9)`, `.dry`, `.thick` and `.flowers` on a `Soil` | [Let grass stand on it](worlds.md#let-grass-stand-on-it) |
| Put a lake or a river in the ground | `level.pour(Water::lake((0, 60)))`, `Water::river([..])` | [Weather, lakes and rivers](outdoors.md#pour-a-lake) |
| Wade, swim or drift | `level.water(point)`: its height, depth and current | [Weather, lakes and rivers](outdoors.md#wade-swim-and-float) |
| Know what a foot or a wheel stands on | `level.soil_at(point)` | [Hills with soils](worlds.md) |
| Walk the way the player looks | `Aim::walk` with the stick | [Make a 3D scene](scenes3d.md) |
| Walk, jump and climb stairs in 3D | `Move3d` and its `Moved3d` result | [Levels and character moves in 3D](levels3d.md) |
| Send a guard or a crowd somewhere, round walls and one another | `Walker3d` and `walkers3d::step` | [Characters with a mind of their own](minds.md) |
| Have a guard walk a round, see, hear, chase and search | `Walker3d::walk_round`, `Senses3d::sees` and `Walker3d::search` | [A guard who looks and listens](minds.md#a-guard-who-looks-and-listens) |
| Make a noise that guards hear | `Noises3d::make`, and `tell` for a cry that says where somebody is | [A guard who looks and listens](minds.md#a-guard-who-looks-and-listens) |
| Find out why a character does what it does | F1's Minds, or `thrum mcp`'s `minds` | [See what they think](minds.md#see-what-they-think-and-test-it) |
| Ask where one can walk, and how far it is | `Walkable3d::way` | [Characters with a mind of their own](minds.md) |
| Find what is near a point or hit by a shot | `Near`, `Found` and `Swept` | [Levels and character moves in 2D](levels.md) |
| Use numbers that agree on every machine | `Num`, `Vec2` and `Angle` | [Numbers, time and space](numbers.md) |
| Wait a number of seconds in a rule | `Timer`, `Cooldown` and `Seconds` | [Numbers, time and space](numbers.md) |

## Let things fall, roll and bump

| I want to | Do this | Chapter |
|---|---|---|
| Make things fall, roll and bump | `Body3d` or `Body2d` beside a collider, and the step among the scene's rules | [Rigid bodies](bodies.md#give-a-prefab-a-body) |
| Set gravity, or turn it off for one thing | `scene.physics3d(Physics3d::gravity(..))`, `.gravity_scale(0)` | [Rigid bodies](bodies.md#put-the-step-in-a-scene) |
| Push, kick or spin a thing | `Body3d::push`, `impulse`, `push_at` and `set_spin` | [Rigid bodies](bodies.md#move-a-body-from-a-rule) |
| Move a platform, a lift or a door | A `kinematic()` body whose `Transform3d` a rule writes | [Rigid bodies](bodies.md#move-a-body-from-a-rule) |
| Make a floor of ice or a kerb of rubber | `TRACK.friction(0.02)`, `TRACK.bounce(0.8)` where a piece takes its layer | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| Keep a ball on a moving deck | Nothing: it rides. `.rolls_free()` leaves it behind, `floor_velocity()` reads the deck | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| Know what hit what and how hard | `Events<Contact3d>` in a rule after the step | [Rigid bodies](bodies.md#read-a-contact) |
| Know that something came into a zone | A `.sensor()` collider on a fixed body, or `space.touching(zone)` | [Rigid bodies](bodies.md#bodies-in-3d) |
| Make a car and drive it | `Car` beside a `Body3d`, and `car.drive(gas, brake, steer)` | [Drive a car](cars.md) |
| Follow a car with the camera | `Camera3d::chasing_my_character()` | [Drive a car](cars.md#show-it) |
| Read how far a trigger is pulled | A `Pull` field in the action map | [Read the player's controls](input.md) |
| Hang a door, a chain or a hook on a line | `Hinge3d`, `Ball3d` or `Tether3d` beside the body | [Doors, chains and cranes](joints.md) |
| Find what a ray or a line of sight meets | `space.ray(from, to).first_hit()` | [Levels and character moves in 3D](levels3d.md#ask-what-is-near-in-sight-and-underfoot) |

## Show and hear

| I want to | Do this | Chapter |
|---|---|---|
| Show health or a score | A frame function with `Ui` | [Show a game's interface](interface.md) |
| Show the items a player carries | A row or a grid of `ui.slot` | [Show a game's interface](interface.md#show-what-the-player-carries) |
| Put a name or a bar of health over a head | `ui.over(entity, ..)` | [Show a game's interface](interface.md#put-names-over-heads) |
| Show a map in the corner | `ui.map` | [Show a game's interface](interface.md#put-a-map-in-the-corner) |
| Set pictures and words side by side | `ui.row`, `ui.column`, `ui.image` | [Show a game's interface](interface.md#show-pictures-beside-words) |
| Slide, fade or pop something in | `ui.ease`, `ui.arriving` and a box's `.offset`, `.alpha`, `.grown` | [Show a game's interface](interface.md#let-things-move-fade-and-answer) |
| Pause with a menu | `Pause` and `Ui::modal` | [Make menus and pages](menus.md#make-a-menu-of-your-own) |
| Let the player write a name | `ui.field` | [Make menus and pages](menus.md#let-the-player-write-a-name) |
| Show a shop or a long list | `ui.list` with a `ui.tile` for each thing | [Make menus and pages](menus.md#make-a-list-that-scrolls) |
| Offer the player a choice of cards | An `Offer` in a rule, and `Ui::card` on the screen | [Make menus and pages](menus.md#let-the-player-choose-an-upgrade) |
| Show a burst or a flash where something happened | `Draw2d` and `EffectAsset` | [Add effects](effects.md) |
| See a model as the game will show it, and what is wrong with it | `thrum view fox.glb` | [Look at a model](view.md) |
| Show a person who walks, runs and jumps | A `Figure` beside a rigged `Model` | [Make a person walk](figures.md) |
| Give the interface a font, colours and drawn frames | `Game::theme` with a `Theme` | [Show a game's interface](interface.md#choose-how-it-all-looks) |
| Put lamps in a 3D scene | `Light3d` on an entity, and `Shown<Light3d>` for a flicker | [Light a 3D scene](light3d.md) |
| Set the time of day or the haze in 3D | `scene.sky` with `Sky::dusk()`, `Sky::night()` or `.haze(0.4)` | [Light a 3D scene](light3d.md) |
| Hang a course or an island in the sky | `Sky::clear().open()`, or `.over_clouds(-40.0)` for a sea of cloud | [Light a 3D scene](light3d.md#what-is-below) |
| Show smoke, a flash, a tracer or a bullet hole in 3D | `Draw3d::burst` with an effect file | [Make a 3D game feel good](feel.md) |
| Kick the camera for a shot or a landing in 3D | `camera.kick(Kick::up(1.5))` on `Screen<Camera3d>` | [Make a 3D game feel good](feel.md) |
| Make a person or an animal walk | A `Figure` beside its `Model` | [Make a person walk](figures.md) |
| Give somebody a cloak that swings | A mesh called Cloak in the model's file, which becomes a `ClothPart` | [Give somebody a cloak](cloth.md) |
| Stop the world for a moment when a blow lands | `HitStop` in the rule | [Make a 3D game feel good](feel.md) |
| Darken, grain, bend or dazzle the picture | `scene.lens(..)` and `Screen<Lens>` | [Make a 3D game feel good](feel.md) |
| Show a gun or a torch in first person | `Shown<Model>` and `hold_at` | [Make a 3D game feel good](feel.md) |
| Move a number of the screen smoothly | A `Spring` in a `Screen` value | [Make a 3D game feel good](feel.md) |
| Have clouds, wind and a storm that rules set | `scene.weather(Weather::fair())` and `weather.turn_to(..)` | [Weather, lakes and rivers](outdoors.md) |
| Have shaded corners, bounced light, reflections and a gentle glow in 3D | Nothing: `Look::standard()` is what every 3D game has | [Light a 3D scene](light3d.md#the-look) |
| Turn part of a 3D game's look off or up | `Game::look` with a `Look` | [Light a 3D scene](light3d.md) |
| Play a sound when something happens | `PlaySound` from a frame function | [Give a game sound](sound.md) |
| Give a cave or a valley its echo | `scene.acoustics(Acoustics::cave())` | [Give a game sound](sound.md) |
| Make the music follow play | `scene.music(..)` and `Music::layer_volume` | [Give a game sound](sound.md) |

## Keep, test and inspect

| I want to | Do this | Chapter |
|---|---|---|
| Save progress | `#[derive(Save)]` and a `Slot` | [Save progress and replays](saves.md) |
| Record a run and play it back | `thrum run --record run.thrum-rec`, then `thrum run --replay run.thrum-rec` | [Save progress and replays](saves.md) |
| Step a game in a test and press its keys | `game().test()`, `TestGame` and `TestPlayer` | [Test a game with no window](testing.md) |
| Find out whether a setting makes the game easier, or how often a play breaks | `.playtest(..)`, `Playtest` and `thrum playtest` | [Play it a thousand times](testing.md#play-it-a-thousand-times) |
| Change a value while the game runs | `thrum tools` | [Tune a running game](tools.md) |
| Let an agent see and drive the game | `thrum mcp` | [Look into a running game with an agent](agent.md) |
| Let an agent press keys, buttons and a pad, and read the screen | `screen` in `thrum mcp` | [Look into a running game with an agent](agent.md#play-as-a-player-does) |
| Find the names a running game uses | `catalog` in `thrum mcp` | [Look into a running game with an agent](agent.md) |
| Ask what a thing in the picture is, and which line made it | `pixel` in `thrum mcp`, or **Point in the game** in `thrum tools` | [Find out why it did that](why.md#ask-what-a-pixel-is) |
| Find out why a rule did nothing | `thrum trace --live --tick 42`, and read what its queries matched | [Find out why it did that](why.md#trace-a-key-press-or-touch) |
| Find out why a key press did nothing | `thrum trace --live --tick 42 --input key:Space` | [Find out why it did that](why.md#trace-a-key-press-or-touch) |

## Play together and ship

| I want to | Do this | Chapter |
|---|---|---|
| Let several players play one match | `Multiplayer::players(1..=4)` on the game | [Play the same game alone or together](multiplayer.md) |
| Let a second person join with another pad | `.local_players(LocalPlayers::up_to(2))` | [Play together at one screen](together.md) |
| Host a match on my Mac | `thrum run --host`, then join with `thrum run --join <ticket>` | [Play the same game alone or together](multiplayer.md) |
| Invite a friend with a code | `Multiplayer::service` names a match service, and `Session::invite` has the code | [Invite friends to a match](invites.md) |
| Run a match host with no window | `thrum serve --port 47000` | [Ship a game and host its matches](ship.md) |
| Make an app or a web folder | `thrum export --mac`, `thrum export --web` or `thrum export --ios` | [Ship a game and host its matches](ship.md) |
| Understand a refusal | `thrum docs T0305`, with its code | [When something goes wrong](errors.md) |

## Words from other engines

Searching for one, as in `thrum docs --search raycast`, shows its section first.

| Elsewhere | In Thrum | Chapter |
|---|---|---|
| restitution, bounciness, elasticity | `.bounce(b)` on a body or a layer | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| physics material, physic material, surface friction | `LAYER.friction(f).bounce(b)` | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| moving platform, elevator, lift, animatable body | `Body3d::kinematic()` | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| skybox, height fog, void | `Sky::open`, `Sky::over_clouds` | [Light a 3D scene](light3d.md#what-is-below) |
| rigidbody, rigid body, physics body, static body | `Body3d`, `Body2d` | [Rigid bodies](bodies.md#give-a-prefab-a-body) |
| torque, add force, apply force, angular velocity | `Body3d::push_at`, `push`, `set_spin` | [Rigid bodies](bodies.md#move-a-body-from-a-rule) |
| collision, collision event, on collision enter, manifold | `Contact3d`, `Contact2d` | [Rigid bodies](bodies.md#read-a-contact) |
| collider, box collider, sphere collider, capsule collider, compound collider | `Collider3d`, `Collider2d` | [Rigid bodies](bodies.md#give-a-prefab-a-body) |
| gravity, zero gravity, gravity in another direction | `Physics3d::set_gravity`, and `.gravity_scale(share)` for one body | [Rigid bodies](bodies.md) |
| trigger, sensor, trigger zone, overlap event, area3d | `.sensor()` | [Rigid bodies](bodies.md#bodies-in-3d) |
| raycast, ray cast, linecast, spherecast, shapecast, hitscan | `space.ray`, `space.sweep_sphere` | [Levels and character moves in 3D](levels3d.md#ask-what-is-near-in-sight-and-underfoot) |
| character controller, character body, move and slide, kinematic character | `Move3d`, `Space3d::move_shape` | [Levels and character moves in 3D](levels3d.md#move-a-character) |
| hinge, joint, constraint, ball joint, slider joint, slider, fixed joint, distance joint | `Hinge3d`, `Ball3d`, `Slide3d`, `Weld3d`, `Tether3d` | [Doors, chains and cranes](joints.md) |
| car, vehicle, drivable car, VehicleBody3D, wheel collider, suspension, throttle, drift | `Car`, `Pull` | [Drive a car](cars.md) |
| game object, gameobject, node, actor, instantiate | An entity from a `Prefab`, spawned with `Spawn` | [Make things from prefabs](prefabs.md#declare-a-prefab-and-spawn-it) |
| parent, child, scene graph | `Attach`, `Family` | [Make things from prefabs](prefabs.md#attach-and-detach-things) |
| system, script, MonoBehaviour, behaviour script, fixed update | A rule: `scene.rules(..)` | [Write your first rule](rules.md) |
| global, singleton, autoload | A `Resource` | [Write your first rule](rules.md#keep-state-in-components-and-resources) |
| signal, message bus | An `Event` | [Write your first rule](rules.md#tell-later-rules-what-happened) |
| state machine, game state | `#[derive(Phase)]` | [Write your first rule](rules.md#split-a-scene-into-phases) |
| delta time, deltatime, frame time | `tick.dt()` | [Numbers, time and space](numbers.md#measure-time-with-tick-and-seconds) |
| quaternion, euler, rotation | `Angle`, `Rot3` | [Numbers, time and space](numbers.md#turn-with-angle) |
| gamepad, controller, joystick | `Pad` | [Read the player's controls](input.md#support-game-pads) |
| reconnect, disconnect, rejoin, dropped player | `Away`, `PlayerAway`, `PlayerBack` | [Play the same game alone or together](multiplayer.md) |
| peer to peer, P2P, listen server | `thrum run --host`: one player's machine is the host | [Play the same game alone or together](multiplayer.md) |
| couch co-op, local multiplayer, drop-in, second controller | `LocalPlayers`, `LocalSeats` | [Play together at one screen](together.md) |
| hud, canvas, widget, menu | `Ui` | [Show a game's interface](interface.md) |
| full screen, window size, resolution, 4K | `PauseMenu` offers full screen, and a picture has as many pixels as its window | [Make menus and pages](menus.md#give-the-game-its-options-menu) |
| pause menu, settings menu, options screen, preferences, key bindings screen, accessibility | `PauseMenu`, `Options` | [Make menus and pages](menus.md#give-the-game-its-options-menu) |
| checkbox, switch, dropdown, combo box, spinner, volume slider | `ui.toggle`, `ui.choice`, `ui.slider` | [Make menus and pages](menus.md#offer-the-games-own-options) |
| scroll view, scroll rect, list view | `ui.list`; a menu too tall for the picture scrolls by itself | [Make menus and pages](menus.md#make-a-list-that-scrolls) |
| text field, text input, text box, input field, line edit, typing a name, on-screen keyboard, virtual keyboard | `ui.field` | [Make menus and pages](menus.md#let-the-player-write-a-name) |
| hbox, vbox, stack, grid layout, flexbox, layout group, anchor | `ui.row`, `ui.column`, `ui.grid`, `ui.at` | [Show a game's interface](interface.md#show-pictures-beside-words) |
| hotbar, inventory slot, item slot, cooldown | `ui.slot` | [Show a game's interface](interface.md#show-what-the-player-carries) |
| name plate, nameplate, health bar over a head, world space text, world space canvas, Label3D, floating damage number | `ui.over` | [Show a game's interface](interface.md#put-names-over-heads) |
| minimap, radar, waypoint | `ui.map`, `.kept_on_map()`, `.kept_on_screen()` | [Show a game's interface](interface.md#put-a-map-in-the-corner) |
| nine slice, nine patch, 9-slice, stylebox | `Skin` | [Show a game's interface](interface.md#choose-how-it-all-looks) |
| rich text, bold word, inline icon, BBCode, markup | `Words` | [Show a game's interface](interface.md#show-pictures-beside-words) |
| tween, transition, tweening | `ui.ease`, `ui.arriving` | [Show a game's interface](interface.md#let-things-move-fade-and-answer) |
| screen reader, voice over accessibility, VoiceOver, alt text | Words you already wrote, and `.called(..)` for a picture | [Make menus and pages](menus.md#know-what-a-player-who-cant-see-it-hears) |
| directional light, skybox, ambient | `Sky`, whose Sun lights the scene | [Light a 3D scene](light3d.md#the-sky) |
| point light, spot light, spotlight | `Light3d` | [Light a 3D scene](light3d.md#lamps) |
| mesh, primitive, cube, sphere | `Model::cuboid`, `Model::sphere` and the like | [Make a 3D scene](scenes3d.md#shapes-and-materials) |
| material, emissive, emission, glowing material, metal | `Material::matte`, `Material::metal`, `Material::glowing` | [Make a 3D scene](scenes3d.md#shapes-and-materials) |
| playerprefs, persistence, serialize | `#[derive(Save)]` | [Save progress and replays](saves.md#choose-what-a-save-keeps) |
| particle, particle system, GPUParticles3D, CPUParticles2D, Niagara, VFX, spark, smoke, explosion, fire, emitter | `Draw3d::burst` and `Draw3d::emit`, in 2D `Draw2d::burst` | [Make a 3D game feel good](feel.md#show-a-burst-a-stream-and-a-flash-of-light) |
| decal, bullet hole, scorch mark, blood splat | `Draw3d::decal` | [Make a 3D game feel good](feel.md#draw-tracers-trails-and-bullet-holes) |
| trail renderer, tracer, line renderer, beam, laser | `Draw3d::trail`, `Draw3d::tracer`, `Draw3d::line` | [Make a 3D game feel good](feel.md#draw-tracers-trails-and-bullet-holes) |
| ambient occlusion, SSAO, HBAO, contact shade, contact shadow | `Contact`, on in every 3D game | [Light a 3D scene](light3d.md#the-look) |
| global illumination, GI, Lumen, SDFGI, indirect light, bounced light, radiosity | `Look::bounce`, on in every 3D game | [Light a 3D scene](light3d.md#light-that-bounces) |
| reflection, screen space reflection, SSR, reflection probe | `Look::reflections`, on in every 3D game | [Light a 3D scene](light3d.md#the-look) |
| bloom, glow | `Look::bloom`, and `Sprite::glow` in 2D | [Light a 3D scene](light3d.md#the-look) |
| ray tracing, hardware ray tracing, RTX | `Look::standard()` traces bounced light by itself on a Mac that can | [Light a 3D scene](light3d.md#light-that-bounces) |
| anti aliasing, antialiasing, TAA, MSAA, FXAA, MetalFX, DLSS, FSR, upscaling, dynamic resolution | `Edges`, and `Look::gives_way` for what gives way when a device is slow | [Light a 3D scene](light3d.md#when-a-device-cannot-keep-up) |
| tone mapping, auto exposure, eye adaptation | `Look::exposure` | [Light a 3D scene](light3d.md#the-eye) |
| shadow, shadow map, cascaded shadow, shadow casting light | The Sun's and the Moon's by themselves, and `Look::lamp_shadows` for lamps | [Light a 3D scene](light3d.md#lamps) |
| day night cycle, time of day, sunrise, sunset, dusk, night sky, moon, star | `Sky::sun`, `Sky::dusk()` and `Sky::night()`, changed through `Screen<Sky>` | [Light a 3D scene](light3d.md#the-time-of-day) |
| fog, haze, mist, atmosphere, aerial perspective | `Sky::haze` | [Light a 3D scene](light3d.md#the-sky) |
| volumetric cloud, cloud, weather system, wind zone | `Weather` | [Weather, lakes and rivers](outdoors.md#choose-the-weather) |
| water, lake, river, swimming, swim, stream | `Water::lake`, `Water::river`, and `Level3d::water` for a rule | [Weather, lakes and rivers](outdoors.md#pour-a-lake) |
| water quality, water shader, caustics, mirror in water | `Look::water` with a `WaterDetail` | [Weather, lakes and rivers](outdoors.md) |
| terrain, landscape, heightmap, height map, heightfield | `Terrain::shaped`, `Terrain::from_heights` | [Hills with soils](worlds.md) |
| terrain layer, splat map, terrain texture, terrain painting | `Soil`, by slope, height or a painted map | [Hills with soils](worlds.md) |
| grass, meadow, flower | `Soil::grass`, `Soil::flowers` | [Hills with soils](worlds.md#let-grass-stand-on-it) |
| noise, perlin noise, simplex noise, procedural generation, procedural level | `Noise` for a ground, `Random` in a rule that builds with `LevelMut3d` | [Hills with soils](worlds.md#shape-the-ground) |
| random number, RNG, random seed, seeded random, dice | `Random` | [Write your first rule](rules.md#draw-random-numbers) |
| PBR, normal map, roughness map, metallic, glTF, GLB, textured model, model texture, texture | `Model::new` with a `ModelAsset`, drawn with the file's own materials | [Show models from files](models.md#what-a-model-may-have) |
| skeletal animation, skinned mesh, animation clip, animation blending, crossfade | `Model::play` with a `ModelClip` | [Show models from files](models.md#play-a-clip) |
| ladder, climbing, climb a wall | `Figure`, whose `climbing` your rule sets | [Make a person walk](figures.md#jump-ride-and-climb) |
| HDR display, extended dynamic range, EDR | `Look::standard()`: highlights go above white on a Mac screen that can, and nowhere else | [Light a 3D scene](light3d.md#the-look) |
| locomotion, walk cycle, foot placement, foot ik, foot planting, feet on slopes, foot sliding, humanoid | `Figure` | [Make a person walk](figures.md) |
| cloth, cloth simulation, cape, cloak | `ClothPart`, a mesh whose name begins with Cloak | [Give somebody a cloak](cloth.md) |
| navmesh, navigation mesh, NavigationAgent3D, NavMeshAgent, nav agent, pathfinding, crowd, steering | `Walker3d::walk_to`, `Walkable3d::way` | [Characters with a mind of their own](minds.md) |
| enemy AI, NPC, AI perception, line of sight, vision cone, stealth, patrol, guard | `Senses3d::sees` beside a `Walker3d` | [Characters with a mind of their own](minds.md#a-guard-who-looks-and-listens) |
| first person, first person shooter, FPS controller, view model, held weapon | `Camera3d::eyes_of_my_character()`, `ShownModel::hold_at` | [Make a 3D game feel good](feel.md#hold-something-in-first-person) |
| third person, orbit camera, follow camera, spring arm, SpringArm3D, Cinemachine | `Camera3d::orbiting_my_character()`, `Camera3d::following_my_character()` | [Make a 3D scene](scenes3d.md) |
| screen shake, camera shake | `Camera3d::shake`, `Camera2d::shake` | [Make a 3D game feel good](feel.md#kick-the-camera) |
| hit stop, hit pause, freeze frame | `HitStop` | [Make a 3D game feel good](feel.md#stop-for-a-blow) |
| vignette, film grain, chromatic aberration, lens distortion | `Lens` | [Make a 3D game feel good](feel.md#look-through-a-lens) |
| mouse picking, pick an object, click on an object, screen to world, project ray | `Camera3d::ray` with the `Pointer` | [Read the player's controls](input.md#read-the-pointer) |
| tilemap, tile map, TileMapLayer, tileset | `Tilemap`, `Tileset` | [Levels and character moves in 2D](levels.md) |
| z index, sorting layer, draw order, sprite order | `Sprite::layer` | [Add your first sprite](sprites.md) |
| one way platform, jump through platform | `Tileset::one_way` | [Levels and character moves in 2D](levels.md#give-each-glyph-a-meaning) |
| sprite animation, sprite sheet, atlas, flipbook, AnimatedSprite2D, SpriteRenderer | `Sprite` | [Add your first sprite](sprites.md) |
| 2D light, 2D lighting, Light2D, PointLight2D, CanvasModulate | `Light2d`, `Lighting2d` | [Light a scene at night](lights.md) |
| custom shader, fragment shader, sprite shader, WGSL | In 2D `Scene::shader`, with numbers from `ShaderInputs` | [Add effects](effects.md#shade-a-scenes-sprites) |
| rumble, force feedback, controller vibration | `Rumble` | [Read the player's controls](input.md#support-game-pads) |
| touch control, touch screen, virtual joystick, mobile control | `#[bind(Touch::stick())]` | [Read the player's controls](input.md#add-touch-controls) |
| rebinding, rebind, remap, key remapping, input remapping | `Bindings` | [Read the player's controls](input.md#let-the-player-remap-controls) |
| mouse look, mouse capture, pointer lock | `Aim`, `PointerCapture` | [Read the player's controls](input.md#look-up-down-and-around) |
| spatial sound, spatial audio, 3D sound, positional audio, AudioSource, AudioStreamPlayer3D | `Sound` on a thing, `PlaySound::at` | [Give a game sound](sound.md#hear-a-3d-scene) |
| audio occlusion, sound occlusion, muffled sound, low pass filter | `Acoustics`: walls muffle by themselves, and `.muffled(0.7)` says it by hand | [Give a game sound](sound.md#hear-a-3d-scene) |
| reverb, reverb zone, echo | `Acoustics` | [Give a game sound](sound.md#give-a-place-its-echo) |
| music, streamed music, adaptive music, soundtrack, crossfade music | `Music` with a `MusicAsset` | [Give a game sound](sound.md#add-sounds-and-music) |
| netcode, rollback, client prediction, lag compensation, online multiplayer, networking, replication, RPC, NetworkVariable | `Multiplayer::players`, and the rules as they are | [Play the same game alone or together](multiplayer.md) |
| dedicated server, headless server, match host | `thrum serve`, `thrum export --server` | [Ship a game and host its matches](ship.md#try-a-host-with-no-window) |
| join code, party code, invite link | `Session::invite` | [Invite friends to a match](invites.md) |
| save game, save slot, autosave, checkpoint | `Slot`, `Saves::save` | [Save progress and replays](saves.md) |
| replay file, demo recording | `Recording` | [Save progress and replays](saves.md) |
| unit test, headless test, continuous integration, bot, automated playtest, monte carlo | `TestGame`, `Playtest` | [Test a game with no window](testing.md) |
| hot reload, live reload, live coding, play mode | `thrum run` | [Run on the Mac, in Chrome and on the simulator](run.md) |
| screenshot, promotional picture, gameplay film, trailer | `thrum shot frame.png`, or a folder for a film | [Run on the Mac, in Chrome and on the simulator](run.md) |
| profiler, performance, frame rate, slow frame, FPS counter, 60 fps | `thrum tools` | [Tune a running game](tools.md#find-out-what-is-slow) |
| breakpoint, debugger, step through a frame | `thrum trace --live --tick 42`, `thrum mcp` | [Look into a running game with an agent](agent.md) |
| tuning variable, cvar, tweakable, SerializeField, export variable | `#[derive(Settings)]` | [Tune a running game](tools.md) |
| coroutine, wait for seconds, invoke later | `Timer`, `Cooldown` | [Numbers, time and space](numbers.md) |
| ScriptableObject, data asset, data table, JSON file, custom resource | `#[derive(ContentType)]` | [Write your first rule](rules.md#read-records-from-content-files) |
| PackedScene, prefab variant, scene inheritance | `Prefab::variant` | [Make things from prefabs](prefabs.md) |
| set active, object pool, object pooling, disable an entity | `Entities::disable` | [Write your first rule](rules.md) |
| ECS, entity component system | `Entity`, `Component` and `Query` | [Write your first rule](rules.md) |
| turn based, card game, vote, quiz | `Offer`, `Offers` | [Read the player's controls](input.md#deal-each-player-a-hand-of-choices) |
| smooth damp, easing, interpolation | `Spring`, `Num::lerp` | [Make a 3D game feel good](feel.md) |
| progress bar, health bar | `Ui::bar` | [Show a game's interface](interface.md#show-status-over-play) |
| custom font, TTF, label | `Theme::font`, `Ui::text` | [Show a game's interface](interface.md#choose-how-it-all-looks) |
| web build, browser game, HTML5, WASM, WebAssembly, WebGPU, itch.io | `thrum export --web` | [Ship a game and host its matches](ship.md#the-web-folder) |
| iPhone, iPad, iOS, App Store, Xcode | `thrum export --ios` | [Ship a game and host its matches](ship.md#the-xcode-project) |
| macOS app, Mac build | `thrum export --mac` | [Ship a game and host its matches](ship.md#the-mac-app) |
| fullscreen, vsync, 120 Hz, ProMotion, frame rate cap | `PauseMenu`, whose Picture page has them | [Make menus and pages](menus.md#give-the-game-its-options-menu) |
| add-on, addon, plugin, third party library, crate | `cargo add` | [Pin the SDK in your game](manifest.md#use-cargo-as-you-always-do) |
| free assets, 3D models to download, texture library, sound library, AI generated art | `thrum view stump.glb` looks a file over, and the chapter names the places | [Get art and sound](art.md) |

[What is not built](not-built.md)
