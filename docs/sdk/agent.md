# Look into a running game with an agent

From your game's folder, start the Model Context Protocol (MCP) server.

```sh
thrum mcp
```

Set your MCP client's command to `thrum`, its argument to `mcp`, and its
working directory to the game. It uses standard input and output, so a client
starts it directly and talks to it without a port or a browser extension.
The tools connect to a development game that this server starts, or attach to
a running game's loopback tools server with `target: "attach"`.
They are not part of an exported game.

## Find your way around

Three tools answer without a game running, and so do the commands of the same
name. Nothing here needs the engine's source.

- `describe` with `{}` returns one index of what this Thrum offers. Give it a
  `section` of `capabilities`, `commands`, `tools`, `errors` or `settings`, and
  then a `name` from it, to read more. Each capability says how a game reaches
  it: in the SDK, only through an engine crate, or not at all, so you can tell
  what does not exist before you look for it. The document has a
  `schema_version`. `thrum describe` prints the same.
- `docs` looks up one thing by name: a chapter, an SDK item, an error code, a
  command or a tool. Call `docs` with `{"name":"Query"}`, `{"name":"T0305"}` or
  `{"name":"rules#draw-random-numbers"}`. An answer stays
  under 4 KB. A long chapter answers with its opening and its sections, and
  `"full":true` returns all of it.
- `docs` also searches. Call `docs` with `{"search":"save slots"}` to rank the
  book's headings, items, codes, commands and tools.

With a game running, start with `catalog`. It returns the game's own names:

| Section | What it holds |
|---|---|
| `scenes` | Each scene with its phases and the fields that enter it. `scene` beside them is the running one. |
| `prefabs`, `components` | Each name with how many live entities have it. A component has the type of each field. A prefab with `spawnable` false needs values that only a rule supplies. |
| `resources` | Each resource with its fields. `read_only` marks the ones an edit cannot change. |
| `actions` | Each action map with its fields, whether each is a button, axis, stick or heading, the kinds of `edit` it takes and its bindings. |
| `settings` | Each key with its value, `min`, `max` and `step`. A `step` of 0 takes any value between them. |

Call `catalog` with `{"section":"components","name":"Hero"}` to read one entry.
A field's shape is a type name such as `Num`, an object of named fields, or a
list. An enum's shape has `$variant`, which is how an `edit` names its value.
Every other tool takes these names, in full or by their last part when that is
unique. A name the game does not have is answered with the nearest ones it does.

## When a call is refused

Every call is checked before it runs, so a mistake is answered at once. A
refusal sets `isError`, and its `structuredContent` always has `success` of
false, `error` for you to read and `error_code` to branch on. The rest depends
on the code: `invalid-arguments` names the `field`, as in `group.by`, with
`allowed` or `expected` beside it, an unknown name has `nearest`, and a build or
rules refusal has `findings` or a `file`, `line` and `suggested_fix`. Look a
code up with `docs`. The [error chapter](errors.md) lists them all.

## The tools

