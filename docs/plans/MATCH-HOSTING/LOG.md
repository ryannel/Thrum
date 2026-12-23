# MATCH-HOSTING log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/MATCH-HOSTING/LOG.md`).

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
