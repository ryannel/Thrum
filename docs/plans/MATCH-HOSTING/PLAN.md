# MATCH-HOSTING plan

Friends play one match over the internet from an invite code: a small service starts a host for each match and
tells a friend's game where it is. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-8-what-the-first-outside-game-asked-for)

Read [Mechanisms](DESIGN.md#mechanisms), [Interfaces](DESIGN.md#interfaces) and
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-track-8) before either work package.

## Open for the user

- Assumption: the first hosted form is one rented Linux machine that runs the service and every match's host, in one region. Starting a host near the players through a provider such as Fly.io or Edgegap is WP5, planned once you choose a provider.
- Assumption: anyone who has the game can start a match. There are no accounts. The service is protected by limits you set: how many matches run at once, and how often one address may ask.
- Assumption: nothing is deployed, rented or registered by an agent. WP1 and WP2 run on this Mac, with a Linux container standing in for a rented machine, and WP4 is your step.
- Assumption: a friend joins by a link that carries the code, or by pasting the code. Typing a code into the game waits for the interface's text field.
- Assumption: a match still ends when its host does, and the service forgets its matches if it is restarted. Matches that are running carry on.

## WP1 Two matches run at once on this Mac, each started by the match service, and a Mac program and a Chrome page join the right one by its invite code

The service is a new crate with a binary. The checks name it `thrum-matches` and its one integration test
target `it`; register both when they land. The stand-in host of WP1.1 to WP1.3 is a small program built with
the package that prints the report line and waits, so those tests need no engine. WP1.5 uses the engine's
proof host from `examples/match-proof`, which already prints its ticket and rule-set identity as
[the launch contract](DESIGN.md#2-the-launch-contract) says; give it the empty-time ending under
[the seam ruling](../ARCHITECTURE.md#seam-rulings-for-track-8). `scripts/test_session_match.py` shows how the
Mac and Chrome proof clients are started with a ticket. Keep the record driver in the working folder.

## WP2 The match service and its hosts run in a Linux container from one recipe, and a Linux host steps the same crowd as the Mac and Chrome players joined to it

Run WP2.1 first: if the profile's retained values do not hold on Linux, stop, write what differed in
`SIM-2D`'s log and end `BLOCKED`. Docker is installed on this Mac at `/usr/local/bin/docker`; start it if it
is not running, and take no lock for it. `scripts/sim2d_conformance.py` and `scripts/sim3d_conformance.py`
hold the vectors and how the Mac runs them. If Chrome cannot reach a host inside the container,
[risk 2](DESIGN.md#risks) says what to prove instead and what to write down.

## WP3 A game made with the SDK is hosted under the recipe: its exported host is started by the service and its exported website is joined by an invite link

## WP4 Friends on other networks play one match on a rented machine, which the owner chose and paid for

## WP5 A host is started near its players, through the provider's own service
