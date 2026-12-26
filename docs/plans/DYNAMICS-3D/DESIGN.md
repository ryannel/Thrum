# 3D rigid bodies: crates that fall, stack, rest and say how hard they hit, and cars on four wheels

`thrum-dynamics3d` moves things a game does not move itself. A crate falls, bounces, slides, rolls, stacks and comes to
rest, and the rules can read what it struck and how hard. Every device that steps the same bodies from the same inputs
gets the same bits.

It is a kernel inside the engine. A game reaches it through the SDK's `Body3d`, `Collider3d` and `physics3d::step`
([the bodies chapter](../../sdk/bodies.md); `crates/thrum/src/physics3d.rs`). General terms are in [the
glossary](../GLOSSARY.md). Shapes, contact points and level ground come from [SIM-3D](../SIM-3D/DESIGN.md), and the
arithmetic from [the rules profile](../SIM-2D/DESIGN.md#the-rules-profile). Paths below are inside
`crates/thrum-dynamics3d/src/`.

## The shape

- **`Body`** (`body.rs`) is one thing: a static, kinematic or dynamic kind, a shape, a pose, velocities, mass, friction,
  bounce and damping, and how long it has been still. Its shape is a sphere, a capsule along Y, a cuboid, a convex hull or a
  compound of parts. `Mass::from_shape` works out the mass, centre and inertia from a density. A body may be a sensor, which
  notices and never pushes, or upright, which nothing turns. `BodyState` is all of it but the shape, as plain data. The
  SDK keeps that in `Body3d` and the shape in `Collider3d`, and joins the two for a step.
- **`Contacts`** (`contacts.rs`) is what the last tick left behind: touching pairs with their points and impulses,
  sensor overlaps, and a copy of each sleeping, static and kinematic body.
- **`Joint`** (`joint.rs`) holds a body to another or to the world: a frame on each, which of the three ways to slide and
  three to turn are held, and what stops, drives and breaks the rest. It keeps its last pushes and what it carried.
- **`Car`** (`car.rs`) puts four wheels under a body. It keeps its settings, what its driver asks in this tick, and its
  wheels: how far each is let down, how fast it turns, what it stands on and its last pushes.
- **`BodyStep`** (`step.rs`) is reusable scratch with the calls `step`, for bodies alone, `step_with_level`, over a
  `FixedLevel`, and `step_joined`, with joints and cars. It holds nothing a later tick depends on. `presses` says where
  bodies pressed in the last step and how hard, for tools that draw it.
- **`ContactEvent`** says that a pair began, pressed or ended, with the point, normal, speed and impulse.

A rule applies forces, impulses or torques to bodies, calls the step once, and reads the events. A kinematic body pushes
only by its velocity. Writing its position is a jump, and what it lands in is eased out at the push-out speed below.

### A tick

1. **Check.** Duplicate identities, bad settings, a body that is not finite or out of the domain, and a full buffer are
   named errors (`StepError`). Nothing is changed until the whole step has succeeded.
2. **Order.** Bodies are taken in identity order, whatever order they came in.
3. **Wake.** Each resting body is compared with the copy in `Contacts`, and the level with what it was
   (`step/islands.rs`). If nothing moves and nothing changed, the step ends here.
4. **Find pairs.** Shapes go into SIM-3D's `ColliderIndex`, rebuilt only if a part moved. A sleeper that is about to be
   struck wakes with its group, and its own pairs are found in a second pass (`step/pairs.rs`).
5. **Touch.** For each pair, contact points are built, and each is judged against the surfaces around it
   (`step/touch.rs`, `step/seams.rs`).
6. **Ride.** What is round and stands on a kinematic body gets the speed that its floor gained (`step/floor.rs`).
7. **Solve.** Four sub-steps of springy contacts and friction, each followed by the wheels of cars (`step/cars.rs`) and
   the joints (`step/joints.rs`), then bounce (`step/solver.rs`).
8. **Report and rest.** Joints that carried too much break. Sensors, then events, then sleep. Then everything is
   committed at once.

### Who owns each kind of state

| State | Owner |
|---|---|
| Pose, velocity, mass, material, sleep | `Body`, in the game's world |
| A joint's frames, settings, last pushes and readings | `Joint`, in the game's world |
| A car's settings, wheels and readings | `Car`, in the game's world |
| Last impulses, sensor overlaps, the copies of resting bodies and joints | `Contacts`, in the game's world |
| The level's ground, its pieces' identities and what each is made of | the game, passed in as `LevelInput` |
| A walking character's place | the rule that calls the kinematic move, never this step |
| Index, contact points, islands | `BodyStep`, rebuilt each tick |

Whoever keeps the world must save `Contacts` and the joints with the bodies. Restoring bodies alone gives a different
next tick.

## Decisions that bind

### A ball rides a moving deck

Friction gives a ball two sevenths of the speed its deck gains and leaves the rest behind. A player takes the deck for the
ground, and every maker who met this wrote the carry by hand. So a deck takes a round body along as it takes a crate.
`rides` is the part of the deck's velocity that the body has. Each tick gives it what it lacks, at the place where it stands
and along the floor, as far as friction under its weight allows. The contact's friction and the body's damping then work against
that part. A body that comes onto a deck has the part of the deck's speed that its own velocity covers: a ball that jumps on
the deck has all of it, and one that drops from rest has none. `rolls_free` leaves a body to friction. Rejected: writing the
deck's velocity into the ball each tick, which takes a rolling ball's own speed, and more rolling friction, which stops it.

### Our own solver, in the profile

The solver is the soft step Box2D 3 publishes: contacts are stiff damped springs, solved over sub-steps with last tick's
impulses as the first guess. Three were tried on the same scenes (21 December 2026, a loaded Mac, microseconds a tick
for 1,000 free bodies, on the Mac and in Chrome):

| Kernel | Mac | Chrome | Why it lost |
|---|---|---|---|
| Ours | 732 | 637 | |
| Rapier | 274 | 545 | State lives in its own sets, so a rewind copies 4.4 MB a tick. Arithmetic is outside the profile. |
| Jolt | 191 | 300 | The same, and it needs a C++ toolchain for every target. It had no iPhone-simulator build. |

The others are faster at stepping. Ours rewinds, joins late and compares worlds with no copying and no second set of
shapes, and online play needs that every tick. A contact-heavy scene of 1,000 awake mixed bodies took 7.7 ms on the Mac
and 10.3 ms in Chrome (22 December 2026, loaded), so speed here is worth work.

### A seam is not an edge

A pair test sees one triangle at a time, so to it the join between two floor triangles is the rim of a plate. A crate
sliding over it is stopped, turned or thrown. `step/seams.rs` judges every contact with static or kinematic ground
against its neighbours:

- A triangle's edge pushes only in a direction that points into none of the surfaces that meet there.
- A box pushes only from a place where it stands clear of the surface the body is on. A kerb and a wall do. The next
  tile of a floor does not.
- A contact that fails is replaced by the face's own contact, or dropped if the body is not over that face.

Boxes laid by hand may miss each other by up to 4 mm and still carry a crate as one floor. Static bodies, kinematic
bodies and level pieces are judged together, because a player sees one floor.

### A contact point keeps its impulse by name, then by place

Two equal faces swap the names of their corners from one tick to the next. Matching impulses by corner name alone lost
them, and a stack never came to rest. A point with no namesake now takes the nearest unclaimed one, within 0.02 m
(`Constraint::carry`, `step/solver.rs`). A rounded shape's contact is held to its
core, not to the skin that turns past, so a rolling ball keeps its speed.

### Rest is judged by distance

A crate on rough ground rocks by a hair for ever. A speed limit would never let it sleep. A body is still when the
furthest point of it hardly gets anywhere over half a second. A group joined by contacts sleeps when all of it is still,
and then costs almost nothing. Ground, kinematic bodies and sensors do not join groups, so two stacks on one floor sleep
apart. A moving kinematic body keeps awake what it touches.

**A sleeper is woken by a difference, not by a message.** The step compares each resting body and support with its copy
in `Contacts`. A rule can move, swap or remove anything without calling `wake`, and what rested on it falls. It costs
169 bytes of saved state for a resting box. A mark on the body itself was tried and failed: a different body put under
the same identity carried the mark, and what stood on it hung in the air.

### Give level pieces identities

`LevelInput::piece_ids` names each piece. With names, a piece that goes, arrives or changes wakes only what it touches.
Without them the step sees only how many pieces there are. It then wakes everything when that number changes, and misses
a swap entirely. A piece that changes shape or place must take a new identity.

### Events are per partner

A crate touches a floor at many triangles, and a rule wants one landing. Contacts are grouped by the partner, which is
another body or one level piece, and the strongest contact in the group gives the event its place and normal.
`report_threshold` is the impulse above which a tick also reports `Pressed`; the default is so high that none does. An
end, and any sensor event, carries no place. (A 2D end keeps its last one.)

### A fast body pays for itself

Contacts are looked for as far as a body can travel this tick, so it stops at a thin wall. The body that travels further
finds the pair. When every search was widened for the fastest body, one bullet slowed the whole scene. The level is
looked for along the body's way alone, widened by its spin: on every side, 16 cars at 80 m/s half a metre over rolling
ground took 1.4 ms a tick, and along their way 0.007 (24 December 2026, a loaded Mac). A body that a blow in the middle
of the tick sends elsewhere is stopped after the solve, as below.

Such a contact is a plane through the nearest corner, and a ball thrown past a crate struck a plane that was not there.
So a pair whose gap the tick would close is swept along both bodies' ways (`step/fast.rs`). It gets the contact of the
place where the two meet, or none if they pass.

The sweep knows nothing of spin, nor of a blow that comes in the middle of the tick. So after the solve the step looks
at the way each body really went. A body that went further than its speed and forces foretold has its pairs looked for
again. Then a body whose middle, or the middle of one of its parts, would go through something is put back at the
surface. Between two bodies the lighter gives way, and against a wall that moved it is carried along in front of the
wall. So no wall is too thin for a body's middle, though a corner of a fast spinning body can be through one for a
tick. A sensor is tested only where the tick ends.

### What is joined is solved together

One joint after another, thirty links of a kilogram come apart under a hundred, with 4 sub-steps or with 16. So every
sub-step writes the rows that each joint holds where the bodies are then, makes one matrix for each group of joined
bodies, in blocks of at most 6 × 6, and factors it, the joint with the fewest ties first (`step/joints/matrix.rs`). It
is solved after the contacts, in both passes; before them, ten crates on a hinged platform never sleep. Eight such
chains with a tonne on each take 0.81 ms a tick, 1.04 at worst, and 1.13 and 1.44 in Chrome (M3 Max, 24 December 2026,
load 16 to 19), and no link opens by a fifth of a millimetre. A world with no joints pays about a fortieth more for its
contacts. All the joints on one hub are tied to each other, so they cost with the cube of their number: 10 crates
welded to a hull take 0.1 ms a tick, 50 take 5, 100 take 35 and 200 take 600 (load 45 to 60). A hundred of them on ten
ribs of the hull take 1.3. What makes it hold, each found by leaving it out:

- **What is held twice is solved once.** Two hinges on a door hold some ways twice, and that matrix has no inverse. A
  pivot below 2^-17 of its row's own diagonal marks the row as spare, and it is left out. Once a tick the kept pushes are
  moved toward the least that do the same, or the two hinges soon push against each other with millions of newtons. How
  far they move is worked out for each group. Worked out for the whole world, a gate that turned elsewhere sent a door to
  sleep before its hinges were even.
- **A light link under a great pull is braced.** It swings faster than a sub-step can follow. So each joined body resists
  turning by `2 × h × arm × push` more, for the joints and contacts that push it, `h` being a sub-step. A slack chain
  that snaps taut pulls a thousand times harder within one sub-step, so the brace is checked after each solve and the
  sub-step solved again if it would double. A body braced in the middle of its turn keeps its spin's momentum and slows
  down. Before that, fifty tonnes that landed on their own chain threw it apart at thousands of kilometres a second.
- **Nothing gives what it does not have.** A stop that presses, a motor and a spring are held with the rest. A stop that
  would have to pull lets go, a motor asked for more than it has gives all of it, and the sub-step is solved again.
- **A tether is let out evenly** through the tick. Let out at the start of each, what hangs on a winch dropped and
  caught sixty times a second, with a jerk of five times its weight. The tick ends on the length exactly: a hair from it,
  the winch never seemed done and its crane never slept.
- **A pin rubs** by a share of the pull that it carries, and a tether against swinging too. Without that a chain hums
  for ever, and a crane's hook still swings after two minutes. What it rubs with starts warm like the other pushes: a leak
  of a tenth each sub-step let a chain creep, and a heavy load part it.
- **A joint joins islands**, and its bodies do not meet unless it says so. A joint is compared with its copy as a body
  is, so a new target, a stop or a missing joint wakes what it holds. What a motor still turns stays awake. While its
  pin still slides, or its spring is over a quarter of a degree from rest, a body sleeps only at a tenth of the usual
  speed. At the usual one a hook stops in the air where its swing turns, and a sprung door before it is shut.

### A wheel is a disc

A wheel is no body. The triangles near it are gathered once a tick, along the car's way. Each sub-step finds how far the
disc drops until it stands: each polygon is clipped to the tread, and on each edge of slope `m` the circle stands over
`x = m·r / √(1 + m²)`, held to the edge (`step/cars/wheel.rs`). A car of 1.2 tonnes, tried four ways:

| | A 12 cm kerb at 14 m/s | At 40 m/s | A sharp 10° ramp at 83 m/s |
|---|---|---|---|
| A ray | 0.7 g: it misses most of the kerb | 0.4 g | 33 g |
| A ball swept down | 2.6 g; drifts 0.85 m along a pavement | 7.7 g | 39 g, and the body hits the road |
| A body of its own | 7.5 g and 10 m/s lost | 76 g and a somersault | |
| **A disc in each sub-step** | 2.6 g; drifts 0.06 m | 1.9 g, nose up 0.7° | 33 g |

On a ramp only a curve helps: at 83 m/s a radius of 100 m gives 12 g and 400 m 3.4. A car costs 12 µs a tick, with rays
54 and with balls 180.

- **Suspension** is a soft row at 2 swings a second and a ratio of 0.6 that rests half way down. It pushes at most 8 times
  the wheel's resting load, so a kerb at 300 km/h is 1.3 g and not 19. At 1.6 swings a second a car lands on the end of
  its travel.
- **The tyre** is a row ahead and one sideways in one ellipse, each as soft as `speed × peak slip / limit`, with the peak at
  0.12 ahead and 0.14 sideways. Past the peak by `o`, grip is `keeps + (1 − keeps) / (1 + o²)`. The back grips 1.1 times
  the front. Pressed past 2.5 times its resting load a tyre holds no better. A landing presses it ten times as hard, and
  one with the wheel over turned the car by 139° a second, then swung it from side to side.
- **The push acts over the road,** 0.22 m or higher, and that is what a car leans by: three degrees out of the hardest
  bend, and a tall van on racing tyres no more. It acts so high that what would roll the car over is 1.3 times what its
  tyres have. At 0.35 m a car stood flat in a bend and nobody could see its weight go over.
- **The brake is in the tyre's row.** Try the wheel as held. If that takes more than the brake has, let it turn with the
  brake at its most. With nothing pressed the car slows by 1 m/s², and below 1 m/s the brakes hold: on 25° it stands
  still and sleeps within a second.
- **Steering** turns the wheels up to 35° under 4 m/s. Over 12 it asks for `stick × 0.14` beyond the way the front axle
  is going, which is what countersteers. Turning is damped by 0.75 a second, and 1 g presses the body down at top speed.
- **`steady`** does four things. Neither engine nor brake turns a wheel further from rolling than the slide at which its
  tyre grips best, or 0.7 of its slide to the side. Gas and brake get what the bend leaves of the grip, at least 0.45 and
  0.35 of it. A slide past 30°, or 10° at 80 m/s, is turned back unless the handbrake is held. And from 20 to 60 m/s,
  turning against the path's own turn is damped, or a car weaves over waves. In the air it points the nose along the
  flight. At every setting that [the chapter](../../sdk/cars.md) names, 0.8 s of handbrake slides the car 92° at worst and it
  comes back.
- **What the bend leaves is not enough to hold a wheel.** A wheel that spins pushes less to the side, so more seemed left
  for the engine, and it spun faster: after a slide the back wheels ran at fifteen times the road for as long as the gas
  was down, and the car swung from side to side down the straight. Hence the limit on the wheel itself, in each sub-step.
- **The engine** gives `a × (1 − (v / top)²)`, `a` found from the two settings in 32 steps. Gears shape `revs` alone.

### Somebody who falls is twelve limbs on eleven joints

`limbs.rs` makes bodies and joints of a person's limbs for one step and reads them back after it. The cook finds the
limbs from the model's own skeleton and skin ([how](../next/people.md)): hips, belly, chest and head, upper arms and
forearms, thighs and shins. A capsule each is enough. `thrum::Ragdoll` keeps what a limb is from tick to tick, 100 bytes of
it, and to everything outside the step whoever they are of is one entity: the number of the limb is in bits 96 to 103 of a
body's identity, and limbs of one person never touch each other.

- **Limbs are balls and hinges with stops, solved with everything they touch as one group,** so a heap holds together. A
  knee and an elbow are hinges. The rest are balls that lean and twist as far as each does on a person.
- **Muscles curl it up for half a second** and let go over 0.4 s: a spring on every joint towards a crouch, one side before
  the other. Without them a body drops like a cloth, and with stiff ones like a plank. The torque is solved for the end of
  the tick, so no strength makes it shake.
- **Sliding rubs less than lying.** At a friction of 0.7 somebody pushed at the top of a stair stuck to it, and at 0.25 one
  who hung over a crate crept off it for five seconds. So a limb has 0.25 while it slides and, once the muscles are done
  and it goes slower than 0.3 m/s, 1.2.
- **A joint resists a little for each newton it carries,** so a heap lies still. The same fall from any of the directions
  tried ends in 2 to 5 seconds.
- **Getting up is no physics.** `thrum-animation` poses it, and the step only asks the level which way there is room.
  A `Body3d` of its owner's own is out of the step until then and goes along with the entity. One that stayed where the
  fall began would sweep all the way back in one tick, and threw a crate off at 309 m/s.

### Spin is kept simple

The term that makes a spinning book tumble is left out, as large game engines do by default. Adding it to a step this
long makes fast, uneven bodies gain energy.

## Numbers that must hold

- Units are metres, kilograms and seconds, tuned for things from a hand to a car.
- `Settings::default` gives a 1/60 s tick, 4 sub-steps (1 to 64) and gravity of −9.81. The sub-step count changes
  results.
- Overlap allowed: **0.005 m**. Contacts open within **0.02 m**. Push-out is at most **3 m/s**. Below **1 m/s** nothing
  bounces. Friction defaults to 0.6.
- Contact stiffness between two dynamic bodies is **0.18** of the sub-step rate, and twice that against anything that is
  not pushed, with a damping ratio of 20 (`step/solver.rs`). At a quarter, ten stacked crates sway ever harder. Below a
  sixth, a tall stack leans.
- Sleep comes after **0.5 s** in which no point got further than **0.025 m**: `sleep_speed`, 0.05 m/s, times
  `sleep_delay`.
- A body's quaternion is made unit length again each step with a square root. No sine or cosine is called.
- A joint closes what has opened at 60 swings a second and a damping ratio of 2, at most 10 m/s.
- What hangs on a chain may weigh up to **a hundred thousand times** a link. Past that the ratio does not fit in the
  number. The chain opens by metres and no joint says that it broke, or it throws its load out of the world, which the
  step refuses.
- `max_bodies`, `max_contact_pairs` and `max_events` are unlimited by default. Passing one refuses the step.

## Tried and failed

- **Clamping a bad normal** to the surface instead of replacing the contact. Boxes still caught, and rounded shapes kept
  a contact point at the neighbour's edge.
- **Dropping any box contact with something taller beside it.** A wall beside a floor is taller too, and a crate in a
  shaft fell through its floor. Hence the rule about standing clear.
- **Skipping neighbours close to a corner** when judging a lean. Crates that passed within millimetres of a grid corner
  were pushed sideways on a flat floor.

## Known limits

- **No ropes or hover craft yet** ([the design](../next/joints.md)).
- **A limb pushes and a hand does not hold.** Nobody who falls catches a rail or puts a hand out.
- **No body can be locked about one axis alone.** It is upright, which nothing turns, or it turns freely.
- **Characters and bodies do not know each other.** A kinematic move does not push a crate, and a crate is not a floor
  that carries a character, unless a rule does the work. A character that is a body itself pushes and stands on others.
- **One body out of the domain stops them all.** The step refuses while any part of any body is beyond ±32,768 m. A body
  that falls off the level gets there in about 80 seconds. Remove what has fallen before then.
- **A fast fan can miss.** What turns more than a quarter of a radian in a tick is swept as if it did not turn, because
  from it a straight way looks bent. Its blade can pass over something small.
- **A body pressed between two walls has nowhere to go.** It stays in front of the one that stands, and the one that
  moves passes over it.
- **A second touch on the same partner is not a new event.** A ball that rolls along a mesh floor into a wall of the
  same mesh gives no `Begin` for the wall. Make the wall its own piece, or use the threshold. Rolling from one piece to
  the next does give an end and a beginning, so do not play a landing sound on every `Begin`.
- **Sensors see bodies, not the level**, and two static bodies never notice each other.

## Where it is proved

The tests in `tests/` cover each behaviour above by name; `contacts/seams.rs` and `stack_and_sleep.rs` are the ones to
read before changing a constant. `scripts/dynamics3d_conformance.py` compares retained digests on the Mac, in Chrome and
on the iPhone simulator, one `--case` at a time: `wp3`, `wp4`, `wp5` and the worlds of
`examples/dynamics3d-run/src/scenes.rs`. A new field in `Body` or `Contacts` moves the digests of all of them, and of the
SDK's yard (`scripts/sim2d_conformance.py --package bodies3d-sdk`), so run and retain them all.
