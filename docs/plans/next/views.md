# More than one picture at once

Part 1 is the book: `docs/sdk/together.md`, `docs/sdk/views.md` and a section of `docs/sdk/agent.md`. Part 2 is for the
builder. Paths are those of commit `a645d5765`, under `crates/` unless they start with `docs/` or `tools/`. `synthetic`
is in `thrum-render/src`.

# Part 1. The book

## Play together on one screen

Up to four people play on one Mac or page by the rules of [a match](../../sdk/multiplayer.md), each with a camera.

```rust
use thrum::prelude::*;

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

`Walk` is the action map of [3D scenes](../../sdk/scenes3d.md#cameras), and the rest is as in a game for one. Somebody
presses **Start** on a second pad and says yes to the card that asks, and `hero` runs for them, as for anyone who joins.
The window splits, and each half has a camera and a `status` of its own.

- **Your frame functions run once for each person**, in each picture. `frame.my_character()`, `MyInput`, `Screen<T>`,
  `Ui` and `Rumble` are that person's. So one can have a menu open while another plays.
- **A game with `.multiplayer(..)` needs no other line.** As many can sit at one Mac as its match has seats, and some at
  this Mac and some far away is one match. `.local_players(LocalPlayers::one())` turns it off.
- `LocalPlayers::up_to(2).halves_of_the_keyboard()` seats two on one keyboard, in a game without a look. **Enter**
  joins. The second player has the arrows, Enter and the letters right of T, G and B. Bind each action for both hands,
  as in `#[bind(Key::Space, Key::Enter)]`. `thrum check` names one that lacks a key in either half.

### Who holds what

The first device pressed is the first player's. After that a pad on which nobody has pressed anything yet is **free**.

| Moment | What happens |
| --- | --- |
| **Start** is pressed on a free pad | A card asks for five seconds. **A** joins as the next player. **B** says it is |
| | your own pad, and that Start then does what it does in your game |
| Anything else is pressed on a free pad | Whoever was at the keyboard has changed to that pad |
| A second has joined | Each has the devices they used last. Keyboard and mouse stay together |
| A pad is unplugged, or its battery dies | Its player keeps the seat, and the next free pad that is pressed takes it. |
| | A card asks for one, and a game that is not in a match pauses |
| Somebody goes home | `LocalPlayer::leave` in your menu. The seat is free and the window closes over the gap |

The standard lobby lists who sits here too, and the card says when a match is full. Your own lobby takes `LocalSeats`
and draws no card: `iter()` is who sits here, `waiting()` the pad that asks, `join(pad)` seats it.

### How the window is shared

| Say in the scene | What it looks like |
| --- | --- |
| nothing | Two stand side by side. Three and four get a quarter each |
| `scene.split(Split::rows())` | Two lie one above the other, as racing games do |
| `scene.split(Split::shared())` | One picture for everyone, from one camera |
| `scene.split(Split::meeting())` | One picture while two are near each other, two when they part |

- **A camera fits its part of the window** as it would a window of that size, so a quarter shows all that a whole window
  shows, smaller. Two side by side lose width. Of two that lie, a `Camera3d` keeps the width it had alone and loses
  height, so nobody sees further round than alone. `Camera2d::fit` shows at least its width and height in every part,
  `fit_height` its height, and `exactly` puts its bars inside the part.
- A scene without `scene.players()`, such as a title, has one picture, and any pad works its menus.
  `scene.whole_window(clock)` is a frame function for the window and for nobody in it.
- In a shared picture frame functions run once, and `frame.my_character()` is the first player's.
  `Camera2d::fit(24, 14).keeping_us_in_view(40)` follows everybody here and widens to 40 units at most.
  `Camera3d::looking_at(..)` has it too.
- `Split::meeting()` is for two. While a third plays, everybody has a part of their own. Its halves keep the scale of
  the whole window. `thrum check` refuses it beside `.look(..)`.
- Two people in a lit 3D scene have 60 pictures a second on a television, and 30 on the panel of an M3 Max.

### What everyone hears

