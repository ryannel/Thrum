# Operating the match service

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

The match service starts one headless host per match and lets a game find that host by invite code. Clients
send create and resolve requests to the service, then play over UDP directly with the host. With the
one-machine recipe, a restart starts with no matches or codes. The service holds neither seats nor saves.

## The operator's package

Build the service part on Linux arm64 or amd64 with the stable Rust toolchain installed through rustup,
Python 3 and a Debian 12-compatible build system.
From an engine checkout, run
`python3 scripts/package_match_hosting.py ./operator-package`. It builds the locked release binary and creates
a new directory with this layout.

```text
operator-package/
  .dockerignore
  .env
  compose.yaml
  Dockerfile
  thrum-matches
  host/
    host
    … game files …
```

Copy the game's exported `host/` folder into it, or pass `--host-dir /path/to/host` to the package command.
The export supplies the executable at `host/host` and everything game-specific it reads beside it, with no
path out of that folder. Use an export for the `THRUM_PACKAGE_PLATFORM` named in `.env` and compatible with the
image's Debian 12 C runtime. The service starts the executable with no arguments by default. A host should
locate its game files relative to its executable, since the service's working directory is the package root.

### Host a game made with the SDK

A game made with the SDK names its match service and its website in its multiplayer line, as
`.service("https://matches.example.org")` and `.page("https://play.example.org/games/swarm/")`. Its exports
carry both addresses, so set them before exporting, and run the service and the website at exactly those
addresses.

1. In the game's folder, run `thrum export --server`, `thrum export --web`, and the exports for the players'
   apps, such as `thrum export --mac`. Export the server on, or for, the package's Linux architecture.
2. Pass `export/server/host` to the package command with `--host-dir`. Leave the folder as exported: its
   `host` passes the service's launch values on to the game's own program beside it.
3. Copy the contents of `export/web/` unchanged to the website's path, here `/games/swarm/`, on any static
   file server. The page finds its files relative to its own address.
4. In `.env`, set `THRUM_MATCH_ORIGINS` to the website's origin: its scheme, host and any nondefault port,
   without the path, here `https://play.example.org`. Publish the service where the game's `.service(..)`
   address reaches it, and set the UDP and public IP settings as below.

An invite link is the website's address with the invite code after `#`. A player who hosts from an app can
copy it, and a friend who opens it joins that match in the browser. Another app joins by the code alone.
Each match's host keeps its saves in memory and writes nothing in the container, so two matches never see
each other's saves, even when a later match takes a port an earlier one held.

### Run in a container

From the package directory, edit `.env` for the reachable address, ports and game origin, then run
`docker compose up --build -d`. The build reads the two program paths from the package and pulls the pinned
distroless Debian 12 runtime if needed. Neither the build context nor the image contains credentials,
compilation inputs from the engine checkout, or a compiler. The match service is PID 1 and runs as UID and GID 65532, as do the hosts it starts. Run
`docker compose stop` for an orderly stop and `docker compose logs matches` for diagnostics.

The Compose file fixes the service listener to `0.0.0.0:8080` and the hosts' bind IP to `0.0.0.0` inside the
container. It publishes these ports, using the same UDP port numbers inside and outside.

| Recipe setting | Default | What it controls |
| --- | --- | --- |
| `THRUM_PACKAGE_PLATFORM` | Set by the package command | `linux/arm64` or `linux/amd64`, matching both programs |
| `THRUM_HTTP_BIND_IP` | `127.0.0.1` | Where the machine publishes the service's TCP port |
| `THRUM_HTTP_PORT` | `8080` | TCP port published on the machine, forwarding to container port 8080 |
| `THRUM_UDP_BIND_IP` | `127.0.0.1` | Where the machine publishes the hosts' UDP range. Use its reachable interface or `0.0.0.0` for all IPv4 interfaces |
| `THRUM_MATCH_PORTS` | `47000-47031` | Both the host allocation range and the published UDP range |

### Run beside the host on a bare machine

From the same directory on Linux, run `./thrum-matches` as a regular user. The bare command ignores the
Compose file and does not read `.env`. Set the service's environment in your shell or service manager.
For a loopback test, the unmodified defaults are enough. Extra arguments after `./thrum-matches` are fixed
arguments to its host program. Send `SIGTERM` or `SIGINT` for an orderly stop.

### Open the ports

