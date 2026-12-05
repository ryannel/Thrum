# ENVIRONMENT provenance

WP1 uses the existing V1 exit proving ground, its shipped meshes and terrain,
and the CLOUDS and ATMOSPHERE providers already in Thrum. It adds authored
camera keys and weather controls in [the forest day route](../../examples/v1-game/routes/forest-day.json)
and [its world-tick input](../../examples/v1-game/src/forest_day.rs). No external
assets, code or Broadsides material were introduced.

The route binds the cooked exit closure at generation 1 and root
`3e048177f1de58d8a1d1893bd035817be7027b18d1ea863f352450f4a7d6ef08`.
To cook that closure, use `copy_source(run, exit_assets=EXIT_SOURCE)` from
`scripts/run_v1_showcase.py` to overlay the exit assets on the showcase source,
then run the workspace's locked `thrum-cook cook run/source run/store`. The
capture recipe and native and browser source identities are in the WP1 working
evidence folder at `.orchestrate/evidence/ENVIRONMENT/WP1/`.