A sound in the world is as loud as it is to whoever is nearest. Say it as you would for one player: when two people's
frame functions play a sound from the same line at the same place, it plays once.
`if shot.by == me { audio.play(CLICK); }` plays once too. A sound that an entity carries has one voice, and where two
people's `Shown<Sound>` differ, the louder is heard. Music is the first player's.

### Test it

```rust
fn two_play(game: fn() -> Game) -> Result {
    let mut game = game().test()?;
    let pad = game.plug_in_pad();
    for button in [Pad::START, Pad::SOUTH] {
        game.pad(pad).press(button);
        game.step()?;
    }
    let friend = game.players().iter().nth(1).expect("a second player");
    game.screen_of(friend)?.advance(seconds(0.02))?;
    assert!(game.screen_of(friend)?.has_text("0 hits"));
    Ok(())
}
```

`game.unplug(pad)` pulls it out. An agent gives `seat` to `input`, and to `picture` for less than the window.

## Show a view in the world

A monitor, a scope, a mirror and a map are each a camera that stands in the world and something that shows what it sees.

```rust
const GATE: ViewName = ViewName::new("gate");

fn guard_room(mut entities: Entities) {
    let camera = View3d::new(GATE).toward(vec3(0, -4, -10)).fov(70.0).every(seconds(0.1));
    entities.spawn((Transform3d::at(0, 4, -20), camera));
    let screen = Model::cuboid(0.8, 0.45, 0.03).material(Material::monitor(GATE).glow(0.4));
    entities.spawn((Transform3d::at(2, 1.4, 0), screen));
}
```

| Part | What it does |
| --- | --- |
| `Material::monitor(NAME)` | A surface that gives off the view's finished picture. `.glow(0.4)` says how bright |
| `Material::window_onto(NAME)` | A surface that shows the light the view sees, in your exposure: a scope, a mirror |
| `ui.view(NAME, width, height)` | The view in the interface. A map from above is `.flat(120.0).plain()` |
| `Shape2d::rectangle(4, 3).showing(NAME)` | The view on a 2D shape, from a `View2d::fit(NAME, 60, 40)` |

- **It moves with what it is on.** `.toward(..)` turns with the entity, so a `View3d` attached to a car looks out of it.
  `.mirrored()` swaps left and right for a rear mirror. `BACK.nth(1)` names the second car's.
- `.size(512, 288)` is how finely it is drawn unless you say. `.every(..)` is the most often it is drawn, thirty times a
  second unless you say. **These views take turns, one in each picture:** at 60 a second two get their thirty, and eight
  get seven or eight. `status` says what each got. `Seconds::ZERO` is every picture, for one scope or mirror.
- **It shows what its player's screen shows:** the player on whose character it is attached, or else the first. So a
  lamp bobs in it as it does on that screen, and what `Shown<Model>` hides is hidden. To take a player's body out of
  their own view and leave it in every mirror, say `shown.of(me).hide_from_own_eyes()`.
- **It costs nothing while nobody sees it,** and gives way before anything else does. It is drawn without reflections,
  bloom and bounced light. `.plain()` leaves out shadows too, and `.full()` leaves out nothing.
- A screen that sees itself shows its last picture. A scene has room for eight names. A ninth is refused with its name.

## Play two versions side by side

*A section of [the agent chapter](../../sdk/agent.md).* `start` takes a second side:

| `beside` | What the second side is |
| --- | --- |
| `{"set":{"feel.jump_speed":16}}` | The same game with other settings |
| `{"source":"HEAD"}` | The game as it was at that commit, beside the files as they are now |
| `{"take":"baseline"}` | A recorded turn, played again by the rules it was made with |

From then on `time`, `reload`, `input` and `picture` go to both, and neither side starts a tick before the other has
finished the last. `picture` answers with one image of the two and their names. Tools that read take `"side":"a"` or
`"b"`. Name what matters with `"watch":{"resource":"Climb"}`, and `status` says at which tick the two first differed.

**To see what an edit did to a turn you recorded,** change the rule and `start` with the take beside. The first side
begins in the take's world and is given the take's inputs, under the new rules. The answer names what they cannot take
over, such as an action that has gone. Your own `input` then goes to the first side alone. For two takes:
`{"take":"lighter","beside":{"take":"baseline"}}`.

