# Ray-traced shadows and ambient occlusion

Thrum provides opt-in ray-traced Sun shadows (hard or soft penumbra), ray-traced lamp shadows and
ray-traced ambient occlusion on Apple Silicon Macs through `wgpu` ray queries. Nothing ray-traced is
enabled by default: there is no `Auto` mode, no adapter-name or core-count allowlist, and no host
requests `ray-query` unasked.

## Launch hardware list (`HardwareRequest` and `THRUM_HARDWARE`)

A launch asks for experimental GPU capabilities explicitly through
`thrum_render::capabilities::HardwareRequest` (parsed from `THRUM_HARDWARE` in `v1-game`):

- **Required** (`ray-query`): the registry enables `EXPERIMENTAL_RAY_QUERY` and the required
  acceleration-structure limits, or refuses device creation by name (`HardwareLaunchError::Required`)
  before a device is created.
- **Preferred** (`ray-query?`, with a trailing `?`): never fails a launch. If the adapter does not
  offer the feature, cannot grant its limits, or rejects the initial device request, the registry
  retries once without preferred features (keeping every required feature) and returns the ordinary
  device.

Every opened generation records what was requested, whether it was enabled, and why any preferred
feature was declined in `DeviceCapabilities::hardware()`. Check admission with
`DeviceCapabilities::hardware_enabled(HardwareFeature::RayQuery)`.

## Recipe selection and host preference (`THRUM_RECIPE`)

Ray effects run only on `Recipe::AppleTile` (Metal with unified memory and transient storage). The
portable recipe (`Recipe::Portable`) never enables ray effects and stays the reference path on every
machine.

- **No `THRUM_RECIPE` named:** resolves to `Recipe::Portable` unless the host states a preference
  after opening the device via `DeviceCapabilities::with_preferred_recipe(Recipe::AppleTile)` (or,
  in `thrum-app`, by returning `&[HardwareFeature::RayQuery]` from `Game::prefer_apple_tile_with`,
  which applies the preference only when `ray-query` is enabled on the opened device).
- **Preference declined:** a host preference never fails a launch. If the adapter facts do not admit
  Apple tile (not Metal, or unified memory / transient storage absent or unknown), the generation
  resolves to `Recipe::Portable` and records
  `DeviceCapabilities::preferred_recipe_declined() == Some(RecipeError::UnsupportedAppleTile)`.
- **Explicit `THRUM_RECIPE`:** always overrides any host preference.
  - `THRUM_RECIPE=portable` forces `Recipe::Portable` even when `ray-query` is enabled.
  - `THRUM_RECIPE=apple-tile` requires Apple tile and refuses the launch with
    `RecipeError::UnsupportedAppleTile` if the adapter does not admit it.

## Scene requests (`SyntheticScene`)

All ray requests are off by default on `thrum_render::synthetic::SyntheticScene` and fixed for the
duration of a scene preparation:

| Effect | `SyntheticScene` field | Default | `v1-game` launch variable |
|---|---|---|---|
| Traced Sun shadows (hard) | `sun_shadow_method = SunShadowMethod::Traced` | `SunShadowMethod::Maps` | `THRUM_SUN_SHADOW_METHOD=traced` |
| Soft Sun penumbra | `sun_penumbra = true` (with `SunShadowMethod::Traced`) | `false` | `THRUM_SUN_PENUMBRA=on` |
| Traced lamp shadows | `lamp_shadows = true` | `false` | `THRUM_LAMP_SHADOWS=on` |
| Traced ambient occlusion | `ambient_occlusion = AmbientOcclusionRequest::Radius { metres, preferred: AmbientOcclusionMethod::Traced }` | `Off` (`ScreenSpace` 1.0 m in the valley) | `THRUM_AMBIENT_OCCLUSION=traced:<metres>` |
| Traced geometry view | `ray_structure = true` | `false` | `THRUM_TRACED_VIEW=on` |
| Traced reflection view / radiance at a hit | `ray_hit_radiance = true` or `SceneContribution::requests_ray_hit_radiance()` | `false` | `THRUM_TRACED_VIEW=reflection` |

