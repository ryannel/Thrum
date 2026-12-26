# Look into a running game with an agent

From your game's folder, start the Model Context Protocol (MCP) server.

```sh
thrum mcp
```

Set your MCP client's command to `thrum`, its argument to `mcp`, and its
working directory to the game. It uses standard input and output, so a client
starts it directly and talks to it without a port or a browser extension.
An exported game has none of this.

A first look takes three calls. `start` with `{}` opens this folder's game with no window and pauses
it, `picture` with `{"small":true}` shows it, and `screen` with `{}` reads its texts and buttons. Two
chapters go on from there: [compare two versions of a game](compare.md) and
[find out why it did that](why.md).

## Find your way around

Two tools answer with no game running, and so do the commands of the same
name. Nothing here needs the engine's source.

- **Can a game do this?** Call `describe` with `{"name":"split screen"}`, in any words. It answers `yes`,
  with what to use and a line of code, or `no`, with what there is instead. A question can have both: read
  each row. `partly` is a yes to some of your words, and `not_answered` holds the others: ask for those in
  another word. `nearest` rows only share words with yours and answer nothing. A `note` says when each row
  speaks for a part of the question and none for the parts together. `describe` with
  `{"section":"capabilities"}` lists every task and everything not built by name, and with `{}` returns an
  index of all there is to ask about. The document has a `schema_version`.
- **What is this called, and what does it do?** `docs` looks up one thing by name: a chapter, an SDK
  item, an error code, a command or a tool. Call `docs` with `{"name":"Query"}`, `{"name":"T0305"}` or
  `{"name":"rules#draw-random-numbers"}`. An answer stays under 4 KB. A long chapter answers with its
  opening and its sections, and `"full":true` returns all of it.
- **Where is it explained?** Call `docs` with `{"search":"save slots"}`.

With a game running, `catalog` returns the game's own names:

| Section | What it holds |
|---|---|
| `scenes` | Each scene with its phases and the fields that enter it. `scene` beside them is the running one. |
| `prefabs`, `components` | Each name with how many live entities have it. A component has the type of each field. A prefab with `spawnable` false needs values that only a rule supplies. |
| `resources` | Each resource with its fields. `read_only` marks the ones an edit cannot change. |
| `actions` | Each action map with its fields, whether each is a button, axis, stick, heading, aim or zoom, the kinds of `edit` it takes and its bindings. |
| `settings` | Each key with its value, `min`, `max` and `step`. A `step` of 0 takes any value between them. |

Call `catalog` with `{"section":"components","name":"Hero"}` to read one entry.
A field's shape is a type name such as `Num`, an object of named fields, or a
list. An enum's shape has `$variant`, which is how an `edit` names its value.
Every other tool takes these names, in full or by their last part when that is
unique. A name the game does not have is answered with the nearest ones it does.

## The tools

Each tool describes its own arguments, and `docs` with `{"name":"tool:picture"}` prints them.

