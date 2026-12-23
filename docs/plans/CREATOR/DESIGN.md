# Creator experience: closing G6

10 November 2026, revised 11 November after
[the design review](../../../.orchestrate/evidence/CREATOR/design-review.md), 17 November for WP3's proofs and 2 December
for [declarations replaced whole](#declarations-replaced-whole) ([log](LOG.md)). Design for the `CREATOR` module in [the module list](../ARCHITECTURE.md).
[Plan](PLAN.md) · [Done when](DONE.json) ·
[G6 decision](../../design/decisions/G6-CREATOR-EXPERIENCE.md) · [Creator guide](../../design/ENGINE-EXPERIENCE.md) ·
[C11](../../design/CONTRACTS.md#c11-input-audio-and-ui-lifecycle--p1a1u1-with-f1) ·
[C12](../../design/CONTRACTS.md#c12-budgets-evidence-and-acceptance--t2-with-all-owners)

## The owner's request

From the 10 November planning task, word for word: "The owner wants work lined up continuously toward the V1 exit
in docs/BUILD-PLAN.md, so builders always have a next milestone ... each module that can start next has its
design, plan and done-when file, so a builder can start it".

The V1 exit this module serves, from [the build plan](../VISION.md#goal-and-exit-rule): "hot reload,
profiler and native/browser demo UI" and "A fresh agent builds a small scene from public docs alone." Gate G6
adds: "One command produces a lit scene, sky, cooked mesh, camera and slider ... Keep that scene to about 100 game
lines, report game lines and zero engine game types."

## Purpose and scope

A creator starts a scene with one command, tunes it through named controls that are the same on the Mac and in
Chrome, sees where frame time goes, and has every mistake explained. Thrum's first outlet is teaching demos on
a website, so a creator's scene has to reach Chrome, not only the V1 game's page.

**Already built** under the G6 decision, and governed by it: the typed controls model (`thrum-controls`) with its
AppKit panel and DOM view; parameter files; the macOS app runner, sky kit and starter; saved-file reload;
the cooked material hook; the exposure-zones overlay; three fresh-agent scenes on the Mac in 114, 76 and 74 game
lines. This design does not reopen those mechanisms.

**Commissioned here**, to close G6:
1. A kit scene runs in Chrome from one command (WP1).
2. A profiler in the demo UI on both targets (WP2). It needs two bounded additions to the frame runtime, so WP2 is
   built after `APPLE-TILE:WP3`; [the frame timing feed](#the-frame-timing-feed) says why.
3. A fresh agent builds a new scene for both targets from the public docs alone, and the gate closes (WP3).

**Follow-up (WP4).** Keep the three slow material-hook regressions listed in the plan in the fast tier with a
smaller fixture.

**Not commissioned:** the clipping and shadow-cascade overlays, parameter files as a cooked product kind, a
browser-hosted editor, shader hot reload on the public page, iOS. The G6 decision lists them as held or parked and
they stay so.

## Cues

| Cue | Where it must hold | Bar |
|---|---|---|
| U1 One command, one URL: the starter's lit ground, sky and cooked mesh draw in Chrome with their sliders | Chrome on hardware WebGPU on this Mac; `examples/starter` and a copied scene folder | As direct as serving a Bevy example with trunk or opening a three.js example |
| U2 Same controls: keys, groups, display values and refusals match the Mac panel; a parameter file applies the same way | Every control the kit declares; valid, invalid and misspelt keys | One model, two views; no control exists on one target only |
| U3 Edits reach the page: a saved asset is re-cooked and drawn without a page reload, and a refused edit keeps the last good generation and says why | Mesh and texture edits; a rename that breaks a placement | The existing Mac behaviour, in Chrome |
| U4 Where the time goes: the frame-callback interval, CPU stages and GPU passes are readable in the panel and the page; every number is current, and a row without one says why | The starter on Mac and Chrome and the V1 valley on Mac; runs longer than the first 600 frames; the profiler switched on and off while frames run; a lost and replaced device | Unreal's `stat unit` and `stat gpu`: after an edit a creator can tell which pass got slower |
| U5 A first scene from the docs alone: about 100 game lines, no engine game types, no reading of engine source | Mac and Chrome; a scene the docs do not already contain | A new user's first hour with Bevy's or three.js's quick start |
| U6 Mistakes are explained by object, cause and next step | A misspelt control key, a missing or renamed asset, a material compile error, a missing asset store, a lost device; on the Mac, a renderer asked for and not given (WP11) | The existing Mac diagnostics, on both targets |

## Techniques and evidence

### A kit scene in Chrome

**Mechanism.** The sky kit (`thrum_app::sky`) gains a web runner on the engine's web shell (`thrum_app::web`),
which already carries the V1 page: canvas surface and device, loss gating and reconstruction, clock policy and
the frame step ([web shell plan](../PLATFORM-RUNTIME-WEB/DESIGN.md#boundary)). That plan parked "a second game in
Chrome" with the starter as its candidate; this is that commission.

- **The kit is the embedding application.** The web shell's boundary leaves the `wasm-bindgen` facade, the page,
  its animation-frame loop and DOM input with "the game". For kit scenes the kit supplies all of those once, so a
  scene's own source is the same file on both targets and gains no web lines. The shell's rule stands: the engine
  shell installs no listeners; the kit's page does.
- **One controls model.** The page renders the DOM view `thrum-controls` already has and applies edits through
  the same checked path as the Mac panel and parameter files. Nothing about a control is declared twice.
- **Cooked assets come from G5's dev server.** The page fetches the Portable products of the scene's cook through
  the existing Wasm client, and a new generation swaps in at a frame boundary, as the V1 page already does. The
  kit attaches cooked content through `thrum-asset-gpu` as on the Mac.
- **One command.** The existing `./dev scene <folder>` and `./dev starter` grow a web form that builds the scene
  for `wasm32-unknown-unknown`, cooks and watches its assets, serves the page and the store on loopback, and
  prints the URL. Its spelling is the builder's choice; the docs and the check name it.

**Alternatives considered.** A separate web starter with its own page and facade would double the game code and
fail U2 by construction. Deferring to the V1 page (the G6 decision's earlier recommendation) leaves every later
demo scene without a browser path, and `SEA` and `CLOUDS` need one. Compiling the Mac runner to the web is not
possible: it owns an AppKit window and display link.

**Check that it can work.** Every part already runs in Chrome for the V1 game: the shell, the DOM controls,
`?params`, the fetched cooked valley and live asset edits. The starter already depends only on `thrum-app`. What
is new is the kit's facade and page, and gating the kit's Mac-only pieces (`file_watch`, the AppKit panel,
offscreen capture) by target. The material hook stays a development-page feature, as the G6 decision ruled.

### The profiler

**Mechanism.** A profiler group in the controls model, shown by both views: one toggle, off by default, and one
table of rows. The profiler times nothing itself. CPU and GPU numbers come from one authority, the frame host's
completed frame sample (`FrameSample`, from `FrameHost::poll_completed`). Interval rows come from the callback
record each shell already keeps.

| Row | Source | What the label says |
|---|---|---|
| Callback interval | The timestamps a shell is handed for its admitted callbacks: the display link on the Mac, the animation frame in Chrome | "callback". It is when the shell was asked for a frame, not when the display showed one |
| Presented and missed | The shell's counts of callbacks that ended in a present call and of those that did not | "present calls", not displayed frames |
| World tick, Extract, Upload | `tick_cpu`, `extract_cpu`, `upload_cpu` | A still scene has no world, and its World tick row says so |
| Encode + submit | `encode_cpu`, which the runtime measures as one span across encoding, finish, submit and completion registration | One row with the combined name |
| One row per GPU pass | The pass-name timing of the same samples, as `APPLE-TILE:WP3` delivers it, with the present pass | The graph's pass name |

Physical display cadence is not a profiler row. It stays with `PLATFORM-RUNTIME-MAC`'s attended protocol. Submit is
not split from encode: the split would add a timer to the frame path for a number no cue needs. A creator case
where submit dominates would reopen that, as a proposal to the frame runtime's owner.

Each number is a median over a stated window of the most recent completed frames, refreshed a few times a second,
off the frame path.

**Unavailable is a value.** A row without a current number shows its reason, never zero and never an old number:
the adapter has no timestamp queries, the profiler is off, the frame's timing batch faulted, or no frame has
completed lately (a paused or hidden page, a lost device).
[Chrome coarsens timestamps](https://developer.chrome.com/blog/new-in-webgpu-121) to 0.1 ms steps unless its
developer flag is set, and the page cannot ask which it got. So the readout takes the step from the values in its
window and shows a pass below one step as "< 0.1 ms".

**The table is a new control kind.** A readout today is one number declared at startup. GPU rows are named by the
graph and change with the scene, and a row must be able to hold a reason. So `thrum-controls` gains a read-only
table: an ordered list of label and text rows that the app replaces whole. Both views draw it, and a person's edit
or a parameter file is refused by key as for a readout.

#### The frame timing feed

The review found three things the existing interfaces cannot do. Each is settled here; the interface is also in
[the module list](../ARCHITECTURE.md#interfaces).

1. **Fresh samples.** The web shell keeps only the first 600 completed samples of a device generation, for the V1
   page's report and its capture records; the Mac shell keeps a run history. Both keep those meanings. At the
   point where each shell drains completed samples, every sample also goes once, in submission order, to a
   **profile window** in `thrum-app`: one bounded type for both shells that holds the most recent frames and
   knows how old its newest sample is. The table reads only this window. The window is fed only while the
   profiler is on, and it is emptied when the profiler is switched or the device is replaced, so a number never
   outlives the frames it came from.
2. **Timing demand.** The frame host gains one switch that says whether frames are timed. It is on by default,
   which is today's behaviour, so tests, benches, the iOS shell, capture and offscreen runs change nothing.
   - *Off.* The next encoded frame writes no timestamp and submits no resolve or readback. Its sample still
     completes, and says GPU time was not requested. That is a third reason beside "unsupported" and "faulted".
   - *Frames in flight at the switch* finish as they were encoded: a timed frame still resolves and reports.
     Nothing is cancelled, so off is complete once the frames in flight have drained.
     [`wgpu-profiler`](https://github.com/Wumpf/wgpu-profiler) handles the same switch the same way.
   - *On.* The next encoded frame is timed. Rows say they are waiting until its sample arrives.
   - *Device replacement.* The switch is the host's state, not the device's, so it carries over. Batches of the
     lost generation are discarded as today.
   - *Prepared, not created.* Each slot keeps its query set and two small buffers whether timing is on or off,
     as today, so switching on creates no GPU object during play.
3. **Who asks.** Only the window and page shells in `thrum-app` turn demand off, and only for an app that
   declared the profiler group, while its toggle is off, in a run that writes no frames report. A run that
   writes one (`THRUM_REPORT`, the Mac qualification command, the V1 page's 600-sample report) keeps demand on
   throughout. The Mac qualification protocols therefore measure the path they measure today, which does
   strictly more work than the default. The window title's GPU part says timing is off instead of showing zeros.

**Ownership and order.** The switch and the "not requested" reason are the only changes this module makes in
`thrum-render`. WP2's builder makes them, by the seam ruling in the module list, once `APPLE-TILE:WP3` is Done.
`APPLE-TILE:WP2` reschedules encode, acquire, submit and completion, which are the functions the switch touches,
and `APPLE-TILE:WP3` replaces the positional GPU slots with pass names in every consumer. Building earlier would
put a second writer in those functions while protected work is in flight, and would hand `APPLE-TILE:WP3` one more
consumer to migrate. Once built, the switch belongs to the frame runtime and its owner. Tests in `./dev check`
hold its behaviour, so later runtime work keeps it. Graph passes take their timestamps through the one optional
batch the switch controls, so they obey it without knowing the profiler exists; timing gathered another way, such
as a native segment's, is not gathered while the switch is off. This module owns the profile window, the group
and the rows.

**The valley.** The kit declares the group for kit scenes. The V1 game opts in with one call in
`examples/v1-game`, which is the only edit this module makes there. WP2 proves the valley on the Mac; its page is
proved on `SHOWCASE`'s route.

**Alternatives considered.** A separate overlay drawn by the engine would need a text renderer the engine does
not have and would differ between targets. External tools (Instruments, Chrome's tracing) stay the deep tools;
the V1 exit asks for a profiler a creator can read in the demo UI. A profiler that only hides its rows fails "off
is free", because the runtime would keep writing and reading back timestamps. Building the readouts now on the
positional slots, and the switch later, would be migrated once and reviewed twice.

**Check that it can work.** The Mac title already formats these samples, and the render crate already resolves
timestamps per pass. Every timed pass takes an optional timing batch, so an untimed frame is an existing code
path (a device without timestamp queries runs it today). The frame host survives device replacement as one
object, so its switch does too.
[Bevy's render diagnostics](https://docs.rs/bevy_render/latest/bevy_render/diagnostic/struct.RenderDiagnosticsPlugin.html)
and `wgpu-profiler` both report per-pass GPU time from timestamp queries as an opt-in that degrades to CPU time
alone.

**Reading a change.** GPU passes share one device, and some rows hold more than one job: the forward pass
includes the sky draw and a scene contribution's work. So a change is read against the row's own spread across
repeated runs with no change, not against zero. These rows are coupled and may move together: the forward pass
with any material or mesh edit; every GPU row when the machine's GPU is shared or warm; Encode + submit with the
number of passes. WP2's inspection uses two changes whose row is known beforehand, and both run today:
pausing the valley's world (`world.paused`) lowers World tick, and an edit to the starter's material hook that
adds fragment work raises the pass that draws the cooked mesh.

### The fresh-agent proof

The fresh agent is a separate new session that the lead commissions for WP3.1 from
[the brief](../../../.orchestrate/evidence/CREATOR/WP3-fresh-agent-brief.md). It is never the work package's builder or reviewer, nor a
subagent of either. The builder has seen the work. The reviewer cannot be fresh either: the review skill and the
project's instruction files load engineering guidance before a reviewer reads any item.

The fresh agent works in a scratch clone of a named commit. It reads only the three public documents (the README,
the creator guide and the starter's README) with whatever those tell a creator to run, copy or edit, which
includes the starter folder and the two root files the starter README has a creator edit. The instruction file
its host loads by itself (`AGENTS.md`) is allowed, because a creator's own agent gets it too and it names no
engine item; the agent follows none of its links. It leaves a record: every file it opened, in order; every
command; the scene source and its registration diff; the game-line count; every engine item the scene names; its
friction; and captures from both targets.

The builder retains that record unchanged under `.orchestrate/evidence/CREATOR/m3/fresh-lead/` (a later run beside it as
`fresh-lead-<date>/`) and cites it. The reviewer judges the record and need not be fresh: it reads the read log
and friction against the limits above, checks the retained scene against the item, and runs that scene itself on
the reviewed checkout, offscreen on the Mac and in Chrome, so the frames it judges are its own. Blocking friction
(a step that needs engine source) fails the item. Other friction is recorded and either fixed or listed as a
known limit.

A record stays valid while no step its agent used has changed. An edit to the three documents that removes
friction the record names does not void it. A changed command, file name or key on the creator path does: the
builder then ends `BLOCKED needs_context` and the lead commissions a new run.

That the agent was fresh rests on the lead's commission and the agent's own read log; no later reader can observe
it. The sign that it was not is a scene that names an engine item the three documents and the starter folder
don't show, and the reviewer looks for that.

**The on-glass check** (WP3.4) needs a person only for setup: the built-in display unlocked and awake, with Screen
Recording and Accessibility permission already granted to the process the agent runs. The agent then launches the
starter, drags the slider with synthetic pointer events, saves the files, and captures the real window and panel
by window id. An offscreen frame does not stand in for the window. Without the Accessibility grant a person does
the drag and nothing else. Agents never change a grant.

The route is the module's window driver, `.orchestrate/evidence/CREATOR/m3/window_journey.py` with `window_ui.swift`
beside it, for the builder and the reviewer alike. A reviewer reads both first, because the builder wrote them,
then runs the driver on the reviewed checkout and judges its captures. Computer Use is not a route. It cannot
select the starter, which `./dev starter` runs as an unbundled executable, and with the same executable wrapped in
an app bundle it shows the scene window but not the panel. The starter stays unbundled: that is how a creator runs
it, and a bundle would not have made the panel reachable.

### Fast material-hook regressions

Use a cooked placement just large enough to distinguish the material on a submitted draw. On both direct and
indirect submissions, observe the newest hook requested before the first frame drawing with the placement,
non-finite hook factors yielding the placement material, and the last accepted hook drawing on a replacement
device. The outstanding reload retires and a subsequent reload draws. Prove request ordering, validation and
queue assertions on the CPU where they can be decided there.

The focused nextest selector follows each regression by the start of its test function name, across workspace
packages and test binaries. Every case that carries part of the original proof, including a CPU split, uses
the corresponding prefix.

- `requests_before_the_first_frame_`
- `a_hook_that_writes_non_finite_factors_`
- `a_replaced_device_draws_the_last_accepted_hook_`

Run the focused batch with the workspace build and the default nextest scheduler and ten-second timeout.
Running nextest directly makes the batch result its first attempt. Record concurrent load with the batch and
keep the one-at-a-time timings as a separate measurement. Match the executed test names to the coverage of
each original regression in the disposition record.

## The system as it runs

| State | Owner |
|---|---|
| Control declarations, values, revisions and refusals | `thrum-controls` (this module). An app may [replace its declarations whole](#declarations-replaced-whole) |
| Parameter and material files and their reload | `thrum-app` (this module) |
| The scene shell on Mac (`app`) and web (`web`), and the kit's runners and page | `thrum-app`; the shell's frame, clock and loss policy stay as the platform plans define them |
| Cooked products and the dev server | `CONTENT-LOOP` |
| Frame samples, GPU pass timings and the timing-demand switch | The frame runtime in `thrum-render`. WP2 adds the switch there under the seam ruling; this module then only reads samples and sets the switch from its shells |
| The profile window, the profiler group and its rows | `thrum-app` and `thrum-controls` (this module) |
| Callback timestamps and present counts | Each shell, as the platform plans define them; the profiler reads them |
| A scene's game code, assets and parameter file | The creator |

A web frame is the V1 page's frame: the page's animation-frame callback passes a timestamp to the shell, which
steps the world, encodes, acquires late, submits and presents. The kit adds nothing per frame except the
existing controls change scan, which returns nothing when no control changed. With the profiler on, each completed
sample is also copied into the profile window, and the table is rebuilt a few times a second.

**Creator journey.** Copy the starter folder, edit `main.rs`, the assets and the parameter file, run the scene
command for the Mac window or the web form for a URL, tune with the panel or the page, turn the profiler on to
see what an edit cost.

## Risks

| Risk | Early sign | Wrong substitute to refuse |
|---|---|---|
| The kit's web runner needs scene-specific web code | `cfg(target_arch)` appears in `examples/starter/src` | A second starter for the web |
| Chrome draws a fallback instead of the cooked scene | The page reports a drawn generation but the mesh is absent | Passing on status text alone; the check must read pixels |
| The profiler measures itself | Frame time shifts when it is turned on | Hiding the cost; the paired on/off run records it |
| A readout shows the first 600 frames for ever | A row does not move after a load change late in a run | Reading the shell's report buffer; the check changes the load after frame 600 |
| Off only hides the rows | Resolve submissions continue with the profiler off | A UI flag; the switch is on the frame host and tests count the timestamp work |
| A switch mid-run strands a frame | A frame slot never frees after a toggle | Draining or waiting on the GPU at the switch; frames in flight finish as encoded |
| An interval row is read as display cadence | A label says "display", "refresh" or "fps" | Renaming the callback interval; the row names its source |
| Coarse browser timestamps read as zero | GPU rows show 0.0 ms in Chrome | Showing zero; the row states resolution or unavailable |
| The fresh run passes because its agent already knew the engine | The friction log is empty, or the scene names an engine item the three documents don't show | A run by the builder or the reviewer standing in for the commissioned agent |

## Performance

Controls are a few dozen values. While on, the profiler adds one timestamp pair per graph pass, one resolve and
readback per frame (today's cost on every frame), one sample copy per completed frame, and a bounded table
rebuild off the frame path. While off it adds one branch per frame. Its cost is recorded by a paired on/off run
on the valley, alternating order, with the spread of repeated identical runs beside it. The web
runner adds no per-frame work beyond the V1 page's. No budget is set. Startup of the web form (build, cook,
first cooked draw) is recorded as a tripwire.

## Open questions

- Whether saved parameter files should reach the page without the reload button. Not needed to close G6; the
  page keeps `?params` and the button.
- Whether the profiler should also report memory. Left until a consumer asks.
- Whether the V1 page should write its 600-sample report only on request, so its default run is untimed.
  `SHOWCASE` settles it when it plans the exit route.

## Ownership

Moved from the module plan on 11 November 2026, unchanged.

This module owns `crates/thrum-controls`, the kit, runners, page, profile window and file reload in
`crates/thrum-app`, `examples/starter`, the `scene` and `starter` commands, and the creator docs (`README.md`,
`docs/design/ENGINE-EXPERIENCE.md`, `examples/starter/README.md`). It uses the web shell's frame, clock and loss
policy unchanged.

`GAME-SDK` WP30 adds [declarations replaced whole](#declarations-replaced-whole) to `thrum-controls` under
ruling 18 of the module list.

It reads frame samples from `thrum-render`. In WP2 only, under
[the seam ruling](../ARCHITECTURE.md#interfaces), its builder adds the timing-demand switch and the "not requested"
reason to the frame runtime, and one call in `examples/v1-game` that declares the profiler group. In WP7 only, under
[the SkyGame contact-light seam ruling](../ARCHITECTURE.md#free-exploration-culling-skygame-contact-light-canopy-shadow-continuity-and-medium-rock-contact),
its builder wires completed-frame `Game::observe_frame` delivery in `thrum_app::web::WebShell` without forcing GPU
timing demand on while the profiler is off ([`PLATFORM-RUNTIME-WEB`](../PLATFORM-RUNTIME-WEB/DESIGN.md#completed-frame-game-observation-creator-wp7-seam)),
applies indirect-only material occlusion and occlusion-only `orm.gb` gating in `thrum-render`, and adds cooked
material occlusion placements and `CookedSurface.occlusion` in `thrum-asset-gpu`. WP9 and WP10 add [pass ownership](#system-costs-wp9)
to the timing feed while keeping structural graph plans free of timing attribution state. WP11 adds
`Game::prefers_apple_tile` and read-only facts to the device's record, [as designed](#asking-for-the-recipe). Any other change
to the frame runtime, the shells' policy or the V1 game goes in the log as a proposal for the module list.

## Declarations replaced whole

Added 2 December 2026, from [a design review of `GAME-SDK`](../../../.orchestrate/evidence/GAME-SDK/design-review.md).
This module plans no work package for it. `GAME-SDK` WP30's builder builds it in `thrum-controls` under
[ruling 18](../ARCHITECTURE.md#seam-rulings-for-track-8), and once built it belongs here.

**Why.** An app declares its controls once, before its first frame, and the AppKit panel builds one widget
for each declaration when the shell opens it. After that the panel only brings values up to date. From
`GAME-SDK` WP30 a rebuilt game [is loaded into the running Mac process](../GAME-SDK/DESIGN.md#code-that-reloads),
and it may give a slider another label or range, or declare a control more or fewer. The panel would go on
showing the old label and offering the old range beside rules that read the new setting.

**Mechanism.** The model stays the one authority for what is declared (U2), and the views follow it.

- **The model takes a new set of declarations in place of the one it has, whole.** The app declares the
  new set as it declared the first, each control with its default, and the model's declarations are
  those from then on. No control is edited in place, and no merge is made by key. The model counts its
  replacements, and a view reads that count where it reads the revision of values.
- **Values are the app's to put back.** A replaced model holds each control's default. The app that
  replaced the set sets the values it keeps, through the same checked path as any edit from code, so a
  value outside a control's new range is refused there as it is today.
- **A handle is of one set.** A handle given before a replacement names nothing after it, and the app
  keeps the handles its new declarations return. An edit a person made in a view that the app had not
  yet taken when the set was replaced is dropped, and is never applied to the control that took its
  place. A parameter file is applied by key, as today, against the set that stands.
- **The AppKit panel builds its controls again inside the panel it has.** Where it brings values up to
  date, it sees that the declarations were replaced and builds its rows, groups and widgets from the
  model as it did when it was opened. The panel is the same AppKit window: its window number, its place
  and whether it is shown do not change, and it takes the size its new rows need.
- **The DOM view is not changed.** Nothing replaces a model's declarations in a page that lives on: a
  rebuilt game in Chrome reloads its page, which builds the view from the new model as at any start.

An app that never replaces its declarations, which is every app before `GAME-SDK` WP30, sees no change:
the count stays where it started and the panel never builds its controls again.

**Proof.** `GAME-SDK` WP30 carries it, in the "a setting's control changed" case of
[its work-package list](../GAME-SDK/DESIGN.md#the-work-packages).

## A burst of material edits draws the newest hook regardless of compiler scheduling (WP5)

In the first workspace run on `f4096dc5fffe` the burst test expected immediate supersession of serials 2,
3 and 4 and saw only 3 and 4. `MaterialReload::request` starts a worker, which may finish the first
compile and take serial 2 before the caller queues serial 3. Consecutive requests do not establish that
the first compile is still outstanding.

Use the existing CPU queue tests to establish that a compile is in progress and a burst replaces the
waiting job before it can start. Exercise submission separately on the compact cooked placement from WP4,
through both direct and indirect draws. Queue five requests before driving the next frame. Collect outcomes
across requests and submissions so either worker ordering is valid. The four older serials each report
supersession once and the newest reports promotion once. On each path, the rock's pixels from the very
submission that reports promotion must distinguish the newest hook from the previous material and the
older hooks. After that submission the accepted hook's name must match the newest request.
The test's elapsed-time guard bounds a hang.

The compact proof replaces `cooked_material_gpu::a_burst_during_a_compile_compiles_only_the_outstanding_and_the_newest_request`
in the default workspace suite. Verify from the diff and test registration that `v1-game::it` no longer
runs the full-scene burst.

## Forest viewer controls (WP6)

Bind weather, hour and time-lapse to the same typed edits on the native panel and browser page. Coalesce slider
edits at the tick boundary. Each view reads the accepted weather, hour and rate from ENVIRONMENT's committed page.
Offer clear, overcast, low mist, fog and rain, direct hour selection, and ordinary, held and accelerated time.
Keep the camera usable when the controls close and after resize or focus loss. [Weather and day state](../ENVIRONMENT/DESIGN.md).

Judge the interaction on the ENVIRONMENT WP2 proving ground against the starter's Sun controls. The Mac panel
shows the named slider and its value beside the scene window. Chrome shows them with the canvas on the same page.
Observe those surfaces while operating the controls. With clear skies and sunset held, save a parameter file containing just
the hour setting at 06:00. Reload it with `L` in the Mac scene window or **Reload parameters** on
the Chrome page opened with `?params=<file-url>`. Compare the visible hour and lighting to the hour ENVIRONMENT published
on the accepting tick. Use T2 fixed checkpoints for the weather and light and realtime output for the change
in solar motion. SHOWCASE WP16 reuses the bindings and judges their effect in the populated forest.
[Mac starter interaction](../../../.orchestrate/evidence/CREATOR/m3/window-attended/README.md) ·
[Chrome starter page](../../../.orchestrate/evidence/CREATOR/m1-r1/page.png) ·
[T2 evidence modes](../T2-CAPTURE/DESIGN.md#outcome-and-proof-boundaries).

## Ambient and material occlusion on SkyGame (WP7)

Screen-space ambient occlusion is already on the default Mac and Chrome showcase path by owner
decision (`ATMOSPHERE` WP14), and `FrameSample.ambient_occlusion` already carries
`AmbientOcclusionSelection` (requested setting, resolved method, radius in metres and fallback
reason) alongside `gpu_pass_ns`. Four gaps kept a game built on `thrum_app::sky::SkyGame` from
grounding contacts cleanly on Metal and WebGPU:

1. `ground_scene` in `crates/thrum-app/src/sky.rs` left `SyntheticScene.ambient_occlusion` fixed at
   `AmbientOcclusionRequest::Off`, and `SkyGame` offered neither a builder method to request
   ambient occlusion nor a public completed-frame readout of the resolved `AmbientOcclusionSelection`
   and AO GPU pass cost.
2. `ProfileWindow::rows` (`crates/thrum-app/src/profile/window.rs`) omitted `sample.ambient_occlusion`,
   so turning the profiler on in Mac or Chrome showed GPU pass timings without naming the active AO
   method, radius or fallback reason (for example, a ray-traced AO request falling back to
   screen-space AO on Chrome WebGPU).
3. In `crates/thrum-render/src/shaders.rs`, `@opaque_forward` and `@opaque_ambient` passed raw
   `orm.r` into `indirect_radiance` and `ambient_indirect` without multiplying by
   `material.surface.x`.
4. `MeshPlacement` (`crates/thrum-asset-gpu`) always bound the white `defaults[1]` fallback to
   `orm_textures` (`@group(2) @binding(3)`), set `MaterialRecord.surface[0] = 1.0`, and omitted
   `occlusion` from `CookedSurface` in `material.wgsl`. Games forced to darken `base_colour` in a
   hook darkened direct sunlight as well as ambient sky light, producing an unnatural dark paint
   ring around contacts in direct Sun.

### Mechanism

Under [the module-list seam ruling](../ARCHITECTURE.md#free-exploration-culling-skygame-contact-light-canopy-shadow-continuity-and-medium-rock-contact)
and [browser completed-frame game observation](../PLATFORM-RUNTIME-WEB/DESIGN.md#completed-frame-game-observation-creator-wp7-seam),
serialized after [`COOKED-DRAW` WP8](../COOKED-DRAW/DESIGN.md#off-camera-static-meshes-and-single-level-surfaces-wp8):

- **`SkyGame` ambient occlusion request, Metal ray-query admission and observation (`crates/thrum-app`).**
  - Re-export `AmbientOcclusionMethod`, `AmbientOcclusionRequest`, `AmbientOcclusionSelection` and
    `RayStructureSelection` from `thrum_app::sky`. Add
    `SkyGame::with_ambient_occlusion(self, request: AmbientOcclusionRequest) -> Result<Self, GameError>`
    (or checked builder stored and validated with `GameError::InvalidScene` on non-finite or
    non-positive enabled radii; defaulting to `AmbientOcclusionRequest::Off` when omitted so
    existing starter and kit scenes keep their pixels and device recipe).
  - *Mac Metal ray-traced AO admission across window, capture and offscreen launches:* When
    `SkyGame`'s request prefers `AmbientOcclusionMethod::Traced`, `impl Game for SkyGame` returns
    `&[HardwareRequest { feature: HardwareFeature::RayQuery, required: false }]` from
    `Game::hardware_requests` and `&[HardwareFeature::RayQuery]` from `Game::prefer_apple_tile_with`
    (remaining `&[]` for `Off` and `ScreenSpace` so existing kit and starter runs stay on the
    default `Portable` recipe). Add `SkyGame::headless_device(&self)` (or `sky::headless_device_for(&game)`),
    leaving `sky::headless_device()` unchanged for `Off` / `ScreenSpace` callers, and use it in
    `sky::capture`, `sky::live_capture` and `Offscreen<SkyGame>` launches so headless Metal opens
    with optional `HardwareFeature::RayQuery` and `with_preferred_recipe(Recipe::AppleTile)` when
    `RayQuery` is enabled on the opened device. On eligible Apple-tile Metal hardware, requesting
    `Traced` resolves to `method: Some(AmbientOcclusionMethod::Traced)` with `fallback: None`; when
    ray queries or `AppleTile` are unavailable (including Chrome WebGPU or restricted Metal),
    `AmbientOcclusionSelection::resolve` falls back cleanly to
    `method: Some(AmbientOcclusionMethod::ScreenSpace)` with the `RayStructureSelection` reason.
  - *Completed-frame and endpoint observation across Mac and Chrome:* Expose a shared read-only
    observation handle (`AmbientOcclusionReport` / `SkyGame::observe_ambient_occlusion`) seeded in
    `SkyGame::build_host` and on device recovery from `host.ambient_occlusion_selection()` (so
    endpoint-only `sky::capture` and `sky::live_capture` runs that render via `draw_endpoint` /
    `capture_pixels` report the prepared `AmbientOcclusionSelection`, and drain any completed
    `host.poll_completed()` samples into `SkyGame::observe_frame`), updated on Mac in `WindowGame`
    (`App::keep_sample`) and `Offscreen::completed`, and updated in Chrome by `WebShell` delivering
    every drained `FrameSample` in `collect_completed` / `frame_game` (including `poll_completed` /
    `next_submitted_image`) to `Game::observe_frame` in submission order without requiring
    `Game::frame_timing_demand() == Some(true)` (keeping `SkyGame::frame_timing_demand()` at `None`
    so `WP2.4` and `WP2.5`'s zero-timestamp profiler-off invariant holds).
  - *Multi-pass AO GPU duration:* Define `AmbientOcclusionReport`'s timestamped AO GPU duration
    (`ao_gpu_ns: Option<f64>`) as the sum across all executed graph passes belonging to the active
    AO method in `sample.gpu_pass_ns`: for `AmbientOcclusionMethod::ScreenSpace`, the executed
    `screen-space occlusion *` passes (`"screen-space occlusion depth"`,
    `"screen-space occlusion depth mip 1"`, `"screen-space occlusion depth mip 2"` when present for
    the extent, `"screen-space occlusion gather"` and `"screen-space occlusion resolve"`); for
    `AmbientOcclusionMethod::Traced`, the three traced AO passes (`"ambient receiver raster"`,
    `"traced ambient visibility"` and `"traced ambient visibility filter"`). Report `Some(0.0)` when
    AO is `Off` on a timed sample, and `None` when GPU timestamps were not requested, are
    unsupported or faulted.
- **Profiler readout on Mac and Chrome (`crates/thrum-app/src/profile/window.rs`).** Append an
  `"Ambient occlusion"` row immediately after the four CPU stage rows (`"Encode + submit"`) and
  before the `GPU <pass>` rows so existing `WP2` row indices and `GPU `-prefix filters stay intact.
  Derive its text from the latest sample's `AmbientOcclusionSelection`: report `"off"`, or the
  resolved method (`"screen-space"` / `"ray-traced"`), radius in metres and any fallback reason
  (`requested -> resolved (reason)`), honouring the existing `"profiler off"` / stale-window reasons
  and pairing with the per-pass `GPU <pass>` median duration rows for the active method's passes
  (including Chrome's observed timer quantization step).
- **Indirect-only material occlusion (`crates/thrum-render` and `crates/thrum-asset-gpu`).**
  - In `crates/thrum-render/src/shaders.rs`, compute
    `let surface_ao = clamp(material.surface.x * orm.r, 0.0, 1.0);` and pass `surface_ao` to
    `indirect_radiance` and `ambient_indirect` so material occlusion attenuates diffuse and specular
    ambient light only while direct Sun and local lights retain full incident irradiance.
  - In `crates/thrum-render/src/synthetic/forward/material_lighting.wgsl` and
    `crates/thrum-render/src/wetness.rs`, compute
    `let orm_rm = select(orm.gb, vec2(1.0), (material.flags.x & 1u) != 0u);` and multiply
    `metalness` by `orm_rm.y` and `roughness` / `dry_roughness` by `orm_rm.x`. Full packed ORM
    materials (`(material.flags.x & 1u) == 0u`, including synthetic materials where
    `flags == [0; 4]`) keep `orm.gb` intact, whereas cooked occlusion-only bindings ignore
    `orm.gb` (`vec2(1.0)`) so an ordinary greyscale `*.linear.png` occlusion map (`R = G = B = ao`)
    never alters roughness or metalness in direct Sun or local light across dry, wet, secondary,
    ambient-receiver, hooked, skinned or `FoliageBatch` draws under C08.
  - Keep `CookedMaterial { base_colour, roughness, metalness }` struct fields unchanged so existing
    struct literals compile untouched. Add `MeshPlacement::occlusion(self, factor: f32) -> Self`
    (default `1.0`, validated finite in `0.0..=1.0` at `CookedAssets::new`, stored in
    `MaterialRecord.surface[0]`) and `MeshPlacement::occlusion_texture(self, name: impl Into<String>) -> Self`
    (an optional cooked linear 2D mipmapped texture—such as an ordinary greyscale `*.linear.png`
    occlusion map—resolved and deduplicated through the existing linear detail loader, bound to
    `@group(2) @binding(3)` `orm_textures` for rigid placements, `SkinnedPlacement`s via
    `ResidentSkin` / `Pipelines::bind_skins` and `FoliageBatch`es, setting bit 0 of
    `MaterialRecord.flags[0]`, and recorded in `PlacementProducts` and
    `DrawResidency.sampled_textures`).
  - Add `occlusion: f32` to `CookedSurface` in `crates/thrum-asset-gpu/src/material.wgsl`,
    initialized from `record.surface.x`, finite-checked via `cooked_glue_finite` and clamped to
    `0.0..=1.0` into `result.surface.x` while keeping `record.flags` intact. Existing
    `cooked_surface` hooks that modify `surface` fields without setting `occlusion` preserve the
    placement's factor (`1.0` by default).

### Cost and proof

With AO off and no occlusion texture bound, shaders bind the existing 1×1 white `defaults[1]` texel,
`surface.x == 1.0` and `(flags.x & 1u) == 0u`, and `SkyGame` requests no extra hardware features,
adding zero textures, bind groups or passes. With screen-space or ray-traced AO requested and a
cooked occlusion map or hook factor supplied, `orm_textures` is already sampled once in the forward
pass (`synthetic.wgsl`), adding zero extra texture bindings. Prove CPU validation, Metal
`HardwareFeature::RayQuery` / `Recipe::AppleTile` request wiring, multi-pass `ao_gpu_ns` summation,
`MaterialRecord.flags[0]` encoding (across rigid, skinned and foliage placements) and `ProfileWindow`
row ordering and formatting in `thrum-app` and `thrum-asset-gpu` under `./dev check`, extend an
existing GPU test case (zero added device-requiring tests) with an ordinary greyscale cooked
`*.linear.png` occlusion map (`R = G = B = ao < 1.0`) on a rough surface proving C08 indirect-only
attenuation while direct Sun and wet/dry roughness and metalness stay unchanged, and prove a
Thrum-owned `SkyGame` boulder-and-root contact scene in motion and under changing light across low
direct Sun and cast shade on Mac Metal (`ScreenSpace` and `Traced`) and hardware Chrome WebGPU
(`ScreenSpace` and `Traced -> ScreenSpace` fallback reporting), comparing AO off, screen-space AO,
ray-traced AO on Mac Metal, AO + greyscale cooked material occlusion, and an albedo-darkened
control that exhibits the unwanted direct-Sun dark ring, with live completed-frame observation,
profiler readouts (preserving zero timestamp work while the profiler is off) and capture-off
frame-cost tripwires.

## System costs (WP9)

Track 15 D9 uses GAME-SDK WP85's pass endpoints. Under [track 15](../ARCHITECTURE.md#observations-for-the-parked-sdk-packages)
extend only timing metadata and the common profiler rows. At pass declaration take participating
system identities from the actual work, including contributors fused in a forward draw. Keep the
bounded set with the timing slot through completion and expose it alongside the existing pass order.
A category such as Forward cannot identify contributors. Preserve names, categories, durations and
unmodified offsets. Retire on discard or loss with the batch. No extra query or readback.

`CompiledGraph` (`FrameHost::scene_graph`) owns the structural execution plan alone—passes, resource
accesses, attachments, dependencies, hazards, lifetimes, attachment storage and pipeline keys—and
stores no per-contribution timing ownership fields (`WP10`). Attaching a `SceneContribution` with no
declared passes, resources or secondary view slots therefore leaves `CompiledGraph` identical to the
default scene's graph, while pass ownership resolves from each pass's declaration (`PassKey::owners`,
or `PassOwners::unknown()` for unkeyed `FrameGraph::pass` entries) and the prepared
`SceneContribution::pass_owners` set into `GpuTimings` timing-slot reservation
(`SceneGpuTimings::pass_owners()`) across 3D (including `ForwardIdentity`) and 2D recordings when
timing is enabled.

For each completed sample sweep half-open intervals clipped to its measured GPU span. Count nested
work by the same system once. Charge a covered interval with any unknown owner to unassigned time.
Otherwise charge work by one system to that system alone and shared work once to the set of active
systems. The common numeric result and profiler rows give a separate duration for each distinct set
of participants in the submission. Keep uncovered gaps distinct. Mark missing or invalid endpoints
unavailable. Never reconstruct them from durations.

For [0,10) ms with sky [0,6), nested sky [1,3) and water [4,9), sky alone takes 4 ms, water alone
takes 3 ms, sky and water share 2 ms and 1 ms is uncovered. Add a fused ground and plant draw
in [9,10) to the same submission. Ground and plants now share 1 ms, sky and water still share
2 ms, and no gap remains.

Retain inclusive pass rows, and separate missing timing, cleared, skipped and unsupported states. Keep host
time on its own clock. Aggregate only after attribution. Share the numeric result with the future
SDK report. Keep WP85's existing per-pass split intact. Maintain active counts by system
at each endpoint instead of rescanning every pass. Test the real declaration and completion paths
with injected counters and compare pass names to the timing feed. For p passes reuse O(p) storage and O(p log p) work off submission.
Measure processing time and retained bytes on identical batches with attribution on and off.
No extra collection while disabled.

<a id="a-sky-game-gets-the-renderer-it-asked-for-or-is-told-why-not-wp11-a-heading"></a>

## A sky game gets the renderer it asked for, or is told why not (WP11)

Added 23 December 2026 for [River Gun](../ARCHITECTURE.md#the-fourth-batch-from-river-gun), and later than the first release.

`SkyGame::with_apple_quality_governor` and `with_recipe_temporal_sampling` choose MetalFX, and the governor, only once the Apple tile
recipe is running. Neither asks for that recipe. `SkyGame` prefers it only when the scene wants traced ambient occlusion or
probes, so any other Mac game that asks for the governor gets the portable recipe, TAAU and no governor, and nothing says so. A `Game`
that wraps `SkyGame` and forgets `hardware_requests` or `prefer_apple_tile_with` loses those requests too, as silently. River Gun
reported the second. The first is the larger fault: forwarding both changes nothing for a scene like River Gun's.

### Asking for the recipe

- **A request for the governor or for recipe sampling is a preference for the Apple tile recipe.** It is still only a preference: `THRUM_RECIPE` wins,
  and a Mac that can't run the recipe takes the portable one. A game that asks for neither, `with_temporal_sampling` included, keeps the
  portable default, which changes only by [a measured win](../../design/decisions/HARDWARE-NATIVE-ENGINE.md).
- **A preference needs no hardware feature.** `Game` gains one method with a default, `prefers_apple_tile`, which answers `false` unless a game says
  otherwise. `prefer_apple_tile_with` keeps its meaning, that a preference counts only when a named feature is enabled, and
  `MESH-SHADING` and `RAY-TRACING` keep that rule for their own launches. Either one is enough to prefer the recipe.
- **One decision serves every Metal device opened for a sky game:** the window, its replacement device, `SkyGame::headless_device`
  and the captures. A picture taken headless is then the picture the window draws.

### Saying what was not given

- **What was asked and not given is said once a launch,** on the console and in the frames report the window prints under
  `THRUM_REPORT`. The report also names the reconstruction that runs and whether the governor does. A resize or a replaced
  device does not say it again.
- **The line names what was asked, what runs instead, the cause and the next step,** as the kit's other diagnostics do (U6).

| What happened | The cause it names |
|---|---|
| `THRUM_RECIPE` names the portable recipe | The variable |
| The Mac can't run the Apple tile recipe | What the recipe requires |
| The device was opened without the game's preference, or without a hardware request it makes | The three methods a wrapper must forward: `hardware_requests`, `prefer_apple_tile_with` and `prefers_apple_tile`. For a program that opens its own device, `headless_device` on the game |
| The Apple tile recipe runs and MetalFX could not be prepared, so its TAAU twin draws | MetalFX, with the reason the renderer gives |

- **A forgotten forward is caught, not documented.** `SkyGame` compares what it asks for with what the opened device records, because
  `prepare` is the one call every wrapper has to forward. A request the device never saw was dropped on the way. A request it saw and
  declined was not, and its own fallback report already says why. The line names all three methods, because a wrapper that forgot one can hide
  the loss of another. River Gun's wrapper, for one, forwards the two old methods and will lack the new one.
- **The reason travels with what `prepare` returns.** A method with a default, such as `selection_report`, could be forgotten by the same wrapper.
- **A preference never stops a launch.** If the governor can't start, the game runs without it and the line says so. Today that is an error.
- **Chrome says nothing new.** Its device never receives a game's hardware requests, by design, so the comparison is made only on the Mac.

### What it touches

The calls to either method in this repository are the water example's window, ridge crossing and tests, the proving ground's `ridge` example, and
the lighting example's bloom cost run. No registered exact image comes from a `SkyGame`: they all come from the V1 game,
which makes its own request. The bloom cost run opens its device for a scene that asks for no recipe sampling, so on a launch that names no recipe its `metalfx` arm has been
drawing TAAU. The other harnesses that open a device themselves keep the recipe they name.

The device's record of its recipe, its declined preference and its hardware requests is the source for every line above. Where it lacks a fact, such as
whether a preference was stated, WP11 adds a read-only accessor in `thrum-render` and changes no selection there. The SDK's 3D host follows the same
rule, in `GAME-SDK` WP118.
