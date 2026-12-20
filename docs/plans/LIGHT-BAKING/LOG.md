# LIGHT-BAKING log

- 2026-12-20 User, in chat: "Yes, let's get baked and hybrid lighting into the plan as well. Dynamic by default and let the agents bake where it makes sense. I don't want baking to slow down the development experience at all." Decision 12 of the vision and scope document.
- 2026-12-20 User, as the lead gave it: "Ok fold this all into the orchestrator plan".
- 2026-12-20 Plan: a new module for the offline baker, which nothing depends on. WP1 (a job nothing waits for, with a controlled worker) has items. The brief's I1 is split by owner: the coverage record and the reference room are WP2 here, and the run-time rule is `LIGHTING` WP10, so `LIGHTING`'s dynamic sequence is not reordered.
