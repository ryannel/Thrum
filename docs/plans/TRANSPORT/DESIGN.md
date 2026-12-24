# Transport

`crates/thrum-transport` carries whole messages between a match's host and its players over the internet's own
protocols, to a Mac app, an iPhone app or a page in Chrome. [SESSION](../SESSION/DESIGN.md) decides what the messages
mean. [The transport guide](../../TRANSPORT.md) gives the API, every close reason and the counters. This page says why
it is built this way. Read it before changing the crate.

## What it gives a game

A **link** is one connection between a client and a host, with two lanes. The **reliable lane** delivers every message,
once, in order, or the link closes. The **datagram lane** may lose or reorder messages, and none ever waits for a lost
one. Input and admitted sets use datagrams, so one lost packet does not freeze play. World images use the reliable lane.

A link behaves the same on every device and in memory. A match can therefore be rehearsed in a test with no socket, and
a game that has no multiplayer links none of this.

## Shape

| Where | What it holds |
|---|---|
| `src/link.rs` | `Link`, `Profile`, `Ticket`, events, counters and the bounded queues. No outside crate |
| `src/wire.rs` | The only bytes from a peer this crate reads itself: the hello and a length before each message |
| `src/memory.rs` | A link pair in virtual time, with delay, jitter, loss, cuts and stalls |
| `src/native.rs`, feature `native` | `Host` and `connect`, on Quinn |
| `src/browser.rs`, feature `browser` | `connect`, on the page's own `WebTransport` |
| `src/conditioner.rs`, feature `conditioner` | The same delay and loss around a real link, for `thrum mcp` and the tools page |
| `src/proof.rs` | One script of exchanges that every adapter must pass |

A `Link` is two bounded queues each way behind a lock. The game sends and receives through it, and no call blocks, waits
or names a type of the libraries beneath. On native each host, and each client link, has one thread with a
single-threaded Tokio runtime, which moves messages between the queues and Quinn. In Chrome the page's event loop does
that job. The network thus never holds up a tick. The I/O sleeps until a packet arrives or the game does something it
waits for (`Link::when`): queues a message, makes room for one, or closes.

### Two kinds of client, one port

The host is one QUIC endpoint on one UDP port. Native clients speak QUIC directly under the ALPN `thrum-1`. Browsers
speak WebTransport over HTTP/3 at `/thrum/1`, because a page can reach UDP no other way. The two names also carry the
link's version, so an older client is refused before any message. After that both are one session type from
`web-transport-quinn`, and the code beyond `accept_link` does not care which it has.

### Opening a link

1. The client opens one stream and writes the four-byte **hello** `THR1`.
2. The host reads it, writes its own back and reports the link open.
3. The client reports it open when that arrives. Either game may now speak first.

The hello is there because Quinn does not tell a host about a stream until something is written on it. Without it, a
client that waits for the host's first word waits for ever. Handshake and hello share one deadline, `startup_ms`.

### Trust: the join ticket

A host makes a key and a self-signed certificate when it starts and keeps them in memory. Its **ticket** is its address
and the SHA-256 of that certificate. Every client connects only to a host with exactly that certificate, and checks no
name and no authority.

Chrome accepts a host without a public certificate only this way (`serverCertificateHashes`), and only with an ECDSA
P-256 key and under two weeks of validity, so `native.rs` uses 13 days, and a host must restart within them. Native
clients check the same hash, though not the dates, so there is one kind of trust. A ticket dies with its host. Its
address is an IP and a port, never a name, because `native::connect` looks nothing up. The host does not check who a
client is: anyone with the address and port can open a link, and the ticket's hash protects players, not the host.

## Rules that must hold

- **Every queue has a limit** (`Profile`). A full reliable lane refuses the send as `Full`, and the game decides what
  that means. A full datagram lane drops its oldest, because the newest matters most.
- **A stalled reader fills only its own lane.** When a game stops reading, the adapter stops reading the stream and
  QUIC's flow control stops the sender. Other links do not notice.
- **What a game receives before a close is an unbroken run from the first message.** Closing throws away everything
  still queued, at both ends, even messages that had arrived and not been read. A game that needs its last message to
  arrive waits for an answer before closing.
- **A link that is let go closes.** Dropping its last handle, or the host, closes it with code 0, and closing one that is
  still connecting ends the attempt. The I/O's own handles do not keep a link open (`Link::io`). A process that ends does
  the same for all its links, through C's `atexit`, because the Mac's Quit command runs no destructor
  (`native/farewell.rs`). So the other end learns at once and not after four seconds.
