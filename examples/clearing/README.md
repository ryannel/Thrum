# Roe clearing

Run `./dev scene examples/clearing` on Mac or add `--web` for hardware Chrome. The shot control
selects side, silhouette, mirror, far or above (0–4) for the flat-floor routes, and ground side,
ground front, feet or watch (5–8) for the ground course. All but mirror and far follow the
animals.

Two fixture animals stand, walk, quicken to a trot, slow, turn in an arc, stop and turn on the
spot to each side, the second later and at other speeds. The example plays the world: it commits a
route for each animal (`src/route.rs`) and nothing else. `thrum-animation` reads each animal's
committed transform on every published tick and, from the cooked locomotion set `roe/locomotion`,
plays one gait at a time advanced by achieved distance or heading, inertialises each change, bends
the spine and neck and leans the body into a turn, and holds each planted hoof where it landed.
The pose never moves the animal. The fixed-sample control scrubs the routes to a moment; at -1 the
routes play and start again after a rest.

From 25 s the two animals are at the ground course south of the clearing (`assets/course.gltf`):
a slope up, a side slope across, a 0.12 m step and a bank down to uneven ground at its foot. The
world commits each move over it with SIM-3D's kinematic move (`src/route.rs`, step height 0.2 m,
slope limit 40°) against the course's own triangles as fixed collision (`src/ground.rs`). The
first animal walks the course and stops at the foot; the second follows, walks round it and stops
beside it, and for a while each watches the other's head through the committed look target.
`thrum-animation` asks the same published ground for the height and normal under each foot
(`SkinnedPlacement::on_ground`): hooves meet and tilt to the ground, the hips lower to keep them
in reach, the body pitches and rolls with the ground and the neck and head turn to the target.
The ground layer is always on, on the flat floor too, where it leaves the pose as it was.

The mirror shot keeps FAUNA WP1's reflection witness: one cooked clip played in place over the
pool (`src/gait.rs`).

The fixture is an original, redistributable small rig, not the forest's final animal. Run
`python3 examples/clearing/generate.py` to regenerate the asset folder: `roe.thanim` (skeleton,
skin and the authored clip timeline), `roe.thloco` (the locomotion set's loops, its feet and their
leg chains, the joints that bend into a turn and the look chain of neck and head), `course.gltf`
(the ground course) and `roe-authored.json` (the generator's strides,
turn angles and contacts, which the cook tests compare with the cooker's findings). Run
`python3 examples/clearing/check_footing.py` to check the soles of the authored clip timeline.
[Provenance](../../docs/provenance/FAUNA.md).

The cooker produces `roe/skeleton`, `roe/skin` and `roe/clip` from `roe.thanim`, and
`roe/locomotion` from `roe.thloco` with its sibling `roe.thanim`. It finds each travelling gait's
stride and each foot's contact, each turn's angle and side, the speed bands and the matching
phases, and refuses a set it cannot use by name, keeping the last good one. Joint records are
parent-first and have stable names. The root convention is `in_place`: root local +X declares
forward and its heading is measured in the Y-up XZ plane relative to rest.

Run the native binary with `THRUM_ASSET_STORE` and `THRUM_CLEARING_INSPECT` for the T2 fixed and
realtime submissions at 1280×720 (`TAKES` in `src/inspection.rs`; `THRUM_CLEARING_TAKES`, a
comma-separated list of take names, captures only those), then
`examples/clearing/package_inspection.py metal <runs…> <output>` to package them (several runs
when a capture is split by take, as Chrome's 4 GiB output allowance needs for the ground takes). Use
`scripts/check_mirror_browser.mjs --case clearing` for the same takes in Chrome. Use
`scripts/animation_cost.py capture WP1 --binary … --store …` under the shared GPU lock for the
near and far cost pair, and `scripts/animation_cost.py capture WP2 --store …` for the ground
take's pair with the ground layer on and off (`THRUM_CLEARING_COST_PAIR=ground`). The cost mode isolates the same lit main-view draw in one timestamped
render pass, so it is a tripwire, not the cost of the ordinary fused pass. Its FAUNA side is the
clearing built at FAUNA's last change, whose own recorded pairs `scripts/fauna_animation_cost.py`
still checks.