`THRUM_SUN_SHADOW_METHOD` and `THRUM_SUN_PENUMBRA` are read only by the proving build (`--features proving`), as is
`THRUM_WINDOW_DEVICE_FAULT`, the fault the fallback proof injects. Other builds take the single launch setting below.

### Single launch setting in `v1-game`

To turn ray-traced soft Sun shadows on for this Mac with one setting and no recipe named:

```sh
THRUM_SCENE=exit THRUM_ASSET_STORE=<exit-store> THRUM_RAY_TRACED_SHADOWS=on ./target/release/v1-game
```

`THRUM_RAY_TRACED_SHADOWS=on` does three things:

1. Adds `ray-query?` (preferred) to the hardware launch list if `ray-query` was not already named.
2. Prefers `Recipe::AppleTile` when `ray-query` is enabled on the opened device and `THRUM_RECIPE`
   is unset.
3. Requests `SunShadowMethod::Traced` with `sun_penumbra = true`.

It leaves lamp shadows off and keeps the valley's default screen-space ambient occlusion. Add lamp
shadows or traced ambient occlusion with their own settings:

```sh
# Traced Sun shadows (with penumbra) + traced ambient occlusion, no recipe named:
THRUM_SCENE=exit THRUM_ASSET_STORE=<exit-store> \
  THRUM_RAY_TRACED_SHADOWS=on THRUM_AMBIENT_OCCLUSION=traced:1 \
  ./target/release/v1-game

# Every ray effect together (soft Sun + lamp shadows + traced ambient occlusion):
THRUM_SCENE=exit THRUM_ASSET_STORE=<exit-store> \
  THRUM_RAY_TRACED_SHADOWS=on THRUM_LAMP_SHADOWS=on THRUM_AMBIENT_OCCLUSION=traced:1 \
  ./target/release/v1-game
```

In Rust, a scene using `thrum-render` directly does the same:

```rust
// 1. Open a device with ray-query as a preference.
let hardware = HardwareRequest::parse("ray-query?")?;
let OpenedDevice { device, queue, mut capabilities, .. } = DeviceRecipe {
    hardware: &hardware,
    ..Default::default()
}
.open(&instance, Some(&surface))
.await?;

// 2. Prefer Apple tile only when ray-query was enabled (ignored if THRUM_RECIPE is set).
if capabilities.hardware_enabled(HardwareFeature::RayQuery) {
    capabilities = capabilities.with_preferred_recipe(Recipe::AppleTile);
}

// 3. Request traced Sun shadows and traced ambient occlusion on the scene.
scene.sun_shadows = true;
scene.sun_shadow_method = SunShadowMethod::Traced;
scene.sun_penumbra = true;
scene.ambient_occlusion = AmbientOcclusionRequest::Radius {
    metres: 1.0,
    preferred: AmbientOcclusionMethod::Traced,
};
```

### Runtime quality controls

Once prepared, a caller (such as the quality governor) lists and adjusts ray quality controls through
`FrameHost::quality_knobs()` and `FrameHost::set_quality_knob(name, value)` without knowing about
ray tracing. Changing any control creates no pipelines and no GPU resources:

| Control name | Range | Default | History invalidated | Governor tiers (0 / 1 / 2) |
|---|---|---|---|---|
| `Sun penumbra` | `0..=1` | `1` | `EffectHistory` (soft Sun only) | `1` / `1` / `0` |
| `Sun penumbra settle length` | `1..=31` | `16` | `EffectHistory` (soft Sun only) | ungoverned |
| `Sun penumbra dive limit` | `1..=89` | `30` | `EffectHistory` (soft Sun only) | ungoverned |
| `Sun penumbra rim rays` | `0..=4` | `4` | `None` | `4` / `2` / `2` *(not read when penumbra is off)* |
| `lamp shadow rays` | `0..=32` | `32` | `ViewHistory` | ungoverned |
| `Ambient occlusion extent` | `0..=2` (`0` off, `1` half, `2` full) | `1` | `EffectHistory` (ambient only) | `1` / `0` / `0` |
| `Ambient occlusion settle length` | `1..=31` | `16` | `EffectHistory` (ambient only) | ungoverned |
| `ray hit Sun shadow` | `0..=1` | `1` | `None` | ungoverned |

