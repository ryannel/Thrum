# MATCH-HOSTING log

- 2026-12-02 User, as the swarm-survival game's session relayed it: "when we miss something we'd expect a mature trend leading game engine to provide then we give that as a requirement to thrum to support. We're going to build out and harden thrum through this work. It's a dog fooding exercise." And, of hosted play: "let's get this hosted".
- 2026-12-02 Planned from requirement R6 of the game's engine feedback (`ENGINE-FEEDBACK.md` at `78d7bf6` in the swarm game's repository, carried in [the SDK's design](../GAME-SDK/DESIGN.md#what-the-first-outside-game-asked-for)), with the part of R4 that needs a service. A new module, because no module owns a program that outlives a match. Five work packages, the first two with items.
- 2026-12-02 Planner's decisions. A host keeps `TRANSPORT`'s certificate made in memory and pinned by its hash, so no certificate from an authority is issued for a host, and only the service is reached by name. The service re-addresses a ticket and never carries a match's traffic. Hosts run as processes beside the service; a launcher for a provider's machines waits for the owner's choice of provider. A host on Linux is proved against the Mac's retained digests before any match is hosted there.
- 2026-12-02 Design review 1 asked for changes, with nine Must Fix findings ([the review](../../../.orchestrate/evidence/MATCH-HOSTING/design-review.md)). What changed for each follows. Items of WP1 and WP2 were rewritten; nothing was built yet.
- 2026-12-02 Must Fix 1, the proof host and the address. [The launch contract](DESIGN.md#2-the-launch-contract) is now one contract for the proof host and the SDK's host: three named values in the host's environment, with the address and port to bind first; a host that starts its match by itself; the report as the first line; everything after it read by the service for the host's life; and one stop, the host's standard input closing, which ends the match with `SESSION`'s stopped reason. Ruling 13 gives the proof host one more way to be started that keeps it, leaving `socket-host` and its control file as they are. WP1.5 and WP2.2 use the real host bound where the launcher said, and WP1.3's stand-in covers only hosts that fail, hang or ignore a stop.
- 2026-12-02 Must Fix 2, a restarted service. Settled as one rule: on the one-machine form a host does not outlive its service, stopped or killed, because both close the host's input. A new service starts empty, and a port of its range another process still holds is never given and counts as a match in use. The count covers a host that has not yet reported. A host keeps the longest time itself. The design's table says what players and old codes see in each case. WP1.2 has two creates together at the last place; WP1.3 has the service killed with an occupied host and a second service beside a host that still holds its port. The plan's assumption that running matches carry on is replaced.
- 2026-12-02 Must Fix 3, the create request. The service knows nothing of seats: a create carries the rule-set identity alone, the launch contract carries no seat count, and the bound on seats is gone. The game's `Multiplayer::players`, built into its host, is the count, and the host admits or refuses as full. Resolve has three refusals, the rate limit among them, and create four. The SDK's design and the glossary's launch contract say the same, and the SDK's WP26 proof tells a two-seat match from a four-seat one at the host.
- 2026-12-02 Must Fix 4, the last player's drop and the reload. Empty now means no seat is held: nobody connected and no seat kept for a player away inside the grace. The empty time counts from the report for a host nobody joined, and from the last held seat given up after that. WP1.5 sets the empty time below the grace and has a lone player away for longer than it who returns, a host nobody joins that expires, and a tab reloaded, not closed, whose page resolves the code itself and whose own row says the kept token was used and matched.
- 2026-12-02 Must Fix 5, the client's address and pending work. [Mechanism 5](DESIGN.md#5-what-a-stranger-can-ask) has one rule for whose address is counted: the connection's when the service is reached directly, and the last address of the named header only on a connection from the operator's named proxy. The service bounds unfinished requests in all and for one connecting address, and the proxy bounds the slow senders behind it. WP1.2 proves each case and WP1.5's question asks whether an asker can choose the address.
- 2026-12-02 Must Fix 6. WP1.4's check builds `thrum-transport` with `--features native`, and its statement asks for the link observed open with a message across, and the refusal observed with its reason.
- 2026-12-02 Must Fix 7. WP2.1 compares what `SIM-2D` retains: every fold and checkpoint, with the vectors and `SIM-3D`'s vectors and walk. For the 10,000 crowd that is one fold over 36,000 ticks and 300 checkpoints. Ruling 16 adds the target name `linux-host` to both scripts, so the native runner's record is labelled Linux, with no retained value changed.
- 2026-12-02 Must Fix 8. One rule in [risk 2](DESIGN.md#risks) and the plan: WP2.2 passes only by the route through the container. If Docker's networking stops Chrome, the builder ends `BLOCKED` and a planner moves the Chrome part to WP4. A host outside the container earns nothing.
- 2026-12-02 Must Fix 9. [The operator's package](DESIGN.md#6-the-recipe-the-operators-package-and-a-host-on-linux) is defined: the service's part from this module and a `host/` folder that `thrum export --server` writes, with the image made from the folder alone. WP2.2 runs the recipe from a copy outside the repository with the proof host at `host/host`, and its question asks whether anything reaches the checkout. The real export and the invite link stay WP3's.
- 2026-12-02 Suggestion taken: WP1.5's question asks where a code's forty bits come from and what a collision with a live match does. Also noted, outside the findings: WP2 proves Linux on arm64, the architecture this Mac's containers run, so WP4 opens with the conformance runs on the rented machine's.
- 2026-12-02 Names proposed: "operator's package". Assumptions added or changed in [the plan](PLAN.md#open-for-the-user): matches end with their service; a game's seat count is the same for every match; the limits stop one address, not many; Linux is proved on arm64.
- 2026-12-02 From the design review of `GAME-SDK` at `6a77639ef` (findings 1, 2 and 5), design only, no item changed ([the review](../../../.orchestrate/evidence/GAME-SDK/design-review.md)). Finding 1: [the launch contract](DESIGN.md#2-the-launch-contract) gains what a host owes about saves. A host started under it reads no file an earlier host wrote and writes none a later one reads, so two matches of one game never share a save, at once or on a port used before. The proof host saves nothing, so WP1 and WP2 are as they were. A saved run carried between hosted matches is listed as not built. Finding 2: [the invite code](DESIGN.md#3-the-invite-code) says the website's address in a link is the game's own to say, through the SDK's `page`, and the service is told nothing of it. Finding 5: the contract says the longest time is the host's own deadline, ended with `SESSION`'s stopped reason with its input still open. WP3's row gains the link its lobby copies and two matches that save apart.
- 2026-12-02 Assumptions added in [the plan](PLAN.md#open-for-the-user): a hosted match begins with no saved run and keeps none; a game says its own website address.
- 2026-12-02 Design review 2 asked for changes, with three Must Fix findings ([the review](../../../.orchestrate/evidence/MATCH-HOSTING/design-review.md)). It is the second in a row, so no reviewer reads this revision before building, and each fix was read back against its finding. Nothing was built yet. WP1.2, WP1.4 and WP2.3 are rewritten, and WP1.6 and WP1.7 are new.
- 2026-12-02 Must Fix 1, a second client behind the HTTPS proxy. [Mechanism 5](DESIGN.md#5-what-a-stranger-can-ask) has one rule kept in two places. The proxy writes the address header, passes a request on only once it holds its whole head, and limits how long a head may take. The service holds the proxy's connections to the total until a head is read, then counts the request against the header's address and refuses that client as busy at its limit. A connection carries one request, so an idle one never counts. WP1.2 proves it on connections from the proxy's address: one client at its limit is refused and another's resolve returns its ticket. WP2.3 puts the proxy's three duties in the guide, and WP4's row tries it through the real proxy.
- 2026-12-02 Must Fix 2, what a player sees when the service is killed. [The launch contract](DESIGN.md#2-the-launch-contract) says a host never stops for its output: a line it cannot write is dropped, and the stop finishes, each connected player sent the stopped reason, with nothing reading. The proof host's new way to be started keeps that, where `socket-host`'s loop would return on the failed row. New item WP1.6: the service killed outright with a Mac program in a real host's match, the player told the stopped reason and the host gone within five seconds. Ruling 13, the glossary's launch contract and the SDK's `thrum serve` say the same.
- 2026-12-02 Must Fix 3, Chrome at a busy service. Settled as the review allowed: the admission bound stays, and [mechanism 1](DESIGN.md#1-the-match-service) says what a page from another origin can read. Answers made after a request's head is read carry a configured origin's permission. A refusal made before it, and any refused preflight, reach a page as a failed request with no readable answer. The SDK's lobby gains a line for that outcome on every target, which says to try again shortly. WP1.2 checks which answers carry the permission, new item WP1.7 has the Chrome page read no word from a busy service where a Mac program reads busy, then join on its next resolve, and the SDK's WP26 proof has the same in its lobby.
- 2026-12-02 Suggestion taken: WP1.4 shows the certificate as the cause by the second host accepting its own ticket and refusing the first's, with the close reason the adapter already has, because it asks for no new public reason.
- 2026-12-02 Assumptions added in [the plan](PLAN.md#open-for-the-user): a web build at a busy service is told only to try again; one player's pending requests are bounded behind a proxy that passes requests on whole, tried with a real proxy first in WP4. No name proposed.
- 2026-12-02 WP1 implements the match service, local launcher and the transport ticket's re-addressing seam.
  See the [implementation notes](../../../.orchestrate/evidence/MATCH-HOSTING/WP1/implementation.md) for the HTTP interface, dependencies and configuration.
- 2026-12-02 WP1 builder proof on Mac and Chrome: all seven item checks passed. Three independent host ports
  and pins, 600 consecutive matching digests per player across two matches, and the same seats and saved
  tokens after a Chrome tab reload and a native drop. A service kill delivered the session's stopped reason
  and the host exited within five seconds. The busy Mac request had a refusal word, while Chrome could not
  read it and joined on retry with 120 matching digests. Both shutdown paths left no hosted process or UDP
  port. See the [proof index](../../../.orchestrate/evidence/MATCH-HOSTING/WP1/verification.md) for the item logs,
  target receipts and builder's bounds review.
- 2026-12-02 WP1 review repairs: stop cancels admitted sockets before joining workers, host drains preserve
  complete rows independently of the log writer, and a report is judged by when the reader got its complete
  line, not when the supervisor checked its queue. A broken or stalled log destination cannot hold the host
  or service open. See [the review-fix proof](../../../.orchestrate/evidence/MATCH-HOSTING/WP1/review-fix.md).
- 2026-12-05 [Design review 3](../../../.orchestrate/evidence/MATCH-HOSTING/design-review.md), Must Fix 1. Mechanism 5 assigns the trusted proxy a shared per-client allowance before forwarding. WP1.2 requires the friend's ticket while the first client's excess refusals are still pending, and a service refusal in a separate case with all three slots in use. WP4 repeats the distinction through the configured HTTPS proxy.
- 2026-12-05 Design review 3, Must Fix 2. Mechanism 6 and WP2.3 require the guide to show the operator's proxy configuration. WP2.3 retains the table and link check and adds a reviewer question answered from the guide about admission, browser refusals and player outcomes on shutdown. Both findings fit the agreed scope. Independent design approval is due and the owner's build hold continues.
- 2026-12-05 Planned WP0 first for main-branch health. The lead cleared 139 stale run folders after PID reuse caused launcher and service tests to panic in fixture setup. Only the test-fixture repair can proceed after design review. WP1 through WP5 stay held by the owner.
- 2026-12-05 WP0 now claims each run folder with `create_dir`, skipping occupied candidates without changing their files and reporting other errors. On the Mac, the new regression reproduced the old panic and then verified isolated cleanup and an intact prior-run marker. The three affected launcher and service tests passed unchanged. [WP0 verification](../../../.orchestrate/evidence/MATCH-HOSTING/WP0/verification.md).
- 2026-12-05 WP1 proves shared proxy admission on the Mac: two local busy responses stay pending while a friend's
  resolve gets the live ticket. The service also refuses a third client at its total before reading the head.
  Host logging now preserves recoverable bursts, gives the sink the remaining stop window, and filters actual
  tickets without hiding format help. The drain never blocks on a log sink: an oversized row or a full 4 MiB
  queue drops whole rows with a count when the sink recovers. Record that overload behavior in the WP2 operator guide. All seven item checks were refreshed on the
  Mac and Chrome. [Target evidence and bounds review](../../../.orchestrate/evidence/MATCH-HOSTING/WP1/wp1-current.md).
- 2026-12-06 WP1 review repair: unfinished host diagnostics now share the existing log backlog budget.
  Removed the separate 64 KiB diagnostic cutoff without loosening memory or shutdown bounds or logging
  ticket-bearing rows. Real 256-, 512- and 2,048-body snapshots arrived byte-for-byte on both host
  streams. Regular-file, delayed-reader and permanently paused-reader tests passed on Mac, and all
  seven item checks were refreshed on Mac and Chrome.
  [Review repair and target evidence](../../../.orchestrate/evidence/MATCH-HOSTING/WP1/wp1-log-budget.md).
- 2026-12-06 Owner in chat: "On match hosting let's use Google cloud, but I think we should park this one. Let's do as much locally as possible but not get anything actually setup on a hosting platform."
  This resolves the provider question. WP6 proves the operator’s proxy locally and WP7 exercises a Compute Engine stand-in.
  WP3 stays local behind GAME-SDK WP26 and WP27. WP4 and WP5 are parked for Google Cloud setup, spending and deployment.
- 2026-12-06 [Design review at `25ec0a573049`](../../../.orchestrate/evidence/MATCH-HOSTING/design-review.md), Must Fix 1. Mechanism 7 persists the reservation, insert identity and start deadline before allocation. WP7.3 restarts with an accepted insert and a lost reply, checks admission while it is unresolved and during cleanup, and reuses the place after confirmed deletion.
- 2026-12-06 Must Fix 2. Mechanism 7 makes the supervisor answer for its own host across service downtime. WP7.4 keeps the instance and supervisor running after the host exits and requires the old code to receive the no-such-match refusal before cleanup finishes. WP7.2 covers the surviving host.
- 2026-12-06 Must Fix 3. WP6.1 checks both client-facing HTTPS responses after a successful preflight. The proxy’s own 503 grants the game origin read permission. The service’s early 503 passes through without that permission. The SDK lobby design names the corresponding player messages.
- 2026-12-06 WP2 built the Linux operator's package, its standalone non-root Compose recipe and the
  [operator's guide](../../MATCH-HOSTING.md). The default proof host now starts the 10,000-body crowd
  under the launch contract without arguments. Verified on Linux arm64 in Docker on this Mac: the
  unchanged SIM-2D and SIM-3D references, two matches through the published UDP ports, 600 consecutive
  authority digests per Mac and Chrome player, and the stopped reason for all three players on container
  stop. The [target record](../../../.orchestrate/evidence/MATCH-HOSTING/WP2/verification.md) separates
  the CPU and memory tripwire from correctness. No rented machine or other Linux architecture was tried.
- 2026-12-06 WP2.3 review repair documents the fixed 65,536-address capacity of each rate table,
  distinct from the per-address allowances. On Mac the production accounting admitted tracked clients
  below their allowance, refused fresh addresses at capacity, and recovered space on expiry sweeps.
  The Mac guide checks and loopback rate test passed. Service and container behavior are unchanged.
  [Review repair evidence](../../../.orchestrate/evidence/MATCH-HOSTING/WP2/review-fix/guide-review.md).
- 2026-12-07 WP6 adds the operator's single-process HTTPS proxy and guide. WP6.1 verified on the Linux arm64 recipe
  on this Mac that the friend received the original ticket before the two excess local refusals completed. The
  proxy's busy gave origin permission, the service's early busy did not, and a retry after release returned the
  original ticket. Neither a public deployment nor throughput was tested. [Target evidence](../../../.orchestrate/evidence/MATCH-HOSTING/WP6/verification.md).
- 2026-12-07 WP7 adds the loopback Compute Engine launcher and a private restartable match directory.
  On the Mac stand-in, the same native client stayed in its seat and agreed with the host's digests
  before, during and after the service's SIGKILL. The original code resolved to the same pinned ticket.
  A lost insert reply preserved the original zone, request ID and capacity. A host that ended during
  downtime refused its old invite before cleanup, and a place reopened only after confirmed deletion.
  No live Google Cloud resources were used. [Target evidence](../../../.orchestrate/evidence/MATCH-HOSTING/WP7/verification.md).
- 2026-12-07 WP7.1 review repair. The native stand-in routes fixture operations, instances and supervisor
  queries by zone. The service cleans up an interrupted create instead of publishing an invite to a
  caller that no longer exists, even before the saved deadline. Verified real client joins from two
  mapped zones and the default, and recovery from three different pending phases. The original four
  checks passed. The one-match target and parked live-cloud scope are unchanged.
  [Review repair evidence](../../../.orchestrate/evidence/MATCH-HOSTING/WP7/review-fix.md).
- 2026-12-08 Planned WP3's items, now that `GAME-SDK` WP26 and WP27 have theirs. WP27.4 already runs one
  exported host under the recipe, so WP3 proves what it leaves: two matches at once from one exported host
  with a reload and the container's stop (WP3.1), and saves kept apart on Linux, a reused port included
  (WP3.2). The service is reached directly over HTTP. The HTTPS proxy with a real game stays in parked WP4.
  No design change, no assumption added and no name proposed.
- 2026-12-13 From the lead, 13 December 2026, on the code review of 12 December: "The outcome is work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those modules' unfinished feature work." Planned WP8 ahead of WP3 for finding GR2-6 ([track 12](../ARCHITECTURE.md#track-12-the-code-review-of-12-december)): the fifteen launcher and bounds cases
  that `GATE-TIME` WP33 moved to the long tier on 8 December return to the merge tier, waiting for what the
  service reports and not for the clock. `GATE-TIME` WP47 names this work package on their line.
- 2026-12-14 Planned WP9 before WP8 for the main long-tests failure. In a scratch launcher run a 6.3 s
  pre-exec delay reproduced fixture.rs:333. With only the startup allowance extended all nine passed,
  including three starts in the orphan case. A substitute listener received POST /create and reproduced
  fixture.rs:406. The historical reset's peer is unknown. The unchanged release control passed 15 in 3.56 s.
- 2026-12-14 WP9. Each launcher start reads its child's bound loopback address without a probe.
  WP9.1 passed all 15 release cases. WP9.2 reached the delayed child once after 6.44 s and reaped
  every fault case. WP9.3 passed three consecutive busy runs and a measured unloaded control.
  A separate run hit an occupied UDP port before service startup (launcher.rs:61, WP8). No reset recurred.
  See .orchestrate/evidence/MATCH-HOSTING/WP9/summary.md and the logs beside it.
- 2026-12-14 WP8. Returned nine launcher and six bounds cases to the merge tier. The fixture leases
  UDP ranges across processes and waits for service and host reports. The service clock drives deadline tests.
  WP8.1 passed all 15 cases. WP8.2 passed five consecutive loaded runs, both concurrent runs and a measured
  low-load control. The quiet lock timed out, so the control used WP9's runnable-thread sampling.
  See .orchestrate/evidence/MATCH-HOSTING/WP8/summary.md and item.log.
- 2026-12-14 WP8 after review. The log reader now waits through 900 ms of manual shutdown time.
  The blocked-pipe and HTTP status tests rejected separate early-discard and valid-ticket 503 faults.
  The allocator retains the external socket. A Mac probe reproduced UDP rebind failures during same-process
  spawns. Host fixtures sharing a process now take turns. The original 503's cause remains unknown.
  All 15 passed five loaded runs, the quiet control, both concurrent runs and ten shared-process pairs.
  See .orchestrate/evidence/MATCH-HOSTING/WP8/repair/summary.md.
- 2026-12-19 WP3. A multiplayer-template game with a saved mark was exported as a Linux host, a website and a
  Mac app; its host/ went byte for byte into the package and ran under `docker compose up --build -d` from a
  copy outside the repository. Verified on Linux arm64 in Docker on this Mac: two matches at once on ports
  47600 and 47601 with different certificate hashes, each held by its own host process; Chrome joined from
  the copied link and two app copies from the code; every player agreed with its own host over 2,000+ ticks;
  a Chrome reload kept seat 1; `docker compose stop` showed all four players the stopped line. With two
  places and two ports, marks 1 and 3 stayed apart, a third match on the reused port read 0 and offered no
  Continue, and docker diff was empty. The guide gains a section on hosting a game made with the SDK.
  Steering was from Chrome: the Mac proof window's keys did not steer a seated player (GAME-SDK log).
  See .orchestrate/evidence/MATCH-HOSTING/WP3/verification.md.
