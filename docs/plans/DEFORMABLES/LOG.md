# DEFORMABLES log

- 2026-12-20 User, in chat: "3D rigid-body dynamics - no let's get this in. we need to build for 3d as a first class citizen and do it now. Same for rag dolls and all the rest." Decision 11 names soft bodies, cloth and ropes.
- 2026-12-20 User, as the lead gave it: "Ok fold this all into the orchestrator plan".
- 2026-12-20 Plan: a new module for ropes, cloth and soft bodies: particles and constraints solved by position in small steps, on an authoritative tier in the rules profile and a presentation tier between ticks. WP1 has items and needs only `SIM-3D`. WP2 to WP5 are headings that wait for `DYNAMICS-3D`.
- 2026-12-20 Design review 1, Must Fix 1. Pins and contacts now leave their opposite impulses and points in authoritative state for one delivery before the next rigid step. WP4 checks a first impact across rewind and baseline restore.
- 2026-12-20 Design review 1, Must Fix 2. WP1.1 now requires the pinned strand to swing and bend under tension, the patch to fall and fold on its supports, and the block to lose and regain thickness. Took the sphere suggestion because a triangle mesh uses existing fixed collision.
- 2026-12-20 Design review 1, Must Fix 3. WP1.1 bounds peak stretch, bend beyond the allowed fold and signed volume error separately at each setting. The five runs guide the default without requiring peaks to fall in order.
