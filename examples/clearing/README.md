# Roe clearing

Run `./dev scene examples/clearing` on Mac or add `--web` for hardware Chrome. The shot control
selects side, silhouette, mirror or far. The scene starts with two idling animals and leads into
a phase-offset four-beat walk. The mirror shot frames the reflection of the flexing fixture on the
upper bank. Its real geometry is outside the camera and its shadow casting is disabled in this shot.

The fixture is an original, redistributable small rig, not the forest's final animal. The pose
driver owns world travel separately from the clip. Departure and arrival each have a track
for both walk phases. The torso eases into and out of travel, and the leg solver uses world-space
hoof anchors converted to the moving torso frame. A hoof changes anchors only during swing.
The separately rigged sole stays flat while the shin bends and the swing toe rolls only after
release. The idle blend moves only the head and neck. Run
`python3 examples/clearing/check_footing.py` to check all four soles between keys during the
steady walk and both transitions. Run `python3 examples/clearing/generate.py` to regenerate the
complete asset folder.
[Provenance](../../docs/provenance/FAUNA.md).

The cooker produces `roe/skeleton`, `roe/skin` and `roe/clip` from `roe.thanim`. Joint records
are parent-first and have stable names. Local transforms contain translation, XYZW unit
quaternion and positive scale. Each uniformly spaced pose lists a full palette. The clearing
driver repeats the authored walk and listening-idle ranges at their own closing keys. The root
convention is `in_place`: root local +X declares forward and
its heading is measured in the Y-up XZ plane relative to rest. X/Z travel and heading changes are
rejected, but the root may rise or tilt while keeping that heading. The skin holds four palette indices and nonnegative normalized
weights per vertex. A nonzero weight requires an in-range index at cook and at draw admission.

Run the native binary with `THRUM_ASSET_STORE` and `THRUM_CLEARING_INSPECT` for the T2 fixed and
realtime submissions at 1280×720. The side take shows departure and the separate arrival
take shows the last settling step from the same camera. Use `scripts/check_mirror_browser.mjs --case clearing` for the
same proof on Chrome. Use `scripts/fauna_animation_cost.py capture WP1 --binary … --store …` under
the shared GPU lock for the diagnostic cost pair. The cost mode isolates the same lit main-view
draw in one timestamped render pass. It includes the attachment load/store overhead and excludes
shadow/reflection draws, so it is a tripwire, not the cost of the ordinary fused pass.