`thrum run --beside 'feel.jump_speed=16'` gives a person one window with both games, and every key works both. **Tab**
gives the controls to one side and back. On the tools page's **Review** tab, *Play beside* does it with an open take.

# Part 2. The build

## What is true now

| Fact | Where |
| --- | --- |
| The rules have four seats. A `ScreenState` is one person's | `thrum/src/game.rs:1640`, `thrum/src/frame.rs:991` |
| Only the first pad is read | `thrum-app/src/gamepad.rs:91`, `thrum/src/game/play/web.rs:667` |
| A link is a seat, and a machine predicts one stay | `thrum-network/src/session/client.rs:349` |
| `PreparedSynthetic` mixes scene and camera. Every texture but the Sun's maps exists twice, for two frames | `synthetic.rs:523`, `:2224` |
| Ten Sun layers round the camera, radius 4 m to 2,048 m, the first three drawn four times. They are kept from picture to picture, and only what changed in them is drawn | `synthetic/shadow.rs`, `synthetic/shadow/kept.rs` |
| A row's past counts only if the picture before this one wrote it | `synthetic.wgsl:81` |

## What it costs, measured

M3 Max, 24 December 2026, release build, off-screen, the standard look with rays, no governor, in the three places of
`examples/lamplight`. GPU ms at the 20th percentile of 90 to 300 pictures, the kinds drawn in turn, at a load of 18 to
74 with other programs on the GPU. "Shared" is a second half that leaves out the passes it would share.

| 1920 × 1080 | One whole view | Two halves that share nothing | 30 m apart | 8 m | 2 m |
| --- | --- | --- | --- | --- | --- |
| Yard, noon | 10.7 | 15.2 | 14.5 | 14.4 | 13.4 |
| Street, dusk, lamps | 16.8 | 21.0 | 19.3 | 19.1 | 18.1 |
| Room, night | 16.7 | 21.0 | 20.3 | 20.0 | 19.2 |

- **Sharing gives back 1 to 3 ms of 15 to 21, and mostly memory.** Probes would add 0.4 to 0.8 at 8 and 30 m (below).
  The Sun's maps cost 0.6.
- **Four quarters cost 1.6 to 2.3 whole views.** Any view takes the processor 2.2 to 3.6 ms. One whole view holds 1.23
  GB and a half 0.97 more, and 671 MB of each was Sun maps, which now hold 212. In 2D a half took 0.16 ms, with 5,000 moving circles.

Two people 8 m apart, drawn at two thirds of the screen's size. In brackets without bounced light and reflections:

| | One, 1920 × 1080 | Two, 1920 × 1080 | Two, 2560 × 1440 | One, the Mac's panel | Two, the Mac's panel |
| --- | --- | --- | --- | --- | --- |
| Yard | 8.4 | 11.8 (8.7) | 14.1 (10.8) | 18.6 | 22.9 (17.4) |
| Street | 12.4 | 15.6 (11.0) | 20.0 (13.7) | 28.2 | 30.1 (19.8) |
| Room | 11.8 | 15.0 (11.3) | 20.3 (14.6) | 30.3 | 33.7 (23.4) |

So two people have 60 pictures a second on a television, and on a 1440 display too, at night without those two effects.
**On the Mac's own panel of 3456 × 2234 they have 30,** in the room only just, and one person does not hold 60 there.

## Decisions

### Three owners: the world, a view and the window

- **The world,** once in a picture: meshes, materials, rows and where each was in the last picture, sky charts, cloud
  depth to the Sun, lamp maps, rays, a pool of Sun layers and probes, the world's half of an effect.
- **A view,** once for each: frustum, jitter, culling lists, light clusters, which Sun layers and probes it reads, air,
  exposure, contact shade, bounce, reflections, bloom, and every history under its own `HistoryKey.view`.
- **The window,** once: the governor, timing, each view's rectangle, the present, the capture, interface, speakers.

