# MESH-SHADING log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/MESH-SHADING/LOG.md`).

- 2026-11-18 M2 review fixes add a grazing-Sun valley case on Apple M3 Max Metal. Production
  casters match, and the one-sided and wrong-transform controls fail. The paired cost record
  also counts resident cooked draw resources and reports recorded Sun-map draws.
  [Target results](../../../.orchestrate/evidence/MESH-SHADING/M2.md).
- 2026-11-21 Handed over by the planner that diagnosed `DEAD-CODE` M2, for this module's next planner. `.config/long-tests.txt` lists the game's `mesh_stage_gpu` as not-run with this module as its owner (`GATE-TIME` M6, at `8d3180963`). Run whole under `cargo test`, 4 to 6 of its 10 `metal::` tests fail, a different set each run: a buffer or pipeline "is invalid", or `WrongSubmissionIndex` in `support.rs` `read_buffer`. With `--test-threads=1` all pass, so the tests share state, and the binary runs in no tier. `DEAD-CODE` M2.5 and M6.5 run it one test at a time, only to show their own edits broke nothing.
  No milestone here owns the fix yet. The line moves to a feature line when the shared state has been named and fixed and the binary passes whole under `cargo test`; one pass is weak evidence, since the failing set changed each run. The builder that fixes it moves the line, and this log records the cause. A pass after `GATE-TIME` M8 is not that evidence: `./dev long-tests` keeps `cargo test`, and a pass with each test in a process of its own would only show the state is shared inside one process.
- 2026-12-08 WP3 implemented Track 5 ruling 12 (`DeviceCapabilities::with_preferred_recipe` and `recipe_preference_declined`), wired the valley's `THRUM_MESH_STAGES=on` opt-in setting and Mac window selection reporting, and added public documentation (`docs/MESH-STAGES.md`) and the `mesh_shading` row in `docs/design/maturity.json`. Verified on Apple M3 Max (30 GPU cores, 36.0 GiB, macOS 26.6.2): all 5 Mac window opt-in/fallback/retry cases (`WP3.2`), paired AppleTile valley timing under shared load (`WP3.1`, showing `+2.018 ms` / `+35.8%` separated timed-pass span cost at `1920×1080` driven by the 20 Sun map passes and no separated CPU difference), triangle culling shares and entity expectation (`WP3.4`), and final-build fixed/realtime visual inspection (`WP3.3`). [WP3 opt-in record](../../../.orchestrate/evidence/MESH-SHADING/WP3/README.md).
- 2026-12-13 From the lead, 13 December 2026, on the code review of 12 December: "The outcome is work packages that fix the must-fix tier, in the modules that own the code, placed ahead of those modules' unfinished feature work." Planned WP4 for finding GR2-6 ([track 12](../ARCHITECTURE.md#track-12-the-code-review-of-12-december)): the `mesh_stage_gpu` device cases, in no tier since
  20 November, run whole in one process again with the state they shared found and fixed, and their line in the
  main-tier list becomes a feature line. `GATE-TIME` WP47 names this work package on that line.
- 2026-12-13 WP4 (GR2-6). Four cases on the M3 Max hit `TimestampQuerySetsExhausted` at
  `support.rs:419,436`. The tests exhausted Metal's 32 timestamp query sets per process by timing every
  device. Only `selection` and `shadows_off` need timings. The others now use `Gpu::untimed`.
  Five consecutive whole runs passed all ten cases, including two timed devices in `shadows_off`.
  The main tier runs them together and leaves five valley measurements ignored. November's device loss
  likely had the same cause. APPLE-PRESENTATION WP16 already guards the engine in `timing/query_sets.rs`
  with `the_33rd_across_two_devices_is_refused_and_both_survive`.
  [WP4 record](../../../.orchestrate/evidence/MESH-SHADING/WP4/README.md).
