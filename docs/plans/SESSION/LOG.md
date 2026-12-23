# SESSION log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/SESSION/LOG.md`).

## WP9 Player limit

- 2026-12-05 Host construction now accepts one to four players and defaults to four. Hello searches
  only the eligible slots for newcomers, while reconnect uses the existing token and grace rules.
  The Mac virtual-time checks verified refusal with a present or away guest, the same character
  returning with a new epoch, and overlapping joins reserving both slots. Both regressions failed with
  the limit removed from the slot search. No new socket or performance result is claimed.
  [Target checks and builder trace](../../../.orchestrate/evidence/SESSION/WP9/README.md)

- 2026-12-05 WP10 planned for GAME-SDK WP5. SESSION retains and reconciles 64 ticks of independently owned controller snapshots. The game supplies exact comparison by reference. A stationary character’s changed resource exercises the contract before SDK integration.

- WP10 gives the predicted controller owned, cloneable snapshots and compares their complete encodings by
  reference. SESSION still retains 64 ticks and owns replay. The guide and C13 record the contract.
  On the Mac CPU, a resource-only change at an admitted stationary tick corrected one predicted branch.
  The replay matched an independent calculation and the crowd isolation regression passed.
  [Checks and ownership trace](../../../.orchestrate/evidence/SESSION/WP10/README.md)

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). H27 → WP11. Headings only.

<!-- Historical log anchors (full history in Git) -->
<a id="m8-workspace-timing-baseline"></a>
