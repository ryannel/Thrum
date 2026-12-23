# APPLE-PRESENTATION log

Recent entries only; full history lives in Git (`git log -p -- docs/plans/APPLE-PRESENTATION/LOG.md`).

- 2026-12-15 Planner: unblocked WP29 (`needs_dependency` on `WP29.3` `archive-faults`, where `ATMOSPHERE` WP16's `prepare_governed_cube` lacks a `DeviceSite` bind-group-layout
  stage key for `"atmosphere governed specular prefilter"`). Planned `ATMOSPHERE` WP31 immediately after running `ATMOSPHERE` WP29 and added `ATMOSPHERE:WP31` to WP29's
  `depends_on`, keeping `67340f34e714` (`build/apple-presentation`) linked in `PLAN.md` for reuse once `ATMOSPHERE` WP31 lands.
  [Builder handoff](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP29-handoff.md)
- 2026-12-16 WP29: an archived pipeline creation that fails under `Policy::Fallback` or `Policy::Repair` is retried without
  the archive and without reading Metal's error text, and `Policy::Repair` adds the pipeline only after the retry succeeds
  (`vendor/wgpu-hal-30.0.1/src/metal/archive.rs` and its patch). `pipeline_archive.rs` proves omitted render and compute
  pipelines under strict, fallback, repair and a fresh strict process. WP29.1 to WP29.3 pass on `mac-metal` at `d49111269`.
  [Evidence](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP29/README.md) ·
  [the entry in full](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP29/log-2026-12-16.md)
- 2026-12-20 Planner, from the owner's words of that day ("Let's get GI in now and just start fleshing out and polishing up Thrum"): [ruling 5 of track 14](../ARCHITECTURE.md#seam-rulings-for-track-14) places `POST-PROCESS`'s camera chain between this module's reconstruction and the display pass, and adds a scene-luminance meter that writes the view's one exposure sample through the exposure resolve (C07 gained the lines). Reconstruction, the frame contract, the exposure sample's retention and reset, the EDR transform, the governor and every history rule are unchanged, and the chain enters no history. `POST-PROCESS` WP4 edits the exposure resolve and is held. No work package or item of this module changed. [The chain](../POST-PROCESS/DESIGN.md#the-chain-and-its-order)
- 2026-12-20 Planner: the 16 December entry for WP29 was cut to a few lines, with its full text kept in [the evidence folder](../../../.orchestrate/evidence/APPLE-PRESENTATION/WP29/log-2026-12-16.md). Nothing it recorded changed.

- 2026-12-20 Owner, via the lead, “Ok fold this all into the orchestrator plan” (track 15, decisions 10–13). D8 → WP31. Headings only.
