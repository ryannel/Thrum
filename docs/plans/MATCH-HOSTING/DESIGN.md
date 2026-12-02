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

> **R6. Hosting a game's matches.** `thrum serve` (R2) packages the game's headless host as a container or
> binary for a cloud service (for example Fly.io Machines, Hetzner or Edgegap), with a small lobby that hands
> out invite codes and starts a host per match near the players, and certificate handling for Chrome's
> WebTransport; plus the static web export (R2) for hosting the Chrome build.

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

**When it is built.** Beside the rest, and never ahead of a V1 work package for a builder. WP1 and WP2 wait for
no open work package of another module.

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
returning player's for the match's grace period (`SESSION`). No program that starts hosts, no code shorter than
a ticket, no build of a host for Linux that has been run, and no recipe to run any of it on another machine.

**Commissioned.** The six mechanisms below: the match service, the launch contract, the invite code, the
re-addressed ticket, the limits, and the recipe, with a host proved on Linux.

**Not built.** Matching strangers by skill or by region: a code names one match and that is all. Accounts,
friends lists, presence and chat. A relay for players who cannot reach a host directly: a host has a public
address. Host migration: a match still ends with its host
([the SDK's entry](../GAME-SDK/DESIGN.md#smaller-entries)). Anti-cheat. Persistence: the service keeps nothing
on disk, and a restart forgets its matches. Voice. A dashboard. Typing a code into the game, which waits for
the interface's text field ([the SDK's entry](../GAME-SDK/DESIGN.md#text-fields-lists-and-more-controls)).

**Limits carried from the vision and scope document.** Spending, publishing and deploying are the owner's
(the settings' `Human decides`). So nothing here rents a machine, registers a name or puts a service on the
internet: WP1 and WP2 run on this Mac, and the work package that deploys is planned as the owner's step. No
GPL or share-alike code or data comes in. The simulator proves function, never speed.

## What a player and an operator must be able to do

Each behaviour has its range, and the wrong substitute that would look right.

| Behaviour | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **H1 A match for the asking.** A request starts a host and returns an invite code and a ticket | Several matches at once on one machine, each with its own host, port and certificate; a request while the machine is full | One long-lived host that every code points at. Rejected by two matches whose players never meet and whose digests differ |
| **H2 Join by code.** A code gives its match's ticket, and only that match's | Codes for live, ended and never-issued matches; a code in another letter case or with a mistyped look-alike character; a game built from other rules | A code that is the ticket shortened by an encoding, which still carries an address. Rejected because a code must work after the service moves a host's address behind another. A code checked only by lookup in a list a client could enumerate. Rejected by the limit on wrong guesses |
| **H3 The right host or none.** A player who joins by code is connected to the host that code's match started, checked by its certificate's hash | A host reached at another address than the one it bound; a second host on the same machine; a stranger's host answering on the port | Trust in the address alone. Rejected by a ticket whose hash is another host's, which every client must refuse |
| **H4 Back after a drop.** A player whose link drops, or whose page reloads, returns to their seat within the match's grace period | A drop of a few seconds; a page reload in Chrome; the same code used again while the match lives | A new seat for the returning player. Rejected by the seat's number and its score before and after. Rejoining is `SESSION`'s token, which this module must not get in the way of: resolving a live code again always gives the same ticket |
| **H5 It cleans up.** A host that ends frees its code and its port, and a host nobody is in ends | A match that ends; a host that crashes; a host nobody ever joins; the service stopped with matches running; the service killed | Ports and processes that pile up until the machine is full. Rejected by counting processes and ports after each case |
| **H6 A stranger cannot spend the machine.** Whatever is asked of the service, it runs no more than its configured matches and answers no more than its configured rate | Requests to start matches without end; guesses at codes; a request body of any size; a slow request | No bound, or a bound on one of the three. Rejected by a named refusal at each bound, and by a reviewer's account of what each bound covers |
| **H7 The same game on Linux.** A host built for Linux steps the world its Mac, Chrome and simulator players step | The rules profile's conformance vectors; the reference crowd of 10,000 for the retained digest trace; a match of a Linux host with a Mac and a Chrome player | Digests compared between a client and the host it joined, on one architecture. Rejected by the retained Mac digests, which the Linux run must give |
| **H8 One recipe.** An operator brings the service and its hosts up on a Linux machine from one file, and reads how in one guide | The recipe run in a container on this Mac, standing in for a rented machine | A guide that names commands from the engine's own checkout. Rejected by running the recipe from a folder that holds only what `thrum export --server` and this module's release give an operator |

## Mechanisms

### 1. The match service

One small program, **the match service**, started by the operator and reached over HTTPS. It answers three
requests, each a JSON body and a JSON answer:

| Request | Takes | Gives |
|---|---|---|
| **Create** | The game's rule-set identity, and how many seats | An invite code and the match's ticket, once its host has reported one. Or a refusal with its reason: full, too many requests, the host did not start |
| **Resolve** | An invite code, and the asker's rule-set identity | The match's ticket. Or one of two refusals: no such match, or a match of another build of the game, with nothing that tells an ended code from one never issued |
| **Health** | Nothing | How many matches are running and how many may |

The service holds its matches in memory: for each, the code, the ticket, the rule-set identity the creator
gave, the host's process and port, and when it started. It keeps nothing on disk, and holds no player's name,
address or token. It never touches a match's traffic: players talk to the host directly, so the service being
slow, restarted or gone affects only starting and finding matches. A match that is running goes on.

It is a crate of its own with a binary, registered in `.config/architecture.toml` when WP1 lands, and it links
no renderer, no window and no part of a game. Its HTTP stack is the builder's choice among what the workspace
already holds; a new outside dependency is registered at an exact version with its reason.

**The service speaks HTTP and leaves TLS to what stands in front of it**: the rented machine's proxy or the
provider's edge. It needs no certificate of its own. A browser page reaches it from another origin, so it
answers the browser's cross-origin preflight for the origins the operator configures, and for no others.

### 2. The launch contract

How the service starts a host, and what a host owes it. `GAME-SDK`'s `thrum serve` and `thrum export --server`
produce programs that keep this contract, and the engine's own proof host keeps it for this module's proofs.

- **The service starts a host as a child process**, giving it a port from the configured range, the seats, and
  how long it may stand empty. Through a **launcher**: the one built here runs the host on the service's own
  machine. A launcher that asks a provider for a machine near the players is
  [a later work package](#the-work-packages), and plugs in here without changing a request.
- **The host reports once it can be joined**, as one line of JSON on its standard output: its ticket as text
  and its rule-set identity. This is the `host` event `SESSION`'s proof host already writes
  ([the session guide](../../SESSION.md)). The service waits a configured time for it, and a host that has not
  reported by then is stopped and the create is refused.
- **The service checks the identity** the host reports against the one the creator gave, and refuses the create
  on a difference, so a host from an older export is found when a match is asked for and not when a friend
  fails to join.
- **A host ends itself**: when its match ends, and when it has stood with no player for the time it was given.
  So a host whose service has died does not stand for ever. The service notices a child's exit at once, frees
  its code and its port, and stops a host that outlives a configured longest match.
- **Stopping the service stops its hosts**, each told to end its match, so players see the match closed with
  a reason and not a link that went quiet.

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
  today. The service has no part in a link: the game's lobby makes it and reads it.
- **Forty bits is enough because guesses are counted** ([mechanism 5](#5-what-a-stranger-can-ask)). At the
  default of ten wrong codes a minute, one address makes 14,400 guesses a day among about 1.1 × 10¹² codes.
  With a hundred matches running, its chance of finding any of them in that day is about one in 760,000.

### 4. A ticket for the address players reach

A host binds an address inside its machine or its container and makes its ticket from it. Players reach it at
another: the machine's public address, or a port the container publishes. So the service **re-addresses** the
ticket: it keeps the certificate's hash the host reported and writes the public address and the port it gave.
The hash is what a client trusts ([TRANSPORT](../TRANSPORT/DESIGN.md#3-the-hosts-identity-and-the-join-ticket)),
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
| Matches running at once | Processes, memory and ports. A create beyond it is refused as full |
| Creates from one address in a minute | One client asking for match after match |
| Wrong codes from one address in a minute, ten by default | Guessing at codes. Past it, every resolve from that address is refused for the rest of the minute, a right code included |
| The size of a request, and how long one may take to arrive | A body or a slow sender holding a connection |
| How long a host may stand empty, and how long any match may run | A match nobody joins, and one nobody ends |
| The seats a create may ask for | One to four, as `SESSION` holds |

The address counted is the one the proxy in front reports, taken from the header the operator names, and from
the connection when none is named. A host's own bounds on what a peer may send are `TRANSPORT`'s and
`SESSION`'s, as built. What the service writes to its log names codes only by their first two characters.

### 6. The recipe, and a host on Linux

**One recipe brings the service up on a Linux machine**: a container image that holds the service and a
game's host program and nothing they were built with, and one file that runs it with the UDP port range
published and the service's configuration given as environment. Hosts run as processes inside that container,
through mechanism 2's launcher. The service runs as a user that is not root.

**A host on Linux is a fourth place the rules run.** The rules profile promises one result from one input on
the Mac, in Chrome and on the simulator, by its exactly rounded operations
([SIM-2D](../SIM-2D/DESIGN.md)). Nothing has run it on Linux. Before any match is hosted there, the profile's
conformance vectors and the reference crowd's retained digest trace are run in the Linux container and must
give the Mac's retained values. A difference stops this module and goes to `SIM-2D`'s log as a fault in the
profile, since a host that steps another world repairs its players for ever.

**The guide** for an operator is one page, `docs/MATCH-HOSTING.md`: running the service beside a host on one
machine, the recipe, the three requests with their refusals, every bound with its default, the ports to open,
and what players see when a host or the service stops. It links to nothing under `docs/plans` or
`docs/design`.

## The system as it runs

### State and owners

| State | Owner | This module's part |
|---|---|---|
| The match, its roster, its tokens and grace period | `SESSION`, inside each host | None. It starts the process and reads one line from it |
| The host's key and certificate, the ticket's form and what a client checks | `TRANSPORT` | Re-addresses a ticket, through the addition of mechanism 4 |
| Which matches are running: code, ticket, identity, process, port, start time | **The match service**, in memory | The one authority. Lost on a restart, with nothing else lost |
| The counts behind each bound | The match service, in memory | Reset on a restart |
| The lobby a player sees, the link, the code on screen, the game's choice of service | `GAME-SDK` | None |
| A game's host program and its image | `GAME-SDK`'s `thrum export --server` | States the launch contract it must keep |

### A match, walked

1. A player presses *Host*. Their game sends a create with its rule-set identity.
2. The service checks its bounds, draws a code, picks a free port and starts a host.
3. The host makes its certificate, binds, and prints its ticket and identity. The service checks the identity,
   re-addresses the ticket and answers with the code and the ticket.
4. The player's game joins by the ticket, takes the lowest seat, and shows the code and a link.
5. A friend's game resolves the code and joins by the ticket it gets. Their client refuses any host whose
   certificate does not have the ticket's hash.
6. A link drops. The player's game still holds its ticket and token and returns within the grace period. A
   reloaded page resolves the code again, gets the same ticket, and returns with the token it kept.
7. The match ends, or everyone leaves. The host ends. The service frees the code and the port.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **The match service's requests**: create, resolve and health, as JSON over HTTPS, with their refusals | `GAME-SDK`'s lobby; an operator's own tools | [Mechanism 1](#1-the-match-service) and [5](#5-what-a-stranger-can-ask) |
| **The launch contract**: how a host is started, what it reports and when it ends itself | `GAME-SDK`'s `thrum serve` and `thrum export --server` | [Mechanism 2](#2-the-launch-contract) |
| **The recipe and the operator's guide** | A person who hosts a game | [Mechanism 6](#6-the-recipe-and-a-host-on-linux) |

**Asked of other modules.**

1. **A re-addressed ticket** (`TRANSPORT`): the addition of mechanism 4, built here under the seam ruling.
2. **A host with no window that keeps the launch contract** (`SESSION`, `GAME-SDK`): `SESSION`'s proof host
   already reports its ticket and identity as mechanism 2 says. Ending itself when empty is asked of
   `GAME-SDK`'s `thrum serve`, in [its entry](../GAME-SDK/DESIGN.md#hosted-play-and-invite-codes). For WP1 and
   WP2 the proof host is given that as an addition, under the same ruling.
3. **The profile's conformance run on Linux** (`SIM-2D`): its script and retained values, used as built.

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
   published UDP port is what a rented machine needs too. If Docker's networking on a Mac stands in the way and
   a rented machine's would not, WP2's builder says so in the log with the trace, proves the Chrome join with
   the Linux host run under the same contract outside the container, and the deployed proof is the owner's
   work package.
3. **An open service is abused.** The bounds of mechanism 5 cap the damage at the operator's configured
   matches, and the reviewer's question in WP1 asks what each bound leaves uncovered. Accounts are the answer
   if the bounds prove too coarse, and are not planned.
4. **A provider that gives no public UDP port for each host.** The launcher is the seam for it, and the
   provider is the owner's choice, so that work package is planned after the choice.

## Proof

- **Correctness**, where a fault is silent and costly: the service's requests, refusals and bounds, and the
  launch contract, in CPU tests with a stand-in host program; a ticket's hash through re-addressing.
- **The real thing**: two matches at once from the engine's proof host, joined by a Mac program and a Chrome
  page by code, with every player's digests equal to its own host's and the two matches never meeting.
- **Linux**: the profile's retained values, then a match of a Linux host with Mac and Chrome players.
- **The stranger**: a reviewer's question on what each bound covers, in WP1.
- **Cost**: tripwire records.

## The work packages

Five, in the order they are built. [The plan](PLAN.md) names each and [the done-when file](DONE.json) holds the
items of the first two.

| Work package | Builds | Waits for |
|---|---|---|
| WP1 | Mechanisms 1 to 5 on this Mac: the service, the launcher that runs hosts beside it, codes, the re-addressed ticket and the bounds, with the engine's proof host as the host | `SESSION:WP7` and `TRANSPORT:WP2`, both Done |
| WP2 | Mechanism 6: the profile proved on Linux, the image and the recipe, a Linux host joined from the Mac and Chrome, and the operator's guide | Nothing more |
| WP3 | An SDK game end to end under the recipe: its exported host started by the service, and its exported website joined by an invite link | `GAME-SDK`'s hosted-play and export work packages |
| WP4 | The recipe on a rented machine, with friends on other networks in one match. **The owner's step**: it needs the owner's choice of provider, an account, payment and a name | WP3, and the owner |
| WP5 | A launcher that asks a provider for a host near the players | WP4, and the provider the owner chose |

## Open questions

- **Which HTTP crate the service uses.** WP1's builder chooses from what the workspace holds, and says in the
  log what it registered.
- **Whether hosts in the image are one program for one game or several.** WP2 builds one. An operator who
  hosts several games runs the recipe once for each until a later plan says otherwise.
