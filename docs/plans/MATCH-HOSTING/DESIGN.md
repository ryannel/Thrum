# Match hosting

`crates/thrum-matches` is the **match service**: a small program that starts a match when a player asks for one, gives
back a short invite code, and tells a friend's game where the match is. [The operator's guide](../../MATCH-HOSTING.md)
has every setting, request, refusal and command. This page says why it is built this way. Read it before changing the
service, the launch contract or the operator's package.

## What it gives a player

A player presses **Host** and gets eight characters, or a link that carries them. A friend opens the link in Chrome, or
types the code in the app, and is in the same match. Nobody types an address or installs a certificate, and the player
who asked does not run the host on their own machine.

It runs on one operator's machine. Nothing is hosted for the public today, and deploying it is the owner's decision.

## Shape

| Where | What it holds |
|---|---|
| `src/lib.rs` | The service: admission, the three requests, and the matches in use |
| `src/launcher.rs` | One child process for each match, from its start to its exit |
| `src/http.rs`, `rates.rs` | One bounded HTTP request per connection, and counts for each address |
| `src/invite.rs` | Drawing and reading codes |
| `src/log.rs` | A bounded log that no host or request ever waits for |
| `src/google_cloud.rs` and its folder | The launcher that keeps matches across a restart, against a local stand-in |
| `deploy/` | The container recipe, and `proxy/`, a reference HTTPS proxy in Go |

The player's side is in the SDK (`crates/thrum/src/game/multiplayer/`): `courier.rs` sends the requests, and
`service.rs` reads the answers and finds the code in a link.

The service links no part of a game or the engine except `thrum-transport`, for tickets. **It never touches play.**
Players talk to the host directly over UDP, so a busy service slows only starting and finding a match. It does not know
how many seats a match has either. The host admits players, and the service's `full` means the machine has no room for
another match.

