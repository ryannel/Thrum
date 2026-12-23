# RAY-TRACING log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/RAY-TRACING/LOG.md`).

- 2026-12-19 WP6 fifth round, WP6.3 record. The review found WP6.3's record missing for the `cf5ec57d0` session.
  Written from that session's frames and reports with no code change or recapture: every report reads Apple tile,
  `Traced` with the penumbra, lamps off and screen-space occlusion from the launch line alone, and WP3.2, WP4.2,
  WP4.3 and WP4.4 (balloon) pass by eye on native frames. Rest-frame differences of 1–8 levels are suspected, not
  measured, to be screen-space occlusion noise.
  [WP6.3](../../../.orchestrate/evidence/RAY-TRACING/WP6/captures/README.md)
- 2026-12-19 `ray_quality_knobs_gpu` flake on main (bind groups 79 against a baseline of 75 at "Sun penumbra" 0).
  Established (probe, [log](../../../.orchestrate/evidence/RAY-TRACING/WP6/knobs-flake/probe3.log)): the test's
  first use of frame slot 1 adds four bind groups, its target's ray light groups built on first render. Warm-up
  frame 2 reached slot 1 only while slot 0's timing readback was unresolved, so a quick readback moved that first
  use into the knob loop. The test now drives its first two warm frames back to back, asserts both slots rendered,
  and polls until both are free before its baseline; six locked runs pass. No engine code changed.
- 2026-12-19 Owner via the lead, in the lead's words: "The owner wants the maturity ledger, docs/design/maturity.json, brought up to date with what has shipped ... Compare the ledger with the records of Done work packages and the code on main ... claim nothing that a record does not prove. Where a capability's status can only be settled by a measurement or a sitting, plan that as a work package in the owning module instead of guessing."
  - WP7 and WP9 had no entry and are now under `work_package_records`. `RAY_TRACING_WP4` no longer says the exact-image gate awaits integration: WP4 passed review on 25 November. WP1 to WP6, WP8 and WP10 were already described by their landings and are unchanged. No work package or item of this module changed.
- 2026-12-20 User, in chat: "I think we're post V1 already. Let's get GI in now and just start fleshing out and polishing up Thrum." Planner: `LIGHTING`'s probe volume is lit by rays, so this module gains WP11, a compute tracer that answers a module's batch of rays where the device has no ray queries, Chrome included, with the same radiance at a hit and tests that hold both providers equal. No per-pixel effect resolves to it. Under [ruling 2 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14) `LIGHTING` WP2 changes the hit's indirect term to the scene's composed query by position; in a scene without probes a hit returns the bytes it did. No Done work package or item changed. [Design](DESIGN.md#the-compute-tracer-wp11)
- 2026-12-20 Planner: the plan was over its length, so the Done WP10, WP8, WP9 and WP6 shrink to a heading and a review link, as the others have; their builder notes stay in the design, the reviews and `WP6-handoff.md`. The assumption "Global illumination is not planned" is answered by the owner's words above and now points at `LIGHTING`.
