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

The simulation advances the world once per due fixed tick under C02. At frame start both cameras sample the same pair of committed
endpoints at the same interpolation time. At 60 ticks/s on a 120 Hz display a later frame can reuse the pair
at a new interpolation time without advancing the simulation. Prepare shared instance rows, cooked resources
and world-space environment products once for the frame. For each stable camera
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

On 20 December 2026 the swarm demo game asked for several players on one machine and one shared screen
(its entry E13). `GAME-SDK` plans that as [a trial and a build](../GAME-SDK/DESIGN.md#several-players-on-one-machine-wp112-and-wp113),
which do not wait for the showcase. It is the same binding of a device to a player that WP2 describes below.
WP2's items are unchanged; the planner who gives `GAME-SDK` WP113 its items settles which of the two builds
the binding, so there is one.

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

For event-driven sound on a shared output, the game identifies each authored play with a stable key within
the event, for example hull strike or damage alarm. Both screens use the same key for the same play. The SDK
remembers the pair (C11 event identity, authored play key) for the lifetime of the event in the SDK's delivery
window. Only the first observation of each pair calls AUDIO. AUDIO assigns each call its own play
number and reports its outcome with the original event identity and tick. In the two-screen collision fixture
the strike and alarm must each start once and leave their own marker in the output tap. Keep
one selected spatial listener per output under C11. For an engine or hit the game may choose unpositioned local
feedback so both players hear it even when far apart. Select its routing once for that play or emitter. An
additional camera never silently changes the listener. Pause, despawn, seek and device interruption follow
AUDIO's existing lifecycle. Keep seat sampling and SDK sound routing as fast device-free regression guards.
Capture host pad traces and the silenced device output taps on Mac and Chrome once for their work packages.

## What an outside game writes (WP4)

Use the existing Player, typed actions, control function, Level3d, Camera3d, frame functions and screen-local
state. Bind one camera, UI layout and input context to each local player. On the scene's control line the
same control function takes one player's actions or a bot's and writes that character's requested motion.
After both controls have run, one SDK guided move takes both tick-start poses, shapes and requests to
[SIM-3D WP6](../SIM-3D/DESIGN.md#a-guided-move-at-speed-wp6). It applies the resolved poses together and
hands the ordered impacts to the game rule following the move in the same tick. The rule owns damage. Poses
and damage publish together at tick end. The next control step reads the changed performance and frame
functions show the committed result.

The public SDK carries two inputs to [CONTENT-LOOP WP10](../CONTENT-LOOP/DESIGN.md#terrain-and-scenery-along-a-fast-route-wp10).
Each active camera requests scenery for its current and approaching views. Each simulated mover requests
fixed collision for its current and approaching regions, including a bot with no camera. W2 admits required
collision at the pre-tick barrier before the guided move can enter. Document how a maker authors and cooks
the course and region manifest, selects budgets, supplies these demands and follows a player in a viewport.
Keep loader handles, platform device IDs and renderer internals out of rules.

Try the additions first in two small SDK clients. In solo play, the bot approaches a region a bend ahead,
outside the player's camera demand and initially missing its fixed collision. With an on-time fetch the bot
crosses on its first eligible tick and a public fixed collision query hits the new ground beneath it. In
two-player play the craft take crossing paths at boost, meeting halfway through a tick with disjoint start
and end poses and no fixed hazard. Both stop at their shared contact. One ordered impact naming both craft
reaches the game's damage rule that tick. Check the calls against GAME-SDK's worked examples before
implementing the adapters. Resolve any shared interface change with its producer and consumers through the
planner. The fixture belongs to Thrum's SDK tests.
The racer's stages, rewards, parts, boosts, abilities, rivals, art and tuning live in its repository. It records
gaps in its ENGINE-FEEDBACK.md.

## Speed in each camera (WP5)

A frame function drives the existing camera rig's shake and an optional motion-blur contribution from speed,
boost and impacts. Apply a bounded, decaying shake to that camera's presentation pose. Sample motion and depth
from its own C07 frame, limit the blur reach at depth edges and within its rectangle, and composite HUD text
after the effect. A cut or invalid correspondence suppresses the stale sample. Expose independent strengths
including off. Disabling blur removes its pass. Reusing the renderer's motion input avoids a second velocity
pass. Use the existing reconstructor and compare costs with effects on and off on the same pair of views.
Neither the shake nor the blur modifies steering or collision. Compare two runs of the same inputs through
the bend at 1×. Both cameras move, but only the boosting player's camera requests blur in the first run.
At peak boost, compare each camera with its own effects-off view at the same route position. In the boosting
player's view, passing landmarks must show visible motion blur along their direction of travel across the
screen. In the other moving view, landmarks and course edges must stay as sharp as in its control. Judge
the boost as a whole by the sense of speed and the readability of the next turn in
[WipEout Omega Collection](https://www.playstation.com/en-pl/games/wipeout-omega-collection/).

## Qualification (WP6)

Use a small public-SDK consumer built outside the checkout against a pinned revision, with one authored course,
differing line choices, a thin hazard and identifiable scenery at successive streaming boundaries. Run the same
route at normal and maximum authored boost, with the players together, separated and reunited at sunset. Record
the speed, display rate, extents and actual recipe with each result.

WP6 is the **split-screen display-refresh sitting**. For the rate and 1× smoothness judgement the builder
requests the sitting from the lead, who holds competing builders until WP6 is Ready for Review. Use the
[forest sitting's presentation method](../SHOWCASE/DESIGN.md#the-forest-valley-after-the-v1-exit-wp15-to-wp17)
on fresh capture-off runs of the racer. Match each active display refresh to a distinct submitted game frame
using the qualified OS-reported presented time of the game's drawable on Mac and the attributable compositor
presentation feedback for the game's canvas in hardware Chrome. Name the clock and its limits, report missed
or repeated refreshes and leave a target's rate unqualified if that join is unavailable. Use separate T2
fixed and realtime takes for content and observer cost. In this sitting the owner judges full-screen
smoothness with both Xbox controllers connected. The external game's playtests judge feel, challenge and
reward choices. A finding goes back to the owner of the failing capability. An engine fixture alone cannot
certify the finished game.

The [module list](../ARCHITECTURE.md#track-9-the-engine-for-the-racer) records the forest delivery gate. Qualify the racer's dry course first and reuse the released visual capabilities where its tracks need them.