| State | Owner |
|---|---|
| Codes, tickets, ports and child processes | The service, in memory. A restart starts with none |
| Seats, returning players, when a host counts as empty | The host, through [SESSION](../SESSION/DESIGN.md) |
| The certificate | The host, in memory, new for each match ([the ticket](../TRANSPORT/DESIGN.md#trust-the-join-ticket)) |
| The lobby, the invite link, the player's kept token | The game, through [GAME-SDK](../GAME-SDK/DESIGN.md#hosted-play-and-invite-codes) |

### A match, from code to end

1. The game sends `create` with its rule set's identity. The service counts the request, takes a free UDP port and a new
   code, and starts the host.
2. The host binds that port, starts its match, and prints one line with its ticket and identity.
3. The service checks that the identity is the game's and the address is the one it gave, writes the public address into
   the ticket, and answers with the code and ticket.
4. A friend's game sends `resolve` with the code and its own identity, and gets the same ticket.
5. The host ends itself. The service sees the process exit and frees the code and the port.

A returning player resolves the same code, gets the same ticket, and shows the host its token.

## The launch contract

The service starts a host with three environment values and holds its standard input open. `thrum serve` and an exported
host keep the other side (`crates/thrum/src/game/multiplayer/live/contract.rs`), and so does the proof host in
`examples/match-proof`.

- **Bind exactly `THRUM_HOST_BIND` or fail.** A host that picked another port would be unreachable, and its ticket is
  refused.
- **The first line of output is the report,** within three seconds. Nothing else is sent to start the match.
- **End when empty, and at the longest time.** Empty means no seat is held, and a player away within the grace period
  still holds one. So the last player's lost connection does not end the match while they are coming back.
- **Closing standard input is the only stop.** The host tells its players the match was stopped and exits within five
  seconds. The operating system closes the pipe when the service dies, so a crash stops the hosts too.
- **Never depend on the output being read.** The service may be dead, and that is just when the host must still say
  goodbye. A line that cannot be written is dropped.
- **Leave nothing behind.** Every host runs from the same folder and ports are used again, so saves stay in memory. Two
  matches must never see each other's.

The service enforces what a host might not: it closes input at the longest time, and kills a host still there after the
stop wait. That wait must be over the host's five seconds and under the container's ten, and nothing checks it.

## Rules that must hold

- **A code means nothing.** It is 40 random bits in 32 characters without `0`, `O`, `1` and `I`. It holds no address, so
  a host can be reached another way without a new code. It is good for as long as its match. The SDK keeps its own copy
  of the 32 characters.
- **A code never issued and one that ended look the same,** or guessing would teach something.
- **Wrong codes are counted for each address** and, at ten a minute, every resolve from it is refused, a right code
  included. Otherwise a guesser would learn by the change of answer.
- **Matches in use counts everything that holds a place:** hosts that are starting, and ports in the range that another
  process holds. The place is taken before the host starts, so two requests for the last one get one match.
- **An address header is believed only from a proxy the operator named,** and only its last entry. A header with no
  proxy address is refused when the service starts.
- **A ticket is never logged.** Whoever holds it can join. The launcher reads each host line whole and drops one that
  contains a ticket.
- **Host output is drained for the host's whole life,** and the log drops lines when it is full. A full pipe would stop
  a match in the middle of a tick.
- **A refusal is one fixed word in JSON.** The SDK keeps its own list of the nine words, with their status numbers
  (`Word`). It treats a word it does not know, or one with another status, as no answer at all. A new word therefore
  reads as "could not be reached" in every game already exported.

### The proxy

The service speaks plain HTTP, and an HTTPS proxy stands in front of it. Every request then seems to come from the proxy
until its head is read, so one client could fill the service with slow ones. The proxy therefore collects the whole head
first and holds each client to the same number of unfinished requests (`deploy/proxy/main.go`). Run one proxy for one
service, since the count lives in its process.

A web page cannot read a refusal sent before the service knew the page's origin. The browser shows it a failed request.
That is accepted, and the lobby has one line for it: try again shortly.

## Linux hosts

A host on Linux must step the same world as its Mac, Chrome and iPhone players, or it repairs them for ever.
`scripts/match_hosting_linux.py linux-conformance` checks this against digests recorded on the Mac. Comparing a client
with the host it joined is not enough, because both could be wrong together. Only arm64 Linux has been compared. Run it
on any other architecture before hosting there.

The operator's package is one folder with the service, the recipe and the game's exported `host/`. Nothing is compiled
as its image is built and nothing outside it is read, so an operator needs no copy of the engine.

## The Google Cloud launcher

This launcher starts a host on its own machine and lets a match outlive a restart of the service. It speaks to a
stand-in on this Mac: `CloudConfig` refuses any address that is not loopback, and there is no sign-in. It proves the
bookkeeping and nothing about Google Cloud.

- **Write first, then ask.** The place, the names and the request id are saved before the machine is requested. A lost
  reply is retried with the same id, so it cannot start two.
- **Not knowing counts as in use.** A place is free only when the machine is confirmed gone.
- **A saved code is not proof of a live match.** On every resolve the machine and its supervisor must both confirm the
  same host before the ticket is given out.

## Decisions

- **One host process for each match.** A crash or a slow match touches nobody else, and ending the process cleans
  everything up. One shared host would have to do that by hand.
- **No accounts.** The service is limited by what it will do, not by who asks. Strangers at many addresses can still
  fill its matches, and accounts are the answer if that happens.
- **No certificates for hosts.** The ticket's hash is enough on every device, so there are no names, renewals or
  authority to run. Only the service needs a public HTTPS name.
- **No relay.** Players need to reach the host's UDP port.
- **Tests wait for events, not for the Mac.** The service prints the address it bound, and time in the tests comes from
  their own clock. Fixed waits failed on a busy Mac and proved nothing.

## Known limits

- **A match ends with its host, and the one-machine launcher's hosts end with the service.** A killed container ends
  everything at once, with no reason given to players.
- **IPv6 clients are counted by full address.** Someone with a whole network of them gets a new allowance from each.
- **Each count table holds 65,536 addresses for a minute.** When one is full, new addresses are refused.
- **One package hosts one game.** Matches are never made between strangers, and a saved run is not carried to a later
  match.

## Proving a change

`./dev cargo test -p thrum-matches` runs the service against a stand-in host that fails, hangs and floods.
`scripts/match_hosting_linux.py container-match` joins a container's host from the Mac and Chrome, and
`scripts/match_hosting_exported_game.py` does it with a real exported game.
