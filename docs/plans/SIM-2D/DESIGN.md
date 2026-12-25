# 2D simulation: numbers that agree everywhere, and the crowds and bodies built on them

A Thrum game steps the same world on a Mac, in Chrome and on an iPhone and gets the same bits. Online play, replays and
rewinds all rest on that. This module owns the arithmetic that makes it true, the crowd index and queries that 2D rules
use, and the 2D rigid bodies that fall, bounce, stack and sleep.

General terms are in [the glossary](../GLOSSARY.md). [Portable rules](../../SIM2D-RULES.md) says how to register a rule
package and prove it on every target. The book's chapter for game makers is [rigid bodies in 2D](../../sdk/bodies.md).
Code paths below are inside `crates/`.

## The shape

| Part | Where | What it is |
|---|---|---|
| The rules profile | `thrum-core/src/profile.rs`, `profile/` | `Number`, `Vector`, turns, state encoding, digests, keyed random draws |
| The world digest | `thrum-core/src/sim/registered_world.rs` | One 64-bit answer for "are these two worlds the same?" |
| Crowd queries | `thrum-sim2d/src/lib.rs`, `shape.rs`, `sweep.rs` | `CircleIndex` over moving circles, and swept hits |
| Fixed collision | `thrum-sim2d/src/fixed.rs`, `fixed/` | A tree over a level's boxes, segments and tile runs |
| Rigid bodies | `thrum-sim2d/src/bodies.rs`, `bodies/` | `Body`, `Contacts` and `BodyStep` |
| The public calls | `thrum/src/space/`, `level.rs`, `physics.rs` | `Space2d`, `Level2d`, `Body2d`, `physics::step` |

`thrum-sim2d` depends only on `thrum-core`. It has no clock, threads, files or renderer.

### A tick with crowds

A rule gathers circles in slot order and calls `CircleIndex::build`, which keeps the old index if any input is bad. It
then asks for overlaps, the nearest few or a swept hit, and gets the answers in a fixed order. The index is thrown away
and rebuilt each tick. After a rewind it is built again from the restored world, so nothing about it is saved.

