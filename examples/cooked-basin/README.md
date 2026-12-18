# Cooked basin

Stone pillars and rocks stand around a mirror basin under a low Sun. Run it with
`./dev scene examples/cooked-basin` or `./dev scene examples/cooked-basin --web`. Sweep
**Route time** from 0 to 12 seconds. For the first four seconds the camera turns in place,
looking down into the water. It then raises its gaze and walks along the basin while panning.

The scene is a witness for cooked static meshes that are outside the camera. The four pillars
beyond the basin stay above the top of the frame while the camera looks down, but they appear
in the water. The four pillars behind the route never come into view, yet at a Sun elevation
of 9° their long shadows reach across the floor ahead. The pillars and rocks beside the route
cross the side edges as the camera turns and walks. Half the pillars are single-level surfaces
(`CookedConfig::mesh_lods`); the rest, and the rocks, are ordinary placements.

| Arm | Native | Chrome |
| --- | --- | --- |
| Draw path selected from the adapter | default | `?path=auto` |
| Direct indexed draws | `THRUM_BASIN_PATH=direct` | `?path=direct` |
| Unculled control: every placement in the main view | `THRUM_BASIN_CULLING=bypassed` | `&culling=bypassed` |

The meshes and white texture are copies of the [mirror example](../mirror/README.md)'s post,
rock and ground. See the [asset provenance](../../docs/provenance/COOKED-DRAW.md#cooked-basin).

## Submitted proof

On Mac, cook the assets with `thrum-cook`, then supply the store in `THRUM_ASSET_STORE` and an
output folder in `THRUM_BASIN_PROOF` when launching the binary. Choose the mode with
`THRUM_BASIN_MODE`: `fixed` (the default) saves exact stills at route times 0, 1 and 7 seconds,
`realtime` saves every submitted image of the route at real opportunities, and `cost` walks the
route without capture and records completed frame timings. Every mode records each frame's
cooked main-view counts: placements submitted and culled, triangles, draws and meshlet culls.

On Chrome, launch the web scene with `THRUM_SCENE_WEB_CAPTURE=1`. Pass its printed URL to
`node examples/cooked-basin/source/chrome.mjs URL OUTPUT PROFILE MODE QUERY...`, with one query
per arm, such as `path=auto&culling=on`. Use a fresh, dedicated profile. The Chrome cost walk
measures frame-call CPU time and queue completion, not GPU-only pass time.
