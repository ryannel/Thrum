# PLATFORM-RUNTIME-WEB plan

The browser shell in `thrum_app::web` (gate G3b). [Design](DESIGN.md) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md) · siblings [Mac](../PLATFORM-RUNTIME-MAC/PLAN.md) and
[iOS](../PLATFORM-RUNTIME-IOS/PLAN.md)

## WP1 The V1 page runs unchanged in Chrome on the engine's own web shell: done
[record and reviews](../../../.orchestrate/evidence/PLATFORM-RUNTIME-WEB/WP1-record.md)

## WP2 Chrome submits the next frame as soon as a frame slot is safe to reuse

Take [River Bend priority](../ARCHITECTURE.md#river-bend-priority) after round one. Reproduce on
Thrum's proving ground. Keep the outside runs private and out of tests, evidence and Git.
Build the browser check in the working folder and retain the deterministic regression in the engine.
Run the profiler recovery control with draw diagnostics off and on.
Keep the reservation trace separate from the profiler delivery record.
ATMOSPHERE WP26 owns the Sun warning.
The two original [follow-ups](DESIGN.md#follow-ups) remain outside this repair.

## WP3 Chrome keeps feeding GPU time to the governor when Sun shadows drop out

Follow WP2 immediately at the same [post-round-one priority](../ARCHITECTURE.md#river-bend-priority),
ahead of other unstarted features. Use engine-owned inputs only. Keep the outside runs private and
local, out of qualification, evidence and Git. ATMOSPHERE owns Sun shadow encoding.
