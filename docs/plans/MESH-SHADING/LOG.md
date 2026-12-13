# MESH-SHADING log

- 2026-11-17 Owner: "Just do ray tracing and mesh shaders on mac, let's leave PC for now."
- 2026-11-17 Planned from the lead's task, quoted in [RAY-TRACING's design](../RAY-TRACING/DESIGN.md#the-request).
  Three milestones: one cooked mesh through the object and mesh stages, the valley's cooked meshes in the main
  view and the Sun's shadow maps, and the paired record with promotion, which waits for `SHOWCASE` M8. Entities
  are left until that record shows whether the stages are faster on this GPU.
  [The planning probe](../../../.orchestrate/evidence/RAY-TRACING/planning-probe/README.md) showed that wgpu 30.0.1 runs both
  stages on this Mac. The design review is owed.
- 2026-11-18 [The design review](../../../.orchestrate/evidence/MESH-SHADING/design-review.md) asked for changes: five Must Fix.
  Resolved in the design and items. (1) The default is keyed to the measured adapter, the Apple recipe and map
  shadows, and the window's own request is never refused (M3.3). (2) A material reload is one candidate for the
  indexed and the stage pipeline (M1.7; M1.5 allows its off-frame preparation). (3) Each Sun map is compared
  with the existing caster at a low Sun (M2.3). (4) Eligibility is decided for each mesh at staging and at
  publication, by storage-binding and dispatch limits (M1.6, M2.5). (5) The promotion rule names its two
  figures, the median and the spread, and the sitting precedes the items that read it (M3.1, M3.2). The
  suggestion was taken: triangles rejected, terrain apart (M2.7, M3.5). Items were renumbered.
- 2026-11-18 Human, 17 November: "Ok let's lower the bar." Applied here. The measured parity record and the item
  held to it (old M1.3, M1.4) became one contract comparison at a tolerance the test states (M1.3). The cost
  record's reviewer question was dropped (M2.7), and the final-build inspection runs only if the path is
  promoted (M3.4). Meshlet storage follows the scene's resolved path, not the device. The design review is owed.
- 2026-11-18 [The second design review](../../../.orchestrate/evidence/MESH-SHADING/design-review.md) asked for changes: four
  Must Fix. The lead: "prefer the simplest promotion rule that holds: an explicit, recorded per-device opt-in
  with a measured paired timing as a tripwire is acceptable". Nothing is promoted now: the stages are an
  opt-in, and the pair is a tripwire. M2 gained M2.8 and M3's items were rewritten.
  [What changed, finding by finding](../../../.orchestrate/evidence/MESH-SHADING/design-review-2-resolution.md). The design
  review is owed.
- 2026-11-18 [The third design review](../../../.orchestrate/evidence/MESH-SHADING/design-review.md) asked for changes: two
  Must Fix. The lead: "take the smallest fix that removes each defect: an explicit portable recipe must stay on
  the portable path; for the frame timing, either measure the whole command-buffer GPU span or label the number
  as the pass interval it is." `MeshStages` is met only on Apple tile, and the GPU figure is named the
  timed-pass span. [What changed, finding by finding](../../../.orchestrate/evidence/MESH-SHADING/design-review-3-resolution.md).
  The design review is owed.
- 2026-11-18 The M1 builder verified opt-in Apple tile forward mesh stages on Apple M3 Max Metal. The proof
  exercised admission, culling, the submitted frame contract, fallback, material installation and upload budgets.
  The shared `exact-images` check runs after integration. [Metal results and images](../../../.orchestrate/evidence/MESH-SHADING/M1.md).
- 2026-11-18 M1 review fixes passed on M3 Max Metal. The GPU gate shares registry creation with the native hosts,
  the cull compares all six planes with nonzero crossing and rejection witnesses, and a prepared secondary
  slot starts cooked compute only in the frame that requests it. [Repair evidence](../../../.orchestrate/evidence/MESH-SHADING/M1.md).
- 2026-11-18 M2 runs the valley and all three Sun maps through opt-in mesh stages on M3 Max Metal.
  The forward binding uses the existing packed view through a stage-only group to work around wgpu 30
  Metal's mixed-stage binding defect. Target proofs cover culling, shadow depth, publication and device
  replacement. The paired timing records load and the repeated CPU tripwire investigation.
  [Target results and captures](../../../.orchestrate/evidence/MESH-SHADING/M2.md).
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
- 2026-12-13 WP4 (GR2-6). The state the `metal::` cases shared is Metal's per-process pool of 32 timestamp
  counter sample buffers, one per wgpu timestamp query set, shared by every wgpu device in the process
  ([APPLE-PRESENTATION's measurement](../APPLE-PRESENTATION/DESIGN.md#timestamp-query-sets-and-metals-limit-wp16)).
  Verified on main (`dac9f35f4`, Apple M3 Max): run whole, 4 of 10 failed with the engine's typed refusal
  `TimestampQuerySetsExhausted` at `support.rs` 419 (`set_scene_contribution`, "scene timings") and 436
  (`enable_submitted_capture_from`, "copy timing prepare"), the lines the plan names for `93c996a17`. A timed host
  with the colour tap holds four (`GpuTimings::for_slots`, one per frame slot; `CopyTiming::prepare`, one per
  staging slot), briefly six while it replaces its slots, and the ten cases held about twenty hosts at once.
  The fault was the tests': every case opened timed devices though only `selection`'s secondary-view part and
  `shadows_off` read GPU time. The fix, in the test support only: `Gpu::untimed` opens devices without timestamp
  features for the other cases, so their hosts take no place; the timed ones stay well inside 32. `shadows_off`
  now draws its two timed renderers on two wgpu devices in one process and compares their bytes and timings, in
  one case. The wall-clock waits of 10 and 20 s became the project's `Pending` hang guard: after a rebuild a cold
  Metal shader cache made concurrent material compiles take 9.5 s, and `prepared` once missed the 10 s
  deadline; the next whole runs compiled in under 20 ms. The binary is a feature line of `.config/long-tests.txt`
  and its ten cases are `feature:v1-game:draw-probe` rows in the device-case inventory; the five `valley::` cases
  stay ignored measurements. Probably true, not rerun: the 20 November symptoms (an "invalid" buffer or pipeline,
  `WrongSubmissionIndex`) were wgpu-core losing the device on the 33rd buffer, as APPLE-PRESENTATION's design
  describes. That fault was the engine's, and `APPLE-PRESENTATION` WP16 fixed it on 25 November (admission at
  `thrum-render`'s one timestamp call site, held by `timestamp_budget`'s
  `the_33rd_across_two_devices_is_refused_and_both_survive`). Two renderers in one game process hold 8 of 32, and
  since WP16 a renderer the pool cannot take fails its own preparation and leaves every other device intact.
  [WP4 record](../../../.orchestrate/evidence/MESH-SHADING/WP4/README.md).
