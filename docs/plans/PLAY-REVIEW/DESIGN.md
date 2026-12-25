# Takes, markers and headless trials

A designer plays a game an agent is changing. When something is wrong they press one key, and what they just did is kept
while the game goes on. The key gives one line of text to paste into any chat. Any agent with the project turns that
line into a game that stands on that very tick, looks at how it came about, fixes the rule and shows the same moment
before and after. The designer can pause and go back through the last minutes themselves. For a question no single turn answers, such as whether a gentler rudder
makes more players miss the mark, the same rules run thousands of times with no window.

[The agent guide](../../sdk/compare.md#record-a-turn-as-motion) teaches the commands. This page is for changing what is
behind them.

## Shape

| Where | What it holds |
|---|---|
| `crates/thrum-review/src/store.rs`, `take.rs` | A **take**: one turn of a game, kept whole, and the folder that keeps them |
| `crates/thrum-review/src/marker.rs` | A **marker**: the line that names a frame, and a point in it |
| `crates/thrum-review/src/sequence.rs`, `compare.rs` | What each kind of recording may claim, and how two takes line up |
| `tools/thrum-cli/src/mcp/experiment/` | Recording: steps a turn, reads the world and keeps the take |
| `tools/thrum-cli/src/review/` | `thrum takes`, replay, restore, capture on the clock, sending a play, and the local review page |
| `crates/thrum/src/game/recording/live/` | What a running game remembers of its play, and going back in it |
| `tools/thrum-cli/src/mcp/experiment/moment.rs`, `tools_page/keep.rs` | Keeping what was just played, and starting a game at a marker |
| `crates/thrum/src/game/recording/sent.rs` | What a play that is sent says of itself, and handing it over at its end |
| `crates/thrum-playtest/`, `tools/thrum-cli/src/playtest/` | [Headless trials](#headless-trials) |

`thrum-review` draws nothing and starts no game. It keeps and checks what the tool hands it.

**A turn becomes a take.** The tool starts a game of its own with an empty save folder, or marks the designer's paused
game and puts it back afterwards. It notes the world, sends the actions, steps the turn, and keeps eleven parts: the build,
the rule set, content, settings, start state, seed, the SDK's recording of the inputs, events, readings, captures, and the
game's own files if they are still the ones it was built from.
Each part and picture is a file named by its hash. The **take's identity is the hash of its manifest**, so equal turns
are one take and nothing in it can change unnoticed.

**What was just played becomes a take.** A game that a tool started always remembers its last play as a row of
**stretches**: a world image and the inputs after it, a new one about every ten seconds. It holds 18,000 ticks, which is
five minutes, and 128 MiB of images at most, and the oldest stretch goes first. An image holds up one tick, so one that
takes more than 4 ms is made less often in proportion, down to one every 4,096 ticks. Keeping hands a tool the image at
or before the tick asked for and the inputs since. That is a take of the `realtime` kind with one frame, the picture
that was on the screen, and the marker names it. The game is asked four questions and goes on between them.

**A game goes back in what it remembers.** `go` plays the stretch up to the tick in a game of its own, checks the
digest against the one recorded, and puts that world into the window between two pictures, as an edited one is. The inputs
that came after lie before it as a **carried turn**, which is also what a game that starts from a take plays. So stepping
plays what happened, until an input parts from it or `take_over` drops the rest.

**The slots of a game that went back** (`crates/thrum/src/game/save/gone_back.rs`) are written by no tick that was
played before. The first that goes another way saves again, because whoever plays on for an hour wants that hour kept. A slot
last written after the tick they parted at holds progress this play never made, so it is kept beside the new one as
`best.later.save`. Refusing to go back would have cost every game with progress the strip, and keeping such a play's
saves in memory would have lost the hour.

**A take becomes play again.** Replay checks the rule set, starts the game from the start state, sends the recorded
inputs and compares the world's digest at each captured tick. One game plays the whole take and stops on each captured
tick for its picture. Restore stops at one marked frame.

**A take plays beside the game as it is now.** `tools/thrum-cli/src/edition.rs` makes a game of the files the take kept,
and they must give the take's rule set. `mcp/beside.rs` starts that game, starts the current files in the take's world
with the take's inputs, and steps the two together. The second of those is a new turn: it is never called a replay, and
its status says which inputs these rules cannot take. The Review tab's *Play beside* asks for the same thing.
`beside/compare.rs` finds the first tick at which a watched value differs. An ID, or a field that one version alone
declares, is no difference, and what could not be compared is said.

**Changing what a take holds** changes its manifest, and so its format number (`MANIFEST_FORMAT` in `store.rs`). The
store still reads the two formats before. Keep that up, or every pinned take and pasted marker is lost.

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
  would otherwise read as a difference in the game. A 2D camera is its centre and scale. A 3D one is where it stands, how
  it looks and leans, and its field of view. The review page still shows two unpaired moments side by side, and says so.
- **Keeping never stops the game.** Whoever keeps is another process or another thread. The marker is of the tick in the
  picture taken for it, which is a few ticks after they asked, and one that waits for an agent's picture is a little later. A person's game is moved only by that person, or by an agent that attached to it.
- **A play that is sent is a recording,** so every program that reads one reads it: a window, an exported page, a trace, a
  test. It is packed, rooted at its world image, ends at its tick, and names its game by package. It holds no picture and
  no source. Taking one in makes a new take, since a take's identity includes the project it is in.
- **Other rules are said, not hidden.** A sent play under other rules plays only after words that say so, because whoever
  opens it cannot install the sender's. Another game's is refused. A digest is claimed only under the same rules.
- **Space is bounded and pins are safe.** The store holds 256 MiB. Past that the oldest unpinned takes go. If the pinned
  ones alone leave no room, the new take is refused.
- **The recording is limited** to 120 ticks for `fixed`, and to 600 frames or ten seconds for `realtime`
  (`mcp/experiment/motion.rs`). A take is for a moment, and a long capture belongs to [engine
  capture](../../CAPTURE.md).

## Headless trials

`thrum playtest` answers a question about most plays. [The testing chapter](../../sdk/testing.md#play-it-a-thousand-times)
teaches it, and this is what is behind it.

A **scenario** is a function in the game (`Game::playtest`): a scene, who plays, when the play is over and which numbers
to read. A **trial** is one play of it, settled by the rule set, a seed and the settings. A **variant** is one set of
settings, and every variant plays the same seeds.

| Where | What it does |
|---|---|
| `crates/thrum/src/game/playtest.rs`, `playtest/worker.rs` | What a scenario may say, and the loop that plays one inside the game's own program |
| `tools/thrum-cli/src/playtest/` | Builds the game's rules into a windowless **worker**, reads the command, and records and pictures the seeds chosen |
| `crates/thrum-playtest/` | The lines the two exchange, the processes, and the report with its statistics. It knows no game type |

- **The worker is the program `thrum check` builds,** with another `main`: rules, SDK and content, and no picture, sound or
  socket. The crates a tick spends its time in are optimized, which makes a play about eight times faster than an ordinary
  development build.
- **Workers are processes,** so a play that ends its program loses one trial and not the batch. The runner starts another
  and goes on. Results come back in the order asked, so the number of workers changes nothing.
- **A worker says which rules it holds,** and the runner refuses one whose rules are not those it was asked to play. So
  numbers from two sets of rules are never put in one report.
- **A miss and a failure are kept apart.** A hero who never reaches the end is an outcome. A rule that panicked, refused or
  hung is a failure, with its words, its line and its tick, and it counts in no average. Counting a crash as a loss would
  make a broken build look like a hard game.
- **A hang is a tick that takes too long,** not a play that does, and the rule that does not come back is named. The worker tells the runner the tick it is on, and one
  that stays there is stopped. After five of them the runner starts no more plays. The worker speaks four times a second,
  so the shortest wait is one second.
- **A bot only works the controls.** One that sets, spawns or steps is refused, because a recording holds inputs alone. Its
  chances are drawn apart from the world's, so a bot that hesitates once more leaves the world as it was.
- **Variants are compared seed by seed.** The report averages the differences between plays of one seed and gives a 95%
  interval (Student's t), because the spread between seeds is much wider than the effect. It needs eight pairs. When the
  interval includes no difference, it names no winner.
- **A crash cannot win.** Plays that break are often those going badly, so the seeds left over flatter a variant that
  crashes. A verdict stands only if it holds with each seed that broke under one of the two counted against it, as far as
  any play went. Variants are ranked with their broken plays as the worst seen, and the report says how many each had.
- **A play is kept by playing it again.** The first pass records nothing. The seeds chosen are played once more with a
  recording, and the tool checks that each came to the same tick and digest. A play with settings of its own starts its
  recording from an image of the world, because that holds the settings.
- **To watch a seed is to make takes.** Each variant's recording of the same ticks is replayed with a picture of every tick
  and kept as a `fixed` take, so everything here that works on a take works on it.

### The search

`thrum playtest --explore` plays with no scenario. [The testing chapter](../../sdk/testing.md#find-out-what-nobody-asked)
teaches it. It is the search of Go-Explore (Ecoffet and others, 2021), which others have used to test whether a level can be
walked: keep every place reached, go back to one, and play on from there by chance. What Go-Explore has to learn, which is
to return, a Thrum world does by being put back.

| Where | What it does |
|---|---|
| `crates/thrum-playtest/src/explore/` | The archive of places, which to try next, the graph of steps, what is kept for the next search, and running a search again past a tick that ends the program |
| `crates/thrum/src/game/playtest/explore/` | The hands, the eyes and the verdicts: `hands` works the declared actions, `sight` reads the player's place and the game's words, `ground` looks for places to stand, `verdict` and `since` say what is wrong |
| `tools/thrum-cli/src/playtest/explore.rs`, `found.rs`, `map.rs` | The command, the report and the picture |

- **A place is where the player is and what the game says.** The cell is about as wide as the player. The game's **words**
  are its scene, its phase and every countable field of its own resources and components, read by name. A fraction says
  how something moves and is left out. So is a word that changes with nobody there, that goes to and fro, or that takes
  more than forty values. Half the attempts begin at a place whatever the words, because a game that counts something has a
  new state for every step of the count.
- **A place seldom reached is tried most.** What everybody passes is easily passed again. The far side of a jump one in a
  thousand makes is where the way goes on.
- **Some are led.** Somebody who took one key of three has found the way to a door, and somebody else the way to another. An
  attempt in four begins in one state of the game and is led to where the game changed in another, by the hands of whoever
  went from each place to the next. So that two of three keys are told from another two, up to eight things that stay
  where they are are words one by one.
- **A tick that breaks every play is passed by.** A rule that fails by chance fails at the same tick of all plays of one
  world. When two attempts in five break the same way there, the search begins again in the world of the next seed.
- **A search repeats.** Attempts are made in rounds of 64. Each draws its chances from the seed and its own number, plays
  from an archive nobody changes meanwhile, and is taken in by its number. The threads there are change how long it takes
  and nothing else. Only the clock can end a search early, and the report then says so.
- **Two tempers play.** A careful player does one thing at a time and holds it. A reckless one does everything at once. A
  finding says whether the careful one had it too.
- **Whoever is shut in is tried again.** The steps that were seen are a graph, and a part of it that no step leaves may
  only be one that was tried little. At least 160 attempts begin there before it is told. Being put back to a start is no step.
- **Every finding is played again** from the start of its world in a new game, as an ordinary recording. A play that comes to
  another world then, or to another than the world that was put back, is a finding itself.
- **A tick that hangs or ends the program** cannot be caught inside it. The search is run again, which repeats it to that
  tick, and goes on without that attempt. After six of them it stops in that round and tells what it has. A frame function
  is watched and caught like a tick. What the search itself cannot go on from, a panic in its own code too, ends it with
  the reason and is not tried again.
- **What broke since is asked of the old ways.** A search keeps the way to every place and word. Under other rules
  the ways to what is missing are played again, then attempts begin beside it, and only then is it told. It is called lost
  when the old way visibly goes otherwise. A game has no name for its levels that all games would have, so a level goes by
  its size, and one that grew is matched with the new level in which a player stands in the same places.

## The wait for a change

An agent's speed is mostly the wait between saving a file and seeing the result. `python3 scripts/iteration_bench.py`
times that wait from outside, as an agent has it, with an installed `thrum`: from `thrum new` to the first picture, and
from a saved rule, scene or shader to the picture that shows it. `--busy 12` runs compilers beside it. Read a time only
with the load printed next to it. It is a record and never a gate.

## Known limits

- **A marker names a thing only if somebody pointed at it.** The game knows what its picture shows while it is on the
  screen, so what the person clicked in it is kept with the take. A point that is picked in a kept picture afterwards has
  no `object`.
- **A frame between two ticks cannot be restored exactly.** The game pauses on the newer tick and says so. The picture
  in the take is still the one that was marked.
- **Two pictures of one 3D world can differ slightly.** They pair by camera, but what the renderer keeps from picture to
  picture depends on how many were drawn before, so `pixels_changed` alone does not show that a 3D world changed.
- **A marker finds a take only where the take is.** Pasted in another clone it names a take that clone does not have. Send
  the play, and that clone gives it a marker of its own.
- **An exported game cannot keep its play.** It remembers nothing, so only a game that a tool started can be the sender. Nor
  does it take what the tools did to a world, so a sent play in which they stepped or edited stops there with a refusal.
- **A take of a 3D game is large,** about a third of a megabyte for each picture at 640 × 360. A watched moment is
  therefore four seconds.
- **A scenario has one player,** and so has a search. A scenario's bot does what it is written to do.
- **A search knows what it sees change.** It cannot tell a wall that ought to be there from one that ought not, does not
  look at the picture or hear the sound, and does not find what only timing by the frame or a long plan reaches.
