# Put rules in a match

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

This page is for a match built on `thrum-network` itself: an engine example, a proof program, or work on the SDK's own
multiplayer. A match has one host, which owns the world. Each client starts from an image of that world and then runs the
same rules on the input the host let into each tick. [The design](plans/SESSION/DESIGN.md) explains joining, returning, the
clocks and repair, and lists what must hold. `examples/match-proof` is a whole match to copy from.

## Supply a world

Implement `World` (`crates/thrum-network/src/session.rs`) for your running rules.

- **`identity`** is a hash of everything that decides how the rules behave: their sources and constants, the crates under
  them, the compiler, the action bytes, and any setting read from outside the world. Make it at build time, as
  `examples/match-proof/build.rs` does. The host refuses a client with another one.
- **`step`** takes a frame for each of the sixteen slots, and who joined, went away, came back or left on this tick. It
  must commit for every input. Ignore an action that makes no sense: a step that fails on the host ends everyone's
  match.
- **`digest`, `image` and `restore`** read and write the whole authority state. Restore into a fresh world, check it, and
  replace the old one only when everything is right.

The rules must give the same bytes on every target ([how to write and prove them](SIM2D-RULES.md)). Keep which entity
belongs to which slot in the world, so that a newcomer's image carries it.

Implement `ActionWire` (`input_batch.rs`) to turn your actions into bytes: a fixed id and layout for each, at most 256
bytes, with the id, the length and the values checked on reading. A frame holds at most eight actions.

## Run the host and the clients

Everything takes the time as an argument, in microseconds on that machine's own steady clock.

1. **Host.** Make a `session::Host` with a seeded world, your action wire, `Settings::at` your tick's length in
   microseconds, a new match id that is not zero, a seed and the time. `local: true` gives slot 0 to a player on this
   machine, whose frames you give to `stage_local`. `with_player_limit` allows fewer than sixteen.
2. **Links.** Start a [transport host](TRANSPORT.md#start-a-host-and-hand-out-a-ticket), share its ticket, and pass each
   link it accepts to `Host::connect`.
3. **Client.** Connect with the ticket, and give the link and an unseeded world to `Client::adaptive`, or to
   `Client::with_controller` if the player's character should answer at once.
4. **Loop.** Call `Host::start` when play should begin. Then call `advance` often on both sides, lobby included.

```rust
host.advance(now_us, u64::MAX);

client.advance(now_us, sample_controls)?;      // the callback is given the tick it writes for
while let Some(result) = client.result() {}    // drain it even if you ignore it, or input stops
```

There are two ways to send an action. One returned with the controls belongs to its tick, like a jump, and is lost if it
arrives late. `Client::command` is for a choice that must count once, like an upgrade, and takes effect at the next tick
with room. If the link breaks first, its result is `Uncertain`: look at the new world before asking again.

To leave, call `Client::leave`, at any stage of joining or playing. The link closes at once with a code that frees the seat.
To return after a lost link, open a new one and pass the old `Client::token` to `Client::with_token`. To end the match, call
`Host::stop` and keep advancing until the links are gone, and every player reaches the last tick. A host that is dropped
instead closes each link as `Close::Ended`: its players are told, and miss at most the ticks still on their way.

`Client::state` says what to show while joining, falling behind or being refused. `take_stall`, `take_skip` and
`Host::stream` explain a picture that holds or jumps.

## Draw it

Draw the world at `Client::playout(now)`, which lies between the last two ticks it has stepped. Draw the player's own
character at `Client::controller(now)`.

For everything a player does to answer at once, let the client play the whole world ahead. A `World` that also says what
a tick costs (`step_cost`) and can take its last ticks back (`take_back`) is then stepped on guesses, and mended when a
set says otherwise. `Client::played_ahead` tells you whether it is and why. In a world too dear for that, or one that
does not say, only the predicted character is ahead.

The predicted character needs a `PredictedController`: an owned snapshot of everything its rule reads, an exact comparison,
and a step that the host's rule calls too. One changing value left out of the snapshot shows up as constant small
corrections. `Client::advance_with_prediction_events` reports each one, so that you can smooth it.

To put a match behind an ordinary `FrameHost`, implement `thrum_core::sim::WorldDriver` and wrap it in a `DrivenWorld`, as
`examples/match-proof/src/windowed.rs` does:

- In `advance(now, cap)`, call `Client::advance_with_step_budget`, or `Host::advance` up to the current tick plus the cap.
  Return the ticks really stepped, and a clock sample made from the playout position. A restored image starts a new world
  epoch and is not a step.
- After each picture reaches the screen, call `client.playout` once with that picture's display time, from
  `FrameHost::last_submitted_clock()`. Without it the picture jumps when a stall ends.

## Test it

`thrum_transport::memory::Memory` links a client and a host in virtual time, with loss and delay. The crate's own tests are
the pattern: `./dev cargo test -p thrum-network`. For a match on real sockets, run
`python3 scripts/session_match.py sockets steady`, which plays one Mac host with two Mac clients, a Chrome page and an
iPhone simulator for ten minutes through a lossy relay.

`python3 scripts/session_match.py memory game --program <file>` checks a program of your own in the same way: it is started
as `memory PROFILE TICKS` and prints its worlds' digests as JSON. `sockets game` does it over sockets. What the program must
print, and the arguments it is given, are in that script and in `examples/match-proof/src/sockets/`.
