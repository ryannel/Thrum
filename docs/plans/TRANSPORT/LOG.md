# TRANSPORT log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/TRANSPORT/LOG.md`).

- 2026-11-16 Builder: M1 complete and merged; every item passes, evidence in
  [M1.md](../../../.orchestrate/evidence/TRANSPORT/M1.md). Verified: M1.1 to M1.11 target proofs at `2b8d0530a`; the exact-baseline
  verifier passed all five baselines at `ae375af3d` before the last rebase. Not yet verified: that pass on the merged
  tip, which the main-branch check `exact-images` supplies; transport touches no captured crate, so a change is unlikely.
- 2026-11-16 Builder, after the first M1 review: fixed host-drop-leaves-open-links. A dropped native host now closes
  every link it created as `Local(0)`, including retained clones, unaccepted links and failed or panicked I/O
  threads. Verified: Mac conformance's new `host-drop` case passes at `30a795a13` and fails on the unfixed adapter
  ([evidence](../../../.orchestrate/evidence/TRANSPORT/M1.md#host-teardown-after-the-first-review-commit-30a795a13)). Not verified
  locally: the other targets' checks after this change; the script's post-merge run covers them.
- 2026-11-16 Builder: M2 built and merged; items pass, evidence in [M2.md](../../../.orchestrate/evidence/TRANSPORT/M2.md). Interface
  additions: `native::Host::counters()` returning `HostCounters`, `LaneCounts::inbound_bytes`, the public `wire`
  decoder every adapter reads through, `TICKET_LIMIT` and a strict canonical ticket parser. Native links now time out
  on a resume after a freeze longer than the idle timeout. Verified at `2e3abfd4a`: M2.1 to M2.10 target proofs and
  `./dev check`. Not verified here: M2.11, which the main-branch check `exact-images` supplies.
- 2026-12-05 Planner, WP3. A late packet from the previous client redirected the replacement host's reply.
  WP3 fixes the test forwarder's return route and preserves the four-second product timeouts.
  [Failure records and loopback probe](../../../.orchestrate/evidence/TRANSPORT/WP3-ticket-forwarder.md)
- 2026-12-05 Builder, WP3. The loopback forwarder keeps a separate upstream socket and host for each client.
  Verified on the shared Mac at `5c51dcb20`: WP3.1 delivered the replacement reply to the new client and the old
  forwarder sent it to the previous client. WP3.2 passed 20 consecutive native pin runs with both 4,000 ms defaults
  unchanged. MATCH-HOSTING WP1.4's selector still passes.
  [WP3 proof](../../../.orchestrate/evidence/TRANSPORT/WP3/README.md)
