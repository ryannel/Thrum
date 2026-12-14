# MATCH-HOSTING: friends play one match over the internet from an invite code

2 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-8-what-the-first-outside-game-asked-for) · [glossary](../GLOSSARY.md) ·
[the vision and scope document](../VISION.md). C11, C12 and C13 in [CONTRACTS](../../design/CONTRACTS.md) govern
what a host admits, and [TRANSPORT](../TRANSPORT/DESIGN.md#3-the-hosts-identity-and-the-join-ticket) owns the
join ticket this module hands out.

## The request

The first game built on Thrum from outside the repository, the swarm-survival game, sent back nine requirements
on 2 December 2026, in its `ENGINE-FEEDBACK.md` at its commit `78d7bf6`, which
[the SDK's design](../GAME-SDK/DESIGN.md#what-the-first-outside-game-asked-for) carries whole. This module
answers the sixth, with the part of the fourth that needs a service:

R6 calls for a packaged headless host, a lobby that gives friends an invite code, a host started near the
players, Chrome certificate handling and a static web export. The owner selected Google Cloud on 6 December.

> **R4.** … join by invite code and rejoin after a drop. The owner wants the game hosted so friends can play
> over the internet (2 Dec: "let's get this hosted").

The owner, 2 December 2026, as the game's session relayed it: "when we miss something we'd expect a mature trend
leading game engine to provide then we give that as a requirement to thrum to support. We're going to build out
and harden thrum through this work. It's a dog fooding exercise."

**Why a module.** `TRANSPORT` moves bytes and made the join ticket. `SESSION` runs a match and hosts one with no
window. `GAME-SDK` gives a game its lobby scene, `thrum serve` and `thrum export`. None of them owns a program
that outlives a match: one that takes a request for a match, starts a host for it, and tells a friend's game
where that host is. `TRANSPORT`'s plan says so: "A short code a player could type needs a directory service,
which is not built." That program, how it is run on a rented machine, and the proof that a host on Linux steps
what its players step, are this module.

**When it is built.** The owner’s 6 December decision releases local work up to the hosted edge.
Use this Mac, its Linux containers or VMs, and a local stand-in for Google Cloud. WP4 (the first public
machine) and WP5 (regional hosts allocated on Google Cloud) are parked until the owner un-parks each.
V1 work packages retain priority for builders.

## Purpose and scope

A player presses *Host* and gets a short **invite code**. A friend opens a link that carries it, or pastes it,
and is in the same match, whether they play in Chrome, on a Mac or on the iPhone simulator. Nobody types an
address, opens a port or installs a certificate.

**Consumers.** `GAME-SDK`: its standard lobby asks the match service for a match and for a code's ticket
([its entry](../GAME-SDK/DESIGN.md#hosted-play-and-invite-codes)), and `thrum export --server` writes a game's
host in the form the service starts. A person who runs the service for their game: the operator.

**What exists.** A host with no window (`SESSION`), which makes a key and a certificate when it starts and
prints a ticket: its address and the certificate's SHA-256. Clients on the three targets that connect only to
the host a ticket's hash names, in Chrome through `serverCertificateHashes` (`TRANSPORT`). A slot that stays a
returning player's for the match's grace period (`SESSION`). WP1 delivered the match service, local child launcher and
invite codes. WP2 covers the Linux package.

**Commissioned.** On one machine the service uses mechanisms 1 through 6: the match service, the launch contract, the invite code, the
re-addressed ticket, the limits, and the recipe with the operator's package, with a host proved on Linux. Mechanism 7 extends the launcher to a local stand-in for Google Cloud.

**Not built.** Matching strangers by skill or by region: a code names one match and that is all. Accounts,
friends lists, presence and chat. A relay for players who cannot reach a host directly: a host has a public
address. Host migration: a match still ends with its host
([the SDK's entry](../GAME-SDK/DESIGN.md#smaller-entries)). Anti-cheat. Persistence of a game across host exits. The single-machine launcher keeps nothing
on disk and its matches end with the service. A saved run carried from one hosted match to a later one: a host the
service starts [begins with no save and leaves none](#2-the-launch-contract), and friends who continue a
run host it by hand, as [the SDK's lobby](../GAME-SDK/DESIGN.md#11-multiplayer-an-opt-in-over-input-only-networking)
already lets them. A choice of seats for one match: a game's seats are its own line, built
into its host. Voice. A dashboard. Typing a code into the game, which waits for
the interface's text field ([the SDK's entry](../GAME-SDK/DESIGN.md#text-fields-lists-and-more-controls)).

**Limits carried from the vision and scope document.** Spending, publishing and deploying are the owner's
(the settings' `Human decides`). Local work needs no Google Cloud account, credentials or resources.
Creating a project, enabling services, registering a name, renting or deploying on any hosting platform,
and any spending belong to parked WP4 and WP5.
No GPL or share-alike code or data comes in. The simulator proves function, never speed.

## What a player and an operator must be able to do

Each behaviour has its range, and the wrong substitute that would look right.

| Behaviour | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **H1 A match for the asking.** A request starts a host and returns an invite code and a ticket | Several matches at once on one machine, each with its own host, port and certificate; a request while the machine is full | One long-lived host that every code points at. Rejected by two matches whose players never meet and whose digests differ |
| **H2 Join by code.** A code gives its match's ticket, and only that match's | Codes for live, ended and never-issued matches; a code in another letter case or with a mistyped look-alike character; a game built from other rules | A code that is the ticket shortened by an encoding, which still carries an address. Rejected because a code must work after the service moves a host's address behind another. A code checked only by lookup in a list a client could enumerate. Rejected by the limit on wrong guesses |
| **H3 The right host or none.** A player who joins by code is connected to the host that code's match started, checked by its certificate's hash | A host reached at another address than the one it bound; a second host on the same machine; a stranger's host answering on the port | Trust in the address alone. Rejected by a ticket whose hash is another host's, which every client must refuse |
| **H4 Back after a drop.** A player whose link drops, or whose page reloads, returns to their seat within the match's grace period | A drop of a few seconds; a reload of the page's tab in Chrome; a drop by the only player connected, with an empty time shorter than the grace; the same code used again while the match lives | A new seat for the returning player. Rejected by the seat's number before and after, and by the client's own row that says the token it kept was used and matched. A host that counts itself empty while a seat is still kept for someone away. Rejected by the lone player's return. Rejoining is `SESSION`'s token, which this module must not get in the way of: resolving a live code again always gives the same ticket |
| **H5 The single-machine launcher cleans up.** A host that ends frees its code and its port, a host nobody is in ends, and no host outlives its service | A match that ends; a host that crashes; a host nobody ever joins; the service stopped with matches running; the service killed with a match occupied; a service started again while an old host still holds a port | Ports and processes that pile up until the machine is full. Rejected by counting processes and ports after each case. A new service that counts from zero beside hosts an old one left. Rejected by the port it finds held. A host that falls over on the first line it cannot write once its service has died, so its players see a lost link and no reason. Rejected by what a connected player is told after the service is killed |
| **H6 A stranger cannot spend the machine.** Whatever is asked of the service, it runs no more than its configured matches and answers no more than its configured rate | Requests to start matches without end, two at once for the last place included; guesses at codes; a request body of any size; a slow request, and as many slow requests at once as one client can open, directly or through the operator's proxy; a request that names another address as its own; a page from another origin that asks while the service is busy | No bound, or a bound on one of them. Rejected by a named refusal at each bound, and by a reviewer's account of what each bound covers. A count kept against an address the asker chose. Rejected by the header ignored from any connection but the operator's proxy. A count of unfinished requests kept against the proxy alone, behind which one client fills the service. Rejected by a second client's ticket while the first client's allowance is in use and its excess requests are still at the proxy |
| **H7 The same game on Linux.** A host built for Linux steps the world its Mac, Chrome and simulator players step | The rules profile's conformance vectors; every fold and checkpoint `SIM-2D` retains, the reference crowd of 10,000 over its 36,000 ticks among them; `SIM-3D`'s vectors and walk; a match of a Linux host with a Mac and a Chrome player | Digests compared between a client and the host it joined, on one architecture. Rejected by the retained Mac values, which the Linux run must give |
| **H8 One recipe.** An operator brings the service and its hosts up on a Linux machine from one file, and reads how in one guide | The recipe run in a container on this Mac, standing in for a rented machine, from [the operator's package](#6-the-recipe-the-operators-package-and-a-host-on-linux) copied to a folder outside the engine's checkout | A recipe that builds from the engine's checkout, or a guide that names commands from it. Rejected by running the recipe from a folder that holds only the package: this module's part, and a host in the place a game's exported host takes |

## Mechanisms

### 1. The match service

One small program, **the match service**, started by the operator and reached over HTTPS. It answers three
requests, each a JSON body and a JSON answer:

| Request | Takes | Gives |
|---|---|---|
| **Create** | The game's rule-set identity, and nothing else | An invite code and the match's ticket, once its host has reported one. Or one of four refusals: full, too many requests, the host did not start, or the host is another build of the game |
| **Resolve** | An invite code, and the asker's rule-set identity | The match's ticket. Or one of three refusals: no such match, with nothing that tells an ended code from one never issued; a match of another build of the game; or too many requests, which a right code gets too while its address is over the limit on wrong ones |
| **Health** | Nothing | How many matches are in use and how many may be |

Any request can also be refused for its form or for the service's load, each with its own reason: too large,
too slow to arrive, not understood, and busy ([mechanism 5](#5-what-a-stranger-can-ask)). Every refusal is a
JSON answer that names its reason by one fixed word, which the operator's guide lists, so a lobby chooses its
words from the reason and never from a status number.

**The service knows nothing of seats.** How many seats a match has is the game's own line,
`Multiplayer::players`, built into its host program, and the host is the one that admits a player or refuses
one as full ([the SDK's seats](../GAME-SDK/DESIGN.md#hosted-play-and-invite-codes)). So a create carries no
seat count, the service gives a host none, and "full" from the service means only that the machine has no
place for another match. A lobby learns a match is full from the host it tried to join, as it does with no
service.

With the single-machine launcher the service holds its matches in memory: for each, the code, the ticket, the rule-set identity the creator
gave, the host's process and port, and when it started. It keeps nothing on disk, and holds no player's name,
address or token. It never touches a match's traffic: players talk to the host directly, so a slow or busy
service slows only starting and finding matches. A service that stops takes its matches with it, and tells
their players so ([mechanism 2](#when-the-service-stops-and-when-it-dies)).

It is a crate of its own with a binary, registered in `.config/architecture.toml` when WP1 lands, and it links
no renderer, no window and no part of a game. Its HTTP stack is the builder's choice among what the workspace
already holds; a new outside dependency is registered at an exact version with its reason.

**The service speaks HTTP and leaves TLS to what stands in front of it**: the operator’s HTTPS proxy locally or on Google Cloud. It needs no certificate of its own. A browser page reaches it from another origin, so it
answers the browser's cross-origin preflight for the origins the operator configures, and for no others.

**What a page from another origin can read.** A browser lets a page read an answer only when the answer
carries permission for the page's origin, and it sends a preflight of its own before a JSON request. The
service gives that permission on every answer it makes to a configured origin once it has read the request's
head: the ticket, and each refusal with its word. It cannot give it on a refusal made before the head is read,
since it has not yet read which origin asks. Those are busy at the total, busy at one client's limit when the
service is reached directly, and too slow to arrive when the head itself never came. And a preflight that is
refused, for whatever reason, fails the page's request before it is sent. So a page never reads the word of
such a refusal: the browser shows it a failed request, with **no readable answer**. This is the agreed
outcome, and no bound is loosened for it. A game's lobby has one line for a request with no readable answer,
on every target, which tells the player to try again shortly
([the SDK's lobby](../GAME-SDK/DESIGN.md#hosted-play-and-invite-codes)). A game on the Mac or the simulator,
which asks under no browser's rule, reads every refusal's word, busy included.

### 2. The launch contract

How the service starts a host, and what a host owes it. It is one contract with two keepers: `GAME-SDK`'s
`thrum serve`, which `thrum export --server` exports, and the engine's own proof host, which keeps it for this
module's proofs. A stand-in program is used only where a proof needs a host that fails.

**What the service gives.** It starts a host as a child process through a **launcher**. The one built here
runs the host's command on the service's own machine: a program and any fixed arguments, which the operator
configures. The [Google Cloud launcher](#7-the-google-cloud-launcher-on-this-mac) plugs in here. Both launchers use the same public requests and host contract. The launcher sets
three values in the host's environment, and their presence is what tells a host it was started under the
contract:

| Name | What it is |
|---|---|
| `THRUM_HOST_BIND` | The address and UDP port the host must bind, such as `0.0.0.0:47012`. The port is one of the configured range and is the port players reach, so the ticket the service hands out names a socket the host really holds. The address is the operator's setting: loopback beside the service on one machine, every address inside the recipe's container |
| `THRUM_HOST_EMPTY_SECONDS` | How long the host may stand empty before it ends itself |
| `THRUM_HOST_LONGEST_SECONDS` | How long the match may run at all before the host ends it |

It also holds the host's standard input open and writes nothing to it, and reads the host's standard output
and standard error to their end.

**What a host owes.**

- **It binds what it was given, or fails.** A host that cannot bind `THRUM_HOST_BIND` exits with an error and
  reports nothing. It never picks another port.
- **It reports once it can be joined**, as the first line of its standard output: one line of JSON with its
  ticket as text and its rule-set identity. This is the `host` event `SESSION`'s proof host already writes
  ([the session guide](../../SESSION.md)). The service waits a configured time for it, and a host that has not
  reported by then is stopped and the create is refused.
- **It starts its match by itself.** Nothing else is sent to a host to set it going: no control file and no
  second message. A host with a lobby stands in it, on the match's clock.
- **It may write whatever it likes afterwards.** The service reads both streams for the host's whole life, so a
  host that logs every tick is never held up by a full pipe. The report line is used and never logged, since a
  ticket lets its holder join. Each later line goes to the service's own log under the host's port, or
  nowhere when the operator turns host logs off.
- **It never stops for its output.** What a host writes is a log, and no match depends on it. When nothing
  reads it any longer, because the service that started the host has died, a line the host cannot write is
  dropped. A failed write ends no host and cuts short nothing the host is doing, least of all the stop
  below, which the same death has just asked of it.
- **It ends itself** when its match ends, when it has stood empty for the time it was given, and when the
  match has run for the longest time. **Empty means no seat is held**: no player is connected, and no seat is
  still kept for a player who is away inside the match's grace period. The empty time is counted from the
  report, for a host nobody has joined, and after that from the tick the last held seat was given up. So the
  last player's drop never ends a match inside their grace: with a grace of thirty seconds and an empty time
  of ten, a host whose players have all dropped stands for forty, and a host nobody ever joins stands for ten.
  **The longest time is the host's own deadline**, kept with its input still open and whoever is seated:
  players may be in the match, so the host ends it with `SESSION`'s stopped reason, as a stop does, and
  exits within five seconds.
- **It starts from nothing and leaves nothing.** Every host of a game is the same program, started from
  the same folder, and a port is given again once its host has exited. So a host started under the
  contract reads no file a host before it wrote, and writes none a later host reads: whatever its match
  saves it holds in its own process, and that ends with it. Two matches of one game never share a save,
  whether they run together or one takes the port the other held. The engine's proof host saves nothing.
  How a game's host keeps this is [the SDK's](../GAME-SDK/DESIGN.md#hosted-play-and-invite-codes).
- **It stops when its standard input closes.** That is the one stop. The host ends its match with
  `SESSION`'s stopped reason and goes on serving its links until each connected player has been sent it,
  so every player is told the match was stopped, and exits within five seconds. It does all of that
  whether or not anything still reads its output.

**What the service does with it.**

- **It checks the identity** the host reports against the one the creator gave, stops the host and refuses
  the create on a difference, so a host from an older export is found when a match is asked for and not when
  a friend fails to join.
- **It notices a child's exit at once** and frees its code and its port.
- **It stops a host that outlives the longest time**, in case the host does not: it closes the host's input,
  and kills a host still there when the stop wait has passed.

#### When the service stops, and when it dies

On the one-machine form built here, **a host does not outlive its service**, however the service ends. One
rule covers both ways, because closing a pipe is what the operating system does for a process that dies.

| The service | What happens | What players and codes see |
|---|---|---|
| Is told to stop | It refuses new creates, closes every host's input, waits the stop wait, kills any host still there, and exits. The stop wait is longer than the five seconds a host is allowed and shorter than the ten a container is given to stop | Every match ends with the stopped reason. No host and no bound port of the range is left |
| Is killed, or crashes, on a bare machine | The operating system closes each host's input, and the far end of its output with it. Each host drops what it can no longer write and stops itself as above | The same: every match ends with the stopped reason, within five seconds |
| Is killed, or crashes, in the recipe's container | The container ends with its main process and takes every host at once, with no time to say why | Every match ends. Players' links close with no reason given, as when a host crashes |
| Starts, after either | It holds no match and no code. A port of its range that another process still holds, such as a host in its last seconds or one that hung, is never given out and counts as a match in use until it is free | An old code finds no match, which is true: that match ended. Nobody returns to a seat in it |

A host that hangs and ignores the stop is killed by a living service. If its service was killed too, the
container ends it with everything else. On a bare machine it stays until the operator ends it, and its port
keeps it counted. With the Google Cloud launcher, an independent supervisor holds the host’s input during a service restart. WP7 proves that lifecycle on this Mac.

### 3. The invite code

**An invite code is eight characters from thirty-two**: the digits and capital letters, without `0`, `O`, `1`
and `I`, which read alike. That is forty bits. It is drawn from the operating system's random source, is
unique among the matches running, and means nothing: it holds no address and no part of a ticket, so the
service can move where a host is reached and a code stays good. A code lives exactly as long as its match.

- **A code is read forgivingly and compared exactly.** Lower case is raised, spaces and hyphens are dropped,
  and `0`, `O`, `1` and `I`, typed for the characters they resemble, are refused with the refusal for no such
  match. Nothing is corrected by guessing.
- **A link carries a code.** A game's website address with the code as its fragment opens the Chrome build in
  that match, a launch argument does the same on the Mac, and a paste does on both, through
  [GAME-UI's text drop](../GAME-UI/DESIGN.md#9-text-drops-and-the-clipboard), which is how a ticket arrives
  today. The service has no part in a link: the game's lobby makes it and reads it. **The website's
  address is the game's to say**, on its own line beside the service's address
  ([the SDK's `page`](../GAME-SDK/DESIGN.md#hosted-play-and-invite-codes)), because the website and the
  service are served from different places and neither address gives the other. The service is told
  nothing of it, and answers that page's origin only as one of the origins the operator configures.
- **Forty bits is enough because guesses are counted** ([mechanism 5](#5-what-a-stranger-can-ask)). At the
  default of ten wrong codes a minute, one address makes 14,400 guesses a day among about 1.1 × 10¹² codes.
  With a hundred matches running, its chance of finding any of them in that day is about one in 760,000.

### 4. A ticket for the address players reach

A host binds an address inside its machine or its container and makes its ticket from it. Players reach it at
another: the machine's public address, or a port the container publishes. So the service **re-addresses** the
ticket: it keeps the certificate's hash the host reported and writes the public address, which the operator
configures, and the port it gave the host to bind. The hash is what a client trusts ([TRANSPORT](../TRANSPORT/DESIGN.md#3-the-hosts-identity-and-the-join-ticket)),
so a ticket with a new address and the same hash names the same host and no other.

- **This is the whole of certificate handling.** A host's certificate is made in memory when it starts, lives
  thirteen days at most and is pinned by its hash on every target, Chrome included. A host for one match lives
  minutes or hours, so no certificate from an authority is issued, renewed or stored for a host, and no host
  has a name in the DNS. Only the match service is reached by name, behind whatever serves HTTPS for it.
- **Re-addressing is an addition to `thrum-transport`**: from a ticket and an address, the ticket with that
  address and the same hash, in the exact text form a host prints. It is built here under
  [the seam ruling](../ARCHITECTURE.md#seam-rulings-for-track-8) and is `TRANSPORT`'s afterwards. Nothing else
  of a ticket changes, and no client learns a new rule.

### 5. What a stranger can ask

The service is on the internet and anyone who has the game can reach it. There are no accounts in this
release, so it is bounded by what it will do, not by who asks. Each bound is configured by the operator, has a
default, and refuses with its own reason:

| Bound | What it covers |
|---|---|
| Matches in use at once | Processes, memory and ports. The count is every host this service started that has not exited, one that has not yet reported included, and every port of the range that another process holds. A create beyond it is refused as full, and two creates that arrive together for the last place get one match and one refusal |
| Creates from one address in a minute | One client asking for match after match |
| Wrong codes from one address in a minute, ten by default | Guessing at codes. Past it, every resolve from that address is refused as too many requests for the rest of the minute, a right code included |
| The size of a request, and how long one may take to arrive | A body or a slow sender holding one connection |
| Requests unfinished at once, in all and from one client's address | Many slow senders together. A connection carries one request: the service answers it and closes it, so a connection that waits is always a request unfinished. Past the total, a new request is refused as busy at once, before any of it is read, so what is pending never grows past the total. The per-client limit is smaller than the total. Direct admission checks the connection address before reading. In proxy mode the proxy enforces the same allowance before forwarding, as below. Each refuses excess requests as busy |
| How long a host may stand empty, and how long any match may run | A match nobody joins, and one nobody ends. Both are given to the host, which keeps them ([mechanism 2](#2-the-launch-contract)) |

**Whose address is counted** is one rule, set by how the operator says the service is reached:

- **Direct**, the default. The address is the connection's. An address header is ignored whatever it says.
- **Behind a proxy.** The operator names the proxy's addresses, as addresses or ranges, and the header the
  proxy writes. The header is read only on a connection from one of those addresses, and the address taken is
  the last one in it: the one the proxy wrote, whatever the client put before it. A connection from any other
  address is counted by its own address, header or no header. A header named with no proxy address is refused
  when the service starts, with the reason.
- **Unfinished requests behind a proxy.** The operator configures the HTTPS proxy to write the client address
  itself, collect the whole request head and enforce a deadline for receiving it. Before opening an upstream
  connection, the proxy reserves one place against the original connection address. The allowance equals
  the service's unfinished-request limit per client and is shared across the proxy's workers, connections
  and streams for this service. Each forwarded request holds its place until its upstream request finishes.
  Concurrent admissions for that address share one count. At the limit the proxy answers HTTP 503 with
  `{"reason":"busy"}` locally. For a request from a configured origin it gives the same read permission as
  the service. A refused preflight still appears to the page as a failed request.
- **The service checks the total on every connection**, including one from the proxy, before reading.
  Once it reads a trusted forwarded head it also checks the per-client count using the address the proxy
  wrote. The proxy reservation covers the interval before the service can read that address. With room
  in the total, a friend's resolve can therefore use a free slot even while the proxy handles another
  client's excess requests. When admitted requests from several clients fill the total, the service
  immediately refuses a new connection as busy, including one forwarded for a client with room in its
  allowance. This early refusal carries no origin permission. The proxy passes service responses through
  with their existing origin permissions. WP6 checks the client-facing HTTPS headers for the configured
  game origin on both the proxy's own busy response and the service's early busy response.

So no client chooses the address it is counted against in either form. What stays uncovered is said plainly:
strangers at many addresses, each inside every limit, can still fill the machine's matches. Accounts are the
answer to that, and are not planned.

A host's own bounds on what a peer may send are `TRANSPORT`'s and `SESSION`'s, as built. What the service
writes to its log names codes only by their first two characters.

### 6. The recipe, the operator's package and a host on Linux

**One recipe brings the service up on a Linux machine**: a container image that holds the service and a
game's host program and nothing they were built with, and one file that runs it with the UDP port range
published port for port and the service's configuration given as environment. Hosts run as processes inside
that container, through mechanism 2's launcher, bound to every address there. The service is the container's
main process and runs as a user that is not root.

**The operator's package is the one folder the recipe runs from**, and everything an operator is given. It
has two parts, built for one Linux architecture, which the package names:

| Part | From | Holds |
|---|---|---|
| The service's part | This module, made by one command in the engine's checkout until the engine is published, which is the owner's step | The match service built for Linux, the file that makes the image, the one file that runs it, and a sample of the configuration |
| The folder `host/` | The game: it is what `thrum export --server` writes | The game's host program at `host/host`, and beside it whatever the host reads. No path in it leaves the folder |

The image is made from the package alone: nothing is compiled as it is made, and nothing outside the folder
is read. The recipe's default host command is `host/host` with no arguments, so an exported host needs no
setting. WP2 proves the package with the engine's proof host for Linux in `host/`, from a copy outside the
checkout. WP3 puts a real export there.

**A host on Linux is a fourth place the rules run.** The rules profile promises one result from one input on
the Mac, in Chrome and on the simulator, by its exactly rounded operations
([SIM-2D](../SIM-2D/DESIGN.md)). Nothing has run it on Linux. Before any match is hosted there, `SIM-2D`'s and
`SIM-3D`'s conformance runs pass in the Linux container against the Mac's retained values, unchanged:

- **What is compared is what is retained.** For the crowd and the mixed trace at each of the three sizes, the
  fold of the whole timeline and every retained checkpoint. For the reference crowd of 10,000 that is one
  fold over its 36,000 ticks and 300 checkpoints, one every 120 ticks. No digest of each of those ticks was
  ever kept, and none is asked for: the fold changes if any tick's digest does. With them, the profile's
  vectors, `SIM-3D`'s vectors, and every retained digest of its walk.
- **The scripts gain one target name, `linux-host`**, under
  [ruling 16](../ARCHITECTURE.md#seam-rulings-for-track-8). It takes the path the Mac's name takes, building
  the native runner and running it where the script runs, and its record carries that name with the platform
  and architecture it ran on. No retained value, comparison or other target's path changes.

A difference stops this module and goes to `SIM-2D`'s log as a fault in the profile, since a host that steps
another world repairs its players for ever. WP2 proves the architecture of the container this Mac runs. A
Google Cloud machine runs the same two commands on its architecture first in parked WP4.

**The guide** for an operator is one page, `docs/MATCH-HOSTING.md`: what the package holds and where a game's
host goes, running the service beside a host on one machine, the recipe, the three requests with their
refusals and which of those a web page cannot read, every bound with its default, the launch contract, the
direct and proxied configurations, and the ports to open. For proxy mode the guide shows how to configure
[mechanism 5](#5-what-a-stranger-can-ask), including the matching per-client allowance before forwarding.
It distinguishes a readable refusal from the lobby's retry message and gives the player outcomes for a host
ending, an orderly service stop, a bare-machine service kill and a container kill.
It links to nothing under `docs/plans` or `docs/design`.

### 7. The Google Cloud launcher on this Mac

The player still sends only a rule-set identity. Placement uses the creator as the representative of the group
at create time. The operator maps the client address established by mechanism 5 to a configured zone, with a
default zone for an unmapped address. Two fixture localities can therefore exercise different placement
decisions on this Mac. Round-trip time and reachability from other networks need the hosted run.

Before sending an insert, the launcher durably reserves one place with the zone, instance name, request ID
and start deadline. Compute Engine represents inserts and deletes as zonal operations. Save the operation
identity when it arrives. After a lost reply or service restart, poll the known operation or reconcile the
uncertain insert using the reserved identity and the same request ID. The pending launch counts toward the
match limit throughout recovery. If its original start deadline expires, the service refuses the launch,
cleans up any instance the insert produced and releases the place once it confirms the insert has settled
and the instance is absent. Operation completion and host readiness are separate events.
[Compute Engine insert](https://docs.cloud.google.com/compute/docs/reference/rest/v1/instances/insert) ·
[zonal operation](https://docs.cloud.google.com/compute/docs/reference/rest/v1/zoneOperations/get).

An independent supervisor on the instance starts the game under mechanism 2, owns its standard input, drains
its output and makes its first report available privately to the launcher. The supervisor also answers
a private status query for that launch. It observes its own child and retains the child's exit status for
the lifetime of the instance, including exits while the service was down. Instance inspection supplies the
reachable address. Before answering create, the service checks the reported rule set and re-addresses the
ticket with its hash intact. Players then talk directly to that host.

In this mode the service owns a private, restartable directory of launch reservations and live invite
mappings. Save the code and checked ticket before giving them to the creator. On restart, count the saved
reservations before admitting creates. Restore a saved invite for resolution only after the instance inventory
and its supervisor confirm that the original host is still running. While its status is unknown, withhold
the ticket and keep the place reserved. A surviving host keeps its code and pinned ticket. If the supervisor
reports that the host exited, retire its code immediately. Resolve then returns the existing no-such-match refusal (JSON reason `no_such_match`).
The place becomes reusable once the launcher confirms instance release. The directory holds no game saves,
seat tokens or private certificate keys. A service restart leaves the supervisor running. The host still enforces the empty and
longest times. The independent supervisor handles a host that ignores its stop.

WP7 runs the adapter against a loopback Compute Engine stand-in using fixture project and zone identifiers.
The stand-in answers instance and operation requests and runs the supervisor and proof host locally.
The adapter receives only a local endpoint in this work package. Live authentication, instance setup,
public UDP and regional reachability are qualified only in parked WP5. Allocation and reconciliation run
on create, host exit and service recovery, outside the simulation tick.

## The system as it runs

### State and owners

| State | Owner | This module's part |
|---|---|---|
| The match, its roster, its tokens and grace period | `SESSION`, inside each host | None. It starts the process and reads one line from it |
| The host's key and certificate, the ticket's form and what a client checks | `TRANSPORT` | Re-addresses a ticket, through the addition of mechanism 4 |
| Which matches are running: code, ticket, identity, process, port, start time | **The match service** | In memory for child hosts. With the Google Cloud launcher its private directory survives a service restart and is reconciled with instance and host liveness |
| How many seats a match has, and who is admitted to one | `GAME-SDK`, in the game's host, over `SESSION`'s slots | None. The service is told no seat count and passes none |
| Whether a host is empty | The host, from `SESSION`'s roster: no player connected and none away inside the grace | Gives the empty time and the longest time, and reads the host's exit |
| The service's bounds | The match service, in memory | Counts direct and forwarded requests. Its counts reset on restart |
| Concurrent requests the HTTPS proxy forwards per client | The operator's proxy | Reserves from that client's allowance before forwarding to the service |
| The lobby a player sees, the link, the address of the game's page it is made from, the code on screen, the game's choice of service | `GAME-SDK` | None |
| What a match saves | `GAME-SDK`, in the game's host process, for that match alone | None. The contract asks that a host reads no earlier host's file and leaves none |
| A game's host program, as the package's `host/` folder | `GAME-SDK`'s `thrum export --server` | States the launch contract it must keep and where the folder goes. The image and the file that makes it are this module's |

### A match, walked

1. A player presses *Host*. Their game sends a create with its rule-set identity, and nothing else.
2. The service checks its bounds, counts the place as taken, draws a code, picks a free port and starts a
   host with that port to bind.
3. The host makes its certificate, binds the port, starts its match and prints its ticket and identity. The
   service checks the identity, re-addresses the ticket and answers with the code and the ticket.
4. The player's game joins by the ticket, takes the lowest seat, and shows the code and a link made from
   the game's own page address.
5. A friend's game resolves the code and joins by the ticket it gets. Their client refuses any host whose
   certificate does not have the ticket's hash. If the game's seats are all held, the host refuses them as
   full.
6. A link drops. The player's game still holds its ticket and token and returns within the grace period. A
   reloaded page resolves the code again, gets the same ticket, and returns with the token it kept. If that
   player was the last one connected, the host waits out their grace before it counts itself empty.
7. The match ends, or everyone leaves and the empty time passes. The host ends. The service frees the code
   and the port.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **The match service's requests**: create, resolve and health, as JSON over HTTPS, with their refusals, and which of them a page from another origin can read | `GAME-SDK`'s lobby; an operator's own tools | [Mechanism 1](#1-the-match-service) and [5](#5-what-a-stranger-can-ask) |
| **The launch contract**: the three values a host is started with, what it reports, when it ends itself, how it is stopped, that it finishes a stop with nothing reading its output, and that it shares no save with another host | `GAME-SDK`'s `thrum serve` and `thrum export --server` | [Mechanism 2](#2-the-launch-contract) |
| **The operator's package**: where a game's exported host goes, and what it must hold | `GAME-SDK`'s `thrum export --server` | [Mechanism 6](#6-the-recipe-the-operators-package-and-a-host-on-linux) |
| **The recipe and the operator's guide** | A person who hosts a game | [Mechanism 6](#6-the-recipe-the-operators-package-and-a-host-on-linux) |

**Asked of other modules.**

1. **A re-addressed ticket** (`TRANSPORT`): the addition of mechanism 4, built here under the seam ruling.
2. **A host with no window that keeps the launch contract** (`SESSION`, `GAME-SDK`). The whole contract is
   asked of `GAME-SDK`'s `thrum serve`, in [its entry](../GAME-SDK/DESIGN.md#hosted-play-and-invite-codes).
   `SESSION`'s proof host already reports its ticket and identity as mechanism 2 says, but as built it binds a
   loopback port of its own choosing, waits for a control file before it starts, and ends at a tick it was
   given. Its loop also returns on the first row it cannot write, and sends a stopped match's last state only
   by going round that loop again. So for WP1 and WP2 it gains one more way to be started, which keeps the
   contract whole, a stop finished with nobody reading its rows included, under
   [ruling 13](../ARCHITECTURE.md#seam-rulings-for-track-8). Its proof page gains a way to take an invite code and a
   service's address from its own address and resolve the code itself. The ways it is started today, and what
   they print, do not change.
3. **The conformance runs on Linux** (`SIM-2D`, `SIM-3D`): their scripts and retained values, with the one
   target name of mechanism 6 added under ruling 16.
4. **The game's seats, and its host in the package** (`GAME-SDK`): the host admits by the game's own seat
   count, and `thrum export --server` writes the package's `host/` folder.

## Cost

| Work | Account |
|---|---|
| A create | One process start and one wait for a line, a fraction of a second on this Mac. Nothing after it |
| A resolve | One lookup in a map of at most the configured matches |
| A running match | Nothing in the service: the host is a separate process, and its cost is `SESSION`'s, as recorded there |
| The image | The service and one host program. Its size is recorded, as a tripwire |

A host's memory and CPU for the reference crowd on Linux are recorded once in WP2, under load, as a tripwire
an operator can size a machine from. Nothing here is a budget.

## Risks

1. **The profile does not hold on Linux.** Then no host can run there until `SIM-2D` fixes it. WP2 runs the
   conformance first, before any other Linux work, so the answer comes early.
2. **Chrome will not connect to a host in a container on this Mac.** WebTransport by certificate hash to a
   published UDP port is what a rented machine needs too. One rule holds for builder and reviewer: WP2.2
   passes only with the Chrome page joined to the host inside the container through the published port, and
   seeing its match end when the container stops. A host run outside the container proves neither, and earns
   nothing. If Docker's networking on this Mac stands in the way, the builder writes the trace in the log and
   ends `BLOCKED`. A planner checks whether the same container and published-port route can be exercised
   in a local Linux VM. A proof that genuinely needs the public machine stays due in parked WP4.
3. **An open service is abused.** The bounds of mechanism 5 cap the damage at the operator's configured
   matches, and the reviewer's question in WP1 asks what each bound leaves uncovered. Accounts are the answer
   if the bounds prove too coarse, and are not planned.
4. **Google Cloud public UDP reachability.** A loopback host proves ticket pinning and launcher behaviour. Only parked WP4 and WP5 can establish that friends on other networks reach the advertised Google Cloud endpoint.

## Proof

- **Correctness**, where a fault is silent and costly: the service's requests, refusals and bounds, whose
  address is counted, a second client answered through the proxy's connections while a first holds its
  limit and its excess requests are still at the proxy, genuine global overload, which answers a page from
  another origin may read, and what the service does when a host fails, hangs or outlives it, in CPU tests with a stand-in host program; a ticket's hash through re-addressing,
  with a real connection and a real refusal.
- **The real thing**: the engine's proof host started under the launch contract, bound where the launcher
  said: two matches at once, joined by a Mac program and a Chrome page by code, with every player's digests
  equal to its own host's and the two matches never meeting; a reloaded page and a lone dropped player back
  in their seats; a host nobody joined gone after its empty time; a stopped service's players told so; a
  killed service's player told so too, by a host that nobody reads any longer; and a Chrome page that asks
  a busy service, reads no word, and joins on its next try.
- **Linux**: the retained values, then a match of a Linux host with Mac and Chrome players, run from the
  operator's package in a folder outside the checkout.
- **Local Google Cloud launcher** tests use the stand-in to distinguish three restarts at a one-match limit.
  An accepted insert with a lost reply holds the place through expiry and cleanup. An occupied host keeps
  its client and ticket. A host that exits during downtime loses its code even while its instance is running.
- **The stranger**: a reviewer's question on what each bound covers, in WP1.
- **Cost**: tripwire records.

## The work packages

[The plan](PLAN.md) gives the build order. [The done-when file](DONE.json) holds the local checks and the
owner’s parking decision for both hosted work packages.

| Work package | Builds | Waits for |
|---|---|---|
| WP0 | A fresh run folder for each match test, including when a previous run left the first candidate occupied | Design review only |
| WP1 | Mechanisms 1 to 5 on this Mac: the service, the launcher that runs hosts beside it, codes, the re-addressed ticket and the bounds, with the engine's proof host started under the launch contract | `SESSION:WP7` and `TRANSPORT:WP2`, both Done |
| WP2 | Mechanism 6: the profile proved on Linux, the operator's package with the proof host in the game's place, the image and the recipe run from a copy of it, a Linux host joined from the Mac and Chrome, and the operator's guide | Nothing more |
| WP6 | Run the guide’s HTTPS proxy against the local Linux recipe and prove its admission behaviour | WP2 |
| WP7 | Place a host and recover a live invite across a service restart using the Google Cloud stand-in | WP1’s launch contract and proof host, available locally |
| WP9 | Each launcher test reaches its own service even after a delayed start | WP1's service process |
| WP8 | Return the fifteen launcher and bounds cases to the merge tier | WP9's service readiness |
| WP3 | Run an SDK game locally under the recipe. A friend follows the exported website’s invite link to its exported host. Two matches save to the same slot name and share nothing | `GAME-SDK:WP26` and `GAME-SDK:WP27` |
| WP4 (parked) | Run Linux conformance on the Google Cloud machine’s architecture, then the recipe behind public HTTPS. Verify clients on other networks reach the same host and repeat WP6’s two admission cases | WP3 and the owner un-parking the first deployment |
| WP5 (parked) | Allocate and release a regional host on Google Cloud. Friends reach its UDP endpoint and stay in the match across a service restart | WP4 and the owner un-parking live regional allocation |

## Open questions

- **Which HTTP crate the service uses.** WP1's builder chooses from what the workspace holds, and says in the
  log what it registered.
- **Whether hosts in the image are one program for one game or several.** WP2 builds one. An operator who
  hosts several games runs the recipe once for each until a later plan says otherwise.

## Service readiness in the launcher tests (WP9)

The 13 and 14 December long-tests logs show nine and eight six-second failures respectively. Only
`Process::start_with_stdout` uses that limit in the launcher tests. After spawning `thrum-matches` it
checks for exit and tries a TCP connection. The loop can time out before sampling again after a scheduling
gap. The stand-in warm-up covers a different executable. The service validates settings, installs signal
handlers and binds before it accepts a request or launches a host. No host report, log burst or shutdown
can gate that bind. The logs cannot distinguish a slow child from a delayed observer.

There is also a race. The fixture releases its chosen port before spawn and accepts any listener there.
The 00:27 run's ninth failure was a response header reset. A substitute listener can receive the create
request and reproduce that reset, though the log does not identify the peer. Treat a reset after verified
readiness as a separate failure to trace through accept, request and exit. Never replay a create.

Let the service bind loopback port zero and learn the assigned address from that child's complete
`listening` line, emitted by `serve` after bind. Each restart needs its own announcement. Leave file logs
intact and consume only the announcement on a pipe, so the closed, blocked and saturated sinks still see
the same host traffic. No probe connection should enter request accounting. Fail on early exit, EOF or
invalid output with the phase and child status. The ignored Cargo run has no per-case timeout, so bound
a silent live child with a diagnostic startup watchdog (60 seconds), check for readiness once more at
expiry and reap on failure. Proceed immediately on readiness. WP8 hands that bound to the merge runner.
Keep service deadlines and all post-start assertions unchanged.

## The launcher and bounds tests wait for the service, not for the clock (WP8)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december), finding GR2-6. Fifteen cases of `thrum-matches`, in
`tests/launcher.rs` and `tests/bounds.rs`, start the service or a host as a child process and assert on what
it does. They take 3.3 s in all. Under load they fail: the old fixture's wait for a service socket gave up after
six seconds, and several assertions hold a report to a window of 650 ms to one second. On 8 December
`GATE-TIME` WP33 moved them to the long tier, where they run every four hours and still fail, in six of
twelve runs to 12 December. A regression in the service's launcher or its bounds therefore passes every merge.

WP8 returns them to the merge tier by removing what the Mac's speed decides:

- A wait for a child ends when the child reports (a line it prints, a socket that answers, an exit) or when
  the test runner stops the case. The fixture holds no shorter limit of its own.
- An assertion that a report arrived within a window stays only where the window is the behaviour under test,
  and is then driven by the service's manual clock, which the bounds tests already use for rates.
- No case fails because a port it chose was taken: two runs of the cases side by side both pass.

Every case asserts what it asserted. The line `thrum-matches it release` leaves `.config/long-tests.txt`, and
[`GATE-TIME` WP47](../GATE-TIME/DESIGN.md#a-test-held-out-of-its-tier-names-the-work-that-returns-it-wp47)
names this work package as the one that removes it.
