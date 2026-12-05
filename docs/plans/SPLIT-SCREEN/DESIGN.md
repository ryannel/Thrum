# Two local players in one 3D scene

The [racer goal](../../design/NEXT-GOAL-RACER-GAME.md) commissions local play at full screen on native Mac and
hardware Chrome. The engine provides two independent players, cameras and sets of actions in one game. An
outside game chooses its controls, camera poses, craft, rules and art. Its own design review precedes its build
and its playtests decide whether racing is fun. Every work package here waits for the recorded V1 exit and delivery of the forest valley in SHOWCASE WP17.

For repeatable engineering comparisons, the fixture cruises at 100 m/s and boosts to 200 m/s at 60 ticks/s. At
boost it covers 3.33 m per tick. The thin hazard is 0.25 m thick. The streaming route spans more cells than the
admitted working set and includes both overlapping and disjoint demand. These are fixture inputs. The outside
game sets its own speeds and handling.

## One world, one output, two presented views (WP1)

The current renderer prepares one set of scene, motion and output targets in
`crates/thrum-render/src/synthetic.rs`. Its secondary pass draws opaque geometry for a contribution. A
reflection may omit sky and history and requires its camera on the main camera's vertical. Preserve that product
for water. Player two needs a **presented view** with the full C07 frame contract, including when the players
are kilometres apart.

At frame start take one pair of committed endpoints and one interpolation time. Prepare shared instance rows,
cooked resources, world-space environment products and view-independent simulation once. For each stable camera
instance, derive its viewport aspect, cull, depth, camera-relative air, shadows, exposure and history. Reuse a
result between cameras only while its spatial and temporal coverage fits both. Each camera's visibility includes
off-camera shadow casters. Size targets to the viewport and chosen render scale. The rectangles tile the
selected output extent, including its last odd pixel. Composite before the host presents once. Key
reconstruction and effect histories by the actual submitted view and epochs under C07. A cut in one camera
invalidates that camera. Replacing the device invalidates both. One player gets one full view and incurs no
second-view allocations or draws.

The comparable cost is one full view versus two halves at the same combined output pixels, route, recipe,
governor settings and sky. Measure nearby and far-apart cameras. Record shared CPU preparation, per-view CPU/GPU
work, peak live bytes, internal extents, submission and present intervals. Two half views still need two
visibility and camera-relative lighting evaluations. Averages alone can conceal a missed display interval. Use
the existing registry, portable recipe, governor and T2 captures.

## Local input and sound (WP2 and WP3)

GAME-SDK WP15 supplies the platform pad adapters and typed bindings. The current
`crates/thrum/src/game/input.rs` polls physical devices into `Player::FIRST` even though its sampler admits
frames by seat. Bind each connected Xbox controller to one local Player explicitly. Sample buttons, sticks and
analog triggers into that player's existing action maps at the tick boundary. Modal focus consumes only that
player's actions. On focus loss or disconnect clear latched values. Keep the other seat stable even when device
indexes change. Require a deliberate join/reclaim before a replacement pad takes control. A single-pad game
keeps its usual first player and may seat a game-controlled rival.

GAME-SDK WP18 supplies the public Sound look and event-driven Audio over AUDIO's cooked assets and device
outputs. The audio handle already updates a running emitter's pitch, volume and place. Expose live pitch
alongside volume on the existing look, so a change in thrust or damage can change a continuous engine tone
without restarting it. The game supplies the mapping and samples. For each sounding entity, start with its
`Sound` volume and pitch each frame and apply only the `Shown<Sound>` overrides from the screen whose camera
the game selected as the C11 listener. Submit that result once to the entity's existing emitter for the output,
whichever viewport runs first. The same screen supplies these settings for unpositioned loops. In WP3's
output tap, a loop given different volume and pitch by each screen must have the level and frequency of the
selected screen playing it alone in both viewport orders.

Dispatch each event-driven play once using the C11 event identity plus its authored play within that
event. Two screens observing a hit must not double it; distinct sounds authored for that hit still play. Keep
one selected spatial listener per output under C11. For an engine or hit the game may choose unpositioned local
feedback so both players hear it even when far apart. Select its routing once for that play or emitter. An
additional camera never silently changes the listener. Pause, despawn, seek and device interruption follow
AUDIO's existing lifecycle. Use the output tap and play outcomes to verify what was mixed.

## What an outside game writes (WP4)

Use the existing Player, typed actions, control function, Level3d, Camera3d, frame functions and screen-local
state. Bind one camera, UI layout and input context to each local player. The game runs rules once per committed
tick and reads a contact in those rules, where it owns damage and the resulting change in performance. The same
control function takes one player's actions or a bot's. Frame functions consume the committed result. Adapt
CONTENT-LOOP WP10's regions and SIM-3D WP6's guided move through the public SDK. Give the maker a documented way
to author the route and its region manifest, cook them, select streaming budgets, submit the two observers,
steer, read a hit, and follow each player in their own viewport. Keep loader handles, platform device IDs and
renderer internals out of rules.

Try the additions first in two small SDK clients, a one-camera guided mover and two independently steered
movers. Check the calls against GAME-SDK's worked examples before implementing the adapters. Resolve any shared
interface change with its producer and consumers through the planner. The fixture belongs to Thrum's SDK tests.
The racer's stages, rewards, parts, boosts, abilities, rivals, art and tuning live in its repository. It records
gaps in its ENGINE-FEEDBACK.md.

## Speed in each camera (WP5)

A frame function drives the existing camera rig's shake and an optional motion-blur contribution from speed,
boost and impacts. Apply a bounded, decaying shake to that camera's presentation pose. Sample motion and depth
from its own C07 frame, limit the blur reach at depth edges and within its rectangle, and composite HUD text
after the effect. A cut or invalid correspondence suppresses the stale sample. Expose independent strengths
including off. Disabling blur removes its pass. Reusing the renderer's motion input avoids a second velocity
pass. Use the existing reconstructor and compare costs with effects on and off on the same pair of views.
Neither the shake nor the blur modifies steering or collision.

## Qualification (WP6)

Use a small public-SDK consumer built outside the checkout against a pinned revision, with one authored course,
differing line choices, a thin hazard and identifiable scenery at successive streaming boundaries. Run the same
route at normal and maximum authored boost, with the players together, separated and reunited at sunset. Record
the speed, display rate, extents and actual recipe with each result. Full-screen cadence is judged at the
display's refresh on both targets. Use capture-off timing and separate fixed and realtime T2 evidence. The owner
judges smoothness with both Xbox controllers connected. The external game's playtests judge feel, challenge and
reward choices. A finding goes back to the owner of the failing capability. An engine fixture alone cannot
certify the finished game.

The [module list](../ARCHITECTURE.md#track-9-the-engine-for-the-racer) records the forest delivery gate. Qualify the racer's dry course first and reuse the released visual capabilities where its tracks need them.