#### Governor tiers

When frames run late or the platform reports thermal pressure with the quality governor enabled,
the governor lowers render scale first and then steps prepared ray quality controls by tier:

- **First tier (tier 0):** every ray control holds its declared default (traced ambient occlusion
  at half extent, soft Sun penumbra on with 4 rim rays). With the governor off (including offscreen
  runs and captures), all seven controls stay at their defaults.
- **Second tier (tier 1):** `Ambient occlusion extent` drops to `0` (off; the ambient receiver
  raster pass, ambient trace, and ambient filter encode no work) and `Sun penumbra rim rays` drops
  from `4` to `2`, while `Sun penumbra` stays `1` (on).
- **Third tier (tier 2):** `Sun penumbra` drops to `0` (off; hard centre-ray Sun shadows only,
  with all four soft Sun visibility passes skipped) while `Ambient occlusion extent` stays `0`.
- **Recovery:** when headroom or thermal state allows stepping back up, tier 1 restores the soft
  Sun penumbra (2 rim rays) and tier 0 restores traced ambient occlusion (half extent) and 4 rim
  rays.

A control is registered only when the scene prepared its effect, so a hard-edged `Traced` scene
lists no governed ray controls at any tier. No tier change creates a pipeline or GPU resource, and
none invalidates the view's reconstruction history:

- `Sun penumbra rim rays` declares `QualityInvalidation::None` (read only by the forward fragment
  shader), so tier `0 ↔ 1` changes keep the soft Sun history intact.
- `Sun penumbra` invalidates only the soft Sun history (`EffectHistory`); returning penumbrae start
  hard for one frame and settle over the declared settle length.
- `Ambient occlusion extent` invalidates only the ambient history (`EffectHistory`); returning
  occlusion starts unoccluded and settles over its settle length.

**Ungoverned controls:** `Sun penumbra settle length`, `Sun penumbra dive limit`, and
`Ambient occlusion settle length` change look rather than GPU cost and are not stepped.
`lamp shadow rays` is left ungoverned for three reasons: it declares `ViewHistory` invalidation
(which the governor registry refuses because dropping lamp shadows lets light leak through walls
in one frame), it is the smallest cost on record, and capping by count drops whichever lamps a
fragment encounters last. A lamp-heavy night scene is therefore relieved by render scale alone.

## What each request resolves to when rays cannot run

The registry resolves every ray request before allocating ray resources. Every scene contribution
must also opt into candidate preparation; if any leaf does not, the scene resolves directly to
`Maps` with `UnsupportedContribution`. If an admitted traced preparation fails on a usable device,
the host retries once with `Maps` and reports `PreparationFailed`.

| Launch environment | Resolved recipe | Sun shadows | Lamp shadows | Traced AO (`traced:<r>`) | Launch fails? |
|---|---|---|---|---|---|
| Mac with `ray-query` + Apple tile, no recipe named | `AppleTile` | `Traced` (penumbra on) | On if asked | `Traced` at `<r>` (replaces screen-space) | No |
| Same launch with `THRUM_RECIPE=portable` | `Portable` | `Maps` (`UnsupportedRecipe`) | Off (`UnsupportedRecipe`) | `ScreenSpace` at `<r>` (`UnsupportedRecipe`) | No |
| Same launch on a Mac whose adapter does not admit Apple tile | `Portable` (`preferred_recipe_declined = UnsupportedAppleTile`) | `Maps` (`UnsupportedRecipe`) | Off (`UnsupportedRecipe`) | `ScreenSpace` at `<r>` (`UnsupportedRecipe`) | No |
| Same launch on a Mac that cannot trace (no `ray-query` offer, or preferred device request fails) | `Portable` (same device & recipe as no selection) | `Maps` (`MissingRayQuery`) | Off (`MissingRayQuery`) | `ScreenSpace` at `<r>` (`MissingRayQuery`) | No |
| Same scene in Chrome (WebGPU) | `Portable` | `Maps` (`UnsupportedRecipe` / `MissingRayQuery`) | Off | `ScreenSpace` at `<r>` | No |

