# REVIEW-ENGINE log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/REVIEW-ENGINE/LOG.md`).

- 2026-11-14 Planned from the owner's request to plan and drive the code review's fixes. It takes the findings in
  crates where no builder is at work, so it starts at once. Checked while planning: no planned module's design
  (`SIM-2D`, `SESSION`, `SWARM`) uses a game-authored page, so H14 removes it. H18 is fixed with no change to the
  cooked format. M71 and the mip filter's defects are parked, with reasons in the design.
- 2026-11-15 Revised after [the first design review](../../../.orchestrate/evidence/REVIEW-ENGINE/design-review.md) (one Must
  Fix). M3.3 no longer runs the rule engine, which `REPO-RULES` M1 builds: it searches the cooker's manifest and
  sources, so M3 keeps no dependency and can follow M2 at once. The design says which deferred-publication state
  the engine keeps when the game-authored capture goes.

- 2026-11-16 Planner: the dependency M3 is blocked on, a shared exact-images run that covers its merged commit,
  is planned as `T2-CAPTURE` M3, which owns the capture that dropped frames. No item or `depends_on` changes
  here, since a run can pass before then. [Ruling](../ARCHITECTURE.md#ruling-on-a-capture-that-drops-frames).

- 2026-11-24 M6 design review, workspace timing. M6.1 now uses the default workspace build with a focused
  nextest filter. Its acceptance requires a per-test timing record under 6 s alone, the slow-case cutoff from
  the planning request, and a first-attempt pass under ordinary builder load within the existing 10 s limit.
  About 2 s remains the planning target. [Review](../../../.orchestrate/evidence/REVIEW-ENGINE/design-review.md).
- 2026-11-24 M6 design review, rollback. The design and M6.1 require complete authority comparisons immediately
  before and after each of the kernel, Resolve and corrected-replay refusals in the compact case. The final
  complete authority and published-page comparisons against the straight corrected run remain required.
