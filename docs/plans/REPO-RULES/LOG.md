# REPO-RULES log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/REPO-RULES/LOG.md`).

- 2026-12-13 Registered WP6's `layering` rule with 60 frame runtime references and one presenter reference.
  The graph and pass timing each counted zero. WP6.1 passed on the Apple M3 Max, including fixtures for
  imports, direct paths, count reductions and test-only modules. [Proof](../../../.orchestrate/evidence/REPO-RULES/WP6/README.md).
- 2026-12-20 The owner, in chat, about dozens of `thrum-*` folders in `/Users/ryannel/Workspace`: "If these still
  need to exist can we move them to a containing folder so my workspace stays clean?", then "Yes, clean it up".
  Planned WP7 ahead of WP3 for `thrum-games` and `thrum-evidence-store`
  ([design](DESIGN.md#one-folder-for-what-sits-outside-the-checkout-wp7)). The manifest's `store` values and two
  other designs keep the old path. [What planning found](../../../.orchestrate/evidence/REPO-RULES/WP7-plan/README.md).
- 2026-12-20 WP7 moved `thrum-games` and the `thrum-evidence-store` link into `thrum-projects` with one `mv`
  each. `scripts/thrum_projects.py` names the folder once; the game gate, the store and the display audit
  (through the gate's lookup) read it, with no fallback to the old places. The games repository's `README.md`
  now links `../../thrum` (its commit `0d38aaa`). Verified on the M3 Max with neither variable set: WP7.1 and
  WP7.2's checks, the audit row at the new place, and a new gate test that a folder at the old place exits 3.
  Not verified: other open checkouts see the old places until they take `main`.
  [Proof](../../../.orchestrate/evidence/REPO-RULES/WP7/).
- 2026-12-21 Removed the assumption deferring a fix for a stalled browser tick in a fixed Chrome capture, on the
  lead's task ("Plan one small work package that makes the main-branch check `exact-images` give the same verdict
  every run for the Chrome sets, so main stops going red on a capture that is correct"). Proofs now run once on
  main, and `HOST` WP7 plans the fix under [the amended ruling](../ARCHITECTURE.md#a-fixed-capture-that-stalls).

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP3 no longer depends on GATE-TIME WP5, which the owner dropped. Its items never read that record, so none changed.
  WP3 updates the contributor guide's paths itself, as WP3.6 says.
