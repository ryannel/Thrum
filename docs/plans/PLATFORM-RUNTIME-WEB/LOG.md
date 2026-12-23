# PLATFORM-RUNTIME-WEB log

- 2026-11-08 Reviews: design and plan at 12d4c81d, REVISE: pause/resume are game-owned, so the shell cannot be generic over the
  runtime alone; material reload does GPU work while lost. Brief `tmp/g3b-web-shell/review-brief-design.md`, report
  `tmp/g3b-web-shell/review-design.md` (Opus 5.5, 8 November). Recheck at 14fb0b8a: APPROVE WITH CHANGES (R1–R7, same
  report), all taken in this revision. Extraction code at 987a3ac3: APPROVE WITH CHANGES (brief
  `tmp/g3b-web-shell/review-brief-extraction.md`, report `tmp/g3b-web-shell/review-extraction.md`, Opus 5.5), all taken.
- 2026-11-08 Plan drafted from Thrum Core's D-M3 routing, docs only. It was submitted with the shared-file seam and two
  open questions before any code.
- 2026-11-08 Revised to Thrum Core's ruling. Placement is the wasm-only `thrum_app::web` module; report text stays in
  the game facade over typed shell counters and samples; the second starter page is parked as a reuse follow-up. The
  blanket `host_mut` refusal is withdrawn: it would have refused solar time, camera and input edits that today's facade
  intentionally keeps usable while lost. The loss policy now classifies each operation, the shell gates only capture
  start, and M1 gains a retained-view checker addition, landed first on today's facade, proving the recovered device
  presents a camera and time changed during loss.
