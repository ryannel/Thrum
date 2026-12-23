# Rules beside the picture

Part 1 is the book page as it will read when this is built. Part 2 is for the builder. Paths and
line numbers are those of commit `cd0ce13ab`.

# Part 1. The book page: `docs/sdk/smooth.md`

# Keep the picture smooth

On the Mac and the iPhone, rules and pictures run side by side. While a tick is being worked out the screen goes on
drawing: the camera turns with the mouse, menus answer, effects and music play on. In Chrome they take turns, so a long
tick there holds the picture still. There is nothing to switch on.

You only think about it when the work gets heavy: a big scene to build, a crowd that thinks, or one long job.

## Enter a big scene

Building a level can take a second. The scene the player is leaving stays on the screen until the new one is ready.
`while_loading` names a frame function to draw over it:

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

#[derive(Scene, Default)]
struct Valley;

fn valley(scene: &mut Scene<Valley>) {
    scene.camera(Camera3d::looking_at([20.0, 12.0, 20.0], [0.0, 0.0, 0.0]));
    scene.on_enter(build);
    scene.while_loading(wait);
}

fn build(mut level: LevelMut3d) {
    let wave = |at: i32| Angle::turns(Num::from(at) / 32).sin();
    let heights = (0..513).map(|z| (0..513).map(move |x| wave(x) * wave(z) * 3));
    level.load(&Terrain::from_heights(heights, 1), GROUND);
}

fn wait(mut ui: Ui, frame: Frame) {
    let dots = 1 + (frame.seconds() * 3.0) as usize % 3;
    ui.modal("Into the valley", |ui| {
        ui.text(".".repeat(dots));
    });
}
```

- It appears once entering has taken a tenth of a second, so a quick scene never flashes it. In Chrome one picture of it is
  drawn before the work starts, and stands still until the scene is ready.
- The new world does not exist yet. A `Res` or a `Query` in it reads the scene being left.
- A key pressed during a long load is not carried into the new scene.
- A game's first scene is built before anything is on the screen, so begin with a small one, such as a title.

## Think in turns

A rule that asks a costly question for every member of a crowd seldom needs every answer every tick.
`tick.turn_of(entity, seconds(0.2))` is true for each entity once in every fifth of a second, and shares the crowd out
over the ticks between:

```rust
use thrum::prelude::*;

const PEOPLE: Layer = Layer::new("people");

#[derive(Component)]
struct Guard {
    target: Option<Entity>,
}

fn look_around(space: Space3d, mut guards: Query<(Entity, &Transform3d, &mut Guard)>, tick: Tick) {
    for (me, at, guard) in &mut guards {
        if tick.turn_of(me, seconds(0.2)) {
            let near = space.nearest(at.position).on(PEOPLE).except(me).within(20).first();
            guard.target = near.map(|person| person.entity);
        }
    }
}
```

A new guard waits for its first turn, up to that fifth of a second.

## Do a long job in steps

A search for a path or a chess move is one long job, with nobody to share it out to. Keep how far it has got in a
resource, and do a fixed number of steps each tick:

```rust
use thrum::prelude::*;

#[derive(Resource, Default)]
struct Search {
    tried: i32,
    best: Option<Vec3>,
    slope: Num,
}