| To | Use |
|---|---|
| Open and close a game | `start`, `stop`. The `target` is `offscreen`, `mac-metal` or `chrome-webgpu`, or `attach` for a game that `thrum run` has open. `host` and `join` make it a match |
| Check the source on disk | `check`, which answers with the file, the line and a fix. `cook` first brings in changed art and sound |
| Bring a saved edit in | `reload`, or [`experiment`](compare.md#see-what-a-save-changed), which also shows what it changed |
| See the picture | `picture`. `small` costs a quarter to read. `step` steps a paused game first, `show` draws [minds](minds.md) or [joints](joints.md#see-what-holds-what) over a 3D game, `costs` adds [what the frame cost](why.md#read-what-a-frame-cost), and `size` with `[1920, 1080]` pictures an offscreen game at another size, from then on |
| Hear it | [`listen`](sound.md#listen-to-the-game): how loud, what clips, what was heard and what hid it, in words, a picture and a WAV file. `ticks` steps a paused game and tells of those |
| Read and press what is on the screen | [`screen`](#play-as-a-player-does) |
| Drive an action by its name, on any seat | `input` |
| Pause, step, or [stand at any tick](compare.md#go-to-any-tick-of-the-play) that was played | `time` |
| Stand at the moment that [a marker](compare.md#point-at-a-moment) names | `start` with `marker` |
| Read the world | `status`, `entities`, `entity`, `resource` |
| Change the running world, not the source | `edit`, `settings` |
| See what a person or an agent changed by hand, take it back, or write it into the source | [`changes`](#the-tools-used-less-often) |
| Hear what went wrong, and what the rules say | [`log`](#read-what-the-game-says) |
| Play it a thousand times | [`playtest`](testing.md#play-it-a-thousand-times) |
| Find what nobody thought to ask about | [`playtest`](testing.md#find-out-what-nobody-asked) with `{"explore":true}` |
| Learn why | [`trace_input`](why.md#trace-a-key-press-or-touch) for a tick, [`pixel`](why.md#ask-what-a-pixel-is) for what a place in the picture is, or what the person points at |

Some answers worth knowing beforehand:

- **`status`** says for a 3D game what each part of its [look](light3d.md#the-look) became on this device and what
  [gave way](light3d.md#when-a-device-cannot-keep-up) to hold the rate, and which sounds play or were
  [not heard](sound.md#find-out-why-a-sound-was-not-heard).
- **A picture** has its `submission` and the `newer_tick` it shows. A running frame can be between two ticks, and then
  also gives its `older_tick` and `fraction`. It waits up to eight seconds for the scene's models, and then lists the files it
  lacks under `loading`.
- **`time` steps 1 to 120 ticks.** In a paused solo game `mark` remembers a tick and `rewind` returns to it. An
  experiment replaces the mark, and a reload retires it.
- **A press takes one tick.** While the game is paused, give `input` the `ticks` a hold or a steer lasts, and step them.
- **`playtest` with `{"explore":true}`** needs no scenario and takes about a minute after an edit of a rule or a level. `goals`
  says whether each end the game's scenarios name, or your `goal`, was `reached`. `findings` holds what broke and where a
  player falls out or is shut in, each with a recording and a tick for `trace_input`. `levels` holds the parts nobody got to
  and a map to look at, and `since` what your edit put out of reach. It does not know what you meant
  ([what it cannot do](testing.md#what-it-cannot-do)).
- **A setting** outside its range moves to the range's end, and the reply gives the `value` it stored. In a 3D scene
  `settings` also takes the numbers under `scene`, such as `sky.haze` and `look.exposure`.
- **`changes` with `{"operation":"keep","change":27}`** writes a value into the source. The number is in the list that
  `changes` with `{}` gives, and a value that somebody moved since has another one. `keep-again` says what else the
  write would change: send it once more to mean it. `cannot-keep` names the line to edit yourself. A change with
  `gone` is of something that is no longer there, and `undo` takes it off the list. `events` tells you when somebody
  else changed, undid or kept a value.

### The tools used less often

A client reads the list of tools into every conversation, so that list leaves some out. Call them through
`more` with `{"tool":"takes","arguments":{"operation":"list"}}`. Without `arguments` it says what the tool takes.

| Tool | What it is for |
|---|---|
| `changes` | [What anybody changed by hand](tools.md#undo-or-keep-what-you-changed), with where the source says it. `undo` takes one back, and `keep` writes it into the source |
| `inspect` | Look a model file over, with `picture` for [a sheet of it](view.md), or with `clip`, `time` and `out` for [a pose in numbers](view.md#read-a-pose-in-numbers) |
| `takes` | [Keep, compare, mark and restore turns](compare.md#record-a-turn-as-motion), and [keep what was just played](compare.md#keep-what-was-just-played) |
| `minds` | [What characters have in mind](minds.md#see-what-they-think-and-test-it), in words |
| `figure` | What the last picture had each `Figure` doing: its clip, and how far each planted foot slid or hung in the air. `worst` adds [the worst steps of the last eight seconds](figures.md#when-a-step-looks-wrong), each with its tick |
| `frame_costs` | [A picture's cost again](why.md#read-what-a-frame-cost), or costs for every later picture |
| `profile`, `watch_entity`, `events`, `unsubscribe` | Follow every rule's time, or one entity, tick by tick. `events` drains the rows. Stop with the `id` that began it |
| `network` | In a match, read the link or make it worse: delay, jitter and loss. On a guest, `ahead` says whether [the whole world is played ahead](multiplayer.md#what-answers-at-once) and why |
| `scenes` | The engine's own example scenes, in a checkout of the engine. `start` opens one by its `folder` |

## When a call is refused

Every call is checked before it runs, so a mistake is answered at once. A
refusal sets `isError`, and its `structuredContent` always has `success` of
false, `error` for you to read and `error_code` to branch on. The rest depends
on the code: `invalid-arguments` names the `field`, as in `group.by`, with
`allowed` or `expected` beside it, an unknown name has `nearest`, and a build or
rules refusal has `findings` or a `file`, `line` and `suggested_fix`. Look a
code up with `docs`. The [error chapter](errors.md) lists them all.

## Read what the game says

`log` with `{}` answers with everything since the last call: `errors`, what the rules said with
[`log!`](rules.md#say-something-from-a-rule) under `said`, and under `printed` what came from a `println!` or
a `dbg!`. Each line of the source has one row, however often it spoke:

```text
{"errors":[],"said":[{"at":"src/rules.rs:11:9","rule":"casks::rules::leak","times":180,"ticks":[1,90],
 "last":[{"tick":90,"entity":"1","text":"holds 4"},{"tick":90,"entity":"c","text":"holds 7"}]}]}
```

`log` with `{"about":"c"}` searches all that is kept for what an entity said, and `log` with `{"about":"leak"}` for a
rule or for words. `matched` says which of the three it found. [`trace_input`](why.md#trace-a-key-press-or-touch) lists what one tick said, under `log`.

A rule or a frame function that fails answers the call that ran it. `fault` holds its `rule` or
`frame_function`, its `tick`, the line `at` which it failed and the `entities` in hand. The game then waits
at the tick before: `status` says `paused` and why under `stopped`, and a picture has `stopped` too. Save a
correction and `reload`, and it goes on from that tick. `time` runs the same tick again.

A rule that never comes back is told as `T0318` to whoever asks for anything, within two seconds. Correct
the file and call `reload` as always: the game goes on at the tick before
([what happens meanwhile](errors.md#when-a-rule-fails-hangs-or-crashes)). `start` and `check` are refused in the
same way when the first tick or `game()` itself does not come back.

## Play as a player does

`screen` with `{}` reads what the screen says. Each row is a text, a `picture` by its words, a `button`, a `card`, a
`slot`, a `tile`, a `prompt`, a `bar`, a `map` and what is `on the map`, or a `slider`, a `toggle`, a `choice` or a
`field` with the `value` it shows, with the group it is `in`, its box `at` left, top, width and height in the picture's
pixels, and for a control whether it is `enabled` and `focused`. A name over a head says what it is `over`. `modal` is the title of the menu that is open, and `paused` says whether the game itself is
paused. So a menu can be checked without a picture.

Give it something to do and it answers with the screen that came of it:

| Do | Call `screen` with |
|---|---|
| Click a button by its label | `{"click":"Roll again"}` |
| Pick a card by the `key` it lists | `{"choose":"high"}` |
| Set a slider, a toggle or a choice by its words | `{"choose":"Music volume=40%"}`, `{"choose":"Subtitles=Off"}` |
| Write in a field | `{"choose":"Your name=Ada"}` |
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

An `offscreen` run opens no window, no sound output and no game pad. Every game you start has slots of its own for
saves, settings and changed controls, however many agents play at once. They begin empty, as for a new player, and go
when the game stops. The answer of `start` names the folder under `slots`. To go on from what an earlier game saved, give
`start` a folder of the project that stays, such as `"slots":"saves"`. `"slots":"player"` plays with the player's own, which
the game then changes. `"sound":true` lets you hear it.
The mix runs without sound too, so [`listen`](sound.md#listen-to-the-game) tells what a player would have heard. A shot
and a trace keep their saves in memory.

## See a save in the running game

After each save, send `experiment` with `{}` to [see what it changed](compare.md#see-what-a-save-changed), or call
`reload` with `{}` and then ask for `picture`. `"auto_reload":true` on `start` checks for saves before each step, screen and
picture. A refused save returns the error with its file and line, and the last good game stays.

A reply to `reload` has `world`. Read it before you use an entity's ID from an earlier call:

| World | What to expect |
|---|---|
| `kept` | The same entities at the same tick. A look shows at once, and a rule from the next step. A `reason` says what of the save was refused. |
| `reentered_scene` | A changed component or solid map needed a fresh scene. Read `reason`, then list the new entities. |
| `restarted_host` | The game's program began anew. Read `status` before you go on. |

`step_ms` says where the time went. On the Mac `compiled_by` is `rustc` when only the game's own Rust changed, which is
the quick way, and `cargo` otherwise. The game places its new code in memory itself. If `handoff.loaded_by` says
`dlopen`, macOS scanned the library first, which takes seconds beside other builds, and `reason` says what caused it: most
often a `thread_local!`, so leave that out of a game you are editing.

**To work beside somebody who plays,** let them keep `thrum run` open. Give `start` the arguments `{"target":"attach"}` in
the same folder, or `{"target":"attach","wait_ms":30000}` while it is still starting. The watcher brings saves in by
itself, and prints a `THRUM_RELOAD=` line for each. `tools_url` picks one of several games. `thrum run --offscreen` is
the same with no window.

- **Off the screen the clock follows the ticks.** Each tick runs the frame functions with one tick's `Frame::dt()`, and
  waiting while paused takes no time, so a burst or a kick is still there in the next picture. A window and a page do the
  same while you hold them paused.
- **A Mac window needs a display that is awake.** Use `offscreen` for work that only needs pictures.
- **`unconfirmed: true` in a reply** means the game may have the save already. Read `status` and a picture, then
  `reload` again.
- **A live match, an attached client, a recording and a replay** take no new code through these tools.
- **From a checkout of the engine,** a saved `.wgsl` file of the engine's shows too. `reload` lists it under
  `engine_shaders`, or gives the `file`, `line` and `column` of an error under `place`.

[Compare two versions of a game](compare.md)
