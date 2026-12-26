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
| Make a cup, a pipe, a rag or an arch with no model file | `Model::lathe`, `Model::pipe`, `Model::band`, `Model::arch` | [Make things without an artist](shapes.md) |
| Paper, tile, brick or board a wall in one word | `.material(Material::brick(color))` | [Make things without an artist](shapes.md#surfaces) |
| Draw ground, walls and steps that are solid too | `LevelMut3d::add` with a `Model` | [Levels and character moves in 3D](levels3d.md) |
| Make hills with grass, rock and snow | `Terrain::shaped` and `Soil` in `scene.ground` | [Hills with soils](worlds.md) |
| Make a meadow: taller or shorter grass, dry grass, flowers, or none | `.grass(0.9)`, `.dry`, `.thick` and `.flowers` on a `Soil` | [Let grass stand on it](worlds.md#let-grass-stand-on-it) |
| Plant a wood, of your own models or of shapes | `level.plant(Plants::of(model).apart(7))` | [Plant a wood](worlds.md#plant-a-wood) |
| Put trees where a rule can fell them | `level.scatter(plants)` and `spawn` | [Plant a wood](worlds.md#plant-a-wood) |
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
| Move a platform or a lift | A `kinematic()` body whose `Transform3d` a rule writes | [Rigid bodies](bodies.md#move-a-body-from-a-rule) |
| Make a floor of ice or a kerb of rubber | `TRACK.friction(0.02)`, `TRACK.bounce(0.8)` where a piece takes its layer | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| Keep a ball on a moving deck | Nothing: it rides. `.rolls_free()` leaves it behind, `floor_velocity()` reads the deck | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| Know what hit what and how hard | `Events<Contact3d>` in a rule after the step | [Rigid bodies](bodies.md#read-a-contact) |
| Know that something came into a zone | A `.sensor()` collider on a fixed body, or `space.touching(zone)` | [Rigid bodies](bodies.md#bodies-in-3d) |
| Make a car and drive it | `Car` beside a `Body3d`, and `car.drive(gas, brake, steer)` | [Drive a car](cars.md) |
| Follow a car with the camera | `Camera3d::chasing_my_character()` | [Drive a car](cars.md#show-it) |
| Zoom with the wheel, a trackpad or two fingers | A `Zoom` field in the action map | [Read the player's controls](input.md#zoom-with-a-wheel-a-trackpad-or-two-fingers) |
| Read how far a trigger is pulled | A `Pull` field in the action map | [Read the player's controls](input.md) |
| Have somebody flinch, fall or get up | `shown.of(who).flinch(push)`, and `Ragdoll` beside the `Figure` | [Have people act](acting.md#take-a-blow) |
| Hang a door that people open, lock it, or have a guard kick it in | `Door3d` on the leaf and `doors3d::step` | [A door](doors.md) |
| Hang a loose door, a chain or a hook on a line | `Hinge3d`, `Ball3d` or `Tether3d` beside the body | [Doors, chains and cranes](joints.md) |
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
| Compare a model's pose with Blender or Three.js, joint by joint and vertex by vertex | `thrum inspect person.glb --clip Walk --time 0.4 --out pose/` | [Look at a model](view.md#read-a-pose-in-numbers) |
| Show a person who walks, runs and jumps | A `Figure` beside a rigged `Model` | [Make a person walk](figures.md) |
| Give the interface a font, colours and drawn frames | `Game::theme` with a `Theme` | [Show a game's interface](interface.md#choose-how-it-all-looks) |
| Put lamps in a 3D scene | `Light3d` on an entity, and `Shown<Light3d>` for a flicker | [Light a 3D scene](light3d.md) |
| Set the time of day or the haze in 3D | `scene.sky` with `Sky::dusk()`, `Sky::night()` or `.haze(0.4)` | [Light a 3D scene](light3d.md) |
| Hang a course or an island in the sky | `Sky::clear().open()`, or `.over_clouds(-40.0)` for a sea of cloud | [Light a 3D scene](light3d.md#what-is-below) |
| Show smoke, a flash, a tracer or a bullet hole in 3D | `Draw3d::burst` with an effect file | [Make a 3D game feel good](feel.md) |
| Start a player looking a certain way | `.first_look(-72.0, 0.0)` on the camera, after `.look(..)` | [Make a 3D scene](scenes3d.md#say-where-a-look-starts-and-take-the-view-for-a-moment) |
| Turn the view to something for a moment, and give it back | `camera.look_at(place, seconds(0.3))` in a frame function, for as long as it lasts; `look_from` moves the camera too | [Make a 3D scene](scenes3d.md#say-where-a-look-starts-and-take-the-view-for-a-moment) |
| Kick the camera for a shot or a landing in 3D | `camera.kick(Kick::up(1.5))` on `Screen<Camera3d>` | [Make a 3D game feel good](feel.md) |
| Make a person or an animal walk | A `Figure` beside its `Model` | [Make a person walk](figures.md) |
| Have somebody wave, reload or roll | `figure.play`, `figure.perform` and `figure.stance` | [Have people act](acting.md#wave-crouch-and-roll) |
| Carry a lantern, a torch or a candle | `Light3d::glow` on its flame, `hold_at` and `ShownLight3d::flicker` | [Light a 3D scene](light3d.md#carry-a-lamp) |
| Put a torch or a sword in a hand | A prefab's part with the model's own `Socket`: `PrefabDef::new(hero).part(HAND, RIGHT_HAND)`, and `figure.right_arm` | [Have people act](acting.md#hold-a-torch) |
| Look at who passes, or aim | `figure.look_at`, `figure.aim_at` | [Have people act](acting.md#look-at-who-passes-and-aim) |
| Hear and mark each footstep | `Footsteps` in a frame function | [Have people act](acting.md#hear-every-step) |
| Give somebody a cloak that swings | A mesh called Cloak in the model's file, which becomes a `ClothPart` | [Give somebody a cloak](cloth.md) |
| Stop the world for a moment when a blow lands | `HitStop` in the rule | [Make a 3D game feel good](feel.md) |
| Darken, grain, bend or dazzle the picture | `scene.lens(..)` and `Screen<Lens>` | [Make a 3D game feel good](feel.md) |
| Show a gun or a torch in first person | `Shown<Model>` and `hold_at` | [Make a 3D game feel good](feel.md) |
| Move a number of the screen smoothly | A `Spring` in a `Screen` value | [Make a 3D game feel good](feel.md) |
| Have clouds, wind and a storm that rules set | `scene.weather(Weather::fair())` and `weather.turn_to(..)` | [Weather, lakes and rivers](outdoors.md) |
| Have a thunderhead gather over a place, darken it and pass | `weather.call_thunderhead(place, seconds(90))` | [Weather, lakes and rivers](outdoors.md#call-up-a-thunderhead) |
| Have shaded corners, bounced light, reflections and a gentle glow in 3D | Nothing: `Look::standard()` is what every 3D game has | [Light a 3D scene](light3d.md#the-look) |
| Turn part of a 3D game's look off or up | `Game::look` with a `Look` | [Light a 3D scene](light3d.md) |
| Play a sound when something happens | `PlaySound` from a frame function | [Give a game sound](sound.md) |
| Hear what a player hears, and find out what clips or drowns | `thrum listen`, or `TestGame::listen` in a test | [Give a game sound](sound.md#listen-to-the-game) |
| Have a sound before there is a recording | A stand-in, which is a small file that ends in .standin.ron, and `Audio::play` | [Give a game sound](sound.md#start-before-you-have-recordings) |
| Give a cave or a valley its echo | `scene.acoustics(Acoustics::cave())` | [Give a game sound](sound.md) |
| Make the music follow play | `scene.music(..)` and `Music::layer_volume` | [Give a game sound](sound.md) |

## Keep, test and inspect

| I want to | Do this | Chapter |
|---|---|---|
| Save progress | `#[derive(Save)]` and a `Slot` | [Save progress and replays](saves.md) |
| Record a run and play it back | `thrum run --record run.thrum-rec`, then `thrum run --replay run.thrum-rec` | [Save progress and replays](saves.md) |
| Step a game in a test and press its keys | `game().test()`, `TestGame` and `TestPlayer` | [Test a game with no window](testing.md) |
| Find out whether a setting makes the game easier, or how often a play breaks | `.playtest(..)`, `Playtest` and `thrum playtest` | [Play it a thousand times](testing.md#play-it-a-thousand-times) |
| Find holes, dead ends, places nobody can reach and rare crashes without writing a test | `thrum playtest --explore` | [Find out what nobody asked](testing.md#find-out-what-nobody-asked) |
| Change a value while the game runs | `thrum tools` | [Tune a running game](tools.md) |
| Let an agent see and drive the game | `thrum mcp` | [Look into a running game with an agent](agent.md) |
| Let an agent press keys, buttons and a pad, and read the screen | `screen` in `thrum mcp` | [Look into a running game with an agent](agent.md#play-as-a-player-does) |
| Find the names a running game uses | `catalog` in `thrum mcp` | [Look into a running game with an agent](agent.md) |
| Print a value from a rule | `log!(entity, "holds {held}")` | [Write your first rule](rules.md#say-something-from-a-rule) |
| Find the line that crashed, or a rule that hangs | `thrum run`, which names it and waits for the correction | [When something goes wrong](errors.md#when-a-rule-fails-hangs-or-crashes) |
| Ask what a thing in the picture is, and which line made it | `pixel` in `thrum mcp`, or **Point in the game** in `thrum tools` | [Find out why it did that](why.md#ask-what-a-pixel-is) |
| Find out why a rule did nothing | `thrum trace --live --tick 42`, and read what its queries matched | [Find out why it did that](why.md#trace-a-key-press-or-touch) |
| Find out why a key press did nothing | `thrum trace --live --tick 42 --input key:Space` | [Find out why it did that](why.md#trace-a-key-press-or-touch) |

## Play together and ship

| I want to | Do this | Chapter |
|---|---|---|
| Let several players play one match, up to sixteen | `Multiplayer::players(1..=4)` on the game | [Play the same game alone or together](multiplayer.md) |
| Show a goal or a score in a match that is never taken back | `Events::confirmed` for the goal, `Res::confirmed` for the score | [What a wrong guess looks like](multiplayer.md#what-a-wrong-guess-looks-like) |
| Let a second person join with another pad | `.local_players(LocalPlayers::up_to(2))` | [Play together at one screen](together.md) |
| Host a match on my Mac | `thrum run --host`, then join with `thrum run --join <ticket>` | [Play the same game alone or together](multiplayer.md) |
| Invite a friend with a code | `Multiplayer::service` names a match service, and `Session::invite` has the code | [Invite friends to a match](invites.md) |
| Run a match host with no window | `thrum serve --port 47000` | [Ship a game and host its matches](ship.md) |
| Make an app or a web folder | `thrum export --mac`, `thrum export --web` or `thrum export --ios` | [Ship a game and host its matches](ship.md) |
| Understand a refusal | `thrum docs T0305`, with its code | [When something goes wrong](errors.md) |

## Words from other engines

The names that other engines and plain speech have for things. Searching for one, as in `thrum docs --search raycast`,
shows its section first.

| Elsewhere | In Thrum | Chapter |
|---|---|---|
| restitution, bounciness, elasticity, bounce, bouncy ball | `.bounce(b)` on a body or a layer | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| physics material, physic material, surface friction, friction, slippery floor, ice | `LAYER.friction(f).bounce(b)` | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| moving platform, elevator, lift, animatable body | `Body3d::kinematic()` | [Rigid bodies](bodies.md#ice-rubber-and-a-moving-deck) |
| skybox, height fog, void | `Sky::open`, `Sky::over_clouds` | [Light a 3D scene](light3d.md#what-is-below) |
| rigidbody, rigid body, physics body, static body, physics, physics engine, physics simulation, 2D physics, 3D physics, dynamic body, falling object, PhysX, Box2D, Rapier, Jolt, mass, weight, density, sleeping body, body | `Body3d`, `Body2d` | [Rigid bodies](bodies.md#give-a-prefab-a-body) |
| torque, add force, apply force, angular velocity, force, impulse, push, knockback, throw an object, explosion force | `Body3d::push_at`, `push`, `set_spin` | [Rigid bodies](bodies.md#move-a-body-from-a-rule) |
| collision, collision event, on collision enter, manifold, collide, hit detection, contact point | `Contact3d`, `Contact2d` | [Rigid bodies](bodies.md#read-a-contact) |
| collider, box collider, sphere collider, capsule collider, compound collider, hitbox, hurtbox, collision shape, polygon collider, CollisionShape3D | `Collider3d`, `Collider2d` | [Rigid bodies](bodies.md#give-a-prefab-a-body) |
| gravity, zero gravity, gravity in another direction | `Physics3d::set_gravity`, and `.gravity_scale(share)` for one body | [Rigid bodies](bodies.md) |
| trigger, sensor, trigger zone, overlap event, area3d, touch zone, pickup, collectible, coin, power up | `.sensor()` | [Rigid bodies](bodies.md#bodies-in-3d) |
| raycast, ray cast, linecast, spherecast, shapecast, hitscan, line trace, ray query, shape cast | `space.ray`, `space.sweep_sphere` | [Levels and character moves in 3D](levels3d.md#ask-what-is-near-in-sight-and-underfoot) |
| character controller, character body, move and slide, kinematic character, wall slide, stairs, slopes | `Move3d`, `Space3d::move_shape` | [Levels and character moves in 3D](levels3d.md#move-a-character) |
| jump, jumping, player movement, movement, move the player, walk, walking, sprint | `Move2d` in 2D and `Move3d` in 3D, from a rule that reads the stick | [Levels and character moves in 3D](levels3d.md#move-a-character) |
| overlap sphere, overlap circle, nearest enemy, find the nearest, proximity, distance check, interact, interact with an object, press E to use | `space.nearest`, `space.within` | [Levels and character moves in 3D](levels3d.md#ask-what-is-near-in-sight-and-underfoot) |
| continuous collision detection, CCD, tunnelling, tunneling, fast moving object | `Body3d`: a fast one is swept along its way by itself. In 2D nothing stops two small ones | [Rigid bodies](bodies.md#fast-bodies-in-3d) |
| hinge, joint, constraint, ball joint, slider joint, fixed joint, distance joint, spring joint, motor, loose door, saloon door, chain, crane, drawbridge | `Hinge3d`, `Ball3d`, `Slide3d`, `Weld3d`, `Tether3d` | [Doors, chains and cranes](joints.md) |
| door, doors, swinging door, sliding door, double door, open a door, locked door, door lock, trapdoor, gate, smart link, off-mesh link, nav link, door blueprint, nav modifier | `Door3d`, and `doors3d::step` beside `walkers3d::step` | [A door](doors.md) |
| car, vehicle, drivable car, VehicleBody3D, wheel collider, suspension, throttle, drift, drive, driving, driving game, racing game, racing, race car, kart, truck, traffic, handbrake | `Car`, `Pull` | [Drive a car](cars.md) |
| tag, tags, find by tag, group of entities, filter entities | `Query` with `With<T>` | [Write your first rule](rules.md#read-entities-with-queries) |
| game object, gameobject, node, actor, instantiate, spawn, spawning, spawner, spawn point, enemy wave, wave spawner, wave of enemies, create an object, clone | An entity from a `Prefab`, spawned with `Spawn` | [Make things from prefabs](prefabs.md#declare-a-prefab-and-spawn-it) |
| despawn, destroy, delete an object, remove an entity, queue_free | `Entities::despawn` | [Make things from prefabs](prefabs.md#despawn-things) |
| many enemies, thousands of enemies, swarm, how many entities, entity limit | `Game::max_entities` | [Characters with a mind of their own](minds.md#what-it-costs) |
| multithreading, job system, parallel query, threads, Burst, multi core, parallel rules, parallel systems | `Query::par_each` inside a rule. The rules of a scene run one after another | [Write your first rule](rules.md#read-entities-with-queries) |
| parent, child, scene graph, hierarchy, attach an object, carry an object | `Attach`, `Family` | [Make things from prefabs](prefabs.md#attach-and-detach-things) |
| system, script, MonoBehaviour, behaviour script, fixed update, update loop, game loop, fixed timestep, gameplay code, system order, run condition, run a rule only sometimes | A rule: `scene.rules(..)` | [Write your first rule](rules.md) |
| global, singleton, autoload, score, lives, global variable, game manager, GameInstance | A `Resource` | [Write your first rule](rules.md#keep-state-in-components-and-resources) |
| signal, message bus, event, delegate, callback, observer, message | An `Event` | [Write your first rule](rules.md#tell-later-rules-what-happened) |
| scene, scenes, change scene, load a scene, switch scenes, load a level, next level, level select, restart the level, SceneManager | `Scenes::go_to`, `Scenes::restart` | [Write your first rule](rules.md#describe-a-game-and-its-scenes) |
| damage, health, hit points, death, dying, respawn | A `Component` of your own that a rule changes, and `Entities::respawn` | [Write your first rule](rules.md#keep-state-in-components-and-resources) |
| state machine, game state, round, phase, level flow | `#[derive(Phase)]` | [Write your first rule](rules.md#split-a-scene-into-phases) |
| delta time, deltatime, frame time, time step, elapsed time, timestep | `tick.dt()` | [Numbers, time and space](numbers.md#measure-time-with-tick-and-seconds) |
| vector, Vector2, Vector3, math, maths, trigonometry, sine, fixed point, determinism, deterministic, lockstep, f32, decimal number, floating point | `Num`, `Vec2`, `Vec3` | [Numbers, time and space](numbers.md#count-with-num) |
| quaternion, euler, rotation, rotate, turn an object, look at, facing | `Angle`, `Rot3` | [Numbers, time and space](numbers.md#turn-with-angle) |
| mouse wheel, scroll wheel, mouse scroll delta, pinch, magnify gesture | `Zoom`, `Mouse::wheel()`, `Mouse::WHEEL_UP` | [Read the player's controls](input.md#zoom-with-a-wheel-a-trackpad-or-two-fingers) |
| input, keyboard, keyboard input, key press, key binding, mouse, mouse input, mouse button, input action, input map, InputMap, Enhanced Input, WASD, arrow keys, Shift, shift key, modifier key, function key, arrow key movement, controls | `#[derive(Actions)]`, with `#[bind(Keys::WASD)]` on a field | [Read the player's controls](input.md#bind-keys-to-an-action) |
| gamepad, controller, joystick, game pad, Xbox controller, PlayStation controller, DualSense, analog stick, analogue stick, dpad | `Pad` | [Read the player's controls](input.md#support-game-pads) |
| reconnect, disconnect, rejoin, dropped player | `Away`, `PlayerAway`, `PlayerBack` | [Play the same game alone or together](multiplayer.md) |
| peer to peer, P2P, listen server | `thrum run --host`: one player's machine is the host | [Play the same game alone or together](multiplayer.md) |
| local player, my character, own player, own character, which player am I | `Me::character`, `Me::player` | [Make a 3D game feel good](feel.md#kick-the-camera) |
| couch co-op, local multiplayer, drop-in, second controller, same screen, shared screen, two players on one keyboard, hot seat | `LocalPlayers`, `LocalSeats` | [Play together at one screen](together.md) |
| UI scale, text size, bigger text | `Theme::scale`, and the player's own `Accessibility` | [Make menus and pages](menus.md#give-the-game-its-options-menu) |
| button, buttons, UI button, menu button, clickable button, menu navigation with a pad, focus | `Ui::button` | [Make menus and pages](menus.md#make-a-menu-of-your-own) |
| title screen, main menu, start screen, start menu, game over, game over screen, result screen, victory screen | `Ui::page` in a scene of its own | [Make menus and pages](menus.md#make-a-title-page-and-result-page) |
| button prompt, button glyph, controls hint, input prompt | `Ui::prompt` | [Show a game's interface](interface.md#show-which-button-does-what) |
| notification, toast, announcement, message on screen | `Ui::banner` | [Show a game's interface](interface.md) |
| subtitles, closed captions, captions | `Ui::text` on a `Panel`, with a `#[toggle]` to hide them | [Make menus and pages](menus.md#offer-the-games-own-options) |
| difficulty, easy mode, difficulty setting | `Game::options` with a `#[choice]` | [Make menus and pages](menus.md#offer-the-games-own-options) |
| aspect ratio, letterbox, black bars, virtual resolution, pixel perfect, pixel perfect camera | `Camera2d::exactly`, `Camera2d::fit` | [Levels and character moves in 2D](levels.md#keep-the-camera-inside-the-level) |
| hud, canvas, widget, menu, UI, GUI, user interface, interface, text on screen, on-screen text, text, uGUI, UMG, UI Toolkit, popup, modal, confirmation | `Ui` | [Show a game's interface](interface.md) |
| full screen, window size, resolution, 4K, windowed mode, resize the window, window resizing, resizable window | `PauseMenu` offers full screen, and a picture has as many pixels as its window | [Make menus and pages](menus.md#give-the-game-its-options-menu) |
| pause menu, settings menu, options screen, preferences, key bindings screen, accessibility, pause, pause the game, pause button, pause screen, options menu, settings, comfort settings | `PauseMenu`, `Options` | [Make menus and pages](menus.md#give-the-game-its-options-menu) |
| checkbox, switch, dropdown, combo box, spinner, volume slider, slider, toggle, radio button, select box | `ui.toggle`, `ui.choice`, `ui.slider` | [Make menus and pages](menus.md#offer-the-games-own-options) |
| scroll view, scroll rect, list view | `ui.list`; a menu too tall for the picture scrolls by itself | [Make menus and pages](menus.md#make-a-list-that-scrolls) |
| text field, text input, text box, input field, line edit, typing a name, on-screen keyboard, virtual keyboard | `ui.field` | [Make menus and pages](menus.md#let-the-player-write-a-name) |
| hbox, vbox, stack, grid layout, flexbox, layout group, anchor | `ui.row`, `ui.column`, `ui.grid`, `ui.at` | [Show a game's interface](interface.md#show-pictures-beside-words) |
| hotbar, inventory slot, item slot, cooldown | `ui.slot` | [Show a game's interface](interface.md#show-what-the-player-carries) |
| name plate, nameplate, health bar over a head, world space text, text in the world, text over a head, text above a character, name over a head, name tag, world space canvas, Label3D, floating damage number, damage numbers, speech bubble, floating text, objective marker, quest marker, health bar over an enemy, health bar above an enemy, text over a character, label above a character, world space UI | `ui.over` | [Show a game's interface](interface.md#put-names-over-heads) |
| minimap, map in the corner, radar, waypoint | `ui.map`, `.kept_on_map()`, `.kept_on_screen()` | [Show a game's interface](interface.md#put-a-map-in-the-corner) |
| nine slice, nine patch, 9-slice, stylebox | `Skin` | [Show a game's interface](interface.md#choose-how-it-all-looks) |
| rich text, bold word, inline icon, BBCode, markup, Markdown | `Words` | [Show a game's interface](interface.md#show-pictures-beside-words) |
| tween, transition, tweening, DOTween, fade, animated menu | `ui.ease`, `ui.arriving` | [Show a game's interface](interface.md#let-things-move-fade-and-answer) |
| screen reader, voice over accessibility, VoiceOver, alt text, blind players | Words you already wrote, and `.called(..)` for a picture | [Make menus and pages](menus.md#know-what-a-player-who-cant-see-it-hears) |
| icon, icon in the HUD, image in the interface, image in the UI, picture in the UI, UI image, UI sprite, logo | `ui.image`, and `.icon(picture)` on a button | [Show a game's interface](interface.md#show-pictures-beside-words) |
| directional light, skybox, ambient, sun, sunlight, sky, sky light, ambient light, sky dome | `Sky`, whose Sun lights the scene | [Light a 3D scene](light3d.md#the-sky) |
| point light, spot light, spotlight, light, lights, lamp, lighting, flashlight, flickering light, OmniLight3D, light source, headlight, taillight, street light | `Light3d` | [Light a 3D scene](light3d.md#lamps) |
| held light, carry a light, torch, lantern, candle, hand lamp, first person torch, light in the hand | `Light3d::glow` and `hold_at` | [Light a 3D scene](light3d.md#carry-a-lamp) |
| frustum culling, culling, view culling, GPU culling | `Model`: one out of the picture is skipped by itself, on the graphics processor | [Make a 3D scene](scenes3d.md) |
| instancing, GPU instancing, MultiMesh, batching, draw call batching, static batching, instanced mesh | `Model`: things that show the same one are drawn together by themselves | [Make a 3D scene](scenes3d.md) |
| physics interpolation, frame interpolation, interpolation between ticks, jitter | `Pose3d`, `Pose2d`: every picture is drawn between two ticks by itself | [Make a 3D scene](scenes3d.md#read-where-a-thing-is-drawn) |
| mesh, primitive, cube, sphere, shape, box, cylinder, capsule, cone, 3D shape, primitive shape | `Model::cuboid`, `Model::sphere` and the like | [Make a 3D scene](scenes3d.md#shapes-and-materials) |
| torus, ring, lathe, revolve, turned shape, tapered cylinder, pyramid, ellipsoid, rounded box, bevel, chamfer, sweep, extrude along a path, tube, pipe, hose, banner, arch, staircase | `Model::ring`, `Model::lathe`, `Model::pipe`, `Model::band`, `.rounded`, `.tapered`, `.hollow` | [Make things without an artist](shapes.md#shapes) |
| wallpaper, brick, bricks, brick wall, floor boards, planks, wood grain, floor tiles, stripes, checkerboard, stone wall, plaster, fabric, rust, dirt, grunge, worn edges, procedural texture, procedural material, triplanar, box mapping, UV mapping, unwrap | `Material::paper`, `Material::brick`, `Material::planks` and the like, with `.aged` | [Make things without an artist](shapes.md#surfaces) |
| texture on a shape, image texture, poster, painting on a wall, picture on a wall, sign, albedo texture, texture tiling | `Material::picture` | [Make things without an artist](shapes.md#a-picture-of-your-own) |
| material, emissive, emission, glowing material, metal, color, color of an object, roughness, gold, shiny surface, PBR material, StandardMaterial3D, neon sign | `Material::matte`, `Material::metal`, `Material::glowing` | [Make a 3D scene](scenes3d.md#shapes-and-materials) |
| playerprefs, persistence, serialize | `#[derive(Save)]` | [Save progress and replays](saves.md#choose-what-a-save-keeps) |
| particle, particle system, GPUParticles3D, CPUParticles2D, Niagara, VFX, spark, smoke, explosion, fire, emitter, dust, muzzle flash, confetti, embers, visual effect, effects, magic effect, spray | `Draw3d::burst` and `Draw3d::emit`, in 2D `Draw2d::burst` | [Make a 3D game feel good](feel.md#show-a-burst-a-stream-and-a-flash-of-light) |
| decal, bullet hole, scorch mark, blood splat | `Draw3d::decal` | [Make a 3D game feel good](feel.md#draw-tracers-trails-and-bullet-holes) |
| shoot, shooting, shooter, gun, weapon, bullet, projectile, missile, ammo | `space.ray` for what hits at once, a `Prefab` with a `Body3d` for what flies, `Draw3d::tracer` to show it | [Make a 3D game feel good](feel.md#draw-tracers-trails-and-bullet-holes) |
| melee, sword, sword fighting, punch, combat, fighting game | `Model::play` for the swing, `space.within` for whom it reaches, `HitStop` for the blow | [Make a 3D game feel good](feel.md#stop-for-a-blow) |
| trail renderer, tracer, line renderer, beam, laser, skid mark, tyre track | `Draw3d::trail`, `Draw3d::tracer`, `Draw3d::line` | [Make a 3D game feel good](feel.md#draw-tracers-trails-and-bullet-holes) |
| ambient occlusion, SSAO, HBAO, contact shade, contact shadow | `Contact`, on in every 3D game | [Light a 3D scene](light3d.md#the-look) |
| global illumination, GI, Lumen, SDFGI, indirect light, bounced light, radiosity | `Look::bounce`, on in every 3D game | [Light a 3D scene](light3d.md#light-that-bounces) |
| reflection, screen space reflection, SSR, reflection probe, reflective floor, shiny floor | `Look::reflections`, on in every 3D game | [Light a 3D scene](light3d.md#the-look) |
| bloom, glow | `Look::bloom`, and `Sprite::glow` in 2D | [Light a 3D scene](light3d.md#the-look) |
| ray tracing, hardware ray tracing, RTX | `Look::standard()` traces bounced light by itself on a Mac that can | [Light a 3D scene](light3d.md#light-that-bounces) |
| anti aliasing, antialiasing, TAA, MSAA, FXAA, MetalFX, DLSS, FSR, upscaling, dynamic resolution, resolution scale, render scale, supersampling, graphics settings, quality settings, graphics quality, low end device | `Edges`, and `Look::gives_way` for what gives way when a device is slow | [Light a 3D scene](light3d.md#when-a-device-cannot-keep-up) |
| tone mapping, auto exposure, eye adaptation, HDR, exposure, brightness | `Look::exposure` | [Light a 3D scene](light3d.md#the-eye) |
| shadow, shadow map, cascaded shadow, shadow casting light, soft shadow, real time shadow, dynamic shadow, cast shadows | The Sun's and the Moon's by themselves, and `Look::lamp_shadows` for lamps | [Light a 3D scene](light3d.md#lamps) |
| day night cycle, time of day, sunrise, sunset, dusk, night sky, moon, star, night, night time, sun position | `Sky::sun`, `Sky::dusk()` and `Sky::night()`, changed through `Screen<Sky>` | [Light a 3D scene](light3d.md#the-time-of-day) |
| fog, haze, mist, atmosphere, aerial perspective, foggy | `Sky::haze` | [Light a 3D scene](light3d.md#the-sky) |
| thunderhead, thundercloud, cumulonimbus, storm cloud, storm that arrives | `Weather::call_thunderhead` | [Weather, lakes and rivers](outdoors.md#call-up-a-thunderhead) |
| volumetric cloud, cloud, weather system, wind zone, weather, dynamic weather, wind, windy, storm, breeze, overcast | `Weather` | [Weather, lakes and rivers](outdoors.md#choose-the-weather) |
| water, lake, river, swimming, swim, stream, pond, float in water | `Water::lake`, `Water::river`, and `Level3d::water` for a rule | [Weather, lakes and rivers](outdoors.md#pour-a-lake) |
| water quality, water shader, caustics, mirror in water | `Look::water` with a `WaterDetail` | [Weather, lakes and rivers](outdoors.md) |
| terrain, landscape, heightmap, height map, heightfield, hill, mountain, island, valley, ground, open landscape, import a heightmap | `Terrain::shaped`, `Terrain::from_heights` | [Hills with soils](worlds.md) |
| terrain layer, splat map, terrain texture, terrain painting, snow on a mountain, snow on the ground, snowy mountain, snowy ground, sand, mud, gravel, ground texture | `Soil`, by slope, height or a painted map | [Hills with soils](worlds.md) |
| trees that sway, foliage, vegetation, forest, woods, tree, trees, bush, shrub, plants, tree impostors, tree LOD | `Plants`, `LevelMut3d::plant` | [Plant a wood](worlds.md#plant-a-wood) |
| grass, meadow, flower, lawn, field of grass, wild flowers | `Soil::grass`, `Soil::flowers` | [Hills with soils](worlds.md#let-grass-stand-on-it) |
| noise, perlin noise, simplex noise, procedural generation, procedural level, procedural, procedural world, random level, random dungeon, dungeon generator, roguelike, maze | `Noise` for a ground, `Random` in a rule that builds with `LevelMut3d` | [Hills with soils](worlds.md#shape-the-ground) |
| random number, RNG, random seed, seeded random, dice, random, randomness, chance, probability, shuffle | `Random` | [Write your first rule](rules.md#draw-random-numbers) |
| PBR, normal map, roughness map, metallic, glTF, GLB, textured model, model texture, texture, model, 3D model, import a model, load a model, model from Blender | `Model::new` with a `ModelAsset`, drawn with the file's own materials | [Show models from files](models.md#what-a-model-may-have) |
| mesh collider, trimesh, convex hull, convex decomposition, collider from mesh, collision shape, UCX, collision mesh | A model is as solid as it looks: `LevelMut3d::add`, `Model::collider` | [Show models from files](models.md#say-how-solid-it-is) |
| import a scene, scene from Blender, level from Blender, whole level, map from Blender, glTF scene, custom properties, extras, empty, spawn point, level design, greybox, blockout | `Scene::level` with a `LevelAsset` | [Make a level in Blender](levelfiles.md) |
| skeletal animation, skinned mesh, animation clip, animation blending, crossfade, animation, animate, animate a model, 3D animation, character animation, play an animation, attack animation, rig, rigged model, skeleton, AnimationClip | `Model::play` with a `ModelClip` | [Show models from files](models.md#play-a-clip) |
| ladder, climbing, climb a wall, climbing animation | `Figure`, whose `climbing` your rule sets | [Make a person walk](figures.md#jump-ride-and-climb) |
| HDR display, extended dynamic range, EDR | `Look::standard()`: highlights go above white on a Mac screen that can, and nowhere else | [Light a 3D scene](light3d.md#the-look) |
| locomotion, walk cycle, foot placement, foot ik, foot planting, feet on slopes, foot sliding, humanoid, animal, quadruped, horse, walking animation, run animation, idle animation | `Figure` | [Make a person walk](figures.md) |
| animation layer, avatar mask, upper body animation, upper body mask, emote, montage, reload, crouch, crouching, dodge, dodge roll | `Figure::play`, `Figure::perform`, `Figure::stance` | [Have people act](acting.md#wave-crouch-and-roll) |
| bone attachment, bone socket, hand socket, socket on a model, attach to a bone, equip, weapon in hand, sword in the hand, hold an item, inverse kinematics, IK, two bone IK, hand IK | `PrefabDef::part(HAND, RIGHT_HAND)`, `Figure::right_arm` | [Have people act](acting.md#hold-a-torch) |
| head tracking, head look, look at the player with the head, aim at a target with the arms, aim offset, aim constraint | `Figure::look_at`, `Figure::aim_at` | [Have people act](acting.md#look-at-who-passes-and-aim) |
| hit reaction, flinch | `ShownModel::flinch(push)` | [Have people act](acting.md#take-a-blow) |
| foot event, animation event, animation notify, footprint, sound of a step | `Footsteps` | [Have people act](acting.md#hear-every-step) |
| ragdoll, limp body, death animation, knockout, fall over | `Ragdoll::fall(velocity)`, `Ragdoll::rise()` | [Have people act](acting.md#fall-and-get-up-again) |
| cloth, cloth simulation, cape, cloak | `ClothPart`, a mesh whose name begins with Cloak | [Give somebody a cloak](cloth.md) |
| navmesh, navigation mesh, NavigationAgent3D, NavMeshAgent, nav agent, pathfinding, crowd, steering, path finding, follow a path, move to a point, follow the player, chase the player, companion, NavigationServer3D, obstacle avoidance, avoidance, navigation obstacle, crowd avoidance | `Walker3d::walk_to`, `Walkable3d::way` | [Characters with a mind of their own](minds.md) |
| enemy AI, NPC, AI perception, line of sight, vision cone, stealth, patrol, guard, AI, enemy, enemies, monster, boss, hearing, game AI, intelligent enemies, AI partner | `Senses3d::sees` beside a `Walker3d` | [Characters with a mind of their own](minds.md#a-guard-who-looks-and-listens) |
| recoil, weapon sway, aim down sights, reload, swap weapons | `HeldModel::sway`, `HeldModel::turn`, `camera.kick(Kick::up(1.5))` | [Make a 3D game feel good](feel.md#raise-it-aim-it-and-swap-it) |
| first person, first person shooter, FPS controller, view model, held weapon, FPS, first person camera | `Camera3d::eyes_of_my_character()`, `ShownModel::hold_at` | [Make a 3D game feel good](feel.md#hold-something-in-first-person) |
| third person, orbit camera, follow camera, spring arm, SpringArm3D, Cinemachine, camera, 3D camera, camera follow, camera collision, camera arm, top down camera, camera behind the player | `Camera3d::orbiting_my_character()`, `Camera3d::following_my_character()`. Neither goes into a wall | [Make a 3D scene](scenes3d.md) |
| camera zoom, zoom, zoom in, field of view, FOV | `Camera2d::zoom`, `Camera3d::fov` | [Make a 3D scene](scenes3d.md#cameras) |
| 2D camera, camera, camera bounds, camera limits, dead zone, look ahead, camera smoothing, confine the camera | `Camera2d::inside_level`, `Camera2d::dead_zone`, `Camera2d::look_ahead`, `Camera2d::damping` | [Levels and character moves in 2D](levels.md#keep-the-camera-inside-the-level) |
| screen flash, damage flash, fade to black, screen fade, fade out | `Lens::flash`, and `Lens::exposure` for darker and darker. Both in 3D | [Make a 3D game feel good](feel.md#look-through-a-lens) |
| screen shake, camera shake, shake | `Camera3d::shake`, `Camera2d::shake` | [Make a 3D game feel good](feel.md#kick-the-camera) |
| hit stop, hit pause, freeze frame | `HitStop` | [Make a 3D game feel good](feel.md#stop-for-a-blow) |
| vignette, film grain, chromatic aberration, lens distortion | `Lens` | [Make a 3D game feel good](feel.md#look-through-a-lens) |
| mouse picking, pick an object, click on an object, screen to world, project ray, click on a thing, select an object with the mouse | `Camera3d::ray` with the `Pointer` | [Read the player's controls](input.md#read-the-pointer) |
| level, levels, room, level design, map of a level | `Tilemap` in 2D, `LevelMut3d` in 3D | [Levels and character moves in 2D](levels.md) |
| platformer, platform game, 2D platformer, top down shooter, top down game, twin stick, survivors like, bullet hell | `thrum new arena --template platformer`, `--template top-down` | [Make a game from a template](new.md) |
| grid movement, grid based, square grid, chess, tile based movement | `Level2d::solid_at`, `Tilemap::glyph_at` | [Levels and character moves in 2D](levels.md#ask-the-level-about-a-place) |
| tilemap, tile map, TileMapLayer, tileset, tiles, tile, tile level, 2D level | `Tilemap`, `Tileset` | [Levels and character moves in 2D](levels.md) |
| z index, sorting layer, draw order, sprite order | `Sprite::layer` | [Add your first sprite](sprites.md) |
| one way platform, jump through platform, one way collision | `Tileset::one_way` | [Levels and character moves in 2D](levels.md#give-each-glyph-a-meaning) |
| background color, clear color | `Scene::background` | [Write your first rule](rules.md) |
| how many sprite sheets, sprite sheet limit, eight sprite sheets | `SpriteAsset`: as many as you like, which a scene holds in seven groups of one sampling and one `unit` | [Add your first sprite](sprites.md#how-sheets-share-a-scenes-slots) |
| sprite animation, sprite sheet, atlas, flipbook, AnimatedSprite2D, SpriteRenderer, animation, sprite, sprites, 2D sprite, 2D animation, draw an image, image, spritesheet, frame animation, pixel art | `Sprite` | [Add your first sprite](sprites.md) |
| transparent sprite, opacity, alpha, sprite alpha, fade a sprite, tint a sprite, flash a sprite, hit flash, transparency in 2D, transparent picture | `ShownSprite::alpha`, `ShownSprite::tint`, `ShownSprite::flash` | [Add your first sprite](sprites.md#how-alpha-blends) |
| draw a line, draw a circle, draw a shape, rectangle, circle, vector graphics, draw_line | `Draw2d::line`, `Draw2d::rect`, `Draw2d::circle` | [Add effects](effects.md#draw-rectangles-lines-discs-and-rings) |
| 2D light, 2D lighting, Light2D, PointLight2D, CanvasModulate | `Light2d`, `Lighting2d` | [Light a 2D scene at night](lights.md) |
| custom shader, fragment shader, sprite shader, WGSL, 2D shader, shader, shaders | In 2D `Scene::shader`, with numbers from `ShaderInputs` | [Add effects](effects.md#shade-a-scenes-sprites) |
| rumble, force feedback, controller vibration, haptics, haptic feedback, vibration, vibrate | `Rumble` shakes a game pad | [Read the player's controls](input.md#support-game-pads) |
| touch control, touch screen, virtual joystick, mobile control, touch, touch input, virtual button, tap, multitouch, mobile input | `#[bind(Touch::stick())]` | [Read the player's controls](input.md#add-touch-controls) |
| rebinding, rebind, remap, key remapping, input remapping | `Bindings` | [Read the player's controls](input.md#let-the-player-remap-controls) |
| teleport, warp, move at once | `Transform2d::teleport`, `Transform3d::teleport` | [Numbers, time and space](numbers.md#move-turn-and-size-an-entity-with-transform2d) |
| mouse look, mouse capture, pointer lock, hide the cursor, lock the mouse, aim at the mouse, aiming, twin stick aiming, mouse grab, capture the mouse | `Aim`, `PointerCapture` | [Read the player's controls](input.md#look-up-down-and-around) |
| sound, sounds, audio, sound effect, SFX, footstep, voice line, play audio, AudioStreamPlayer | `PlaySound`, `Sound` | [Give a game sound](sound.md) |
| volume, master volume, mute, music volume | `PauseMenu`, whose Sound page has them | [Give a game sound](sound.md#let-the-player-set-the-volume) |
| pitch, random pitch, sound variation, voice limit | `PlaySound::pitch_between`, `PlaySound::limit` | [Give a game sound](sound.md#play-a-sound-when-something-happens) |
| spatial sound, spatial audio, 3D sound, positional audio, AudioSource, AudioStreamPlayer3D, AudioListener, 3D audio, pan sound left and right | `Sound` on a thing, `PlaySound::at` | [Give a game sound](sound.md#hear-a-3d-scene) |
| audio occlusion, sound occlusion, muffled sound, low pass filter | `Acoustics`: walls muffle by themselves, and `.muffled(0.7)` says it by hand | [Give a game sound](sound.md#hear-a-3d-scene) |
| audio meter, loudness, LUFS, waveform, spectrogram, audio profiler | `thrum listen` | [Give a game sound](sound.md#listen-to-the-game) |
| placeholder sound, generated sound, beep, sfxr | A stand-in, played with `Audio::play` | [Give a game sound](sound.md#start-before-you-have-recordings) |
| reverb, reverb zone, echo | `Acoustics` | [Give a game sound](sound.md#give-a-place-its-echo) |
| music, streamed music, adaptive music, soundtrack, crossfade music, background music, dynamic music, interactive music, loop music, fade music | `Music` with a `MusicAsset` | [Give a game sound](sound.md#add-sounds-and-music) |
| netcode, rollback, client prediction, lag compensation, online multiplayer, networking, replication, RPC, NetworkVariable, multiplayer, multiplayer game, online, online play, online game, network, networked game, co-op, PvP, versus, latency, lag, state sync, LAN, LAN game, play over the internet, internet play, how many players, number of players, player count, maximum players, more than four players, eight players, twelve players, sixteen players, 16 players | `Multiplayer::players(1..=16)`, and the rules as they are | [Play the same game alone or together](multiplayer.md) |
| headless, headless mode, no window, run without a window, offscreen rendering | `thrum run --offscreen`, `thrum shot frame.png` | [Run on the Mac, in Chrome and on the simulator](run.md#run-with-no-window) |
| dedicated server, headless server, match host, server, run a server | `thrum serve`, `thrum export --server` | [Ship a game and host its matches](ship.md#try-a-host-with-no-window) |
| join code, party code, invite link, link to join, join by a link | `Session::invite` | [Invite friends to a match](invites.md) |
| save version, migrate a save, old saves, save migration | `#[derive(Save)]`, with `#[save(version = 2)]` | [Save progress and replays](saves.md#change-what-a-save-holds) |
| save game, save slot, autosave, checkpoint, save, saving, save file, load a save, load game, save progress, saving progress | `Slot`, `Saves::save` | [Save progress and replays](saves.md) |
| replay file, demo recording | `Recording` | [Save progress and replays](saves.md) |
| simulate lag, lag simulation, test a match, bad connection | `Link::delayed` in a `TestMatch` | [Play the same game alone or together](multiplayer.md#test-a-match) |
| MCP, MCP server, AI agent, coding agent, AI assistant, automation, control the game from a script | `thrum mcp` | [Look into a running game with an agent](agent.md) |
| unit test, headless test, continuous integration, bot, automated playtest, monte carlo, test, testing, automated test, test the game, CI, regression test | `TestGame`, `Playtest` | [Test a game with no window](testing.md) |
| fuzzing, monkey test, exploratory test, softlock, unreachable area, playtest without a person | `thrum playtest --explore` | [Find out what nobody asked](testing.md#find-out-what-nobody-asked) |
| hot reload, live reload, live coding, play mode | `thrum run` | [Run on the Mac, in Chrome and on the simulator](run.md) |
| screenshot, promotional picture, gameplay film, trailer | `thrum shot frame.png`, or a folder for a film | [Run on the Mac, in Chrome and on the simulator](run.md) |
| profiler, performance, frame rate, slow frame, FPS counter, 60 fps, optimization, optimize, frame budget, GPU time, how fast it runs, draw call count, benchmark, memory use, memory usage, memory profiler, show FPS, FPS overlay, FPS display | `thrum tools` | [Tune a running game](tools.md#find-out-what-is-slow) |
| print, printf, printing from a rule, println, debug log, Debug.Log, console log, log a message, logging | `log!` | [Write your first rule](rules.md#say-something-from-a-rule) |
| crash, panic, exception, stack trace, infinite loop, freeze, stack overflow | `thrum run`, which names the rule and the line and waits for a correction | [When something goes wrong](errors.md#when-a-rule-fails-hangs-or-crashes) |
| breakpoint, debugger, step through a frame | `thrum trace --live --tick 42`, `thrum mcp` | [Look into a running game with an agent](agent.md) |
| tuning variable, cvar, tweakable, SerializeField, export variable | `#[derive(Settings)]` | [Tune a running game](tools.md) |
| coroutine, wait for seconds, invoke later, timer, countdown, delay, wait, stopwatch, alarm, cooldown, after a delay, timed event | `Timer`, `Cooldown` | [Numbers, time and space](numbers.md) |
| ScriptableObject, data asset, data table, custom resource, config file, data driven, item database, enemy stats, RON | `#[derive(Content)]`, with one RON file a record. JSON is not read | [Write your first rule](rules.md#read-records-from-content-files) |
| PackedScene, prefab variant, scene inheritance | `Prefab::variant` | [Make things from prefabs](prefabs.md) |
| set active, object pool, object pooling, disable an entity, pooling | `Entities::disable` | [Write your first rule](rules.md) |
| rule parameters, too many parameters, more than eight parameters, bundle of parameters, SystemParam | `#[derive(Params)]` | [Write your first rule](rules.md#bundle-parameters-a-rule-needs) |
| array, list, list in a component, string, string in a component, collection | `List<Num, 8>`, `Text<16>` | [Numbers, time and space](numbers.md#keep-a-list-in-world-data-with-list) |
| ECS, entity component system, component, entity, query, archetype, DOTS | `Entity`, `Component` and `Query` | [Write your first rule](rules.md) |
| turn based, card game, vote, quiz, board game, card, choose an upgrade, level up choice | `Offer`, `Offers` | [Read the player's controls](input.md#deal-each-player-a-hand-of-choices) |
| smooth damp, easing, interpolation, lerp, interpolate, smooth movement, ease | `Spring`, `Num::lerp` | [Make a 3D game feel good](feel.md) |
| progress bar, health bar, stamina bar, loading bar | `Ui::bar` | [Show a game's interface](interface.md#show-status-over-play) |
| custom font, TTF, label, font, fonts, typeface, Chinese text, Japanese text, Korean text, UI theme, theme, dark mode, UI style | `Theme::font`, with a font that has your script's letters, and the rest of `Theme` for colours and panels | [Show a game's interface](interface.md#choose-how-it-all-looks) |
| web build, browser game, HTML5, WASM, WebAssembly, WebGPU, itch.io, browser, web, web game, web page, play in the browser, web export, HTML, embed in a website, iframe | `thrum export --web` | [Ship a game and host its matches](ship.md#the-web-folder) |
| iPhone, iPad, iOS, App Store, Xcode, mobile export, mobile, mobile game, phone, phone game, tablet, TestFlight | `thrum export --ios` | [Ship a game and host its matches](ship.md#the-xcode-project) |
| macOS app, Mac build, export, desktop app, desktop game, standalone build, release build, distribute the game, publish the game, macOS | `thrum export --mac` | [Ship a game and host its matches](ship.md#the-mac-app) |
| vsync, 120 Hz, ProMotion, frame rate cap, high refresh rate, refresh rate, 144 Hz, 120 fps, 120fps, unlock the frame rate, battery, power saving, low power mode | `PauseMenu`, whose Picture page has them | [Make menus and pages](menus.md#give-the-game-its-options-menu) |
| add-on, addon, plugin, third party library, crate | `cargo add` | [Pin the SDK in your game](manifest.md#use-cargo-as-you-always-do) |
| free assets, 3D models to download, texture library, sound library, AI generated art, art, assets, where to get art | `thrum view stump.glb` looks a file over, and the chapter names the places | [Get art and sound](art.md) |

[What is not built](not-built.md)
