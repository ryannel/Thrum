# More than one picture at once

Part 1 is the book as it reads when the work is done: a chapter `docs/sdk/together.md`, a chapter `docs/sdk/views.md`
and a section of `docs/sdk/agent.md`. Part 2 is for the builder. Paths and line numbers are those of commit `a645d5765`,
under `crates/` unless they start with `docs/` or `tools/`. Examples start with `use thrum::prelude::*;`.

# Part 1. The book

## Play together on one screen

Up to four people can play on one Mac or one page, each with a pad, a camera, an interface and a part of the window. The
rules are those of [a match](../../sdk/multiplayer.md): a seat is a seat, whoever sits in it and wherever.

```rust
#[derive(Component)]
struct Hero { hits: u32 }

fn game() -> Game {
    Game::new("Duel").local_players(LocalPlayers::up_to(4)).scene(yard)
}
fn yard(scene: &mut Scene) {
    scene.camera(Camera3d::orbiting_my_character().look(Walk::LOOK));
    scene.players().spawn(hero).control(walk);
    scene.each_frame(status);
}
fn hero(joined: Joined) -> impl Spawn {
    (Hero { hits: 0 }, Transform3d::at(joined.player.index() * 2, 0, 0), Model::capsule(0.4, 1.7).standing())
}
fn walk(at: &mut Transform3d, walk: &Walk, tick: Tick) {
    at.position += walk.look.walk(walk.go) * (tick.dt() * 5);
}
fn status(heroes: Query<&Hero>, frame: Frame, mut ui: Ui) {
    if let Some(hero) = heroes.get(frame.my_character()) {
        ui.top_left(|ui| ui.text(format!("{} hits", hero.hits)));
    }
}
```

