# How do I

Short answers by task. Each names what to use and the chapter that teaches it.

## Start and run

| I want to | Do this | Chapter |
|---|---|---|
| Read this book offline for my SDK version | `thrum docs`, `thrum docs rules --full`, `thrum docs --full` | [Install Thrum](install.md) |
| Look up a type, an error code or a command | `thrum docs Query`, `thrum docs T0305`, `thrum docs trace` | [Install Thrum](install.md) |
| Find where the book explains something | `thrum docs --search save slots` | [Install Thrum](install.md) |
| See whether Thrum can do something at all | `thrum describe capabilities` | [Look into a running game with an agent](agent.md) |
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
| Change the world every tick | Write a rule in `src/rules.rs` and add it to the scene | [Write your first rule](rules.md) |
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
| Make a small whole 3D game | A level, a walk, a camera, a Sun and a test | [Put a 3D game together](first3d.md) |
| Draw ground, walls and steps that are solid too | `LevelMut3d::add` with a `Model` | [Levels and character moves in 3D](levels3d.md) |
| Make hills with grass, rock and snow | `Terrain::shaped` and `Soil` in `scene.ground` | [Hills with soils](worlds.md) |
| Make a meadow: taller or shorter grass, dry grass, flowers, or none | `.grass(0.9)`, `.dry`, `.thick` and `.flowers` on a `Soil` | [Let grass stand on it](worlds.md#let-grass-stand-on-it) |
| Put a lake or a river in the ground | `level.pour(Water::lake((0, 60)))`, `Water::river([..])` | [Weather, lakes and rivers](outdoors.md#pour-a-lake) |
| Wade, swim or drift | `level.water(point)`: its height, depth and current | [Weather, lakes and rivers](outdoors.md#wade-swim-and-float) |
| Know what a foot or a wheel stands on | `level.soil_at(point)` | [Hills with soils](worlds.md) |
| Walk the way the player looks | `Aim::walk` with the stick | [Make a 3D scene](scenes3d.md) |
| Walk, jump and climb stairs in 3D | `Move3d` and its `Moved3d` result | [Levels and character moves in 3D](levels3d.md) |
| Send a guard or a crowd somewhere, round walls and one another | `Walker3d` and `walkers3d::step` | [Characters with a mind of their own](minds.md) |
| Have a guard walk a round, see, hear, chase and search | `Senses3d`, `walk_round` and `search` | [A guard who looks and listens](minds.md#a-guard-who-looks-and-listens) |
| Make a noise that guards hear | `Noises3d::make`, and `tell` for a cry that says where somebody is | [A guard who looks and listens](minds.md#a-guard-who-looks-and-listens) |
| Find out why a character does what it does | F1's Minds, or `thrum mcp`'s `minds` | [See what they think](minds.md#see-what-they-think-and-test-it) |
| Ask where one can walk, and how far it is | `Walkable3d` | [Characters with a mind of their own](minds.md) |
| Find what is near a point or hit by a shot | `Near`, `Found` and `Swept` | [Levels and character moves in 2D](levels.md) |
| Use numbers that agree on every machine | `Num`, `Vec2` and `Angle` | [Numbers, time and space](numbers.md) |
| Wait a number of seconds in a rule | `Timer`, `Cooldown` and `Seconds` | [Numbers, time and space](numbers.md) |

## Let things fall, roll and bump

| I want to | Do this | Chapter |
|---|---|---|
| Make things fall, roll and bump | `Body3d` or `Body2d` beside a collider, and the step among the scene's rules | [Rigid bodies](bodies.md#give-a-prefab-a-body) |
| Set gravity, or turn it off for one thing | `scene.physics3d(Physics3d::gravity(..))`, `.gravity_scale(0)` | [Rigid bodies](bodies.md#put-the-step-in-a-scene) |
| Push, kick or spin a thing | `push`, `impulse`, `push_at` and `set_spin` on its body | [Rigid bodies](bodies.md#move-a-body-from-a-rule) |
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
| Pause with a menu | A local action and a modal | [Make menus and pages](menus.md#make-a-menu-of-your-own) |
| Let the player write a name | `ui.field` | [Make menus and pages](menus.md#let-the-player-write-a-name) |
| Show a shop or a long list | `ui.list` with a `ui.tile` for each thing | [Make menus and pages](menus.md#make-a-list-that-scrolls) |
| Offer the player a choice of cards | An offer | [Make menus and pages](menus.md#let-the-player-choose-an-upgrade) |
| Show a burst or a flash where something happened | `Draw2d` and `EffectAsset` | [Add effects](effects.md) |
| See a model as the game will show it, and what is wrong with it | `thrum view fox.glb` | [Look at a model](view.md) |
| Show a person who walks, runs and jumps | A `Figure` beside a rigged `Model` | [Make a person walk](figures.md) |
| Give the interface a font, colours and drawn frames | `Game::theme` with a `Theme` | [Show a game's interface](interface.md#choose-how-it-all-looks) |
| Put lamps in a 3D scene | `Light3d` on an entity, and `Shown<Light3d>` for a flicker | [Light a 3D scene](light3d.md) |
| Set the time of day or the haze in 3D | `scene.sky` with `Sky::dusk()`, `Sky::night()` or `.haze(0.4)` | [Light a 3D scene](light3d.md) |
| Hang a course or an island in the sky | `Sky::clear().open()`, or `.over_clouds(-40.0)` for a sea of cloud | [Light a 3D scene](light3d.md#what-is-below) |
| Show smoke, a flash, a tracer or a bullet hole in 3D | `Draw3d` and an `Effect3d` file | [Make a 3D game feel good](feel.md) |
| Kick the camera for a shot or a landing in 3D | `camera.kick(Kick::up(1.5))` on `Screen<Camera3d>` | [Make a 3D game feel good](feel.md) |
| Make a person or an animal walk | A `Figure` beside its `Model` | [Make a person walk](figures.md) |
| Give somebody a cloak that swings | A mesh called Cloak in the model's file | [Give somebody a cloak](cloth.md) |
| Stop the world for a moment when a blow lands | `HitStop` in the rule | [Make a 3D game feel good](feel.md) |
| Darken, grain, bend or dazzle the picture | `scene.lens(..)` and `Screen<Lens>` | [Make a 3D game feel good](feel.md) |
| Show a gun or a torch in first person | `Shown<Model>` and `hold_at` | [Make a 3D game feel good](feel.md) |
| Move a number of the screen smoothly | A `Spring` in a `Screen` value | [Make a 3D game feel good](feel.md) |
| Turn part of a 3D game's look off or up | `Game::look` with a `Look` | [Light a 3D scene](light3d.md) |
| Play a sound when something happens | `PlaySound` from a frame function | [Give a game sound](sound.md) |
| Give a cave or a valley its echo | `scene.acoustics(Acoustics::cave())` | [Give a game sound](sound.md) |
| Make the music follow play | Music layers | [Give a game sound](sound.md) |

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
| Find out why a rule did nothing | `thrum trace --live --tick 42`, and read what its queries matched | [Look into a running game with an agent](agent.md) |
| Find out why a key press did nothing | `thrum trace --live --tick 42 --input key:Space` | [Look into a running game with an agent](agent.md) |

## Play together and ship

| I want to | Do this | Chapter |
|---|---|---|
| Let several players play one match | `Multiplayer::players(1..=4)` on the game | [Play the same game alone or together](multiplayer.md) |
| Let a second person join with another pad | `.local_players(LocalPlayers::up_to(2))` | [Play together at one screen](together.md) |
| Host a match on my Mac | `thrum run --host`, then join with `thrum run --join <ticket>` | [Play the same game alone or together](multiplayer.md) |
| Invite a friend with a code | A match service and its invite codes | [Invite friends to a match](invites.md) |
| Run a match host with no window | `thrum serve --port 47000` | [Ship a game and host its matches](ship.md) |
| Make an app or a web folder | `thrum export --mac`, `thrum export --web` or `thrum export --ios` | [Ship a game and host its matches](ship.md) |
| Understand a refusal | Find its code | [When something goes wrong](errors.md) |

## Words from other engines

Searching for one, as in `thrum docs --search raycast`, shows its section first.

| Elsewhere | In Thrum | Chapter |
|---|---|---|
| restitution, bounciness, elasticity | `.bounce(b)` on a body or a layer | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| physics material, physic material, surface friction | `LAYER.friction(f).bounce(b)` | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| moving platform, animatable body | `Body3d::kinematic()` | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| skybox, height fog, void | `Sky::open`, `Sky::over_clouds` | [Light a 3D scene](light3d.md#what-is-below) |
| rigidbody, rigid body, physics body, static body | `Body3d`, `Body2d` | [Rigid bodies](bodies.md#give-a-prefab-a-body) |
| torque, add force, apply force, angular velocity | `push_at`, `push`, `set_spin` | [Rigid bodies](bodies.md#move-a-body-from-a-rule) |
| collision, collision event, on collision enter, manifold | `Contact3d`, `Contact2d` | [Rigid bodies](bodies.md#read-a-contact) |
| trigger, trigger zone, overlap event, area3d | `.sensor()` | [Rigid bodies](bodies.md#bodies-in-3d) |
| raycast, ray cast, linecast, spherecast, shapecast, hitscan | `space.ray`, `space.sweep_sphere` | [Levels and character moves in 3D](levels3d.md#ask-what-is-near-in-sight-and-underfoot) |
| character controller, character body, move and slide, kinematic character | `move_shape` | [Levels and character moves in 3D](levels3d.md#move-a-character) |
| hinge, joint, constraint, ball joint, slider joint, slider, fixed joint, distance joint | `Hinge3d`, `Ball3d`, `Slide3d`, `Weld3d`, `Tether3d` | [Doors, chains and cranes](joints.md) |
| ragdoll | Not built | [Doors, chains and cranes](joints.md#what-is-not-built) |
| vehicle, wheel collider, suspension, throttle, drift | `Car`, `Pull` | [Drive a car](cars.md) |
| game object, gameobject, node, actor, instantiate | An entity from a `Prefab`, spawned with `Spawn` | [Make things from prefabs](prefabs.md#declare-a-prefab-and-spawn-it) |
| parent, child, scene graph | `Attach`, `Family` | [Make things from prefabs](prefabs.md#attach-and-detach-things) |
| system, script, monobehaviour, fixed update | A rule | [Write your first rule](rules.md) |
| global, singleton, autoload | A `Resource` | [Write your first rule](rules.md#keep-state-in-components-and-resources) |
| signal, message bus | An `Event` | [Write your first rule](rules.md#tell-later-rules-what-happened) |
| state machine, game state | Phases | [Write your first rule](rules.md#split-a-scene-into-phases) |
| delta time, deltatime, frame time | `tick.dt()` | [Numbers, time and space](numbers.md#measure-time-with-tick-and-seconds) |
| quaternion, euler, rotation | `Angle`, `Turn` | [Numbers, time and space](numbers.md#turn-with-angle) |
| gamepad, controller, joystick | `Pad` | [Read the player's controls](input.md#support-game-pads) |
| couch co-op, local multiplayer, drop-in, second controller | `LocalPlayers`, `LocalSeats` | [Play together at one screen](together.md) |
| hud, canvas, widget, menu | `Ui` | [Show a game's interface](interface.md) |
| pause menu, settings menu, options screen, preferences, key bindings screen, accessibility | `PauseMenu`, `Options` | [Make menus and pages](menus.md#give-the-game-its-options-menu) |
| checkbox, switch, dropdown, combo box, spinner, volume slider | `ui.toggle`, `ui.choice`, `ui.slider` | [Make menus and pages](menus.md#offer-the-games-own-options) |
| scroll view, scroll rect, list view | `ui.list`; a menu too tall for the picture scrolls by itself | [Make menus and pages](menus.md#make-a-list-that-scrolls) |
| text input, input field, line edit, on-screen keyboard, virtual keyboard | `ui.field` | [Make menus and pages](menus.md#let-the-player-write-a-name) |
| hbox, vbox, stack, grid container, layout group, anchor | `ui.row`, `ui.column`, `ui.grid`, `ui.at` | [Show a game's interface](interface.md#show-pictures-beside-words) |
| hotbar, inventory slot, item slot, cooldown | `ui.slot` | [Show a game's interface](interface.md#show-what-the-player-carries) |
| nameplate, billboard, world space canvas, label3d, floating text, damage number | `ui.over` | [Show a game's interface](interface.md#put-names-over-heads) |
| minimap, radar, waypoint | `ui.map`, `.kept_on_map()`, `.kept_on_screen()` | [Show a game's interface](interface.md#put-a-map-in-the-corner) |
| nine slice, nine patch, 9-slice, stylebox | `Skin` | [Show a game's interface](interface.md#choose-how-it-all-looks) |
| rich text, bbcode, markup | `Words` | [Show a game's interface](interface.md#show-pictures-beside-words) |
| tween, transition, tweening | `ui.ease`, `ui.arriving` | [Show a game's interface](interface.md#let-things-move-fade-and-answer) |
| screen reader, voiceover, alt text | Words you already wrote, and `.called(..)` for a picture | [Make menus and pages](menus.md#know-what-a-player-who-cant-see-it-hears) |
| directional light, skybox, ambient | `Sky`, whose Sun lights the scene | [Light a 3D scene](light3d.md#the-sky) |
| point light, spot light, spotlight | `Light3d` | [Light a 3D scene](light3d.md#lamps) |
| mesh, material, primitive | `Model` | [Make a 3D scene](scenes3d.md#shapes-and-materials) |
| playerprefs, persistence, serialize | `#[derive(Save)]` | [Save progress and replays](saves.md#choose-what-a-save-keeps) |

[When something goes wrong](errors.md)