`PreparedSynthetic` becomes `SceneGpu` and a list of `ViewGpu`, and `FrameGraph` a scene graph that runs once and a view
graph that runs for each view and takes the scene's results from outside. `FrameHost::prepare_extracted` calls
`update_scene`, then `update_view` for each. `SceneSource::frame` answers with a list, of one for a game with one view.
`SceneContribution` gains `encode_view` and `views()`, 1 unless it says. Cooked models and terrain come first, then
water, then clouds. A scene with an effect that serves one view shows a shared picture and says so once by name.

**Scratch textures belong to nobody.** Depth, scene colour and bloom do not outlive a view's passes, so views of one
size use one set in turn, and so do both frames in flight. With the Sun's maps once, two half views that stand together
should hold about 0.7 GB, and up to 0.8 when they part. The GPU may then overlap less: time it.

**Turned down:** a host for each player, which is right only for two games side by side; one tall target, as MetalFX
needs a texture for each view and bloom reads across the seam; multiview, which draws from nearly one place.

### A camera fits its pane

A pane no wider in shape than the window keeps the vertical angle. A wider one keeps the window's horizontal angle and
loses height: 26 degrees of 50 for two that lie. In 2D the camera is given the pane as its window. **Turned down:**
cropping everybody at the window's scale, which makes four quarters four zoom lenses. Only `Split::meeting` does that.

### Only a view drawn in every picture has a history

A row has one past, the picture before. That is right for players, scopes and mirrors. A monitor drawn in every sixth
picture would move its camera by six and its rows by one, and smear. So a view that skips pictures is drawn at twice its
size each way without jitter, and four pixels become one after the display curve. In the measured places that took 3.0
to 3.9 ms, and MetalFX at the view's own size 3.1 to 3.7. **Turned down:** a row history for each rate.

### What two views share, and until when

| Work | One for both views while |
| --- | --- |
| A Sun layer of radius R | They are within R / 2 of each other |
| Probes, in four grids that reach 10, 20, 40 and 80 m | They are within a quarter of the grid's reach |
| The far height map, and the air shadows made from it | They are within 4 km |
| Sky charts, clouds round the eye, lamp maps, rays | Always. The sky is the first view's, a lamp the nearest eye's |

At 2 m all ten Sun layers are shared, in 20 maps and 212 MB. At 8 m eight, in 28 and 297. At 30 m six, in 33 and 350.

- **A shared layer is centred between the two** and wider by half their distance, so its texels grow by a quarter at
  most. Change its radius only when a view leaves the slack, or shadows swim. A layer is named by Sun, centre, radius
  and size, for item 7 of the roadmap too.
- **The layers that part first are the dear ones,** drawn four times. Try first to draw them once while they serve one
  of two views: that leaves 16 maps at 8 m and 15 at 30. Look at a near shadow's outline in motion before keeping it.
- **Probes keep one budget:** 2,000 are brought up to date in a picture, whoever they are for. So parting costs 38 MB
  and no time, and light that changes settles at half the pace.
- **Sizes follow the pane's scale.** A quarter draws everything half as large, so a layer of 1,024² is as sharp there,
  and four quarters far apart hold what one whole view does. Any other pane has the window's scale and keeps 2,048².

### A row dressed by a screen

`Shown<Model>` lets one screen hide, move or colour a thing. With one screen the row itself is changed
(`hosted/solids.rs`). With more, a row says **who** may see it and not which views. Each of the four screens has two
audiences: its player's own eyes, and its water mirrors with the views in the world that follow it. That is eight bits
however many views there are, and a view tests the one bit of its audience where it culls.

- A screen that dresses a row clears both its bits there and writes a copy that has them, after the scene's rows.
  `hide_from_own_eyes` clears the first bit and needs no copy. In 2D a screen's order list names the copy.
- **Two screens that say the same share one copy.** Compare the copies, and run all screens on one clock. Shadows and
  lamps come from the shared row, or the first copy that shows it. What is hidden still casts.

### The governor keeps one budget

The budget is for the GPU time of all the window's views, and players' views give way together, in the look's order. Two
thirds of the pane's own size stays the floor. `GivesWay::Views` comes first: views that take turns go to half their
rate, then a quarter, and those in every picture to two thirds of their size. For several players the rate is 120 while
that fits, else an even 60 with what may give way given. If even that does not hold, it is an even 30, and what fits
comes back. `status` and `frame_costs` name each view. On the Mac each is recorded on its own thread.