- For local HTTP testing, keep the service on loopback. For web games on the internet, give the service an
  HTTPS endpoint, normally TCP 443 at your proxy. The service itself only speaks HTTP. Keep the upstream
  TCP listener accessible to the proxy, not exposed to the internet.
- Publish, open and, if needed, forward the whole `THRUM_MATCH_PORTS` range as **UDP**, port for port. On a
  bare machine set `THRUM_MATCH_BIND_IP` to an interface that accepts this traffic. In both forms set
  `THRUM_MATCH_PUBLIC_IP` to the IP players actually reach. The service replaces the address in each
  ticket and keeps that host's certificate hash. The host generates its certificate at startup, and
  players pin the hash. No HTTPS proxy, CA certificate or TCP port is required for each host. See
  [Transport](TRANSPORT.md).

## Service settings

These are the service's defaults before the recipe overrides its listener and host bind IP. Lists are
comma-separated. Leave optional settings unset when unused, including both settings for a trusted proxy.

| Setting | Default | What it controls |
| --- | --- | --- |
| `THRUM_MATCH_LISTEN` | `127.0.0.1:8080` | HTTP address and TCP port to bind |
| `THRUM_MATCH_BIND_IP` | `127.0.0.1` | IP on which each child binds its assigned UDP port |
| `THRUM_MATCH_PUBLIC_IP` | `127.0.0.1` | Reachable IP in the tickets. Must not be a wildcard |
| `THRUM_MATCH_PORTS` | `47000-47031` | Inclusive nonzero UDP range, `FIRST-LAST` |
| `THRUM_MATCH_HOST` | `host/host` | Host executable |
| `THRUM_MATCH_MAX_MATCHES` | `8` | Hosts in use, including those still starting and ports in the range held by other processes |
| `THRUM_MATCH_CREATES_PER_MINUTE` | `3` | Create requests per client address per minute |
| `THRUM_MATCH_MISSES_PER_MINUTE` | `10` | Wrong codes per client address per minute. At the limit all resolves from that address are refused, even for correct codes |
| `THRUM_MATCH_REQUEST_BYTES` | `4096` | Maximum request size, including HTTP head and body |
| `THRUM_MATCH_REQUEST_MS` | `3000` | Time from accepting a connection to receiving the whole request |
| `THRUM_MATCH_UNFINISHED` | `64` | Unfinished requests across the whole service |
| `THRUM_MATCH_UNFINISHED_PER_IP` | `8` | Unfinished requests per client address, strictly below the total |
| `THRUM_MATCH_EMPTY_SECONDS` | `60` | Time a host can stand with no seat held |
| `THRUM_MATCH_LONGEST_SECONDS` | `14400` | Longest match lifetime |
| `THRUM_MATCH_REPORT_MS` | `3000` | Time allowed for the host's first line |
| `THRUM_MATCH_STOP_MS` | `6000` | Time between closing host stdin and killing a child still present. Keep it over 5000 ms and below the recipe's 10-second stop grace |
| `THRUM_MATCH_HOST_LOGS` | `true` | Forward host stdout and stderr diagnostics to the service log, tagged by port |
| `THRUM_MATCH_REQUEST_LOGS` | `false` | Log request-admission diagnostics |
| `THRUM_MATCH_ORIGINS` | Unset | List of allowed browser origins, with scheme and port if nondefault, no trailing slash |
| `THRUM_MATCH_PROXIES` | Unset | Trusted connecting IPs or CIDRs for the proxy |
| `THRUM_MATCH_PROXY_HEADER` | Unset | Header in which the trusted proxy writes its client's IP |
| `THRUM_MATCH_GOOGLE_CLOUD` | Unset | JSON settings for the local Google Cloud restart proof |

Counts and deadlines must be positive. The service rejects durations whose whole seconds exceed 365 days.
Hosts decide seats and rejoin grace independently of these bounds.

**Fixed rate-accounting bounds.** The service keeps two separate tables, one for creates and one for
resolves that miss. Each holds up to **65,536 distinct client IP addresses**, independently of the
configurable per-address allowances above. An address is first tracked when a request counts against it.
Counts use one-minute windows per address, not one shared minute boundary. A create that passes the rate
check counts even if the match is full or the host fails to start. A resolve counts only if it returns
`no_such_match`.

When a table is full, an address not already in that table gets `too_many_requests` even on its first
request. Tracked addresses still use their own allowance. The service checks the resolve table before
looking up the code, so a valid invite cannot bypass either cause of refusal. Increasing the per-address
allowances does not increase either table's capacity. Expired entries free slots for new addresses when
the table is swept on a request, at most once per minute. A restart clears both tables.

