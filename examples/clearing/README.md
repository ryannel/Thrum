# Roe clearing

Run `./dev scene examples/clearing` on Mac or add `--web` for hardware Chrome. The shot control
selects side, silhouette, mirror, far or above (0–4) for the flat-floor routes, and ground side,
ground front, feet or watch (5–8) for the ground course, and drink side, drink front, drink feet,
rest side, rest feet, pair side, pair feet, walker side, walker front and walker feet (9–18) for the
activity take. All but mirror and far follow the animals.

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

From 73 s the activity take (`src/route/activity.rs`) runs beside the pool. Each body's committed
transform now also carries what the world's rule says it is doing: an activity (`drink`,
`lie-down`, `get-up`), a stance (`crouched`) and a look target. The example names no clip and writes
no pose: the rig maps each activity to its clip, played as a loop or once, then its follower, and
each stance to its own locomotion set. Two roe walk side by side at one speed to the pool's edge.
One drinks, lifts its head to watch the other get up, drinks again and is made to walk off in the
middle of a drink. The other lies down on the shore's slope (`assets/shore.gltf`, also fixed
collision), lies there, gets up, turns and walks on. A roe at three fifths of full size walks
beside a full-size one. A two-legged fixture (`walker.py` writes `walker.thanim` and
`walker.thloco`) walks upright and drops into its own crouched walk while walking. It stops and
stands up where it stopped. It crouches again while standing, walks off crouched and stands up
while walking.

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

`head.face.gltf` beside the asset folder is a small animated head from `head.py`, drawn from
formulas, with named shape weights, one corrective and a clip. The example does not draw it yet.
`eval_head.py` reads it with no engine code and writes `head-samples.json`, which the cooker's and
`thrum-animation`'s tests compare with.

The cooker produces `roe/skeleton`, `roe/skin` and `roe/clip` from `roe.thanim`, and
`roe/locomotion` from `roe.thloco` with its sibling `roe.thanim`. It finds each travelling gait's
stride and each foot's contact, each turn's angle and side, the speed bands and the matching
phases, and refuses a set it cannot use by name, keeping the last good one. Joint records are
parent-first and have stable names. The root convention is `in_place`: root local +X declares
forward and its heading is measured in the Y-up XZ plane relative to rest.

`thrum mcp` opens the clearing off-screen ([engine scenes](../../docs/ENGINE-SCENES.md#ask-a-running-scene)).
Set `clearing.shot` to a shot and `clearing.sample` to a moment in seconds, then take a picture. Its `options` pick
a take below by its variable. For motion, `THRUM_SCENE_REPLAY=FOLDER` plays the timed control edits in
`FOLDER/replay.json` at a fixed 60 Hz and writes every submitted frame. `scripts/check_mirror_browser.mjs --case clearing`
records the takes in Chrome, `THRUM_CLEARING_TAKES`, a comma-separated list, picks some of them, and
`examples/clearing/package_inspection.py <runs…> <output>` packages them (several runs when a capture is split by
take, as Chrome's 4 GiB output allowance needs for the ground takes). Use
`scripts/animation_cost.py capture WP1 --binary … --store …` under the shared GPU lock for the
near and far cost pair, and `scripts/animation_cost.py capture WP2 --store …` for the ground
take's pair with the ground layer on and off (`THRUM_CLEARING_COST_PAIR=ground`). The cost mode isolates the same lit main-view draw in one timestamped
render pass, so it is a tripwire, not the cost of the ordinary fused pass. Its FAUNA side is the
clearing built at FAUNA's last change, whose own recorded pairs `scripts/fauna_animation_cost.py`
still checks.

## The herd take

Set `THRUM_HERD=1` when running the clearing or building its browser scene. Shots 0, 1 and 2
show the whole herd, travel to a walking roe and back over ten seconds, and look into the pool.
The seeded rule in `src/herd.rs` publishes 2,000 transforms at 60 ticks per second. The draw
selects a single pose for every animal from all camera and Sun requests.

## The fauna take

Set `THRUM_FAUNA=1` (or `?fauna=1` in the browser) for the FOREST-ASSETS WP6 take (`src/fauna.rs`): a buck, a
hind and a fawn-sized hind go through every gait and activity in a glade with a pool, and a hawk flies from
one snag to another. `src/fauna/paths.rs` commits where each goes, what it is asked to do and what it
watches; the rig does the rest. Its store comes from the
[herd delivery](../v1-game/assets/forest-herd-source/README.md), not from `assets/`.

## The views take and skinning paths

Set `THRUM_VIEWS=1` (or `?views=1` in the browser) for the ANIMATION WP4 views take (`src/views.rs`):
four near and four mid roe drawn at once in the main view, reflected in the pool and casting shadows
in both. `THRUM_SKINNING` (or `?skinning=vertex|force-compute-once|auto`) selects the skinning path.
Use `scripts/animation_cost.py capture WP4 --store …` on Metal and
`scripts/clearing_skinning_chrome.mjs --take views|herd` in hardware Chrome to record the paired
skinning rows checked by `scripts/animation_cost.py check WP4`. The Metal rows use the reference look; the Chrome
rows draw the page's standard look, so compare Chrome's paired rows, not its whole-frame figures, with older records.

The herd's takes are `wide`, `travel` and `pool`. For the Metal shadow check run the native binary with
`THRUM_ASSET_STORE`, `THRUM_HERD=1` and `THRUM_HERD_REACH=FOLDER`. It holds the camera and time while varying
mirror Sun reach, and writes `FOLDER/reach.txt`. Run `python3 scripts/animation_cost.py capture WP3 --store STORE` under the GPU
lock for the tiered and all-near comparison, using the release binary and the clearing's cooked store.
