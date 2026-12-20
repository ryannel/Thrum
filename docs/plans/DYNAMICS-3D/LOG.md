# DYNAMICS-3D log

- 2026-12-20 User, in chat, correcting a proposal to defer it: "3D rigid-body dynamics - no let's get this in. we need to build for 3d as a first class citizen and do it now. Same for rag dolls and all the rest." Decision 11 of the vision and scope document.
- 2026-12-20 User, as the lead gave it: "Ok fold this all into the orchestrator plan".
- 2026-12-20 Plan: a new module for rigid bodies in 3D, beside `SIM-3D`, which keeps shapes, queries and the kinematic move. WP1 (the solver trial) and WP2 (the body calls tried in two programs) have items. WP3 to WP12 are headings until those two report. The solver is chosen by five gates the design fixes, as the owner's brief asks.
- 2026-12-20 Design review 1, finding 1. Section 2 and WP1.2–5 separate a failed gate, evidence it prevents and a passing alternative that loses on cost and maintenance. The winner needs all five passes.
- 2026-12-20 Finding 2. WP1 compares live body and contact state at the zero-bounce save boundary and through continuation, including cached impulses. G5 accounts for solvers that reconstruct contacts.
- 2026-12-20 Finding 3. WP7 finds candidates across both bodies' motion and advances by a bounded closing speed using existing SIM-3D distance tests. The turning blade must hit between clear endpoints and clear a near miss.
- 2026-12-20 Finding 4. WP6 makes the drop, offset push, friction change, inspection and first fall replay playable. WP7 adds the saved shot at the stack and WP8 adds a working limited hinge in the same workshop.
- 2026-12-20 Finding 5. WP12 routes each contact's impulse to the struck piece's bonds by shared area. The game identifies anchors at placement. Opposite strikes and loss of the last support distinguish local damage from collapse.
