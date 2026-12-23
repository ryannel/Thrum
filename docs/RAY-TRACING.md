# Turn ray tracing on, and see what you got

This page is for somebody changing the renderer or writing an engine scene. It says who asks for rays today, how to ask
for more, and how to tell whether a scene is really tracing. [The design](plans/RAY-TRACING/DESIGN.md) says why it works
this way and what it cannot do yet.

## Who asks today

- **Every scene on the sky kit asks, without being told to.** `Look::standard()` wants bounced light from the probe
  volume, which needs rays, so `SkyGame` asks the device for ray queries and prefers the Apple tile recipe where it gets
  them (`crates/thrum-render/src/look.rs`, `crates/thrum-app/src/sky.rs`). It is a preference: a device without rays draws
  the screen-space bounce instead.
- **Traced Sun, lamps and ambient occlusion are off until a scene asks.** The standard look uses shadow maps and
  screen-space occlusion.
- **`Look::reference()` asks for nothing.** Exact comparisons and cost runs use it.
- **A game made with the public SDK never traces.** Its 3D host asks for no ray queries and draws on the portable recipe
  (`crates/thrum/src/game/play/hosted.rs`, `hosted/solids.rs`).

## Ask

Rays need two things from the host before the device opens, and a request on the scene before it is prepared.

1. Return `HardwareFeature::RayQuery` from `Game::hardware_requests`, with `required: false` for a preference. A required
   feature the device lacks refuses the launch.
2. Return the same feature from `Game::prefer_apple_tile_with`. Only the Apple tile recipe traces. An explicit
   `THRUM_RECIPE=portable` or `THRUM_RECIPE=apple-tile` always wins over the preference.
3. Set the request. On the sky kit both host calls follow the look, so this is the only step, and it reaches occlusion and
   probes only. A host that fills its own `SyntheticScene` can set all of them:

| Field of `SyntheticScene` | What it gives | Without rays |
|---|---|---|
| `sun_shadow_method: Traced` | Hard Sun shadows at any distance | Shadow maps |
| `sun_penumbra` | A soft edge that widens with distance from the caster, on a traced Sun | Shadow maps |
| `lamp_shadows` | A hard shadow from each lamp in the main view | No lamp shadows |
| `ambient_occlusion` with `preferred: Traced` | Contact shade from things off screen | Screen-space, same radius |
| `global_illumination: Probes` | Bounced light from the probe volume | The screen-space bounce |
| `ray_hit_radiance` | The colour of what a reflected ray hits, for a water or mirror shader | Nothing |

The scene structure is built when any of them needs it. `ray_structure` asks for it alone, for a debug view.

**Any contribution on the scene can turn all of it off.** A `SceneContribution` that leaves
`supports_candidate_preparation` at its default of `false` makes the whole scene draw without rays, probes included, and
the picture still looks plausible. Water does support it; `thrum-water`'s `liquid.rs` and the navigation overlay do not.
Check the selection below after adding one.

**A contribution that wants light at a hit** returns `true` from `requests_ray_hit_radiance` and takes
`SceneSurface::ray_hit_radiance()`. Pair it with `environment_products_with_cloud()`: its shader calls `cloud_factor`,
which the plain `environment_products()` lacks.

## See what you got

On the sky kit, read the line printed to standard error when the scene is prepared, or call `SkyGame::observe_look`:

```text
reconstruction MetalFX, occlusion screen-space, bounced light probes, reflections screen-space, bloom on; AppleTile recipe
```

A fallback names its reason there, such as `bounced light screen-space (no probes: MissingRayQuery)`.

On any host, `FrameHost` answers `ray_structure_selection()`, `ambient_occlusion_selection()`,
`global_illumination_selection()` and `hit_radiance_selection()`. The reasons are in `RayStructureSelection`
(`crates/thrum-render/src/capabilities.rs`):

- `MissingRayQuery`: the device was opened without the feature. Step 1 is missing, or the hardware has none.
- `UnsupportedRecipe`: the feature is on and the scene runs the portable recipe. Step 2 is missing, or `THRUM_RECIPE` is
  set.
- `UnsupportedContribution`: a contribution cannot prepare a candidate.
- `PreparationFailed`: a pipeline or allocation failed, and the scene was prepared again without rays.

Chrome never traces: WebGPU has no ray queries.

## Turn the quality up or down

`FrameHost::quality_knobs()` lists the controls a prepared scene has, and `set_quality_knob(name, value)` changes one
before the next frame.

| Control | Range | Start | What it buys |
|---|---|---|---|
| `Sun penumbra` | 0–1 | 1 | The soft edge. 0 is a hard ray |
| `Sun penumbra settle length` | 1–31 | 16 | Frames remembered. Longer is smoother and slower to follow |
| `Sun penumbra dive limit` | 1–89 | 30 | How many degrees below the surface a ray may dip |
| `Sun penumbra rim rays` | 0–4 | 4 | Fresh rays along the edge of a moving shadow |
| `lamp maps` | 1–32 | 8 | Lamp shadow maps traced again for each picture |
| `Ambient occlusion extent` | 0–2 | 1 | No rays, half resolution or full resolution |
| `Ambient occlusion settle length` | 1–31 | 16 | As for the Sun |
| `ray hit Sun shadow` | 0–1 | 1 | Whether light at a hit is shadowed by the Sun |

In a governed scene (`Sampling::Governed` on the Apple recipe), a late frame lowers the penumbra, its rim rays and the
occlusion extent without being asked.

## Try it in the proving ground

`THRUM_RAY_TRACED_SHADOWS=on ./dev cargo run --release -p v1-game` draws the proving ground with a soft traced Sun and
asks the device for what it needs. For one effect at a time, set `THRUM_HARDWARE=ray-query?`,
`THRUM_RECIPE=apple-tile` and one of `THRUM_SUN_SHADOW_METHOD`, `THRUM_SUN_PENUMBRA`, `THRUM_LAMP_SHADOWS`,
`THRUM_AMBIENT_OCCLUSION` or `THRUM_GLOBAL_ILLUMINATION`. The two Sun variables, the lamps and the traced view need the
`proving` feature, which is on by default. No other scene reads any of the variables here but `THRUM_RECIPE`. Their values
are parsed in `examples/v1-game/src/content.rs` and `src/ambient_occlusion.rs`.

`THRUM_TRACED_VIEW=on`, with the same hardware and recipe settings, draws the scene by rays alone. Look there first when a
shadow is wrong: what is missing from that picture is missing from the structure.

`scripts/ray_tracing_cost.py check` guards the recorded cost of the traced paths.
