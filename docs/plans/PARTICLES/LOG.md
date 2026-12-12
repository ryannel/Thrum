# PARTICLES log

- 2026-12-12 User, as the lead's task gives it: "Spray, splashes and other particles: the planner decides where they fit in the engine, including a new module if that is best."
- 2026-12-12 Plan: a new module, the engine requirements' V5 Effects. A particle is a function of its birth and its age, so only births are state; births come from records and from a field on the GPU; the module whose look it is gives the kind. `WATERS` WP38 and WP40 are the first users. [Design](DESIGN.md#research-and-selection)
- 2026-12-12 `RAY-TRACING` design review Must Fix 1: a list admits ray demand only if every leaf supports candidate preparation, so a scene with thrown water would have turned water's reflection by ray off. The particle contribution supports candidate preparation from WP1 (WP1.5), and WP1 names `RAY-TRACING` WP3, which is Done, for the hook. No other item changed. [Design](DESIGN.md#the-draw)
