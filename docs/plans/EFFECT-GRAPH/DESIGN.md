# Effect graph: how a frame's passes are declared, ordered and recorded

EFFECT-GRAPH lets an engine module add its own GPU work to a frame. Clouds, sea, water, cooked meshes and the
navigation overlay all draw through it. A module declares its passes and textures once. The renderer then works out the
order, the hazards, which textures can share memory and which attachments must be kept. The same seam gives an effect a
clock and history that survive skipped frames, dropped frames and captures, and a way to answer the game when no frame
is drawn. A game doesn't declare passes. It picks contributions, and its custom looks go through material hooks.

[The effects guide](../../EFFECTS.md) shows how to write an effect. This page says how the machinery works and why. The
shared rules are [C06](../../design/CONTRACTS.md#c06-gpu-execution-and-lifetime--v1) for submission and lifetime, and
[C02](../../design/CONTRACTS.md#c02-time-and-committed-state--f1-coordinator-w1-world) for time. Terms are in
[the glossary](../GLOSSARY.md). Paths are inside `crates/thrum-render/src/` unless they start with `crates/` or
`examples/`.

## The shape

**`FrameGraph` (`graph.rs`) is the compiler.** It takes resources, passes and what each pass does to each resource, and
returns a `CompiledGraph`: the live passes in order, load and store actions, and texture lifetimes. `GraphTextures`
allocates the transient textures. `bind` joins one recorder to every live pass, and the result is an `ExecutableGraph`.

**`synthetic/scene_graph.rs` declares the scene.** It builds the 3D frame from the engine's own passes and from what the
contributions ask for. `sprite/graph.rs` does the same for a 2D scene. A new engine pass takes three edits: a `PassKey`
in `pass_key.rs` (name, timing bucket, pipeline role), a declaration in `compile_graph_with_observation`, and an arm in
`recorder`. If ordinary scenes get the pass, `crates/thrum-render/tests/graph_kinds_support/support/scene-baseline.txt`
moves too: it records their passes, order and lifetimes.

**`SceneContribution` (`contribution.rs`) is the seam.** A module implements it. `effect_graph` returns an
`EffectGraph` with resources, simulate passes, tick passes, after-opaque passes and what the opaque draw reads. The
trait's other hooks upload data, record the passes, draw into the opaque pass and the Sun passes, serve
[second cameras](../SCENE-VIEWS/DESIGN.md) and offer quality controls. `SceneContributions` (`contribution/list.rs`)
joins several members into one, in the order the game chose.

**`EffectState` (`contribution/state.rs`) is an effect's clock and history book-keeping.**

**`runtime/tick.rs` runs compute that belongs to the world tick**, in its own encoder, outside the frame graph.

`examples/v1-game/src/effect.rs` is a small test effect that uses every part of this. It is off by default.

### A frame

The graph is compiled when the scene is prepared. A frame only records it. The passes run in this order. Those a scene
doesn't need are absent.

1. The atmosphere's charts, contribution uploads, ray structures, then the contributions' older compute slot.
2. Simulate passes and simulate draws, in list order.
3. Sun caster culling, the Sun cascades and the caster height map.
4. The view volume, air shadow and light clusters, [camera culling](../CULLING/DESIGN.md), then exposure.
5. Second cameras.
6. Forward opaque, then ambient occlusion and soft Sun (screen-space or traced), then stars.
7. After-opaque passes. One shared copy of the scene colour comes first if any of them asked for refraction.
8. Temporal reconstruction, or MetalFX.
9. Pre-tone passes, bloom, the display curve and the interface.
10. The surface pass, and the readback when one is asked for.

The surface pass and anything after it are recorded after the drawable is acquired, so waiting for a drawable never
delays the rest (`ExecutableGraph::execute_after_acquire`).

### A tick

`FrameHost::advance` (`runtime.rs`) polls the GPU, lets the governor stage its choices, advances the world and then asks
the contributions for tick work. Only after that is a view recorded, and staged quality values commit as it is.

### Who owns each kind of state

| State | Owner |
|---|---|
| Device, queue, encoder and submission | the frame host; a contribution never holds them |
| Order, hazards, load and store actions, transient engine textures | the compiled graph |
| An effect's own buffers and textures | the effect; the graph holds only their descriptors |
| Which side of a history pair is current | the effect's `EffectState`, changed only on submission |
| World time, display time and epochs | the world clock, handed over as `EffectTime` |
| Quality control values | the contribution, changed only at a frame boundary |
| Pass names, timing buckets and pipeline roles | `pass_key.rs`, the one registry |

## Decisions that bind

### The graph is compiled at preparation

Every variant a scene can need is compiled ahead: with and without a readback, by day and by night
(`synthetic/scene_graph.rs`). Rebuilding the graph every frame, as Unreal and Unity do, lost. It costs processor time on
every frame, and it could need a pipeline that isn't ready, which stalls play. Compilation compares passes with each
other, so it is slow for big graphs, and that is accepted because it never happens in a frame.

This has a consequence that shapes everything below. A runtime choice can skip a pass but can't change the graph, so it
can't change a load or store action that was already derived.

### Declarations are complete, and doubt is an error

A pass lists the exact byte range, or the mips and layers, of everything it touches. A write must fill all it declares.
`compile` refuses a read of something never written, a cycle, two conflicting uses in one pass, a pipeline that isn't
prepared, and a pipeline from another device generation. When several earlier passes could have produced a value, the
declaration must pick one (`dependency`, `select_producer`). The compiler doesn't guess from list order, because the
wrong guess is a frame that is one pass out of date and looks almost right.

Declaration order still matters in two places: it orders passes that conflict without a declared dependency, such as two
writers, and it breaks ties. A pass whose output nobody reads is dropped, unless it writes a persistent or
history resource or is marked as having an outside effect. All effect passes carry that mark, so none is dropped.

### The executor opens the pass

A recorder receives a render or compute pass that is already open. Load, store and timestamp settings belong to the
executor (`graph_record.rs`), so an effect can't keep an attachment the graph thinks is discarded. A transient
attachment is stored only if a later pass reads it. Two transients share an allocation only when their descriptors are
identical and their lifetimes don't overlap. On the Apple tile recipe, an attachment that is cleared and thrown away
within one pass has no memory at all.

Native Metal work (MetalFX) runs as a native segment (`graph/native.rs`). It has its own command encoding between two
wgpu encoders, uses no attachments and can't touch the surface.

### Cadence

`EffectCadence` says what may happen to a pass at run time.

- **Every frame** is meant to run always, and its output may be transient.
- **Skippable** writes its whole output or doesn't run. Its readers then use the last result.
- **Time-sliced** updates part of an output in place, and the rest stays.

The effect answers `effect_runs` for each frame. The executor asks it for every simulate compute pass, whatever the
cadence, and asks `after_opaque_runs` for every late compute and pre-tone pass. So answering false for an every-frame
pass skips it with no error, and its readers get stale or undefined contents. Because a skip can't change load and store
actions, a pass that may skip must write something retained. `EffectGraph::validate` (`contribution/graph.rs`) refuses
one that writes a transient or loads an attachment, and refuses a time-sliced write to a history pair. An after-opaque
composite that writes neither depth nor storage may be skipped, since leaving it out leaves the scene as it was.

A skipped pass reports `NotRun`, not a time of zero (`SceneGpuTimings::execution`), so a cost report can't mistake a
skipped effect for a cheap one. Quality controls work through cadence and through the effect's own dispatch sizes. They
are staged and take effect at a frame boundary. Controls the governor steps may not reset the view's history.

### Each history pair flips only when its producer ran

A pass binds a pair as `Previous`, `Next` or `Result`. `Result` is the new side if the producer ran this frame and the
committed side if it didn't. Flipping every pair on every frame lost: when a producer was skipped, its readers got the
older of the two sides, which shows as flicker at the skip rate.

The first frame after a reset runs every pass over its whole output, whatever its cadence, or readers see texels nobody
wrote. The effect must see to that.

Recording is tentative. `begin` chooses `Keep`, `Reset` or `Advance` from the world time. Nothing is committed until the
host calls `submitted(true)`, so a discarded frame costs nothing and is simply recorded again. A capture calls
`submitted(false)`: don't commit on it. A new epoch, another timeline or a tick that goes backwards is a reset, and a
reset writes everything without reading old contents. A repeated tick keeps the contents, and so does a capture. When
several ticks have passed, an effect runs once with the tick count and reports what it dropped past its limit. Running
the passes several times in one frame lost, because the frame that is already late would then pay the most.

### Effects and stages

There are five places to work. Use the earliest one that has what the pass needs.

| Stage | For | Not allowed |
|---|---|---|
| Tick | compute that answers the game | textures from this frame, any view |
| Simulate compute | fields and lookups that forward or the Sun passes read | |
| Simulate draw | drawing into the effect's own texture | loading, slicing, history, depth |
| After opaque | surfaces and media drawn over the opaque scene | |
| Pre-tone | full-screen work after reconstruction, before bloom | scene depth attachment |

**Simulate draws** exist for caustics. Light rays land in unpredictable places, and additive blending sums them in fixed
hardware. Compute would need integer atomics and a resolve pass. Gathering light per texel doesn't work where the
water folds light over itself. The rules are in `contribution/graph/draw.rs`: one cleared colour attachment, one mip and
layer, one sample, owned by the effect and written by nobody else. Storage it writes must live as long as its colour
target, because a capture reruns draws to transient targets and reuses retained ones. Drawing after opaque instead
would show the result a frame late.

**After-opaque passes** ask separately for scene depth and for the refraction copy (`contribution/after_opaque.rs`). The
copy is made once, only if someone asks, because it breaks the tile pass on Apple hardware. A pass of the kind
`LitRender` also gets the scene's light, so that a mark or smoke is lit as the ground under it is
(`SceneSurface::late_light_source`). List order decides only what is drawn first. How two media such as cloud and water combine is
[C08](../../design/CONTRACTS.md#c08-light-materials-and-transport--v3-with-e1-and-v4)'s rule.

### The tick stage

Water height queries need the GPU and answer the game (`crates/thrum-water/src/query/gpu.rs`). They were once recorded
with a view, so a query waited whenever a view was skipped. The tick stage has its own encoder and submission and
doesn't need a view.

- A tick pass reads only persistent resources or the committed side of a history, and writes only its own results.
  `validate` checks this. It must not read uniforms staged for a frame, because a write staged for a frame that is then
  discarded still reaches the device.
- It gets the tick length and no display phase, so an answer can't depend on the frame rate.
- At most two tick submissions are in flight (`MAX_TICK_SUBMISSIONS`). Past that nothing is encoded, `refused_bound`
  counts it, and the posts stay queued for the next ask.
- Each post names its `SourceTick`. `EffectState::committed_for` refuses one from another world or timeline, so a
  restored game never receives an answer from before the restore. Until a view of the restored world is submitted there
  is no state to answer from, so an answer says so or isn't given. Results arrive on a map callback and nothing blocks.
- On iPhone a `TickSubmissionPermission` (`crates/thrum-app/src/ios_lease.rs`) wraps recording and submission, and
  refuses once the app is in the background. The other shells install none.

The Mac's render actor also asks for tick work before it waits for a free frame slot
(`crates/thrum-app/src/app/render_actor.rs`).

### Display time may run ahead of the tick

A frame is seen later than it is recorded. `EffectTime` carries both `alpha`, the blend between two committed ticks,
which stops at 1, and `display_phase`, which may run past 1 by up to 50 ms of ticks. An effect that can predict its own
motion uses the phase, so it moves by even steps. It predicts one tick at a time with its own step, because one tick's
increment stretched over several is wrong while a rate is changing. With `alpha` alone, motion is held at the newest
tick and then jumps. Showing the world a further tick behind adds a tick of delay to the player's input. Committing
ticks early breaks C02. When the game is paused, overloaded, resuming or captured, both are exactly 1. When the world
runs on its own thread, a frame may show an older tick than the newest one, so that the tick it shows was due when the
frame was observed. The clock is `crates/thrum-core/src/clock.rs`, and [the effects guide](../../EFFECTS.md) gives the
arithmetic.

## Rules that must hold

- **A wrapper forwards every hook.** A hook left at its default does nothing and says nothing, so a wrapped effect loses
  that work silently. A new hook must be forwarded in `contribution/list.rs` by hand. The test
  `every_hook_reaches_a_member_behind_the_list` checks only eight of the older ones.
- **A member refers only to its own resources.** The list shifts each member's indexes. For simulate and tick passes it
  refuses one that reaches into the next member. For opaque reads and after-opaque passes it doesn't, so a wrong index
  there quietly names another member's resource.
- **An owner number is unique within an effect.** A history pair is one declared resource with one owner. The list
  renumbers the owners of its members.
- **Recording a frame creates nothing.** A contribution whose declarations must change answers `wants_reprepare`. The
  host then admits no views until the submitted frames finish, calls `rebuild` on the render thread, and holds the last
  picture until `reprepare_ready` (`runtime/governor.rs`). The world keeps ticking, but the picture stops, so keep this
  for rare changes such as a preset. If the rebuild fails, the contribution is detached. Native resizes and scene
  replacements prepare off the render thread instead (`extent_resize_job`, `prepare_candidate`).
- **A capture changes nothing.** The executor skips draws to persistent textures, and a 2D scene skips every simulate
  pass. In a 3D scene a compute producer must refuse for itself: `begin` returns `Keep`, and `effect_runs` answers
  false.
- **A 2D scene takes uploads and simulate compute only.** Simulate draws and tick passes are refused by name.

Graph rules are tested in `graph.rs`, contribution rules in `contribution/graph/tests.rs`, the tick stage in
`runtime/tick/tests.rs`, and history on a real device in `examples/v1-game/tests/effect_state_gpu.rs` and
`effect_cadence_gpu.rs`.

## Known limits

- **`async_eligible` changes nothing.** wgpu exposes one queue. The flag is validated and listed, and no scheduler
  reads it.
- **The older compute slot has no real hazards.** `encode_compute` predates the effect graph. It is ordered by 4-byte
  token resources (`synthetic/contributed.rs`), so the graph can't check what it touches. Cooked meshes still use it.
  Give new work a declared pass.
- **Many readers still use `alpha`.** Skinned meshes, the sea and foam do
  (`crates/thrum-asset-gpu/src/skin.rs`, `crates/thrum-sea/src/lib.rs`). Under a display lead they are held at the
  newest tick.
- **A tick submission can't overtake** GPU work that is already queued, so a heavy frame still delays an answer.
