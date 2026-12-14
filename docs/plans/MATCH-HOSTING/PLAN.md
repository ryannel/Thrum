# MATCH-HOSTING plan

Friends play one match over the internet from an invite code: a small service starts a host for each match and
tells a friend's game where it is. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-8-what-the-first-outside-game-asked-for)

Read [Mechanisms](DESIGN.md#mechanisms), [Interfaces](DESIGN.md#interfaces) and
[the seam rulings](../ARCHITECTURE.md#seam-rulings-for-track-8) before WP1 or WP2.

## Local work and the hosted edge

The owner chose Google Cloud on 6 December. WP2 runs on this Mac. WP6 then exercises the operator’s HTTPS
proxy locally, and WP7 exercises the Google Cloud launcher against a local stand-in, without an account.
Both use the engine’s proof host. WP3 also runs locally, on an SDK game's own exports, after
`GAME-SDK:WP26` and `GAME-SDK:WP27`. It is built before WP4.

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

[Review](../../../.orchestrate/evidence/MATCH-HOSTING/WP2-review.md)

## WP6 A friend can resolve an invite through the operator’s HTTPS proxy on this Mac while another client is at its limit

[Target evidence](../../../.orchestrate/evidence/MATCH-HOSTING/WP6/verification.md)

## WP7 A match keeps its invite and its players through a service restart with a local stand-in for Google Cloud

[Review](../../../.orchestrate/evidence/MATCH-HOSTING/WP7-review.md)

## WP9 Launcher tests wait for their own match service on a busy Mac

[Service readiness](DESIGN.md#service-readiness-in-the-launcher-tests-wp9) covers the failing main check.
Run the release binary with the same parallelism as the main check. Keep delayed starts and fault injection
in the one-off proof. WP8 still owns the other waits, UDP port allocation and the move back to the merge tier.

## WP8 The match service's launcher and bounds tests run before every merge again, and pass on a busy Mac

[The design](DESIGN.md#the-launcher-and-bounds-tests-wait-for-the-service-not-for-the-clock-wp8) says what
changes. The wait is `wait` in `crates/thrum-matches/tests/fixture.rs`. Take the loaded runs with a workspace
build running beside them, as `GATE-TIME` WP35's replays did, and ask the lead to hold builders for the quiet
control.

## WP3 A game made with the SDK is hosted under the recipe: its exported host is started by the service and its exported website is joined by an invite link

`GAME-SDK:WP27`'s last item already puts one exported host in the package and joins it from the exported
website, and its check script in that module's evidence folder shows how the exports are made and driven.
WP3 adds what this module owes on top: two matches at once from one exported host, a reload, the stop, and
saves kept apart on Linux. Use any SDK game that names a service and a page and saves a value in a slot.
`GAME-SDK` owns the game, `thrum export`, `thrum serve` and the lobby: a fault found in them goes to that
module's log, and nothing of theirs is changed here. The package command, the recipe and
`docs/MATCH-HOSTING.md` are this module's, so a step the guide lacks is fixed in the guide.

WP3.1's players are the exports themselves. WP3.2 is about the host, so its players may be whatever build
of the same game lets the check read a saved value and the lobby's offer. The service is reached directly
over HTTP on loopback, as in WP2. The HTTPS proxy with a real game waits for parked WP4, because an
exported app cannot be made to trust a test certificate without changing this Mac's trust settings.

## WP4 Friends on different networks join the same match on one Google Cloud machine

## WP5 Friends play on a Google Cloud host in the selected region and keep playing through a match service restart
