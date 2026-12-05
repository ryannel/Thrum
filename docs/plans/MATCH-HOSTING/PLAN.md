# MATCH-HOSTING plan

Friends play one match over the internet from an invite code: a small service starts a host for each match and
tells a friend's game where it is. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-8-what-the-first-outside-game-asked-for)

Read [Mechanisms](DESIGN.md#mechanisms), [Interfaces](DESIGN.md#interfaces) and
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-track-8) before WP1 or WP2.

## Open for the user

- Assumption: the first hosted form is one rented Linux machine that runs the service and every match's host, in one region. Starting a host near the players through a provider such as Fly.io or Edgegap is WP5, planned once you choose a provider.
- Assumption: anyone who has the game can start a match. There are no accounts. The service is protected by limits you set: how many matches run at once, and how often one address may ask. They stop one address, not many: strangers at many addresses can still fill the machine's matches.
- Assumption: nothing is deployed, rented or registered by an agent. WP1 and WP2 run on this Mac, with a Linux container standing in for a rented machine, and WP4 is your step.
- Assumption: a friend joins by a link that carries the code, or by pasting the code. Typing a code into the game waits for the interface's text field.
- Assumption: on one machine a match ends with its host, and every match ends when the service that started it stops or crashes. Players are told the match was stopped, except when the whole container is killed, and a restarted service starts empty. Matches that carry on while the service restarts come with WP5.
- Assumption: a web build whose request is refused before the service reads its head, or whose preflight is refused, is told that the service could not be reached and to try again shortly. A readable busy answer displays the lobby's busy message. The Mac and simulator builds are told the service is busy.
- Assumption: behind your HTTPS proxy, the service keeps one player's pending requests from crowding out another's when the operator configures the proxy to enforce the service's per-client allowance across concurrent requests before forwarding each complete head. Tests stand in for the proxy until WP4, which tries it with the real one on the rented machine.
- Assumption: a game's seat count is the game's own line and is the same for every match of it. A player who hosts cannot ask for a smaller match.
- Assumption: a match the service starts begins with no saved run and keeps none after it ends, so two groups never see each other's saves. Friends who want to continue a saved run host it by hand. Continuing a hosted run in a later match would need accounts, and is not planned.
- Assumption: a game says its own website address, on the line where it names the match service. The invite link is that address with the code. The service is not told it.
- Assumption: Linux is proved on the architecture this Mac's containers run, arm64. A rented machine of another architecture runs the same conformance first, as the opening step of WP4.

## WP0 Match tests get a fresh run folder after an interrupted run

Only WP0 is released for build after design review. The owner's hold continues on WP1 through WP5.
Keep the fix and its regression test in `crates/thrum-matches/tests/`. In `fixture.rs`, have
`Folder::new` claim a directory with `create_dir`. On `AlreadyExists`, try the next counter value.
Surface other I/O errors and keep the existing recursive cleanup on drop.

Exercise the same allocation path under a private test parent with its first candidate already occupied.
This reproduces PID reuse without killing a process or touching another run's files.

## WP1 Two matches run at once on this Mac, each started by the match service, and a Mac program and a Chrome page join the right one by its invite code

The service is a new crate with a binary. The checks name it `thrum-matches` and its one integration test
target `it`; register both when they land. The stand-in host of WP1.1 to WP1.3 is a small program built with
the package, so those tests need no engine. It stands in for hosts that fail, hang and ignore a stop. It
proves nothing about a real host, which is WP1.5's.

WP1.5 uses the engine's proof host from `examples/match-proof`. As built, `socket-host` binds
`127.0.0.1:0`, waits for `run` in a control file, ends at a tick count, and writes an event row for every
tick to its standard output. Under [ruling 13](../ARCHITECTURE.md#seam-rulings-for-track-8) give it one more
way to be started that keeps [the launch contract](DESIGN.md#2-the-launch-contract) whole, and give its
Chrome page a way to take a code and the service's address from its own address. Leave `socket-host` and
what `scripts/session_sockets.py` reads from it as they are. The host's rows after its report reach the
service's log, which is where the record driver reads the digests. The page keeps its token in the tab's
`sessionStorage`, so the return is a reload of that tab, not a new one. `Host::roster` already says who is
connected and who is away. Keep the record driver in the working folder.

WP1.6 kills the service while the proof host is writing a row a tick. `socket-host`'s loop returns on the
first row it cannot write, and after `stop()` it sends the last state only by going round again, so a host
that reused it would exit with its player told nothing. The new way to be started drops a row it cannot
write and keeps serving its links until the stopped reason is sent
([the contract](DESIGN.md#2-the-launch-contract)). WP1.7's page reads no word from a busy service, by
[the design's rule](DESIGN.md#1-the-match-service): its row for that resolve says only that no answer could
be read.

WP1.4's test file is behind `thrum-transport`'s `native` feature, so add the package with that feature to
the main-tier list, as [the settings](../../../ORCHESTRATE.md) ask of a test behind a Cargo feature. For
tests that need two connecting addresses, this Mac has `127.0.0.1` and `::1` with no setup. For WP1.2's
proxy cases a local stand-in performs mechanism 5's admission rule and forwards from the trusted address.
Observe the service's admitted requests and the friend's answer while the stand-in still handles the excess.
WP4 repeats those cases using the operator's real HTTPS proxy.

## WP2 The match service and its hosts run in a Linux container from one recipe, and a Linux host steps the same crowd as the Mac and Chrome players joined to it

Run WP2.1 first: if the retained values do not hold on Linux, stop, write what differed in `SIM-2D`'s log
and end `BLOCKED`. Docker is installed on this Mac at `/usr/local/bin/docker`; start it if it is not
running, and take no lock for it. `scripts/sim2d_conformance.py` and `scripts/sim3d_conformance.py` hold the
vectors and how the Mac runs them. Their `run` and `walk` commands take only the three target names today:
add `linux-host` under [ruling 16](../ARCHITECTURE.md#seam-rulings-for-track-8), and change no retained
value, comparison or other target's path.

WP2.2 has no second route. If Chrome cannot reach a host inside the container, write the trace in the log
and end `BLOCKED`, as [risk 2](DESIGN.md#risks) says. A join to a host outside the container does not pass
the item. The package's layout is [the design's](DESIGN.md#6-the-recipe-the-operators-package-and-a-host-on-linux):
`GAME-SDK`'s export will write `host/`, so keep that folder's contract as written.

## WP3 A game made with the SDK is hosted under the recipe: its exported host is started by the service and its exported website is joined by an invite link

## WP4 Friends on other networks play one match on a rented machine, which the owner chose and paid for

## WP5 A host is started near its players, through the provider's own service
