# Cooked cliff

Two tiles meet at world X = 0. Together they span 14 metres from shoulder into steep cliff.
An unbound outcrop stands to their right. The rock uses the ordinary cooked placement draw,
the physical sky, G6 colour and roughness factors, and temporal reconstruction.

Run with `./dev scene examples/cooked-cliff` or `./dev scene examples/cooked-cliff --web`.
The camera starts on a fixed near view. Sweep **Walk time** from 0 to 12 seconds to cross the
join and recede at 1.5 m/s. At the near view, set Sun elevation/bearing to 20°/108° or 9°/251°
to compare opposite grazing light.

Use these native environment variables before launching, or set the corresponding URL query
parameters on Chrome. These settings author a placement independently of the Sun and camera.

| Arm | Native | Chrome |
| --- | --- | --- |
| Authored binding | default | default |
| Twice the repeat | `THRUM_CLIFF_REPEAT=4` | `?detail=on&repeat=4` |
| Lower positive strength | `THRUM_CLIFF_STRENGTH=0.45` | `?detail=on&strength=0.45` |
| Hook with no normal bound | `THRUM_CLIFF_DETAIL=off` | `?detail=off` |
| No hook or normal | `THRUM_CLIFF_DETAIL=plain` | `?detail=plain` |

The default is two metres per repeat at strength 0.85. Neither edit changes geometry, albedo
or roughness. The separate outcrop is unbound in every arm. See the [asset provenance](../../docs/provenance/COOKED-DRAW.md).

## Submitted proof

On Mac, supply a cooked store in `THRUM_ASSET_STORE` and an output path in `THRUM_CLIFF_PROOF`
when launching the binary. Select `fixed` (the default), `realtime` or capture-off `cost` via
`THRUM_CLIFF_MODE`. The output gives the real adapter, recipe and submitted products. The
fixed and realtime drivers record the ordinary T2 image and its submission. For a realtime
walk under the second Sun, set `THRUM_CLIFF_SUN=b` on Mac or pass `sun=b` with the Chrome query.
The cost driver
reads completed frame CPU and GPU timing without starting the image tap.

On Chrome, launch the web scene with `THRUM_SCENE_WEB_CAPTURE=1`, then pass its printed URL
to `node examples/cooked-cliff/source/chrome.mjs URL OUTPUT PROFILE MODE detail=on`.
Use a fresh dedicated profile and repeat with the other bindings as needed. The capture-off
Chrome walk measures frame-call CPU and queue completion, not GPU-only pass time.

To record both arms under Sun B, use a fresh output directory and run
`node examples/cooked-cliff/source/chrome.mjs URL OUTPUT PROFILE realtime 'detail=off&sun=b' 'detail=on&sun=b'`.
Allow up to about 1.5 GiB of frame storage per realtime arm at 1280 × 720. The driver
budgets every capture opportunity without relying on the frames compressing well.