When traced ambient occlusion resolves to `Traced`, it replaces the screen-space occlusion pass
rather than multiplying it.

## Radiance at a hit (reflections)

A scene contribution (such as water) can ask the scene for **radiance at a hit** so its own
after-opaque compute or fragment passes can trace reflected rays against the scene's opaque
geometry without writing hit shading of its own:

1. **Requesting it:** Return `true` from `SceneContribution::requests_ray_hit_radiance(&self)`
   and opt into candidate preparation (`supports_candidate_preparation() == true`). It needs no
   other ray effect — a scene on `SunShadowMethod::Maps` can ask for radiance at a hit alone.
2. **Composing and calling it:** During preparation, call `surface.ray_hit_radiance()` to borrow
   `HitRadianceProducts` alongside cloud-aware environment products at group 0 —
   `surface.environment_products_with_cloud()`, or `surface.environment_products_for_receiver(...)`
   when sharing per-stage binding budgets with `view_entries` under Ground weather. Do not pair
   `HitRadianceProducts` with `surface.environment_products()`, because that variant omits
   `cloud_factor(world_point)`, which `hit_radiance.shader_source(group)` calls whenever the scene
   has a `sun_optical_depth` provider. Prepend `HitRadianceProducts::SHADER_ENABLE`
   (`enable wgpu_ray_query;`) at the top of the shader, append `hit_radiance.shader_source(group)`
   for your chosen bind group index, and bind the current frame's group from `hit_radiance.group()`
   against `hit_radiance.layout`. Call `ray_hit_radiance(origin, direction, reach) -> RayHitRadiance`
   (using `ray_hit_origin_lift` to lift an origin off a surface drawn after opaque geometry). On a
   hit, `radiance` is already hazed by the air along the ray and encoded in the scene target's
   storage units; on a miss, `hit` is `false` and `radiance` is zero so the caller falls back to
   the environment reflection product.
3. **What a hit is shaded with — and what it leaves out:** Each hit reads only its instance's
   linear **reflection colour** and its triangle's own world-space normal, lit as a matte surface
   by this frame's Sun (through the Sun-path optical depth and one any-hit shadow ray against
   shadow-casting instances, controlled at runtime by `ray hit Sun shadow`) and the sky's diffuse
   irradiance, then hazed once by aerial perspective. It reads no textures, no material hooks, no
   normal maps, no roughness, no lamps (so at dusk or night an off-screen object lit only by lamps
   reflects near black) and no second bounce.
4. **Reflection colour and the reflected mask bit:** A contribution supplies a linear reflection
   colour and `RayNormals` per placement through `RayInstances::offer_reflected(blas, transform,
   mask, reflection_colour, normals)`. Bit 2 (`RAY_MASK_REFLECTED`) marks an instance as visible
   to reflection rays; clearing bit 2 hides the instance from `ray_hit_radiance` while keeping its
   shadow and ambient bits independent. Calling `RayInstances::offer` without explicit reflection
   data marks the instance reflected with the default mid-grey (`[0.5, 0.5, 0.5]`) reflection
   colour. Entities use their material's base colour (multiplied by any cooked row base-colour
   mean), and cooked placements use their material's base colour multiplied by the mean linear
   colour of their base-colour texture. Bits 3 to 7 are the engine's own **motion classes**: bit 3 + k marks
   an entity whose translation changed by at least 1 cm × 2^k since the previous tick or since the previous
   drawn frame, whichever is further, so a frame that spans several ticks keeps the whole step. Only the soft
   Sun's forward rays read them: one ray finds the nearest mover, and only the classes whose reach covers it
   are asked, each as far as twice its step allows. A contribution leaves them clear.
5. **Fallback where rays cannot run:** If the device did not enable `ray-query`
   (`MissingRayQuery`), the recipe is `Portable` (`UnsupportedRecipe`), or any contribution in
   the scene lacks candidate preparation (`UnsupportedContribution`), `HitRadianceSelection`
   resolves to `enabled = false` with that reason, `surface.ray_hit_radiance()` returns `None`,
   and the asking contribution is still prepared and drawn without ray-traced hit radiance.

## Measured cost on this Mac