## Requests and refusals

The service accepts one HTTP request per connection. For the two POSTs, send `Content-Type: application/json`
with a content length. Pass the game's rule-set identity as 64 lowercase hexadecimal characters.

| Request | JSON body | JSON success |
| --- | --- | --- |
| `POST /create` | `{"rule_set":"…"}` | `{"code":"…","ticket":"…"}` |
| `POST /resolve` | `{"code":"…","rule_set":"…"}` | `{"ticket":"…"}` |
| `GET /health` | No body | `{"in_use":0,"allowed":8}` |

A refusal is JSON of the form `{"reason":"busy"}`. Use the reason word, not the status, in the lobby.

| Reason | Request | Meaning |
| --- | --- | --- |
| `full` | Create | No place for another host on the machine. This is not a host's seat limit |
| `too_many_requests` | Create, resolve | The address reached its create or wrong-code allowance, or is not tracked and the corresponding rate table is full |
| `host_did_not_start` | Create | The child did not report a usable ticket in time |
| `other_build` | Create, resolve | Rule-set identity does not match |
| `no_such_match` | Resolve | No live match for that code. Unknown and expired codes look the same |
| `too_large` | Any | Request exceeded the byte limit |
| `too_slow` | Any | Request missed the deadline |
| `not_understood` | Any | Unrecognized method, path, malformed input or invalid preflight |
| `busy` | Any | Total or per-client unfinished-request allowance reached |

For a configured origin the service handles the browser's preflight and permits it to read replies once the
request head is read. A readable `busy` displays the lobby's busy message. An early refusal, such as a
total-limit refusal before the head is read, lacks origin permission. The browser gives the page no readable
answer, so the lobby tells the player it could not reach the service and to try again shortly. A refused
preflight produces the same retry message, without the game request being sent. A native lobby is not
subject to this browser rule.

## Direct admission or an HTTPS proxy

**Direct.** Leave `THRUM_MATCH_PROXIES` and `THRUM_MATCH_PROXY_HEADER` unset. The service counts the connecting
IP and ignores address headers. It checks both the total and the per-client unfinished counts before
reading the request head.

**Proxied.** Set `THRUM_MATCH_PROXIES` to only the proxy IPs or CIDRs as seen by the service, and
`THRUM_MATCH_PROXY_HEADER` to the field the proxy sets, for example `X-Thrum-Client-IP`. Allow only the
proxy to reach the upstream listener. The service counts the last IP in that header only from a trusted
connection. From any other connection it counts the peer address. Configure the proxy as follows.

1. Use the original client connection IP, not any value the client supplied. Overwrite the selected
   header with that IP, or append it as the last comma-separated IP to the header the service reads.
2. Collect the complete request head at the proxy before opening an upstream connection. Apply an
   absolute head deadline, for example 3 seconds from admission, including partial reads. A sender that
   has not completed its head by the deadline never opens an upstream connection.
3. Before forwarding, reserve an unfinished-request slot for that IP in one shared counter across this
   service's proxy workers, connections and streams. Set the allowance equal to
   `THRUM_MATCH_UNFINISHED_PER_IP` (8 by default). Reserve atomically and release only when the upstream
   request finishes or is abandoned, including error paths. A limit on client sockets alone is not
   sufficient when one connection carries concurrent streams.
4. At that limit answer HTTP 503 with `{"reason":"busy"}` locally. For configured origins give local replies
   the same read permission as the service. Pass through upstream responses and their origin headers
   unchanged, including early upstream refusals that have none.

The service enforces its total limit on every upstream connection before reading the head, and its
per-client limit again once a trusted head supplies the IP. The proxy's shared reservation protects the
time before that IP is available to the service. With room in the total, one client's excess requests stay
at the proxy so another client can get through.

### Run the reference HTTPS proxy

Build the [reference proxy](../crates/thrum-matches/deploy/proxy/) from the engine checkout with Go 1.24
or later. It uses only the Go standard library and runs separately from the operator's package.

```sh
(cd crates/thrum-matches/deploy/proxy && go build -o /path/to/match-proxy .)
/path/to/match-proxy -listen 127.0.0.1:8443 -upstream http://127.0.0.1:8080 \
  -cert /path/to/cert.pem -key /path/to/key.pem -origins https://game.example -per-client 8
```