| Tool | What to ask it for |
|---|---|
| `start`, `stop` | Start paused for solo (`target` of `offscreen`, `mac-metal`, or `chrome-webgpu`; [what an off-screen run leaves alone](#leave-no-trace-on-the-player) is the player's), start a live match with `host` set to `true` or `join` set to a ticket, record a Mac session to a file with `record`, or attach to a running tools server with `target: "attach"` and an optional `tools_url`. `beside` [runs a second version](#play-two-versions-side-by-side) with it. `marker` [stands at the moment](#point-at-a-moment) that somebody marked. Stop releases the game or detaches. |
| `check` | Validate the game in this folder. `cook` first cooks new and changed assets and writes their names into `src/art.rs`. A rules finding gives its code, source span and suggested fix. This checks source on disk, not the running world. |
| `status` | Read the pause state, committed tick and game tick, and for a 3D game what each part of its [look](light3d.md#the-look) became on this device, and what [gave way](light3d.md#when-a-device-cannot-keep-up) to hold the screen's rate. A paused edit can commit without advancing the game tick. `sound` says whether a device plays the mix (`output` is `muted` in a run without a window), what is sounding, and how many plays were not heard and [why](sound.md#find-out-why-a-sound-was-not-heard). |
| `catalog` | [The game's own names](#find-your-way-around): scenes, prefabs, components, resources, actions and settings, or one `section` or `name` of them. |
| `docs`, `describe` | [Look something up](#find-your-way-around) in this book, or list what Thrum offers. |
| `entities`, `entity`, `resource` | Copy committed fields, with the read's tick. Filter a bounded entity list by prefab or component, then use an entity's stable ID to read its fields directly. A read's `has` names every component the entity has. |
| `minds` | [What a 3D game's characters have in mind](minds.md#see-what-they-think-and-test-it), in words: each one's order and the line of your rule that gave it, how it goes, whom it knows, why it does not see the others, and what it did before. Name one `entity`, or leave it out for everybody. |
| `watch_entity`, `events`, `unsubscribe` | Subscribe for committed reads by entity ID, drain the recent events, and retire the subscription. Use the ID of the subscription response to stop it. |
| `settings` | List values, ranges and owners. Set by key with `operation` of `set`. A value outside the range is moved to its end, and the reply gives the `value` it stored. Local values affect one screen. Shared values enter the world at the reply's committed tick. |
| `screen` | [Play as a player does](#play-as-a-player-does): read the texts and controls on the screen, or click, press keys and a pad, and read the screen that came of it. |
| `input` | Hold, press, release or steer a registered action on a seat. In a paused game, supply `ticks` and then step the ticks that consume it. A press takes 1. Without `ticks` a paused game refuses the action, and a running one holds it until release. |
| `time` | Pause, resume or step by 1 through 120 ticks. In a paused solo game, `mark` remembers one committed tick and `rewind` returns to it. Supply the returned `mark` to check the cursor. `go` [stands at any tick](#go-to-any-tick-of-the-play) the game remembers, and `take_over` plays on anew from there. An experiment replaces that mark and a code or content reload retires it. |
| `experiment` | [See what a save changed](#see-what-a-save-changed): the picture before and after, and the fields that differ. It can [play a turn](#repeat-a-turn-from-the-same-tick) first, with the same timed controls each time. |
| `takes` | List (`operation: "list"`), open (`operation: "open"`), or replay (`operation: "replay"`) retained takes in this project's take store by `take` identity or `label`, optionally choosing `target` (`offscreen` or `chrome-webgpu`). [Mark a frame](#point-at-a-moment) with `operation: "mark"`, or find the frame a pasted `marker` names with `operation: "resolve"`. [Record, compare and restore motion](#record-a-turn-as-motion) with `record`, `compare` and `restore`. `keep` takes [what was just played](#keep-what-was-just-played), and `pack` and `unpack` [send a play](run.md#send-a-play-to-somebody). |
| `edit` | Admit a component edit, a resource edit, a spawn or a despawn. The reply names the commit. This does not rewrite source. |
| `picture` | Read the next ordinary submitted image as a PNG, with its capture `session` and `submission` and the `newer_tick` it shows. A running frame can be between two reads, and then also gives its `older_tick` and `fraction`. `small` halves its width and height, for a quarter of what it costs a model to read. A picture waits up to eight seconds for the scene's models, and then lists the files it lacks under `loading`. `step` steps a paused solo game in the frame the picture captures. `show` draws a list of things over a 3D game: `minds` is what its [characters](minds.md) have in mind, which is their ground, their ways, what each one sees and the places it remembers, `physics` its [joints, contacts and wheels](joints.md#see-what-holds-what), which the reply also lists. `costs` adds that frame's [cost report](#read-what-a-frame-cost). |
| `pixel` | [What a pixel of the picture is](#ask-what-a-pixel-is): its entity, prefab, asset file and mesh, the line of your Rust that made it, what is behind it and which lamps reach it. Without a place, [what the person points at](#ask-what-the-person-points-at). `show` marks a thing in the window. In a paused 3D game off screen, `parts` adds [why it looks as it does](#ask-why-it-looks-as-it-does). |
| `frame_costs` | [Read what a frame cost](#read-what-a-frame-cost): rules, host steps, GPU passes, sprite work and sheet memory for one picture's session and submission. Start, stop or read with `operation`. |
| `scenes` | List the engine's own example scenes, only in a checkout of the engine. `start` opens one by its `folder`, and `options` sets the launch options its README names. |
| `reload` | Apply saved game code, content, shaders and art in a started solo game. |
| `trace_input` | [Read a turn's controls](#read-the-controls-for-a-turn) in one request, or follow a single tick through UI, rules and screen changes with optional pictures. `x` and `y` add [what a pixel was](#ask-about-a-moment-that-has-passed) after that tick. `costs` adds the replayed picture's cost report. |
| `profile` | Start or stop timing rules and frame passes. Start with `operation` of `start`, then drain samples with `events` while the game commits ticks and submits pictures. Stop with the subscription ID. |
| `network` | In a match, read (`operation: "get"`) or set (`operation: "set"`) one-way `delay_ms`, `jitter_ms`, and `loss_ppm` (optionally for a `seat` on the host) and read live RTT, loss, ticks ahead, and corrections. |
| `log` | Drain coded dev-link errors since the last log read. For an engine scene, also the saved files it refuses. |

## Play as a player does

`screen` with `{}` reads what the screen says. Each row is a text, a `button`, a `card`, a `prompt`, a `bar`, or a
`slider`, a `toggle` or a `choice` with the `value` it shows, with
the group it is `in`, its box `at` left, top, width and height in the picture's pixels, and for a control whether it is
`enabled` and `focused`. `modal` is the title of the menu that is open, and `paused` says whether the game itself is
paused. So a menu can be checked without a picture.

Give it something to do and it answers with the screen that came of it:

| Do | Call `screen` with |
|---|---|
| Click a button by its label | `{"click":"Roll again"}` |
| Pick a card by the `key` it lists | `{"choose":"high"}` |
| Set a slider, a toggle or a choice by its words | `{"choose":"Music volume=40%"}`, `{"choose":"Subtitles=Off"}` |
| Turn to a page of the options menu | `{"click":"Controls"}` |
| Press a key, or hold it for a second at 60 ticks | `{"key":["Escape"]}`, `{"key":["W"],"ticks":60}` |
| Press a pad's button, push its stick or pull a trigger | `{"pad":["START"]}`, `{"left_stick":[0,1],"triggers":[0,0.5],"ticks":30}` |
| Play a second person's pad, where the game [seats several](together.md) | `{"with_pad":2,"pad":["START"]}`, then `{"with_pad":2,"pad":["SOUTH"]}` |
| Click a place in the picture | `{"pointer":[480,270],"key":["MouseLeft"]}` |
| See it as well | add `"picture":true` |

The press goes the way a player's own does: through the menu that is open, the bindings and the
[input context](input.md#switch-what-the-keys-do-with-an-input-context), so a button under a menu, a disabled one or
one that is not there is refused with the reason. Of two buttons with one name, click the one you mean by its place.
`pressed` says what each press did: `sampled` with the `actions` it worked, `activated` for a control, also one clicked
by its place, `passed_to_game` for one that the screen may read itself, such as a menu key, or why it did nothing:
`paused_screen_ignores_new_press` is for a press that only play reads.

Where several people may play at one screen, `here` lists who does and with what. A press of a pad says in `did` what it
did at the seats: `asked_to_join`, `joined`, `came_back`, or `passed_to_game` with the `player` it belongs to.

`ticks` pass as they do for a player. The clock stands before and after, and a game that has paused itself stays
paused, so `ticks` in the reply is how many the game's clock moved. The hold that `time` and `start` put on the clock
is the tool's alone: the game's `Pause` does not see it, and starting a new scene does not end it. Use `input` to drive
an action by its name past the screen, on any seat, and `time` to step even a game that is paused.

## Leave no trace on the player

An `offscreen` run opens no window, no sound output and no game pad. Its saves, settings and changed controls go
in `target/sdk/<game>/slots` inside the project, where the next run finds them, and never among the player's own. Give
`start` `"slots":"fresh"` for another folder of the game, such as an empty one to play as a new player, and
`"sound":true` to hear it. The mix runs all the same, so `status` counts what a player would have heard. A shot
and a trace keep their saves in memory.

## See a save in the running game

Use `thrum run --offscreen` for a watched Mac session without a window. The
agent can connect to the paused game from a second process using `thrum mcp`.
Give `start` the arguments `{"target":"attach"}` in the same game folder.
If the watcher is still starting, call `start` with `{"target":"attach","wait_ms":30000}`
to wait for a live game link. The limit is 120000 ms. For the first status,
the client waits for the greater of 15 seconds or the time remaining. The server can
be ready before the game answers. To choose a specific server, supply its
loopback `tools_url` in place of `wait_ms`.
Use `time` to pause or step and `picture` to see the next submission.
In an offscreen solo session the screen's clock advances one tick at a time.
Each tick runs the frame functions with one tick's `Frame::dt()`, whether
you step with `time`, step with `picture`, or resume. A burst can finish
between pictures. Waiting while paused takes no screen time, so another
picture at the same tick has zero `dt`. A Mac window and a browser tab do the
same while you hold the game paused, so a kick or a flash is still there in
the next picture and `step` moves it on tick by tick. They go back to the
display's time when you resume. A pause of the player's own, such as an open
menu, leaves the screen's clock running in a window or a tab.
`thrum run --mac` watches the windowed game and `thrum run --web` watches
the browser tab. Each watcher prints a `THRUM_RELOAD` result for each save.

A Mac window needs an active display to receive frame callbacks. If it
stalls during display sleep, let the pending call finish when the display
resumes. Check `picture` even if `status` answered. A hidden window can
answer before its first submission. After an attach timeout, attach again
to the same watcher.
An owned Mac window allows 45 seconds for the first status after connection.
Native code reload waits up to 90 seconds for confirmation. On Mac or Web,
if a reply reports `unconfirmed: true`, the game may have installed the save. Read
status and a submitted picture. Reload the intended source or save it
again under the watcher. Thrum checks the code even if you restored the
last confirmed files. A confirmed rejection keeps the previous game. Use
`offscreen` for work that only needs submitted pictures. It works while
the display sleeps.

For an MCP session that owns its game, call `start` with
`{"target":"offscreen"}` and step to a useful moment. After each save, send
`experiment` with `{}` to [see what it changed](#see-what-a-save-changed), or
[give it a turn](#repeat-a-turn-from-the-same-tick) to play first. To manage
the steps separately, call `reload` with `{}`, then ask for `picture`.
The same calls work with `mac-metal` and `chrome-webgpu`.
Set `"auto_reload":true` on `start` to check for saves before each step,
screen and picture. A failed save returns an error. Fix it and call `reload` again.
Keep automatic reload off when you want to inspect the last good picture
while the file on disk still has an error.

A successful reply lists `reloaded`, `world`, `tick`, `digest`, `compiled_units`,
`rules_clippy_runs`, and the times in milliseconds under `step_ms`. Check
`world` before using an entity ID from the previous request.

On the Mac, `compiled_by` is `rustc` when a save changed only the game's own Rust and went straight to
the compiler, or `cargo` when something else changed too. When the rules changed, `rules_checked_by` is
`clippy` or `cargo` in the same way. The game places its library in memory itself. If it could not,
`handoff.loaded_by` says `dlopen` with the `reason` it needed the system's loader. Both ways run the same
game, but macOS scans a library before `dlopen` returns, which takes seconds beside other builds. A
`thread_local!` anywhere in the game causes that on every save, so leave it out of a game you are editing.
`start` also reports `step_ms`. Its parts can overlap.

| World | What to expect |
|---|---|
| `kept` | Read the same entities at the same commit. A `reason` says what of the save was refused, such as a 3D level with too many pieces. A rule change takes effect on the next step. A draw, shader or art edit can be visible immediately. |
| `reentered_scene` | Read `reason`, then list the new entities. A changed component layout or loaded solid map can require a fresh scene entry. |
| `restarted_host` | The native engine build changed. Read the new status before continuing. |

On a Mac, a game that runs from a checkout of the engine also shows a saved change to the engine's own `.wgsl`
files, in a window and with `offscreen`, without a call. `reload` waits for it and lists the files under
`engine_shaders`. A shader that does not compile returns an error with `place`, which holds the `file`, `line` and
`column`, and the last good picture stays until a save compiles.

A kept code or content change starts an image-rooted recording at that tick.
Step once to trace the first changed rule. A shader or PNG change keeps the
current recording. In `thrum run` and `thrum run --web`, the watcher applies
saves automatically and prints a `THRUM_RELOAD=` JSON line on standard error.
A live match, an attached tools client, an explicit recording or a replay
cannot initiate a code swap through MCP.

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

Each completed experiment also writes a content-addressed **take** into the
project's ignored `.thrum/takes/` store. A pinned experiment (`"pin": true`)
is protected from storage-budget expiry, while an unpinned experiment stays
eligible for FIFO expiry. `take` in the reply names what was kept, and
`take.pinned` says whether this turn is protected. If nothing could be kept,
the reply still has its pictures, `take_error` says why, and a requested pin
is reported as `pinned: false`, though the comparison stays held in this
connection. From a fresh session or the command line, use
`takes` (MCP) or `thrum takes` to inspect and replay retained turns under
their recorded rules. A replay installs the world the turn started from, runs
its inputs and compares each tick's digest and each picture. Screen state
from before the turn, such as an open menu or a camera still catching up,
isn't in that world and can make a picture differ:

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
new one. A solo game remembers its last five minutes, or less when its world is very large. A match, a replay and a game
started with `--record` can't go.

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
`thrum run` from where it is and then puts it back. A realtime capture stops at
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

### Find the turn worth looking at

One turn shows one play. To find out what a rule or a number does to most of them, ask `playtest`
`{"compare":{"feel.jump_speed":[14,16]}}` (`thrum playtest`). It plays a scenario from the game's own
code over a thousand seeds with no window, and answers with `verdict`, each number's spread, every way a
play broke and `look_at`: recordings to open with `trace_input`, each with the tick it ends at.
`verdict.better` names the better value, or is null with the reason in `unsettled`. The same call of
`playtest` with `{"watch":1}` keeps seed 1 as one take for each value of `compare`.
[Play it a thousand times](testing.md#play-it-a-thousand-times) shows how to write a scenario.

### Watch without a comparison

For a UI, shader or art adjustment, send `experiment` `{}` after each save. With a watched `thrum run`, attach from the game folder, pause
with `time`, then send it once before the first save too: the watcher brings a save in by itself, so
only an earlier answer shows how the game was.
The tool waits up to 120 seconds for its scan and asset publication.
An owned game checks saves directly. A save during a turn takes effect
after the turn and rewind. The watcher releases its receipt if the client
disconnects, stops polling for three seconds or takes more than 15 seconds
to finish the turn. If that happens, check `status` and try again.
Look at `reload.world` and `reload.reason`
when the scene changes. A refused save reports the error, keeps the previous
plan and, when available, shows the running game under `running`. Fix the
source and repeat. Mac and Web development builds tune compression for
frequent pictures. The generated Web launcher optimizes several engine
packages for size so Rust saves link a smaller module. It also skips
generating debug data the browser bundle would discard. The first build
can take longer. Set `THRUM_WEB_DEBUG_NAMES=1` at startup for named Wasm
stack frames and the project's normal compiler settings.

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
- Movement uses live solo development input and the same committed-world
  rewind as game tests. Pause and finish other input first. Use one
  controller at a time. The screen's clock goes back too, so what moves by it
  looks the same each time. Local UI state, sound, physical input and external
  effects remain live. Matches, file recordings, replay, save callbacks
  and live persistent storage cannot run a rewind trial. The trial's
  speculative ticks leave the live trace when it rewinds. Use an ordinary
  step to keep a tick for `trace_input`.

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
  in its `actions`, [starting](#repeat-a-turn-from-the-same-tick) at tick 41.

To try a live turn again, pause and call `time` with `{"operation":"mark"}`.
Resume, play, then pause within the mark's limit. Request the range **before
rewinding**. Use the marked tick plus one as `tick`, and the difference
between the two paused ticks as `ticks`. Check `result.start` against the
mark, then rewind and use the offsets. Leave out physical keys when
replaying. Local UI events and side effects stay live.

A range must fit the retained recording, span 1 to 120 ticks and fit a
256 KiB result. Shorten it on overflow. Omit `ticks` to trace a single
tick with UI routing, a probe, pictures, another target or a saved file.

## Trace a key press or touch

Use the committed tick from `status` or `time`. A solo development session
retains recent input automatically. Call `trace_input` with
`{"tick": 42, "pictures": true}` while the game stays open. From the game
folder, `thrum trace --live --tick 42` connects to the same loopback server as
`thrum tools`. It reads the retained recording, detaches when finished and
leaves the game running. It uses the running game's target by default. Omit `pictures` for the
fastest answer. When `status` reports `recording.inspect`, the running game
can reconstruct a second world for the query using its currently loaded code.
Requesting pictures or another target starts a separate renderer. If this
MCP connection started the game, a live picture query on the same target
reuses the accepted program, content and shaders. You can trace the last
good run while a rejected edit is still on disk. A saved recording, an
attached client or a different target needs a working game folder for
picture queries.

Read `recording.first_tick` and `recording.latest_tick` in `status` for the
inclusive range. It is empty until a tick commits. The session keeps the
current segment and its predecessor. Each segment ends at 4,096 ticks or
65,536 screen observations, whichever comes first. A world reload starts
a new range. The image itself is the starting state, so trace the next
committed tick. For longer histories, including screen interactions before
the retained range, use `thrum run --mac --record roof.thrum-rec` from launch.
You can trace that file on Metal or in Chrome.

To trace a saved run, add `"recording": "roof.thrum-rec"` or use the command line in the game
folder.

```sh
thrum trace --live --tick 42 --input key:Space --pictures target/live-trace
thrum trace roof.thrum-rec --tick 42 --message-format=json
thrum trace roof.thrum-rec --tick 42 --input key:Space --pictures target/trace
thrum trace roof.thrum-rec --tick 42 --web --pictures target/web-trace
```

The optional `input` argument accepts `key:Space`, `pad:South`, `click:420,260`
and `touch:180,640`. Use `width` and `height` in pixels for a probe
(`--width 960 --height 540` on the CLI). The requested extent applies to both
endpoints, including the control layout, and defaults to 960 × 540. To match
the live view, copy the two numbers in the `picture` result’s `extent` into
`width` and `height`. For example, a 960 × 553 browser view needs `trace_input`
with `{"tick": 42, "input": "touch:480,291", "width": 960, "height": 553}`.
The replay uses the UI scale and safe area recorded with the frame. Probe
positions and the reported hit and drawn bounds are in pixels. For a
cross-device comparison use the same extent on both targets.

A matching press selects its recorded contact. The pad witness attributes changes to the button that moved. An
unmatched press tries a different input on an isolated replay. It replaces
the displaced frames' commands, offer replies, pause and scene requests while
keeping independent commands and earlier work in the queue. A trigger
probe sets its travel to one and keeps the other pad controls in place.
Check `routing.source` before drawing conclusions. A value of `probe` means the
digest can differ from `recorded_digest`. A value of `admitted_recording` means
only admitted actions and commands were available. For example, with a paused
MCP session, send a timed press (`"ticks": 1`), step once and trace the returned
tick without an `input` argument. A physical key probe instead tests how that
screen handles the key, including any pause gate. The trace draws the screen that the
session drew: the hold of `time` and `start` is not shown to the game's `Pause` there either.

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
Use `target` of `chrome-webgpu` to replay a saved file in Chrome. The default
follows the owned session, or uses offscreen Metal.

Use the same rules as the recording. `T0901` means the tick is outside the
recorded interval, `T0902` means the source is missing or incompatible, and
`T0903` means the probe or arguments are invalid. After reloading, choose a
commit after the new baseline.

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

Take a `picture`, find the thing you mean in it, and call `pixel` with the
place, in pixels of that picture from its top left: `{"x": 480, "y": 400}`. The
answer names what was drawn there, in 2D and in 3D:

```json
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
  `scene.ground`. A thing that somebody added through `edit` has none.
- `asset` is the name in `src/art.rs`, `file` the source it was cooked from, and
  `mesh` and `material` what a model's file calls the part you hit.
- `kind` is `model`, `shape`, `sprite`, `tile` with its `cell`, `wheel` of the car
  it is under, `ground` with its `soil`, the `grass` that stands on one, `water` that a rule poured, `level`,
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

`{"entity": "3f…", "show": true}` puts a frame with its name round an entity in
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

## Dev link messages

The dev link is separate from MCP. The tool and the game exchange UTF-8
JSON lines. The Mac process connects back over loopback. Chrome exchanges
the same lines through the game server. This protocol is version **1**,
reported by `status`. Requests have unsigned `id` and string `request`
fields. Omitted optional fields are shown with `?`. A field path is a
list of nested field names.

| Request (v1) | Fields after `id` and `request` | Result |
|---|---|---|
| `status` | — | `version`, `scene`, `paused`, `game_tick`, `sound`, `profile_work`, `frame_cost_work`, `frame_costs`. A drawn 3D game adds `look`: `parts`, each with `part`, `asked`, `chosen` and `why`, `lamps`, with `shown`, `left_out` and `most`, and `rate`, with `governed` and, when it is, `screen_hertz`, `pictures_a_second`, `picture_may_take_ms`, `order`, `gave_way`, `all_given`, `limited_by` and `why`. A game that goes on from a take adds [`turn`](#play-two-versions-side-by-side) |
| `picture` | `step?`, `show?`, `fresh?`, `starts?` | `session`, `submission`, `device_generation`, `world_epoch`, `timeline`, `older_tick`, `newer_tick`, `fraction`, `extent`, `png` (base64), and `physics` if it is shown |
| `show` | `show` | An empty reply, and every picture from then on has those layers over it. `status` lists under `shows` what the game has |
| `frame_costs` | `operation?`, `gpu?`, `session?`, `submission?` | `start` and `stop` acknowledge with `armed`. A read (the default) returns the [frame cost report](#read-what-a-frame-cost) of one pictured submission. |
| `pixel` | `x?`, `y?`, `entity?`, `show?`, `parts?` | [What the pixel is](#ask-what-a-pixel-is), or without a place what the person points at. `parts` adds [why it looks as it does](#ask-why-it-looks-as-it-does). A long answer sends `progress` messages first. |
| `reload_content` | — | Rebuild the content catalog with the running game module at the next frame boundary. |
| `reload_shader` | `shaders` | Replace WGSL sources by asset name on the kept device. A refusal keeps the prior pipeline. |
| `reload_engine_shaders` | — | On a Mac, reload the engine's own saved shader files. The reply gives `files` and `outcome`, or null when none changed. An error gives `place`: `file`, `line` and `column`. |
| `reload_effects` | `effects` | Replace particle effect specs by asset name on the kept device, taking effect in the next picture. |
| `trace_inspect` | `tick`, `input?`, `viewport` | Replay retained input on an independent world with the loaded game code. Available when status reports `recording.inspect`. |
| `trace_range` | `tick`, `ticks` | Return the initial controls, changes and verified digests for 1 to 120 consecutive retained ticks when `recording.inspect` is true. |
| `trace_recording` | `tick`, `offset`, `from?` | A UTF-8 recording fragment and `complete`. Start at byte zero, then advance by the fragment's byte length. With `from`, the recording also holds the world at that tick, which can be a reload's own tick. |
| `trace_prepare` | `tick`, `input?`, `viewport`, `digests?` | On the private replay, reconstruct the submitted interface and stop one commit before the requested tick. A recording with no commit shows its root. With `digests`, return the digest computed at each tick reached. |
| `moment` | `tick?`, `seconds?` | The world at least `seconds` (30) before `tick`, for a tool that keeps the play from there: `from`, `to`, `digest`, `seed`, `tick_rate` and `handoff` |
| `go` | `tick` | Stand at a tick that was played: `tick`, `digest`, `first_tick`, `latest_tick` |
| `take_over` | — | Forget what was played after this tick. The same fields as `go` |
| `say` | `text` | Show the person a line over the game for five seconds |
| `trace_commit` | — | On the prepared replay, observe one commit and return the input, rule and screen report. |
| `catalog` | — | `scene`, `scenes`, `prefabs`, `unassigned`, `components`, `resources`, `actions`, `settings`, as [the tool](#find-your-way-around) returns them |
| `world` | — | `digest`, `resources` by name, and `entities` by ID, each with its `prefab` and `components`. After 512 entities `unread` counts the rest. `experiment` compares two of them. |
| `census` | — | `prefabs` (counts), `unassigned` |
| `entities` | `group`, `has?`, `components?`, `limit` | List of rows with `entity`, `has` and `components` |
| `entity` | `entity`, `components?`, `field?` | Entity row with its `has`, or a requested field |
| `resource` | `name`, `field?` | Resource fields, or a requested field |
| `minds` | `entity?` | `minds`, each with `entity`, `name` and, as far as it has them, `order`, `going`, `knows`, `looks` and `before`, and `of`, how many there are |
| `watch_minds` | — | Acknowledgement. The game draws what everybody has in mind over its picture until this is stopped |
| `watch_entity` | `entity`, `components?`, `field?` | Acknowledgement, then entity events |
| `watch_profile` | — | Acknowledgement, then profile and frame events |
| `watch_pointing` | — | Acknowledgement, and the pointer picks things until this watch is stopped. `pointed` events with `chosen` and `answer`, and `pointing` with `on` false when the person ends it |
| `stop` | `subscription` | Acknowledgement of the retired watch |
| `set_component` | `entity`, `name`, `field`, `value` | Acknowledgement at the admitting tick |
| `set_resource` | `name`, `field`, `value` | Acknowledgement at the admitting tick |
| `spawn` | `prefab` | Acknowledgement at the admitting tick |
| `despawn` | `entity` | Acknowledgement at the admitting tick |
| `settings` | — | Control declarations and values with `owner` on each control |
| `set_setting` | `key`, `value` | Acknowledgement at the admitting tick for shared values, immediate for local values |
| `input` | `seat`, `map`, `field`, `edit`, `ticks?` | Acknowledgement that the input was queued |
| `screen` | `click?`, `choose?`, `key?`, `pad?`, `with_pad?`, `left_stick?`, `right_stick?`, `triggers?`, `pointer?`, `ticks?` | What the screen says after the act, with what each press did |
| `pause` | — | Acknowledgement of pause |
| `resume` | — | Acknowledgement that resume was queued |
| `step` | `ticks` | Acknowledgement after stepping |
| `mark` | — | A paused solo cursor, digest and maximum rewind distance in ticks |
| `rewind` | `mark?` | Digest and distance rewound to the most recent mark |
| `network` | — | Current link conditions and live RTT, loss, ticks-ahead and corrections |
| `set_network` | `delay_ms?`, `jitter_ms?`, `loss_ppm?`, `seat?` | Updated link conditions and live metrics |
| `take_reload_handoff` | — | Serialized solo world image and scene-entry handoff, with the committed pause state, digest and seed |
| `code_reload` | `library`, `pass` | Validate a checked native game candidate before handing over the world. |

`group` uses `by` of `prefab` or `component` with `name`, or
`unassigned` without `name`. Input `edit` uses `kind` of `hold`,
`release`, `press` or `steer`. Steering takes a numeric `x` and optional
`y`. A steering value for a heading is in turns, and
an aim takes its yaw as `x` and its pitch as `y`, both in turns. A timed hold or steer
lasts 1 to 120 eligible game ticks. A press takes one tick, and a release
has no duration. A paused edit does not consume any of those ticks.

While the game is paused, a hold, press or steer without `ticks` is refused with
an error that names `ticks`, and nothing of it is kept. A heading's steer is the
exception: it turns the player at the next tick either way. An action whose map
belongs to a context that is not open, such as play under a menu, is ignored as
a key would be. Release a hold or steer that was ignored before you send it
again.

A success reply has `id`, committed `tick` and `result`, with `null`
for an acknowledgement. A refusal has `id`, `tick`, `error` and
`error_code`. A request the game cannot read is refused under its own `id` with
the code `invalid-request`. Only a line with no `id` gets an unaddressed `error`. Subscription messages reuse the watch ID and add `event`:

| Event (v1) | Fields beyond the reply envelope |
|---|---|
| `entity` | A committed entity row or field in `result`, or `null` if gone |
| `profile` | `result.rules` with `scene`, `phase`, `rule` and `nanos`, and `result.prefabs` with counts |
| `frame` | `result.frame` with `tick`, `submission` and profiled pass `rows` |
| `open_tools` | No reply envelope. The game's tools key asks the tool to open its local page. |
