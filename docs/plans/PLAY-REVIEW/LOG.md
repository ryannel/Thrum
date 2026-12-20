# PLAY-REVIEW log

- 2026-12-20 User, in chat: "I think this process is most effective when we give the AI agent and the human the same thing to look at when they are building." And on feedback: "I think this can be as simple as a copy and paste reference to a point in the simulation." Decision 10 of the vision and scope document.
- 2026-12-20 User, as the lead gave it: "Ok fold this all into the orchestrator plan".
- 2026-12-20 Plan: a new module for kept turns (takes), markers, comparison in the browser, variants and sharing. WP1 and WP2 have items. It builds on `GAME-SDK`'s experiment, recordings and traces and adds no second format. Its commands go in its own folder of the tool through `GAME-SDK` WP119's command table.
- 2026-12-20 Design review, Must Fix 1. The manifest indexes frame records independently of pictures. WP2.1 distinguishes paused submissions across a resize without points or pictures. WP2.2 recovers both selections after reconnect and a refused save.
- 2026-12-20 Must Fix 2. A marker carries its project's opaque identifier. WP2.1 distinguishes a foreign paste into a project with no files from the origin from a missing local take. Resolution stays offline.
- 2026-12-20 Must Fix 3. WP1.1 uses measured bytes, reopens the third take before the fourth displaces it and checks refusal of an over-budget pin separately. Both original pins survive each case.
- 2026-12-20 Must Fix 4. WP1.1 checks populated and empty events and readings. WP1.2 keeps the book's first plan unchanged and verifies its empty readings.
- 2026-12-20 Accepted the replay suggestion. WP1.2 ties fresh SDK digests and capture records to the retained start and inputs so returning stored hashes alone cannot pass.
