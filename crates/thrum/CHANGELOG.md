# Thrum SDK changes

- `thrum run` opens the local tools page on F1 in the Mac window and in Chrome.
  Use `thrum tools` from the game's folder or bind a different key with `Game::dev_key`.
  Inspect live and recent committed entity fields, sort a prefab's table, edit a running world,
  and tune the game's shared and local settings alongside its tick and frame profiles.

## Unreleased

- A place made in Blender is a place in the game. `scene.level(art::VILLAGE, WALLS)` brings in `village.level.glb` with
  its houses, lamps, marks and cameras, `spawns` and `property` say which objects are prefabs and what their custom
  properties set, and a save of the file changes in the running game what changed in it. See
  [make a level in Blender](../../docs/sdk/levelfiles.md).
- A model is as solid as it looks. In a level it is solid by its own triangles, so a gateway is walked through, and
  `.collider()` of an entity's model is up to eight hulls in place of the box around it. Where a game relied on the box,
  `Model::new(art::OAK).as_box()` gives it back. The names `UCX_`, `UBX_`, `-col` and the like say it in the file, and `thrum view`
  shows it. `thrum check --cook` writes a second file, `src/art.world`, beside `src/art.rs`: keep both in Git. See
  [say how solid it is](../../docs/sdk/models.md#say-how-solid-it-is).
- `thrum inspect person.glb --clip Walk --time 0.4 --out pose/` writes where a model's joints and vertices are at a moment, as
  JSON and `f32` in the order of its file, to compare with Blender or Three.js. It says between which two samples of the
  clip the moment lies and how far that is from the file's own keys. `inspect` in `thrum mcp` does it with `clip`, `time`
  and `out`. See [read a pose in numbers](../../docs/sdk/view.md#read-a-pose-in-numbers).
- `thrum listen` says where the level of a sound went that comes through badly: what its recording has, and what its
  volume, the player's and the way here take. It names a loop or a track that clicks or falls still each time it goes round,
  and of a recording by itself it says too when nothing is wrong.
- A sound that a thing plays round and round no longer clicks at each turn when its file isn't at 48 kHz.
- A game that `thrum run --offscreen` plays goes on after a saved rule. It stood still for good once it had played for longer
  than half a second.
- Music that goes round no longer clicks where it does, and a sound recorded at another rate than 48 kHz keeps its last
  moment. Both were pulled towards silence there. Every recording is cooked once more.
- `thrum listen` plays a game without a loudspeaker, faster than it lasts, and says what a player would have heard: how
  loud, what clips, what hid what, and what was asked for and not heard with the reason. It writes the sound and a picture.
  `listen` in `thrum mcp` does it for the running game, `TestGame::listen` and `TestGame::heard` in a test, and
  `Playtest::listens` in a playtest. `thrum listen knock.wav` tells of one recording. See
  [listen to the game](../../docs/sdk/sound.md#listen-to-the-game).
- A game without recordings has its first sounds from files such as `knock.standin.ron`, which holds `Knock(weight: 0.8)`: a
  knock, step, creak, click, chime, hum or gust. A recording saved beside one takes its place. See
  [start before you have recordings](../../docs/sdk/sound.md#start-before-you-have-recordings).
- In a match everything answers its player's hand at once. A guest's machine plays the whole world ahead of the host while a
  tick of it is cheap, so a car, a thrown box or a shot shows in the next picture or the one after. Nothing jumps when a
  guess about another player was wrong, and an event is heard once. A frame function reads what must never be taken back,
  a goal or the score, with `Events::confirmed` and `Res::confirmed`. A control line that takes a `Body2d`, a `Body3d`
  or a query needs no `.unpredicted()` any more, and T0241 is gone. See
  [what answers at once](../../docs/sdk/multiplayer.md#what-answers-at-once).
- A match seats up to sixteen: `Multiplayer::players(1..=16)`. A `PerPlayer` value, a save and a kept digest of a match with
  four stay as they were. A guest and a host need the same version, as always.
- In a test, `Link::shaken` and `Link::losing` make a line as rough as one at home, and `TestMatchSetup::tick_cost` lets the
  peers choose as a machine would on which a tick takes that long. A peer in a `TestMatch` plays ahead, so read what the host
  has confirmed on `table.host()`.
- `LevelMut2d::redraw(piece, sheet)` draws a map that stands with another sheet, without spawning its things again. The
  platformer template did that with a second `load`, which doubled its coins, and a hero who runs off its roofs now returns
  to the checkpoint. If your game started from that template, take both over from its `rules.rs`.
- `thrum playtest --explore` searches a game for what is wrong with it, with no scenario. It tries the declared actions, goes
  back to every place it reached, and tells what breaks, where a player falls out or is shut in, where it never gets and
  what an edit put out of reach, each with a recording and a map of the level. See
  [find out what nobody asked](../../docs/sdk/testing.md#find-out-what-nobody-asked).
- `Door3d` on a leaf and `doors3d::step` make a door that swings, slides or lifts. Every `Walker3d` stops, opens it and goes
  through, or is told to force, unlock, shut or pass doors. `Doors3d::ahead` finds the one a player means, and
  `DoorUsed3d` says what happened. A shut leaf hides, and takes some of what sounds behind it. See
  [a door](../../docs/sdk/doors.md).
- `walker.within(0.6).run_to(thief)` ends an order that near to somebody, and no longer always a metre short.
  `Collider3d::set_solid` changes whether a shape stops moves. Whoever is held up for five seconds is told of once in
  the terminal. `Going` has an `AtDoor`. A game with walkers has other digests than before.
- A game's interface has pictures and boxes. `ui.image`, `ui.slot` for a hotbar or a bag, `ui.tile`, and `ui.row`, `ui.column`,
  `ui.grid` and `ui.list` one inside another; `ui.at` for a place of your own; `ui.map` for a map in the corner; and `Words`
  with parts in another weight or colour or a picture among them. A `Theme` takes a `Skin` for its panels, buttons and slots.
  See [show a game's interface](../../docs/sdk/interface.md).
- `ui.over(thing, ..)` keeps a name, a bar or a number over a thing of the world, in 2D and 3D, with no lag. Walls hide it if
  you ask. See [names over heads](../../docs/sdk/interface.md#put-names-over-heads).
- `ui.field` is a line for the player to write in, with a keyboard, the phone's own keyboard or a pad. `ui.ease`,
  `ui.arriving` and a box's `.offset`, `.alpha` and `.grown` move and fade things. See
  [make menus and pages](../../docs/sdk/menus.md).
- VoiceOver on the Mac and the iPhone, and the reader of a browser, hear what the screen says and work it. A picture is known
  by the name of its file, or by `.called("..")`. The `screen` tool and `TestScreen` know it by the same words.
- `Key::Digit0` to `Key::Digit9` are the row of numbers, for a hotbar.
- A pad and the arrow keys go to the control an eye would go to, and never to one that is out of sight.
- `thrum describe capabilities <any words>` says whether a game can do something: yes with what to use and a line of code, or
  no with what there is instead, from [How do I](../../docs/sdk/howto.md) and [What is not built](../../docs/sdk/not-built.md).
  The document's `schema_version` is 2: the capabilities have `answer`, `use`, `not_built` and `instead`, and no levels of
  proof.
- `thrum mcp` lists 24 tools in place of 32. `takes`, `minds`, `frame_costs`, `profile`, `watch_entity`, `events`,
  `unsubscribe`, `network` and `scenes` are called through [`more`](../../docs/sdk/agent.md#the-tools-used-less-often), and
  still answer to their own names. `profile` and `watch_entity` answer with the `id` that stops them again.
- A layer says how slippery and how bouncy what is put on it is: `TRACK.friction(0.02)` is ice and `TRACK.bounce(0.8)` rubber,
  wherever a level, a tileset or the ground takes a layer. A car has less grip on slippery ground. See
  [ice, rubber and a moving deck](../../docs/sdk/bodies.md#ice-rubber-and-a-moving-deck).
- A ball on a moving kinematic body rides it as it would roll on a floor that stands still. It was left behind before, and
  `.rolls_free()` leaves it behind still. Take a hand-written carry out of a rule, or the ball gets it twice.
  `floor_velocity` reads how fast the floor under a body goes, and `velocity` and `spin` of a body that a rule moves by its
  transform now tell how it went. A game with such a body has other digests than before.
- `Sky::open` lets the sky go on below the horizon, and `Sky::over_clouds` hangs a scene over a sea of cloud. See
  [what is below](../../docs/sdk/light3d.md#what-is-below).
- A world's digest leaves out each of the engine's own components that no entity holds, so a later version of the
  engine can add to them and a game's kept digests still match. Digests kept from before this version do not.
- Light bounces on every device as it did on a Mac that traces rays, so a 3D scene in Chrome looks as it does there. A wall
  lights who stands before it, a closed room is dark, and daylight that comes in at a door fills the room. `Look::gives_way`
  has a `BouncedLight` part. See [light that bounces](../../docs/sdk/light3d.md#light-that-bounces).
- `Draw3d` draws smoke, dust, fire and sparks from `Effect3d` files, flashes of light, tracers, trails, skid marks,
  lines and bullet holes in a 3D scene, from a place or a point of a model. A 3D sound takes the same places. See
  [make a 3D game feel good](../../docs/sdk/feel.md#show-a-burst-a-stream-and-a-flash-of-light).
  `LightLook3d::entity` is now an `Option`, and is `None` for a flash. `Look::gives_way` has a `Particles` part.
- A game names one crate, `thrum`, by a Git revision or by a checkout's path. It has no features, no wgpu patches and no
  `[[bin]] required-features`, and the engine is compiled once for every game on a Mac. In the game's `Cargo.toml`, keep
  one line: `thrum = { git = "...", rev = "..." }`. See [the manifest chapter](../../docs/sdk/manifest.md).
- `thrum run --log warn` prints what the engine and wgpu log.
- `scene.ground` takes a `Terrain`, and `Terrain::shaped` makes one from a function: hills up to 2,048 cells a side. `Soil`s
  lie on it by slope, height, patches or a painted map, six come with Thrum, and a game's own come from folders of
  pictures. `Level3d::soil_at` says what lies at a point. See [hills with soils](../../docs/sdk/worlds.md).
- `level.pour` puts a lake or a river in a level that has a `Terrain`: `Water::lake((0, 60))`, and `Water::river([..])`, which
  cuts its own bed. `level.water(point)` gives its height, depth and current, and `Terrain::shore` is the soil beside it. See
  [weather, lakes and rivers](../../docs/sdk/outdoors.md#pour-a-lake).
- A mesh called Cloak or Cape on a model that walks as a `Figure` is cloth: it swings, hangs, settles and stays
  outside the body, with nothing to write in the game. `thrum cloth` prints what was found, `TestScreen::cloth`
  reads how it hung, and the 3D template's hero wears one. See [the cloth chapter](../../docs/sdk/cloth.md).
- `Game::local_players` seats up to four people at one Mac or page. Start on a second pad asks, **A** joins, and
  `Split::shared` with `keeping_us_in_view` keeps everybody in one picture. `LocalSeats` is for a lobby or a menu of your
  own, and `TestGame::plug_in_pad` for a test. See [the chapter on playing together](../../docs/sdk/together.md).
- In a browser every pad with the standard mapping is read, not the first pad alone. A pad with another mapping, which
  was read as if it had the standard one, does nothing.
- `start` in `thrum mcp` takes `beside`: the same game with other settings, as it was at a commit, or a recorded turn by
  the rules it was made with. Both step together, `picture` joins them, and `watch` finds the first tick at which they
  differ. *Play beside* on the tools page's Review tab does it with an open turn. See
  [the agent chapter](../../docs/sdk/compare.md#play-two-versions-side-by-side).
- A take keeps the files of the game it was made from, and a recording the layout of its actions. So a turn plays under
  rules that were edited since, and a saved rule that adds or removes an action keeps the running world.
- `thrum mcp` has a `screen` tool that reads the texts and controls on the screen and plays with a pointer, keys and a
  pad as a player does. A tool's hold on the clock no longer shows in the game's `Pause`.
- A run without a window plays no sound, reads no pad and keeps its saves in the project's `target` folder. `start` takes
  `slots` and `sound`.
- `thrum check --cook` brings changed art and sound into the game with no window.
- `thrum new` names a game after its folder, and `--template 3d-empty` starts one with a floor and one body.
- A game's own program answers `--help` with what it takes, and refuses an argument it doesn't know before it
  opens a window.
- `thrum shot throw --plan throw.json` films what a player does with the keys and the mouse, at 1 to 240 pictures a
  second. `thrum takes --record realtime --rate 120` captures a turn at another rate.
- A game that a tool holds paused holds its picture clock too, in Chrome and in a window as it did off the screen.
- `thrum check` tells of a layer that only one side of the game uses, of records nobody reads or loads and of an
  action map whose input context nothing enters. A running game tells of a prompt for a map that nothing reads and
  of a clip on a model that doesn't have it.
- A scene named without its values, such as `thrum shot --scene Results`, is refused with its fields and an example.
  A field of a scene or a record that is a word of Rust, such as `r#type`, is written `type` in RON.
- `Game::playtest` registers a scenario: a scene, a bot or a recorded run, when the play is over and the numbers to read.
  `thrum playtest` plays it over seeds and over values of a setting with no window, names the better value and
  how sure that is, and records the seeds worth opening. See
  [the testing chapter](../../docs/sdk/testing.md#play-it-a-thousand-times).
- `thrum takes` pairs two takes of a 3D game by their camera, replays a take in one run of the game, and reads the
  tick rate from the running game. `--tick-hz` is gone.
- A 3D game holds a steady rate by itself, in a window, in full screen, in Chrome and on an iPhone: the screen's
  own, or every second refresh where 120 Hz is out of reach. When the graphics chip is too slow for a scene, parts
  of the picture give way in an order that `Look::gives_way` sets, never below two thirds of the screen's size.
  `status` says in `look.rate` what gave way and why. See
  [when a device cannot keep up](../../docs/sdk/light3d.md#when-a-device-cannot-keep-up). Recorded frame times and
  offscreen runs prove it so far. Nobody has yet watched a 3D game hold its rate on a 120 Hz screen, in Chrome or on
  an iPhone.
- A 3D game draws only the solids that its picture shows, and only those into each layer of the Sun's shadows
  that can cast into it.
- A 3D picture with the standard look takes the graphics chip up to a sixth less time, most in a scene with many
  solids or lamps, and is the same to the eye.
- `--thrum-full-screen SECONDS` holds a game at full screen and prints every late picture.
- A `Camera3d` that a frame function replaces in every picture may go faster than two metres a picture. Only the
  start of that is a cut, and not every picture of it.
- `scene.weather(Weather::fair())` gives a 3D scene clouds that drift and a wind that rules read with
  `wind_at`. `turn_to` changes the weather over a time. It is part of the world, so a rewind and a late
  joiner see the same clouds, and a save that holds the `Weather` brings them back. See
  [the outdoors chapter](../../docs/sdk/outdoors.md).
- `Walker3d` finds its own way in 3D. `walk_to` and `run_to` send it to a place or after somebody, `walkers3d::step`
  among the scene's rules moves it round walls and other walkers, and `Walkable3d` tells a rule where one can walk. The
  ground is made from the level's solid pieces and follows every edit. See
  [the chapter](../../docs/sdk/minds.md).
- `Senses3d` lets a character see, hear and remember, with or without a `Walker3d`. `sees`, `lost` and `heard` answer a
  rule, an order that is given the whole of what they say is kept in mind until he gets there, and `walk_round` and
  `search` go from place to place by themselves. `Noises3d` carries a noise, or a cry that says where somebody is.
- `Key::Shift` can be bound, and is either of the two.
- `thrum new night --template stealth` starts a game with two guards to sneak past.
- `thrum mcp` has a tool `minds`, and F1's page a view Minds: what every character has in mind, in words, with the line of
  the rule that gave each order and why he does not see the others. Meanwhile the game draws the ground they know, their
  ways, what they see and the places they remember.
- A `Car` beside a 3D body puts four wheels under it, with an engine, brakes, steering that knows how far the tyres hold
  and as much help as you like. `Camera3d::chasing_my_character()` keeps up behind it, and a `Pull` in an action map says
  how far a trigger is down. See [the chapter](../../docs/sdk/cars.md).
- The tools page draws over a running 3D game: what its characters have in mind, or its joints, contacts and wheels. An agent
  gets either from `thrum mcp`'s `picture` with `show`, which also lists the joints in sight. See
  [the joints chapter](../../docs/sdk/joints.md#see-what-holds-what).
- `thrum mcp`'s `screen` tool pulls a pad's triggers part of the way.
- A tuple of up to eight components can be spawned.
- What a rule adds to a `Level3d` is drawn with its material as well as solid, a `Terrain` included, whose
  `material` sets how it looks. It goes from the picture when it is taken out.
- An orbiting `Camera3d` stays out of the ground and of the pieces of the level that are both drawn and solid,
  low roofs included, and goes gently back.
- A saved change to the code that builds a 3D level shows in the running world, and one that is refused says so.
- `Aim::walk` turns the push of a stick into the way it means to a player who looks along it.
- A rule and a frame function take up to eight parameters.
- An entity attached to another is drawn at its place on its parent, in 2D and 3D. It turns with it between
  ticks, goes where a frame function shows it and is hidden with it. Its `Pose2d` or `Pose3d` in a frame query,
  a camera that follows it, its light and a test's readings agree. In 3D it also grows with what a frame function
  does to its parent's size.
- A 3D model is drawn between the last two ticks, as a sprite is, when a picture covers more than one.
- Drawn level ground reaches the horizon wherever the camera is, and a camera with no place, or one above the
  air, no longer ends the game.
- `scene.each_frame` takes a tuple of functions. `Frame::my_character` is this screen's own character, and
  `Camera3d` has a `yaw` beside its `pitch`.
- A 3D game is drawn with the standard look and nothing set: smooth edges, contact shading, bounced
  light, reflections, bloom and an exposure that adapts as an eye does. `Game::look` takes a `Look`
  that turns a part off or up, and the `status` tool says what this device chose and why. A game
  that wants the old bare picture asks for `Look::plain()`.
- `Light3d` is a lamp in a 3D scene: a point, a cone or a glowing model that lights what is round
  it, with its brightness in lumens. `Shown<Light3d>` makes it flicker and `TestScreen::lights3d`
  reads the lamps a picture shows. See [the light chapter](../../docs/sdk/light3d.md).
- `Sky` gains `dusk`, `night`, `haze`, `land` and a `moon`. A `Sky` written out in full needs the new
  fields, or `..Sky::clear()`.
- Rules can use 3D space. `Collider3d`, `Space3d`, `Level3d` and `LevelMut3d` are the 2D calls with a
  `Vec3`: a character walks, jumps, climbs steps and is stopped by walls with one `move_shape`, and
  rules ask what is near, in sight or underfoot. `Ground::on` makes flat ground solid, `Terrain` is
  rolling ground from rows of heights, and a placed `Model` is solid by its real shape. See
  [the 3D chapter](../../docs/sdk/levels3d.md).
- `Transform3d` gains `follow`, `turn_y` and `moved`, and `Vec3` gains `UP` and `cross`. A 3D
  `teleport` is a cut in the picture, as a 2D one is.
- `TestGame::level3d` reads the committed 3D level.
- A game can use the versioned SDK through one dependency line. The default uses the released
  wgpu backend, with `pinned-metal` and the two template patches available for the native Mac paths.
  `thrum check` explains how to restore the pin without discarding the game's lockfile.
  In a Cargo workspace it reports the selected game's backend, not a sibling package's.
  The web runner never requires the Mac patches.
- A repeat `thrum run`, `serve` or `check` of an unchanged game compiles nothing: the rules check
  no longer changes what the game's build is keyed on, so Cargo finds every unit fresh.
- The workspace's default capture configuration no longer pulls SHA-2 assembly into
  Linux, Windows, or WebGPU builds. Default Mac builds still compress qualification spools.
- A rule that only enables, disables or moves an entity is followed by the query overlap check
  (`T0303`), and a refused or panicking glyph callback no longer makes the next step panic;
  a panicking glyph callback's error carries the panic's message.

## 0.1.0

- `thrum mcp` lets an agent start a development game offscreen, in a Mac
  window or in Chrome, then read and edit its committed world, drive input
  and time, read settings and profiles, and get submitted pictures with
  their tick endpoints. See the [agent guide](../../docs/sdk/agent.md).

- Standalone authoring commands and embedded 2D and platformer templates.
- The tool resolves the game's SDK source before cooking assets or building.