fn find_landing(level: Level3d, mut search: ResMut<Search>) {
    for _ in 0..100 {
        if search.tried == 64 * 64 {
            return;
        }
        let (x, z) = (search.tried % 64 - 32, search.tried / 64 - 32);
        search.tried += 1;
        let Some(height) = level.ground_height(x, z) else { continue };
        let Some(beside) = level.ground_height(x + 1, z) else { continue };
        let slope = (beside - height).abs();
        if search.best.is_none() || slope < search.slope {
            search.best = Some(vec3(x, height, z));
            search.slope = slope;
        }
    }
}
```

Count steps, never time: a rule has no clock, so that a replay does the same work. A frame function can show `tried` as a
progress bar. A level can go up the same way, some pieces in each tick, and then the picture moves in Chrome too.

## How long a tick may take

| Tick, on the player's machine | Mac, iPhone | Chrome |
|---|---|---|
| Under 4 ms | What rules move answers as fast as it can | Smooth |
| Up to 16 ms, at 60 ticks a second | Smooth, and what rules move shows one or two pictures later | Pictures may be missed |
| Longer | Smooth, and the game runs slower than life | Both |

While you develop, the game says so in the terminal, once for each rule, and names the one that takes longest:

```text
T0402: a tick takes 21 ms and has 16.7 ms, so the game runs at 70% speed. `look_around` takes 17 ms of it.
Share its work out with tick.turn_of, do it in steps, or ask about fewer things. See `thrum docs smooth`.
```

**Profile** on the [tools page](../../sdk/tools.md) lists every rule's time. `thrum mcp`'s `status` has `tick_ms`, also in a session
with no window, so an agent can check a rule's cost without playing.

Notice:

- A tick never delays the camera's turn, menus or effects outside Chrome. What a rule places by the player's look follows a
  tick or more behind it, so draw a crosshair or a held gun in a frame function that reads `MyInput`.
- A frame function runs with the picture on every machine, so a heavy one costs pictures. Work the answer out in a rule,
  keep it in a resource, and let the frame function read it.
- In a match nobody's game slows down alone. Everyone waits for a host whose ticks take too long, and a guest that can't
  keep up is dropped.

*Changes to other pages.* `errors.md`: **T0402** | A tick takes longer than it should. | Shorten or share out the rule the
message names (smooth). `numbers.md`: `tick.turn_of` beside `tick.every`. `howto.md`: "Show a loading screen",
"Give a crowd heavy thinking", "Do a long job without a pause". `agent.md`: the new `status` fields. `saves.md`: a save asked
for on the screen holds the newest tick, which can be a few past the picture, and `Written` names it.

# Part 2. Build notes

## The idea

**The rules leave and come back.** Everything the rules own is one movable value, `Box<Rules>`. The picture thread holds it.
When a tick is due, it goes to a worker with the player's input, and the worker hands it back with one immutable
`Published` for each tick. We call that a *trip*. While the rules are out, the picture draws from what they published. While
they are home, everything that needs the real world (tools, reload, rewind, a trace) runs on the picture's thread with
today's code. There is one owner at every moment, enforced by the move: no shared world, no lock, no messages for tools.

## What runs where

| | Picture: input, camera, frame functions, UI, extraction, encode | Rules: ticks, history, saves |
|---|---|---|
| Mac window | render actor (`thrum-app/src/app/render_actor.rs:312`) | a `FrameWorker` named `thrum rules` |
| iPhone | render owner (`thrum-app/src/ios/render.rs:331`) | the same worker |
| Chrome | the page's thread | the same trip, run on the spot |
| Tests, `thrum serve`, `run --offscreen`, `shot`, `trace`, `--replay` | the caller | on the spot, so each picture is exactly its tick |

**Chrome keeps one thread.** A worker with shared memory needs a cross-origin isolated page, which takes response headers
that many static hosts do not send. Rust's wasm atomics also need a nightly compiler and a rebuilt standard library, and
Thrum builds on `stable`. A worker with its own memory and messages runs on any host, but the rules could never come home, so
tools, reload and rewind would each need a second path. A trip already carries what recordings serialise, so that way stays
open. Take it up when a released web game has ticks that turns and steps cannot shorten.

## What exists (checked)

| Piece | Where | Use |
|---|---|---|
| The world steps inside the picture's callback, up to 32 ticks at once, then an overload that skips a picture | `thrum/src/game/play/hosted.rs:392`, `:1474`; `thrum-render/src/runtime.rs:1997` | Rebuilt around the trip and `Pace` |
| `TestGame` holds rules, screen, saves, recorder and tools | `thrum/src/game.rs:1173`, `step` at `:1422` | Split in two |
| Frame functions read only `&State`, a page, the event ring, saves and screen values | `thrum/src/frame.rs:350` | Already the right shape |
| A one-slot worker that takes a value and returns one | `thrum-render/src/frame.rs:158` | Carries the trip. Its `recv_timeout` is documented for shutdown only: change that comment, it becomes a call in each picture. Dropping it detaches the thread and `shutdown` waits 100 ms |
| A ring of four immutable pages, each with its own previous tick | `thrum-core/src/sim/snapshot_ring.rs:6` | Six where there is a worker |
| `PublicationMode::Defer`: a tick with no page | `thrum-core/src/sim/runtime.rs:122` | For ticks no picture can show |
| A clock sample from a fraction and a rate | `thrum-core/src/clock.rs:140` | How `Pace` answers the renderer |
| A held transition, entered by the next tick, in digests and images | `thrum/src/runtime.rs:634`, `:1047` | Gives Chrome a picture before a long entry |
| Frame threads take the interactive class through a hook | `thrum-core/src/sim/frame_threads.rs:13`, `thrum-app/src/app/frame_class.rs` | Export `starting` and call it before each trip. iOS needs the same hook |
| Per-rule timing | `thrum/src/dev.rs`, `scene/program.rs:1301` | Names the rule in T0402 |

## The split

`TestGame` becomes `{ rules: Box<Rules>, screen: Screen }` with the same public methods. In a window the first field may be
away: `enum Seat { Home(Box<Rules>), Away }`, private to `hosted.rs`.

| `Rules` owns | `Screen` owns |
|---|---|
| `runtime`, `authority` with its `State` and `Program`, `candidate`, `history` | `frames`, `views`, `effects`, `ScreenState`, the event ring |
| pending commands, a restore in progress, shared settings | the `Sampler`, local settings, bindings |
| save captures and conditions, `Storage` writes, autosave | `SaveView`: slot bytes, status, what may be saved now |
| the match session and prediction's undo (slice 5) | lobby panel, tickets, smoothing of the predicted character |
| digests, rule costs | the recorder, `dev_link`, `Pace` |

What the picture needs of `Program` (names, rate, prefabs, content, tiles, limits, input bindings) goes into an
`Arc<Facts>`. A reload or content edit makes a new one at home and gives it to both.

```rust
/// One committed tick as the screen may see it. Nothing in it changes again.
struct Published {
    at: Endpoint,                       // epoch, timeline and tick
    page: Option<Arc<PublicationPage>>, // none for a deferred tick
    state: Arc<State>,
    events: EventBuffers,
    can_save: Vec<TypeId>,
    saves: Vec<(Slot, SaveStatus)>, // what changed
    digest: Option<u64>,            // while recording
    cost: TickCost,                 // whole tick, longest rule
}
struct Trip { rules: Box<Rules>, first: Offered, then: Offered, asked: ScreenRequests, ticks: u32 }
struct Back { rules: Box<Rules>, published: SmallVec<[Published; 4]>, failed: Option<Error> }
/// What the worker says while it is out. Atomics, read by the picture.
struct Beacon { rule: AtomicUsize, entering: AtomicUsize }
```

- **`Arc<State>` costs less than today.** `RuntimeHistory::commit` copies the whole state twice a tick
  (`thrum-core/src/sim/history.rs:278`). Keep `Arc<S>` there: move the old one into the window, write the new one once into a
  recycled one (`Arc::get_mut`, or allocate when a picture holds it), and lend that to `Published`.
- **Lookups by entity.** The picture asks the live world in `camera.rs:59`, `camera3d.rs:51`, `models.rs:30`,
  `game.rs:1776` (`record_pose_cuts`), `screen.rs:381` (`draw_sample`: `handle` and `capacity`), `hosted.rs:1326`, `:1364` and
  `:2165`, `solids.rs:339` and `extraction.rs:101`, `:108` and `:236`. The `Screen` keeps one map from identity to slot
  instead: each page it shows applies its `structural_events()`, a baseline page remakes it, and a lookup checks
  `page.stable_id(slot)`. Capacity is in `Facts`.
- **Every `Published` passes through the screen in order**, even one that is never drawn. That is when its events enter the
  ring, its cuts are noted and a scene entry resets the interface (`collect_frame_events`, `record_pose_cuts` and
  `sync_input_state` move here from `step`). No sound or burst is lost.
- **Save conditions leave the picture.** `prepare_save_picture` (`game/save.rs:977`) runs every condition in every picture.
  They run once for each published tick, which fills `can_save`.

## One picture, step by step

`World::advance(now)` on the picture's thread:

1. Drain devices into the `Screen`. This never waits.
2. `try_recv`. If the rules came back, take the box home and queue what they published. A new `scene_entry` lands (below).
3. If home: pump `dev_link`, take a pending reload, rewind or panel setting.
4. If home and a tick is due, write the trip's input to the recording and send it: sampled controls, commands, replies,
   pause, scene and save requests. `first` carries the presses. `then`, for a second tick, carries the held controls alone,
   as `finish_sample` leaves them now.
5. Wait for the trip if `Pace` says so, and take it home. If another tick is due by then, send it and do not wait.
6. Choose what to show. `WorldAdvance::tick_cpu` is the time this thread waited, so `render_cpu` (`runtime.rs:2581`) stays
   right with `is_threaded` false.

Presses collect until a tick takes them, so a tap during a long tick is not lost. A paused game sends a trip with no ticks
when there is something to do. The worker runs the ticks, publishes each, then runs the saves. The ring gets six pages,
because the picture may hold three and a trip may publish two. A trip of more than two ticks defers all but the last two; the
events and cuts of the others still travel. A tick that commits a held scene with a `while_loading` view ends its trip. So
does a refused tick, with its error, and the host stops as it does today.

## Time

`Pace`, a new file `thrum/src/game/play/pace.rs`, replaces `TickClock` for solo play in a window or a page. Replays and
engine scenes keep `TickClock`; matches keep the session's clock. It is plain arithmetic with no threads. The model in
[`lane-pace.py`](lane-pace.py) runs these rules, and its cases become the unit tests.

`FrameWorld` gains `fn aim(&mut self, next: NextPicture) {}` with an empty default, so its other implementers do not change.
`FrameHost::advance` and `admit_world` call it just before `world.advance`. `NextPicture` has `lead`, which is the host's
`presentation_lead`, and `work`, which is the last picture's `render_cpu`.

| Value | How it is made |
|---|---|
| `interval` | The median of the last 16 gaps between display targets (`now + lead`) |
| `spare` | `interval`, less the longest `work` of the last 16 pictures, less 1 ms |
| `typical`, `slow` | The mean cost of a tick, and the second longest trip, over the last second. A trip that entered a scene is left out |
| `late` | Zero while `slow` fits in `spare`. Otherwise `slow` rounded up to whole intervals. It moves at a tenth of real time, so a change never shows as a jump |
| `speed` | 1. When the mean time from sending to taking home is over 1.03 tick lengths for each tick, 0.95 tick lengths over that mean |
| `pos` | Game time in ticks. It moves by the gap between display targets, at most 1/15 s, times `speed` |

- **Send** when home and `pos` has passed a tick not yet sent: the ticks that are due, but no more than fit in one
  `interval` at `typical`, and at least one.
- **Wait** when this picture needs the tick that is out, when another is already due, or when `speed` is under 1, and only
  if the trip should be home within `spare`, by `typical`. Never wait longer than `spare`.
- **Show** `place = pos − 1 − late`, in ticks, plus `lead` when the display is no faster than the ticks. The picture is
  tick `n = ceil(place)` at `alpha = place − (n − 1)`, and never past the newest tick.
- **Let go.** If a tick that should be in by now, `min(place, floor(pos − late))`, is not, the picture holds at the newest
  and `pos` goes back by the difference. Time spent standing still is never caught up: no spiral, no jump after a stall.
- **Land** (`land(tick)`), after a scene entry, a rewind, a restore, a reload or a resume: `place` is exactly that tick, and
  nothing is owed. `late` and `speed` stay.

`Pace` answers the renderer with `ClockSample::driven(now, alpha, speed / tick length, tick length)`, read at `now`: the lead
is already counted. That keeps `tick_due_time` at or before the observation, as effects need.

**On the spot** (Chrome, and every target until slice 3), `late` is zero and the picture runs its ticks itself: the ones that
are due, no more than fit at `typical` in the rest of a thirtieth of a second or in the time the picture's own `work` takes,
whichever is longer, and at least one.

What the model gives, for 3 ms of picture work and a lead of one picture. *Answer* is from the picture that takes a press to
the one that shows its whole effect. A press also waits half a tick on average to be taken, as now.

| Tick | 120 Hz: motion | Answer | 60 Hz: motion | Answer |
|---|---|---|---|---|
| Today, 4 ms | uneven at 120 Hz | 16.7 ms | even | 16.7 ms |
| 4 ms | even | 25 ms | even | 16.7 ms |
| 12 ms | even | 42 ms | even | 16.7 ms |
| 15 ms | even | 42 ms | even | 33 ms |
| 21 ms | even, 69% speed | 68 ms | even, 72% speed | 63 ms |

The first 8 ms at 120 Hz buy even motion: today `alpha` stops at 1 on some pictures under a display lead, which
`docs/plans/EFFECT-GRAPH/DESIGN.md:279` records as 3.2 m and 36.8 m where 20 m was due. Look, camera turn, UI and effects read
the hand and the picture's clock, so no row delays them. One tick of 300 ms in a light game holds the world for that
long and leaves `late` at zero. In Chrome the model gives 60 pictures and full speed for a 5 ms tick, 30 and full speed for
12 ms, 20 and a third for 40 ms, and full speed for a 5 ms tick at 30 pictures a second.

## Entering a scene

- `Scene::while_loading(view)` keeps one frame callback in `Definition`. While it shows, it runs instead of the old scene's
  frame functions, over the old world's last page, with a fresh `Interface`. A `Res` the old scene lacks is refused with
  "the scene being left has no such resource, and the new one is not ready".
- `Beacon::entering` is set at `Step::Install` (`scene/program.rs:2085`). The picture draws the view once the trip has been
  there for 0.1 s.
- **Chrome needs a picture first.** When a rule asks for such a scene, `Step::Choose` (`program.rs:2062`) moves the request to
  `state.held` unless it came from there. The next tick enters it, on every target, so a replay agrees. The scene being left
  runs one more tick. When the screen asks (`Request::scene`, or a restore), the page's host keeps the request back for one
  picture and draws the view in that one.
- **Presses.** If the entry took over 0.1 s, drop the presses made since its trip left, before the next trip is packed. In
  Chrome they arrive after the callback, so drop the presses that the first `advance` after the entry drains. Keep releases,
  held keys and the look. A quick restart drops nothing.
- The first page of a scene is a full one. Extraction writes every row and uploads on the picture's thread. A terrain is
  already spread over pictures (`hosted/level_models.rs` on the branch `vision/kit3d`). Slice 4 measures the rest, and spreads it the same
  way if it misses a refresh.
- Building in parts costs more than it should: each edit remakes the level, and `kept` (`level3d.rs:308`) searches every old
  piece for every new one. Slice 4 looks up by entry first.

## `turn_of`

`Tick::turn_of(entity, every: Seconds) -> bool`, in `time.rs`:

```rust
let turns = every.ticks(rate).div_ceil(cadence).max(1); // cadence: the rule's own `.every` in ticks, or 1
let mixed = identity.wrapping_mul(0x9E37_79B9_7F4A_7C15);
let slot = (u128::from(mixed) * u128::from(turns)) >> 64; // 0 to turns - 1
(elapsed / cadence + slot as u64) % turns == 0            // elapsed: what `Rule::active` tests `.every` against
```

`Tick` gains `cadence` and `elapsed`. Identities rise by one for each spawn, so without the multiplier guards that each come
with a gun would use half the turns. By calculation, 200 identities that step by 1 to 13 put 14 to 26 in each of ten turns.
Counting the rule's runs lets it sit in a rule with `.every`.

## When the game says so

A development build times every tick and every rule, two clock reads each. All four messages are T0402 and end with the
advice on the page. Each is printed once for each rule in a run. A tick in the third row is left out of the first two.

| When | Text |
|---|---|
| The mean tick is over its length for a second of play | ``a tick takes 21 ms and has 16.7 ms, so the game runs at 70% speed. `look_around` takes 17 ms of it.`` |
| Chrome, the mean is between 4 ms and that | ``a tick takes 9 ms, and in Chrome that comes out of the picture's time: keep it under 4 ms. `look_around` takes 7 ms of it.`` |
| One tick over 100 ms that entered no scene | ``one tick took 1.9 s, and the world stood still for it. `reply` took all of it.`` |
| A trip out for five seconds | ``the world has waited 5 s for `reply`, which is still running.`` (from the `Beacon`) |

`status` is answered by the `Screen`, so it works while a rule hangs. It gains `tick_ms` (mean and longest of the last
second), `late_ms`, `running_ms`, and `speed`: the ticks shown in the last second over the tick rate. `frame_costs` gains
`tick_ns`, `spare_ns` and `waited_ns`, from slice 1.

## What must keep working

| Thing | How |
|---|---|
| **Same world, whatever the timing** | A tick depends on its admitted inputs, which travel in the trip and are recorded. Timing only decides which tick a press lands in, as today |
| **Rewind, live reload, `thrum mcp` step and edits** | At home, one trip away at most. `Hosted::apply` leaves a reload for the next picture while the rules are out. Queued `Published`s of the old timeline are dropped, as `Source::page` does (`hosted/picture.rs:74`), which now asks for the shown page |
| **Recording** | Two lines for each tick under a new header, `THRUM RUN 2`. The input is written before the trip leaves, so a crash or a hang keeps the tick that caused it. The digest and the screen events that happened while the tick before was shown follow when it is first shown. A retried restore writes its input again and the last one counts. A tick with no second line replays unchecked. `ScreenEvent::Queued` names the tick that admitted it. Files with header 1 still read, here and in `tools/thrum-cli/src/launch.rs:364` |
| **Saves** | Requests go into a shared list that the worker empties at the start and end of each trip, so one asked for while the rules are out is taken by that trip. One asked for while they are home leaves at the end of that picture. The worker hands the bytes to `Disk` itself |
| **Save and quit** | A save counts as in flight from the request, in the counter `disk.rs` already waits on at exit (`save/disk.rs`, `in_flight`), so every way of quitting waits, at most ten seconds |
| **Pause** | `Pace` stops when the shown state is paused. A trip already out finishes: two ticks at most in the usual case |
| **A panic in a rule** | The rules are gone with the worker. The game ends as it does today, the error names the rule from the `Beacon`, and the recording has the input that did it. Nothing is left to inspect or rewind; replay the recording under `thrum trace` |
| **Hidden window, lost graphics device** | Pictures drive trips, so no pictures means no trips |
| **A phone's few fast cores** | The query pool starts a worker for every core but one (`scoped_workers.rs:101`). On iOS leave two free, for the picture and the rules |
| **A game that does not need it** | Tests, windowless hosts and web builds have no worker: `FrameWorker` is not compiled for wasm |

**Online play** stays on the spot until slice 5. Then `RunningGame`'s three kinds (`game/multiplayer/live.rs:64`) hold `Rules`
where they hold `TestGame`, and a match trip is "advance the session to `now`", one with every picture that finds the rules
home. Late packets wait in the transport's own thread. The position to show is the session's `playout`, returned with the trip
and carried on to the picture's time at its rate; `match_alpha` (`hosted.rs:1230`) reads that. The session decides its own
catching up, so `Pace` only lends its rule for waiting. A guest's correction re-runs several ticks at once, which is the best
reason to do it.

## Cost

| What | Mac | Chrome | Source |
|---|---|---|---|
| Tick and page, 95th percentile, 10,000 / 100,000 entities, engine only | 61 / 514 µs | not recorded | `docs/design/decisions/G2-GENERIC-SIMULATION.md:32` |
| A crowd's tick, median, 2,000 / 5,000 / 10,000 bodies | 0.57 / 2.1 / 5.0 ms | 0.65 / 2.3 / 5.6 ms | `.orchestrate/evidence/SIM-2D/planning-probe.md`, one thread |
| 1,000 rigid bodies in contact | 7.7 ms, busy Mac | 12.2 ms, busy Mac | `audit/sim.md`. Records disagree; none is from a quiet Mac |
| 8 ms of work beside a full build, 95th percentile | 10 ms at the interactive class, 194 ms without | - | `frame_class.rs:5` |
| `State` copies in the history, each tick | 1, was 2 | 1, was 2 | `history.rs:278` |
| Handing a trip over and back | not recorded: two wakes. Measure in slice 3 | none | - |

**Memory.** No second world. Two more pages where there is a worker: about 1.3 MB each at 10,000 bodies, by the estimate in
`docs/plans/SESSION/DESIGN.md:376`. Up to four `State`s: resources, the roster and shared level pointers.

## Slices

The 3D builders are editing `hosted.rs`, `reload.rs`, `solids.rs`, `level3d.rs`, `entity.rs` and `scene/program.rs`. Slice 1
can start with `pace.rs`, its tests and `turn_of`; the rest waits until they have landed.

1. **Time that lets go, and a game that says why.** `Pace` on the spot, `aim`, T0402, the new fields, `turn_of`.
   *Proof:* the model's cases as tests of `Pace`. In Chrome, a 40 ms rule draws about 20 pictures a second, the terminal names
   it, and a 5 ms rule at 30 pictures a second runs at full speed. On a 120 Hz Mac a post passing the camera moves evenly.
   `turn_of` is even for identities that step by 2, 5 and 10, and gives every entity a turn inside a rule with `.every`.
2. **Two halves.** `Rules`, `Screen`, `Published`, `Arc<State>`, the slot map, the recording's two lines. Everything still runs
   on the spot. Mostly moves: 256 uses of `.authority` in 41 files, 594 of `.screen` in 57, and it needs `crates/thrum/src/game`
   to itself. *Proof:* every SDK test and retained recording gives the same digests, and traces the same pictures. No function
   that draws takes `&Rules`.
3. **The trip, for solo play on the Mac and the iPhone.** `Seat`, the worker, waiting, six pages, saves on the trip, the
   thread class on iOS, the phone's cores, quitting and the hang message.
   *Proof, seen:* a 3D game walked for a minute at 120 Hz with a 12 ms rule, then a 21 ms one, one of them using `par_each`. It
   keeps the picture rate it has without the rule and moves evenly at 1x, slower with the second; then the same on a phone. Its
   recording replays on the spot to the same digests. *Proof, tested:* a rule waits on a channel the test holds. Meanwhile ten
   pictures are drawn, the look turns in each, a tap made then arrives in the next tick, and a save followed by quitting is on
   the disk. A rule that panics leaves a recording that ends with its input.
4. **Big scenes and big saves.** `while_loading`, presses, the first page of a scene, level edits by entry. `Disk` keeps the
   bytes it last read, so a title page that calls `peek` in every picture stops opening the file each time.
   *Proof:* the page's valley, made to take a second. On the Mac the dots never stop, in Chrome one picture shows them, a key
   pressed meanwhile does nothing, and the valley opens from its first tick. A save of the largest size, asked for in every
   second of a walk, leaves no gap in the picture intervals. 2,000 pieces go up at 40 a tick inside 4 ms.
5. **Matches.** Start only after slice 3 has run on a quiet Mac. *Proof:* a guest on the 250 ms profile whose corrections take
   40 ms keeps its picture rate, a late joiner to a 10,000-body match does not stall the host's window, and all three targets end
   with one digest.

The book page and its links land with slice 4; `turn_of`, T0402 and the table with slice 1, worded for one thread until
slice 3. Slice 3 also corrects `docs/design/CONTRACTS.md:92` and `docs/plans/GAME-SDK/DESIGN.md:422`. Judge 3 to 5 with paired
runs on a quiet Mac; the wait and the spare time are in the frame report.

## Considered and dropped

- **`WorldLane` as it is.** It runs its own clock and takes the latest control state from a mailbox. An SDK tick needs counted
  presses, commands, replies, saves, tools and reload, and each would need a message and an answer.
- **Always one tick late**, as pipelined engines are. It would delay every light game, and most are light.
- **Catching up after a stall.** It plays the missed time in a jump, and a heavy game never gets clear of what it owes.
- **Showing a moment by the display's time alone, as today.** It answers 8 ms sooner at 120 Hz and moves unevenly.
- **Guessing ahead** by stepping a copy of the world to the picture's time. It runs rules and a copy at every picture.
- **Background jobs for makers.** They ask which tick an answer lands in. Turns and steps answer that by being ordinary rules.
- **A loading scene of the maker's own.** It works with what exists, but takes six times the code and flashes.

## Sources

[Isolation headers](https://developer.chrome.com/blog/document-isolation-policy) ·
[wasm atomics](https://doc.rust-lang.org/stable/rustc/platform-support/wasm32-unknown-unknown.html) ·
[Bevy's pipelined rendering, not built for wasm](https://docs.rs/crate/bevy_render/0.18.0/source/src/lib.rs) ·
[Godot's return to single-threaded web exports](https://godotengine.org/article/progress-report-web-export-in-4-3/).