An SDK game's `Space2d` keeps its grids instead, one for each layer (`thrum/src/space/standing.rs`, `MovingCircles`). It is
told which slots' collider or transform was written and puts only those right, so a still crowd costs nothing. There are two:
where things stand now, and where they stood when the tick began. Its answers are sorted by distance or by entity, so the
order in which circles wait in a grid is never seen. A sweep widens its search by the furthest that anything of the layer has
moved in the tick. What one question costs, in nanoseconds, in a crowd that stands 1.25 units apart with a cell of 2 (M3 Max,
load 41 from other work, 24 December 2026; `crowd-sdk-run`'s `capacity-costs queries`):

| | 1,000 colliders | 10,000 |
|---|---|---|
| `within` 2 units | 170 | 160 |
| `nearest`, within 4 units | 330 | 300 |
| `nearest`, anywhere | 540 | 460 |
| The same three at the tick's start | 230, 430, 540 | 220, 370, 460 |
| A ray of 5 units, now or at the start | 190 | 200 |
| The sweep of a body's motion | 220 | 220 |

When each of these looked at every collider of the layer, a sweep took 90 µs among 1,000 and 1,000 µs among 10,000.

### A tick with bodies

`physics::step` is one rule that a scene names once. Rules before it push bodies, and rules after it read its contacts.

1. It gathers every `Body2d`. The level's solid pieces are static bodies, made once for each build of the level
   (`thrum/src/physics.rs`), and only those near a moving body take part in a step (`FixedBodies`).
2. `BodyStep::step_among` checks its input, orders bodies by identity and wakes what has been disturbed. A refusal moves
   nothing.
3. It finds pairs, builds contact points, and matches each to the impulse the same point carried last tick.
4. It solves four sub-steps of contacts, then bounce, and commits positions, turns and velocities.
5. It reports contacts begun, pressed and ended, in that order, and puts still groups to sleep.
6. The SDK writes poses back to `Transform2d`.

### Who owns each kind of state

| State | Owner |
|---|---|
| A body's pose, velocities, mass, material and sleep | `Body`, in the world as part of `Body2d` |
| Touching pairs, their points and last impulses | `Contacts`, a world resource |
| Gravity, sub-steps and the report threshold | the scene's `Physics2d` resource |
| Circle index, level tree, step scratch | derived, rebuilt or cached, never saved |

A body moved by the step is moved by nothing else. The two exceptions are deliberate: a rule that writes a kinematic
body's transform has it carried there across the tick, ending exactly where the rule put it, and a rule that writes a
dynamic body's transform teleports and wakes it.

## The rules profile

`Number` is a private `f32` that offers only operations IEEE 754 rounds exactly: add, subtract, multiply, divide, square
root, comparison, and whole-number rounding. Rust and WebAssembly both promise those bit for bit. The one thing they
leave open is the bits of a NaN, which no `Number` operation reads and which encodes as one fixed word.

- **`Number` has no sine, power or fused multiply-add.** The platform's sine gives different bits on the Mac and in
  Wasm. Bodies keep a turn as a unit pair or quaternion, turned by multiplication and put back to unit length with a
  square root. Where a rule has an angle, `rotate_vector` and `direction_turn` (`profile/turn.rs`) work it out from
  polynomials written in `Number`, and the SDK's `Angle` uses them.
- **`min`, `max` and `clamp` are comparisons**, because the platform's own may pick either signed zero.
- **Stick input enters through `Number::from_axis`**, which rounds to the 16-bit grid the network sends. A local player
  and a remote one feed the rules the same number.
- **A tick that would commit a number that is not finite is refused whole**, before anything is committed
  (`validate_written` in `registered_world.rs`). Each value is checked where it is written.
- **Positions keep millimetres below 16,384 units** at one unit to a metre.

**Fixed point lost.** Photon Quantum shows it works. It needs overflow rules on every multiply, a slow divide and a
conversion wherever the page reads a position, to buy an agreement that exactly rounded `f32` already gives.

### Random draws

`random_u64(seed, tick, entity, stream)` is a pure function: the first word of Philox4x64-10 with each input in its own
part of the counter or key. A draw depends on what it is for, never on how many draws came before, so replay and
parallel chunks cannot shift it. Each purpose in a rule needs its own `stream`.

An earlier version folded the inputs together to fit a smaller generator, and different inputs drew the same number. One
test corpus of 1,000 seeded cases was really one case. **Never fold the key.** The wide generator costs more in Wasm (66
ns a draw against 17, Chrome on the Mac, 13 December 2026) and was taken all the same. `philox2x32_10` serves only the
SDK's `Random`, which keeps its own counter (`thrum/src/rule/params.rs`).

### State encoding and the digest

`StateEncode` writes a value's fields in a fixed order and little-endian bytes. Raw floats, `usize` and pointers have no
implementation, so state that differs by machine does not compile. `StateDecode` reads back untrusted bytes, checks
them, and charges what it allocates.

The world digest folds the tick, each slot's identity, generation and structural tick, the free list in order, the
identity lookup, the row directory, every component column in schema order, and the game's resources. The allocator is
in it because two worlds that will hand out different slots next tick have already diverged. Epochs, memory pages and
Rust type identities are out, because they differ between equal worlds. `world_digest` can report a value for each
component, which names the column that diverged first. It is a 64-bit FNV-1a, meant to find mistakes, not tampering.

**Equality is for one build of one rule set.** A new engine version may change any answer. `SIMULATION_BUILD`, a
fingerprint of the crate's source, is part of the identity two players' games compare before a match starts
(`thrum/src/game/multiplayer/identity.rs`).

### The guard

`scripts/sim2d_profile.py` holds each registered rule package, tests included, to strict lints on three targets. [The
guide lists what is refused](../../SIM2D-RULES.md#what-is-refused-in-tests-too). `thrum-sim2d` and `thrum-sim3d` are
held to it too, with named exemptions for the build script that makes their fingerprint. It is not a sandbox.

## Decisions that bind

### Queries answer in the grid's order

`CircleIndex` is a hashed uniform grid. A query returns oversize circles by slot, then cells by row and column, then
slots within a cell. The game sees that order when it takes "the first" hit, so **the cell size is part of the rule
set**: all players need the same one, and it is never a quality setting. Sorting answers by slot would remove that trap,
and cost 25% to 37% more a tick in a crowd of thousands (planning probe, November 2026).

A circle whose radius exceeds the cell goes on the oversize list, which every query tests. Choose a cell at least as
large as the common body. A query wider than the crowd is large walks the occupied cells instead, in the same order.
Coordinates stay within ±16,777,216 units and cells are at least 1/16 (`QueryError`).

### The body solver is Box2D 3's, written in the profile

Contacts are soft springs solved over sub-steps, which stand up tall stacks without many iterations. The kernel is our
own code because the alternative, Rapier, keeps bodies and contacts in its own sets. Those would sit outside the world
digest and the undo journal, need copying for each rewind, use arithmetic the profile does not control, and bring a
second index and a second set of shapes.

- **Everything the next tick reads is world state.** Last tick's impulses are the solver's starting guess. If they were
  a cache, a rewound world would step differently from the one that never rewound.
- **Pairs are ordered by stable identity**, so slot reuse and spawn order cannot change a result.
- **Impulses are matched by feature**, the corner or edge that made the point. A feature's name must survive the moment
  when the two boxes swap which one is the reference, or a pile loses its impulses and shivers (`bodies/collide.rs`).
- **Speculative contacts stop fast bodies.** A pair that would meet within the tick gets a contact with its gap, so a
  fast body stops at a thin wall.
- **Bounce is applied once, after the sub-steps**, from the speed the pair will meet at. Applied inside them, height
  would depend on the sub-step count.
- **Sleep is on the body**, so it is digested and rewound. A group sleeps when all of it has been slow for half a
  second, and wakes whole.

### The SDK keeps no body state of its own

`Body2d` holds the engine's body, and `PhysicsContacts` its contacts. Level pieces are static bodies with identities
from 2¹²⁷ up, so an entity always comes first in its pair with the level. A one-way ledge is a shelf 0.1 units thick,
solid from below as well. A body's collider cannot have an offset, because the pose, mass and shape share one centre.

In a match, bodies are confirmed state and are not run ahead, because where one lands depends on all the others. A
control function that takes `Body2d` is refused until it says `.unpredicted()` (`thrum/src/rule/access.rs`). So a
character among bodies is either an upright dynamic body (`Body::upright`, which never turns) that answers a round trip
late, or a kinematic body moved by the character move, which is predicted, pushes, and is never pushed.

## Numbers that must hold

All are at the top of `thrum-sim2d/src/bodies/solver.rs`, and assume bodies near a unit across.

- Bodies may overlap by **0.005** units before they are pushed apart, at no more than **3** units a second.
- A contact opens within **0.02** units. Contacts are springs at 60 Hz, capped at a quarter of the sub-step rate, and
  twice that against a body that is not pushed, with a damping ratio of 20.
- A meeting slower than **1** unit a second does not bounce.
- A body slower than **0.05** units a second for **0.5** seconds is still.
- **4** sub-steps a tick by default, from 1 to 64. The count changes results, so only a scene sets it.
- Friction of a pair is the square root of the product, and bounce is the larger of the two.
- `CONTACT_TOLERANCE` for swept circles is relative, about one part in a million (`sweep.rs`).

## Tried and failed

- **`std::hash` as the world's digest.** It hashes `usize` at the machine's width and process type identities, so it
  could never compare a Mac with a browser.
- **Trusting a passing trace for `min` and `max`.** Platform versions never diverged in any run, though the standard
  lets them. The guard refuses such operations.
- **Testing on the iPhone simulator alone.** Its sine agrees with the Mac's. Only Wasm shows the difference, so the
  control that must fail runs in Chrome.

## Known limits

- **No joints, collision filters, sensors or compound shapes** for 2D bodies. One body has one shape.
- **Joins are not smoothed for bodies.** Each row of tiles is one long box, so a floor has no joins of its own. Two
  pieces laid side by side, or the rows of a tile wall, are separate boxes, and nothing stops a body catching between
  them. The character move does not have this problem: `level/tile_collision.rs` joins solid tiles into one outline.
- **Two small fast bodies can pass through each other** within a tick.
- **A level piece is a body every tick.** `level_bodies` rebuilds them all, and a piece whose half-diagonal is more than
  the 2-unit cell goes on the list every awake body tests. Large levels pay for this even where nothing moves.
- **One body outside the domain stops all of them.** The step refuses, and `physics.rs` returns without a message.
- **Moving a sleeping `Body` by its position in the crate needs `Body::wake`.** The SDK does this for a game.
- **A change of gravity wakes nothing.** `BodyStep::wake` does not look at it, so a pile that sleeps when a rule calls
  `Physics2d::set_gravity` stays where it is until something touches it. The 3D step does wake for it.

## Where it is proved

`scripts/sim2d_conformance.py` replays registered traces on the Mac, in Chrome and on the iPhone simulator and compares
every tick's digest, rewinding as it goes. `examples/crowd-2d` is the reference for queries, `examples/bodies-2d` for
the kernel and `examples/bodies-sdk` for the public calls. `crowd-2d` also has a control that uses the platform's sine
and must diverge.
