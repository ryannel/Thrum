# SHOWCASE log

- 2026-11-07 Before the loop, a Claude session built the local launch and the six-stop review route as milestones
  M1 to M4 under [the route decision](../../design/decisions/G7-SHOWCASE-ROUTE.md). Their plan and log are kept in
  [the route slice record](../../../.orchestrate/evidence/SHOWCASE/ROUTE-SLICE-RECORD.md).
- 2026-11-13 Planned from the lead's task (row 13 of the module list); no words of the owner's were passed on, so
  the design quotes the brief. Milestones M5 to M8 take what the route decision listed as still owed for final G7
  and the brief in the module list, which this plan replaces.
- 2026-11-13 Planner's findings. The valley's 10,000 entities are grid cubes about 240 m under the lookout, so the
  representative scene has never been seen in the showcase; populating it is M5. The tick page carries no
  orientation, so movers only translate. `CULLING` M2's measured field predicts about 5 ms of GPU time for 10,000
  mesh entities, so M5 sizes its meshes from a sweep before making them.
- 2026-11-13 Planner's decisions. The exit scene is a third game content and the valley's source root is left
  alone, so no exact baseline moves. One exit configuration file says how each row runs, and the game reports what
  it resolved. The route check gains a no-entities control. The task named the last milestone of modules 1 to 10
  and 12 as the need; M5 and M6 wait only on `CONTENT-LOOP:M2` and `CULLING:M3`, and M7 carries the rest.
- 2026-11-13 `APPLE-PRESENTATION` M4 to M11 have no done-when entries, and a `depends_on` on a milestone that does
  not exist makes the module invalid. M7 lists `APPLE-PRESENTATION:M3` and carries M7.1, a check of the record
  files that fails until M11 exists and is Done. The plan run that migrates M4 to M11 adds
  `APPLE-PRESENTATION:M11` to M7's `depends_on`.
- 2026-11-13 Researched: Horizon Zero Dawn's density-map placement (van Muijden, GDC 2017, slides summary) and
  frame-time capture practice (NVIDIA FrameView guide). Checks: the done-when file passes the loop's validator;
  every check parses as shell; the launcher, browser-case, cargo and record-file checks were run and fail as they
  should before the work exists. The verifier and the GPU checks were not dry-run, because the GPU is shared.
- 2026-11-13 The design has not been reviewed. No builder starts until a design review returns Design Approved.
- 2026-11-14 Dependency audit ([the dependency audit](../../../.orchestrate/evidence/dependency-audit-2026-11-14/README.md)). M7 no longer waits for `PLATFORM-RUNTIME-MAC:M3` and `CREATOR:M3`,
  which it builds nothing on; M8 waits for them. M7.1 asked for every milestone of modules 1 to 10 and 12,
  which had come to include `ATMOSPHERE`'s track-2 M7 and M8, and its check read `ACCEPTED.json`, which the
  script no longer writes. M7.1 now names the five milestones M7 builds on, a new M8.12 names the eleven the
  exit rests on, and both read `RECORD.json`. Both checks were run and fail, as they should until those
  milestones are Done. The design is unchanged.
- 2026-11-14 M7 now waits for `APPLE-PRESENTATION:M11`, which has a done-when entry from today, in place of the
  stand-in `APPLE-PRESENTATION:M3`. M7.1 is unchanged. The design is unchanged.
- 2026-11-18 Built M5's exit scene with 10,000 entities, 1,500 closed-loop drifts and a content-pinned
  flythrough. Verified layout regeneration, terrain contact and clearance, replay equality, an hour of
  drift, Metal culling and the Chrome pause. Inspected both targets' submitted stills and real-time motion.
  The 48-triangle tier was the lightest measured. No measured tier met both Mac recipes' interval.
  The integrated exact-image run remains the lead's gate. [Evidence](../../../.orchestrate/evidence/SHOWCASE/M5.md)
- 2026-11-18 Followed up on M5.8 and M5.9 by removing optional pass timing from the exit motion
  captures, bounding Chrome upload work away from the rendering callback, and recording native
  world overload recovery. The six refreshed Chrome stops match the retained bytes. Complete
  captures still show intermittent submission gaps under shared load.
  [Motion diagnostics](../../../.orchestrate/evidence/SHOWCASE/M5-motion-diagnostics.md)
