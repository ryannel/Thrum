# Find out why it did that

A rule did nothing, a key was ignored, a picture came late or a corner is too dark. These calls of
[`thrum mcp`](agent.md) say why, and `thrum trace --live --tick 42` answers the same from the command line.

| What is odd | Ask |
|---|---|
| A rule failed, or does not come back | [`log`](agent.md#read-what-the-game-says) |
| A rule did nothing, or a value is wrong | [`trace_input`](#trace-a-key-press-or-touch) for the tick |
| A key, a click or a touch did nothing | `trace_input` with that `input` |
| What was held in a turn somebody played | [`trace_input` with `ticks`](#read-the-controls-for-a-turn) |
| A character stands still | [`minds`](minds.md#see-what-they-think-and-test-it) |
| The game is slow | [`picture` with `costs`](#read-what-a-frame-cost), [`profile`](#find-a-slow-rule-in-a-crowd) |
| Something in the picture is wrong, and you want its name and its line | [`pixel`](#ask-what-a-pixel-is) |
| A place in 3D is too dark, too bright or the wrong colour | [`pixel` with `parts`](#ask-why-it-looks-as-it-does) |
| A sound was not heard | [`status`](sound.md#find-out-why-a-sound-was-not-heard) |

## Trace a key press or touch

Take the tick from `status` or `time`, and call `trace_input` with `{"tick": 42, "pictures": true}` while the game stays
open. Without `pictures` the answer comes sooner. It plays that tick again in a world of its own, so the live game stays
where it is, and says what each step of the tick did.

Read `routing` for the hit control, suppression reason, frame handlers and
action transitions. Then follow `rules` in scene order to see which rules ran,
which maps they borrowed, and their writes. A map borrow identifies the bound
fields the rule could read.

A rule that ran has a row in `queries` for each query it takes: what the query
`needs`, and how many live entities it `matched` of how many there are. When it
matched none, `excluded_by` lists each need that kept entities out. `excluded`
counts the entities that fail that need, and `alone` those that fail nothing
else, so a need with entities `alone` is the one to look at. `events` says how
many events were waiting for the rule. A control has `characters`: each seat it
ran for, that player's character and the components it was given. A rule that ran
and changed nothing also has `why`, which says this in a sentence, such as
"matched none of 3 entities: 1 entity has everything it needs but
`With<Frozen>`".

`changes` has a row for each value the rule wrote, and for what it asked of the
SDK: an `offer` it opened, closed or answered, a `player` it added, removed or
gave a character, a `bot_input` it set and a `save` it requested.

In `screen.changes` a sprite, shape, tile or temporary effect has
`world_bounds` (left, bottom, width, height in world units) and `bounds` (left,
top, width, height in viewport pixels) for its extracted quad. A transparent
margin can make the changed pixels occupy less of the screen than the quad.
In a 3D scene a `model/<entity>` entry has the place and turn of the model and
the box it has on the screen, and `held` when
[the player holds it](feel.md#hold-something-in-first-person) in front of the eye.
There `effects`, `lines` and `decals` list what
[`Draw3d` drew](feel.md#show-a-burst-a-stream-and-a-flash-of-light), with the pixel it is at.
`focus` identifies the selected node. `focus_highlight` records the node and
pixel rectangle of its visible highlight. A touch on the modal scrim can
hide the highlight while leaving the selection and world unchanged.
A `sound/<entity>` entry describes a continuing voice. The `sounds` and
`rumble` lists contain requests made across this input and its resulting picture.
With pictures, `screen.pixels` compares the two submitted frames at
fraction one. Its bounds are inclusive left, top, right and bottom pixel
coordinates, or null if nothing changed. MCP returns the earlier image first.
Each frame includes the SHA-256 of the submitted PNG. The CLI returns both paths
and preserves earlier pictures when another probe changes the same tick.

### Try another input at that tick

`input` asks what a key, a pad's button, a click or a touch would have done: `key:Space`, `pad:South`,
`click:420,260` or `touch:180,640`. Places are in pixels of the `width` and `height` you give, 960 by 540
otherwise. To match the live view, give `trace_input` the two numbers of a picture's `extent`, as in
`{"tick": 42, "input": "touch:480,291", "width": 960, "height": 553}`.

`routing.source` says what you see. `probe` is an input that was not there, tried in place of the frame's own, so its
digest can differ from `recorded_digest`. A press that was there selects the recorded one. `admitted_recording` means that
only the actions and commands were kept. To trace an action you sent with `input`, leave `input` out here: a key tests
how the screen handles the key, menus and pauses included.

### Trace from the command line, or a saved run

```sh
thrum trace --live --tick 42 --input key:Space --pictures target/live-trace
thrum trace roof.thrum-rec --tick 42 --message-format=json
thrum trace roof.thrum-rec --tick 42 --input key:Space --pictures target/trace --width 480 --height 270
thrum trace roof.thrum-rec --tick 42 --web --pictures target/web-trace
```

`--live` reads the game that `thrum run` or an agent has open in this folder. A game keeps its last few thousand ticks:
`recording.first_tick` and `recording.latest_tick` in `status` are the range. A reload of the world begins a new one, whose
first tick to trace is the one after it. For more, record from the start with `thrum run --mac --record roof.thrum-rec`.
In `trace_input` give the file as `"recording": "roof.thrum-rec"`, and `"target": "chrome-webgpu"` to replay it in Chrome.

Use the rules the recording was made with. `T0901` means the tick is outside it, `T0902` that the source is missing or
another, and `T0903` that the input or the arguments are wrong.

## Read the controls for a turn

For a live solo session with `recording.inspect`, call `trace_input` with
`{"tick":42,"ticks":44}`. This reads ticks 42 through 85 in one replay.
The live game stays where it is. Use the values the rules received. A
short key tap can begin and end between ticks.

- `result.start` is the tick and digest just before the turn. `initial`
  gives the controls already held then, keyed by seat and full map name.
- If present, pass `result.experiment` straight to `experiment` after
  rewinding to that start. It shows the last tick. Replace `frames` to
  see the turn unfold. The plan covers complete button holds and digital
  steering from neutral. Check the replay against the live picture before
  editing. Partial holds, multiple presses, analogue controls and turns
  beyond the plan limits can return just the trace.
- Each entry in `changes` has an `at` offset and an `actions` list.
  Each action gives its map `path`, `before` and `after`. Unchanged maps
  retain their previous values. `digests[at]` covers every tick, including
  ticks with no changes.
- For example, an axis that becomes −1 at offset 3 and returns to zero
  at 8 is a five-tick steer. Give `experiment` the action `{"at":3,"ticks":5,"map":"Pilot","field":"steer","edit":{"kind":"steer","x":-1}}`
  in its `actions`, [starting](compare.md#repeat-a-turn-from-the-same-tick) at tick 41.

To try a live turn again, pause and call `time` with `{"operation":"mark"}`.
Resume, play, then pause within the mark's limit. Request the range **before
rewinding**. Use the marked tick plus one as `tick`, and the difference
between the two paused ticks as `ticks`. Check `result.start` against the
mark, then rewind and use the offsets. Leave out physical keys when
replaying. Local UI events and side effects stay live.

A range spans 1 to 120 ticks of the retained recording. Shorten it if the answer is too long.

## Find a slow rule in a crowd

Build the 2,000-entity [crowd from the tools-page chapter](tools.md#find-out-what-is-slow).
Start it offscreen and ask for the `enemy` prefab. Start a profile, step
several ticks, and use `events` to collect the rule and frame events. Rule
rows identify the scene, phase, rule and elapsed nanoseconds. Compare the
rows within several ticks. The `redundant_scan` rule should dominate the
rule table without a corresponding increase in a render pass. It only
writes `Scratch`, which no gameplay rule reads. Stop the subscription and
the game, remove that rule from the schedule, and repeat the same steps.
Use a picture and committed reads to verify the crowd still moves as before.

If a moving object is missing from a picture, subscribe before taking it.
Use the committed reads from the two ticks alongside the PNG. The position
is the older position plus the reported fraction of the difference to the
newer one, unless the game deliberately cuts the object's presentation
history. A setting or edit acknowledged before a picture request is in
the newer commit named by that picture or an earlier commit.

## Read what a frame cost

A frame cost report explains one submitted picture in numbers.
It names the picture's capture `session` and `submission`, and every number
in it comes from that submission alone, even when several frames finish out
of order. Call `picture` with the arguments `{"costs": true, "step": 1}`.

`step` steps one tick in the same frame the picture captures, so the report
holds the rules that tick ran. A picture of a held tick serves no tick, so its
report has no rule time and says so: that is not a zero. The reply is the
picture with a `costs` object beside its `result`. To read the same report again
later, while the game keeps it (its last eight pictured submissions), call
`frame_costs` with the arguments `{"session": 41, "submission": 212}`.

An unknown or expired session is refused. `frame_costs` with `operation` of
`start` keeps costs for every later picture, `gpu: false` leaves GPU timing
off, and `stop` ends it. Until you ask, the game reads no clock and keeps no
table for it: `status` reports `frame_cost_work` and `profile_work` once either
is above zero.

A report has `schema` `thrum.frame_costs/1`, `state` of `ready` or `pending`
(the frame has not finished on the GPU yet; read again), the drawn `tick`,
`fraction`, `extent`, `view` and the world `digest`, and these sections:

| Section | What it holds |
|---|---|
| `host` | Host CPU time in nanoseconds. `tick.ns` is the world's advance: its `rules` in the order your scenes write them, each with `ns` and `runs`, and `outside_rules`, the named remainder (input, the dev link and tick scheduling). Rules and remainder add up to `tick.ns` exactly. Then `extract_ns`, `upload_ns`, `encode_submit_ns`, `render_ns` and the call's `wall_ns`. |
| `gpu` | GPU timestamps, a different clock that is never added to host time. With `state` of `timed`, each pass has its `name`, `category` and `state`: `timed` with `ns` (zero is a real measurement), `not_run`, `unmeasured` (ran without a timer) or `cleared`. `timed_span_ns` runs from the first timed pass's begin to the output's end. A timed pass also has `begin_ns` and `end_ns`, its counters as offsets from the span's start (`ns` is `end_ns - begin_ns`; either may lie outside the span), `alone_ns`, its time in the span with no other timed pass running, and `outside_span_ns`. Passes may overlap (on a Mac's tile-based GPU their times add to more than the span), so `split` cuts the span at those endpoints: `alone_ns`, `shared_ns` with each piece's sharing `passes` in `shared`, and `uncovered_ns` (no timed pass ran) sum to `span_ns`. Shared time belongs to no pass, and time outside the span is in none of the three. A frame with no timed span, or a pass without endpoints, has `split` `unavailable` with a `reason`. Never add pass times to read the frame's GPU time; read the span. Otherwise `state` says why there is no GPU time: `not_requested`, `no_timestamp_queries` (the adapter has none) or `timing_fault`, with a `reason`. |
| `sprites` | `world_rows` and `frame_rows` accepted, `draws`, `shaded_pixels` beside `output_pixels` (their ratio is the overdraw; `null` with `shaded_pixels_reason` when costs started with `gpu: false`, because the sprite pass measures coverage only in timed frames), rows waiting on a sheet, rows naming a missing frame, rows the interface dropped, and `uploads` in rows and bytes. |
| `memory` | Each cooked sheet the frame bound, once, by name, with `pages`, `extent`, `format` and logical `bytes`; `sheet_bytes`, their total; and `row_storage_bytes`, the sprite rows' storage at its capacity. These are your game's own 2D content, not a driver or process total. |
| `inapplicable` | What this kind of frame does not count, each with the reason. |

A 3D game's report has the same `host` and `gpu`. Its `sprites` is
`unavailable`, and these sections say where the frame went:

| Section | What it holds |
|---|---|
| `systems` | GPU time by the system that drew: `alone` lists each `system` with the `ns` when nothing else ran, the greatest first, `shared` the time several ran together, `unowned_ns` what no system claimed and `idle_ns` the gaps. They add to `span_ns`. |
| `culling` | How many instances were `judged`, `drawn` and `culled`. When nothing culls, a `reason`. |
| `lights` | Lights the frame `left_out` or `clamped`. |
| `choices` | One row for culling, the Sun's shadows and each part of [the look](light3d.md#the-look): what was `asked`, what was `chosen` and `why` they differ. |
| `memory` | GPU bytes by owner, the greatest first: `targets`, `lighting`, `cooked models` and so on, each with its `parts`. `device_bytes` is the driver's total and `unowned_bytes` the rest. |

A number that nobody has is `null` or missing beside a `reason`. It is never
given as zero.

To find what made a frame slow, compare two reports that differ by one change.
A rule given more work raises that rule's `ns`. Twice the sprites doubles
`world_rows`. A stack of full-screen sprites raises `shaded_pixels` by the
stack's area. A second sheet adds its bytes to `sheet_bytes` once, and another
sprite on a sheet already drawn adds nothing.

From a saved recording, `thrum trace run.thrum-rec --tick 40 --costs
--message-format json` replays to the tick and adds `costs` for the picture
of it, and `trace_input` takes `costs: true` for the same report. A replay's
picture serves no tick of its own, so its rules read as above.

## Ask what a pixel is

Take a `picture`, find the thing you mean in it, and call `pixel` with
`{"x": 480, "y": 400}`, the place in pixels of that picture from its top left.
The answer names what was drawn there, in 2D and in 3D:

```text
{"pixel": [480, 400], "extent": [960, 540], "identity": {
  "says": "model crates/barrel, made at src/rules.rs:41, in front of ground arena of thrum/grass.",
  "things": [
    {"kind": "model", "entity": "3f…", "prefab": "crates::BARREL", "asset": "crates/barrel",
     "file": "assets/crates/barrel.glb", "part": 1, "mesh": "Lid", "material": "Iron",
     "made": {"file": "src/rules.rs", "line": 41}, "covers": 0.5, "shows": 0.5, "box": [451, 366, 512, 455]},
    {"kind": "ground", "scene": "arena", "soil": "thrum/grass", "covers": 1.0, "shows": 0.5}],
  "at": [1.2, 0.4, -3.1], "lit_by": [{"kind": "lamp", "prefab": "crates::LANTERN", "away": 2.6}],
  "tick": 118}}
```

- `things` has the front one first, and goes on through what is see-through to
  the first one that is solid. `covers` is how much a thing hides of what is
  behind it, and `shows` how much of the pixel is its own.
- `made` is the line of your own Rust that made it: the `spawn`, the `add` or
  `place` in a level, the call on `Draw2d` or `Draw3d`, the call on `Ui`, or the
  `scene.ground`. A thing that somebody added through `edit` has none. With
  `before_reload` the code was loaded again since, so look for the call near
  that line.
- `asset` is the name in `src/art.rs`, `file` the source it was cooked from, and
  `mesh` and `material` what a model's file calls the part you hit.
- `kind` is `model`, `shape`, `sprite`, `tile` with its `cell`, `wheel` of the car
  it is under, `ground` with its `soil`, the `grass` that stands on one, a
  `plant` of a [wood](worlds.md#plant-a-wood), `water` that a rule poured, `level`,
  `particles`, `decal`, `line`, `trail`, `tracer`, `interface` with its `text`,
  `background`, `sky`, or `scenery` with the `system` that draws it, such as the
  clouds.
- `on` is the entity that an effect or a decal was drawn on, and `part_of` the
  parent of an entity. `box` is the frame of the thing on the picture.
- `at` is the place in the world. `lit_by` has up to six lamps that reach it, the
  strongest first: this is how to ask whose glow lies on a wall.

The answer is about the picture as it is drawn when you ask. In a running game
that is a few ticks later, and `ticks_after_picture` says how many. Pause before
the picture to ask about exactly what you saw. What a shader moves, what is
skinned, half dissolved or cut out by its texture is where the picture has it,
because the pixel is drawn again to answer.

Calling `pixel` with `{"entity": "3f…", "show": true}` puts a frame with its name round an entity in
the window, for the person at the screen. `show` with `x` and `y` marks what is
there. `show` alone takes the mark away.

### Ask what the person points at

The person can [point at a thing in the running game](tools.md#point-at-a-thing-in-the-game).
Call `pixel` with `{}` to read it: `chosen` is what they last clicked, with
`ticks_ago`, and `under_pointer` what the pointer is over now. Both are answers
like the one above, so "make this one taller" is one `pixel`, and then an `edit`
of its `entity` or a change at its `made` line. `gone` says that the entity has
been despawned since.

### Ask about a moment that has passed

`trace_input` with a `tick`, and an `x` and `y` in the replay's `width` and
`height`, adds `pixel`: what was drawn there after that tick.

### Ask why it looks as it does

In a 3D game started with `target` of `offscreen`, pause and ask with `"parts": false`.
Beside `identity`, the answer then has the numbers behind the colour, and a `says`
of its own that puts them in a sentence:

- `displayed`: the colour on the screen.
- `light`: the scene's light at the pixel, in cd/m², before exposure.
- `exposure`: how the picture turned that light into a colour.
- `surface`: the depth of the nearest opaque surface, how far away it is and its
  `world` position. Sky has none, and water and glass in front are not in it.
- `parts`, if you ask with `"parts": true` instead: the pixel again with one part
  of the look left out at a time. `effect` says whether the part `darkens`,
  `brightens` or does `nothing`, which is any change of 2 percent or less. It is
  `uncertain` when the change is larger and still too close to `drift`, how far
  the pixel moves with nothing left out. A part the game does not draw has a
  `reason`. Every part is drawn until it settles, which can take half a minute.

[Play the same game alone or together](multiplayer.md)