Set `THRUM_MATCH_ORIGINS=https://game.example`, `THRUM_MATCH_UNFINISHED_PER_IP=8` and
`THRUM_MATCH_PROXY_HEADER=X-Thrum-Client-IP` on the service. Set `THRUM_MATCH_PROXIES` to the address
the service actually sees for the proxy. Use `127.0.0.1` when both run directly on the same host and
connect over IPv4 loopback. With Compose, keep the published HTTP port on loopback for a host-side
proxy, or point the proxy at `http://matches:8080` from the recipe's private bridge. Use the actual peer
address on that platform or bridge, not necessarily `127.0.0.1`. Limit reachability to the proxy before
trusting its address. Use a certificate valid for the HTTPS name your clients use, with a chain they trust.
Browsers, the Mac and the iPhone all check it against the device's trusted certificates; a native game
that does not trust it shows that the service's certificate is not trusted, and does not offer to retry.

Run **one proxy process per service**. The proxy uses HTTP/1.1 at the client edge, so no client connection
multiplexes streams. Its process-wide allowance is shared across all client connections. It reads a
complete head under a three-second deadline before forwarding, overwrites the forwarding header and
streams the request on its own upstream connection. Do not put this proxy behind an edge that replaces
the original client connection IP, or run independent replicas against the same service.

## What a host must do

| Environment value set by the launcher | Contract |
| --- | --- |
| `THRUM_HOST_BIND` | Bind exactly this address and UDP port or fail without reporting |
| `THRUM_HOST_EMPTY_SECONDS` | End when no seat has been held for this long |
| `THRUM_HOST_LONGEST_SECONDS` | Stop at this deadline even when players are seated |

The host starts its own match without a control file or second message. Once it can be joined, its first
stdout line must be newline-terminated JSON, at most 4096 bytes including the newline, of the form
`{"event":"host","ticket":"…","rule_set":"…"}`. The service reads stdout and stderr for the host's lifetime.
Later writes are only diagnostics. The host must keep serving its links even if that output no longer has
a reader. Each host starts without a prior save and leaves no save for another match.

Empty time starts when the host reports, or when the last held seat is released. A disconnected player's
seat held for rejoining is not empty. When stdin closes the host sends the session's stopped reason to
connected players before exiting, within five seconds. The host also uses that reason at its longest
deadline. See [Session](SESSION.md) for what the player receives.

| Event | Players and codes |
| --- | --- |
| Host ends on its own | A host completing its session sends its session end. A host that crashes drops the link with no reason. Its code stops resolving once the service reaps it |
| Service stops normally, including `docker compose stop` | The service closes each child's stdin. Connected players see the stopped reason. The service waits for the hosts, kills any that overrun the stop wait, and exits |
| Service dies abruptly on a bare machine | The OS closes the child's stdin and output pipes. A conforming host sends the stopped reason then exits. If a broken host hangs, end it manually before reusing its port |
| Service dies abruptly as the container's main process | The container ends all its processes immediately. Players lose the link like a host crash, without a stopped reason |
| Service starts again | Old codes find no match. A port still held by another process is not reused until free |

## Reproduce the engine's Linux proof

On an Apple Silicon Mac with Docker running, maintainers can replay the engine's target checks from a
committed checkout. They use a Linux arm64 builder, and the second command runs the standalone package
and joins its hosts from the Mac and Chrome. Use an evidence directory outside Git.

```sh
python3 scripts/match_hosting_linux.py linux-conformance --evidence /path/to/records
python3 scripts/match_hosting_linux.py container-match --evidence /path/to/records
```

Replay the HTTPS admission proof on the same Linux arm64 target on this Mac with Docker, Go and OpenSSL.
The proof starts a copy of the Compose recipe on a private bridge and uses an ephemeral CA trusted only
by its own clients. It records both sides of the HTTPS proxy and tears down the containers afterward.

```sh
python3 scripts/match_hosting_proxy.py proxy-admission --evidence /path/to/records
```

A game built with Thrum keeps this contract when the launcher runs `thrum serve` in the game's folder.
`thrum serve` passes the three values to the game's windowless host as launch options.
`thrum serve` checks and builds the game before every start, which can outlast a player's ten-second wait for
the service's answer, so the player sees "could not be reached". For a local service, point
`THRUM_MATCH_HOST` at the windowless host that `thrum serve` built, as an operator runs an exported host.

A browser keeps a player's seat in its storage, so two tabs of one browser profile on one invite share a seat:
the newer tab takes it and the older one leaves the match. That is what lets a reloaded tab come back. To play
two seats from one machine, use a second browser profile or a private window.

