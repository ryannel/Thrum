# Sessions

This is how up to sixteen players on different machines share one running game. `crates/thrum-network` owns the match:
who is in it, whose input counts for which tick, how a newcomer gets the world, and what happens when a copy goes wrong.
[The session guide](../../SESSION.md) teaches the API. [TRANSPORT](../TRANSPORT/DESIGN.md) moves the bytes,
[GAME-SDK](../GAME-SDK/DESIGN.md#matches-and-prediction) puts a game's world in a session, and C13 in
[CONTRACTS](../../design/CONTRACTS.md) holds the rules other crates rely on. Read this before changing
`crates/thrum-network`.

## What a player gets

Everyone sees the same enemies in the same places. What you do answers at once: all of it in a small world, and your own
character in a crowd. You can arrive late, or lose your
connection and come back to the same character. One slow or broken machine does not slow the others.

It rests on one idea: **the host shares the input, not the world**. The rules give the same bytes on every device from
the same input ([SIM-2D](../SIM-2D/DESIGN.md)), so a client that steps the host's input has the host's world. What a
match sends each tick therefore does not grow with the size of the crowd. Only the image sent to a newcomer does.

## Shape

| Where | What it holds |
|---|---|
| `src/session.rs` | `Settings`, the `World` a game supplies, roster types, refusals and results |
| `src/session/host.rs` | `Host`: owns the one true world, admits input, commits ticks, sends sets and images |
| `src/session/client.rs` | `Client`: a copy of the world that changes only by an image or by the next set |
| `src/session/clock.rs` | `Lead`, how far ahead a client writes input, and `Clock`, the tick its picture shows |
| `src/session/client/ahead.rs` | The whole world, played ahead of the host while a tick of it is cheap |
| `src/session/prediction.rs` | The player's own character alone, run ahead of the confirmed world |
| `src/session/wire.rs`, `envelope.rs`, `input_batch.rs` | The bytes, checked before anything uses them |
| `src/future_input.rs` | Input staged for ticks that have not come yet |

The words used here:

- An **admitted set** is everything the host let into one tick: a frame for each of the sixteen slots, plus joins and
  departures. A slot with no frame keeps its last axes and does nothing else.
- A **slot** is a player's place in the world. The **roster** says which slots are occupied and which are away.
- A **world image** is the whole committed world as bytes, and a **baseline** is an image sent to a client with the
  roster and settings.
- A client is **held** up to the last tick it has every set for, and **stepped** to the last tick its world committed.
  The difference is its **backlog**.

Host and client never read a clock or open a socket. The caller passes the time and a link, so a test runs a whole match
in virtual time and it repeats exactly.

| State | Owner |
|---|---|
| The world, its digest and its image | The game's `World`, over `thrum-core`'s runtime (`sim/runtime/image.rs`) |
| Slots, tokens, epochs, staged input, waiting commands, unacknowledged sets | `Host` |
| Received sets, the lead, the playout position, unanswered input, predicted states | `Client` |

### A host tick

`Host::advance` does this on the host's own clock, whatever any client does:

1. Read each link: hellos, input, commands, reports and closes. Input is staged for the tick it names.
2. For each slot take the frame due, add waiting commands until it holds eight actions, and step the world.
3. If the tick is a multiple of the digest interval, take the digest.
4. Encode the set once, keep it, and send each client one datagram with the sets it has not acknowledged.

A host that falls behind commits up to eight ticks in one call and drops none.

### A client's advance

`Client::advance` reads the link, then writes this tick's input and sends it with its report, and only then steps its
world. The order matters: catching up can take several ticks of work, and input written after it would be late. It steps
the ticks its playout position has reached, checks the digest when a set carries one, and compares the predicted
character with the confirmed one. A client that plays the whole world ahead takes every set it has, mends what it
guessed wrong and guesses on to the tick its picture needs.

### Joining, dropping and returning

There is one way in, for the first player and the last. The client says hello with the protocol, the rule set's identity
and, if it has one, its token. The host reserves a slot, writes an image at that tick and sends it in 32 KiB pieces
while play goes on. The client restores it, steps the sets since as fast as it can, and reports. When its backlog is
within the `behind` limit and its sets fit a datagram again, the host puts "joined" in the next set and every machine
sees the character appear on that tick.

A lost link puts "away" in a set, and the slot waits for the grace period. A return with the token is the same join into
the same slot, ending in "back". If the host still thinks the old link is alive, as after a page reload, the token takes
the slot from it at once. A new link always has a new epoch, and nothing sent under an old epoch is admitted.

A player who leaves closes the link as `Close::Left`, at any stage, and the host frees the seat at once. Every other
close may be an accident, so the seat waits.

The session never dials again by itself. In an SDK game `Guest::advance_with_link` (`game/multiplayer/live.rs`) does,
every half second, after a timeout, a transport failure, `Absent`, `Silent` or `Synchronization`. While it is returning
it also asks again after being told the match is full, because the host may still count its old link. It stops 30
seconds after the grace period, and the player reads why. Any other close is final.

## Rules that must hold

- **A set is sent only after its tick has committed.** So a set is also the receipt for the input in it, and there is no
  second confirmation message. The price is that every client also waits out the host's own step. If that step fails, no
  set goes out for that tick and the match ends.
- **A committed tick is never changed,** on the host or on a client. Input that misses its tick is refused. What a
  client plays ahead is a guess and no commit, and nothing of it is saved or sent.
- **An order takes effect after the tick its player saw.** The header of a command carries the tick that the player's
  screen stood at, and the host commits it in a later one. A screen that is ahead of the host could otherwise answer a
  question before it was put.
- **The world holds slots and never connections.** Epochs, tokens and link ids stay in the session. Joining and leaving
  then cannot make two worlds differ.
- **Everything a rule reads is in the world or in the rule set's identity.** A setting kept anywhere else lets a client
  accept an image and then drift. The identity comes from the sources, the compiler and the action wire at build time,
  never from a version number a person must raise. The SDK's is in `crates/thrum/src/game/multiplayer/identity.rs`.
- **An image is taken whole or not at all.** `restore` checks every byte before it replaces anything, and a client that
  cannot use an image keeps the world it had and asks again.
- **A whole packet is decoded and checked before any of it is used,** on both sides. One that breaks the protocol closes
  the link.
- **Every store has a limit, and each limit has one outcome.** The limits are `Settings`, which the host chooses and
  sends in the welcome. `Settings::valid` holds their ranges. Most count ticks. `Settings::at` makes each last as long
  at one tick rate as at another, and the counts on this page are the ones at 60 ticks a second. An SDK game sets only
  its tick rate, grace and seats (`game/multiplayer/world.rs`, `host`). Its clients take `image_limit` from
  `Settings::default()` and not from the welcome, so changing it for a host alone leaves the two sides unequal.
- **Raise `PROTOCOL` in `session.rs` when any message changes.** Two builds that disagree about bytes must be refused at
  the hello. That includes a new `Refusal` or `EndReason`, since `client.rs` closes the link on a number it does not
  know. Their words for a player, and those for each `Close`, are in the SDK's `closing.rs`.
- **A match that ends tells everybody.** After `Host::stop`, keep advancing until `Host::stream` has let every link go:
  the host sends the missing sets first and the end of the match on a later call. A host dropped sooner closes each link
  as `Close::Ended`, which also tells its players, though they miss the last ticks.
- **A link the host does not take is told why.** `Host::connect` closes one too many as `Close::Full` and one too late
  as `Close::Ended`. The client reports those as the `Refusal` a hello would have got.
- **Results must be drained.** Unread results count towards the 8,192 inputs a client may have open, and at the limit it
  stops writing input.

## The set stream

Sets travel as datagrams, and each datagram repeats all the sets the client has not acknowledged while they are no more
than 400 bytes. A lost packet is then repaired by the next one, a tick later. When they are more, as when sixteen
players steer all the time, a datagram repeats the newest three, and a set whose acknowledgement is three ticks later
than acknowledgements have been goes again by itself. The client's acknowledgement rides on every input datagram. When
the sets no longer fit in 1,000 bytes, as after a stall or during a join, they go down the reliable lane until the
client catches up. A client takes sets from both and ignores ones it has.

A set says what changed. It names the slots whose frame came in one mask and those with something new in another, and
holds axes, actions and orders for the second alone. So it is three bytes when nobody turns a stick, and a slot that
holds still costs nothing. In a yard of cars at 60 ticks a second, where everybody turns twice a second, over 100 ms
there and back that shakes and loses one packet in twenty, a guest sends 9 kB each second and gets this (25 December
2026):

| Players | A guest got while a set held every slot | A guest gets |
|---|---|---|
| 2 | 14.2 kB | 9.1 kB |
| 4 | 21.4 kB | 12.0 kB |
| 16 | could not play | 24.7 kB |

With every stick moving in every tick it is 13, 19 and 26 kB (`tests/ahead.rs`).

An ordered stream lost because one lost packet holds up every tick behind it. In a timing model at 100 ms round trip
with 2% loss, a client could step a tick 76 ms after the host committed it with datagrams and 227 ms with a reliable
stream (M3 Max, 13 November 2026).

The host keeps one list of encoded sets for everybody, up to 3,600 (`backlog`). A client that falls off the end is given
a new image when it next answers, or closed if it was still joining. The list lasts exactly as long as the
60-second join deadline, at every tick rate, so a longer `join_ms` needs a longer list too.

## Timed frames and commands

| | Timed frame | Command |
|---|---|---|
| For | Sticks, and actions that belong to a moment, like a jump | A choice that must count once, like an upgrade |
| Sent | By datagram. Each carries the last two frames | Reliable, in order |
| If it is late | Lost, and never applied to a later tick | Applied at the next tick with room |
| If the link breaks | Discarded | `Uncertain`, and never sent again |

A command in flight when the link broke may or may not have counted. One the host had already applied when it wrote a
repair image is `Uncertain` too. Sending it again could spend a player's money twice, so the game looks at the new world
instead. A menu choice on a timed frame was rejected because one lost packet
would eat it. Repeating two frames recovers nearly all loss at 2%, and eight did no better in the same model.

## How far ahead a client writes

A client stamps its input for a tick the host has not reached. `Lead` sizes that gap from what the host reports: how
many ticks early the newest frame arrived, its **margin**. The lead starts at the measured round trip plus half of it
plus two ticks. It rises quickly, by up to eight ticks when frames run late, and falls slowly, by one tick a second. No
clock is compared between machines.

A fixed lead was tried in the model. Five ticks suits a 100 ms round trip and misses every tick at 250 ms.

## The playout clock

Sets arrive in bunches, and the picture must not. `Clock` keeps a **position** on the tick line that moves forward with
the client's own clock and aims to stay a buffer behind the newest set. The buffer is four ticks, grows when sets run
late, up to half of `behind`, and shrinks by one after 180 arrivals on time. The world commits a tick when the position
reaches the tick before it, so there are always two committed ticks to draw between. Even on a local network, then, the
others are drawn about 70 ms behind.

- The position runs at 1.1 of normal speed when it is over two ticks behind its target, and 0.85 when over six ahead.
- When the next set is missing, the picture holds still. That is a **stall**, and `take_stall` reports it.
- A backlog over 30 ticks is too much to make up at a tenth over pace, so the client **skips**: it commits as many ticks
  as it can and places the position there. `take_skip` reports it, and the state is `Behind` meanwhile.

Outside a skip the position never jumps. Stepping every set held and drawing between the last two was rejected: digests
still agree and every fraction is right, while the picture leaps. The tests in `tests/playout_position.rs` bound the
movement between two samples, which is what catches it.

## Digests and repair

Every 30 ticks the set carries the host's digest. A client whose world differs stops, reports its digest by component,
and gets a new image on the same link. Its player stays in the match, moving from the input it still sends. The host's
`take_divergence` says which components differed, which is where to start when rules drift.

A difference the rules overwrite before the next digest tick goes unseen. Set `digest_interval` to 1 to look at every
tick when hunting one. A connection that needs a fourth repair is closed, because an image does not cure a machine whose
rules differ. The count starts again after a minute without one (`steady`), so repairs hours apart never end a long
match for a player.

## Slow and hostile players

| The player | What happens |
|---|---|
| Stops acknowledging | Sets are kept to the backlog limit, then a new image when it answers |
| Receives sets but cannot step them | Shown as behind. Closed as `UnableToKeepUp` after 600 ticks |
| Stops taking reliable messages, or does not finish joining | Closed after 60 seconds |
| Sends no input | Axes go neutral after 30 ticks without a frame in time. Closed as `Absent` after 600 without any |
| Sends more frames than time allows, or bytes that do not decode | Closed |

A client reports what it holds and what it has stepped, because one that reads promptly and steps at half speed looks
healthy from its acknowledgements alone. It is closed and not repaired: an image would not make it faster.

## The world played ahead

Without it, what a player does shows after a trip to the host, one back and the buffer: 230 to 370 ms at a 100 ms round
trip. So a client steps the whole world ahead of the host, as far as its own input reaches, while its world says that
this is cheap (`World::step_cost`). It is lockstep underneath: the world a client confirms is what it always was, bit
for bit.

- **What is guessed.** The player's own input is known. Every other player is guessed to go on as they were: the same
  axes, and the same hand where the game says that an action is one (`World::goes_on`). Joins and departures are not
  guessed.
- **A right guess costs nothing.** A set that says what was guessed is kept (`World::keep`). For any other the world
  goes back to the last confirmed tick (`World::take_back`), takes the sets it has and is guessed anew. Guessing only
  the axes was tried, and since a held button is in every frame, every tick was then stepped ten times over. A game may
  turn down a right guess, when something must see the world as it stood then. The SDK does so for a tick with progress
  to save, for a recording and for a tool that watches every tick.
- **The bill decides.** It is what a tick costs times the ticks a wrong guess takes back. The client starts below a
  quarter of a tick's time and stops when it has been above half of it for half a second. It then waits ten seconds, and
  twice as long after each further stop, up to 160, so a machine at the edge does not go to and fro. As long again
  without trouble halves the wait, so one bad minute does not count for the evening. `Client::played_ahead` says
  what was chosen and by what numbers. Limits of 15% and 30% were tried, and on a busy Mac a yard of two cars, whose
  bill came to 4 to 7.5 ms, was not played ahead at all.
- **How the picture keeps time.** There is no playout buffer to wait out. The picture is a tick behind the newest input
  and follows it at up to a tenth over or under pace. Past 64 ticks with no word from the host it waits.
- **How a wrong guess looks** is the game's part. The SDK's answer is in
  [GAME-SDK](../GAME-SDK/DESIGN.md#matches-and-prediction).

Two other answers were turned down. Rewinding the host to what a shooter saw, as shooters with a server do, makes one
player right at another's cost, and needs a second rule for each kind of thing. Delaying the player's own input by a few
ticks, as fighting games do, is felt in every match to make rare guesses rarer.

<a id="11-the-predicted-controller"></a>

## The predicted controller

In a crowd too dear to play ahead, the crowd and the other players are drawn at the confirmed tick. Your own character
alone is drawn ahead of it.

The game supplies `PredictedController`: an owned snapshot of everything its character's rule reads, one step function,
and an exact comparison. The host's rule must call the same step function. The client keeps up to 64 ticks of input and
predicted states (`Settings::prediction_ticks`). At each confirmed tick it compares the two bit for bit, and if they differ it restores the confirmed
state and runs the later input again.

- **No tolerance.** The rules are exact, so any difference is real. A tolerance would hide drift.
- **Axes are stored as the wire rounds them** (`canonical_axes`). Predicting from the raw stick corrects every tick.
- **The snapshot must hold every changing value the step reads.** A missing one shows up as a correction with the cause
  `Rule`.
- **Prediction is dropped, not stretched.** Beyond 64 ticks, or during a repair, the confirmed character is drawn.
- **A crowd that pushes the character corrects it on every tick it pushes.** Keep movement a function of the character
  and its input where the game allows.

This is for a world like the 10,000 bodies of `examples/crowd-2d`, where one tick took 5.0 ms on the Mac and 5.6 ms in
Chrome (M3 Max, 13 November 2026). One wrong guess would cost it about 50 ms.

## A driven world

The engine's usual world runs on its own clock. A client must instead commit the ticks its session names and draw at the
playout position. `WorldDriver` and `DrivenWorld` (`thrum-core/src/sim/driven_world.rs`) are that seam, and the core
knows nothing of sessions. Only `examples/match-proof/src/windowed.rs` drives a match with it. The SDK joins the
renderer in its own way, in `game/play/hosted.rs`, and reads the same playout position.

## What a game supplies

The `World` trait: its tick, identity, one atomic `step`, a digest, an image and a restore. An `ActionWire` that turns
its actions into bytes, each at most 256. Optionally a predicted controller. A rule that meets a senseless action
changes nothing and still commits, because a step that fails on the host ends everyone's match. The game decides what
joining, going away and leaving mean, and whether play pauses. The session's ticks never pause.

## What was tried and failed

- **Starting the lead from the tick in the welcome.** It is long past after a large image. The lead starts from the
  newest set.
- **Letting the lead grow while the host stalled.** Its target ran past the staging window, so no frame could arrive to
  bring it back. It stops at the window and fills the slots that open.
- **Correcting a badly overtaken lead a little at a time.** After a long host hitch a client sent seconds of dead
  frames. It now starts again from the newest set.
- **Counting input against committed ticks.** One long host step then made honest clients look like flooders. Credit is
  earned from elapsed time.
- **Timing a blocked reliable lane without looking at acknowledgements.** A client that had caught up by datagram was
  closed for a send that no longer mattered.
- **Making a reloaded page wait for its old link to time out.** It was refused as full, or given another seat.
- **Leaving out the time a frame spent at the newest tick.** The next advance spent that time again and the picture
  jumped.

## Known limits

- **Sixteen players.** The masks in `wire.rs` and `session.rs` have sixteen bits, and the SDK has its own `SEAT_COUNT`
  (`thrum/src/player.rs`). With everybody steering, a host sends sixteen players a little over 3 megabits a second.
- **Every machine steps and holds the whole world,** so the slowest device a game supports sets the size of its crowd.
- **The match ends with its host.** There is no host migration or spectating.
- **A modified client can read the whole world,** another player's cards among it. It cannot change it: only the host
  admits input. Keeping a secret would take a host that sends each client what that client may know, which is another
  protocol: such a client cannot step the rules, so it would have to be sent state.
- **An image is at most 4 MiB by default** and is written in one pass on the host's tick, once for everybody who joins on
  that tick.
- **Every message has a 64-byte header,** close to half of an input datagram.

## Proving a change

`./dev cargo test -p thrum-network` covers the protocol with small integer worlds in virtual time.
`scripts/session_match.py` runs the 10,000-body crowd in `examples/match-proof`: `memory` in virtual time, `sockets`
across the Mac, Chrome and the iPhone simulator through a relay that loses packets, and `windowed` for how play looks.
Compare digests that each peer recorded itself, and use one process for each peer. Clients that share the host's world
agree about everything and prove nothing. `closure` proves that a game with no multiplayer links neither network crate.
