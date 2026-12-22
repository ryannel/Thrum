# Web shell: the engine carries the browser platform runtime (G3b)

8 November 2026. Moved from the web shell plan on 11 November 2026, when the plans took the orchestrate 1.7.0 shape. The web shell was designed, built and reviewed before the loop, so [the done-when file](DONE.json) has no entry for it and starts at WP2; [the record](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP1-record.md) holds what was accepted and [the log](LOG.md) the reviews. The sections below are unchanged.

Family design: [PLATFORM-RUNTIME.md](../../design/modules/PLATFORM-RUNTIME.md#g3b-world-and-presentation-lifecycle--selected-partial-implementation),
contracts [C02](../../design/CONTRACTS.md#c02-time-and-committed-state--f1-coordinator-w1-world),
[C06](../../design/CONTRACTS.md#c06-gpu-execution-and-lifetime--v1) and
[C11](../../design/CONTRACTS.md#c11-input-audio-and-ui-lifecycle--p1a1u1-with-f1). Sibling: the
[iOS shell](../PLATFORM-RUNTIME-IOS/PLAN.md).
Commission: Thrum Core's routing of daily-review finding D-M3, 8 November (`tmp/g6-boundary/NOTES.md`, "Root routing
for the 8 November daily review"). Design and plan go to Thrum Core before any code.

## Problem

The macOS shell is engine code in `thrum-app`: a game supplies `Game` hooks and nothing else. The browser shell is not.
Of the 1,232 lines in `examples/v1-game/src/browser.rs` and `browser/recovery.rs`, most is platform runtime, not game:
- WebGPU instance, canvas surface and device request;
- the device-loss signal (`GraphicsFault`) and detached reconstruction (`Recovery`);
- surface configuration, resize, late acquisition and present;
- the clock policy: browser timestamps to the world clock, timestamp clamping, visibility and user pause composed, and
  overload recovery;
- frame samples and the 600-sample report.

A second game would have to copy all of it, and two copies of platform policy would drift (review D-M3). This plan
moves it into the engine. The page and what a player sees do not change. The checker changes once, before the move,
to witness the loss policy.

## Boundary

| Stays in the game (`examples/v1-game`) | Moves to the engine (`thrum_app::web`, wasm32 only) |
|---|---|
| The `#[wasm_bindgen]` facade: `create_browser_game`, `create_field_game`, `BrowserGame` and every method the page and checker call, with the same names, arguments and report text; the console panic hook, which is process-wide and belongs to the embedding application | `wgpu::Instance` for `BROWSER_WEBGPU`, the canvas surface, adapter and device request, the capability record |
| `index.html`, its RAF loop, DOM events and input mapping | The device-loss signal and the detached, generation-checked reconstruction with its weak mailbox and explicit retry |
| `GameControls`, parameter files, `apply_parameters`, `edit_control`, `controls_json`, and `demo.observe_time` before each `frame` call, as today | Clock policy: timestamp origin and validation, the backwards-timestamp clamp, visibility ∘ user pause, and when to pause and resume for overload |
| The world's lifecycle: `pause`, `resume_after_drain` and the drain state (`resume_pending`) in `WorldDriver`, exposed to the shell through `WebWorld` | The frame step: reconfigure on resize or `Suboptimal`, advance, encode before acquiring, late acquire, submit, present, poll completion |
| `GameSetup` (valley, field, culling, stars), the authored scene, and a constructor that returns the `Runtime` | Typed counters, status and bounded frame samples (see the report fields below) |
| Cooked valley fetch, material hooks (`dev-material`) and the capture oracle's image checks | The loss gates: capture start and finish, scene-contribution attach, and the `graphics_lost()` query that material reload checks |
| `report()`: every word of the report text, built from the shell's typed fields | |

The page's JS stays the only owner of `requestAnimationFrame`, `visibilitychange` and DOM input. The engine shell
receives timestamps and visibility as calls. It installs no listener and does not touch the DOM beyond the canvas
it is given. Offscreen capture consolidation (`bin/window/capture.rs`, `motion.rs` and `thrum-app/src/sky/capture.rs`)
is separate and not in this plan.

## Shell design

**Shape.** `thrum_app::web::WebShell<W, V>` owns a `thrum_render::runtime::FrameHost<W, V>`, the same runtime the macOS
shell drives, plus the surface, the device, the loss signal and the recovery state. The game builds the runtime once,
in a closure the shell calls with its first device:

```rust
// Sketch, wasm32 only. Not a committed API.
pub trait WebWorld: FrameWorld {
    /// Stop admitting wall time, keeping accepted ticks.
    fn pause(&mut self) -> Result<(), String>;
    /// Resume from `now`, or once the accepted ticks have drained on later drives.
    fn resume_after_drain(&mut self, now: Duration) -> Result<(), String>;
}

pub async fn create<W, V, F>(canvas: HtmlCanvasElement, generation_base: u64, prepare: F)
    -> Result<WebShell<W, V>, String>
where F: AsyncFnOnce(WebGpu<'_>) -> Result<FrameHost<W, V>, String>;

impl<W: WebWorld, V: SceneSource<W::Page>> WebShell<W, V> {
    pub fn frame(&mut self, timestamp_ms: f64) -> Result<(), String>;
    pub fn set_visible(&mut self, visible: bool, timestamp_ms: f64) -> Result<(), String>;
    pub fn set_paused(&mut self, paused: bool, timestamp_ms: f64) -> Result<(), String>;
    pub fn paused(&self) -> bool;
    pub fn graphics_fault(&self) -> Option<String>;
    pub fn graphics_lost(&self) -> bool;
    pub fn request_graphics_recovery(&mut self) -> Result<(), String>;
    pub fn recovering(&self) -> bool;
    pub fn recovery_error(&self) -> Option<&str>;
    // Edits: CPU state only, allowed while lost.
    pub fn host(&self) -> &FrameHost<W, V>;
    pub fn world_mut(&mut self) -> &mut W;
    pub fn source_mut(&mut self) -> &mut V;   // resets transform history, as FrameHost::source_mut does
    // GPU-touching: gated by the loss signal.
    pub fn set_scene_contribution(&mut self, c: Box<dyn SceneContribution>) -> Result<(), String>;
    pub fn begin_capture(&mut self) -> Result<PendingCapture, String>;
    pub fn try_finish_capture(&mut self, c: &mut PendingCapture) -> Result<Option<CapturedPixels>, String>;
    pub fn status(&self) -> WebStatus;
    pub fn samples(&self) -> &[FrameSample];
}
```

- **Lifecycle route: a shell-side trait, `WebWorld`.** `FrameHost` and `FrameWorld` have no pause or resume. Both live
  on the game's `WorldPort` and `WorldDriver` (`host/world.rs`). `WebWorld` is defined in `thrum_app::web`, and the
  game implements it for its inline `WorldPort` by forwarding to the existing `pause` and `resume_after_drain`. The
  drain state (`resume_pending`, and the deferred resume completed inside `drive` once the queue is empty) stays in
  `WorldDriver`, the one owner of world-clock state under C02. The shell owns only the policy around it:
  - visibility ∘ user pause decides when to call `pause` or `resume_after_drain`;
  - an overload report makes it call `pause` then `resume_after_drain`;
  - it keeps the counters.

  `FrameWorld` lifecycle methods were rejected: they would change a `thrum-render` API and bind the macOS and iOS
  worlds, which drive the lifecycle through `WorldControls` requests instead. Callbacks were rejected: they are the
  same contract, but untyped. This route changes no `thrum-render` API and touches neither native world.
- **No `host_mut`.** The game reaches the runtime only through `host()` and the CPU mutators above. Each game edit
  reads and compares through `host()` first, then takes one mutable borrow only when the value changes, as
  `host.rs` does today. `source_mut()` resets transform history, so an unchanged edit must not reach it. Every game edit
  today uses exactly `world()`, `world_mut()`, `source()`, `source_mut()` and `invalidate_history()` (`host.rs`,
  `host/scene_source.rs`), and all five are already public on the runtime. The runtime's GPU entry points (`encode_scene`,
  `advance`, `drive`, `resize_surface`, `poll_completed`, `device_prepare_inputs`, `publish_device`, `publish_visual`,
  `begin_capture`, `try_finish_capture`, `capture_pixels`, `set_scene_contribution`) are then reachable only through the
  shell. The type system enforces the loss policy.
- **No callback trait for the game.** The browser shell has no render thread and no hand-off, so it needs no `Send`
  bounds, `Edits` or `Readback`. The game calls the shell. It is called back only through the preparation closure and
  `WebWorld`. The macOS `Game` trait is unchanged.
- **The frame step's calls exist on the runtime:** `advance`, `advance_without_rendering`, `encode_scene`,
  `can_acquire_surface`, `resize_surface`, `poll_completed`, `pending_frames`, `device_prepare_inputs`, `publish_device`.
- **One threading model.** The world stays `WorldPort::Inline` on the page thread. The browser baseline needs no
  threads (PLATFORM-RUNTIME, browser constraints).
- **Naming.** The device bundle handed to `prepare` is `WebGpu`, so it does not shadow the macOS `thrum_app::Gpu`. The
  game passes its `DEVICE_GENERATION` base to `create`, and the shell numbers generations from it.

**Loss policy.** After loss, `frame` does only `advance_without_rendering`, as now: no poll, completion collection,
resize or encoding. PLATFORM-RUNTIME (G3b) requires observed loss to proceed without GPU calls. Each operation is
classified by what it touches:

| Operation while the device is lost | Policy | Today |
|---|---|---|
| Authority and view edits: solar time, camera yaw and pitch, player input, parameter files and overlay, user pause and visibility | Allowed. They change CPU state only. The replacement device draws that retained state | Allowed: `browser.rs` 390–416 and 604–640; the lost branch of the frame step at 511–520 |
| Capture start and finish | Refused with `graphics device is lost`. A capture outstanding at loss is dropped and reported, as now | The same: `begin_capture` 678–683 and `try_finish_capture` |
| Material reload (`dev-material`) | Refused by the facade with `graphics device is lost`, checked through `graphics_lost()`. A request outstanding at loss is still retired, and the accepted hook is restored on the replacement device, as now | **Changes.** Today the request compiles synchronously on the lost device (`material.rs` `request` → `Candidate::prepare`), then is retired at publication |
| Cooked valley attach | Deferred. While lost, `set_scene_contribution` holds the contribution (a later attach replaces it), and the shell attaches it right after publishing the replacement device, before its first encode. `publish_device` installs free slots, so the no-frames-in-flight check passes. A refusal there is reported in the cooked loader errors (`cooked_status`), where the page and checker already look for cooked failures | **Changes.** Today it rebuilds resources on the lost device at once (`runtime.rs` `set_scene_contribution`). That makes GPU calls while lost; the page attaches before RAF starts, so no refusal occurs today |

The two changes land first, on today's facade, with their checker witnesses (WP1, first work item). The extraction
then carries them unchanged.

**Report fields.** `WebStatus` carries every field `report()` and the facade read today: adapter name, surface format,
configured width and height, device generation, recovery attempts and recovered, `last_frame` (time since the first
timestamp),
user pause, and the counters (callbacks, presented, unavailable, overload events, refused ticks, clamps). `samples()`
is bounded by `FRAMES` (600) and exposes that bound for `complete()`.

**Cost.** The frame step is the same code, moved and made generic, and is monomorphized for the one runtime. The two
`WebWorld` calls happen on play-state changes, not per frame. There is no new allocation, indirection or copy per
frame. The Wasm size change is recorded in WP1, and should be near zero.

**Placement.** A `web` module in `thrum-app`, compiled only for `wasm32` (Thrum Core's ruling, 8 November). A game
author then finds both shells in one crate, they share the counter vocabulary, and the architecture
entry already permits the needed workspace crates (`thrum-render`, `thrum-core`). The clock policy is a pure submodule,
`web_clock` (crate-private, tested natively): a state machine over visibility, user pause and timestamps that returns pause or resume
actions, with no `web-sys`, `wgpu`, `WebWorld` or `FrameWorld` types. It is compiled for `any(target_arch = "wasm32", test)`, so its unit
tests run natively under `cargo test -p thrum-app` and need no wasm test runner. The shell records a play state only after the world
applies it, so a refused resume is asked again. Overload recovery is the shell calling `pause` then
`resume_after_drain` on `WebWorld`; it holds no clock state.

**Report ownership.** The shell exposes typed fields and samples. The game facade keeps the report text (ruling).

## Shared-file seam

Thrum Core reviews these as an exact diff before they land:

| File | Owner | Change |
|---|---|---|
| `crates/thrum-app/Cargo.toml` | Thrum Core (shared crate) | A `cfg(target_arch = "wasm32")` dependency table: `thrum-render`, `thrum-core`, `wgpu` (`webgpu`), `web-sys` (`HtmlCanvasElement`), `wasm-bindgen-futures`. The panic hook stays in the game (Thrum Core's extraction review): the shell must not overwrite an embedding application's process-wide hook. The versions are the ones `v1-game` already pins. The `description` stops saying "Native macOS window" only |
| `crates/thrum-app/src/lib.rs` | Thrum Core | `#[cfg(target_arch = "wasm32")] pub mod web;`, `web_clock` under `any(wasm32, test)`, and the crate doc's "empty on other targets" line rewritten |
| `.config/architecture.toml` | Thrum Core | The `thrum-app` comment names the web shell. The purpose and cost text for `web-sys` ("Browser V1 scene only") and `wasm-bindgen-futures` ("V1 startup only") covers the engine shell. `allowed_workspace_dependencies` is unchanged |
| `tools/xtask/src/main.rs` | Thrum Core | `check_web` also runs wasm32 Clippy on `--package thrum-app` |
| `scripts/check_v1_browser.mjs` | Thrum Core (shared checker) | The loss-policy witnesses (below). They land before the extraction, proven against today's facade |
| `docs/design/modules/PLATFORM-RUNTIME.md` | Thrum Core | One sentence in the G3b section naming the web shell and linking this plan |
| `examples/v1-game/Cargo.toml` | game | `thrum-app` in the wasm32 dependency table |
| `examples/v1-game/src/browser.rs`, `browser/recovery.rs` | game | The two loss-gate changes first; then the facade over `WebShell`, and `recovery.rs` moves into the engine |
| `examples/v1-game/src/host.rs`, `host/web.rs` (new, wasm32), `host/scene_source.rs` | game | `host/web.rs` holds the game's side of the shell: a constructor that returns `Runtime`, `WebWorld` for the inline `WorldPort`, and edit functions over the shell (`set_time_of_day`, `set_camera_*`, `set_scene_camera`, `set_display_overlay`, `set_controls`) with reads (`controlled_position`, `tick`, `camera_orientation`, `time_of_day`). The edit checks are factored out of `host.rs`'s setters so both paths share them: they compare through `&GameScene` and the shell's `source_mut` is taken only on a change. `GameScene::select_camera` is shared the same way. The native wrapper is unchanged and not cfg-gated: the `rg` check covers only the browser facade, which no longer names it |

Not changed: `examples/v1-game/web/index.html` (the page keeps RAF, DOM and input ownership), `web/build.sh`,
`scripts/run_v1_showcase.py`, any `thrum-render` API, the macOS and iOS worlds, and the macOS `Game` trait.

## Loss-policy witnesses

Today's `device-recovery` case already edits during loss and checks retained state. Held controls move the player while
lost, and solar time 18.48 is set while the replacement is pending. After recovery, the paused tick, player position and
time must equal the retained snapshot, while the new generation presents at least 12 frames. It does not change the
camera, and it compares no pixels: only the retry case saves phase screenshots, and it does not compare them. The
checker addition covers the gaps.

**Retained view**, in every recovery round of `device-recovery`, `device-recovery-retry` and `valley-recovery`:
1. While lost, before the restore click, turn the camera through the real `#camera-yaw` control, to a yaw distinct from
   the pre-loss one. Solar time keeps its existing 18.48 edit.
2. After the replacement presents and the world is paused at the retained tick, read yaw and time back from the game
   (`controls_json`, `time_of_day`), not the DOM, and require the edited values.
3. Take state A twice, as A and A′, then three control states:
   - B1: the pre-loss yaw with the edited time;
   - B2: the edited yaw with the pre-loss time;
   - C, then C′: the edited yaw and time again.
   Each state first presents until two consecutive canvas screenshots match (bounded at 30 presents, failing beyond),
   so every state is converged after the history reset its edit set. Then it records two images:
   - a canvas screenshot clipped to the canvas, the presented frame;
   - the capture oracle's readback (`begin_capture`, `try_finish_capture`), whose `generation` must be the new one,
     taken after those presents, so `history_reset_pending` is clear for every state.
4. Require, for both image kinds:
   - A == A′ and C == C′. This controls for determinism, including the transform-history reset the edits set.
   - A == C.
   - A ≠ B1, so the camera is retained.
   - A ≠ B2, so the time is retained.

   If either screenshot repeat fails (A ≠ A′ or C ≠ C′), the screenshot comparison is reported and not claimed. The
   oracle comparison still stands, under the same rule for its own repeats.

**No GPU calls while lost.** Before each destroy, the checker wraps the destroyed device's `create*` methods and its
queue's `submit`, `writeBuffer` and `writeTexture` through CDP and counts calls. Between the loss and the replacement's
publication the count must be zero. This discriminates the two gate changes from today's behaviour, which makes such
calls without error.

**Material reload after loss**, in the `material` case on the development page: after an actual destroy, a fresh
`reload_material` is refused with `graphics device is lost`, starts no compile (`material_report` shows no new
serial), and makes no call on the lost device. After recovery, a reload is accepted and promoted on the replacement device. The existing outstanding-across-loss
step is kept.

**Attach after loss**, a new `valley-late-attach` case with its own navigation, included in `--case all`:
1. Hold the cooked valley's fetch with the CDP `Fetch` domain before navigating.
2. Once `create_browser_game` has returned, destroy the device and wait for `graphics_fault()`, since the lost callback
   is asynchronous. Then release the fetch.
3. The page's `attach_cooked_valley` returns while lost. Require no GPU call on the lost device, and `cooked_status`
   with no draw and no error.
4. When the page reports `Running`, recover through the real restore button. Require the valley drawn on the
   replacement device, with one swap and frames submitted.

## Browser frame admission under load (WP2)

A moving camera should get the first eligible animation callback after a render target becomes
safe. When all targets are still busy, advance the world and drop the view as today. Keep the
in-flight limit, resolution, scene work, capture guarantees and the meaning of presented unchanged.

**Where to look.** In the existing code WebShell reports occupied slots after admission. In
`FrameHost::poll_gpu` the queue callback sets `render_done` before the host can collect the render.
With a pending timestamp batch the host can then submit a resolve and keep the slot in
`Resolving` through map delivery. The numbered Mac path can defer that work. Culling counts
are taken opportunistically, though their copies and maps can still cost time. Check actual
timing demand on the page. A skip alone identifies none of these costs.

**Distinguish the causes.** Use a bounded trace keyed by device generation and submission order.
At admission account for each callback once, separating occupied slots from world, surface and
lifecycle skips. For each busy slot distinguish submission to queue callback, callback to host
collection, resolve and map, and release to next use. Record CPU work including draw reporting,
actual copies and maps by purpose, and outstanding work at both ends of the sample. Queue callback
delay includes browser scheduling. Use timestamp queries where available for GPU execution,
otherwise mark it unknown and vary render work independently to test sensitivity. Never infer
GPU duration from callback gaps. Keep tracing off the ordinary path.

**Release rule.** FrameHost remains the sole owner. At the admission poll reclaim completed
targets before deciding capacity. Keep optional reports in bounded independent storage if they
outlive their render, retaining the original frame identity and order. Under pressure count
unavailable optional samples and keep rendering. Never recycle a pending buffer or abandon a
requested capture. Retire stale callbacks on device replacement. Preserve native timing and
governor semantics. If the measured loss is earlier, remove the demonstrated excess work at its
producer. For example, omit unused diagnostic copies or repeated report construction. A genuinely
busy queue still exerts backpressure. A change to pacing, counters or ring size cannot prove a fix.
Route a cause outside this module's implementation remit to its owner with the reproducer.

**Chrome comparison.** Use the frozen `examples/v1-game` browser scene on hardware WebGPU with
a repeatable moving camera and real animation callbacks. Repeat warmed runs before and after at
the same extent, quality, route, build settings and slot count. Cross draw diagnostics off/on
with timing demand off/on, recording adapter, browser, headless state, load, callback and
submission counts, presents, interval median and p95, and occupied-slot breakdown. Include a
light render control. Require a reproducible reduction in the attributed work or avoidable
blocked admissions at equal output, with the original failing case exercised. Keep inconclusive
busy runs separate. No absolute cadence threshold or display qualification follows from this test.

**Profiler delivery (decision 1).** In both timing-on rows enable the live
[profiler](../CREATOR/DESIGN.md) on timestamp-capable Chrome. Trace the profile window's intake
before eviction, independently of the page's capped report. Match each supported, requested
submission with free report capacity to exactly one usable GPU sample in submission order after
drain. Match device generation, submission and pass timings back to that submission's resolved
queries across slot reuse. Record capacity and outstanding reservations at demand and their
release. A refusal needs evidence of exhausted storage, missing capability or a concrete device
or query failure. An unsupported or faulted run cannot qualify the comparison.

Repeat the delayed-map control with draw diagnostics off and on. Keep profiler demand active
throughout. After fresh samples arrive, delay optional map collection until a request encounters
full storage. Release the maps while the camera keeps moving. Use the reservation trace to
identify the first new submission with space, independently of whether it produced a report.
After drain, reconcile the requested submissions against profiler intake through the end of
the control. Late samples from before saturation cannot count toward recovery.

Compare work at matched diagnostic output and report capacity. Record delivered samples per
submission in each run. Exclude savings from lost reports.

**Empty Sun draws.** [ATMOSPHERE WP26](../ATMOSPHERE/DESIGN.md#empty-sun-draws-wp26)
owns reproduction and repair independently of WP2 admission and WP3 governor feedback.

## Browser GPU feedback without Sun shadows (WP3)

On a timestamp-capable browser requesting timing, a shaded valley must still give the governor
the cost of rendering it. A low Sun behind terrain can leave the pass running. Distinguish that
case from an empty caster list, a clear with no draws and an omitted pass by recording the actual
pass keys and draw activity. ATMOSPHERE owns the Sun shadow pass in `synthetic/shadow.rs`.
If the fault requires changing that pass, give ATMOSPHERE the engine reproducer and first divergent
pass through the lead. Keep the browser acceptance here.

**Find the first loss.** Reuse WP2's bounded trace on hardware Chrome WebGPU on Apple Metal.
With the governor active and profiler off, follow device generation and submission order from
timing demand through graph selection, timestamp writes, resolve, map, validation, publication
and governor observation. Compare expected and recorded keys and report refusal reasons.
In particular, compare `SceneTimingLayout` with the selected graph before `validate_pass_timings`
can cause a layout refusal in `collect_timing`. Check the cost actually reaches the policy.
A persistent quality source can hide a stalled stream. Reproduce before changing the producer
and isolate the first divergence. If WP2 already fixed it, demonstrate the loss on the earlier
revision and retain regression coverage.

**Timing rule.** Derive expected timed work from the selected graph and its execution decisions
for that submission. Retain the expectation with the pending report across slot reuse. An omitted
pass owes no query pair. A Sun shadow pass that encodes no caster draw owes none either: it
reserves no queries, is recorded as cleared, and validation accepts a cleared name only in place
of a Sun layer the layout expects. A pass that only clears writes no valid timestamp pair in
Chrome on Apple Metal, so asking it for one refused every zero-caster submission (WP3, measured
18 December). A pass that encodes a draw owes its pair, including an indirect draw the GPU culls
to zero instances. A scene contribution that culls casters for each Sun layer reports whether it
drew through `SceneContribution::main_shadow_drew`, which defaults to its bounds, and a layer it
left empty is recorded as cleared. Reject missing required data, duplicates and stale generations. Preserve the existing cost and
overlap calculation for remaining work and the fallback when timestamps are unavailable.
Keep WP2's bounded asynchronous collection. Reuse existing per-slot metadata and query capacity,
with at most one walk of the timed passes for validation and no new waits, maps, dummy draws
or per-frame allocations. Preserve native timing and shadow output.

**Chrome proof.** Use a small engine scene on the proving ground with visible receivers and
both placement and impostor casters. Hold camera route, extent, initial policy and scene fixed
across full casting, understory disabled, all casting disabled and restored controls. Also run
a verified Sun shadow pass omission and a low Sun occluded by terrain. Exercise the transition
into shade and back with reports in flight. Keep frozen content unchanged. Record browser,
adapter, timestamp support, settings and per-case callback, submission, refusal and observation
counts before and after. Only the device run proves real WebGPU writes survive asynchronous
delivery. After warm-up require fresh positive finite GPU costs from distinct submissions in
both halves of each steady case, including sustained shade, and after restoration. Drain pending
reports and reconcile eligible submissions with observations and documented exclusions. Fail on
unexplained gaps, layout refusals or stale credit. Callback intervals and repeated source labels
cannot supply samples. A scale or tier change is unnecessary.

## Completed-frame game observation (CREATOR WP7 seam)

Under [the module-list seam ruling](../ARCHITECTURE.md#free-exploration-culling-skygame-contact-light-canopy-shadow-continuity-and-medium-rock-contact),
[`CREATOR` WP7](../CREATOR/DESIGN.md#ambient-and-material-occlusion-on-skygame-wp7) aligns
`thrum_app::web::WebShell`'s completed-frame delivery with `App::keep_sample` and
`Offscreen::completed`: every `FrameSample` drained in `WebShell::collect_completed` (including
samples drained via `poll_completed` / `next_submitted_image`) is buffered in submission order and
delivered to `Game::observe_frame` in `WebShell::frame_game` (cleared on device-generation
replacement) regardless of `Game::frame_timing_demand()`, rather than gating `observe_frame` on
`game.frame_timing_demand() == Some(true)`. Timestamp query demand remains governed solely by
`game.frame_timing_demand()` and `update_profiler` (`writes_report || enabled`), so a `Game` that
leaves `frame_timing_demand()` at `None` (such as `SkyGame`) observes completed-frame selection
metadata while the profiler is off (`gpu_pass_ns == None`, zero timestamp writes, resolves or
readbacks) and receives timestamped `gpu_pass_ns` when the profiler or a report enables timing. This
preserves WP2's frame-slot admission and profiler-intake invariants and WP3's governor feedback.

## Browser profile choice through the shell (WP4)

Owner, 14 December, through the lead: "The SDK exposes the texture profiles the live device will
actually sample, early enough to choose a download." "The game can opt into native compression
where it is supported." "A device replacement, after loss or recovery, may change that choice,
and the game finds out." "A failure names the logical product that was unavailable and the
profiles that were tried."

[CONTENT-LOOP WP24](../CONTENT-LOOP/DESIGN.md#browser-texture-selection-wp24) built the parts and
proved them on a device its probe opened itself: the portable recipe's opt-in
(`DeviceRecipe::compressed_textures`), the one calculation of a
[profile choice](../GLOSSARY.md#profile-choice) (`thrum_asset_gpu::profile_choice`), the download
client's `DevClient::choose`, and the loader's named refusal. None of it reaches a game hosted by
the shell. `recovery::open_canvas_device` never sets the opt-in, so every hosted game gets
Portable alone, and a replacement device tells the game nothing, so a game that fetched for the
old device cannot know to fetch again. This work package carries those parts through
`thrum_app::web`. GAME-SDK's public API on top of it is GAME-SDK's own work package, which will
depend on this one.

**What a hosted game gets.**

- **The opt-in.** A game asks for compressed textures when its shell is created. Both creation
  routes take it: `create_game`, and `PageGame`, which is how `crates/thrum` hosts a game. The
  shell keeps the answer beside the feature mask it already keeps for replacements, so the first
  open, every replacement and every retry send the same request. The recipe already retries once
  without compression when compression alone stops a device opening, and the shell inherits
  that. A game that does not ask sends exactly today's request. The V1 page, the proving ground's
  existing scenes and SDK games do not ask in this work package, so no Chrome baseline moves
  ([HOST's assumption](../HOST/PLAN.md), the exact-baselines rule).
- **The ready point.** The game learns the device generation and what that device enabled before
  the shell needs any content from it. At first open that is `Game::prepare`, which already
  receives the opened device and may await its first fetch there. Nothing about the ready point
  waits for an asset.
- **Withdrawal.** From an observed loss until a replacement publishes, the shell reports no
  choice. A game that asks during loss learns that there is none, never the lost device's.
- **The notice.** Each successful `publish_device` gives the game exactly one notice carrying the
  new generation and what the new device enabled, even when the profile lists equal the last
  ones, because the loader restages for every generation and the download client must choose
  again for it. A candidate that fails, is abandoned or is lost before it publishes gives none. A
  failed attempt uses up its generation number, so the notice after a retry names the generation
  that published.
- **Failures.** A content failure is not a device failure. The loader's named refusal (reader,
  logical name, ordered attempts) and a fetch failure reach the game with their own text, and
  neither sets `recovery_error` or offers Restore, which would invite a retry on a healthy
  device. A failed replacement stays a recovery error with an explicit retry, as now.

**One calculation.** Everything the shell tells a game about profiles comes from the opened
device's enabled features and generation. `thrum_asset_gpu::profile_choice` over those, with the
game's preference, stays the only place a choice is worked out, so the game's download and the
loader of that generation agree by construction. The shell never reports what it requested.

**Where it lives.** The choice state (present, withdrawn, one notice per published generation) is
a pure part of the shell, tested natively like `web_clock`, with no `web-sys` or `wgpu` device in
it. The notice reaches the game through the shell, as `take_attach_error` and
`PageGame::on_attachment_error` do today. `thrum_app::Game` is HOST's contract, implemented by the
Mac and iPhone shells too, and does not change here. `DeviceRecipe`, `profile_choice`,
`DevClient` and the loader are used as built.

**Range.** Chrome with hardware WebGPU. An adapter may offer ASTC, BC, both or neither, and a
replacement may offer a different set from the device it replaces. The Mac and iPhone shells
always request compression and are out of this work package.

**Cost.** The opt-in is read at each device open and the notice is produced at each publication.
Nothing is added per frame: no device probe, readback, allocation or listener.

**Chrome proof.** Two small engine clients on the proving ground, hosted through the shell and
restored through its real recovery path, with CONTENT-LOOP WP24's fixture stores (`full`, and the
ASTC-only and BC-only stores). One client is unchanged: it does not opt in. The other opts in
through `PageGame` and chooses its download from the ready point and from each notice. They are
the kind of client GAME-SDK will write, so what is awkward for them is a finding for this design.
The arms are WP4.2's list. Feature removal on a replacement uses the recipe's restriction, which
only removes features. Software adapters and missing draws fail the run.

## The release page (WP5)

Added 22 December 2026 for [the north star](../NORTH-STAR.md) and revised the same day after its design review. The shell's
`crates/thrum-app/web/index.html` is a developer's page: a grey canvas, one line of status and the control panel. The first release
puts three scenes in front of visitors, in a [release page](../GLOSSARY.md#release-page).

**Range.** Scenes built on the engine's own crates, which all three release scenes are, in Chrome with hardware WebGPU, at a desktop's
and at a phone's width. The starter and the water scenes start through the kit. River Bend has [an entry of its own](#how-a-scene-opens),
fetches data of its own and keeps fetching as the visitor walks, and the page takes both kinds. A game made with the SDK keeps the page
`thrum export --web` writes, with its sound, pointer lock and joining.
The first release may ship before the 3D SDK (decision 14), so carrying those into this page isn't part of it. The developer's page
and `./dev scene <folder> --web` stay as they are.

### What the visitor sees

| State | What is shown | How it is left |
|---|---|---|
| Ready | The poster, the size of the download, what may follow it if anything can, and a start button | The visitor presses start |
| Loading | The poster and progress in bytes | The scene's first picture |
| Running | The scene, with its quality choice if it has one | A fault |
| Unavailable | The film and a sentence saying why: no WebGPU, no adapter, a software adapter or a refused device | It isn't. Trying again can't help |
| Failed | The film, a sentence saying why and a way to try again: a start file didn't arrive, the scene threw an error or the device was lost | Trying again |

There is no "too small to try". A phone with a usable device may start the scene.

- **The logic runs before the Wasm.** A scene's Wasm is most of the download (35 MB for the water scene), so nothing inside it can
  announce it. The states, the sizes, the progress and the choice of quality are one small script with no browser objects in it. The
  page loads that script first, and the check runs the same file under Node.
- **The device is checked first.** The page asks for an adapter and a device with WebGPU's default limits, which is what the portable
  recipe asks for (`DeviceProfile::Portable`), and lets it go again. A visitor whose check fails downloads nothing large.
- **Progress** is counted by one `fetch` that the page puts in place before the scene's script loads. It counts the bytes of each
  [start file](../GLOSSARY.md#start-file) as they arrive. The Wasm, the store client's `BrowserFetch` and a scene's own requests all use the
  page's global `fetch`, so no scene reports progress itself. The browser loads imported scripts and workers without that `fetch`, so
  those small files count when their import finishes, or at the latest with the first picture.
- **The first picture.** The shell's page object gains one answer: whether a frame with the scene's content in it has been presented.
  The poster stays until then. A scene with data of its own holds the answer back until that data is drawn too.
- **Files that come later.** Some scenes keep downloading as the visitor moves. Those files count in neither the start's size nor its
  progress, whenever they arrive. The page states their sum beside the start's size, as the most that may follow.
- **A file that doesn't arrive** is a failure of the page only if it is a start file and the first picture hasn't been shown. After that
  no failed request ends the run. The scene goes on without the file, and may ask for it again. A scene that
  throws has failed, whatever the cause, so it must not throw for a later file.
- **Trying again.** After a lost device it is the shell's own recovery. After any other failure it loads the page again, and what had
  already arrived comes from the browser's cache.

### How a scene opens

The page loads the scene's script after the visitor presses start, and opens the scene by the rule the developer's page already has:
by `create_game_scene` if the script exports it, and otherwise by the kit's entry. It never names a scene.

- **Through the kit.** A scene that registers its builder with `thrum_app::sky::run` writes a description and no script. The page opens
  it by a new entry that reads [the store once](#the-release-folder).
- **Through its own entry.** `create_game_scene(canvas, store, files)` gets the canvas, the address of the store's publication and the
  address of the folder with the scene's own data files. It fetches that data, builds the scene and returns its page object. The script may
  be the one `wasm-bindgen` wrote or one the owner puts in front of it. It holds the canvas, so it can set the canvas's pixel size and
  listen for a pointer.
- **The page object** answers the calls that `export_page_methods!` writes, and the first-picture answer that joins them. A facade
  over `PageGame` gets them all from that macro, and a script in front may answer one itself, such as `key`.

**What River Bend changes,** in its own project, to open here:

1. Its browser code exports `create_game_scene`. That entry fetches the plants, water, walk and floor files from `files`, and does what
   `open_valley` does now.
2. It reads its store through the shell's once-only read, in place of its own `Variant` client.
3. `Valley` keeps its game in a `PageGame` and exports the engine's page methods, in place of its own `frame` and `key`. That gives it
   controls, visibility and recovery. The walking keys still reach its motor.
4. Its description lists the ground cells its first picture waits for as start files, and the rest as later files.
5. A ground cell that fails after the first picture no longer fails the scene. Today it stops the ground cover and `frame` throws.

### The release folder

One command turns a built scene into a [release folder](../GLOSSARY.md#release-folder). It takes three things:

- **The scene's bound Wasm and scripts.** For a scene in this repository, `./dev scene` builds them as it does now. A project outside
  it, such as River Bend, passes the ones its own build made, with its own entry among them.
- **Its cooked store,** if it has one.
- **A description,** a small file its owner writes: the title, the poster, the film, the scene's launch parameters, any script it loads
  for itself (the water's worker is one), its own data files, and the quality control below. The data files are in two lists: those
  the first picture waits for, and those that may follow. It may also name the [scene's own words](#the-scenes-own-words).

**What goes in.** The command runs the store client itself (`thrum_asset::DevClient`) over the cooked store's files, with the
preferences the page's scene will use, and copies the products the client asks for. So the folder, the size list and the browser's
requests come from one selection. No release scene opts into compressed textures, so that is the Portable product of each name.

**The size list** is written last, from the finished folder: the path and size of every file the scene can fetch after the visitor
presses start. It keeps the start files (the Wasm, the scripts, the store's files and the data the first picture waits for) apart from the
later ones. The stated size is the start files' sum. The page's own scripts, the poster, the film and the scene's own words are not in it.
Sizes are those of the files as stored, and progress counts the same bytes, so the two agree on every host. A host that compresses sends
less than the page says.

**Names.** `index.html` is the only file whose content can change under the same name.
- The Wasm and all the scripts sit together in one folder named by their content, so an old script can't meet a new Wasm, whatever
  lifetime a host sets. `index.html` makes that folder the base of its relative addresses, so a scene's own addresses, such as the water's worker
  script, still work.
- The scene's own data files sit together in a second folder named by their content, so the names they have inside it still work. A
  change to one of them renames that folder and not the Wasm's.
- The size list, the store's `head` record, the poster, the film and the files of the scene's own words each get a content name outside those folders, and products keep their
  `cas/<hash>` names. So new assets don't rename the Wasm. `index.html` names the size list, and the list names the `head` record.
- Every address is relative, so the folder works under any path.

**The store is read once.** `create_scene` keeps asking its store for the next publication, which suits the watcher and would make every
visitor's page ask a static host without end. The shell gets a second way in for an exported store: it reads the publication once,
from an address with a path in it, and never asks again. The SDK's `ExportedStore` does the same. The kit's new entry
uses it for every `SkyGame` scene, and it is public, so that a scene's own entry reads its store the same way.

**Where it lives.** The page, its script and the once-only store read are in `thrum-app`. The folder command is a new one in
`thrum-cook`, the authoring tool that River Bend already builds with, over `thrum-asset`'s public client. The page's files are
built into the command, so it runs from any project's folder with no Thrum checkout beside it. It changes no command that is there, and
neither do the scene scripts.

### Quality

A scene offers its [quality presets](../GLOSSARY.md#quality-preset) through one typed text control with choices, of the kind
`water.quality` already is. The description names that control's key and the choice the scene recommends. It holds no list.

| The page needs | Where it comes from |
|---|---|
| The names, in order | The control's `choices` in `controls_json` |
| The current one | The control's value, and `control_changes` after that |
| The recommended one | The description. The control's default can't say it, because the water's follows the launch address |
| To change it | `edit_control` with the key and the name |

- **The first choice** is the one the address names (`quality=`), then the one remembered from the last visit, then the recommended one. The page
  passes over a name the control doesn't have. It makes the choice before it lifts the poster, and a later one without a reload.
  The page reads `quality=` itself.
- **The address.** Scenes read their launch parameters from the page's address, and the water scene stops on a `quality=` it doesn't know. So
  before the scene's script loads, the page puts the description's launch parameters in its address in place of the visitor's. It puts the
  visitor's back at the first picture or a failure. A quality the visitor then picks replaces a `quality=` that is there, so a reload
  and a shared link open with the quality last seen.
- **One control may drive several modules.** River Bend sets its water and its clouds from one choice. A scene that wants the governor
  or a render scale in a preset sets them behind its own control. The page never sees them.
- **A scene that names no control** shows no quality choice. The starter scene is one. In `examples/water`, the scenes with
  `water.quality` can offer it. Its presets are `WATERS` WP36's and are already on `main`, so WP5 doesn't wait for that work package.
- An SDK game has typed controls as well, so this can serve it later unchanged.

**The film** is a file the scene's owner supplies.

### The scene's own words

A description may name one HTML file and one script to go with it. The page shows the HTML beneath the scene from its first load, and
hands the script the page object at the first picture. A demo's sentences, its own controls, its moments and its licence notices go there, so
`SHOWCASE` WP19 and WP20 fill that place and don't change the page.

### Rejected

- **Page logic in Rust, tested as `web_clock` is.** It would arrive inside the file it has to announce.
- **A service worker for caching.** Content names already let a browser keep every file but `index.html`.
- **A graphics-library fallback for browsers without WebGPU.** The engine has no such recipe.

### Proof

The browser proofs open built release folders from a plain static server, under a path, with no development server running. The
server sends files and ignores queries, as a static host does.

River Bend is outside this repository, so a small **test scene** stands in for it. It has an entry of its own, a data file its first picture
waits for, later files it asks for after that, and words with one control. One of its later files can be made to fail.

## Follow-ups

Not planned; it needs its own commission.

- **One device authority.** Agreed with G3t and not built: when `SceneSurface.device` becomes `&DeviceSite`, the shell drops its raw `wgpu::Device` fields and reads the device through the published capabilities' site. [The log](LOG.md) has the entry.
