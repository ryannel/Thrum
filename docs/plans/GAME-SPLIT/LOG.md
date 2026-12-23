# GAME-SPLIT log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/GAME-SPLIT/LOG.md`).

- 2026-12-09 Planner, diagnosis of WP4 after its first failed review. The plan was at fault: WP4.3's check runs
  `check --exit`, which fails on the exit baseline `SHOWCASE` WP8 left, and its ask wanted that file unchanged.
  Ruling: WP4 refreshes the first-check grids once by the launcher's refresh
  ([design](DESIGN.md#the-first-check-grids)). WP4.1, WP4.3 and WP4.5 are written again, each with a closed
  statement. [Each item's history](../../../.orchestrate/evidence/GAME-SPLIT/WP4-diagnosis.md)
- 2026-12-09 Planner, after the design review that asked for changes (one Must Fix). WP4.3's ask named the keys
  the first builder's shortened refresh wrote (`builds`, `run`, `refresh_cause`), not what `SHOWCASE` WP5.5's
  launcher refresh writes. The ask and [the design](DESIGN.md#the-first-check-grids) now say the file differs
  from WP8's only in `grids` and one added `refresh` object, and that the refresh is the old launcher's own
  function. Both suggestions taken: WP5 also waits for `ENVIRONMENT` WP2 and `TERRAIN` WP2, whose open checks
  name `examples/v1-game`, and WP5.1's ask points at the ruling on relocated references.
- 2026-12-09 WP4 fix round: stripped `VEGETATION`/`TERRAIN` proving rigs and gated capture hooks behind `exit-capture`
  in `/Users/ryannel/Workspace/thrum-games` (`f3d0ae0`, single root commit, no remote), restored `exit-baseline.json`
  from `1bd3b08c8` (`bb5ede475ab1…7d30`) and ran the exact `SHOWCASE` WP5.5 `refresh_exit_baseline` (`1a55274ce07d…39a9`),
  removed `_FROZEN_EXIT_ROWS` and restored proving-ground commands in `scripts/run_v1_showcase.py`, and forwarded
  `THRUM_GAME_REVISION`/`THRUM_ENGINE_REVISION` in `scripts/game_gate.py`. Re-verified WP4.1–WP4.7;
  [WP4 evidence](../../../.orchestrate/evidence/GAME-SPLIT/WP4/README.md).
- 2026-12-09 WP4 review-2 fixes: ported the real 4-arm `Direct` exit culling equivalence oracle (`exit_culling_gpu.rs`,
  `web/route.html` capture-only, `check_v1_browser.mjs` `moving-route`) to `/Users/ryannel/Workspace/thrum-games`
  (`59c1727`, verified `culling --exit` on `mac-metal` and `chrome-webgpu`), restored `THRESHOLDS` and removed dead
  `args.exit` branches in `scripts/run_v1_showcase.py`, restored `cargo check` (exit 6 on compile failure) + cache
  pruning in `scripts/game_gate.py` with guard test in `scripts/test_game_gate.py`, and added non-Git digest fallback
  in `showcase_motion.py`. [WP4 evidence](../../../.orchestrate/evidence/GAME-SPLIT/WP4/README.md).
- 2026-12-20 The owner, in chat, about the `thrum-*` folders in `/Users/ryannel/Workspace`: "If these still need
  to exist can we move them to a containing folder so my workspace stays clean?", then "Yes, clean it up".
  [REPO-RULES WP7](../REPO-RULES/DESIGN.md#one-folder-for-what-sits-outside-the-checkout-wp7) moves the games repository to
  `/Users/ryannel/Workspace/thrum-projects/thrum-games` and changes where the game gate looks. The design's
  request, end state and mechanism 1 give the new place. No item of this module changed: the games repository's
  manifests keep `../../thrum/crates/…`, which resolve in the gate's folder of links and no longer beside the
  repository itself.