- **A datagram's age is limited only while it waits here** (`age_ms`, 250 ms). QUIC or the browser can hold it longer,
  and the network can delay it, so the receiver must judge it by its content.
- **Datagrams in Quinn's own buffer are kept to a few** (`stack_bytes`, 4,096). They have no deadline there and cannot
  be taken back.
- **The two message limits are the same everywhere:** 65,536 bytes reliable and 1,000 for a datagram. Quinn's smallest
  packet leaves room for 1,162 bytes, and a link that cannot carry 1,000 refuses to open.
- **A length is checked before anything is allocated for it.** A wrong hello, a zero or oversized length, a second
  stream or an oversized datagram closes the link as `Protocol`.
- **No early data.** 0-RTT is off, so nothing from an old connection can be replayed into a new one.
- **A figure an adapter cannot supply is `None`, never zero.** Chrome reports no round trip or loss.

## Decisions

- **QUIC under every adapter.** TCP or a WebSocket puts a lost packet in front of everything behind it. There is no
  WebSocket fallback, so a network that blocks UDP cannot play.
- **Quinn, with `web-transport-quinn` for browsers.** Native clients do not use WebTransport, which took about three
  round trips to connect where plain QUIC took one. `wtransport` hides the Quinn connection, so it would have needed a
  second stack for native clients.
- **The browser binding is written by hand.** It needs one stream, datagrams, the close and the hash. The ready-made
  crate needs an unstable compiler flag on every web build in the workspace.
- **BBR, not Cubic, on Quinn's side.** At 100 ms round trip with 2% random loss, Cubic took each loss for congestion and
  needed 18 seconds for a 1 MiB world image. BBR needed 0.7 and did not disturb the datagrams (M3 Max, 13 November
  2026). It sent up to three times the bytes for it, and Quinn calls its BBR experimental. `Controller` in the profile
  selects either. Chrome uses its own controller, which is slow to send, so keep large transfers going from host to
  player.
- **One thread for I/O.** Driving QUIC from the world's thread would save it and mean rewriting Quinn's socket layer.
- **A relay for proofs, not the Mac's own network conditioner,** which needs an administrator and slows the whole
  machine. Delaying messages inside the adapter would leave QUIC's own reaction to loss untested.

## What was tried and failed

- **Quinn's `send_datagram` and its 1 MiB buffer.** On a stalled path nearly every datagram arrived, seconds old. The
  adapter hands over a datagram only when there is room.
- **Learning that a peer is gone from a failed send.** An idle link never fails. Both ends send keep-alives and close
  after `idle_ms`, four seconds.
- **Trusting packets that queued while the process was frozen.** They revived a link the peer had already closed. A link
  whose thread has not run for the idle time now closes itself (`check_alive`).
- **Looking at the queues every millisecond.** An idle link then cost its machine a thousand wakings a second, and a
  message waited for the next look.
- **Dropping the last session handle first when closing.** Chrome then saw a broken stream and not the close code.
  `drive` keeps it until the close has gone.
- **Reading Chrome's connection error as a refusal.** Chrome gives the same error when nobody answers, at about four
  seconds. A failure close to the startup deadline counts as `TimedOut` (`unopened` in `browser.rs`).

## Known limits

- **Four links to a host by default** (`Profile::links`), counting handshakes and links whose player has gone but not
  yet timed out. The SDK allows as many as its session does, 16, so that SESSION can tell a fifth player the match is full
  and give a returning one their seat.
- **Strangers can hold those places.** Connections that never finish starting keep one for up to four seconds each.
- **A frozen page is not a dead link.** Chrome's network process answers keep-alives for it. SESSION times out a player
  who sends nothing.
- **A quiet native link still wakes** every quarter of a second to look at its clock, and a datagram the QUIC stack has
  no room for is offered again every millisecond.
- **A host's ticket names the address it bound.** Bound to `0.0.0.0` it is useless until `Ticket::readdress` gives it
  the address players reach. Asking the system which address it would speak from is no answer: with a VPN running it
  named the VPN's, which nobody nearby can reach.
- **A browser cannot host.** Safari and Firefox have not been tried, nor a physical iPhone, nor any path but this Mac's
  loopback.

## Proving a change

`tests/link_script.rs` runs the script in memory, and `tests/untrusted.rs` feeds the decoders cut, random and oversized
bytes. `scripts/transport_link.py` runs the same script on real sockets for the Mac, Chrome and the simulator, through a
relay that delays and drops real packets, and has runs for hostile peers and frozen clients. Under the relay the
datagram lane must lose and reorder some. If it does not, the run was not conditioned.
