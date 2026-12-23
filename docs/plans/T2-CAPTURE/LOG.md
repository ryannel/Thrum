# T2-CAPTURE log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/T2-CAPTURE/LOG.md`).

- 2026-11-29 WP5 retries source verification for completed legacy captures after a saved input error.
  On mac-metal, the current finalizer verified the original writer hashes after restoring access to raw
  and compressed spools denied under the pre-WP5 CLI. Same-size corruption still failed, and those
  failures persisted after restoring the original bytes.
  [Evidence](../../../.orchestrate/evidence/T2-CAPTURE/WP5/legacy-access.md).

- 2026-11-29 WP5 revalidates incomplete legacy archives after a saved spool read error.
  On mac-metal, both raw and ZstdDelta retries returned exit 75 with the original interval condition
  once access returned. The same-size hash mismatch and failed-child controls returned exit 1.
  [Evidence](../../../.orchestrate/evidence/T2-CAPTURE/WP5/incomplete-access.md).

- 2026-11-30 WP5 saves the capture verdict before propagating a matrix source verification failure.
  On mac-metal, M1 and M2 retained their writer-hash failures across byte restoration and standalone
  retry. The fixed checkpoint reread also recorded a mismatch. The native pin records the verdict change.
  [Evidence](../../../.orchestrate/evidence/T2-CAPTURE/WP5/matrix-verdict.md).

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). D1 → WP6. Headings only.
- 2026-12-20 Planner gave WP6 items under the [track 15 agreement](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages).
  APPLE-TILE WP20 supplies graph reads and the optional draw interface. Generated contributors prove D1
  before cooked attribution in D2. The SDK packages remain parked.
