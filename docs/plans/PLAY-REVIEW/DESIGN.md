# Takes, markers and headless trials

A designer plays a game an agent is changing. When something is wrong they pause, copy one line of text and paste it
into any chat. Any agent with the project turns that line into the exact frame, plays the game back to it, fixes the
rule and shows the same moment before and after. For a question no single turn answers, such as whether a gentler rudder
makes more players miss the mark, the same rules run thousands of times with no window.

[The agent guide](../../sdk/agent.md#record-a-turn-as-motion) teaches the commands. This page is for changing what is
behind them.

## Shape

| Where | What it holds |
|---|---|
| `crates/thrum-review/src/store.rs`, `take.rs` | A **take**: one turn of a game, kept whole, and the folder that keeps them |
| `crates/thrum-review/src/marker.rs` | A **marker**: the line that names a frame, and a point in it |
| `crates/thrum-review/src/sequence.rs`, `compare.rs` | What each kind of recording may claim, and how two takes line up |
| `tools/thrum-cli/src/mcp/experiment/` | Recording: steps a turn, reads the world and keeps the take |
| `tools/thrum-cli/src/review/` | `thrum takes`, replay, restore, capture on the clock, and the local review page |
| `crates/thrum-playtest/` | Trials of a game's rules across processes, and the comparison of settings |
| `examples/helm-course` | The small game the trials are tested on: a ship with drift, wind from a seed, and a mark to stop at |

`thrum-review` draws nothing and starts no game. It keeps and checks what the tool hands it.

**A turn becomes a take.** The tool starts a game of its own with an empty save folder, or marks the designer's paused
game and puts it back afterwards. It notes the world, sends the actions, steps the turn, and keeps ten parts: the build,
the rule set, content, settings, start state, seed, the SDK's recording of the inputs, events, readings and captures.
Each part and picture is a file named by its hash. The **take's identity is the hash of its manifest**, so equal turns
are one take and nothing in it can change unnoticed.

**A take becomes play again.** Replay checks the rule set, starts the game from the start state, sends the recorded
inputs and compares the world's digest at each captured tick. Restore stops at one marked frame.

**Changing what a take holds** changes its manifest, and so its format number (`MANIFEST_FORMAT` in `store.rs`). The
store still reads the format before. Keep that up, or every pinned take and pasted marker is lost.

| State | Owner |
|---|---|
| Recordings, saves and world images | The SDK. A take holds the SDK's own recording and has no format of its own for one |
| Takes, pins and the storage budget | `TakeStore`, in the game's `.thrum/takes`, which Git ignores |
| The project's identity | `.thrum/project-id`, which Git keeps, so every clone is the same project |
| The submitted pictures and their records | [Engine capture](../../CAPTURE.md#how-a-frame-is-taken) |
| What counts as a win, a miss or a score | The game. No engine crate knows a genre |

## Decisions that bind

- **A marker is text, not a link or a file.** It is `thrum1:<project>:<take>:f<frame>:t<tick>:<fraction>`, with a point
  `:x,y` if one was picked, and at most 160 characters. It survives a chat and needs no server. A frame has one
  spelling, so two people who mark it write the same line.
- **Nothing is ever swapped in.** A marker from another project is refused before the search. A take that has gone is
  named as gone. The nearest frame is never offered, because a fix judged on the wrong moment is worse than an error.
- **A missing picture does not lose the take.** Its record, inputs and readings still open, marked as having no picture.
- **Rules that changed are refused.** Replay names both rule sets. Playing old inputs under new rules gives another turn
  that looks like the old one.
- **Recordings say what they are.** `sampled` is chosen stills, `fixed` one paused picture for every tick, and
  `realtime` a capture of the turn played on the clock. `Sequence` refuses frames its mode could not have made. So
  stills can never pass as motion, and smooth stepping never as proof that the game runs smoothly.
- **A realtime take is played twice.** The turn is stepped first, to know its inputs and world, and then played in a
  fresh game while the engine's submitted frames are captured. Both start from the first unpaused world.
- **A comparison is matched or says why not.** Takes line up by ticks from each one's own start, and by the fraction
  between ticks. A different picture size, view or camera leaves them unpaired with the reason. A difference in framing
  would otherwise read as a difference in the game.
- **Space is bounded and pins are safe.** The store holds 64 MiB. Past that the oldest unpinned takes go. If the pinned
  ones alone leave no room, the new take is refused.
- **The recording is limited** to 120 ticks for `fixed`, and to 600 frames or ten seconds for `realtime`
  (`mcp/experiment/motion.rs`). A take is for a moment, and a long capture belongs to [engine
  capture](../../CAPTURE.md).

## Headless trials

A **scenario** is everything that decides a run: the rule set, a seed, a start, the inputs, the settings and when to
stop. A **trial** is one run of it. `Runner` starts the game's own headless program several times and sends each a
scenario as a line of JSON. A sweep (`sweep.rs`) runs the same seeds under each value of one setting.

- **Workers are processes,** so a rule that panics loses one trial and not the batch. The runner starts another worker
  and goes on. Results come back in the order asked, so the number of workers changes nothing.
- **A miss and a crash are kept apart.** A ship that never reaches the mark is an **outcome**. A worker that died or ran
  out of time is an **infrastructure failure**, with no score. Counting a crash as a loss would make a broken build look
  like a hard game.
- **Settings are compared seed by seed.** The report averages the differences between runs of the same seed and gives a
  95% interval, because the spread between seeds is much wider than the effect. It needs two pairs. When the interval
  includes no difference, it names no winner.
- **A run is kept small.** Each trial keeps its score and digest. Full traces are kept for the median run, the worst
  miss and the farthest outlier, and any other can be run again from its scenario.
- **A worker links no renderer or sound.** Keep it so: a trial must run on a machine with neither.

`python3 scripts/playtest_tree.py` checks that last rule for the course. Nothing runs it for you.

## The wait for a change

An agent's speed is mostly the wait between saving a file and seeing the result. `python3 scripts/iteration_bench.py`
times that wait from outside, as an agent has it, with an installed `thrum`: from `thrum new` to the first picture, and
from a saved rule, scene or shader to the picture that shows it. `--busy 12` runs compilers beside it. Read a time only
with the load printed next to it. It is a record and never a gate.

## Known limits

- **Any 3D game is always unpaired.** `CameraDescriptor` describes a 2D view only, so `compare` reports that no camera
  was recorded. A person can still judge the two pictures.
- **A marker's point names a place, not a thing.** The `object` it could name is always empty.
- **A frame between two ticks cannot be restored exactly.** The game pauses on the newer tick and says so. The picture
  in the take is still the one that was marked.
- **Replay starts the game again for every captured frame,** from the start of the turn. A take of 120 ticks is slow.
- **The tick rate is read from the game's source** (`review/tick_rate.rs`), because the running game does not report it.
  A rate that is not a plain number needs `tick_hz`.
- **Takes stay on the machine that made them.** A marker sent to another clone names a take that clone does not have.
- **Trials have no command.** A game's own tests or a small program use the crate. A failing trial cannot be opened in
  the playable game, and no player in the engine presses buttons at random or finds its own way.
- **A hung trial waits for ever** unless the caller sets `RunnerConfig::with_timeout`, and a worker's error output is
  thrown away.