Recorded on commit `29c7ff095` (Apple M3 Max, 14 CPU cores, 30 GPU cores, 36 GB unified memory,
macOS 26.6.2, registry digest `113d537547c2d3ff`) in
[`tests/fixtures/ray-tracing/opt-in-record.json`](../tests/fixtures/ray-tracing/opt-in-record.json),
capture-off on the exit flythrough route with the GPU lock held alone while other builders compiled on
the machine (load averages 8–15 for the 720p pair, 8–33 for the 1080p pair, 36–111 for the extra rows). `python3 scripts/ray_tracing_cost.py check`
refuses a record older than the last change to the traced sources it times.

All eight paired runs resolved `Recipe::AppleTile`, `Indirect` cooked draw path, and screen-space
ambient occlusion (`1.0 m`), differing only in the Sun shadow method (`Maps` via
`THRUM_RECIPE=apple-tile` vs `Traced` with penumbra via the opt-in launch line with no recipe
named). The GPU figure is the **timed-pass span** (first timed pass through `V1 surface present`,
including `ray structure build` and inter-pass time, and not whole-frame GPU time); queued
`Queue::write_buffer` uploads (view, instance, light, cluster, screen-space occlusion and caster
heights under both methods, cascade views under `Maps`, and soft-Sun uniforms under `Traced`) precede
the first pass and lie outside the span, while their CPU cost is inside frame CPU time. Note that
`THRUM_RAY_TRACED_SHADOWS=on` also moves a launch with no recipe named from `Portable` to
`AppleTile`, which this fixed-recipe pair does not measure.

| Extent | Method | Timed-pass span medians (ms) | Span delta vs within-method spread | Frame CPU medians (ms) | CPU delta vs within-method spread |
|---|---|---|---|---|---|
| 1280×720 | `Maps` (Apple tile) | 5.465 / 7.197 | — | 2.566 / 2.090 | — |
| 1280×720 | `Traced` + penumbra (opt-in) | 12.717 / 22.114 | +11.085 ms (+175.1%) vs 9.397 ms spread | 5.260 / 7.268 | +3.936 ms (+169.1%) vs 2.008 ms spread |
| 1920×1080 | `Maps` (Apple tile) | 8.303 / 6.695 | — | 2.087 / 2.568 | — |
| 1920×1080 | `Traced` + penumbra (opt-in) | 23.257 / 23.603 | +15.931 ms (+212.4%) vs 1.608 ms spread | 4.902 / 9.217 | +4.732 ms (+203.3%) vs 4.315 ms spread |

Every difference exceeds its spread, two only narrowly: the two 720p `Traced` runs differ by 9.4 ms of span,
so the 720p cost is known only to lie between about +5.5 and +16.6 ms, and the second 1080p `Traced` run ran
under heavier load (21–33), which doubled its frame CPU. Compare CPU time within an extent, not across extents.

Additional 1280×720 rows on the same route (Apple tile, capture-off, load 36–111, one run each; their frame CPU figures reflect that load, not the effects):

| Configuration | Ambient occlusion | Lamp shadows | Timed-pass span median (ms) | Frame CPU median (ms) |
|---|---|---|---|---|
| `Traced` hard edges (`THRUM_SUN_PENUMBRA=off`) | Screen-space | Off | 8.055 | 18.743 |
| `Traced` + penumbra + lamp shadows | Screen-space | On | 14.258 | 26.330 |
| `Traced` + penumbra + traced AO (`traced:1`) | Traced (replaces screen-space) | Off | 14.446 | 30.466 |
| Every effect together (`traced:1` + lamps) | Traced (replaces screen-space) | On | 15.911 | 38.608 |

Radiance at a hit (diagnostic primary-ray `ray traced reflection view` pass in the populated valley on `AppleTile` with `Maps`, capture-off under heavy shared load 175/170):

| Extent | Arm | `ray traced reflection view` median (ms) | Timed-pass span median (ms) | Frame CPU median (ms) |
|---|---|---|---|---|
| 1280×720 | No reflection rays (`off`) | — | 11.808 | 3.307 |
| 1280×720 | Hit radiance, Sun shadow on | 1.175 | 12.854 | 7.389 |
| 1280×720 | Hit radiance, Sun shadow off | 0.821 | 10.652 | 5.041 |
| 640×360 | No reflection rays (`off`) | — | 4.345 | 3.451 |
| 640×360 | Hit radiance, Sun shadow on | 0.437 | 11.433 | 7.390 |
| 640×360 | Hit radiance, Sun shadow off | 0.232 | 4.331 | 6.275 |

