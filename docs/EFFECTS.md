# Write a scene effect

An effect is an engine module that adds GPU work to a frame: a field the water reads, a volume, a mirror, a pool of
caustics. It implements `SceneContribution` (`crates/thrum-render/src/contribution.rs`). The frame host owns the device,
the encoder and the submission, and calls the effect at the right moments. This page is the order to work in and the
arithmetic you will need. [The design](plans/EFFECT-GRAPH/DESIGN.md) says why frames are built this way and lists the
rules, and the module's rustdoc documents every hook. A game made with the public SDK uses [the SDK's
effects and shaders](sdk/effects.md) instead.

Copy the passes, histories, tick pass and controls from `examples/v1-game/src/effect.rs`, which is off by default. Its
`effect/after_compute.rs` shows trace, resolve, draw and a last compute pass, with skips and discarded frames. Neither
does step 7: copy that from `examples/lighting/src/mover.rs`.

## The order

1. **Pick the earliest [stage](plans/EFFECT-GRAPH/DESIGN.md#effects-and-stages) that has what you need.** Work that
   forward shading or the Sun passes read is a simulate pass. Drawing over the opaque scene is an after-opaque pass.
2. **Declare it in `effect_graph`.** Name every resource and the exact ranges each pass reads and writes. Preparation
   refuses a mistake by name. List what the opaque draw reads in `opaque_reads`.
3. **Build in `rebuild`.** Create every pipeline and binding there, on `SceneSurface::device`, before the scene is ready.
   Creating one during a frame stalls play. A new device is a new epoch: assume nothing survives.
4. **Upload in `encode_upload`.** Call `EffectState::begin` with the frame's `EffectTime`. It says whether to keep, advance
   or reset. After a reset, write every texel, time-sliced ones included.
5. **Record each declared pass in the hook for its kind.** The other hooks are never asked about it. A simulate pass
   records in `encode_effect`, or in `draw_effect` with an `effect_draw_target` if it draws, and `effect_runs` skips it.
   An after-opaque pass draws in `draw_after_opaque` or computes in `encode_after_opaque`, and `after_opaque_runs` skips
   it. A pass that draws can be skipped only if its cadence is `Skippable`.
6. **Commit in `submitted(true)`, and nowhere else.** Clocks, history sides, anchors and last frame's deformation all move
   there. A discarded frame and a capture must leave no trace.
7. **Return `true` from `supports_candidate_preparation` when you can, and implement `prepare_candidate`.** It lets a new
   scene be made ready beside the one on screen. Without it your effect is rebuilt in place after the scene changes, and
   [rays](RAY-TRACING.md) stay on either way. An effect whose rebuild fails in a scene that traces turns rays off, and
   `status` says which one and why; `name` is what it is called there. Both hooks exist only off the web, so mark them
   `#[cfg(not(target_arch = "wasm32"))]`.

Attach it with `FrameHost::set_scene_contribution`, or `SkyGame::with_contribution`. Several effects go into one
`SceneContributions`, in drawing order. A wrapper of your own must forward every hook, because a hook left at its default
does nothing and says nothing.

## Draw after the opaque scene

An `AfterOpaquePass` runs once the scene, sky and stars are drawn. Build its pipeline with the scene's view layout at
group 0, `AfterOpaquePass::input_layout` at group 1 and your own bindings after them. Group 1 holds this frame's
reverse-Z depth at binding 0 if you set `depth`, and a copy of the scene's colour at binding 1 if you set `refraction`.
Effects share one copy, and it exists only if somebody asks, because it ends the main pass on a tile GPU.

A render pass writes three targets.

| Target | Value |
|---|---|
| 0 | Scene-linear colour, already multiplied by the exposure |
| 1 | Motion: **previous pixel minus current pixel**, in render pixels, X right and Y down, without jitter |
| 2 | Reactive coverage: how much the temporal filter should distrust its history here |

Where there is no matching point in the last frame, write `(65504, 65504)` for motion and 1 for coverage. In sampled
depth, a larger value is nearer.

To light with the sky, take `SceneSurface::environment_products()`. Its WGSL declares group 0, so move it to a free group.
Its values are not exposed yet: apply `environment_storage_scale()` once, to the finished colour.

If you draw from indirect records, keep every range in them inside its buffers yourself, on the processor or by how the
shader that writes them is made. A finished build on an Apple device has none of wgpu's checks of indirect draws, for your
effect as for the engine ([why](plans/CULLING/DESIGN.md#the-mode-is-chosen-per-scene-by-measurement)). A build with debug
assertions keeps them, so run it before you ship.

## Move smoothly between ticks

`EffectTime` carries the newest committed tick, `alpha` and `display_phase`. Both fractions count from the tick before it.
`alpha` stops at 1. The phase runs on past 1, by up to 50 ms of ticks, so that motion you can predict takes even steps
when a tick is late.

```text
time shown, in ticks    = tick - 1 + display_phase
time shown, in seconds  = (tick - 1 + display_phase) * tick_duration
```

- Predict one tick at a time, from committed state, with the effect's own step. One tick's change stretched over several is
  wrong while a rate is changing.
- Use `alpha` for a quantity known only at the two ticks.
- In a paused or stopped world and in a capture both are 1.
- This is world time. It leaves out time the world spent stopped, so never compare it with a host clock. It can step
  back by up to 50 ms, or forward by a tick, when a world stops or queues work.

## Answer the game from the GPU

A question the game asks, such as the water's height under a boat, belongs to the tick, not to a view. Declare a `TickPass`
in `EffectGraph::tick_passes`.

1. Allocate its inputs, outputs and readbacks in `rebuild`. Read only persistent resources or the `Previous` side of a
   history, written by a frame that was submitted.
2. Queue each question with the world's `SourceTick`. On the sky kit, `SkyGame::with_fixed_update_endpoint` runs at each
   committed tick.
3. Answer `tick_has_work`, stage inputs in `encode_tick_upload`, record in `encode_tick` and copy results out in
   `encode_tick_readback`. Check `EffectState::committed_for` first: if it returns nothing, no drawn frame of this world
   exists yet, so mark the answer as having no value or let the question lapse.
4. Remove questions from the queue in `tick_submitted`, not before, and start the asynchronous maps there. Tag the mailbox
   with the device generation and empty it when that changes.

## Give it quality controls

Hold them in `QualitySettings`: a name, an inclusive range, and what a change invalidates. A change is staged, and takes
effect at the next frame boundary. `FrameHost::quality_knobs` lists them, with the member's name in front when the effect
is in a list. `SceneGpuTimings::execution(pass)` tells `Timed(0)` from `NotRun`, so a skipped pass can't pass for a cheap
one.

A 2D scene takes effects through `rebuild_2d`, and refuses simulate draws and tick passes.

## Secondary views

A secondary view draws the scene again from another camera, for a mirror or a pool.
[The design](plans/SCENE-VIEWS/DESIGN.md) says what it shares with the main view and what it leaves out.
`examples/mirror/src/pool.rs` and `pool.wgsl` are the example to copy.

1. **Declare** a `SecondaryViewSlot::new(scale)` for each view in `secondary_view_slots`. The scale is the largest viewport
   as a fraction of the main one, from 0.25 to 1. A scene has at most four slots. Memory is reserved at preparation,
   whether or not the slot is used: a full-size view at 2560×1440 takes 44 MB for colour and depth.
2. **Take your handles** from `SceneSurface::secondary_views` in `rebuild`, every time it runs.
3. **Ask** in `encode_upload` with `slot.request`, every frame you want it. Copy the camera's X and Z exactly from
   `ContributionFrame::camera`, or it is refused as `CameraOffVertical`. For a level mirror, reflect the eye and the target
   in the surface, keep world up, clip at the surface with the positive side towards what you keep, and use
   `ViewAir::Plane`. A clip plane within 5 cm of the eye is moved out to 5 cm.
4. **Implement `secondary_resize_job`,** native only, to rebind the new textures off the render thread. Without it every
   window resize that changes the slot's size is refused.
5. **Read** `slot.colour()`, `slot.depth()` and `slot.record()` in your after-opaque pass, only in a frame whose request
   succeeded. Otherwise draw your fallback.

To look a point up, project it with the record's `view_proj`, divide by W, and take `ndc * vec2(0.5, -0.5) + 0.5`. Multiply
by `extent.xy` for texels, clamp to texel centres, and divide by `extent.zw`, the full size of the texture. Colour is
exposed, with coverage in alpha. An uncovered pixel is zero, and so is its depth.

A mirror fills the uncovered part with its own sky and then adds the air between the pool and the main camera. The
reflected colour already holds the air beyond the pool.

```text
colour = air.scatter * storage_scale + air.transmission * (view.rgb + (1 - view.a) * sky * storage_scale)
```

What each control costs, with the mirror example's range:

| Control | Range | What it changes |
|---|---|---|
| `view extent percent` | 25–100 | The viewport's sides. Fewer pixels shaded, the same memory |
| `view far metres` | 64–32,000 | How far the view draws |
| `view least pixels` | 0–16 | Skips objects smaller than this on screen. Direct drawing ignores it |
| `view Sun cascade count` | 0–2 | Sun depth passes for this view. At 0 the terrain height map still shadows |
| `view Sun reach metres` | 16–512 | How far those cascades reach. Beyond, the terrain map answers |

An active view adds its own preparation and a second opaque draw. An unused slot adds no passes.
