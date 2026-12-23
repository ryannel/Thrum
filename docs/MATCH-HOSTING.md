# Run a match service

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

This page is for whoever runs the match service for a game. The service starts one host for each match, gives the player an
invite code, and tells a friend's game where that match is. Players then talk to the host directly over UDP. It runs on one
Linux machine, keeps no accounts or saves, and forgets every match when it restarts. How a game names its service and shows
invites is in [Invite friends to a match](sdk/invites.md).

## Make the operator's package

You need Linux on arm64 or amd64, compatible with Debian 12, with Rust from rustup and Python 3. Only arm64 has been shown
to step the same worlds as players' machines.

1. In the game, set `.service(..)` and `.page(..)` to the addresses you will use. The exports carry them. Then run
   `thrum export --server`, `thrum export --web` and the exports for players' apps.
2. In an engine checkout, build the package with the exported `host/` folder, as it is:

   ```sh
   python3 scripts/package_match_hosting.py ./operator-package --host-dir /path/to/game/export/server/host
   ```

3. Put the contents of `export/web/` on any static file server, at the address `.page(..)` names.
4. In the package's `.env`, set `THRUM_MATCH_ORIGINS` to the website's origin, such as `https://play.example.org`, with no
   path. Set the addresses and ports as below.
5. In the package, run `docker compose up --build -d`.

The package needs no engine checkout, compiler or credentials. The service and its hosts run as an ordinary user, 65532.
`docker compose stop` stops it in order, and `docker compose logs matches` shows its log.

Without Docker, run `./thrum-matches` from the package's folder as an ordinary user. It does not read `.env`: set the
variables in the shell or the service manager. Stop it with `SIGTERM`. Extra arguments go to the host program.

## Open the ports

- **UDP, for players.** Publish and forward all of `THRUM_MATCH_PORTS`, each port to the same number. Set
  `THRUM_MATCH_PUBLIC_IP` to the address players reach. In the container set `THRUM_UDP_BIND_IP` too; on a bare machine set
  `THRUM_MATCH_BIND_IP`. A host needs no certificate of its own.