### Seats and devices

- **`Pads` replaces `PadRoute`'s one reading:** a list of `(PadId, PadReading)`. An id lives until that pad goes, and
  neither the Mac nor Chrome knows one that comes back. **`Seating`** (`thrum/src/game/seating.rs`) is plain logic: ids
  and presses in, `Ask`, `Join`, `Move`, `Lost` and `Back` out.
- **Start asks and does not join,** because the book's own menu opens with it (`docs/sdk/input.md:284`), and somebody
  who puts down the keyboard for a pad must not become two people. The card holds that press until answered.
- A lost pad makes nobody `Away`: that is for a lost machine and may remove the character. The first seat has the
  machine's saved profile, the others a new one that is not kept. In a recording each screen event gains a seat.

### Screens, and how they meet

`TestGame.screen` becomes a list, in seat order, with the window's own at the end. Each has its own `Interface` and
focus, and the mouse works only its owner's pane. [The two halves of the rules chapter](lane.md#the-split) move the same
600 or so uses, so land slice 3 after its slice 2. A frame function that takes `Session` runs for the first seat only.

In `Split::meeting` one camera looks at the middle until two characters are half a window apart, across or up.

- **The first split picture is the joined picture.** Each half starts as that half of the shared camera, with an
  off-centre projection. In half a second the camera eases to its own player and the projection to its pane's centre.
  Two centred cameras would jump: a tree at twice the characters' distance would step an eighth of the window.
- **Whoever is on the left gets the left half,** and keeps it while they are apart. A slanted divider would double the
  cost.
- They join at 0.45 of a window, or it would flicker: both cameras ease back to their halves of the shared one, and the
  divider goes. If they meet the other way round, or on the other axis, there is no way back, and the two fade into one.

### Two ears

