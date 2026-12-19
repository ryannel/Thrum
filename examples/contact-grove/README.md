# Contact grove

Boulders and half-buried roots stand on open soil while a low Sun sweeps from dawn toward
noon. Run it with `./dev scene examples/contact-grove` or `./dev scene examples/contact-grove --web`.
Sweep **Route time** from 0 to 12 seconds to walk a low orbit around the grove, and **Sun sweep**
from 0 to 1 to raise and swing the Sun. The open soil leaves every contact visible: where a
boulder meets the ground, where a root dips under it, and in the creases between rocks.

The scene is a witness for ambient occlusion on a `SkyGame` and material occlusion on cooked
surfaces. Ambient occlusion darkens only indirect light near contacts. Material occlusion scales the
cooked surface's indirect light by the boulders' occlusion map and factor, so sunlit faces keep
their colour. The albedo control darkens base colour by the same map, which also dims direct
sunlight: the paint ring that grounding should avoid.

| Arm | Native | Chrome |
| --- | --- | --- |
| Ambient occlusion off | `THRUM_GROVE_AO=off` | `?ao=off` |
| Screen-space ambient occlusion (default) | `THRUM_GROVE_AO=screen` | `?ao=screen` |
| Ray-traced ambient occlusion, falling back to screen-space where ray queries are missing | `THRUM_GROVE_AO=traced` | `?ao=traced` |
| Plain cooked surfaces | `THRUM_GROVE_SURFACE=plain` | `&surface=plain` |
| Material occlusion on the boulders (default) | `THRUM_GROVE_SURFACE=occlusion` | `&surface=occlusion` |
| Albedo-darkened control | `THRUM_GROVE_SURFACE=albedo` | `&surface=albedo` |

See [the asset provenance](../../docs/provenance/CREATOR.md#contact-grove).

## Proof

On Mac, cook the assets with `thrum-cook cook examples/contact-grove/assets STORE`, then supply the
store in `THRUM_ASSET_STORE` and an output folder in `THRUM_GROVE_PROOF` when launching the
binary; `source/mac_proof.sh STORE OUTPUT [MODES...]` runs the arms. Choose the mode with
`THRUM_GROVE_MODE`: `fixed` (the default) saves exact stills at three route times and Sun sweeps,
`realtime` saves every submitted image of the route at real opportunities while the Sun sweeps, and
`cost` walks the route without capture and records completed frame timings
(`THRUM_GROVE_TIMING=off` leaves GPU timing unrequested). Every mode records each frame's ambient
occlusion method, fallback and AO GPU time, and writes the game's final observation to `ao.json`.
Without `THRUM_GROVE_PROOF`, `THRUM_GROVE_AO_LOG=PATH` appends the observation of a window,
`sky::capture` or `sky::live_capture` run to `PATH` four times a second.

On Chrome, launch the web scene with `THRUM_SCENE_WEB_CAPTURE=1`. Pass its printed URL to
`node examples/contact-grove/source/chrome.mjs URL OUTPUT PROFILE MODE QUERY...`, with one query
per arm, such as `ao=screen&surface=occlusion`. Modes are `fixed`, `realtime`, `cost` and
`profiler`, which counts timestamp commands with the profiler off, on and off again and records
the profiler rows. Use a fresh, dedicated profile.
