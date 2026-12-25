# Carry messages between machines

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

`thrum-transport` carries whole messages between a match's host and its players, to a Mac app, an iPhone app or a page in
Chrome. [Sessions](SESSION.md) are built on it, and most engine work should use a session. Come here to write another kind
of session, a tool that talks to a host, or a test. [The design](plans/TRANSPORT/DESIGN.md) says why it is built this way
and what is not covered.

```sh
./dev cargo run -p thrum-transport --example rehearse                              # a link in memory, with loss
./dev cargo run -p thrum-transport --features native --example host_and_client     # a real one over loopback
```

| Feature | What it adds |
|---|---|
| none | `Link`, `Ticket`, `Profile` and the link in memory, on every target and with no outside crate |
| `native` | `native::Host` and `native::connect`, for the Mac, the iPhone and Linux |
| `browser` | `browser::connect`, in Chrome |
| `conditioner` | The same delay and loss around a real link |

## A link has two lanes

| | Reliable | Datagram |
|---|---|---|
| Size | 1 to 65,536 bytes | 1 to 1,000 bytes |
| Delivery | Every message once, in order, or the link closes | Some lost, in any order |
| When the queue is full | The send is refused as `Full` | The oldest waiting one is thrown away and counted |

No call on a `Link` waits, so use it from the tick. Three things not to assume:

- **A datagram can arrive seconds late.** The age limit covers only its wait in our own queue. Judge it by what it says.
- **A close can cut off the last messages.** If one must arrive, wait for the other end's answer before closing.
- **There is no order between the lanes.**

## Start a host and hand out a ticket

```rust
use thrum_transport::{Profile, native};

// The address friends reach this machine at: here, one on the network they share. The ticket names it.
let host = native::Host::start("192.168.1.20:7400".parse()?, Profile::default())?;
let ticket = host.ticket();                    // None for the first few milliseconds
while let Some(link) = host.accept() { /* a player's link, already open */ }
```

The ticket is the host's address and the hash of its certificate, as the text `thrum1@<address>@<64 hex digits>`. Anyone
who has it can connect, so treat it as a key to the match. A host cannot tell which of a machine's addresses its players
reach, so one bound to `0.0.0.0` names just that, which nobody can dial. Bind the address they reach. If it is not this
machine's own, such as a router's, put it in the ticket with `Ticket::readdress`. A ticket ends with its host, and a host
must restart within 13 days. A host takes thirty-two links at once by default (`Profile::links`), connections still starting
included. `host.counters()` counts what it turned away.

## Connect

```rust
let link = native::connect(&text.parse()?, Profile::default())?;     // Mac, iPhone
let link = browser::connect(&text.parse()?, Profile::default())?;    // a page on HTTPS or loopback
```

It returns at once. `link.event()` then gives `Event::Open` once and `Event::Closed(reason)` once. Closed is final: to
reconnect, make a new link. Closing one that has not opened yet ends the attempt. A link also closes, with code 0, when the
last handle to it is dropped.

| Reason | When |
|---|---|
| `Local(code)` | This end closed, or dropped its host (code 0) |
| `Peer(code)` | The other end closed. A page that reloads gives 0 |
| `TimedOut` | Nothing heard for four seconds, or the start took too long, or this process was frozen for that long |
| `Full` | The host has as many links as it may. Chrome does not say so, and gives `Refused` |
| `Refused` | A wrong ticket or another version of the link |
| `Protocol` | The other end broke the link's rules. None of the bad bytes are delivered |
| `Transport` | The connection failed in some other way |

A frozen Chrome page keeps its link, because Chrome answers for it. Time out a player by what they send.

`link.counters(now)` gives messages, bytes, queues and drops for each lane, and on native ends the round trip and packet
loss. A figure the end cannot know is `None`, not zero.

## Test without a network

`memory::Memory::connect` gives both ends of a link in virtual time. Your test supplies the time, so the same seed and calls
repeat exactly. `Conditioner::default()` is a poor connection: 50 ms each way, give or take 10, with 2% lost. `cut` breaks
the path and `stall` holds it.

`python3 scripts/transport_link.py conformance --target mac-metal` runs one script of exchanges over real sockets through a
lossy relay. The other targets are `chrome-webgpu` and `ios-sim`, and `--help` lists the runs for hostile, slow and frozen
clients.
