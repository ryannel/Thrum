# Compare two versions of a game

A change is judged by looking at it beside what was there. An agent does that through
[`thrum mcp`](agent.md): it sees what a save changed, plays the same turn again, keeps turns worth
showing, and plays two versions at once.

| To see | Use |
|---|---|
| What the last save changed | [`experiment` with `{}`](#see-what-a-save-changed) |
| How the same turn plays under another number | [`experiment` with a turn](#repeat-a-turn-from-the-same-tick) |
| The frame somebody pointed at | [A marker](#point-at-a-moment) |
| What was just played | [Keep it](#keep-what-was-just-played), or [go back in it](#go-to-any-tick-of-the-play) |
| Movement | [`takes`](#record-a-turn-as-motion) |
| Where two versions part | [`start` with `beside`](#play-two-versions-side-by-side) |
| Which number is better over a thousand plays | [`playtest`](testing.md#play-it-a-thousand-times) |

`takes` is one of the tools that [`more`](agent.md#the-tools-used-less-often) calls.

## See what a save changed

Save an edit and send `experiment` with `{}`. It pictures the paused tick as it
was, brings the save in, pictures the same tick again and says what differs:

```text
{
  "samples": [{
    "offset": 0,
    "picture": {"changed": 0.0412, "box": [416, 208, 112, 160]},
    "world": [],
    "previous_image": 0,
    "image": 1
  }],
  "comparison": {"label": "before this save", "same_actions": true},
  "reload": {"reloaded": ["code"], "world": "kept"}
}
```

- `picture.changed` is the share of the picture that looks different, and `box`
  is where, as left, top, width and height in pixels.
- `previous_image` and `image` count the pictures that come with the answer.
  The earlier one is only the part inside `box`. Send `"pairs":true` for all
  of it, or `"pairs":false` for none. A picture you were given before that has
  not changed is not sent again. With `"slightly":true` the two are not alike, but by so
  little that it counts as nothing.
- `world` lists the resource and component fields that differ, with the value
  `before` and `after`. What a save added has no `before`, and what it removed no
  `after`. When a field changed on several entities of a prefab, one row names the
  first and counts the `entities`. Other rows count the entities that `came` or `went`.
  In a world of more than 512 entities the last row says how many were `not_compared`.

```text
{"what": "hero Poisoned", "entity": "0000000000000000000000000000000c", "before": {"left": 3}},
{"what": "gull", "went": 1},
{"what": "entities", "not_compared": 94}
```

A look, a shader or a colour shows at the paused tick. A rule shows after it has
run, so give `experiment` the ticks to play, `{"frames":[30]}`, or
[a turn with its controls](#repeat-a-turn-from-the-same-tick). The game is back at
the paused tick afterwards. The next `experiment` `{}` plays the same turn and
compares with this one. If you have stepped on since, it begins again from
where the game is.

Played again with nothing saved, the same turn gives the same picture. `changed` is
then 0, and at most `slightly` stands beside it. A save leaves a person in the middle of a stride, and a cloak in its folds. In
Chrome new code comes with a new page, where people begin again from standing, so there
an experiment stands them up before both pictures. Smoke, sparks and marks that your frame
functions drew belong to the screen and not to the turn. New code begins without those
that were there, so they can show as a difference.

A picture costs a model about its area: some 690 tokens at 960 by 540, and a
quarter of that with `"small":true`. Offscreen, the first 3D picture after a
reload or a jump is drawn over eight frames, which leaves a little noise in soft
light. The game goes on building it while it waits, so ask again a few seconds later
for a finished one to judge or to keep.

## Repeat a turn from the same tick

Create a game with `thrum new berth --template 2d`. In `berth`, start `thrum mcp`
and call `start` with `{"target":"offscreen"}`. Step once with `time` and
`{"operation":"step","ticks":1}`. Try to make the ship cover more water with
the same six-tick steering input. Call `experiment` with this plan.

```json
{
  "label": "stock",
  "pin": true,
  "frames": [0, 3, 6, 12],
  "actions": [
    {"map": "Pilot", "field": "steer", "edit": {"kind": "steer", "x": 1}, "ticks": 6}
  ]
}
```

Change `Num::from(9)` to `Num::from(12)` in `src/rules.rs` and save.
Call `experiment` with `{"pairs":true}`. Each pair shows stock, then the
candidate, whole, at the same tick. The game is back at the start of the turn.
Save another speed and send `experiment` with `{}` to see the new pictures, and of the old ones only
[what changed](#see-what-a-save-changed). Keep the
chosen value in source. A pin keeps one comparison in this connection
and never rewrites a file. Verify the winner with `stop`, `start` and the
same step and plan.

Each experiment also writes a **take** into the project's `.thrum/takes/`, which Git ignores. Takes that are not
pinned go when the folder is full, the oldest first. `take` in the reply names what was kept, and `take_error` says why
if nothing was. `takes`, or `thrum takes` on the command line, lists and replays them later, under the rules they
were made with. A replay sets the world to the turn's start, plays its inputs and compares each tick and each picture. An
open menu or a camera still catching up is not in that world and can make a picture differ:

```sh
thrum takes --label stock --message-format json
thrum takes --open stock --message-format json
thrum takes --replay stock --target offscreen --message-format json
```

### Point at a moment

A **marker** is one line of text that names one frame of a kept take, and
optionally a point in it. A designer gets one by pressing F2 in the game or
**Keep the last 30 s** on the tools page (`thrum tools`), or copies one from
its **Review** tab, clicking the picture first if they mean a spot. They paste
it beside their own words. It looks like this:

```text
thrum1:<project>:<take>:f3:t13:1:0.25,0.5
```

When you see one, stand there. `start` with `{"marker":"thrum1:..."}` opens a
game of your own, paused at that tick, and never touches the one the designer
plays. `stands` in the reply says whether its `digest` is the recorded one
and what the person had `pointed` at. If the rules were edited since, `stands.says`
tells you so, and `status` gives the tick where the two worlds parted. Look about with
the ordinary tools, `go` back a few ticks to see how it came about, and `trace_input`
any tick on the way.

To read what a marker names without a game, resolve it:

```sh
thrum takes --resolve "thrum1:..." --message-format json
```

or `takes` `{"operation":"resolve","marker":"thrum1:..."}`. The reply gives
the take, and under `frame` the capture session, submission, tick pair,
fraction, drawn publication, view and extent, with the path of the picture
while it is kept. `point` has the share of the frame and the pixel. Its
`object` is what the person clicked there in the game, with its entity and
the line that made it, and `null` when they clicked nothing. `pointed` is the
last thing they pointed at in the turn, wherever it was. A marker
that can't be resolved exactly is refused with the reason, such as a take
that is no longer kept or another project's marker. No other frame is
offered in its place. Pin a take whose marker has to last.

To write a marker yourself, name the take and a frame index from 0. The tick
paused on can be pictured twice by repeating its offset in `frames`:

```sh
thrum takes --mark stock --frame 3
thrum takes --mark stock --frame 3 --point 0.25,0.5
```

or `takes` `{"operation":"mark","label":"stock","frame":3,"point":[0.25,0.5]}`.
Commit `.thrum/project-id`, so that every clone of the project is known as
the same one. The takes themselves stay on the machine that made them, until
you [send one](run.md#send-a-play-to-somebody).

### Keep what was just played

`takes` `{"operation":"keep"}` keeps the last 30 seconds of your game, or of the one you attached to, and
answers with a `marker` of the tick it pictured. `seconds` takes up to 300, and `label` and `pin` are as in
`experiment`. The game doesn't stop for it. In a shell, `thrum takes --keep` keeps the open game's and prints
the marker alone.

### Go to any tick of the play

`time` `{"operation":"go","tick":1200}` stands at a tick from `recording.first_tick` to `recording.latest_tick`
of `status`, back or forward. The world is the one that was there, with the same digest, whatever you did
since. From there `step` and `resume` play what happened then, and `status` tells under `turn` how much of
it is left. An input or an edit of yours parts from it. `take_over` forgets what came after, so that the next step is a
new one. [Save slots](saves.md#saves-of-a-game-that-went-back) keep what they hold until then. A solo game remembers its last five minutes, or less when its world is very large. A match, a replay and a game
started with `--record` can't go.

Remembering costs a copy of the world every ten seconds, less often where the copy takes longer than 4 ms. On an M3 Max a
small 3D game grew by 57 MB in its first nine minutes of play. Going to a tick took under 0.1 s there, and about a
second in a world of 5,000 moving things.

### Record a turn as motion

An experiment's pictures are **sampled stills**: moments you chose, with no
motion between them. Record a take when a designer has to see the movement.
There are two kinds, and neither is a claim about what a display showed:

- **Fixed playback** (`fixed`) steps a paused game one tick at a time and keeps
  a frame for each, from offset 0 through `ticks`. It plays back in simulated
  time, and no tick is missing.
- **Realtime capture** (`realtime`) keeps the frames a running game submitted,
  each with its elapsed time, its two ticks and the fraction between them. It
  reports the span, the number of frames and the omitted opportunities. Real
  gaps stay gaps when it plays.

```sh
thrum takes --record fixed --ticks 12 --label baseline --pin --action '{"map":"Pilot","field":"steer","edit":{"kind":"steer","x":1},"ticks":6}' --read '{"resource":"CourseState"}'
thrum takes --record fixed --ticks 12 --label lighter --pin --set helm.steering=0.8 --action '{"map":"Pilot","field":"steer","edit":{"kind":"steer","x":1},"ticks":6}'
thrum takes --record realtime --frames 60 --label live --action '{"map":"Pilot","field":"steer","edit":{"kind":"steer","x":1},"ticks":6}'
```

or `takes` `{"operation":"record","mode":"fixed","ticks":12}`, with
`settings`, `actions`, `read`, `label` and `pin` as in `experiment`. Repeat
`--set`, `--action` and `--read` for more. A recording starts its own game from
the saved source, so you don't need `start`, and no open game is touched. `target` is `offscreen` or
`chrome-webgpu`. For `fixed` it can also be `attach`, which records a paused
`thrum run` from where it is and then puts it back. A game that saves is refused there, because the turn would write to
its player's slots; in a game of its own a take begins with empty ones. A realtime capture stops at
`frames` (`--frames`, up to 600) or `duration_ms` (`--duration-ms`, up to
10000), whichever comes first. Off the screen, `rate` (`--rate`) asks for 30 or 120
frames a second in place of 60. `actions` press what a map binds to a mouse button and steer an
aim by the action's own name. To play the mouse itself, [film a script](run.md#film-what-a-player-does)
with `thrum shot throw --plan throw.json`.
Its world is read only at the start of the turn. To read another moment,
restore a frame.

Playback runs at the tick rate the game itself reports.

Compare two takes at the same offset of their turns:

```sh
thrum takes --compare baseline --with lighter --offset 12 --message-format json
```

or `takes` `{"operation":"compare","take":"baseline","with":"lighter","offset":12}`.
Add `fraction` (`--fraction`) for a frame between two ticks. Without it the
fraction is 1. `paired` is true only when both have that offset and fraction, with the same
camera, view and picture size. A 3D camera is the same when it stands in the same place, looks the
same way and has the same field of view. Otherwise `reason` says what differs. Don't
present an unpaired answer as a before and after: record the second turn again
through the first one's camera.

Restore puts a frame back in a live, paused game:

```sh
thrum takes --restore "thrum1:..." --read '{"resource":"CourseState"}' --message-format json
```

or `takes` `{"operation":"restore","marker":"thrum1:..."}`, or a `take` and its
`frame`. It replays the turn from its own start and pauses on the frame's newer
tick. The reply has the tick, the game's tick, the digest and whether it matched
the recording, your readings, and a new picture's path. A paused game always draws
fraction 1, so a frame caught between two ticks comes back with
`exact_fraction: false` beside what it recorded. Its own picture is still in
the take. If the rules have changed since, restore refuses before it steps and
names both rule sets. To see that turn under the rules it was made with, [play it beside your
game](#play-two-versions-side-by-side).

The designer sees all of this on the tools page's **Review** tab. It plays,
pauses and scrubs a turn, puts two turns side by side and says whether they are paired, copies markers
and downloads a turn as a `.zip` of its pictures with a `sequence.json`.

### Watch a game that somebody plays

With `thrum run` open, attach from the game folder, pause with `time` and send `experiment` `{}` once before the first
save too: the watcher brings a save in by itself, so only an earlier answer shows how the game was. A save during a turn
takes effect after it. Look at `reload.world` and `reload.reason` when the scene changes. A refused save reports the
error, keeps the plan and shows the running game under `running`. Fix the source and send it again.

### Reading a comparison

- `frames` starts a plan. Choose 1 to 12 offsets in order from 0 through
  the smaller of 120 and the game's history length. An empty first call
  takes a still. Omitting `frames` repeats the last successful plan. You can
  replace its `actions` or `read` on that call.
- `at` is the number of completed ticks before an action starts. Both
  `at` and `seat` default to zero. A press takes one tick, a hold or steer
  defaults to one tick, and a release takes no duration. Supply up to 32
  actions. Insert a sample if one interval needs more than 32 requests.
- Add `"read":{"resource":"Helm"}` in a game with a Helm resource, or use
  `"read":{"entity":"7","components":["Health"],"field":["points"]}`
  with a current stable entity ID and a registered component. Every
  `samples` entry then has the `state` it read, and the `previous_state`
  if that differs. The client receives the sequence in one result.
  Narrow the read or use fewer pictures if it exceeds 8 MiB.
- Each result is compared with the one before. Use `pin:true`
  to replace the reference and hold it, or `pin:false` to resume comparing
  consecutive results. Check `comparison.same_actions` if you varied input.
  From another starting tick or digest a new comparison begins.
- Pause and finish other input first. A menu that is open, sound, the player's own keys and anything outside the game are
  not taken back with the world. A match, a recording to a file and a replay cannot run an experiment. Its ticks are not
  in the live trace, so step in the ordinary way to keep a tick for `trace_input`.

## Play two versions side by side

`start` with `beside` runs your game twice, and every tool then moves both. Look at one picture of the two, and ask
at which tick they parted:

```json
{"beside":{"set":{"feel.jump_speed":16}},"watch":[{"resource":"Climb"}]}
```

| `beside` of `start` | What the second side is |
|---|---|
| `{"set":{"feel.jump_speed":16}}` | The same game with other settings |
| `{"source":"HEAD"}` | The game as it was at that commit, beside the files as they are now |
| `{"take":"baseline"}` | [A turn you recorded](#record-a-turn-as-motion), played again by the rules it was made with |

`set` also goes with `source`, and a number outside a setting's range is refused. The first side is `a`, your files as they are now, and the second is `b`.

- **`time` steps both,** and neither side starts a tick before the other has finished the last. `resume` is refused,
  because nothing would hold them together. `mark` and `rewind` take both.
- **`picture` is one image,** `a` on the left and `b` on the right, with their names in `left` and `right`.
- **`input` and `screen` go to both.** Ticks that they play themselves go first to `a` and then to `b`, and what you
  watch is read once they are over. A difference found then has `after_offset`: they parted somewhere after it.
- **`watch` names what matters,** up to 4 things: a `resource`, a `component` on everything that has it, or one `entity`
  by its ID with the `components` to read. It is read on both sides after every tick. `first_difference` in the answer
  of `time`, `picture` and `status` has the `tick`, how many ticks that is after the start as `offset`, and each field
  that differs with its value in `a` and `b` and the `entity` that has it. It keeps the first one it finds.
- **`null` there means that all you watch reads the same on both.** What that leaves out is said beside it:
  `only_on_one_side` lists the fields that one version alone declares, which have nothing to be compared with, and
  `not_compared` what was not read or not all of it, with why.
- **The same thing may have another ID on either side,** when one version spawns something before it. A `component` finds
  it all the same: things pair in the order they came. An `entity` is the one with that ID on each side.
- **`side` picks one,** as `"side":"b"`. `status`, `entities`, `entity`, `resource`, `settings`, `edit`, `picture`,
  `pixel` and `log` take it. Without it, all but `status` and `picture` mean `a`.
- **`reload` brings a saved edit to every side that runs your files.** A commit and a take stay as they were.

Both run off-screen, each with its own copy of your saves. `stop` ends both and removes the files of a commit or a take.

**To see what an edit did to a turn you recorded,** first record it with `takes`:

```json
{"operation":"record","mode":"fixed","ticks":60,"label":"baseline","read":[{"resource":"Climb"}],
 "actions":[{"map":"Steer","field":"jump","edit":{"kind":"press"},"at":10}]}
```

Then change the rule and `start` with the take beside:

```json
{"beside":{"take":"baseline"},"watch":[{"resource":"Climb"}]}
```

Now `time` `{"operation":"step","ticks":60}` says where the two part. The first side
begins in the take's world and is given the take's inputs by their names, under the rules as you have them now.
`beside.a.turn` says how that went:

| Field of `turn` | Meaning |
|---|---|
| `same_rules` | Whether these are the rules it was recorded under. It is `true` for `b` |
| `world` | `kept`, or why the scene was entered again: your edit changed what a component or a resource holds. Then `a` starts where the scene does, and `b` where the turn does |
| `left_out` | What your rules could not take over, with the first tick it came up at, such as an action that has gone |
| `settings` | Each setting that did not begin the turn where your rules start it: its value `recorded`, that of the `rules`, and the one it `starts` with now |
| `played`, `ticks` | How far into the turn it is, and how long the turn is |
| `parted_from_recording` | The tick at which this side's world first was not the recorded one. This is every value, watched or not |

A setting whose starting value you edited starts with the new one. One that was moved before the turn stays where the
turn has it. Your own `input` goes to `a` alone, on top of the turn's, and a value you set or edit comes in with the
turn's next tick. Save another edit and `reload`, and both play from the turn's start again.

A take keeps the files of the game it was made from, up to 64 MB, if the saved rules are those the game was built from.
A screen function, a model or a sound that you edited since is kept as it is saved. `take.files` in the reply of `takes`
says `kept`, or why not. An older take has its pictures and readings instead. `b` shows those, and you can watch only
what the take read. To see two takes, `start` with `{"take":"lighter","beside":{"take":"baseline"}}`.

On the tools page's **Review** tab, *Play beside* does the same with the turn that is open, and compares what the turn
read.

[Find out why it did that](why.md)