`Listener` becomes up to four. For each voice the mix takes the loudest ear's gain, and a pan that is the mean of the
ears' pans, weighted by the square of their gains. Air, walls and Doppler are the nearest ear's, faded over 0.1 s.
Binaural modes fall back to stereo, as [in FMOD](https://fmod.com/docs/2.03/api/studio-api-3d-events.html).

- **One play for two screens.** `play` becomes `track_caller`, as `play_any` is, and a play is known by its line, its
  place and its list of sounds. The window plays the largest number that any one screen asked for in this picture, at
  the loudest volume, and only then chooses the recording and the pitch. Today each `Speaker` has its own counter and
  seed (`thrum/src/sound.rs:949`), so two would choose differently.
- **One voice for each sounding entity,** which the window owns. Each screen offers its `Shown<Sound>` volume times the
  gain at its ear. The loudest wins, with its pitch and muffling, faded over 0.1 s when another takes over.

### Views in the world

A `View3d` is one more `ViewGpu` with a smaller look: shared Sun layers no finer than its pixels need, and none of the
probes, contact shade, bloom and reflections. One sheet holds them all, half-float, laid out when the scene is prepared,
so one texture is bound however many there are. Each has two halves there: the last finished picture is read while the
next is drawn. A view is seen if the box of a surface that shows it is in a player's frustum. Of those that take turns,
the one longest overdue is drawn. A monitor has its own exposure and display curve, and `window_onto` passes light
through, scaled between the two exposures.

### Beside

- **Two programs, and one driver.** `tools/thrum-cli/src/mcp/beside.rs` holds two dev links and sends each call to both.
  It compares what is watched, as a setting makes digests differ from the first tick. `source` is a temporary worktree
  of the game, built against the shared engine build and removed at `stop`.
- **A take keeps the source it was made with,** `src/` and `assets/` as parts named by their hash, so equal files are
  kept once. Replay rightly takes no other rules (`docs/sdk/agent.md:307`), so the take's side is built from that and
  must give the take's rule set. An older take shows its kept pictures. The first side is a new turn and never called a
  replay. It gets the take's start by the hand-over that a saved rule uses, and its inputs by action name.
- **For a person, one window:** the Mac host loads two game libraries (`game/play/mac/host_dylib.rs`), gives each a
  `FrameHost` and presents both. One clock ticks both, and a panic in one is caught at the tick.

### Online

`Hello` asks for one seat, as today. Every further person at that machine takes one path at any time: `SeatRequest`
after `Welcome`, and `SeatAnswer` with a slot and a token of its own, or a reason: full, shut, ended. The world is there
already, so the join reaches all in the admitted set. `SeatRelease` lets one person go and keeps the link. An input
batch names its slot, and `local_stay` becomes a list. A lost link sends all its players away. On return `Hello` brings
the first token, and the others ask again with theirs. **Turned down:** a link for each seat, which runs the world twice
on one machine, and a number of seats in `Hello`, which can seat nobody later.

## Slices

Each is useful alone and brings its part of the book. 1 and 2 give the most for the least and touch different files.

1. **Two people, one picture.** `Pads`, `Seating`, the card, `LocalSeats`, the lobby's seats, `Split::shared`,
   `keeping_us_in_view`, halves of the keyboard, `plug_in_pad`, `Rumble::of(player)`. Every scene is shared until slice
   3. *Proof:* the table of Part 1 as tests, first of them somebody alone at the keyboard who picks up a pad and presses
   Start to pause, and stays one person. Two people play the platformer template for ten minutes, and it replays.
2. **Beside, for an agent.** `beside.rs`, `watch`, the joined picture, a take's source, *Play beside* on the Review tab.
   *Proof:* an agent given only the book records a turn, edits a rule, and finds the tick at which the two part.
3. **The window splits in 2D.** Screens as a list, panes, dressed rows, four ears, `seat` in `picture`, `Split::rows`,
   `whole_window`. *Proof:* the top-down template with four players at 120 Hz. In a test each pane equals, to the byte,
   what the same camera draws alone in a window of the pane's size.
4. **The scene parts from its view.** `SceneGpu`, `ViewGpu`, two graphs, a frustum for each view, scratch textures, one
   set of Sun layers. *Proof:* no exact picture changes, `lamplight` holds at least 300 MB less, and no pair is slower.
5. **Two players in 3D.** Panes, `views()`, histories, audiences, mirrors for each view, an even 60 or 30. *Proof,* in
   Chrome too: a first-person game in which each sees the other's body, and their own only in the water. A cut in one
   leaves the other alone.
6. **Two for less.** The pool, shared probes, recording on threads, one budget. *Proof:* paired runs of the same two
   views with sharing on and off, at 2, 8 and 30 m in the three places of `lamplight` and in the forest. In each place
   it saves at least 1.5 ms at 2 m and 1 ms at 8 and 30, and 330, 200 and 115 MB. Two in the street hold an even 60 for
   a minute at 2560 × 1440, and an even 30 on the Mac's panel.
7. **Views in the world.** *Proof:* a room of six monitors, a rear mirror and a scope. A picture in which a monitor is
   drawn costs at most 3 ms more than one in which none is, and nothing when nobody looks. A car that crosses a monitor
   leaves no trail, and the mirror shows the driver. Somebody who did not build it finds nothing wrong.
8. **Beside, for a person.** One window, two games. *Proof:* a designer picks the better of two jumps, blind.
9. **Some here, some there.** *Proof:* two on a Mac and two in Chrome play one match on the 150 ms profile. A second
   person joins and leaves in the middle, and one more is told that it is full. One link drops and both its players
   return.
10. **Meeting.** *Proof:* in a test the last joined picture and the first split one differ only by the divider. In 2D
    and 3D two people meet and part twenty times, circle and change sides, and nobody sees a jump.

## Open

- **Other branches.** Slice 4 waits for `vision/governed` (`GivesWay`), `vision/rays` (who updates probes) and
  `vision/scene-link` (memory by owner). SCENE-VIEWS and contracts C07 and C11 change with slices 3 to 7.
- **Chrome was not measured,** nor were the forest and water. Slice 5 times them. Under 30 a second, two start without
  reflections. In a wood the Sun's maps cost more than 0.6 ms.
- **Bindings.** Chrome's fullest scenes use all 16 textures. A surface with a view may lose its reflections.
- **Far apart.** A pilot and a diver share the first one's sky. A streamed world must load round every view.
