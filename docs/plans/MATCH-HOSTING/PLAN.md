# MATCH-HOSTING plan

Friends play one match over the internet from an invite code: a small service starts a host for each match and
tells a friend's game where it is. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-8-what-the-first-outside-game-asked-for)

Read [Mechanisms](DESIGN.md#mechanisms), [Interfaces](DESIGN.md#interfaces) and
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-track-8) before WP1 or WP2.

## Local work and the hosted edge

The owner chose Google Cloud on 6 December. WP2 runs on this Mac. WP6 then exercises the operator’s HTTPS
proxy locally, and WP7 exercises the Google Cloud launcher against a local stand-in, without an account.
Both use the engine’s proof host. WP3 also runs locally. Write its items with dependencies on
`GAME-SDK:WP26` and `GAME-SDK:WP27` once those packages have items for the invite lobby and exports.
Place WP3 before WP4 in the build order.

**WP4 and WP5 are parked.** WP4 covers setting up and paying for the first public Google Cloud machine and
deploying the recipe. WP5 covers live Google Cloud integration, allocating regional match hosts and proving
their lifecycle on the platform. Each needs the owner to unpark it before any hosting setup, rental,
deployment or spending, including setup on a free tier.

## Open for the user

- Assumption: Google Cloud Compute Engine is the VM interface to model locally. For the regional launcher, the creator’s locality selects an operator-configured zone, with a default for an unknown locality.
- Assumption: anyone who has the game can start a match. There are no accounts. The service is protected by limits you set: how many matches run at once, and how often one address may ask. They stop one address, not many: strangers at many addresses can still fill the machine's matches.
- Assumption: a friend joins by a link that carries the code, or by pasting the code. Typing a code into the game waits for the interface's text field.
- Assumption: on one machine a match ends with its host, and every match ends when the service that started it stops or crashes. Players are told the match was stopped, except when the whole container is killed, and a restarted service starts empty. WP7 proves that a host managed independently of the service survives its restart on this Mac. Parked WP5 repeats that proof on Google Cloud.
- Assumption: a web build whose request is refused before the service reads its head, or whose preflight is refused, is told that the service could not be reached and to try again shortly. A readable busy answer displays the lobby's busy message. The Mac and simulator builds are told the service is busy.
- Assumption: behind your HTTPS proxy, the service keeps one player's pending requests from crowding out another's when the operator configures the proxy to enforce the service's per-client allowance across concurrent requests before forwarding each complete head. WP6 tries the guide’s proxy locally and parked WP4 repeats the proof on Google Cloud.
- Assumption: a game's seat count is the game's own line and is the same for every match of it. A player who hosts cannot ask for a smaller match.
- Assumption: a match the service starts begins with no saved run and keeps none after it ends, so two groups never see each other's saves. Friends who want to continue a saved run host it by hand. Continuing a hosted run in a later match would need accounts, and is not planned.
- Assumption: a game says its own website address, on the line where it names the match service. The invite link is that address with the code. The service is not told it.
- Assumption: Linux is proved on the architecture this Mac's containers run, arm64. Parked WP4 runs the same conformance first on the Google Cloud machine’s architecture.

## WP0 Match tests get a fresh run folder after an interrupted run

[Fixture verification](../../../.orchestrate/evidence/MATCH-HOSTING/WP0/verification.md)

## WP1 Two matches run at once on this Mac, each started by the match service, and a Mac program and a Chrome page join the right one by its invite code

[Review](../../../.orchestrate/evidence/MATCH-HOSTING/WP1-review.md)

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

## WP6 A friend can resolve an invite through the operator’s HTTPS proxy on this Mac while another client is at its limit

WP2 supplies the guide’s admission rules and the Linux recipe. WP6 supplies a runnable configuration for
a real HTTPS proxy that follows those rules, with a test certificate trusted by the local clients. Read
the headers at the HTTPS client to establish which busy response the configured game origin can read.
WP1’s proxy test double and service tests supply the comparison. Keep the public-network run in WP4.

## WP7 A match keeps its invite and its players through a service restart with a local stand-in for Google Cloud

The current launcher owns a child in `crates/thrum-matches/src/launcher.rs`. The independent process that
keeps the host alive and the Google Cloud adapter meet at the boundary in
[mechanism 7](DESIGN.md#7-the-google-cloud-launcher-on-this-mac). The stand-in owns the simulated instances
and runs the proof host. Give the adapter only loopback endpoints and fixture identifiers. At a limit of
one, recover the service with an insert pending, with an occupied host still playing, and with an issued
invite whose host exited during downtime. Keep instance release under the stand-in’s control so a create
can observe when the place becomes reusable.

## WP3 A game made with the SDK is hosted under the recipe: its exported host is started by the service and its exported website is joined by an invite link

## WP4 Friends on different networks join the same match on one Google Cloud machine

## WP5 Friends play on a Google Cloud host in the selected region and keep playing through a match service restart
