# HOST log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/HOST/LOG.md`).

- 2026-11-24 Fixed the WP5 review findings. The display override parser returns a matchable error
  and V1 still emits the same invalid-input diagnostic. On the Mac, the shape check, associated error
  bound, parser regression and V1 rejection passed. [Review-fix evidence](../../../.orchestrate/evidence/HOST/WP5/review-fix/README.md)

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). U5 → WP6. Headings only.
- 2026-12-20 Planned WP6 after PLAY-REVIEW WP1. The report distinguishes the last durable world commit
  from the tick shown by the submitted frame. Checks cover an interrupted write, loss during recovery,
  private data and the cost of the writer.
- 2026-12-21 Planned WP7 ahead of WP6, on the lead's task ("Plan one small work package that makes the
  main-branch check `exact-images` give the same verdict every run for the Chrome sets, so main stops going red
  on a capture that is correct"). A `mode=fixed` Chrome capture commits every due tick without the 2 ms real-time
  slice, while browser play, realtime capture and iPhone keep it and exact references stay unchanged.
  [Diagnosis and replay](../../../.orchestrate/evidence/BASELINE-GUARD/fixed-capture-stall/handoff.md).
- 2026-12-21 Built WP7 (`6c66381cf`). Added `ClockedWorld::clear_tick_work_slice`, `GameSetup::fixed_capture`
  (default `false`) and `WorldDriver::enable_fixed_capture`, and wired `examples/v1-game/web/capture.mjs` to pass
  `mode === 'fixed'` to `create_route_game` before stepping any frames; browser play, `mode=realtime` capture and
  iPhone keep the 2 ms slice and `ClockConfig`'s 4-tick/8-tick limits. Verified the zero-slice CPU boundary test
  (WP7.1), `./dev check`, the exact-baseline guard and Chrome comparator refusal tests (WP7.4), and a clean
  Chrome `fixed` `day` `scene-linear` capture passing all 481 unchanged digest records (WP7.3).
  [Evidence](../../../.orchestrate/evidence/HOST/WP7/README.md).