- **HTTPS, for invites.** The service speaks plain HTTP on loopback. Put an [HTTPS proxy](#behind-an-https-proxy) in front
  of it and expose only that. Browsers and apps check its certificate as they check any website's.

The container recipe adds these to the settings below, and fixes the service's own listener and the hosts' bind address
inside the container.

| Recipe setting | Default | What it controls |
|---|---|---|
| `THRUM_PACKAGE_PLATFORM` | Set by the package command | `linux/arm64` or `linux/amd64`, matching both programs |
| `THRUM_HTTP_BIND_IP`, `THRUM_HTTP_PORT` | `127.0.0.1`, `8080` | Where the machine publishes the service's HTTP |
| `THRUM_UDP_BIND_IP` | `127.0.0.1` | Where it publishes the hosts' UDP. `0.0.0.0` is every IPv4 interface |

## Service settings

| Setting | Default | What it controls |
|---|---|---|
| `THRUM_MATCH_LISTEN` | `127.0.0.1:8080` | HTTP address and port to listen on |
| `THRUM_MATCH_BIND_IP` | `127.0.0.1` | Address each host binds its UDP port on |
| `THRUM_MATCH_PUBLIC_IP` | `127.0.0.1` | Address put in the tickets. Not a wildcard |
| `THRUM_MATCH_PORTS` | `47000-47031` | UDP ports for hosts, first to last |
| `THRUM_MATCH_HOST` | `host/host` | The host program |
| `THRUM_MATCH_MAX_MATCHES` | `8` | Matches at once, counting hosts still starting and ports another process holds |
| `THRUM_MATCH_CREATES_PER_MINUTE` | `3` | New matches from one address a minute |
| `THRUM_MATCH_MISSES_PER_MINUTE` | `10` | Wrong codes from one address a minute. At the limit even its right codes are refused |
| `THRUM_MATCH_REQUEST_BYTES` | `4096` | Largest request, head and body |
| `THRUM_MATCH_REQUEST_MS` | `3000` | Time for the whole request to arrive |
| `THRUM_MATCH_UNFINISHED` | `64` | Unfinished requests in all |
| `THRUM_MATCH_UNFINISHED_PER_IP` | `8` | Unfinished requests from one address. Must be below the total |
| `THRUM_MATCH_EMPTY_SECONDS` | `60` | How long a match waits with no seat held. A player who may still return holds a seat |
| `THRUM_MATCH_LONGEST_SECONDS` | `14400` | Longest match |
| `THRUM_MATCH_REPORT_MS` | `3000` | Time for a host to say it is ready |
| `THRUM_MATCH_STOP_MS` | `6000` | Time for a host to say goodbye before it is killed. Keep it over 5,000 and under the recipe's 10-second stop |
| `THRUM_MATCH_HOST_LOGS` | `true` | Copy hosts' output to the service's log, marked by port |
| `THRUM_MATCH_REQUEST_LOGS` | `false` | Log why requests were admitted or refused |
| `THRUM_MATCH_ORIGINS` | Unset | Websites whose pages may ask, as a comma-separated list of origins with no trailing slash |
| `THRUM_MATCH_PROXIES` | Unset | Addresses or ranges of the proxy whose header is believed |
| `THRUM_MATCH_PROXY_HEADER` | Unset | The header in which that proxy writes the player's address |
| `THRUM_MATCH_GOOGLE_CLOUD` | Unset | JSON settings for a launcher that only runs against a local stand-in |

Counts and times must be above zero. Set both proxy settings or neither. The service also remembers at most 65,536
addresses a minute for each of the two counts. When a table is full, an address it does not know gets `too_many_requests`,
and a higher allowance does not help.

## Requests and refusals

One request on each connection. The two POSTs need `Content-Type: application/json` and a length. `rule_set` is the game's
identity, as 64 lower-case hexadecimal characters.

| Request | Body | Answer |
|---|---|---|
| `POST /create` | `{"rule_set":"…"}` | `{"code":"…","ticket":"…"}` |
| `POST /resolve` | `{"code":"…","rule_set":"…"}` | `{"ticket":"…"}` |
| `GET /health` | None | `{"in_use":0,"allowed":8}` |

A refusal is JSON of the form `{"reason":"busy"}`. Go by the word, not the status.

| Word | Meaning |
|---|---|
| `full` | The machine has no room for another match. It does not mean that a match is full |
| `too_many_requests` | This address has used its allowance, or the table of addresses is full |
| `host_did_not_start` | The host gave no usable report in time |
| `other_build` | The player's game and the host are different builds |
| `no_such_match` | No live match has that code. Ended and never issued look the same |
| `too_large` | The request was over the limit |
| `too_slow` | The request did not arrive in time |
| `not_understood` | An unknown path or method, or a malformed request |
| `busy` | Too many unfinished requests, in all or from this address |

A page can read a refusal only when the service had read far enough to know the page's origin. Otherwise the browser reports
a failed request, and the game says that the service could not be reached.

## Behind an HTTPS proxy

With no proxy, leave both proxy settings unset. The service counts the address that connects.

`crates/thrum-matches/deploy/proxy/` is a small proxy that does all that is needed. It builds with Go 1.24 or later:

```sh
(cd crates/thrum-matches/deploy/proxy && go build -o /path/to/match-proxy .)
/path/to/match-proxy -listen 0.0.0.0:443 -upstream http://127.0.0.1:8080 \
  -cert /path/to/cert.pem -key /path/to/key.pem -origins https://play.example.org -per-client 8
```

On the service, set `THRUM_MATCH_PROXY_HEADER=X-Thrum-Client-IP`, and `THRUM_MATCH_PROXIES` to the address the service sees
the proxy at. That is `127.0.0.1` when both run on the machine itself, and usually the bridge's address when the service is
in the container. `-per-client` must equal `THRUM_MATCH_UNFINISHED_PER_IP`, and `-origins` the service's origins. Run one
proxy for one service, and nothing in front of it that hides the player's address.

Another proxy must do four things, or one slow client can fill the service:

1. Write the connecting player's address into the header itself. Never pass on a value the client sent.
2. Read the whole request head, within about three seconds, before it opens a connection to the service.
3. Hold each address to the same number of unfinished requests, counted once across all its workers and streams.
4. Answer `503` with `{"reason":"busy"}` at that limit, readable by the allowed origins, and pass every answer of the
   service through unchanged.

## When something stops

| What happens | What players see |
|---|---|
| The service is stopped in order | The match was stopped |
| The service dies on a bare machine | The same: its hosts notice and say goodbye. A host that hangs keeps its port until you kill it |
| The container is killed | A lost connection |
| A host crashes | A lost connection, and its code stops working |
| The service starts again | Old codes find no match |

## Host a program of your own

A host exported by the SDK, and `thrum serve`, already keep this contract. Don't name `thrum serve` as the service's host
program, though: it builds the game before it starts, which can outlast `THRUM_MATCH_REPORT_MS`. Name the host it built.
Any other program must:

- bind exactly the address and UDP port in `THRUM_HOST_BIND`, or fail;
- print one line of JSON, at most 4,096 bytes, as its first output once players can join:
  `{"event":"host","ticket":"…","rule_set":"…"}`;
- end after `THRUM_HOST_EMPTY_SECONDS` with no seat held, and at `THRUM_HOST_LONGEST_SECONDS` in any case;
- when its standard input closes, tell its players and exit within five seconds;
- keep serving if nobody reads its output, and leave no save behind.

The reasons are in the module's design, `docs/plans/MATCH-HOSTING/DESIGN.md`, in an engine checkout.

## Check it

`python3 scripts/match_hosting_linux.py container-match --evidence <folder>` builds the package on an Apple Silicon Mac
with Docker, runs it, and joins its hosts from the Mac and Chrome. Run `linux-conformance` with it before hosting on another
kind of Linux machine. `python3 scripts/match_hosting_exported_game.py` does the same with a real exported game: `prepare`,
then `exported-game` and `saves-apart`. `scripts/match_hosting_proxy.py proxy-admission` proves the HTTPS proxy, and
`scripts/match_hosting_google_cloud.py surviving-match` the launcher against its stand-in.

Two tabs of one browser share a seat, so play a second player from a private window.