`Walk` is the action map of [3D scenes](../../sdk/scenes3d.md#cameras), and nothing else here is new to a game for one.
Somebody presses **Start** on a second pad, and `hero` runs for them, as for anyone who joins. The window splits, and
each half has a camera and a `status` of its own.

- **Your frame functions run once for each person**, in each picture. `frame.my_character()`, `MyInput`, `Screen<T>`,
  `Ui` and `Rumble` are that person's.  So one can have a menu open while another plays.
- **A game with `.multiplayer(..)` needs no other line.** As many can sit at one Mac as its match has seats, and some at
  this Mac and some far away is one match. `.local_players(LocalPlayers::one())` turns it off.
- `LocalPlayers::up_to(2).halves_of_the_keyboard()` seats two on one keyboard. **Enter** joins. The second player has
  the arrows, Enter, the right Shift and the number pad, the first the rest, so an action bound to both needs no change.

### Who holds what

| Moment | What happens |
| --- | --- |
| One person plays | Every device is theirs, as in any game, but for **Start** on a pad they are not using: that joins |
| A second has joined | Each has the devices they used last. The keyboard and mouse stay together, with one person |
| The keyboard's player presses anything but Start on a free pad | They change to that pad |
| A pad is unplugged, or its battery dies | Its player keeps the seat, and the character stands still |
| | A game that is not in a match pauses, and a card in that part of the window asks for a pad |
| | The next free pad that is pressed takes the seat |
| Somebody goes home | `LocalPlayer::leave` in your menu. The seat is free and the window closes over the gap |

A lobby of your own takes `LocalSeats`: `iter()` is who sits here, `waiting()` says that a free pad could join, and
`open(false)` keeps a round shut.

### How the window is shared

| Say in the scene | What it looks like |
| --- | --- |
| nothing | Two stand side by side. Three and four get a quarter each |
| `scene.split(Split::rows())` | Two lie one above the other, as racing games do |
| `scene.split(Split::shared())` | One picture for everyone, from one camera |
| `scene.split(Split::meeting())` | One picture while they are near each other, two when they part |

- A scene without `scene.players()`, such as a title, has one picture. Any pad works its menus.
- Nobody sees further than they would alone. A camera's `fov` is of the whole window, and a part of it is cropped.
- `scene.whole_window(clock)` is a frame function for the window and for nobody in it: a clock, the end of the round.
- In a shared picture frame functions run once, for the window, and `frame.my_character()` is the first player's. Look
  for the others with a query. With `Split::meeting()` each keeps an interface, in their part of the window.
- `Camera2d::fit(24, 14).keeping_us_in_view(40)` follows everybody at this machine. It widens as they part, to 40 units
  and no more. `Camera3d::looking_at(..)` has it too, in metres.
- `Split::meeting()` needs a camera that no player turns. `thrum check` refuses it beside `.look(..)`.

### What everyone hears

There is one pair of speakers. A sound in the world is as loud as it is to whoever is nearest, and both hear a sound
that has no place. Say it as you would for one player: when two people's frame functions play the same sound of the same
event, it plays once. `if shot.by == me { audio.play(CLICK); }` plays once too. Music is the first player's.

### Test it

```rust
fn two_play(game: fn() -> Game) -> Result {
    let mut game = game().test()?;
    let pad = game.plug_in_pad();
    game.pad(pad).press(Pad::START);
    game.step()?;
    let friend = game.players().iter().nth(1).expect("a second player");
    game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0);
    game.step_for(seconds(1))?;
    game.screen_of(friend)?.advance(seconds(0.02))?;
    assert!(game.screen_of(friend)?.has_text("0 hits"));
    Ok(())
}
```

`game.unplug(pad)` pulls it out, and `game.screen()` is still the first player's. An agent gives `seat` to `input` and
`picture` of `thrum mcp`, and a picture without one is the whole window.

## Show a view in the world

A monitor, a scope, a mirror and a map are each a camera that stands in the world and something that shows what it sees.

```rust
const GATE: ViewName = ViewName::new("gate");
const MAP: ViewName = ViewName::new("map");

fn guard_room(mut entities: Entities) {
    let camera = View3d::new(GATE).toward(vec3(0, -4, -10)).fov(70.0).every(seconds(0.1));
    entities.spawn((Transform3d::at(0, 4, -20), camera));
    let screen = Model::cuboid(0.8, 0.45, 0.03).material(Material::monitor(GATE).glow(0.4));
    entities.spawn((Transform3d::at(2, 1.4, 0), screen));
    let above = View3d::new(MAP).toward(vec3(0, -1, 0)).flat(120.0).plain();
    entities.spawn((Transform3d::at(0, 80, 0), above));
}
fn map(mut ui: Ui) {
    ui.bottom_right(|ui| ui.view(MAP, 180.0, 180.0));
}
```

| Part | What it does |
| --- | --- |
| `Material::monitor(NAME)` | A surface that gives off the view's finished picture. `.glow(0.4)` says how bright |
| `Material::window_onto(NAME)` | A surface that shows the light the view sees, in your exposure: a scope, a mirror |
| `ui.view(NAME, width, height)` | The view in the interface |
| `Shape2d::rectangle(4, 3).showing(NAME)` | The view on a 2D shape, from a `View2d::fit(NAME, 60, 40)` |

- **It moves with what it is on.** `.toward(..)` turns with the entity, so a `View3d` attached to a car looks out of it.
  `.mirrored()` swaps left and right for a rear mirror. `BACK.nth(1)` names the second car's.
- `.size(512, 288)` is how finely it is drawn, and that is what it has unless you say. `.every(..)` is how often, thirty
  times a second unless you say. `Seconds::ZERO` is every picture: use it for a scope and a mirror.
- **It costs nothing while nobody sees it.** It is not drawn when no surface that shows it is in anyone's picture. When
  a device falls behind, these views are drawn less often before anything else gives way.
- It is drawn with the Sun, shadows, sky and lamps, without reflections, bloom and bounced light. `.plain()` leaves out
  the shadows too. `.full()` gives it everything your own picture has, for a scope that fills half the window.
- A screen that sees itself shows its last picture. A scene has room for eight names. A ninth is refused with its name.

## Play two versions side by side

*A section of [the agent chapter](../../sdk/agent.md).* `start` takes a second side:

| `beside` | What the second side is |
| --- | --- |
| `{"set":{"feel.jump_speed":16}}` | The same game with other settings |
| `{"source":"HEAD"}` | The game as it was at that commit, beside the files as they are now |
| `{"take":"baseline"}` | A recorded turn, played again from its own start |

From then on `time`, `input`, `reload` and `picture` go to both. Neither starts a tick before the other has finished the
one before it, so they stay in step whatever each costs. `picture` answers with one image of the two and their names.
Tools that read take `"side":"a"` or `"b"`. Name what you care about with `"watch":{"resource":"Climb"}`, and `status`
says at which tick the two first gave different answers.

```sh
thrum run --beside 'feel.jump_speed=16'
```

That gives a person one window with both games, and every key and pad works both. **Tab** gives the controls to one side
and back. On the tools page's **Review** tab, *Play beside* does it with any take that is open.

# Part 2. The build

## What is true now

| Fact | Where |
| --- | --- |
| Rules have four seats without a network: a roster, and input for each | `thrum/src/game.rs:1640`, `game/input.rs:39` |
| One `ScreenState` holds all that is one person's, and `player` says whose | `thrum/src/frame.rs:991` |
| Only the first pad is read, for `Player::FIRST` | `thrum-app/src/gamepad.rs:91`, `thrum/src/game/play/web.rs:667` |
| A link is a seat, and a machine predicts one stay | `thrum-network/src/session/client.rs:349` |
| `PreparedSynthetic` mixes the scene with one camera, and `HistoryKey.view` is 1 | `synthetic.rs:523`, `:1657` |
| Every texture, Sun maps too, exists for each of two frames in flight | `synthetic.rs:2224`, `runtime.rs:108` |
| Sun maps lie round the camera's place, whichever way it looks | `synthetic/shadow.rs:860` |
| A mirror's view has no history and stands on the main camera's vertical | [SCENE-VIEWS](../SCENE-VIEWS/DESIGN.md) |

## What it costs, measured

M3 Max, 24 December 2026, release build, off-screen, the standard look on the Apple tile recipe with rays, no governor.
The three places of `examples/lamplight` drawn by one host at 1920 × 1080 and two hosts at 960 × 1080, which share
nothing, in turns, 480 pictures each. GPU medians in ms, at a load of 50 to 60, other programs on the GPU too.

| | One whole view | One half | Two halves over one whole, middle half of the pairs |
| --- | --- | --- | --- |
| Yard, noon | 9.9 | 6.9 | 1.39 (1.31 to 1.53) |
| Street, dusk, lamps | 16.7 | 10.0 | 1.21 (1.10 to 1.47) |
| Room, night | 15.6 | 9.8 | 1.25 (1.19 to 1.32) |

- **A view costs 3.5 to 4 ms before its pixels,** and in the yard 3 ms more for each million of them.
- **About a quarter of a half view can be shared.** Without the Sun's maps, lamp maps, probes and air shadows the second
  half took 0.77 of the first (0.71 to 0.97, 12 runs, load 30 to 74). So two halves that share would cost 1.1 to 1.25.
- **Preparing a view takes the processor 2.2 to 3.6 ms,** whatever its size, 1.8 to 3.1 of it recording about 55 passes.
- **Memory is the worst of it.** One whole view holds 1.23 GB, a half 0.97 more and one of 64 × 64 0.77. By their sizes
  671 MB of each is the Sun's maps: 20 of 2,048² for each frame in flight. A pixel takes about 200 bytes.
- **In 2D it is nothing.** 5,000 moving circles took the GPU 0.32 ms whole and 0.16 for a half. A second screen takes
  the processor about 0.6 ms, when rows are read from the world once.

By these numbers the yard at full screen, at two thirds of the panel's size, takes 14 ms for one player and 18 for two.
So 60 pictures a second for two players there need slice 6 and a little given way, and 120 is out of reach.

## Decisions

### Three owners: the world, a view and the window

| Owner | What it holds |
| --- | --- |
| **The world,** once in a picture | Meshes, materials, levels, rows and where each row was in the last picture |
| | Sky charts, sky light, the reflection cube, cloud depth to the Sun, lamp maps, the ray structure |
| | A pool of Sun layers and probe volumes, and the world's half of an effect |
| **A view,** once for each | Camera, jitter, culling lists, level of detail, light clusters |
| | Which Sun layers and which probe volume it reads |
| | Air in front of the eye, exposure, contact shade, bounce, reflections, bloom |
| | Its reconstructor and every history, an effect's too, under its own `HistoryKey.view` |
| **The window,** once | The governor, the pace of pictures, timing, each view's rectangle |
| | The display curve's headroom, the present, the capture, interface sheets, speakers |

`PreparedSynthetic` becomes `SceneGpu` and a list of `ViewGpu`. `FrameGraph` becomes two: a scene graph that runs once,
and a view graph that runs for each view and takes the scene's results as outside resources.
`FrameHost::prepare_extracted` calls `update_scene` and then `update_view` for each. `SceneSource::frame` answers with a
list. A game with one view has a list of one, and there is no branch for it.

Water mirrors stay as they are and belong to the view that asked. Turned down:

- **A host for each player.** That is what was measured: almost 2 GB for two halves, and every mesh and texture twice.
  It is right for two *games* side by side, whose worlds differ.
- **One tall target with two viewports.** MetalFX needs a texture for each view, and contact shade, bloom and
  reflections read their neighbours across the seam.
- **Multiview and vertex amplification.** They draw one list of objects from nearly one place, as a headset does.

### Scratch textures belong to nobody

Depth, scene colour, the bloom chain and the like do not outlive a view's own passes. Views of one size use one set in
turn, and so do both frames in flight, as one queue runs them in order. Only histories and outputs are kept apart. With
the Sun's maps once, two half views should hold about 0.8 GB, where one whole view holds 1.23 today. The GPU may then
overlap two pictures less. Time it in pairs, and keep two sets of what loses.

### What two views share, and until when

| Work | One for both views while | Otherwise |
| --- | --- | --- |
| A Sun layer of radius R | They are within R / 4 of each other | One each |
| The far height map | They are within 4 km | One each |
| Probes | They are within 4 m | Two volumes of 38 MB that take turns, so light changes at half the pace |
| Sky charts, clouds traced round the eye | Always, from the first view's place | |
| Lamp maps, rays | Always. A lamp matters as much as it does to the nearest eye | |

- **A shared layer is centred between the two** and wider by half their distance, so its texels grow by an eighth at
  most. At 8 m apart, seven of ten are shared. Change its radius only when a view leaves the slack, or shadows swim.
- **Sizes follow the pane.** A Sun layer is 2,048² for a view as high as the window and 1,024² for one half as high,
  because its texels are then as large on the screen. Four quarters far apart hold what one whole view does.
- A layer is named by Sun, centre, radius and size. A view asks for ten, and the pool gives those that serve. Item 7 of
  the roadmap, which redraws a layer only where something moved, needs the same names: build them once.

### A row dressed by a screen

`Shown<Model>` lets one screen hide, move or colour a thing. With one screen the row itself is changed
(`hosted/solids.rs`). With two, a hero hides his body from his own eyes only.

- Each row gets a mask of the views that draw it as it is, eight bits, tested where a view culls. A view that dresses a
  row clears its bit and writes a copy in rows of its own after the scene's. In 2D its order list names the copy.
- **Two views that say the same share one copy.** Most dressing depends on time alone, such as embers that bob. So
  compare the copies, and run all screens of a window on one clock.
- **Shadows come from one copy:** the shared row, or the first view's that shows it. What a player hides still casts.
- For `Shown<Light3d>` the first view that dresses a lamp decides, or each view would need lamp maps.

### Effects say how many views they can serve

`SceneContribution` gains `views(&self) -> usize`, 1 unless it says, and `encode_view`, called for each view between
`encode_upload` and the draws. Cooked models and terrain come first (`thrum-asset-gpu`), then water, then clouds. A
scene with one that serves only one view shows a shared picture and says so once by name (T0219, or the next free code).

### The governor keeps one budget

The display waits for the whole window, so the budget is for the GPU time of all its views together. All players' views
give way together, in the look's order, so nobody has the poor half. Two thirds of the pane's own size stays the floor.
`GivesWay::Views` comes first in the standard order: views in the world go to half their rate, then a quarter. `status`
lists every view with its time, size and rate. Passes carry their view, so `frame_costs` can say "view 2".

Each view is recorded on its own thread, into its own command buffers, submitted in order. Chrome records in turn.

### Seats and devices

- **`Pads` replaces `PadRoute`'s one reading:** a list of `(PadId, PadReading)`. An id is the controller object on the
  Mac and the page's `index` in Chrome, and lives until that pad goes. Neither knows a pad that comes back, so a waiting
  seat takes any free pad that is pressed.
- **`Seating`** (`thrum/src/game/seating.rs`) is plain logic without a device: ids and presses in, `Join`, `Move`,
  `Lost` and `Back` out. It clears what the lost device held.
- Start joins, and not any button: a person who puts down the keyboard for a pad must not become two people. Set
  `GCController.playerIndex`, so the pad's lights show its seat. An iPhone or iPad seats one, as touch has no owner.
- A lost pad makes nobody `Away`: that is for a lost machine and may remove the character.
- **Saves and settings** are the machine's. The first seat has its profile, the others a new one that is not kept.
- **Recordings** hold input for each seat already. Each screen event gains a seat, and the header a new number.
- Each screen has its own `Interface` and focus. The mouse works only the pane of its owner.

### Screens

`TestGame.screen` becomes a list, in seat order, with the window's own at the end. [The two halves of the rules
chapter](lane.md#the-split) move the same 600 or so uses, so land slice 3 after its slice 2, or as part of it: its
`Screen` holds the list. A frame function that takes `Session` runs for the first seat only.

`Split::meeting` has no threshold to set. While together the camera looks at the middle. The window splits when two
characters are half a window apart, across or up. Each then already stands where the middle of his own half will be, so
the picture does not jump on that axis. The other axis eases for 0.3 s. It joins at 0.45, or it would flicker. The
divider stands or lies and never slants. With a slanted one each 3D view would cover almost the whole window, and the
cost would double. On joining, one view keeps its history and is soft for about eight pictures while the divider fades.

### Two ears

`Listener` becomes up to four. For each voice the mix takes the loudest ear's gain, which cannot jump when another
becomes the nearest. The pan is the mean of the ears' pans, weighted by the square of their gains. Air, walls and
Doppler are the nearest ear's, faded over 0.1 s. Binaural modes fall back to stereo, much as in FMOD.

A play is known by its line of source (`Speaker::takes` has it), its asset, its place and its event. Two screens that
say the same in one picture are one play, and one screen that says it twice gets two. **Turned down:** one ear for the
machine, which leaves the other player deaf, and a key that the maker has to invent.

### Views in the world

A `View3d` is one more `ViewGpu` with a smaller look: temporal edges at its own size, shared Sun layers no finer than
its pixels need, and none of the probes, eye, bloom and reflections. So it escapes most of the 3.5 ms above.

- **One sheet holds them all,** half-float, laid out when the scene is prepared. So one texture is bound however many
  views a scene has. Each rectangle has two halves: the last finished picture is read while the next is drawn.
- **Whether it is seen** comes from the processor: the box of each surface that shows it, against each player's frustum.
- **At most one is drawn in a picture,** the one longest overdue, but for those that ask for every picture.
- A monitor runs the display curve on its own exposure and gives off the result. `window_onto` passes light through,
  scaled between the two exposures.

### Beside

- **Two programs, and one driver.** `tools/thrum-cli/src/mcp/beside.rs` holds two dev links and sends each call to both.
  A step ends when both have answered.
- `experiment` already sets a setting and a take already replays from its start. `source` is new: a temporary worktree
  of the game, built against the shared engine build and removed at `stop`.
- **Compare what is watched, not digests:** a setting is part of the world, so digests differ from the first tick.
- **For a person, one window:** the persistent Mac host loads two game libraries (`game/play/mac/host_dylib.rs`), gives
  each a `FrameHost` and presents both in one pass, each in its rectangle. One clock ticks both. A panic in one must not
  take the other along: catch it at the tick, as a reload does.

### Online

A link asks for a number of seats in its `Hello` and gets that many slots or none. An input batch names its slot. The
client predicts one stay for each of its own, and `local_stay` becomes a list. A lost link sends all its players away
and its token brings all of them back. The host's own seats go through `stage_local` with a slot. The protocol number
rises. **Turned down:** a link for each seat, which runs the world twice on the machine that has two pictures to draw.

## Slices

Each is useful alone. 1 and 2 give the most for the least and touch different files.

1. **Two people, one picture.** `Pads`, `Seating`, `LocalPlayers`, `LocalSeats`, `Split::shared`, `keeping_us_in_view`,
   halves of the keyboard, `plug_in_pad`. `Rumble` gains `.of(player)`. Every scene is shared until slice 3. *Proof:*
   the table of Part 1 as tests. Two people play the platformer template for ten minutes, one goes on with another pad
   half way, and the recording replays to the same digest.
2. **Beside, for an agent.** `beside.rs`, `watch`, the joined picture, *Play beside* on the Review tab. *Proof:* an
   agent given only the book finds the tick at which two jump speeds part, and a person plays both.
3. **The window splits in 2D.** Screens as a list, panes, a view of sprites, lights and interface for each, dressed
   rows, four ears, `seat` in `picture`, `Split::rows`, `whole_window`. *Proof:* the top-down template with four players
   at 120 Hz. In a test each pane equals, to the byte, what that player gets alone with the same crop.
4. **The scene parts from its view.** `SceneGpu`, `ViewGpu`, two graphs, scratch textures, one set of Sun layers. One
   view as before. *Proof:* no exact picture changes, `lamplight` holds at least 300 MB less, and no pair is slower.
5. **Two players in 3D.** Panes, models, terrain, `views()`, histories, masks, mirrors for each view. Nothing is shared
   yet but the scene. *Proof:* a first-person game in which each sees the other's body and never their own. Pane against
   window is within the noise of two runs. A cut in one leaves the other's history alone. The same in Chrome.
6. **Two for little more than one.** The pool, shared probes, recording on threads, one budget. *Proof:* on `lamplight`
   and the forest, two halves cost at most 1.25 of one whole view when near and 1.4 when apart, in paired runs. At full
   screen two players in the yard hold an even 60 for a minute, with what gave way named in `status`.
7. **Views in the world.** *Proof:* a room of six monitors, a rear mirror and a scope. The six cost under 1 ms of a
   picture together and nothing when nobody looks. Somebody who did not build it finds nothing wrong with any of them.
8. **Beside, for a person.** One window, two games. *Proof:* a designer picks the better of two jumps, blind.
9. **Some here, some there.** *Proof:* two on a Mac and two in Chrome play one match on the 150 ms profile. One link
   drops and comes back with both its players, and all worlds agree.
10. **Meeting.** *Proof:* two people meet and part twenty times, in 2D and 3D, and neither notices the first cut.

Each slice brings its part of the book. SCENE-VIEWS and contracts C07 and C11 change with 3 to 7.

## Open

- **Other branches.** `vision/governed` culls the SDK's solids for each view and brings `GivesWay`, `vision/rays`
  changes who updates the probes, and `vision/scene-link` prints memory by owner. Slice 4 waits for all three.
- **Chrome was not measured,** nor were four 3D views, the forest or water. Slice 5 times them. Under 30 a second, two
  start without reflections.
- **Bindings.** Chrome's fullest scenes use all 16 textures. A surface that shows a view may have to give up the
  reflection copy for the sheet. Slice 7 counts them.
- **Live pictures on the page** go through a PNG each. Slice 2 measures how many a second that gives.
- **Far apart.** A pilot and a diver share the first one's sky. A streamed world must load round every view.

Sources: [split screen in Unreal](https://forums.unrealengine.com/t/2722648),
[many ears in FMOD](https://fmod.com/docs/2.03/api/studio-api-3d-events.html).
