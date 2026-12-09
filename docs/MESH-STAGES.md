# Object and mesh stages for cooked meshes (macOS Metal)

Thrum can cull and draw cooked meshes one meshlet at a time through Metal's object and mesh stages
(wgpu's task and mesh stages) on Apple GPUs. Nothing selects the mesh-stage path unasked: an
ordinary launch enables no experimental hardware feature, states no recipe preference and prepares
scenes with `CookedDrawPath::Auto` (which resolves to `COOKED-DRAW`'s direct or indirect path and
never to `MeshStages`).

## Quick start: turning the path on in the V1 valley

Cook the valley assets and launch the Mac window with one launch setting, `THRUM_MESH_STAGES=on`:

```sh
cargo run --locked -p thrum-cook -- cook examples/v1-game/assets/showcase tmp/v1-valley
THRUM_ASSET_STORE=tmp/v1-valley THRUM_SCENE=valley THRUM_MESH_STAGES=on \
  cargo run --release --locked -p v1-game
```

With no recipe named, `THRUM_MESH_STAGES=on` does three things:

1. Adds `mesh-stages?` (preferred) to the launch's hardware request list.
2. When the opened device enables `mesh-stages`, states a host preference for the `AppleTile`
   recipe (`DeviceCapabilities::with_preferred_recipe(Recipe::AppleTile)`). When no `THRUM_RECIPE`
   is set and the adapter admits Apple tile (Metal, unified memory and transient storage), the
   generation resolves to `AppleTile`.
3. Requests `CookedDrawPath::MeshStages` for the valley's cooked contribution.

### Reading back that the path drew

When the Mac window closes (or after a bounded run with `THRUM_V1_FRAMES=30`), `v1-game` prints its
frames summary. A successful mesh-stage run reports:

- `recipe=Ok(AppleTile)`
- `hardware=[mesh-stages(preferred)=enabled]`
- `cooked_draw_requested=Some(MeshStages)`
- `cooked_draw_resolved=Some(MeshStages)`
- `mesh_stage_draws=<nonzero>` (and no `cooked_draw_fallback`)

For unattended runs on macOS, wrap the launch with `python3 scripts/background_launch.py -- ...`.
In T2 runtime captures (`THRUM_CAPTURE_RUNTIME`), pass `THRUM_MESH_STAGES=on` (and
`THRUM_HARDWARE=mesh-stages` to make the stages required); the capture writes `runtime.json` (with
`recipe`, `hardware` and any `preferred_recipe_declined`) and `cooked-path.json` (with
`requested_path`, `resolved_path`, `fallback`, `mesh_stage_draws` and `mesh_stage_exclusions`).

## Turning the path on in your own scene

### 1. Launch hardware list (`THRUM_HARDWARE` / `HardwareRequest`)

Parse the comma-separated hardware list with `thrum_render::capabilities::HardwareRequest::parse`
and pass it to `DeviceRecipe`:

- **Required (`mesh-stages`)**: the device must enable `EXPERIMENTAL_MESH_SHADER` and the limits
  the stage pipelines need (storage buffers per stage, bind groups, task/mesh workgroup counts,
  payload size and output vertices/primitives). If the adapter cannot grant them, `DeviceRecipe::open`
  refuses the launch by name (`HardwareLaunchError::Required`) before making a device.
- **Preferred (`mesh-stages?`)**: never fails a launch. If the adapter does not offer the stages or
  the needed limits, or if the first device request with preferred hardware fails, the registry
  retries once without preferred hardware and opens the ordinary device. `DeviceCapabilities::hardware()`
  records each request with `declined: Some(reason)` when not enabled.

An empty list opens the ordinary device with no experimental features and unchanged limits.

### 2. Recipe resolution (`AppleTile` only)

The mesh-stage path draws **only on `Recipe::AppleTile`**. A host that wants the stages to activate
without forcing `THRUM_RECIPE=apple-tile` states a preference after opening the device, and only
when the stages were enabled:

```rust,ignore
use thrum_render::capabilities::{DeviceRecipe, HardwareRequest, Recipe};

let requests = HardwareRequest::parse("mesh-stages?")?;
let opened = DeviceRecipe {
    hardware: &requests,
    ..Default::default()
}
.open(&instance, Some(&surface))
.await?;

let mut capabilities = opened.capabilities;
if capabilities
    .features()
    .contains(wgpu::Features::EXPERIMENTAL_MESH_SHADER)
{
    capabilities = capabilities.with_preferred_recipe(Recipe::AppleTile);
}
```

- If `THRUM_RECIPE=portable` is set, the explicit override wins and `with_preferred_recipe` is ignored.
- If `THRUM_RECIPE` is unset and the adapter does not admit Apple tile, `with_preferred_recipe` is
  never an error: the generation resolves to `Recipe::Portable` and records the reason in
  `DeviceCapabilities::preferred_recipe_declined()`.
- If `mesh-stages` was not enabled on the device, no preference is stated and the launch resolves
  the same recipe as a launch with no selection.

### 3. Scene request (`CookedConfig::draw_path`) and readback (`CookedStats`)

Set `CookedDrawPath::MeshStages` on `thrum_asset_gpu::CookedConfig` before preparing the cooked
contribution:

```rust,ignore
use thrum_asset_gpu::{CookedAssets, CookedConfig, CookedDrawPath};

let mut config = CookedConfig::new(source);
config.draw_path = CookedDrawPath::MeshStages;
let assets = CookedAssets::new(config)?;
let stats = assets.stats(); // Arc<Mutex<CookedStats>>
```

After submission, read back from `CookedStats`:

- `stats.recipe`: resolved `Option<Recipe>`
- `stats.requested_draw_path`: `Some(CookedDrawPath::MeshStages)`
- `stats.draw_path`: resolved path (`Some(CookedDrawPath::MeshStages)`, `Indirect`, or `Direct`)
- `stats.draw_fallback`: `Some(reason)` whenever `draw_path != requested_draw_path`
- `stats.mesh_stage_draws`: mesh-stage draws recorded in the latest submitted main forward pass
- `stats.mesh_stage_exclusions`: `(mesh_name, limit_name)` pairs for meshes excluded by device limits

## What a request resolves to when stages cannot draw

A `CookedDrawPath::MeshStages` request is never refused and never silently falls back:

| Condition | Resolved recipe | Resolved cooked path | Reported reason |
|---|---|---|---|
| `THRUM_RECIPE=portable` | `Portable` | `Auto` (`Indirect` on Mac) | `draw_fallback` names the recipe |
| No recipe named, adapter does not admit Apple tile | `Portable` | `Auto` (`Indirect` on Mac) | `preferred_recipe_declined` names Apple tile requirements; `draw_fallback` names the recipe |
| Device did not enable `mesh-stages` (absent or failed preferred request) | Same as no selection (`Portable`) | `Auto` (`Indirect` on Mac) | `hardware` entry gives the decline reason; `draw_fallback` names the missing device feature |
| Stage pipeline fails to build | `AppleTile` | `Auto` (`Indirect` on Mac) | `draw_fallback` names the pipeline failure |
| One mesh exceeds a device storage-binding or dispatch limit | `AppleTile` | Eligible neighbours draw via `MeshStages`; that mesh draws via fallback | `mesh_stage_exclusions` names the mesh and the excluding limit |

On any path other than `MeshStages` (including `Auto` on a device that enabled `mesh-stages`),
`thrum-asset-gpu` uploads no meshlet storage and changes no vertex buffer usage.

## What this Mac's opt-in record shows

On an **Apple M3 Max** (30 GPU cores, 36.0 GiB memory, macOS 26.6.2 (25G83), registry digest
`b22c24f34cf4aa37`), the paired valley route (361 frames, Sun shadow maps on, capture off, both arms
resolved to `AppleTile` under shared host load) measured:

- **Timed-pass span** (first timed pass begin to surface consumer end, including inter-pass time;
  queued `write_buffer` transfers lie outside it, so it is a pass interval and not the whole frame's
  GPU time):
  - At `1280×720`: indexed medians `3.995 ms` and `4.323 ms` vs mesh-stage medians `5.285 ms` and
    `8.284 ms` (delta `+2.626 ms`, spread `2.999 ms` — spread exceeds delta, so the pair shows no
    difference at `1280×720`).
  - At `1920×1080`: indexed medians `5.760 ms` and `5.510 ms` vs mesh-stage medians `8.310 ms` and
    `6.996 ms` (delta `+2.018 ms`, `+35.8%`, spread `1.314 ms` — separated; mesh stages cost more
    timed-pass span, driven mainly by `+1.75–1.89 ms` across the 20 Sun map passes on Metal's
    object/mesh pipeline).
- **Frame CPU time** (upload + encode through queue submission):
  - At `1280×720`: delta `+0.642 ms`, spread `0.756 ms` (pair shows no difference).
  - At `1920×1080`: delta `-0.074 ms` (`-4.0%`), spread `0.226 ms` (pair shows no difference).
- **Residency**: mesh stages hold `379,724` additional meshlet-storage bytes for the valley's 3
  cooked placements (`3,381,060` vs `3,015,640` resident cooked draw resource bytes), and reduce
  main forward cooked draws from `691` indexed indirect draws to `3` mesh-stage draws.
- **Note on the recipe**: with no recipe named, `THRUM_MESH_STAGES=on` also moves a launch from
  `Portable` to `AppleTile`. The paired timing holds the recipe fixed at `AppleTile` so the two arms
  differ in the cooked path alone and does not measure the recipe change.

Nothing in Thrum turns the mesh-stage path on by default on this Mac or any other. Performance
qualification under C12 (a quiet-machine run and a promotion rule) and physical iPhone validation
remain owed.
