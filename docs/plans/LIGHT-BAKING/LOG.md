# LIGHT-BAKING log

- 2026-12-20 User, in chat: "Yes, let's get baked and hybrid lighting into the plan as well. Dynamic by default and let the agents bake where it makes sense. I don't want baking to slow down the development experience at all." Decision 12 of the vision and scope document.
- 2026-12-20 User, as the lead gave it: "Ok fold this all into the orchestrator plan".
- 2026-12-20 Plan: a new module for the offline baker, which nothing depends on. WP1 (a job nothing waits for, with a controlled worker) has items. The brief's I1 is split by owner: the coverage record and the reference room are WP2 here, and the run-time rule is `LIGHTING` WP10, so `LIGHTING`'s dynamic sequence is not reordered.
- 2026-12-20 Design review 1, Must Fix 1. WP3 and WP4 trace the complete snapshot in the worker, resolve materials and visibility there and credit fixed emission and diffuse bounces by source. The module list now follows I4 for WP3 prerequisites. Live ray batches supply shaded colour and stay independent.
- 2026-12-20 Design review 1, Must Fix 2. WP1.3 now checks foreground control flow after a request. A reload that polls for publication before falling back fails even if WP1.2 completes.
- 2026-12-20 Design review 1, suggestion accepted. I9 and I13 establish eligibility on a device. Decision 98 reserves enabling local automatic baking to the owner.
