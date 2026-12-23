# PUDDLES plan

Rain, puddles and wet ground in the one water system. [Design](DESIGN.md) · [done-when file](DONE.json) ·
[log](LOG.md) · [module list](../ARCHITECTURE.md) · [`WATERS`](../WATERS/DESIGN.md)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff),
[the rulings](../ARCHITECTURE.md#seam-rulings-for-puddles) and [Exact baselines](../ARCHITECTURE.md#exact-baselines).

<a id="open-for-the-human"></a>

## Open for the user

- Assumption: drying is one rate the game or weather sets (turned up in demos); outside canopy and eave drip zones (`WP13`), shaded ground dries as fast as sunlit ground.
- Assumption: rain rings and splashes every exposed water body, including puddles, lakes, rivers and the sea.
- Assumption: puddles stand only inside marked hollows bodies (up to ~100 m across at 2.5 to 10 cm cells), where dips and overland runoff routes are modelled; ground elsewhere darkens and shines without holding puddles, and off-screen scenery is mirrored at the two dominant water heights.
- Assumption: rain, overland outflow and overboard deck runoff record C09 `external-reservoir` receipts on prescribed lakes, rivers and the sea without raising lake or river stage, unless the owner overturns decision 29 and authorises a C09 domain-edge extension with `WATERS` and `RIVERS`.
- Assumption: wet footfalls (`WP14`) model walker sole moisture and shallow soft-soil tread relief; deep mud ruts, vehicle tyre tracks, dry outlines under moved vehicles, lens drops and rain sound stay out.
- Assumption: streaks, surface splashes, near-field water rings and falling canopy drips use stateless world- or receiver-anchored schedules — coupled drop by drop near the viewer where single drops can be followed, and rate-matched farther away or in dense rain — thinned by a quality knob (`Off` to `Ultra`), keeping `PARTICLES` WP1 on its creative hold.
- Assumption: shelter is at most two 2.5D intervals per column (a third is refused at preparation), and all forward/film data packs into the single `wetness_field` texture with zero added sampled texture bindings.
- Assumption: in the V1 valley rain stays behind an off-by-default selection so the exit scene is unchanged.
- Assumption: `WP10` to `WP15` are built by the owner's visual battery Codex session, not by orchestrate's builders, and held by the lead for that session.
- Assumption: CPU model invariants (mass balance, slanted rays, routing, interception, sole decay) are guarded in `thrum-rain-model`, whole-look visual quality is judged first in motion with no target images, water-query cost is proved at the island's 54 stations, and Mac 2560×1440 timings under load are tripwires rather than pass/fail gates.

## WP1 On the CPU alone, rain fills the hollows of a stretch of ground: puddles stand level where it dips, spill into each other, join into one and part again as they dry, and ground under a roof stays dry: done
[review](../../../.orchestrate/evidence/PUDDLES/WP1-review.md)

## WP2 On the CPU alone, ground wets and dries as ground does, sheen first and darkness last, and a raindrop's rings spread as water's own waves do: done
[review](../../../.orchestrate/evidence/PUDDLES/WP2-review.md)

## WP3 On the island, rain fills the hollows of a yard: puddles lie level in the ground, grow, join and shrink with a clean waterline, show the ground through them and mirror the sky, and a float sits in one: done
[review](../../../.orchestrate/evidence/PUDDLES/WP3-review.md)

## WP4 Rain rings every water it falls on, the puddles, the lake and the sea, more and rougher as it grows and not at all under the roof, and the rings run out when the rain stops: done
[review](../../../.orchestrate/evidence/PUDDLES/WP4-review.md)

## WP8 A footfall or a dropped stone in a puddle sends rings across it at the speed its depth gives, and they die at its edge and stop at a dry sill: done
[review](../../../.orchestrate/evidence/PUDDLES/WP8-review.md)

## WP5 The ground itself gets wet: paving and earth darken as the rain starts, a sheen gathers in the paving's joints and mirrors what stands on it, the ground under the roof stays dry, sand is dark where waves have run, and it dries sheen first and darkness last: done
[review](../../../.orchestrate/evidence/PUDDLES/WP5-review.md)

## WP6 In the V1 valley, behind a selection, a shower darkens the desert floor and its rocks and leaves puddles in a patch of ground, and with the selection off the exit scene is what it was: done
[review](../../../.orchestrate/evidence/PUDDLES/WP6-review.md)

## WP7 A visitor starts and stops the rain, sets how fast things dry and takes the day from dawn to night, and the puddles and the wet ground mirror the scenery round them and hold up in motion, on the Mac and in Chrome: done
[review](../../../.orchestrate/evidence/PUDDLES/WP7-review.md)

## WP9 Two foreground puddles keep their mirror views when a wall hides a larger lake: done
[review](../../../.orchestrate/evidence/PUDDLES/WP9-review.md)

## WP10 Walk from shelter into wind-driven rain: slanted streaks, splashes, rings and darkening ground agree with the passing front, on the Mac and in Chrome

Built by the owner's visual battery Codex session, not by orchestrate's builders; held by the lead for that session. Foundation link between `CLOUDS`'s `FrontFrame` (and authored rain), 2.5D slanted shelter, spatial ground tiles and unified streaks, splashes and water rings. Near the camera (including first and last drops at a wind-moving shelter edge), drive trackable falling streaks, `after_opaque` surface splashes and near-field `cascades` water rings from one stateless impact-anchored drop schedule `(p_hit, t_hit)`, handing over smoothly to rate-matched streaks and periodic `RainBands` farther away and in dense rain. Pack into `wetness_field` with zero added sampled textures, fit connected `CLOUDS` + `PUDDLES` forward, water-surface, standing-film and `after_opaque` bindings inside Chrome WebGPU's `16`-texture and `12`-uniform / `8`-storage ceiling (ruling 10), extend `wetness_gpu`, `rain_bands_gpu` and `rain_capabilities_gpu` without adding a `device` test function, and leave `PARTICLES` WP1, `WATERS`, `RIVERS` and running modules untouched.

WP10.5 judges [the accepted take](../../../.orchestrate/evidence/PUDDLES/WP10/README.md#wp105-under-load)
at `e6d6d2f7b`. Run the item’s read-only check from the engine root. It rebuilds the paired summaries
from the saved frames and checks the answers beside that take. A later landing or a newer take leaves
this proof unchanged. The live `water_cost.py check` command can replace the published measurement.
If the published copies drift, restore the `measurement` object and matching dispositions from the
[accepted take and its sidecar](../../../.orchestrate/evidence/PUDDLES/WP10/reproduce.md#wp105-cost-record).

## WP11 On a moving boat, wind-driven rain wets the deck, leaves a lee behind the cabin that shifts through a turn, and splashes and rings the lake, on the Mac and in Chrome

Built by the owner's visual battery Codex session, not by orchestrate's builders; held by the lead for that session. Depends on `WP10` and proceeds independently of `WP12` to `WP14`: shade moving launches from their `MovingReceiver` slice (`v_rel = v_drop - v_body`), carry `WP10`'s coupled near-field drop events onto the craft's local lattice (plank-locked splashes, cabin roofs/bulkheads and turning cabin lee) and test the moving hull pose on near-field lake drops alongside the projected slanted hull shadow on periodic lake `RainBands`, extend `floating_gpu` with zero added `device` test functions, and leave open `WATERS` and `RIVERS` items untouched.

## WP12 Runoff gathers down a wet slope in visible threads and swells the pool at its foot when it arrives, on the Mac and in Chrome

Built by the owner's visual battery Codex session, not by orchestrate's builders; held by the lead for that session. Depends on `WP10` and proceeds independently of `WP11`, `WP13` and `WP14`: route excess water downslope with Manning travel speed in `thrum-rain-model`, pack runoff cover and flow vectors into `wetness_field` for advected `wet_film` threads, and extend `standing_film_gpu` with zero added `device` test functions.

## WP13 Trees and eaves hold rain and keep dripping onto ground and pools after the shower passes, on the Mac and in Chrome

Built by the owner's visual battery Codex session, not by orchestrate's builders; held by the lead for that session. Depends on `WP10` and proceeds independently of `WP11`, `WP12` and `WP14`: step conserving crown and eave interception reservoirs `C(x, z)` from static cooked shelter geometry without touching `VEGETATION` WP5 or `COOKED-DRAW` WP6, drive near-viewer post-shower `q_drip` drops through `WP10`'s coupled event schedule so each gravity-accelerating drip detaching from `y_underside` ends where and when its ground splash or pool ring begins, and extend `wetness_gpu` and `rain_bands_gpu` with zero added `device` test functions.

## WP14 Wet footfalls trail behind a walker on stone, wood and soil and change as the surface wets or dries, on the Mac and in Chrome

Built by the owner's visual battery Codex session, not by orchestrate's builders; held by the lead for that session. Mechanism depends on `WP10` and proceeds independently of `WP11` to `WP13`: step walker sole moisture and a bounded world/deck-anchored `FootfallRecord` ring under `step_store`, pack tile-binned records into `wetness_field`, and extend `wet_look_gpu` and `standing_film_gpu` with zero added `device` test functions.

## WP15 Connected weather presets from Low to Ultra and the 3D outdoor SDK weather surface hold up across the land and boat walks

Built by the owner's visual battery Codex session, not by orchestrate's builders; held by the lead for that session. After `WP10` to `WP14`, `WATERS` WP36, `GAME-SDK-3D` WP9.