- 2026-11-08 Revised for the independent design review (REVISE).
  [Full entry](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/log-entries.md#entry-1).
- 2026-11-08 Recheck at 14fb0b8a approved with changes, all taken. Game edits compare through `host()` before one
  mutable borrow, so unchanged edits reset no history (R1). Both gate witnesses count GPU calls on the lost device, and
  attach-after-loss gets its own navigation (R2). A deferred attach that is refused ends the attempt in
  `recovery_error`, and a later attach replaces a held one (R3). Each witness state converges before its images, and
  either repeat failing withdraws the screenshot claim (R4). The route reference is the witness commit (R5). The panic
  hook moves without a new crate (R6). `web::clock` is a pure state machine (R7).
- 2026-11-08 First work item built. The attach-after-loss witness is a separate `valley-late-attach` case, since it needs
  the cooked requests held before navigation. A deferred attach refused on the replacement device is reported in
  `cooked_status` errors, the page's existing home for cooked failures, rather than `recovery_error`, which would offer
  a retry for a healthy device.
- 2026-11-08 Extraction built (987a3ac3). Independent code review (brief `tmp/g3b-web-shell/review-brief-extraction.md`,
  report `tmp/g3b-web-shell/review-extraction.md`, Opus 5.5): APPROVE WITH CHANGES, all taken. The play state is now
  recorded only after the world applies it; plan text says `web_clock` and puts overload in the shell (the R7 entry
  above predates the rename); doc nits. The seam-table row for the game host changed: `host/web.rs` is new and the
  native wrapper is not cfg-gated. Thrum Core sees it in the extraction seam diff.
- 2026-11-08 M1 runs: reference (a66352e3) and after (c1e03736) both 30/30 twice and material twice; route images
  byte-identical at the route stops; Wasm +10,414 B; `./dev check` passes. The route check's baseline item is held:
  it fails on the reference with the same night-upslope drift.
- 2026-11-08 Loss gates with Thrum Core's retained-view correction landed on main at 0a9009c1. The extraction's route
  check passes on Thrum Core's refreshed night baseline (73fdca0c).
- 2026-11-08 Thrum Core cleared the extraction at 68423c0a with one cleanup, taken: the console panic hook stays in V1's
  `create_game`, thrum-app drops its direct `wasm-bindgen` dependency and `web-sys` `console` feature, and `WebGpu`'s
  doc says the `FrameHost` keeps generation-bound handles while the game keeps none of its own.
- 2026-11-08 M1 closed. Thrum Core cleared the extraction at 68423c0a on one condition: keep V1's console panic hook in
  `create_game`, drop thrum-app's unused wasm-bindgen import and console feature, and clarify the `WebGpu` handle doc.
  All three are done. Rebased over Thrum Core's contribution-recovery change (000ffcdb) and G5's cooked mesh witness.
  Reruns all pass:
  - on 000ffcdb: the five Chrome recovery and loss cases, `material` on the development page and `./dev check`;
  - on 50d33835: `--case all` 30/30 and `./dev check`;
  - on the docs-only head: the repository checks.
  Landed as a fast-forward at 15934fe7.
- 2026-11-08 Follow-up agreed with G3t, not yet built. When `SceneSurface.device` becomes `&DeviceSite`, the shell drops
  its raw `wgpu::Device` fields (`WebGpu`, `WebShell`, `GraphicsDevice`) and reads the device through the published
  capabilities' site, so the facade keeps one device authority. That diff goes as its own seam.
- 2026-11-11 Converted from the flat web shell plan for orchestrate 1.7.0: the design sections became
  [DESIGN.md](DESIGN.md), M1's criteria and work moved to
  [the record](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/M1-record.md), and this log took the plan's log and review
  line. No done-when file was written, because the module has no open milestone.

- 2026-12-14 WP2: Planned the browser admission repair at the owner’s 13 December priority after round one.
  The outside reports motivate diagnosis only. ATMOSPHERE owns the separate empty Sun caster draw.

- 2026-12-14 WP3 follows WP2 at the same priority. The owner reported missing browser GPU feedback
  with all casters disabled. A skipped pass is a hypothesis. This is separate from empty draw warnings.

- 2026-12-14 Design review 2, Must Fix 1. WP2.3 tracks resolved timings into the live profiler
  through saturation and recovery. WP2.4 excludes gains from reduced delivery.
- 2026-12-14 Must Fix 2. Replaced the empty bucket assumption with ATMOSPHERE WP26, which
  traces the actual issuer and checks the repair in Chrome independently of WP3.

- 2026-12-14 Design review 2, Must Fix 1. WP2.3 now exercises saturation in both timing-on
  rows and identifies the first eligible submission from reservations independently of delivery.
- 2026-12-14 Must Fix 2. ATMOSPHERE WP26.2 now requires the affected Chrome run to show
  both the raw warning and the issuing call before the repaired run can pass.
- 2026-12-15 Planner (design only, from [`CREATOR` design review](../../../.orchestrate/evidence/CREATOR/design-review.md) Must Fix 2): recorded [the completed-frame game observation seam](DESIGN.md#completed-frame-game-observation-creator-wp7-seam) for [`CREATOR` WP7](../CREATOR/DESIGN.md#ambient-and-material-occlusion-on-skygame-wp7) under [the module-list seam ruling](../ARCHITECTURE.md#free-exploration-culling-skygame-contact-light-canopy-shadow-continuity-and-medium-rock-contact). `WebShell` delivers every drained `FrameSample` in `collect_completed` / `frame_game` to `Game::observe_frame` in submission order without gating on `Game::frame_timing_demand() == Some(true)`, matching `App::keep_sample` and `Offscreen::completed` while keeping GPU timestamp query demand governed solely by `frame_timing_demand()` and `update_profiler`. No `PLATFORM-RUNTIME-WEB` work package or item changed.

- 2026-12-18 WP2 built. Verified: in matched Chrome traces (Chrome 159 headless, metal-3, under load) the avoidable occupied
  callbacks came from optional timestamp reports holding completed targets (WP2.1). Draw diagnostics were not a cause.
  Completed browser targets now release before their reports, and a report without storage is refused as `ReportCapacity`.
  After the fix, timing-on runs have no avoidable occupied callbacks and deliver 0.99 profiler samples per timed submission (WP2.4).
  The engine test (WP2.2) and the six-arm Chrome check (WP2.3) pass on 5e67b9460. Probable, not verified: the remaining
  `Repeated` refusals (one duplicated pair per batch, almost always `atmosphere sky view`, matching the preceding submission) are a
  Chrome/Dawn timestamp duplicate. They predate the fix, and the trace records each refusal with its raw pair. This is a
  candidate for WP3 or an upstream report.

- 2026-12-18 Planner: the plan named no work package after WP3. Added WP4 from
  [CONTENT-LOOP WP24's follow-up for this module](../CONTENT-LOOP/DESIGN.md#browser-texture-selection-wp24)
  and the owner's 14 December words it quotes: the shell carries the compressed-texture opt-in through first
  open, replacement and retry, withdraws the profile choice on loss and gives one notice per published device
  ([design](DESIGN.md#browser-profile-choice-through-the-shell-wp4)). It depends on CONTENT-LOOP WP24. GAME-SDK's
  public API over it is not planned yet and needs its planner. WP2 and WP3 are unchanged. Not taken as scope:
  the WP2 review's suggestions (the check's undelivered-submission gap, samples dropped behind a delayed
  report, the native eviction preference). Its fourth, the unexplained `Repeated` refusals, is in WP3's trace.

- 2026-12-18 WP3 built. Verified in Chrome 159 (Apple `metal-3`) with matched traces: with no Sun casters every
  submission was refused `Inverted` on the first Sun pass, because a pass that only clears writes no valid timestamp
  pair on Apple Metal. The Sun recorder now records such a pass as *cleared* with no queries, and validation accepts
  it only in place of an expected Sun layer. Every case then fed fresh GPU costs to the governor (WP3.1-WP3.3). The
  admission trace names the refused pass and records governor observations. Detail: the evidence folder's WP3 handoff.
- 2026-12-18 WP3 design conflict: DESIGN.md says a clear-only timed pass "still owes its pair". Hardware contradicts
  it; a planner should amend the rule. Probable, not verified: a GPU-culled caster draw culled to zero keeps its pair.
  The change is in `synthetic.rs::shadow`, which calls ATMOSPHERE's `shadow.rs`; `shadow.rs` is unchanged.
- 2026-12-18 WP3.3 documented exclusion: Chrome's 65,536 ns timestamp quantum can put a batch's first pass on the
  previous submission's last counter. The engine refuses it as `Repeated`, with no governor credit. Probable: WP2's
  duplicate. The check admits at most 2% of these. Verified: one such refusal in the passing run at 52d4f0384.

- 2026-12-19 WP3 review fixes. Verified in Chrome 159 (Apple `metal-3`): across command buffers the resolved timestamps
  can jump about 59 s back, then climb in ~8.4 s steps. A cross-batch counter floor latched ahead and refused batches for
  about a minute. Frame hosts now refuse a pair only when it exactly replays the same query slot's previous value or
  exactly matches another in-flight batch; within a batch, order is still checked. Suspected, not verified: Dawn's
  timestamp conversion. This supersedes the 18 Dec exclusion note: the floor refusals are gone, and the check now admits
  only exact cross-batch duplicates, up to 2%.
- 2026-12-19 WP3: a contribution that culls casters for each Sun layer (cooked foliage, impostors) left reserved pairs
  unwritten. `SceneContribution::main_shadow_drew` (new, defaulting to bounds) reports the actual draws, and the recorder
  voids the pair, which is then listed as cleared. `thrum-asset-gpu` implements it. GAME-SDK and CONTENT-LOOP owners: note this.

- 2026-12-19 WP4 built. Verified on 0e4628666 in Chrome 159 (Apple M3 Max hardware WebGPU), seven arms of
  `scripts/check_web_profile_choice.py`: `DeviceOptions` stores the compressed-texture opt-in once and every open sends it;
  `WebShell::device_profiles` reports the opened device's generation and families, none from loss to publication;
  each publication gives one [profile notice](../GLOSSARY.md#profile-notice) (`take_profile_notice`,
  `PageGame::on_profile_notice`), equal families and retries included. Content refusals and 404s never set
  `recovery_error`. The proving-ground client is `examples/v1-game/src/browser/texture_choice_client.rs`. Detail:
  [evidence](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP4/WP4-evidence.md).
- 2026-12-19 WP4 finding for GAME-SDK, not verified beyond this client: `Game` has no hook for a notice, so a game
  needs `PageGame::on_profile_notice` and state shared with its game (an `Rc<RefCell<_>>`) to refetch. `DevClient`'s
  `poll` is async, so the client keeps the fetch in a spawned task and queues a choice that arrives mid-fetch.

- 2026-12-19 Planner: asked to write items "up to WP1", which is Done. The shell was accepted on 8 November, before
  the loop, so the done-when file never held WP1, and the script read `PLAN.md`'s `## WP1 …: done` heading (written
  by the 3.0 migration) as a work package waiting for items. The same heading started the 18 December planning run.
  The heading is now a paragraph that links the acceptance record. No work package was added: nothing in the vision
  and scope document, the module list or another module's `depends_on` asks this module for more, and the design's
  two follow-ups still wait for a commission. Also taken: the design's timing rule now says what WP3 built (a Sun
  pass with no caster draw owes no pair and is recorded as cleared), as the WP3 builder and reviewer asked.
- 2026-12-19 Planner, for the lead, not planned here because the files are other modules': the WP3 review suspects
  `examples/water`'s landscape contribution culls casters for each Sun layer without implementing
  `main_shadow_drew` (WATERS), and the WP4 review notes that unread profile notices accumulate one entry per
  replacement when a host never takes them (for GAME-SDK's API work package over WP4).
- 2026-12-19 Owner via the lead, in the lead's words: "The owner wants the maturity ledger, docs/design/maturity.json, brought up to date with what has shipped ... Compare the ledger with the records of Done work packages and the code on main ... claim nothing that a record does not prove. Where a capability's status can only be settled by a measurement or a sitting, plan that as a work package in the owning module instead of guessing."
  - The ledger held nothing of this module. WP2, WP3 and WP4 are now under `work_package_records`, and row F1's `status_record` names the module. No work package or item of this module changed.

- 2026-12-22 Owner on the north star draft, asked which parts to adopt: "Adopt both". The task: adopt "the north star, including the five points from my earlier message, and have a planner add these speed and lighting fixes".
  WP5, the page the first release's scenes open in, is new: the draft's fourth unplanned job. It publishes nothing.

- 2026-12-22 Planner: the design review asked for changes, 3 Must Fix, all in WP5. [Design](DESIGN.md#the-release-page-wp5) and WP5.1 to WP5.4 rewritten.
  - 1: the page's logic is a small script loaded before the Wasm, and the size list is written with the folder.
  - 2: one typed control holds the qualities. The scene's description names it and the recommended choice.
  - 3: one command makes a static release folder whose store is read once. SDK games are out of WP5.
  - All seven suggestions taken. [Detail](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/design-revision-2026-12-22.md).

- 2026-12-22 Planner: the second design review asked for changes, 1 Must Fix, in WP5: River Bend couldn't open in the page as designed.
  - **How it opens.** The page also takes a scene's own `create_game_scene`, as the developer's page does. [The design](DESIGN.md#how-a-scene-opens)
    says what that entry receives, what its page object answers and what River Bend changes.
  - **Files after the first picture.** The size list keeps start files apart from later ones. Progress counts only the first, the page states
    both, and a file that fails after the first picture ends nothing.
  - **Proof.** WP5.1, WP5.2 and WP5.4 cover both. WP5.4 opens a test scene that starts the way River Bend does. WP5.3 is unchanged.
  - All four suggestions taken: a place for a scene's own words, how launch parameters reach the scene, the page's files built into the command, and
    the glossary's *quality preset*. The north star's list for River Bend links to its changes.

- 2026-12-23 Builder, WP5: the release page, `thrum-cook release-folder` and the ring of stones, a test scene that starts the way River Bend does.
  [The guide](../../RELEASE-PAGE.md) is for a scene's owner. Evidence is in `.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP5/`.
  - **Where the page's files are.** They stay in `crates/thrum-app/web/`, which is now a package of its own, `thrum-app-web`. The command has to carry
    them, and depending on `thrum-app` would have put the renderer in the cooker and in every package that tests with it.
  - **New calls.** `Game::content_drawn` (Chrome only, `true` by default) and the page object's `first_picture`, `web::read_exported_store`,
    `sky::open_scene` and `sky::use_store`. The last one lets a scene's own entry build a `SkyGame` with cooked meshes.
  - **Choices the design left open.** The page reads control changes and hands them on, so a scene's own script and the page both see each one. After
    a reload that the visitor asked for with "Try again", the scene starts without a second press.
  - **Seen, not changed.** The SDK's `ExportedStore` (`crates/thrum/src/game/play/web.rs`) now does the same job as `read_exported_store`, and
    could use it. A `SkyGame`'s status readouts now run with each Chrome frame, as on the Mac, and no longer from `report()`.
  - **The first picture is the GPU's.** The poster and progress stay until the GPU has finished the first frame with content, because Chrome can
    compile for seconds after that frame is submitted.
  - **A cost for `WATERS`.** The first time a machine switches the water to a preset, the picture stands still while the preset starts: 8 to 10 s
    on this busy Mac, then 0.2 to 0.3 s once it has run before. Probably pipeline compilation, not traced. The Mac prepares a preset
    beside the running one (`prepare_candidate`), and Chrome has no such path. The recordings are in `cold-quality-5493017ed/` in the evidence folder.
