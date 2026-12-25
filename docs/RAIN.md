# Rain, puddles and sheltered ground

Making your own game? Start with [Make a game with Thrum](sdk/README.md).

Puddles stand only inside a hollows body. Ground elsewhere can take the forward wet material and
become darker or shinier. The game owns the rain record and its fixed-step state. The water map and
forward wetness provider read projections of the same committed tick.

The [Water example](../examples/water/README.md#rain-yard) and the V1 valley
both opt in when the scene starts. Their shipped [yard](../examples/water/rain.params.json)
and [valley](../examples/v1-game/params/rain.params.json) parameter files use
`rain.enabled`, `rain.rate`, `rain.drying` and `sky.solar_time`.
Within a prepared scene the Rain toggle stops new drops without discarding the
live history. Drying still advances at the selected rate. At zero drying the
surface can still lose water through percolation and its drains.

## Author the yard

1. Sample the modelled ground at cell centres on an x/z lattice. Pass the corner, spacing, counts
   and heights in metres to `thrum_rain_model::Ground::new`. Mark drains with `with_outlets` when
   water can leave through an interior cell. Use the same authored ground for the rendered mesh.
2. Make a `thrum_rain_model::Shelter` for each roof or canopy. Supply its name, world-space
   triangles and the fraction of rain it lets through. A solid roof uses `share: 0.0`.
   `Canopy::prepare` takes the x/z corner, column counts, shelters and rain model profile.
   `Canopy::prepare_sparse` is available for a large mostly open area. A vertical triangle covers
   no column. A third shelter in a column is refused with its name and location.
3. Build the tree with `Tree::prepare(&ground, &canopy, &rain_profile)`. Use its labels for the
   authored bed. Create `RainState::new(&tree)` and insert
   `BodyKind::Hollows(tree.water_hollows(&state.levels(&tree))?)` into the map's body list.
   Use `Map::prepare_with` and `rain_profile.map_limits()` so preparation enforces the same
   cell and hollow bounds. Keep the assigned body index for later updates.
4. Give each ground class its porosity, soak rate, percolation, pore capacity, surface relief,
   steepest retaining slope, and wet appearance. Construct `GroundStores::new(&classes)`.
   One catchment uses one class for its fill account. Give contrasting catchments their own tree
   and state, as the yard does for its track and paving. The forward projection tags each
   cell with its class, bed height, hollow label and pit. Give the
   `thrum_water::wet_ground::WetGround::new` constructor the canopy's `canopy_grid()`,
   the `HollowsGround` lattice, the classes and the hollow count. Lend its `provider()`
   to the scene.
   Opaque ground and film share the same world-aligned relief. See the [yard recipe](../examples/water/src/island/rain_yard.rs).

## Drive the committed tick

Use `Rain { flux, drying }` in kilograms per square metre per second. A slider in
millimetres per hour divides its value by 3,600 before publishing the rate. On each tick, call
`RainState::step_with(&tree, rain, &stores, class, dt, threads, &mut report)` for each owned
catchment, then `stores.step(rain, dt)` once. Publish the levels with
`map.set_levels(hollows_body, &state.levels(&tree))`. Publish the same tick's exposure reaches,
levels, marks and damp margins through `WetGround::publish`. Keep that provider and map alive
across slider edits.

Attach `Some(RainBands)` to the map with `set_rain` for resolved raindrop rings. Build it
with a `RainBandsProfile`, shared table from `RingProfile::table`, `RateHistory` that
spans a ring's lifetime plus one tick, and the same canopy as the fill step.
Commit one rate per interval and use `map.set_rate_history` to publish the new history.
Setting the rate to zero stops births at that interval. Keep committing zeros until the old
rings expire.

Enable `interaction` in the water profile to give the game an impulse mailbox and add
`fine_interaction` for the sub-metre interaction level. Get the mailbox through
`water.interaction_mailbox()`. At a wet footfall use its `post_impulse` with an
`Impulse { id, place, vertical, radius, tick }` with a stable ID, world x/z in metres, a downward
vertical impulse in newton-seconds, and the intended tick. Use the ordinary map or body query to
skip dry contacts. A full input batch keeps impulses in ID order and counts the excess. Rain
rings use the rate history directly.

Declare a hollows body only where puddles can stand. Attach rain bands only to a map that needs
rain rings and omit the fine level when ordinary interaction waves suffice. Lend the
ground provider only when forward wetness is desired. With a hollows body, that provider
also admits the standing film unless the water profile sets `omit_standing_film`. A forward-only
field can be prepared with `new_forward_at_datum`. Set `scene_mirror` on a water profile that
also enables the optics scene-reflection path. Enable Sun shadows on the scene so the
water reads its lent Sun visibility. The [full island yard](../examples/water/src/island.rs)
and [V1 valley](../examples/v1-game/src/rain.rs) show the two host connections.

## Refused authoring and input

- The ground rejects nonfinite heights or coordinates, nonpositive spacing, and a table whose
  count disagrees with the lattice. Bed, labels and levels must agree. Separate levels in wet
  edge-adjacent cells hold the last level table and increment the held-table count.
- A shelter needs finite triangles and a transmission between zero and one. A rain tick needs
  finite, nonnegative rates and a valid step and worker count. Stored ground rejects an unknown
  class or a missed store step. A class table has at most eight entries.
- Rain bands refuse an invalid schedule or a history too short for ring life. Scene mirrors
  require the optics scene-reflection path and the fine interaction level requires interaction.
  Keep a wetness field within the device texture limits.
