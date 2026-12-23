# SEA log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/SEA/LOG.md`).

- 2026-11-14 Resumed M2: all Metal targets passed at `4b1fbfa8`, and ambient
  conformance passed again at rebased source `4372f847`. Integration awaits its
  baseline proof. The first capture was incomplete, with 153 readback-ring and
  zero writer omissions; its cause remains unconfirmed. The
  [recovery note](../../../.orchestrate/evidence/SEA/M2-handoff.md) links retained diagnostics.
  Background check `20261114-054946-45357` continues; direct M2.8 verifier
  `20261114-074918-88657` is also queued. No baseline reference was changed.
- 2026-11-14 The direct verifier `20261114-074918-88657` refused its disk-space
  preflight before rendering. Space subsequently recovered to 21 GiB. The
  [qualification helper](../../../.orchestrate/evidence/SEA/qualify_m2_baselines.py), job
  `20261114-094322-25542`, remains queued and updates this branch before checking
  its proof. CLOUDS has now merged new covered source, so the helper's rebase is
  required for the final baseline gate. M2.8 remains unproved.
- 2026-11-14 The qualification helper aborted safely on CLOUDS/SEA registration
  conflicts. Resolved both registrations and rebased to `9bcfed37`; metadata and
  documentation checks pass. Sea and renderer source match the earlier proof.
  Stopped the old queued checker, with no active child, during the rebase.
  The [recovery note](../../../.orchestrate/evidence/SEA/M2-handoff.md) records terminal jobs and
  the remaining current-source qualification. No baseline pass is claimed.
- 2026-11-14 Qualification built at `a490642d`, then the native observer refused
  its 16 GiB disk preflight before capturing. Retained the
  [attempt metadata](../../../.orchestrate/evidence/SEA/M2-disk-attempt.json.gz) and cleaned only
  owned cooked scratch and 2.3 GiB of build output. The helper now allows 2 GiB
  of build headroom above the observer's unchanged floor. M2.8 remains open.
- 2026-11-14 M2.8's complete exact verifier passed on `da942df9`: both native
  matrices and all four Chrome sets, with no retained image changed. The
  [baseline record](../../../.orchestrate/evidence/SEA/M2-baselines.json) retains source identity,
  artifact hashes, comparison counts and elapsed time. All nine builder items
  now have target evidence; the milestone remains `in_progress` for the lead's
  checks. The rebase changed no sea or renderer source. Final gated integration
  follows this evidence checkpoint.