Every paired difference exceeds the 25% tripwire. Hard-edged `Traced` (`8.055 ms`, under heavier load) sits
near `Maps`, so the soft penumbra carries the added span. At 720p its four visibility passes take about 1.7 ms,
and `synthetic forward opaque`, which reads their result and traces the rim and motion-class rays, takes
9.1–13.1 ms against 4.2 ms hard-edged and 1.8–3.0 ms under `Maps` (15.8 ms at 1080p). It finds the nearest
mover with one query per ray before asking any motion class, which keeps that pass at or below the previous
record's 10.8 ms in a matched comparison. Passes that do no penumbra work also measure
longer in penumbra frames, so per-pass timestamps there overlap concurrent GPU work and only indicate where
the cost lies; the span is the wall-clock figure. The lock does not keep other processes, such as a browser,
off the GPU. Treat the penumbra as the expensive part of the opt-in on this Mac: the governor turns it off at
its third tier.

On this Mac's built-in 120 Hz panel (`bf671c6ad`, capture-off 1920×1080 window on the exit route, governor
off, OS-reported presented times, load average 4–7 with the owner's Codex and Chrome sessions running), the
opt-in launch line presents at a median interval of 33.3 ms (28 Hz mean). Adding lamp shadows and traced
ambient occlusion gives 33.3 ms (31 Hz mean). About 85% of the missed refreshes wait for a frame slot, which
means the GPU has not yet retired the earlier frames; frame CPU is 4.8 ms at p50. A Metal system trace of
penumbra frames shows where the GPU time goes. `synthetic forward opaque`, which reads the soft Sun visibility,
takes about 8 ms per frame; the visibility trace takes about 1 ms. Chrome's GPU process was busier than the
game over the trace. The penumbra's cost is therefore in the forward pass. Because other processes shared the GPU during the
trace, part of the span's growth since `e2df3ab888` may be contention; this one trace cannot say how much. Neither configuration holds 120 Hz without the governor (`THRUM_GOVERNOR=on`),
which lowers render scale and then steps the ray tiers above.

## Limits

- **Scope:** shadows (Sun and lamps), ambient occlusion, and single-bounce radiance at a hit for
  after-opaque reflection callers (shaded from per-instance reflection colour and triangle normals,
  with no textures or bindless material table). Full-material hit shading and global illumination
  are not implemented.
- **Opt-in only:** uses `wgpu`'s experimental ray-query feature. Not a default on any target and not
  performance-qualified under C12.
- **Scene-wide structure:** the ray structure holds every active entity and every opaque cooked
  placement whether or not it is on screen, so rebuild cost grows with scene size rather than view
  count. Editing a cooked mesh rebuilds that mesh's structure in its switch frame.
- **Shadow maps still used by air and secondary views:** aerial shafts, fog, clouds, and secondary
  views (`SCENE-VIEWS`) keep reading shadow maps.
- **Opaque geometry only:** material alpha does not cut holes in traced shadows.
- **Temporal latency:** with soft Sun shadows on, the shadow body is traced inline each frame, while
  soft edges and traced ambient occlusion settle over their declared settle length (default 16
  frames). A fast-moving shadow's left-behind soft edge can show for at most one frame, also at the
  opt-in's real rate in a 1080p window on this Mac (about 30 Hz, two ticks a frame), and ground
  newly revealed by a camera cut or snap turn shows a hard edge for one frame.
- **Terminator-band passage:** smooth-shaded coarse curved meshes excuse one bounded crossing of
  their own far face in the terminator band. At an open rim of a single-sided shell, a thin joined
  sheet inside that gap may cast no shadow on that strip, and terminator-band pixels beyond the dive
  limit (default 30°) fall back to a hard edge.
- **Lamp shadows:** have no portable fallback and are off wherever rays cannot run.