## Reproduce the invite-code proofs

These proofs play a game made with `thrum new --template multiplayer` against the service on one Mac,
with Chrome and the iOS simulator. They need Chrome and Xcode's simulator. Records go under
`.orchestrate/evidence/GAME-SDK/WP26/`, which Git does not hold.
[`scripts/sdk_invite_match.py`](../scripts/sdk_invite_match.py) builds the game once, then takes the chrome and
simulator locks for the live part. It drives Chrome through
[`scripts/sdk_invite_browser.mjs`](../scripts/sdk_invite_browser.mjs) and starts each host behind a TRANSPORT
relay through [`scripts/sdk_invite_relay_host.py`](../scripts/sdk_invite_relay_host.py).

```sh
python3 scripts/sdk_invite_match.py three-target-relay --keep
python3 scripts/sdk_invite_match.py lobby-and-busy --keep
```

The first proof plays a ten-minute three-player match through the relay, with a mid-run reload of the Chrome
tab. The second captures the lobby's code display, its waiting and refusal lines, and the busy and
unreadable lines while slow senders fill the service.

## Reproduce the export proofs

[`scripts/sdk_export.py`](../scripts/sdk_export.py) exports a game made with `thrum new --template multiplayer`
four ways, then runs each export from a copy with the game's folder and the engine's checkout out of reach.
Records go under `.orchestrate/evidence/GAME-SDK/WP27/`. Run `artifacts` first: it builds the four exports the
other three play. `server` places the exported `host/` folder in this service's operator package, starts it
under its Linux container recipe with Docker, and plays a match on it from the exported Mac app and Chrome.

```sh
python3 scripts/sdk_export.py artifacts
python3 scripts/sdk_export.py mac-web
python3 scripts/sdk_export.py ios
python3 scripts/sdk_export.py server
```

## Reproduce the exported-game hosting proofs

[`scripts/match_hosting_exported_game.py`](../scripts/match_hosting_exported_game.py) makes a game with
`thrum new --template multiplayer` outside the engine checkout, exports it as a Linux host, a website and a
Mac app, and makes the operator's package with the exported host on a Linux arm64 builder. It then runs a
copy of the package from a folder outside the repository with `docker compose up --build -d`. Records go
under `.orchestrate/evidence/MATCH-HOSTING/WP3/`, which Git does not hold.

```sh
python3 scripts/match_hosting_exported_game.py prepare
python3 scripts/match_hosting_exported_game.py exported-game
python3 scripts/match_hosting_exported_game.py saves-apart
```

`exported-game` runs two matches at once, joined from copies of the Mac app and from Chrome by the copied
invite link, reloads the Chrome tab and stops the container. `saves-apart` gives the service two places and
two ports, and checks that each match keeps its own saved value and that a later match on a reused port
starts with none. The proofs set `THRUM_HOST_TRACE=/dev/stderr`, a diagnostic the exported host passes to
its game, so each host's confirmed digests reach the service log tagged by its port. An operator does not
need it.

## Local Google Cloud restart proof

`THRUM_MATCH_GOOGLE_CLOUD` selects the local Compute Engine launcher instead of the one-machine launcher.
It takes a JSON object with `directory`, `compute`, `supervisor`, `project`, `default_zone` and optional
`zones` (an object mapping admitted client IP addresses to zones). Use loopback socket addresses for
both endpoints and fixture identifiers. The first configured UDP port is the host port on each instance.
The bind address, empty and longest times, and stop wait are carried in instance metadata. The host
binary is provided by the stand-in rather than started by the service.

Keep the private directory and both endpoints unchanged when restarting the service. Only one service
can own the directory at a time. An invite resolves after instance inspection and the supervisor confirm
the same host and pinned ticket. An ended host's invite stops resolving even while deletion is pending.
If the service restarts before making an invite live, it reconciles the original insert and cleans up,
even if the instance starts before the original deadline. A reservation that was not made live has no
resolvable invite.
Pending inserts, live invites and instances not yet confirmed absent all count toward the match limit.
The directory stores reservations and pins, not seats, tokens, saves or certificate keys.

To replay on the native Mac with the proof host and client, run
`python3 scripts/match_hosting_google_cloud.py surviving-match`. The two failure cases take
`pending-allocation` and `ended-during-restart` instead. This mode does not connect to Google Cloud.
Authentication, VM setup and public reachability are not part of this proof.