- 2026-11-18 Re-planned M5 for the lead's task, which answers its `needs_dependency` block. The shadow strip at committed
  ticks 233 to 234 is `ATMOSPHERE`'s, planned there as M10, and M5 now waits for `ATMOSPHERE:M10`. The lead, on the
  whole-frame gaps: "treat them as a tripwire record labelled with load, not a gate. Rewrite M5.8/M5.9 so they don't block
  on host scheduling noise." M5.8 and M5.9 are written again to judge motion tick by tick from `fixed` captures of every
  tick, and M5.11 is new: the real-time takes as a tripwire record. The design gains
  [Motion on a shared machine](DESIGN.md#motion-on-a-shared-machine). Changing two items clears M5's proof, so its
  builder claims M5.1 to M5.7 and M5.10 again from the evidence the first review passed. Not yet design-reviewed.
- 2026-11-18 Revised for [the design review](../../../.orchestrate/evidence/SHOWCASE/design-review.md) of `e289340c01cb`, 4 Must Fix.
  MF1: M5.8's Mac sequence comes from the native route recorder, extended to keep windows of consecutive ticks,
  with the strip judged at phase 0.9999 too; M5.9 reads Chrome's source ticks. MF2: the exit baseline is replaced
  by a refresh that keeps identity and thresholds (M5.5), since `--save-baseline` refuses an existing file.
  MF3: M5.11's record carries a digest of the build and route inputs, which the check recomputes and `reads`
  lists. MF4: M7.9 and M7.10 may list a late frame as unresolved under load, and the new M8.13 answers it.
- 2026-11-18 Same revision, the review's Suggestions. Taken: the three-row comparison's encoding and headroom are
  named (S1); stale text is gone (M11 unplanned, M8's item range, the verifier before `land`, per-run sandbox
  approvals). Taken in part: day-cycle storage is an open question M8's builder answers with T2's storage record
  (S2), because no sweep exists to measure. The plan's step lists became notes and its stop rules moved to the
  design as [Limits for every milestone](DESIGN.md#limits-for-every-work-package). Not yet design-reviewed.
- 2026-11-18 Revised for the second round of [the design review](../../../.orchestrate/evidence/SHOWCASE/design-review.md), of
  `571cd10a31d6`, 1 Must Fix. MF3: M5.11's digest and `reads` now also cover `scripts/`, whole, and `.cargo/`, so a
  change to a capture script alone (`4ffb33052`, the receiver's limit) makes the old record fail and its pass is
  not reused. Suggestion taken: M5.9 discounts only the size of the step after a deferred Chrome tick, and still
  judges a mover or prop missing or changed in those frames. Not yet design-reviewed.
- 2026-11-18 Rechecked exit layout, authoritative replay, grounded scatter, cooked-row counts and Chrome pause.
  Fixed Metal and Chrome takes showed continuous drift in the inspected windows, and the old tick-234 strip was
  absent at both phases. Refreshed the exit grids for ATMOSPHERE M10's terrain-horizon shadow correction with the
  calibrated identity and thresholds. Baseline SHA-256 changed from
  `b7ef2ce595cafc0379e326b2b71def0f3ab8992055552dd9d85e2c4dd2676d8f` to
  `e7a63b2de2a200c2f0b714f8a9920c2749518c6282cb9b4f48b9446e0e5d5854`.
  The six real-time arms are recorded under load. [Evidence](../../../.orchestrate/evidence/SHOWCASE/M5.md)
- 2026-11-18 Retook all six real-time arms from clean revision `6ad433e05` with MESH-SHADING
  and WATERS integrated. The same build reproduced all retained fixed route images and both
  sets of six stops byte for byte. Exit parity passed.
  [Evidence](../../../.orchestrate/evidence/SHOWCASE/M5.md)
- 2026-11-18 Restored the authored half tick after the Chrome fixed capture's opening hold.
  The recorder checks the submitted phase across the active route. The retake kept 1,351
  half-tick route frames with no deferrals, reproduced both sets of stops, and passed parity.
  Retook all six real-time arms on the same clean build. [Evidence](../../../.orchestrate/evidence/SHOWCASE/M5.md#chrome-fixed-motion)
- 2026-11-19 Added M9, between M6 and M7, for `ATMOSPHERE` M6's block: "Assign the shipped valley fix and authorize the
  affected APPLE-TILE exact-reference refresh." Read from the generator, not from a run: the mesh has one 20 m strip across
  the lookout's rim whose far normals turn 33 degrees to the west, which is the bright band at sunset; and at 6.1 h the east
  ridge hides the Sun from the props ([proof](../../../.orchestrate/evidence/SHOWCASE/design-proof/lookout-rim.md)). M9 resolves the rim in
  the mesh, moves the sunrise stop's hour, and refreshes every baseline the terrain moves, under
  [the ruling](../ARCHITECTURE.md#ruling-on-the-valley-fix). No item of M5 to M8 changed. The design has not been reviewed
  since this change.
- 2026-11-19 Design review of M9 asked for four changes; all resolved, in M9 and one question of M8.8. M9.8 and M9.9
  run M6's two equality commands on the changed exit root, and M8.8 asks that the exit record cite receipts of the root
  that ships. Each diagnostic control is drawn at its stop's preset hour, the sunrise one at the revised hour. The bare
  valley's canonical check fails unless it compared its baseline. M9.6 names the refresh it expects, and the "only
  the pin" rule moved to the six route files, as M9.7. Took both suggestions: M9.4 and M9.5 hold `chrome`, and
  the motion overview says Chrome can defer a tick.
- 2026-11-19 Second design review of M9 asked for one change: M9.7 listed six route files, and M6 ships a seventh,
  `exit-fast-yaw.json`, pinned to the exit root. M9.7 now covers every route file that names an old root at M9's
  starting commit, by rule, with a check that no route file names either old root. M9.8's question about M6's
  receipts no longer assumes they are in git, since evidence moved to the working folder that day.
- 2026-11-19 Ran the existing exact comparisons on the populated exit. Both Metal recipes
  passed 1,351 frames and Chrome passed all six checkpoints. Two 1080p runs per Metal recipe
  favor Frustum in cover and in the open under shared load. The evidence includes default-mode
  motion on both targets. Exact baselines use the shared main check.
  [Evidence](../../../.orchestrate/evidence/SHOWCASE/M6.md)
- 2026-11-19 Diagnosed the exit Metal oracle timeout. Four prepared worlds
  used 32.8 GB in one process. The same fixed route now runs in one fresh
  process per mode, using a lossless Direct stream for byte equality and
  retaining every submitted tick and every Sun-caster timing witness.
  [Evidence](../../../.orchestrate/evidence/SHOWCASE/M6.md#metal-equality)

- 2026-11-20 M9 resolved the lookout rim with dedicated top and face normals and moved sunrise to 6.32 h. The 10,000-entity layout and seven route pins follow the changed terrain. The far crest and west ridge shadow crossing remain for ATMOSPHERE M6. [Target evidence](../../../.orchestrate/evidence/SHOWCASE/M9/README.md).
  Route baseline SHA-256 before → after, recalibrated for the new cooked roots and 6.32 h preset. Bare valley `04f30aa9b1e8750c661152a99aebac9d1597336f57612bbc0fcacbe614e9fe30` → `a169c78c3f0ebee0fb2f3d42d0e57de701fed5645a53dbfb4ff7d184943e05ee` at thresholds `[1.0, 1.0, 1.0]`. Exit scene `e7a63b2de2a200c2f0b714f8a9920c2749518c6282cb9b4f48b9446e0e5d5854` → `06d7a29f867865d2680addd79095ef9e66003b3e689809410d1cc48df2722b38` at thresholds `[1.0, 1.0, 1.0]`.
  The resolved lookout rim changes the terrain drawn by the registered sets. All five registered sets moved (apple-tile-native, chrome-day-sdr, chrome-day-scene-linear, chrome-night-sdr, chrome-night-scene-linear).
  SHA-256 before → after, all native paths relative to `examples/v1-game/tests/fixtures/exact-images/native/` and Chrome names from the registry.
  `sdr-1/approach.png` `ac493b87a796e9b173c43ec07b9e70270fccda015758cbc7a677103f70c649e2` → `1946ee6a2ac3a879850c92c0a439fbf830dd18bfdf3f2ba56c5859aef2aa9506` | `sdr-1/approach.surface-bgra8.gz` `566319b358ea4c640c6ea8718c062d5713b5c9a9469309629841d83b7fe05acf` → `0946edc7a5c34c3c38330c546b0438dec699cdc199748f96b2a1f788b98d9a9d` | `sdr-1/mirror-light.png` `f7275907cc93742fd9c07485c3dd4b8ed00e28cf1e3d000c167cabce183ac053` → `9a3f08d8fc169349b1f320f22ea4fff8ee388e2ae1acc205ec5ed2ebffd89199` | `sdr-1/mirror-light.surface-bgra8.gz` `2a800c46df666dfd1164386ca4b74e0d29644b339584fddac917ef838b8aa7e7` → `2a2bef0deb3be8bdcd41b7248b3534e037bb19377b8b89d0ef49e35892b0feb6` | `sdr-1/near-plane.png` `fb029c70df1447968575eb241ea39fe5688f54d94a379d9efd19435233ffb463` → `488266a2532964b67d7d1bf469876d20c49bba7345ec46a1fb7a251f4e57e8ed` | `sdr-1/near-plane.surface-bgra8.gz` `0234b7e577e1aaa1bddeec1475a45830b3c535aaf0662f6d66021e07b3914202` → `f451a7e8e8b9db7f54c21cae8c6f52861ac3841b9c9a3469e44dcd91176facb8` | `sdr-1/post-cut.png` `b20f6a5da46909a84ae6a49856965f424e108aebf95d52de3b6cfe09095bd242` → `956a46f9808acb3a458c11a17c795860047d0fe9f794ff43d06edfc7341d7062` | `sdr-1/post-cut.surface-bgra8.gz` `f42a2f567a4a19cf6090b5840f327da4cd53e467760eaf36d49b822e602e843b` → `6d2992b56f96ac0a188da80c446f2bcf37f9d9cad4a6dafe7e53919a8d61159f` | `sdr-1/pre-cut.png` `db59e7f5a99d9062bc7487f56306995aac1c08d4291d7d0365057b5a348f9fdd` → `8d591edd6eda944dd32b45ce4669200de77b51a3491b2afc2686ad78f79d82fc` | `sdr-1/pre-cut.surface-bgra8.gz` `10d4d20e6170a8c2d9e51bc788e753612cf221a39920971635c0033e8fbe2245` → `59eb99f2d3e91fbc9fabfed2e0c404632b4896e9dfc01e5053ff0147e2229278`
  `scene-linear-1/approach.rgba16f.gz` `5c079907b69b5e9637853a5a449b08a6d4ad23986d007718ce9a7c8d40f2b799` → `ed1453aefb0aace9e0ca0b026455ce8377db9c63dea0e803c774f830dfe133fd` | `scene-linear-1/approach.surface-bgra8.gz` `566319b358ea4c640c6ea8718c062d5713b5c9a9469309629841d83b7fe05acf` → `0946edc7a5c34c3c38330c546b0438dec699cdc199748f96b2a1f788b98d9a9d` | `scene-linear-1/mirror-light.rgba16f.gz` `42070fe46e4a1312847c09b70c2c8c388d0f752264e7c64546608c67c41376cf` → `fe6e2e48d8ecbe6e9d03c3dc2cd51ea2823721aff798f962e9272c9a6f51427f` | `scene-linear-1/mirror-light.surface-bgra8.gz` `2a800c46df666dfd1164386ca4b74e0d29644b339584fddac917ef838b8aa7e7` → `2a2bef0deb3be8bdcd41b7248b3534e037bb19377b8b89d0ef49e35892b0feb6` | `scene-linear-1/near-plane.rgba16f.gz` `6faef9402ca53c537fd4a657fe72051680c5633fd48780efb4f6a54024714544` → `6e8c044b54fc3c254122f56ebf22203559e330c85ff530a8e5cd765df08911a9` | `scene-linear-1/near-plane.surface-bgra8.gz` `0234b7e577e1aaa1bddeec1475a45830b3c535aaf0662f6d66021e07b3914202` → `f451a7e8e8b9db7f54c21cae8c6f52861ac3841b9c9a3469e44dcd91176facb8` | `scene-linear-1/post-cut.rgba16f.gz` `abc53a7e084df3834095c085dd5ac3ee87672e123dbe90901eba5ad9a1cb1b5d` → `f0caf5013bd2ca2e22b292cab16040171feea1465561245da308f4dce6fee43d` | `scene-linear-1/post-cut.surface-bgra8.gz` `f42a2f567a4a19cf6090b5840f327da4cd53e467760eaf36d49b822e602e843b` → `6d2992b56f96ac0a188da80c446f2bcf37f9d9cad4a6dafe7e53919a8d61159f` | `scene-linear-1/pre-cut.rgba16f.gz` `b264ccc9d43e92319e2dcfdea4969fc93238012f99cd93d869b1c745fcf8cc4b` → `29f987dec401a89254cb6233c85db2b0c2eb427f239a91ee7e47cfb6514615d6` | `scene-linear-1/pre-cut.surface-bgra8.gz` `10d4d20e6170a8c2d9e51bc788e753612cf221a39920971635c0033e8fbe2245` → `59eb99f2d3e91fbc9fabfed2e0c404632b4896e9dfc01e5053ff0147e2229278`
  `letterbox-bgra8-1/mirror-light-present.png` `e13fda011faecdef92268782f2ed41a8d4f3f2567a99e135df19950e7b888887` → `9418a8a0b8d942d17670a291b52d0563dbc447bccfb8cc9d699c545c56b531ca` | `letterbox-bgra8-1/mirror-light.surface-bgra8.gz` `7068d9f1d27c5ba9b216b06d06ecd4814d619049ec53b23494093e3fbfd66a16` → `1b7849615dd22c2a16782df833a689e6dbc954728950c8a3df04170c7855256a` | `letterbox-bgra8-srgb-1/mirror-light-present.png` `e13fda011faecdef92268782f2ed41a8d4f3f2567a99e135df19950e7b888887` → `9418a8a0b8d942d17670a291b52d0563dbc447bccfb8cc9d699c545c56b531ca` | `letterbox-bgra8-srgb-1/mirror-light.surface-bgra8.gz` `7068d9f1d27c5ba9b216b06d06ecd4814d619049ec53b23494093e3fbfd66a16` → `1b7849615dd22c2a16782df833a689e6dbc954728950c8a3df04170c7855256a` | `sun-sdr/checkpoint-0.png` `b5d35fcc175a3ed91820dfbbed32462e7822efca57d2f59df4a7552876e86d73` → `37951182b40582a636fba0db65d1b0a81ac169c38a4cfd91d73331b0153c6d75` | `sun-linear/checkpoint-0.rgba16f.gz` `52ef00a13e3f3d8512505394066a70e017e5105e013a3e8902b0176b191522dc` → `7e4d9e816d32e4c19221235e491222477817e69a70f451278a477f0adfdbb31b` | `night-sdr/checkpoint-0.png` `3b3db86c2447c7b40d76e4346b95bec6d11f4719d81098c874d5ebe5a6f328a4` → `c918b1ce46739396c676484e89ba846276d391d063bf9d6ff6714bc7978ef63c` | `night-linear/checkpoint-0.rgba16f.gz` `6d9adbde29658767039dae0b9103244b2976c30fc01eaf0ba42c8413100f32c2` → `c170503a4e75f023373f0d3747807703015301ba2a4e6a8bd7ccd8a68549f64d` | `night-sdr-off/checkpoint-0.png` `1a6354f4bb21f8172c5c2ea8d30e06ac58cc4d1f84a73e2865d4db6b0ae07cd6` → `310d19d3d7f228722f78634b0803ee5cadd095eeefa33f13774e63ab6cb65b71` | `night-linear-off/checkpoint-0.rgba16f.gz` `3cc0140363e49d21af9884a7bc7a1102d7ad58d8cdea89338576d2874d9ae28b` → `9f25daa08b386cb7307e35143d8ff87dfbb2f121bd2ca7b92f28f58424858dfb`
  `chrome-day-sdr` `242fa83484a8172c7fc3a750066375ef9d2adeb711e479f3d840bc9322796cda` → `19ea9419d8ebf692647702a3d76f4cbe928edbc65446ff8b1d9fc414578aaccc` | `chrome-day-scene-linear` `f8c372012c07f4d9317115308596e446ac2c1aa0684d1d1759943a958217e128` → `e14c7756bc41b6108485ea3e3d05337eb3c14a9d5b59711326e4ad94e55cd8b7` | `chrome-night-sdr` `ac51d478df8d32137a3dc18ec03eff339e6b51e581d5222eb0d4be5f6e357acb` → `ed49185b614138d97531a4d103fd4a7a3aee05087c56b3744c706c17c4100557` | `chrome-night-scene-linear` `f128068eb114b63ae9c5f89fbb6068b46f5176dee5cd87fe3d5c1415dd94404c` → `94f57fabf1be209376074776ca1cfe9db1254109ae0761382aa484c275c01c0a`

- 2026-11-20 The M9 landing moves the exact references and route and motion check inputs out of the former evidence folder under the lead's relocation ruling. The fixture audit records identical bytes across the move. The registry paths and the native comparison driver's input path follow the files. [Fixture audit](../../../.orchestrate/evidence/SHOWCASE/M9/fixture-relocation.json).

- 2026-11-20 The first post-rebase exit check recorded a 1252 × 704 Chrome backing after responsive extent support landed. The route-check pages hold the original 1280 × 720 backing and viewport used for calibration. [Resize evidence](../../../.orchestrate/evidence/SHOWCASE/M9/exit-responsive-backing-failure.json).

- 2026-11-20 Diagnosed M9 after [its review](../../../.orchestrate/evidence/SHOWCASE/M9-review.md) failed M9.6
  alone. The plan was at fault. M9.6 let the registry change only in `pin` and `refresh` and froze every
  comparison file, and was written before the lead ruled that the references leave `docs/evidence/`. The move
  kept every file's name and bytes and changed only the paths that say where the references are.
  [The module list](../ARCHITECTURE.md#ruling-on-relocated-references) now rules on a relocation, M9.6 is
  written again from its claim, and the design says which paths follow the files. No other item changed.
- 2026-11-20 Planner, from the cleanup review (L8-05): M9.7's check passed when the routes folder was missing. It now fails unless a game's route files exist, and searches them wherever the folder is. The statement and the ask are unchanged. M9 was Not Started.

- 2026-11-20 Reclaimed M9 against the amended M9.6. The Git audit confirmed all 55 reference blobs survived relocation byte-for-byte. Both logs record the 34 regenerated files, and the shared Metal and Chrome verifier passed against the same fixture hashes. [Amended M9.6 proof](../../../.orchestrate/evidence/SHOWCASE/M9/amended/M9.6.md)

- 2026-11-26 Planner, from [`APPLE-PRESENTATION`'s design review](../../../.orchestrate/evidence/APPLE-PRESENTATION/design-review.md)
  (Must Fix 1: the exit could accept WP11 as the last Apple presentation prerequisite). `APPLE-PRESENTATION` WP17,
  the display's full 120 Hz at full screen, is now among the work packages the exit rests on: WP8 depends on it,
  and WP8.12's statement and check list it. WP7 still needs only WP11. The checks of WP7.1 and WP8.12 named
  work packages by ids that no longer exist (`M12`, `M11`, `M3` and others), so neither could pass; they now use
  the `WP` ids. WP7.1's statement is unchanged. WP7 and WP8 were Not Started.
  [What the exit waits for](DESIGN.md#the-exit-record)
- 2026-11-26 Planner, from [a design review](../../../.orchestrate/evidence/SHOWCASE/design-review-8.md) (Must
  Fix 1: WP17 at full screen on the bare valley and WP8.6 on the populated exit in a window could both pass).
  WP8.6 is written again: the Apple recipe row holds the full refresh at full screen over the populated
  flythrough in two takes, with the resolved cooked root, drawable extent, requested rate and presented
  intervals. New WP8.14 keeps the portable flythrough and windowed startup. Took the suggestion on the
  exact-baseline paragraph. WP8 was Not Started.
  [The design section](DESIGN.md#the-full-refresh-at-full-screen-on-the-populated-exit)
- 2026-11-26 Planner, from [the design review](../../../.orchestrate/evidence/SHOWCASE/design-review.md) (Must
  Fix 1: WP8.6 wanted an exception for a one-refresh interval a fraction of a nanosecond over 1/120 s). WP8.6
  and the design now judge by the qualified witness's classification: only a missed refresh, an interval it
  rounds to two or more refresh periods, needs its place, its evidence and no recurrence in the other take.
  Raw intervals stay in the record for diagnosis. WP8.14's item is unchanged. WP8 was Not Started.
  [The rule](DESIGN.md#the-full-refresh-at-full-screen-on-the-populated-exit)

- 2026-11-26 Planner, unblocking WP7 ([handoff](../../../.orchestrate/evidence/SHOWCASE/WP7-handoff.md)).
  The cooked root: `CONTENT-LOOP` WP6, new, reports the drawn publication's manifest hash; WP7 depends on it
  and WP7.1 lists it. The comparison: on the lead's ruling, WP7.5 is written again to hold the rows to the same
  scene and a like look, with per-stop thresholds, an uncalibrated median, a baseline per row and an
  inspection. The builder's proposal to correct MetalFX against TAAU, on `build/showcase`, is not taken up.
  [The cooked root](DESIGN.md#the-exit-configuration-one-file-three-rows-reported-and-not-echoed) ·
  [the rule](DESIGN.md#what-the-three-rows-are-held-to-wp75)
- 2026-11-26 Planner, from [the design review](../../../.orchestrate/evidence/SHOWCASE/design-review.md) (Must
  Fix 1: WP7.5's inspection asked for the Sun or Moon, the sphere and the rock at every stop, and passed a
  shadow absent from all three rows). WP7.5's inspection and statement are written again, stop by stop, from
  the route's cues, and a cue missing from all three rows fails. Took the suggestion: the median is credited
  with broad changes only. Thresholds, controls and the check are unchanged. WP7 was Not Started.
  [What each stop must show](DESIGN.md#what-each-stop-must-show)
- 2026-11-26 WP7 added the exit launch selections, preset and live-content checks, submitted-frame comparison,
  and capture-off frame records. The three-row comparison exceeded the retained thresholds. Applying the fixed
  formula to the measured pair differences would let the night diagnostic through. The existing baseline stays
  in force. [Comparison receipt](../../../.orchestrate/evidence/SHOWCASE/WP7/compare/run.json)
- 2026-11-26 WP7 proposal to `CONTENT-LOOP`. Expose the committed cooked publication's manifest hash with
  the generation already observed by the game. The resident set owns the validated `Head`, but `CookedStats`
  exposes only its drawn generation. WP7.2 to WP7.4 need this observation to distinguish two stores that both
  report generation one. A fetched head, requested root or route pin can precede actual draw admission.
- 2026-11-26 WP7 verified six presets on all three rows, visible live edits on Chrome, live publication swaps
  and stable pipeline counts on both Mac rows, and the capture-off timing records. Chrome's exit page now
  calls the web shell's profiler before each frame. Both Mac profiler proofs use 60 Hz for numeric world-tick
  rows. [WP7 evidence](../../../.orchestrate/evidence/SHOWCASE/WP7/)
- 2026-11-26 WP7 proposal to `APPLE-PRESENTATION` and the browser presentation owner. The three-row fixed
  threshold is 1.0. The Apple row and the portable Mac row differ by 5.48 at twilight in the largest grid cell.
  Holding the Apple recipe, EDR at headroom 1 and the scene fixed, changing TAAU to MetalFX produced a 5.77
  maximum there. Portable Mac and Chrome still exceed 1.0 at several stops after the resolved selections
  are verified. Trace provider and frame-history differences at those stops. The fixed calibration rule
  applied to the measured drift would admit the night diagnostic at its required separation.
  [Comparison](../../../.orchestrate/evidence/SHOWCASE/WP7/compare/run.json)
  [Selection isolation](../../../.orchestrate/evidence/SHOWCASE/WP7/compare-isolation/run.json)
- 2026-11-26 WP7 proposal to `PLATFORM-RUNTIME-MAC` and `APPLE-TILE`. Inspect submit/present and scene
  encoding where the render owner spans the missed target. The position and neighboring samples of each
  miss are retained for WP8.13. The portable sunrise tripwire found higher costs with TAAU, including tone
  encode and surface present. The remaining offscreen p95 gap and browser callback gaps are recorded under
  load for WP8.13. [Frame investigation](../../../.orchestrate/evidence/SHOWCASE/WP7/frame-investigation.md)
- 2026-11-26 WP7 added `exit --row` and ran all three rows through the six submitted stops and flythrough
  tick 1381. Each verified its resolved render selections and failed on the missing drawn cooked root.
  The portable row reached the final tick on retry after the first attempt missed the window's present count.
  [Row receipts](../../../.orchestrate/evidence/SHOWCASE/WP7/row-launches/)
- 2026-11-26 WP7 verified the six stops and complete flythrough on both Mac recipes and Chrome against
  the resolved selections and committed cooked manifest hash. The controls rejected all 13 selection omissions
  and the Apple launch check rejected a real MetalFX-to-TAAU fallback. The native launcher waits for the route
  and its timing samples, and applies every preset to the paused window through the watcher.
  [Target runs and controls](../../../.orchestrate/evidence/SHOWCASE/WP7/verified/README.md)
- 2026-11-26 WP7 applied the revised per-stop calibration. The 95th percentile / maximum bounds in route order
  are 2.596 / 6.509, 2.254 / 4.366, 2.879 / 7.692, 2.827 / 10.298, 3.317 / 16.436 and 1.000 / 1.838.
  The median is 1.0 at every stop. The exit baseline SHA-256 moved from
  `06d7a29f867865d2680addd79095ef9e66003b3e689809410d1cc48df2722b38` to
  `be3716f268f45602f09662f026edf76682b77f08bbaa31df228f9f78aad620f5`.
  [Calibration, values and stop inspection](../../../.orchestrate/evidence/SHOWCASE/WP7/calibration/inspection.md)
- 2026-11-26 WP7 verified capture-off flythrough and day-cycle records on each row. The latest Mac records
  keep the missed opportunities and named stages that crossed deadlines. Attribution between engine work
  and scheduling remains open for WP8.13. [Timing evidence](../../../.orchestrate/evidence/SHOWCASE/WP7/verified/timing-investigation.md)
- 2026-11-27 WP7 review repair. The Chrome sizing sweep retains report timing demand and supplied 500 usable rows
  with the panel profiler off. The interactive profiler still produced live readings. The noon comparison retints
  the terrain texture, and the fixed thresholds passed. A scratch `exit --compare --refresh-baseline CAUSE
  --refresh-row mac-apple --baseline PATH` refreshed only the stale noon grid and retained all thresholds.
  [Review repair evidence](../../../.orchestrate/evidence/SHOWCASE/WP7/review-fixes/README.md)
- 2026-11-27 WP7 timing repair. The Mac reports each missed deadline's full host present-call gap and all
  observed render-owner work spanning the deadline. Chrome includes long intervals across route boundaries
  and identifies page work that accounts for the delay. The real Chrome control caught both timed holds.
  Timing still unresolved under load is recorded for WP8.13.
  [Timing investigation](../../../.orchestrate/evidence/SHOWCASE/WP7/review-fixes/timing-investigation.md)
- 2026-11-27 WP7 records Chrome game present gaps alongside long animation callback intervals. Each gap keeps
  its route span, page-clock bounds, skipped callbacks and nearby frame samples. The reviewer trace recovered
  all 490 confirmed gaps on timely callbacks. The live Chrome audit found 41 on the flythrough and 228 in the
  full day cycle. Their longest lower bounds were 64.9 ms and 80.4 ms under recorded load. Attribution for those
  gaps remains open for WP8.13. All ten item checks passed on their named targets.
  [WP7 target evidence and timing audit](../../../.orchestrate/evidence/SHOWCASE/WP7/chrome-present-gaps/README.md)
- 2026-11-27 Owner, on full screen on the built-in display for V1: "So the 120 upscale for full screen." It
  answers the assumption that the exit's "smooth at the display's full refresh" holds at full screen, which is
  deleted: it holds there, at 120 Hz, with the picture reconstructed below the panel's pixel size and scaled
  up by the display.
- 2026-11-27 WP8.6 and WP8.14 reworded to match. A take records the backing extent, the output scale
  `APPLE-PRESENTATION` WP17 promoted and the drawable extent it gives, where WP8.6 asked for a drawable of the
  panel's pixel extent. WP8.12 says that WP17 covers `APPLE-PRESENTATION` WP18 and `ATMOSPHERE` WP12; its list
  of twelve and its check are unchanged. WP17 now chooses its scale on the exit flythrough as well as the bare
  valley, by the engine's refresh account, and WP8.6 still witnesses presented time.
- 2026-11-27 Design review, Must Fix 1. WP8.14 now compares the portable take's unforced registry output scale
  and recorded drawable dimensions with WP8.6 on the same built-in panel. The portable take reports the
  cadence it achieves at that extent.
- 2026-11-27 Design review, Must Fix 2. WP8.8 now checks the exit record against the output scale and both
  extents from WP8.6. The design and item distinguish enlargement by the layer below 100% from a drawable
  that already fills the panel at 100%, and place the governor's render scale before reconstruction.
- 2026-11-27 Took the review's wording suggestion for WP7.5. A loss in fewer than half the grid cells can
  leave the median unchanged, as it did in the sunrise control.

- 2026-12-01 WP8 retains windowed 120 Hz and the full-screen cadence record at shipping settings. The exit lists the full-screen 120 Hz run as owed under post-V1 APPLE-PRESENTATION WP17. [Owner decision](../VISION.md)
- 2026-12-01 Design review, Must Fix 1. WP8.6 now checks both existing takes against the ordinary V1 window.
  Each must report 1920×1080 backing and drawable extents at unforced 100% output scale throughout the route.
  The governor still chooses the internal render scale. WP8.8 cites this proof for the windowed exit claim.

- 2026-12-01 Planned WP10 before WP8 from the builder checkpoint `97e0be2b93c2`. WP10 places the scatter
  and balloon work after ATMOSPHERE WP18 and supplies new-root equality receipts. WP8 resumes the day sweep
  after the main check repair in BASELINE-GUARD WP5 and covers the pruned WP7 timings in its existing sitting.
- 2026-12-01 Design review, Must Fix 1. WP10.2 and WP10.3 judge group drift against a fixed terrain
  landmark at ordinary playback size during the settled 20 seconds of the held route on all three rows.
- 2026-12-01 Design review, Must Fix 2. WP10.5 and WP10.6 require both culling commands to compare each
  arm's drawn manifest hash and generation with the exit flythrough pins. The WP8.8 receipts retain
  those observations with the pixel equality results, including the Direct reference and Metal repeat.
- 2026-12-02 Planned WP11 before WP10 to unblock ATMOSPHERE WP18, whose builder traced the hard level edge
  at `sunset-sun` to the terrain: a straight rim 55 m from the eye, then nothing in view until the floor
  1,958 m away. The exit scene gets its own terrain, changed only west of the lookout, and the valley, its
  baselines and the six presets stay. WP11 calibrates nothing and runs no culling command; WP10 does both.
  [Design](DESIGN.md#the-west-view-from-the-lookout-wp11) ·
  [handoff](../../../.orchestrate/evidence/ATMOSPHERE/WP18-handoff.md)
- 2026-12-02 Moved three assumptions out of the plan file, each built and Done:
  - WP5 and WP6 start as soon as cooked mesh rows (`CONTENT-LOOP:WP2`) and culling (`CULLING:WP3`) are Done, so the scene is built while the other modules finish; WP5 closes after `ATMOSPHERE:WP10`, the shadow fix its review needs. WP7 waits for the work packages it builds on (`APPLE-TILE` WP12, `APPLE-PRESENTATION` WP11, `ATMOSPHERE` WP6 and `CONTENT-LOOP` WP3 and WP6), and only WP8 for every work package the exit rests on, which WP8.12 lists. The other choice holds all four until then.
  - the valley's terrain changes once, in WP9, to take a bright band off the lookout's rim at sunset, which `ATMOSPHERE` WP6 could not pass with. Every registered exact image set is refreshed in that landing, and the two route baselines are calibrated again. The other choice closes gate G3s with the band named as a known defect and leaves it for WP8's review to find.
  - the sunrise stop moves later than 6.1 h, to the first hour the Sun reaches the lookout, because until then the props stand in the east ridge's shade and cast no shadow. The page's Sunrise button keeps 6.1 h. The other choice lowers the east ridge and keeps the hour.
- 2026-12-02 WP7 is Done and its note left the plan file. It was built to `3714c8495` on `build/showcase`,
  stopped on the cooked root each row reports and on the three-row comparison, and resumed after the design
  answered both ([handoff](../../../.orchestrate/evidence/SHOWCASE/WP7-handoff.md)).
- 2026-12-02 Design review, Must Fix 1. WP11.5 is new: the `sunset-sun` frame, taken on WP11's land in
  `ATMOSPHERE` WP18's candidate light (`build/atmosphere-wp18` at `48cfb3650`) on both Mac recipes, must show
  the drop and the dunes at player size. WP11.1 no longer passes a form lost at 17.9 h. The design says the
  land is in the ridge's shadow at that stop, so it reads by outline, overlap and tone. A land fault that
  still fails WP18 returns as `BLOCKED needs_dependency` to a SHOWCASE terrain work package ahead of WP18;
  `ATMOSPHERE`'s plan file and the module list say the same.
- 2026-12-02 Design review, Must Fix 2. The exit gets a surface field of its own terrain on the valley
  field's grid, and the game gives Ground weather that field when the exit is selected. WP11.6 proves it in
  game data and by sampling a changed west node, and pins the valley field's bytes.
- 2026-12-02 Design review, Must Fix 3. WP11.7 holds the Sun's passage by sight line: nine lines to the
  disk at every 0.01 h from 17.2 h to 17.9 h are blocked on the exit's land exactly when the valley's blocks
  them, with a control raised into the 17.5 h line.
- 2026-12-02 Design review, Must Fix 4. WP11.2's layout command now rebuilds the exit's terrain and compares
  it with the file the cook source is assembled from, and its mesh-clearance question applies only if the
  exit ships a landform mesh.
- 2026-12-02 Took no suggestions; the review made none. WP11.3 and WP11.4 are unchanged.

- 2026-12-02 Built WP11's exit-only broken rim, wash, mesas and crescent dunes. The terrain, layout and Ground field
  regenerate from the shipped triangles. The six presets and bare valley cook inputs are unchanged. The three
  exit routes pin generation 1, root `7e23522b1a4d998cb84088004161ce0c0f93b2e4eaff6ac8b97e4d8bb2c64abc`.
- Verified all three rows, the Ground weather path, 639 Sun sight lines and the raised-vertex and tampered-file
  controls. Mac fixed stills show the drop and dune relief, including on both recipes in the WP18 candidate light.
  Reproduce that local-only capture at `e099ebb0c943a396122ea673fce2f2a859ac7fa5`
  (`review/showcase-wp11-wp18-light`, lighting delta from `48cfb3650`). No lighting change lands here.
- The [WP11 proof](../../../.orchestrate/evidence/SHOWCASE/WP11/README.md) records the whole-frame GPU tripwire
  before and after under shared load. WP18 still judges dusk light and haze. The exit threshold calibration and
  new-root culling receipts stay with WP10. No exact baseline was refreshed.
- The merge gate exposed an old absolute height in the rain model test. The regenerated layout raises boulder row
  3801 by 3.2 cm. The test locates the same face 37 in plan view, reads its current position from the shipped layout,
  and still checks the canopy transition and the original CPU–Metal tolerances. No rain runtime or data changed.
- The merged WP11.4 check passed all six browser stops, then Chrome's teardown watchdog stopped the row before
  the flythrough. The exit-stop runner now uses the browser checker's existing owned-shutdown path to retire
  each stop's WebGPU device before unloading the page and verify that Chrome exits cleanly.
- 2026-12-02 Reworked WP11 after review. The fractured west cap opens onto the wash and staggered dunes.
  Subdivision retains the dry valley's indexed ground at the four north-facing stops and all along the
  flythrough. The three exit routes pin generation 1, root
  `1246f674f7fc17b9827310ef913d95e6a2962ca3b3156c3149fe9d1239e28813`.
- Verified all three target rows, the original 639 Sun sight lines, both field grids, and the two
  protected-ground witnesses. The [review repair proof](../../../.orchestrate/evidence/SHOWCASE/WP11/review-fix/README.md)
  has eleven whole frames and two dusk captures under the original local-only WP18 patch at
  `364ee4cb9fcfe46ec2094949bb927b50c11ebec1`. No lighting change or exact baseline refresh lands here.
- 2026-12-02 Broke up the exposed rim with bedded and undercut rock sections. The two sides of the
  wash now have different setbacks and visible breaks into the faces. The exit cook binds the closed cliff
  mesh alongside the heightfield under the same terrain key. All three routes draw generation 1, root
  `b33a5285bf2e30d79e45547ac9f7846d88ff9ac3994344c64b8bbfd2da48ebcf`.
- Verified the protected ground, byte regeneration, prop footing, balloon and camera clearance, both
  Ground field grids, and all 639 Sun sight lines. The [target evidence](../../../.orchestrate/evidence/SHOWCASE/WP11/face-repair/selected-proof.md)
  records eleven fixed Metal views, the west sweep, all three exit rows and the GPU tripwire under load.
- 2026-12-02 WP11.3 clean-main follow-up. At tick 745 of 1,381 AppKit logged a mouse action and the
  run stopped receiving display callbacks despite an active wake assertion. The verifier now checks
  the game's existing window ID after a stall. If WindowServer confirms that it is offscreen, the
  conformance row preserves the interrupted take and starts one complete flythrough. Route and timing
  failures remain failures, and measurement commands do not retry. See the
  [verifier follow-up](../../../.orchestrate/evidence/SHOWCASE/WP11/window-retry/README.md).
- 2026-12-02 The local branch `review/showcase-wp11-wp18-mixed` at
  `f336d4608fce9cc1e408039adc5385ea3263b205` applies the original WP18 lighting delta from
  `48cfb3650`. Both recipes distinguish the shadowed drop and central dune crests. WP18 still judges dusk light and haze.
- 2026-12-02 Owner, as the lead quoted it: "Let's push the cloud, rivers, puddles, water, etc. till last. the
  hard visual stuff. Let's get the engine setup."
- 2026-12-02 Lead's ruling after [WP11's third failed review](../../../.orchestrate/evidence/SHOWCASE/WP11-review.md):
  stop iterating on the look of the west rock. WP11 keeps its five data and row items and loses WP11.1 and
  WP11.5, so it returns to Not Started and its checks run again on main as it stands, root `b33a5285…`. The
  look moves to WP12, parked after WP8, which starts with research into terrain-detail techniques. WP13,
  parked with it, retakes the row comparisons and culling receipts on WP12's root.
  [Design](DESIGN.md#the-west-views-rock-wp12-and-wp13)
- 2026-12-02 WP10's and WP8's quality bars now say the rock's close form is not a finding there, and the exit
  record lists it as a known defect. `ATMOSPHERE`'s plan file still says WP11 closed on WP11.5; its planner
  owns that line.
- 2026-12-02 [Design review](../../../.orchestrate/evidence/SHOWCASE/design-review.md) at `87b21b96a86d`,
  Must Fix 1. `ATMOSPHERE`'s plan file no longer says WP11 closed on WP11.5 or tells WP18's builder to block on
  any west form that fails the vista. It now says what this design says: WP11 hands over terrain and no
  judgement, WP18 judges the ledge, the dune relief and the light on three rows, the two recorded rock faults
  are WP12's, and only a terrain fault that stops those cues from being read comes back ahead of WP18.
  [The handoff paragraph](DESIGN.md#the-west-view-from-the-lookout-wp11) names the two faults.
- 2026-12-02 Design review, Must Fix 2. WP12.4 now claims every still prop stands on exposed ground on the
  root WP12 ships, against every shipped landform, reshaped or not. Its question no longer has a branch that
  answers yes when no new form of rock ships, and the layout command gains a control: a still prop moved
  inside a landform's rock. The design defines a landform's rock and says WP11's command tests footing
  against the terrain alone.
- 2026-12-02 Design review, Must Fix 3. WP12.3 takes `sunset-sun` again at yaw -70 and yaw -110 on either Mac
  recipe and asks WP11.1's broken-edge question there (point 7). WP12's quality bar names the ledge's edge at
  dusk. The check commands of WP12 are unchanged, and WP12 stays parked.
- 2026-12-02 The review made no suggestions. WP11, WP10, WP8 and WP13 are unchanged.
- 2026-12-02 Retook WP11's five data and row checks on main at `a726b77a0` without changing the
  terrain, generator, route pin or runtime. Both Mac recipes and hardware Chrome drew all six stops
  and finished the flythrough at the pinned root. The layout, Ground weather and Sun checks passed,
  including the changed-vertex refusal. [Target evidence](../../../.orchestrate/evidence/SHOWCASE/WP11/data-and-rows/README.md).
  The west view's look remains WP12 work.

- 2026-12-03 WP10 places mixed desert scatter in grounded patches and groups the 1,500 bounded
  balloon loops across bearings and depths. The 48-triangle tier is unchanged. The regenerated exit
  pins generation 1, `63b2b909e4cdd4c14db2d56e28e6d0f73fab87998fbac9961bdc3eec3da3475d`, on the held, flythrough and fast-yaw routes.
  The six presets, west terrain and bare valley cook are unchanged. The saved WP8 day-sweep commits
  `347e88f58` and `97e0be2b93c2` remain available.
- Builder inspection on both Metal recipes and hardware Chrome verified the six cues, readable
  foreground patches through the flythrough and visible drift against the fixed left ridge crest.
  Each native culling arm agreed with Direct on 1,351 submissions per recipe, and each Chrome
  arm agreed at all six checkpoints. Every arm reports the pinned drawn publication. The 1080p
  capture-off sizing tripwire was taken under shared load. [Evidence](../../../.orchestrate/evidence/SHOWCASE/WP10/README.md)
- The bare legacy Metal stills did not carry the displayed occlusion history added by ATMOSPHERE
  WP14. The comparisons now use the ordinary submitted surface and settle the history after
  applying both the preset and the display overlay. The screenshot-versus-submitted Chrome
  control and a one-to-one viewport experiment ruled out screenshot scaling. The bare valley
  keeps its identity and [1, 1, 1] thresholds. The exit baselines follow the existing new-root
  calibration rules, including the configured-row repeat and controls. No exact baseline moved.
- Thresholded baseline SHA-256 changes:
  - Bare valley `a169c78c3f0ebee0fb2f3d42d0e57de701fed5645a53dbfb4ff7d184943e05ee` → `812041c72ac3bd240c98ec2a00ee0ce82c81821f0b9501e6a21af1d6129a8c75`.
  - Combined exit `be3716f268f45602f09662f026edf76682b77f08bbaa31df228f9f78aad620f5` → `d3eb7f20279948b5b45238bd2a7b69268f93b73fe4f2d54162f08a509a3f74e0`.
- The retained bare-default exit and configured exit comparisons both passed on the staged
  grids and their controls. The canonical bare valley check passed on its retained grids,
  with a worst baseline cell difference of 0.024 at its unchanged thresholds.
  [Calibration and retained receipts](../../../.orchestrate/evidence/SHOWCASE/WP10/README.md#wp104--root-pins-and-comparisons)
- 2026-12-03 WP10 review repair. The lookout's two visible shoulder pockets now show cactus,
  low branching scrub and rocks from base to tip. The lane and the two cue props stay clear.
  Staggered slope patches continue the scatter below the shelf. The nearest envelopes now taper
  into strap-hung baskets within the existing 48-triangle budget. Terrain and weather witnesses
  did not move. The 1,500 authored loops and all six presets are unchanged.
- Both Metal recipes and hardware Chrome show the stop cues, readable daylight patches and
  continuous fixed-time drift against the ridge. Retaken sizing records are capture-off tripwires under
  shared load, not a claim about the display. Explicitly locked captures now fail closed without
  the manager and enforce their own deadline after admission. The live probe verified queueing,
  timeout and slot release. [Review repair proof](../../../.orchestrate/evidence/SHOWCASE/WP10/review-fix/README.md)
- The three routes and both comparison identities pin generation 1,
  `69b0052d0c9808b91c0b54c2d3bc6e3df77218fcf319c7bc00d0e55c4a12a3a8`. Both staged and
  retained comparisons pass the existing calibration rules and controls. The exit fixture SHA-256
  moved from `d3eb7f20279948b5b45238bd2a7b69268f93b73fe4f2d54162f08a509a3f74e0` to
  `f7a3628977e865bf8c0f5e7bd8064ae6d0701fe89ea83634c6e7dc7ebf3605cf`. The bare valley stayed
  byte-identical at `812041c72ac3bd240c98ec2a00ee0ce82c81821f0b9501e6a21af1d6129a8c75` and
  its retained comparison passed at [1, 1, 1]. No exact baseline was refreshed.
- On the new root all Metal comparison arms matched Direct over 1,351 submissions per
  recipe, and the four Chrome arms agreed at all six named checkpoints. Every arm
  reported the pinned residency pair on the submissions being compared.
- 2026-12-03 WP10 second review repair. Restored the full lookout rectangle and each prop’s
  original clearance margin in both authoring and validation. All 8,500 still props clear the
  lookout and swept camera path. The audited baseline had 18 violations. The two nearest
  patches sit beyond the lip and show forked scrub, upright cacti and separate rocks. The new
  balloon profile rounds the shoulder while retaining visible suspension and the same loops.
- Both Metal recipes and hardware Chrome showed the six stop cues, clear scatter shapes
  and smooth fixed-time drift against the ridge. The five existing rows trade triangle detail
  within the lightest tier’s population budget: 478,704 before culling versus 480,000.
  Two paired native takes compare with the uniform control on the same layout. Neither fit
  8.33 ms p95 in both recipes and runs. Chrome was recorded separately, and display cadence
  remains WP8’s. [Target evidence](../../../.orchestrate/evidence/SHOWCASE/WP10/shape-repair/README.md)
- The three routes and both comparison identities pin generation 1,
  `321cd89eafec092ae0aeb2e030e64d1e8803e8093960809aa496b83738f5e061`. The two staged and
  retained comparisons pass the existing calibration and controls. The exit fixture SHA-256
  moved from `f7a3628977e865bf8c0f5e7bd8064ae6d0701fe89ea83634c6e7dc7ebf3605cf` to
  `4401131ba178dfdaed6dc05e8d887dbbe3c8187a978598af92fb47c85b8aea0e`. The bare valley
  stayed byte-identical and passed at [1, 1, 1]. No exact baseline was refreshed.
- The new-root culling proofs observed the pinned publication in all eight native arms
  and all 24 Chrome checkpoints. Each native comparison matched Direct byte for byte
  over 1,351 submissions per recipe. Chrome matched submitted and canvas images at all
  six checkpoints in each arm.
- The workspace check caught the opt-in rain canopy reading the standing-rock buffer at
  the old fixed vertex count. The canopy and boulder probes now read the embedded
  glTF position and index ranges, so topology has one authority. The decode runs once
  per source rock, before placing shelter triangles. The repaired meshes, terrain,
  weather witnesses and dry-render settings are unchanged by this follow-up.

- 2026-12-03 WP10 review repair. Raised the cactus arm junctions, shaped fractured rock shoulders
  and composed separate pockets on the two lookout shoulders, including bare slope between
  the two right-hand pockets at fast yaw. The full lookout rectangle and swept path retain
  their original clearance. The terrain, weather fields, cue props, presets and balloon loops
  are unchanged. The five prop mesh rows retain their triangle counts.
- Verified on both Metal recipes and hardware Chrome. The six cue stops, the fixed flythrough
  and fixed held stretch retain readable close silhouettes, distinct flights and drift against
  the ridge. Layout regenerates, retained comparisons and controls pass, and all culling arms
  report the generation 1 publication pinned by the three exit routes. The optional rain scene
  works on all three targets. Capture-off timing is a shared-load tripwire, not panel cadence.
  [Target evidence](../../../.orchestrate/evidence/SHOWCASE/WP10/foreground-repair/README.md)
  Exit fixture SHA-256 moved from 4401131ba178dfdaed6dc05e8d887dbbe3c8187a978598af92fb47c85b8aea0e
  to 1c09acfe02f46ba19e30c3fae665ab399b230dac66dd7e96beaa14a3a6c2721a. The bare valley fixture and registered exact baselines did not move.

- 2026-12-03 WP10 resumes after CONTENT-LOOP WP9 supplies the cooked row binding. The
  [three trials](../../../.orchestrate/evidence/SHOWCASE/WP10-handoff.md) motivate an ordinary-departure
  comparison of identical fracture geometry with and without authored base colour. Judge the full view
  before yaw and crops, then renew the target captures and culling receipts on the chosen publication.

- 2026-12-03 Design review, Must Fix 1. WP10.2, WP10.3 and the quality bar judge the ordinary
  departure and its matched material takes first. Each row then judges the visible face of slot
  1504 at fast-yaw tick 180 and slot 1506 at tick 210, both at player size.
- 2026-12-03 Design review, Must Fix 2. WP10.1 now requires the layout check to resolve the exit's
  actual base-colour declaration across the shipped slots and find exactly 1504 and 1506. Its
  reviewer checks that a missing binding and a binding extended to the boulder row both fail.
- 2026-12-03 Took the handoff suggestion. The WP11 design points to the 3 December ruling assigning
  the dusk terrain inspection to WP12 after ATMOSPHERE WP18 completed the lighting work.
- 2026-12-03 Approved one forward soil base-colour trial on the retained WP10 layout. A whole-departure
  failure sends the remaining visual items behind WP8. The exit still needs comparison and culling
  evidence for the build it ships. [Ruling](DESIGN.md#readable-scatter-and-balloons-wp10)
- 2026-12-03 The soil trial failed whole-departure review on Portable Metal. V1 retains the textured
  checkpoint at `381164862ff3`. WP10 closes on WP10.1 and WP10.4–WP10.6. Parked WP14 takes both
  visual inspections after WP8. WP8 records the near slope under WP14 alongside the west rock under WP12.
  [Builder handoff](../../../.orchestrate/evidence/SHOWCASE/WP10-handoff.md)
- 2026-12-03 WP8 handoff history. The builder kept the 18 stills from the failed look review and
  the storage record in `tmp/showcase-WP8/evidence/`. The bisect fixture in
  `scripts/test_exact_baselines.py` failed at `52b6e34e4`. BASELINE-GUARD WP5 owns the repair.

- 2026-12-03 WP10 restored the selected textured exit. Layout and binding passed at 479,448 triangles,
  and the exit comparisons passed the repeats and all controls on the new textured root. Every arm
  observed the pinned publication and matched Direct on 1,351 frames per Metal recipe or six Chrome checkpoints.
  Exit baseline SHA-256 moved from `1c09acfe02f46ba19e30c3fae665ab399b230dac66dd7e96beaa14a3a6c2721a`
  to `696d4f72dd87bc1341500b533a0da7fbcada80d6abdbd5d20c3101db2f139648`. The bare valley baseline was unchanged.
  WP14 owns the lower-slope look after WP8. [Closeout evidence](../../../.orchestrate/evidence/SHOWCASE/WP10/closeout/README.md)

- 2026-12-04 The owner asked, “Make SHOWCASE WP8 depend on that work, so its attended sitting runs after the fixes land.” WP8 now waits on the six named owner packages and resumes from ed06237cfac9 with the earlier receipts. [WP8 handoff](../../../.orchestrate/evidence/SHOWCASE/WP8-handoff.md) · [Ruling](../ARCHITECTURE.md#ruling-on-the-exit-sun)
- 2026-12-04 Design review, Must Fix 1. The WP8 handoff now links both culling receipts and identifies
  their layouts. WP10’s historical layout (`e97c2b1981d4`) and the resumed WP8 layout (`552bb1dfb470`)
  share the flythrough, cooked root and generation. The WP8.8 handoff now tells the builder to retake
  any row missing a receipt for the exit build and both hashes. It names the arms compared to Direct
  on every submitted frame of each Mac recipe and at the six Chrome checkpoints, and requires the
  drawn manifest hash and generation from each arm, including Direct.
  [WP8 handoff in the plan](PLAN.md#wp8-the-showcase-passes-review-on-the-mac-and-in-chrome-its-motion-on-the-built-in-display-is-on-record-and-the-v1-exit-record-is-written-done)

- 2026-12-04 WP8 resumes from the integrated checkpoint at `ccf6279a8b7a`. Its five open still and motion items wait for the lighting, presentation and exact-reference landings. The eight builder passes retain their release attribution. [Exit retake ruling](../ARCHITECTURE.md#ruling-on-the-wp8-retake)

- 2026-12-05 The [owner’s forest goal](../../design/NEXT-GOAL-FOREST-SHOWCASE.md) asks for “So a proper show case of what our engine can do?” Added WP15, WP16, WP17 for the running forest.
- 2026-12-05 The owner asked for “Then being able to time lapse, etc.” WP16 now follows the same viewer edits from sunset through rain to dawn on both hosts, including the river, bank and animals across the hour jump.

- 2026-12-05 Design review, Must Fix 1. WP15.1 and WP15.2 judge the sunset walk on Mac and Chrome, from the flowing riffle at the shaded bank to stable crowns and layers of ridge through mist. WP16 introduces the deer and birds and WP17 judges their motion in the finished forest.
- 2026-12-05 Design review, Must Fix 2. WP15.3 traces both clean launches from the external selection through the public loader to the pinned forest manifest. Each running viewer must show that its loaded products match the content hashes declared for its target.
- 2026-12-05 Took both handoff suggestions. WP8 identifies the threshold-comparison build so the retake can distinguish it from the historical result. WP17 checks Chrome frame attribution before booking the quiet sitting so a repeated canvas frame can be recognised during qualification.

- 2026-12-08 WP8 integrated retake on `f9dc4d467` (based on `origin/main` `e67c60d3c` after `APPLE-PRESENTATION` WP24–WP26, `ATMOSPHERE` WP21–WP22, and `APPLE-TILE` WP18 landed). Restored the qualified route clock, Chrome slot release, reviewed far-slope scatter (`layout.json` `552bb1dfb470`), and Chrome capture export hooks while keeping `main`'s owner `taau.wgsl`. Verified: `THRUM_MERGE_VERIFY=1 ./dev check` passed, `run_v1_showcase.py layout` passed, WP8.12 prerequisites passed, all six fixed stops and six T2 realtime motion takes passed visual review on Mac Apple (headroom two), Mac Portable SDR, and hardware Chrome SDR (0 clipped `[255, 255, 255]` SDR Sun pixels, readable night ground mean luma ~29.9, smooth dawn/dusk transitions, no Chrome distant scatter flecks), and release culling equality passed on both Mac recipes (1,351 frames each) and Chrome (6 checkpoints) on generation 1 of `3e048177f1de...`. Refreshed `examples/v1-game/tests/fixtures/showcase/exit-baseline.json` (`696d4f72dd87bc1341500b533a0da7fbcada80d6abdbd5d20c3101db2f139648` -> `bb5ede475ab143256749853930b081af85f6178c585813d304d3b863a1117d30`) with matching identity and fixed thresholds after full visual review passed; cross-row parity and all three separation controls passed. Carried WP8.6, WP8.7, WP8.13, and WP8.14 receipts forward per plan. [V1 exit record](../../../.orchestrate/evidence/SHOWCASE/V1-EXIT.md) · [Visual digest](../../../.orchestrate/evidence/SHOWCASE/WP8/final-release/visual-digest.md)

- 2026-12-09 Planner ruling, from `GAME-SPLIT` WP4's diagnosis. WP8's refresh of `exit-baseline.json` at `1bd3b08c8` moved the rows' grids and left the grids `check --exit` compares (WP5.5) at the frames of 3 December, so that command fails on the closed exit. `GAME-SPLIT` WP4 refreshes them once by the launcher's refresh in the games repository, with identity, thresholds and row comparison unchanged, and records both hashes. No `SHOWCASE` item changes. [The ruling](../GAME-SPLIT/DESIGN.md#the-first-check-grids)

- 2026-12-10 WP15 builder, engine `ac9c83ce7` and game `thrum-games` `cced742`. Both viewers load the pinned
  forest package and match their closures, so WP15.3 passes. WP15.1 and WP15.2 stay open on the look, starting
  with a sky mismatch between Mac and Chrome. An engine change lends the chart records as storage and omits
  the Ground band from lit receivers on portable limits.
  [Full entry](../../../.orchestrate/evidence/SHOWCASE/WP15/log-2026-12-10.md),
  [run record](../../../.orchestrate/evidence/SHOWCASE/WP15/run.md),
  [handoff](../../../.orchestrate/evidence/SHOWCASE/WP15-handoff.md).
- 2026-12-10 Planner, main-branch check `gpu-tests`. It fails since WP15's `24f97675e`:
  `metal_tall_fog_keeps_sun_attenuation_through_the_ground_band` reads a factor of 1.0 against the query's 0.51
  on Portable-profile Metal, on both attempts. The change is wrong and the test is right, because the change
  dropped the Ground band from every lit receiver on portable limits. New WP18, before WP15, moves the omission
  to the one receiver that cannot fit, the mapped water. WP15's items are unchanged.
- 2026-12-10 Proposal to `WATERS` and `ATMOSPHERE`: free a sampled texture in the mapped water surface's
  pipelines so the river in Chrome reads the Ground band too. Until then its direct Sun is not dimmed by fog
  it lies in, and its water report says so.
- 2026-12-10 WP18 builder. The receiver now chooses whether it reads the Ground band
  (`environment_products_for_receiver`), and the water report says which. Verified on Portable Metal: WP18.1 passes
  with the tests unchanged. WP18.2's check passes on the forest river's mirror, caustics and foam. WP18.2 stays open:
  with standing film and foam together the surface needs 17 sampled textures even without the band, and the forest
  has no standing film. [Evidence](../../../.orchestrate/evidence/SHOWCASE/WP18/README.md),
  [handoff](../../../.orchestrate/evidence/SHOWCASE/WP18-handoff.md).
- 2026-12-10 Planner, WP18 unblocked. WP18.2 named standing film, which the forest never declares and which never
  fitted portable limits under Ground weather: with foam it needs 17 sampled textures without the band, 18 with
  it, against 16. WP18.2 now names the river the forest declares (mapped, mirror, caustics and foam); its check
  is unchanged and passed on `9c5e4276c`.
- 2026-12-10 Concern for `WATERS`, not WP18's: free a sampled texture in the mapped water surface's pipelines so
  a river with foam and standing film fits portable limits under Ground weather. Nothing in the forest needs it
  today. It is the same binding budget as the proposal above, which needs one more freed for the band.
- 2026-12-10 WP15 builder, third session, game `3a193c1`, pin `c2ca607c…`. Ground cover plants fern and grass
  down to the bank's waterline, and kit deadwood and granite sit at the water's edge. Verified: WP15.3 passes at
  the new pin; game tests pass; Mac and Chrome agree. WP15.1 and WP15.2 stay open: the remaining defects sit in
  TERRAIN, RIVERS/WATERS and FOREST-ASSETS deliveries.
  [Run record](../../../.orchestrate/evidence/SHOWCASE/WP15/run.md),
  [handoff](../../../.orchestrate/evidence/SHOWCASE/WP15-handoff.md).
- 2026-12-10 Planner, unblocking SHOWCASE WP15 (`needs_dependency`): WP15 now depends on TERRAIN WP3, VEGETATION WP4 and FOREST-ASSETS WP8. Its items are unchanged. The flat low-Sun light stays with WP15 as composition until a cause is shown.
- 2026-12-10 Planner: the plan file's notes under the Done WP10, WP8 and WP18 were removed, as a plan holds only what is left. Their resume points, retake steps and comparison rules are in git at `0e69cee0e` and in each review.
- 2026-12-13 Planner parked WP15 to WP17. The owner said, "Yes, please prioritise what it needs as well. We're going to start building the valley show case but I'm going to work directly with another agent to do that." The owner and that agent will use Thrum's SDK in `/Users/ryannel/Workspace/valley-showcase`. The V1 qualification and WP15 handoff remain intact.
- 2026-12-13 Planner, design review Must Fix 1. Defined how the lead verifies and records external forest
  acceptance using the four WP17 criteria. The lead then commissions removal of the eight racer dependencies
  on WP17. All holds remain in place pending acceptance. WP15 to WP17 remain parked.

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP12 to WP16 are dropped by the owner. WP17 stays parked with its items unchanged.
  WP19 (the two teaching demos), WP20 (licences, the draft's fifth unplanned job) and WP21 (the film) are new.
  Hosting, spending and licence terms are not approved and stay with the owner.
- 2026-12-22 Planner, [design review](../../../.orchestrate/evidence/SHOWCASE/design-review.md) of WP19 to WP21, 5 Must Fix, all settled in the files.
  MF1: WP19.2 now teaches that the wake's arms close in as the throttle opens. The throttle stops at 7 m/s, and the drawn angle is measured at three speeds and decides the words.
  MF2: the design names each demo's starting scene, lists every control, what it drives and whether it exists, says what each moment sets, and says what the Mac version is. The boat moves to the open sea.
  MF3: WP20 waits for WP19, and WP21 for WP20.
  MF4: the licence command reads a build list for data inside the Wasm and a cook list for cooked hashes, against source records in one JSON file. WP20.1 refuses embedded and cooked files with no record, and WP20.2 samples both.
  MF5: WP19.3 makes each demo's poster and fallback film and judges them with WebGPU off. WP21's film is called the working-loop film.
  All nine Suggestions taken. [Planning proofs](../../../.orchestrate/evidence/SHOWCASE/design-proof/first-release/README.md)
