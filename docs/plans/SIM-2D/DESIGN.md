# SIM-2D: a crowd of thousands that steps the same on every device

13 November 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) · [module list](../ARCHITECTURE.md) ·
[the brief](../VISION.md). C01, C02, C03 and C13 in [CONTRACTS](../../design/CONTRACTS.md),
[the G2 decision](../../design/decisions/G2-GENERIC-SIMULATION.md) and
[the input wire](../../design/decisions/A5-INPUT-WIRE.md) govern.

## The request

The owner's words weren't passed on with this task; this design answers the lead's task, "Plan module SIM-2D. It
needs: SHOWCASE", which is row 16 of the module list. What the owner asked for is on
[the page they set on 10 November 2026](../../design/NEXT-GOAL-SWARM-GAME.md), which [the brief](../VISION.md) carries
as decision 7:

> - **A swarm survivor.** One or more players hold out against ever-growing crowds of enemies, with automatic
>   attacks and upgrades between waves. It's an original game: its own name, characters, art and rules.
> - **2D support in the engine.** The engine supports 2D games as well as 3D, and this game proves it.
> - **Multiplayer.** Several players play together over the network.

That page also sets a default, which is an agent's and not the owner's: "Thousands of enemies and projectiles on
screen at once". The module list turned the page into six modules and settled that
[the crowd is shared by causes, not by state](../ARCHITECTURE.md#mechanisms-settled-here): every peer steps the same
rules from the same inputs, and no enemy's position travels. That only works if the rules give the same bytes on
every device. This module is what makes them do so, and what lets a game find neighbours and hits among thousands
of bodies each tick. The module list's brief for this module, which [its entry](../ARCHITECTURE.md#sim-2d) now replaces
with a pointer here, left two choices to this planner: fixed point or restricted floats, and whether the queries
sit in `thrum-core` or beside it.

This design reconciles the code on main; it is not a blind study. Read for it: `thrum-core`'s `sim` module (the
runtime, the registered world, history, input), `examples/v1-game/src/simulation.rs` and its types, the contracts
above, the networking design and [a planning probe](../../../.orchestrate/evidence/SIM-2D/planning-probe.md) run for it.

## Purpose and scope

A game writes its rules once and every device that steps them from the same inputs holds the same world, tick
for tick. The game can ask "who is near this point" among 10,000 bodies and get the same answer, in the same
order, everywhere.

**Consumers.** The SDK uses the rules profile and the queries. `SESSION` compares peers by the
digest and pins the profile's revision in a match. `RENDER-2D` and `SESSION` reuse the reference crowd as their
diagnostic scene.

**What exists.** One atomic tick in canonical slot order, sparse undo, corrected replay and serial-against-parallel
equality on the Mac (G2S). The V1 game's rules use `f64` and the platform's maths freely, and its state hash goes
through `std::hash`, which hashes `usize` at the machine's width and type identities that differ per process, so it
cannot be compared between a Mac and a browser. There are no spatial queries.

**Commissioned.** The six mechanisms below, proved by a reference crowd on `mac-metal`, `chrome-webgpu` and
`ios-sim`. And, by the owner's decision of 20 December 2026,
[rigid bodies in 2D](#rigid-bodies-in-2d-wp10-to-wp13), which fall, collide, stack, spin and rest.

**Not built.** Joints and a rigid body of several shapes, which are
[not planned now](#rigid-bodies-in-2d-wp10-to-wp13), with [the rest a game is told of](#through-the-sdk-wp13);
rigid bodies in 3D, which the owner brought into scope on 20 December 2026 as
[`DYNAMICS-3D`'s](../DYNAMICS-3D/DESIGN.md) and which stay outside this module; shapes other than circles as a
crowd's bodies in the index;
navigation or path-finding; trigonometry in the profile; a baseline or join image (that is `SESSION`'s); any
change to the V1 game's rules, which stay outside the profile; drawing.

## What a consumer must be able to do

| Need | Range it must hold over | Plausible wrong substitute, and what rejects it |
|---|---|---|
| **N1 Step the same state on every target** | 0 to 10,000 bodies; 36,000 ticks (ten minutes of play) at 10,000; spawn and despawn churn with slots reused; rewinds of up to 8 ticks with a corrected input; debug and release builds | Equality between the Mac and the simulator only, which share a processor and a maths library. Rejected by the Wasm row and by [a control](#6-the-check-that-enforces-the-profile) that must diverge there |
| **N2 Compare two worlds by one value** | Every committed tick; worlds built in different processes; a world that rewound against one that did not | A hash of positions alone. Rejected by changing each covered value in turn and requiring the digest to change |
| **N3 Be told when a rule breaks the profile** | The named classes in [mechanism 6](#6-the-check-that-enforces-the-profile) | A lint that passes because it was never switched on for the package. Rejected by one fixture per class that must fail |
| **N4 Find overlaps, neighbours and the nearest body** | Radii from 0 to the edge of [the query domain](#5-the-index-and-its-queries), 2²⁴ units; a query from one point to wider than the whole crowd; from an empty index to 10,000 bodies packed three deep; anywhere inside the domain; from serial and parallel rules | An index that returns the right set in an order that depends on its internals. Rejected by comparing the whole visit sequence with a brute-force search |
| **N5 Draw random numbers that need no saved state** | Any tick, entity and stream, in any order, on any thread, before or after a rewind | A generator with a stored cursor, which a rewind or a different thread order moves. Rejected by the rewinding trace |
| **N6 Know what a tick costs** | 2,000, 5,000 and 10,000 bodies, on the Mac and in Chrome | A figure for bodies spread thinly. The record names the neighbours visited per tick beside each time. The figures are baselines: none decides whether a work package passes |

## Mechanisms

### 1. The profile number: `f32` held to exactly rounded operations

**Decision.** A rule computes with one engine-owned number type, here called the profile number. It is an `f32`
inside, and its only operations are the ones IEEE 754 defines as exactly rounded or exact: add, subtract, multiply,
divide, square root, negate, absolute value, comparison, floor, ceiling, truncate, round, conversion from and to
integers, and minimum, maximum and clamp written as comparisons. A 2-vector of profile numbers comes with it. It
offers no sine, power, fused multiply-add, sign-bit read, raw bits or total ordering, because those are either
left to the platform's maths library or can observe a NaN's sign.

**Why this gives equal bytes.** Rust documents these operations as following IEEE 754-2008 with one exception: the
sign and payload of a NaN are not fixed ([`f32`](https://doc.rust-lang.org/std/primitive.f32.html),
[RFC 3514](https://rust-lang.github.io/rfcs/3514-float-semantics.html)). `sqrt` is "guaranteed to be the rounded
infinite-precision result". WebAssembly allows only "limited, local, nondeterminism", and for these operators
the one case it lists is again the bits of a NaN
([nondeterminism](https://github.com/WebAssembly/design/blob/master/Nondeterminism.md)). Rust does not turn
`a*b + c` into a fused operation, because that would break the IEEE guarantee, and these types have no fast-math
mode. So the only values that can differ are NaNs, and:

- no operation of the profile number can read a NaN's sign or payload. A comparison with a NaN is false on every
  platform, and conversion of a NaN to an integer is zero;
- **a tick whose candidate would store a non-finite profile number is refused before commit**, with an error that
  names the component and slot, and state is unchanged. Whether a result is infinite or NaN is fixed by IEEE 754,
  so every peer refuses the same tick. It is a fault of the rule set, not a recoverable event.

Two groups of functions that look harmless are outside the type for a documented reason. `f32::max`, `min` and `clamp` may
return either zero "non-deterministically" when the inputs are `+0.0` and `-0.0`. `sin`, `powf` and `powi` have
precision that "varies by platform". The profile's own minimum and maximum are a comparison and a choice, so they
are exact.

**Evidence.** Box2D 3.1 holds cross-platform determinism on x64 and ARM across three compilers with floats, by
avoiding fast-math, disabling fused multiply-add and writing its own trigonometry, at "no noticeable performance
impact" ([Catto, 2024](https://box2d.org/posts/2024/08/determinism/)). Rapier's `enhanced-determinism` gives
the same results on platforms that "strictly comply to the IEEE 754-2008 floating-points standard", which
covers "most modern mainstream processors as well as WASM targets"
([guide](https://rapier.rs/docs/user_guides/rust/determinism/)). [The planning probe](../../../.orchestrate/evidence/SIM-2D/planning-probe.md)
ran a crowd of 2,000, 5,000 and 10,000 in exactly these operations for 3,600 ticks with churn: the digests were
equal on the Mac (debug and release), the iPhone simulator and Wasm in Node and Chrome 157. The same crowd with
the platform's `sin` or `powf` in one rule diverged between the Mac and Wasm.

**Alternative: fixed point.** Photon Quantum computes in Q48.16 integers
([manual](https://doc.photonengine.com/quantum/v3/manual/quantum-ecs/fixed-point)), which is exact on any
processor whatever the compiler does. It was built for C# runtimes, where float behaviour is not the language's
promise. Here it would add overflow rules for every multiply, a slower divide and square root, and a conversion at
every page read, to buy a guarantee the language and both platforms already give. Not chosen.

**Range.** A profile number keeps a resolution of 2⁻¹⁰ units or finer for magnitudes below 16,384 (an `f32` has 24
significant bits). With one unit as one metre (C01), that is a millimetre across a 32 km square. Positions beyond
it still step identically on every device; they only lose resolution. An endless map needs an origin that moves, which is not built.

**What would change the decision.** If WP1's three-target run finds a difference that cannot be removed inside
these operations, the builder stops ([handoff](#proof-and-builder-handoff)). The profile number's inside is private
to `thrum-core`, so it can become fixed point without a rule package changing; page readers would gain a
conversion. If that fails too, [the module list's fallback](../ARCHITECTURE.md#mechanisms-settled-here) applies.

### 2. Everything else a rule may depend on

A rule's result may depend only on the committed state X[n], the admitted input frames for the tick, and the
rule set's constants. So the profile also fixes:

- **Order.** Rules that are order-sensitive run in canonical slot order, as the engine already does. A rule that
  sums profile numbers over neighbours does so in [the query's stated order](#5-the-index-and-its-queries).
  A sort's key is total, with the slot as its last term.
- **Width.** State holds fixed-width integers, booleans, profile numbers and arrays and structs of them. It holds
  no `usize`, pointer, raw `f32` or `f64`: [the state encoding](#4-the-world-digest) has no form for them, so such
  a component does not compile into a rule set.
- **No outside facts.** No clock, thread identity, environment, address or hash-map iteration order.
- **Input.** A rule reads an input frame's axes only through [the input conversion](#the-input-conversion), so
  a frame made on this device and its copy relayed from the host give the same profile numbers.

#### The input conversion

**Why it is needed.** An `InputFrame` holds raw `f32` axes. [The input wire](../../design/decisions/A5-INPUT-WIRE.md)
carries each axis as a signed 16-bit integer, so the copy another peer decodes is a different number: 0.5 arrives
as 0.5000152587890625, 0.1 as 0.10000915825366974, and negative zero as zero. A rule that computed with the raw
axis would pass every cross-target run of one trace and still disagree with a peer that received the frame.

**Decision.** `thrum-core` has one conversion from a frame's axis to a profile number, and its result is the value
the wire's receiver decodes: the axis is quantized by A5's rule (exact conversion to `f64`, multiply by 32767,
round to the nearest integer with ties away from zero) and the integer is divided by 32767 as an `f32`. Mechanism
1's list has no conversion from a raw `f32`, so this is the only way an axis becomes a number a rule can compute
with or store, and held controls are stored converted. One gap is left to the conformance run: a rule could
compare a raw axis without converting it, which no lint sees and [the wire route](#6-the-check-that-enforces-the-profile)
does.

**Why both routes agree.** A decoded axis converts to itself. Checked while planning for all 65,535 wire integers:
each one, divided by 32767 as an `f32`, quantizes back to the same integer. So the conversion of a local axis and
the conversion of its decoded copy are the same bits, whichever of the two a peer holds.

**How it stays aligned with the wire.** A5's decision owns the rounding rule and `thrum-network`'s codec is its
implementation on the wire. A rule package may not depend on `thrum-network`; it sees only `thrum-core`, which
cannot depend on `thrum-network` either. So the engine's conversion is a second implementation of the same rule, and a test holds the two
together: for every value the wire can carry, the axes on either side of every rounding boundary, both ends and
negative zero, the conversion must give the bits that the codec's real encode and decode give a receiver, and a
slice of the Crowd trace must commit the same digests from local frames and from their codec round trips. The
test lives in the reference crowd's runner package, which may depend on both crates, and runs in `./dev check`,
so a change to either side fails at once. [The conformance run](#6-the-check-that-enforces-the-profile) repeats
the comparison of committed state on each target, for any rule package. No socket and no `SESSION` code is
involved. Whether the codec later calls the engine's conversion in place of its own arithmetic is `SESSION`'s
choice, since it owns `thrum-network`.

### 3. Random numbers keyed by seed, tick, stream and entity

One engine function maps (match seed, tick, a caller's stream tag, an entity's stable identity) to 64 bits with
integer operations only, and a second turns the top 24 bits into a profile number in [0, 1) exactly. It is a
published counter-based generator (the family of
[Salmon et al., 2011](https://users.cs.utah.edu/~hari/teaching/bigdata/random123sc11.pdf)), kept with its
published test vectors. Every bit of the four values reaches the generator in a place of its own, so two keys
that differ anywhere are two different inputs to it;
[the keyed draw](#the-keyed-draw-takes-every-bit-of-its-key-wp5-to-wp9) says which generator and how the key is
laid out. Nothing is stored, so nothing is rewound, saved or digested, and two threads asking in either order get
the same numbers.

### 4. The world digest

**What it is.** One 64-bit value for the committed endpoint, computed on request. Two worlds with equal digests
hold the same authority state, to within the chance of a 64-bit collision; the purpose is to catch an accident,
not an adversary.

**What it covers.** Everything G2S's corrected-replay equality covers, which is everything a later tick's result
can depend on: the tick; each slot's live flag, generation, stable identity and structural tick; the free-slot
list in its order; each registered component's presence, value and change tick; the identity index and the row
directory; and the game's own authority resources, including held controls.

**What it leaves out,** because it is local by contract: the world epoch, the timeline and revision counters that
a rewind moves, page and lease state, and process type identities (schema IDs stand in for them). Input frames
admitted for a tick not yet committed are not part of X[n] and are left out.

**Encoding.** Each component and resource type supplies its bytes through one trait: fixed-width little-endian
integers, one byte for a boolean, a profile number's bits, lengths as 64-bit, components in schema-ID order, slots
ascending. The mixing function is the engine's own, integer only, with test vectors.

**Diagnosis.** The same pass can report one partial digest per component, so two diverged worlds can be narrowed
to a tick and a component.

**For `SESSION`.** A baseline that restores less than the digest covers will never match it. The probe's digest
cost 0.18 ms at 10,000 bodies; WP1 records the engine's, and `SESSION` chooses how often to ask.

### 5. The index and its queries

**The index** is a uniform grid of circles, rebuilt from scratch when the game asks, normally once at the start
of a tick from X[n] (C03: "Pre-step queries name X[n]"). The game feeds it (slot, centre, radius) in ascending
slot order from whichever of its components hold them; the engine names no game component. A counting sort puts
bodies into cells, so a build is linear in the body count. The index keeps its storage between builds, so a
warmed build and a query are designed to allocate nothing; WP2 counts what they do allocate and records it. It needs no declared
arena: cells are found by hashing their coordinates. A game may keep several indexes, one for enemies and one for
pick-ups, in place of category masks.

This is the loose uniform grid of particle simulation: each body in the one cell that holds its centre, bodies
sorted by cell, and the whole structure "generated from scratch each time step", so its cost does not depend on
how the bodies moved ([Green, 2010](https://developer.download.nvidia.com/assets/cuda/files/particles.pdf), pages
5 and 6). A body whose radius is
larger than the cell goes on a short **oversize list** that every query also tests, so one boss does not widen
every query's search.

**It is derived state.** It is not in the undo journal or the digest. After a rewind the next tick rebuilds it as
any tick does.

**Queries,** all read-only and callable from parallel rules:

| Query | Returns | Order |
|---|---|---|
| Overlap with a circle, an axis-aligned box, or a capsule (a circle swept along a segment, for a fast projectile) | Every indexed circle that touches or intersects the shape | Oversize bodies by ascending slot; then cells by ascending row, then column; then ascending slot within a cell. A body's cell is the one holding its centre |
| Nearest `k` to a point, within a maximum distance | Up to `k` bodies | Ascending squared distance between centres; ties by ascending slot |

"Neighbours of a body" is the circle overlap around it, with the caller skipping its own slot.

**The order is part of the rule set.** It depends on the cell size and on nothing else: not the hash table's size,
the thread count or the history. The cell size is therefore a constant of the rule set, the same on every peer,
and never a quality setting. Handing results back in slot order would hide the cell size, and the probe measured
that at 25% to 37% more time per tick, so it was not chosen.

**The query domain.** A centre, a radius, a box's or capsule's coordinates and a nearest query's maximum distance
are each at most 2²⁴ units in magnitude (16,777,216, the last magnitude at which an `f32` still separates
neighbouring whole units), and the cell size is at least 2⁻⁴ units. Inside those limits a query's bounds reach at
most 2²⁵ units, so every squared distance is finite, far below the format's limit of about 3.4 × 10³⁸, and every
cell coordinate is below 2²⁹ in magnitude and fits 32 bits. A body or a query outside the domain, and a smaller
cell size, is refused with an error that names it. The refusal depends only on the value, so every
peer gets it, and a rule set treats it as a fault, as it does a non-finite value. The reference crowd stays within
16,384 units, where [mechanism 1](#1-the-profile-number-f32-held-to-exactly-rounded-operations) keeps millimetre
resolution.

**A query's work is bounded by the bodies indexed,** not by the area of its shape. A query that covers more cells
than the index holds bodies returns the same sequence without walking its empty cells. How is the builder's
choice; testing every body and sorting by the stated key is enough.

**The oracle.** A brute-force search over the same list with the same intersection predicates, sorted by the
stated key, must give the identical sequence. The predicates are shared on purpose: the oracle tests which
candidates the index finds and in what order, and the predicates have their own tests on hand-worked cases.

### 6. The check that enforces the profile

Two parts, because each misses what the other catches.

**Before a rule runs.** Rules live in a **rule package**: a package registered as one in
`.config/architecture.toml`, holding rules and nothing that draws. The repository guard, inside `./dev check`,
requires that it depends only on `thrum-core`, `thrum-sim2d`, other rule packages and an allow-list of outside
crates that starts empty; that it carries the profile's Clippy configuration, of which there is one source; and
that it suppresses none of it. That configuration refuses these classes, and the check is judged against this list
and not against "any violation":

1. arithmetic on a raw `f32` or `f64`, and any call to their methods;
2. `HashMap`, `HashSet` and the other containers whose iteration order is unspecified;
3. clocks, threads and the process environment;
4. a dependency outside the allow-list.

A fifth class, a `usize`, pointer or raw float in state, is refused by the compiler through mechanism 2. Clippy can
do the first three today: the probe's fixture was refused for `f32::sin`, `f32::max`, a raw multiply and
`HashMap`.

**When it runs.** The **conformance run** steps a rule package's recorded trace on a target and compares two
things with retained values: the fold of the timeline's digests, and a checkpoint digest every so many ticks. It
is one command with a target argument and takes any registered rule package. It catches what no lint can: a sort
with an incomplete key, a defect in the engine's own tick, a compiler or browser that breaks its promise.

**The fold describes the corrected timeline.** The run keeps one digest for each tick number: that of the tick as
last committed. When a rewind replays ticks, their new digests replace the superseded ones, which take no further
part. The fold runs over that list in tick order, and the checkpoints are entries of it. A run
that rewound and a straight run that had the corrected inputs from the start are therefore compared on the same
history. The run also counts the rewinds whose replayed digests differ from the ones they replaced, so a trace
whose corrections change nothing is visible.

**Two input routes.** The run steps a trace by the **local route**, with each frame admitted as the trace holds
it, and by the **wire route**, with each frame first encoded and decoded by `thrum-network`'s input-batch codec,
with no socket. Both must give the retained digests. The local route runs every size; the wire route runs each
trace's smallest. This is what catches a rule that reaches a raw axis: the lint refuses arithmetic on one but
cannot see one compared, and one trace on three targets cannot see it either.

**The profile's retained vectors** run in the same command on each target: every operation of the profile number
at the edges of the format, and the input conversion at the wire's rounding boundaries.

**The control.** A copy of the reference crowd with the platform's sine in one rule must produce digests in Chrome
that differ from the Mac's. If it ever stops diverging, the control is replaced, not removed.

### 7. The reference crowd

A rule package in `examples/`, never an engine crate. The programs that run it on each target are a separate
package, because a rule package holds rules and nothing else. Four scripted players move by input frames from
the trace. Enemies chase the nearest player and push apart from neighbours; players fire at the nearest enemy; a projectile
hits the first overlapping enemy in query order; enemies lose integer health, die and despawn; new ones spawn on
a ring to hold the count. It steps through `thrum_core::sim`'s registered runtime, with spawns and despawns as
structural edits and history recorded, and its trace schedules rewinds of up to 8 ticks, each replayed with one
corrected input frame that steers a player differently, so the replayed ticks differ from the ones they replace.
The trace's frames hold raw axes as a device makes them, most of them off the wire's 16-bit grid, among them 0.1,
0.5, −0.5 and negative zero.

It has two retained traces. **Crowd** (WP1): radii no larger than a cell, at 10,000 bodies for 36,000 ticks and at
2,000 and 5,000 for 3,600 ticks each. **Mixed** (WP2): the same sizes and lengths, with oversize bodies and
projectiles fast enough to cross an enemy in one tick. A debug build is far slower, so it runs the 2,000-body
traces only. Once retained, a trace's digests are an exact comparison owned by this module under
[rule 1 of exact baselines](../ARCHITECTURE.md#exact-baselines).

## The system as it runs

| State | Owner | Kind |
|---|---|---|
| The profile number, the random function, the state encoding, the digest, the refusal of non-finite values | `thrum-core` (this module) | Engine code; no stored state |
| The index and its queries | `thrum-sim2d`, a new crate that depends on `thrum-core` only (this module) | Derived, rebuilt each tick |
| The profile's Clippy configuration, the rule-package guard, the conformance command | `.config/`, `scripts/` (this module) | Tooling |
| The reference crowd (rule package `crowd-2d`), its traces and retained digests; its runners for the three targets and the input-route test in a package beside it, `crowd-2d-run`, which is not a rule package and also depends on `thrum-network` for the wire's codec | `examples/crowd-2d` (this module) | Game content |
| The tick, committed state, undo, pages, input admission | `thrum-core`, as G1 and G2S left it | Authority |

The queries sit beside `thrum-core`, not in it: they are scene queries (P3), not world state (W1), and a game
with no 2D crowd should not compile them.

**A tick, walked.** (1) The game admits the tick's input frames; a rule that reads their axes gets converted
profile numbers. (2) A rule registered early feeds X[n]'s circles
to the index. (3) Steering rules read X[n] and the index, in parallel chunks where the game asks, and stage new
velocities. (4) Hit rules query the index and stage integer damage and structural edits. (5) The engine validates
the candidate, refuses it whole if a stored profile number is non-finite, and otherwise applies it in stable
order, records undo and advances the tick once. (6) On request, the digest of X[n+1] is computed. A profile number
is laid out as an `f32`, so pages and sprite rows read positions without conversion.

**A rewind.** Undo restores X[n−k]; the timeline moves and the digest does not notice. Each replayed tick
rebuilds the index and draws the same random numbers, because both are functions of state and tick.

**A game's journey.** Register a rule package; write rules with profile numbers; record a trace; run the
conformance command on the three targets and keep the digests. Change a rule: the retained digests no longer
match on any target, and the game's owner refreshes them on purpose.

## Interfaces

Provided to other modules, as [the module list](../ARCHITECTURE.md#interfaces-track-3) names them:

| Interface | To | What it is |
|---|---|---|
| **Deterministic rules profile** | `GAME-SDK`, `SESSION` | Mechanisms 1 to 3 and 6: the profile number, the fixed dependencies, the random function, the rule-package check and the conformance command |
| **World digest** | `SESSION` | Mechanism 4, with its coverage list, which a baseline must restore in full |
| **2D queries** | `GAME-SDK` | Mechanism 5, with its order |
| **Reference crowd** | `RENDER-2D`, `SESSION` | Mechanism 7, as a diagnostic scene |

Results are promised equal across devices for one build of one rule set, which is what `SESSION`'s rule-set
identity pins. They are not promised across engine versions, so the digest's mixing function, the random function
and the query order may change between builds.

**For `SESSION`, on input.** A relayed frame needs no step of its own: a rule reads a local frame and a decoded
one through the same conversion and gets the same numbers. A predictor that stores `canonical_axes` values, as the
codec's documentation asks, stores exactly what the conversion returns.

**No contract changes.** C02 and C13 promise no bit identity across platforms; a rule package earns it for itself.
A5's input-wire decision and the codec are unchanged; this module adds no file to `thrum-network`. The rule-set
addition to C13 is `SESSION`'s proposal.

## Cost

No budget is set (brief, decision 3). The account, from [the probe](../../../.orchestrate/evidence/SIM-2D/planning-probe.md), which
is a single-threaded stand-in and not the engine:

| Work, per tick at 10,000 bodies | Probe |
|---|---|
| Index build | 0.05 ms |
| Rules, almost all of it the neighbour pass over about 144,000 accepted neighbours | 5.0 ms on the Mac, 5.6 ms as Wasm in Chrome |
| Digest | 0.18 ms |

The engine's own tick and page cost 61 µs at 10,000 simple movers (G2). So the neighbour pass is the cost, it grows
with how tightly the crowd packs, and Chrome pays it on the page's one thread. Two consequences are designed in:
queries are read-only so the Mac runs them in parallel chunks, and every cost row records neighbours visited
beside its time, so a slower row can be told from a denser crowd.

**For `SESSION`:** replaying a tick costs a tick. Eight ticks of this crowd at 10,000 would be about 40 ms in the
probe, which does not fit a frame. WP1 records the engine's figure.

**Baselines and tripwires.** Every time and every allocation count this module records is a baseline (brief,
decision 3, and [the owner's decision of 6 November](../../design/decisions/PERFORMANCE-PHILOSOPHY-2026-11-06.md)).
None is a pass condition: the cost command succeeds when its record is complete and made at the claimed commit,
whatever the figures are, and no figure stops a builder. Three things are flagged in the record and investigated
while building goes on:

- a row about a quarter slower than the last comparable one at the same neighbour count;
- cost that grows faster than the neighbours visited;
- a median tick longer than the game clock's period, 16.7 ms at the initial 60 Hz, because a simulation that slow
  cannot hold that clock. The log records the tick cost and crowd size for session and game authors.

What stays required is correctness: equal digests, the oracle, and the runs on the three targets.

## Risks

- **The engine's own tick differs between targets**, for example through a width-dependent order. Early sign: WP1's
  first Wasm run differs before any rule is suspect. The partial digests name the component.
- **A convincing fake of N1:** digests compared within one process, or only at the final tick. The retained file
  holds checkpoints through the run, and each target is a separate process on a separate runtime.
- **The simulator row adds little.** It shares the Mac's processor and maths library, so it proves that the rules
  build, link and run there, and nothing about a different processor. A physical iPhone, an x86 PC and Android are
  not run; the profile is designed to hold there and that stays unproved.
- **A dense crowd in Chrome crowds the frame.** Early sign: WP1's Chrome row near the clock's period. That is a
  finding to investigate and report, not a stop. If it holds, the game's rules cap density or crowd size for every
  peer, because one match has one crowd; the engine never thins a crowd on one device, which would change the
  result there.
- **A convincing fake of the input conversion:** a rule that wraps the raw axis. One trace replayed on three
  targets cannot see it. The wire route and
  [the input conversion's test](#the-input-conversion) do, as long as the trace holds axes the wire changes,
  which both count.
- **A divergence lands unnoticed later.** The Mac slice of the crowd trace runs in `./dev check`, so any change to
  the result on the Mac fails at once. A change that only Wasm sees is caught at the next conformance run. If that
  ever happens, the Node run of the slice joins the test command.

## Proof and builder handoff

- **Targets.** The conformance command runs natively on the Mac, as Wasm in Chrome, and as a plain executable in
  the iPhone 18 Pro simulator through `simctl spawn`, which the probe confirmed works without an app bundle. None
  needs the GPU. Chrome and the simulator start outside the Codex sandbox, by a request for each run.
- **Retained digests** are made on the Mac by a straight run that has the corrected inputs from the start and
  never rewinds. Every target, rewinding, must then reproduce them on
  [its corrected timeline](#6-the-check-that-enforces-the-profile). That is cross-target equality and G2S's
  corrected-replay equality in one comparison.
- **Costs never stop the build.** A row that trips a tripwire is recorded as measured, with what was found. The
  crowd is not thinned and the trace is not shortened to improve a row.
- **Stopping.** If the three targets cannot be made equal inside the profile, the builder keeps the first
  differing tick, the component and both values, and ends `BLOCKED`; a planner then chooses between fixed point
  and the fallback.
- **The V1 game** stays outside the profile. Its rules, tests and exact comparisons do not change.
- **Exact baselines.** This module edits `crates/` and `scripts/`, which are covered paths, and moves no retained
  image. Each work package carries the verifier.

### Stop rules, for every work package

- If the three targets cannot be made equal inside the profile's operations, keep the first differing tick, the component and both values, and end `BLOCKED`. Do not widen the profile, compare fewer values or drop a target.
- A difference that comes from `thrum-core`'s own tick is fixed in place only when G2S's tests and every existing configuration still pass unchanged. Otherwise write the proposal in the log and end `BLOCKED needs_dependency`.
- The V1 game stays outside the profile. Leave its rules, tests and exact comparisons as they are.
- A retained trace's digests change only when its rules change on purpose. Record the cause and the old and new fold in the log. From WP2 on the Crowd trace's do not change at all, except in WP6, which moves the crowd to the corrected draw.
- No time and no allocation count stops the build (brief, decision 3). Record a row that trips a tripwire as measured, note what you found in the log, and keep building. Do not thin the crowd or shorten the trace to improve a row.
- Record only runs of the commit being claimed, with the load on the machine.
- Chrome and the simulator start outside the Codex sandbox. If a launch is refused, leave the item open and say so; do not substitute Node or another target's result.
- Run the exact-baseline verifier before `land`, and again when `land` refuses a rebased commit for lack of a proof.

## Open questions

- Whether the neighbour pass at 10,000 fits beside drawing in Chrome. Settled by WP1's and WP2's cost rows.
- Whether a game needs an angle or a rotation inside a rule. An engine request for one would need a function
  written from the profile's operations, with vectors on the three targets.

## The profile holds the base crate and refuses process-local state (WP4)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december), finding S1-2 and the engine's half of T2-2.

**The base crate.** The profile guard checks each package the registry marks as a rule package. `thrum-sim2d`
is the crate every rule package is built on, and the guard allows it as a dependency without checking it. An
`f32::sqrt`, a `HashMap` iteration or a clock read added there would pass `./dev check`, and `thrum-npc`,
`thrum-nav`, `thrum-sim3d` and every game's rules would inherit it. From WP4 the guard holds `thrum-sim2d` to
the profile, with one exemption. `thrum-core` is not added: it holds the clocks, threads and float code the
engine needs outside rules, and rules reach only its `profile` module.

The guard checks a rule package in two steps, and the base crate takes both:

- **The profile's Clippy lints,** with the refusals below, on every target of the crate, tests included, in the
  six builds a rule package is checked in: the Mac, Wasm and the iPhone simulator, each in the development and
  release profiles. Nothing is exempt from this step. The crate as merged on 13 December passes it in all six
  builds, tried while planning with the lints the guard forces and the profile's configuration; a cold run
  took about three minutes, most of it the graphics library `thrum-test-support` brings in.
- **The manifest and source checks** that come first, each as a rule package takes it: the crate carries the
  profile's configuration; it suppresses no lint; it holds no `env!`, `option_env!`, `include!` or `#[path]`;
  it has no build script and no features and is not a proc macro; and it depends on nothing outside the
  profile's allow-list. The exemption below is the only difference.

**What is exempt is the crate's build identity and its allocation count,** four named things:

| Exempt in `thrum-sim2d` | Why |
|---|---|
| The build script, which fingerprints the crate's own source through `thrum_build_id::emit` | A match's simulation identity folds `thrum_sim2d::SIMULATION_BUILD` in beside `thrum-core`'s and `thrum-network`'s (`crates/thrum/src/game/multiplayer/identity.rs`). That identity is how [one build of one rule set](#interfaces) is held for `SESSION` and `GAME-SDK`: without it, two builds with different queries could join one match. The value is fixed when the crate is compiled, so it is the same in every process of one build and cannot make two peers of that build disagree |
| The one `env!("THRUM_SIMULATION_BUILD")`, which reads what the script wrote | The same |
| The build dependency on `thrum-build-id` | The same |
| The dev dependency on `thrum-test-support` | WP2's allocation count needs a counting allocator, which cannot be written inside the profile: it takes unsafe code and an atomic. It is in the test build only, never in a match |

The exemption covers these four things and not their kinds. A second `env!`, another dependency, or any of them
in a rule package is refused as before. `thrum-sim2d`'s entry in `.config/architecture.toml` marks it as the
crate the profile is built on and records the exemption with its reason, and the guard takes the exemption from
that entry and from nowhere else. How the entry spells it is the builder's.

**Process-local state.** The profile refuses clocks, files, float arithmetic and hash containers. It does not
refuse state that outlives a call and differs between two processes, which D1 (the same result from the same
admitted input on every device) cannot survive: a rule that numbers things from a `static` counter gives a
host that has run for minutes and a player who joins late different answers. From WP4 the profile's Clippy
configuration also refuses, in a rule package and in `thrum-sim2d`:

- `std::hash::RandomState` and `BuildHasher::hash_one`, whose values are random for each process;
- the atomic types, `Mutex`, `RwLock`, `OnceLock`, `LazyLock`, `Once` and `Condvar`;
- `thread_local!`;
- unsafe code, which is also what a `static mut` needs to be read or written.

They are refused by type and by macro, wherever they are written and not only inside a `static`, because that
is what the lint can see and a rule has no use for them: rule code runs on one thread from its inputs. The
guard's controls gain the eight refused fixtures WP4.2 names. One of them holds an atomic in a local variable,
which a guard that looked only at `static` items would pass.

**Tests are held to the same refusals,** as they are to the older ones: a package has one configuration, and
the guard lints every target with it, as the rule author's guide says. On 13 December no rule code in
any registered rule package or in `thrum-sim2d` uses a refused construct. One test does: `thrum-npc`'s
counting edge source (`crates/thrum-npc/tests/world.rs`) holds an `AtomicU64`. The WP4 builder changes that
counter to a type the profile allows, and the test keeps its assertion that the source is asked once for each
body solved. `EdgeSource` requires `Sync`, so a `Cell` does not fit; a channel's sender is `Sync` and is not
refused, which was tried while planning. No rule code in `thrum-npc` changes, and no claim of `NPC`'s.

The same configuration ships to game makers as the SDK tool's portable profile.
[`GAME-SDK` WP46](../GAME-SDK/PLAN.md) follows this work package: it copies the configuration, holds the two
equal by a test, and adds the refusals a game's rules need in `thrum check`.

## The keyed draw takes every bit of its key (WP5 to WP9)

Added 13 December 2026 from the [code review of 12 December](../ARCHITECTURE.md#track-12-the-code-review-of-12-december), finding C1b-1.
[The planning probe](../../../.orchestrate/evidence/SIM-2D/keyed-draw-planning-probe.md) holds what was read and measured.

**What was wrong.** `thrum_core::profile::random_u64` ran Philox2x32-10, whose counter is 64 bits and whose key
is 32, and squeezed its 288 bits of seed, tick, entity and stream into those 96 by XOR. Keys whose XOR is equal
drew the same number: tick 5 with entity 5 drew what tick 9 with entity 9 did; an entity at one tick drew what
another entity drew at another tick; and two seeds whose halves XOR alike were one seed. `SIM-3D`'s seeded corpus
passed its case number as both tick and entity, so its 1,000 cases were one case: every one holds the same
distance, no overlap, a ray that misses and a sweep that misses. Tests in `thrum-sim3d` and the SDK's `Random`
were written to step round the fold.

**The keyed draw.** `random_u64(seed, tick, entity, stream)`, with the same signature, is the first output word
of Philox4x64-10, the member of the same published family with a 256-bit counter and a 128-bit key:

| Generator word | Holds |
|---|---|
| Counter word 0 | `tick` |
| Counter words 1 and 2 | `entity`, low half then high half |
| Counter word 3 | `stream`, in the low 32 bits |
| Key word 0 | `seed` |
| Key word 1 | zero |

No value is folded, added or truncated on the way in, so the map from a key to the generator's input is
one-to-one, and the generator is a permutation of its counter for each key. `random_fraction` and `random` are
unchanged in meaning. The block function keeps Random123's three published vectors for Philox4x64-10 as a test,
taken from that library's `kat_vectors` file and not from this page.

Two other constructions were weighed. Mixing the key down to Philox2x32's 96 bits with a hash keeps today's
cost and cannot be one-to-one. Two chained Philox4x32-10 blocks use only 32-bit multiplies, and a chain is a
second place for keys to meet. One draw, measured while planning: 14 ns on the Mac for the old and the chosen
generator alike; as Wasm, 17 ns for the old one, 66 ns for the chosen one and 41 ns for the chain. A crowd of
10,000 that draws once for each body each tick pays about 0.7 ms of a Chrome tick whose neighbour pass is about
5.6 ms. That is the price of a key that cannot collide by construction, and it is a baseline like every other
figure here, not a limit.

**The two-word generator stays, for the SDK.** `GAME-SDK`'s `Random` keys its own draws: it passes a 32-bit
stream as the seed, its own 64-bit counter as the tick, and zero for the rest, which is Philox2x32-10 used as
published, with nothing folded. `thrum-core` offers that generator by its own name, taking the 64-bit counter
and the 32-bit key and returning what `random_u64(key, counter, 0, 0)` returned before, with its three published
vectors. The SDK calls it from WP5, so no digest of any game written on the SDK moves, in this repository or in
another. A rule that has a seed, a tick, an entity and a stream uses the keyed draw; the two-word generator is
for a caller that owns its whole key and fits it in 96 bits.

**Moving the callers, one owner at a time.** Every retained digest that a draw feeds moves when its caller
moves. Moving them all in one change would have one builder re-prove four modules' records on three targets in
a session, so the change is staged, and main passes its checks after each stage:

| Work package | Moves | Retained values that change |
|---|---|---|
| WP5 | `thrum-core`: the keyed draw is corrected and takes the names `random_u64` and `random`. The old function stays as `folded_random_u64` and `folded_random`, and every existing caller is renamed to it, so no caller's numbers change. The SDK's `Random` calls the two-word generator | The draws in the profile's retained vectors, and nothing else |
| WP6 | The reference crowd, `examples/crowd-2d` | The Crowd and Mixed traces |
| WP7 | `SIM-3D`'s callers: the seeded corpus in `examples/sim3d-run` and the index cases in `crates/thrum-sim3d/tests` | The seeded rows of the 3D pair vectors, and the index vectors if their inputs move |
| WP8 | `NPC`'s callers: `crates/thrum-npc` and its tests, `examples/herd-3d`, `examples/npc-run`, and the proving ground's wildlife selection in `examples/v1-game/src/wildlife` | The reference herd's, crowd's and bank's digests |
| WP9 | `NAVIGATION`'s caller, the random reachable point in `crates/thrum-nav`. Then `folded_random_u64` and `folded_random` are deleted | Any navigation vector or trek that draws a point |

- **New code never calls the folded draw.** From WP5 a call to `random` or `random_u64` is the corrected draw.
  A builder in another module whose unmerged work calls `random` finds, on taking main, that its own unmerged
  records move, and retains them again; that is the intended result. A call to a `folded_` name is added by
  nobody after WP5.
- **Each stage moves call sites and retained values, and nothing else in the other module.** The rules, the
  cases a test asserts and the published interfaces of `SIM-3D`, `NPC` and `NAVIGATION` stay as they are. Tests
  that kept the tick fixed, or passed entity zero, to step round the fold may keep those arguments: with the
  corrected draw they are ordinary keys. The exception is the seeded 3D corpus, which exists to vary its cases
  and is corrected to do so (WP7).
- **A retained value is made again by its module's own retain command,** from a straight Mac run, and then
  reproduced on Chrome and the iPhone simulator by that module's conformance command. It is never edited by
  hand, and the log records, for each record that moved, its name and that the keyed draw is the cause, with
  the old and new fold where the record has one.
- **A cost record is taken again only by the work package that moves a value the record holds,** such as a
  trace's fold, with that module's own command, and its times are baselines. The cost records are tracked
  fixtures (`tests/fixtures/sim-2d/costs-*.json`). WP5 moves no such value, so it changes none of them. Their
  input hashes were already out of date on main when this was planned, so their checks failed before WP5; that
  is not this work's to repair, and no builder of WP5 to WP9 retakes a record for that reason.
- **What the corrected numbers uncover is the owner's.** Cases that now differ from each other can show a
  defect that 1,000 copies of one case hid: a query that disagrees with its oracle, or a target that disagrees
  with the Mac. That is a finding in the module that owns the code, not something to tune away. The builder
  keeps the key, the case and both values, writes them in this module's log, and ends
  `BLOCKED needs_dependency` naming the module, with the call sites that are sound already merged or ready to
  merge.
- **The V1 game's own rules stay outside the profile** and draw nothing from it. The wildlife selection in the
  proving ground is `NPC`'s rule code in the profile, and moves in WP8; the registered exact baselines hold no
  image of it, and WP8 runs the verifier to show none moved.

**Not changed.** The signature and meaning of the keyed draw, `random_fraction`, the state encoding and the
digest. [The interfaces](#interfaces) already say a draw is equal across devices for one build and may change
between builds; a match's simulation identity folds in `thrum-core`'s build, so two builds on either side of
this change cannot join one match.

## Rigid bodies in 2D (WP10 to WP13)

20 December 2026. **In the first release, by the owner's decision.** The owner's scope had kept rigid bodies
out of the first release ([`GAME-SDK`'s O4 and O8](../GAME-SDK/DESIGN.md#physics-animation-and-audio): "2D
and 3D queries in, rigid bodies out"), so this section was planned and parked. On 20 December 2026, asked in
chat whether to bring 2D rigid bodies into scope now, the owner answered: "Yes, build them". That lifts the
scope for 2D, and is [`GAME-SDK`'s O14](../GAME-SDK/DESIGN.md#decisions). WP10 to WP12 are built, and
[WP13, with the calls WP10's trial settled](#through-the-sdk-wp13), is in the build queue.
The answer was about 2D. Later that day the owner brought rigid bodies in 3D in too
([decision 11](../VISION.md#decisions)): they are [`DYNAMICS-3D`'s](../DYNAMICS-3D/DESIGN.md), which follows
this section's mechanisms, and nothing here changes for them.

**The request.** The owner asked on 19 December for three demo games built on the SDK from outside the
engine, to find what Thrum lacks, and said: "be careful to assess each feature request and test to see if it
belongs in the Thrum engine. Test this against whether it belongs in the game or in the engine, use leading
game engines as your reference for how to decide and lean on a planner to help you make the call." The
systems game, "Waterbearer", pinned at `08d8d3124`, put this first and called it high: it needed "hundreds of
circles with velocity and mass that fall under gravity, bounce off each other with restitution, and report
contacts with their impulse (to shatter rocks and price damage)", found that "nothing pushes the character
and it pushes nothing", and wrote "about 250 lines" of its own, with "no sleeping, no stacking stability, no
rotation/angular velocity, no polygons and no joints".

| Asked | Godot 4 | Unity | Unreal | Bevy | The call |
|---|---|---|---|---|---|
| Bodies with mass that fall, collide, bounce, rest, stack and spin | `RigidBody2D` over its physics server | `Rigidbody2D`, over Box2D | Chaos, held to a plane for 2D | Not shipped; games take `avian2d` or `bevy_rapier2d` | **Engine.** Three of the four ship it, and the fourth's games all take one of two crates. A solver a game writes cannot be held to [the profile](#1-the-profile-number-f32-held-to-exactly-rounded-operations) by anyone but its author, and the profile is what lets a recording, a rewind and a match give one result on every device |
| Contacts reported with their impulse | `body_entered`, `get_contact_impulse` | `OnCollisionEnter2D`, with the impulse | Hit events | Collision events | **Engine**, with the solver |
| What breaks at what impulse, what a hit costs, wells that pull | A script | A script | A blueprint | The game | **Game.** A rule reads the contact and applies its own forces before the step |
| Joints, shapes of several parts, bodies that pass through one-way platforms, liquids, soft bodies | Joints and more | Joints and more | Constraints | In the crates | **Engine, and not planned now.** The game named joints as out of its reach and did not need them. The solver below takes them as more rows of one kind |

### What a consumer must be able to do

Give an entity a body and a shape and have it move under gravity and the forces a rule applies; meet other
bodies and the level, bounce, slide, roll, come to rest and stay there; be told of each contact with how hard
it was; get the same world tick for tick on the Mac, in Chrome and on the iPhone simulator, after a rewind and
in a peer that joined late; and know what a pile costs.

### How bodies work

**7a. Bodies and shapes.** A body is static, kinematic or dynamic. A static body never moves. A kinematic
body is moved by a rule and pushes without being pushed. A dynamic body has a mass and an inertia, worked out
from its shape and a density, a linear and an angular velocity, a bounce (restitution), a friction, a
damping of each velocity and a share of gravity. A body's shape is a circle, a box, a capsule or a convex
polygon of up to eight points: the shapes [the queries](#5-the-index-and-its-queries) already ask about, and
the polygon. One body has one shape. A level's fixed collision is static shapes. Every body meets every
other body and the level, with no filter. A dynamic body may be **upright**: it never turns, whatever
strikes it or pushes it off its centre, and moves as any dynamic body does otherwise. That is a
character's body (Unity's `freezeRotation`, Godot's `lock_rotation`), which WP10's trial asked for and
WP13 adds to `thrum-sim2d`, where a body could not hold its turn. An upright body's turn stays what it was
given.

**7b. The step is one function over the profile number.** It is a rule's call, placed by the game in its
written order, so forces applied before it act in the same tick and contacts are read after it. It rebuilds
[the index](#5-the-index-and-its-queries), finds touching pairs from it, and works through them in one fixed
order: by the two bodies' stable identities. It is serial. Every operation is the profile's: add, subtract,
multiply, divide and square root, each rounded once. A body's turn is kept as a unit pair (a cosine and a
sine), advanced by multiplication and renormalised with a square root, so the step calls no sine or cosine
and "trigonometry in the profile" stays unbuilt.

**7c. The solver is a soft-constraint solver with sub-steps,** as Box2D 3 publishes it ("soft step"). A tick
is four sub-steps unless the game says otherwise, and the number is part of the rule-set identity. Each
sub-step advances velocities, starts from the impulses the pair held last time, solves each contact once as
a soft constraint, advances positions and relaxes, and bounce is applied at the end of the tick.

- *Why this one.* Box2D 3 is [the evidence this module's number rests on](#1-the-profile-number-f32-held-to-exactly-rounded-operations):
  it holds cross-platform determinism with floats, and its solver stands a tall stack at four sub-steps.
  The game's own solver, impulses with a position push, is the older form and is what jitters in a pile.
- *Not taken: a crate.* `rapier2d` has a cross-platform mode. Its bodies and contacts live in its own sets,
  outside the world's undo journal and digest, so a rewind would copy every set each tick; its arithmetic
  is not held by [the profile's check](#6-the-check-that-enforces-the-profile); and it brings a second index
  and second shapes beside this module's.
- *What would change the decision.* If WP12's stacks cannot be made to stand in its session, the builder
  stops and a planner weighs `rapier2d` behind the same step, bodies and contact events. Nothing a game
  writes would change.

**7d. A touching pair's contact is world state.** Each pair keeps up to two contact points with the
impulses the solver left on them, matched from tick to tick by which features of the two shapes touch, and
kept in the pairs' fixed order. It is in [the digest](#4-the-world-digest), the undo journal and a baseline,
because the next tick's result depends on it. The index stays derived.

**7e. A fast body is stopped by what is ahead of it.** A pair that will meet within the tick gets a contact
with the gap between them, so a body does not pass through a static shape at any speed its position can
hold. Two small dynamic bodies that cross within one tick may pass through each other. That limit is stated
to game makers.

**7f. Bodies at rest sleep, a whole island at a time.** Dynamic bodies joined by contacts form an island. A
static body joins none, so two piles on one floor that do not touch each other are two islands. An island
whose every body has stayed under a small speed for half a second sleeps: the step skips it until something
wakes it. It wakes whole, every body in the same tick: when an awake body touches one of its bodies, when a
rule calls one of them to set a velocity, apply a force, an impulse or an acceleration, move it to a new
place or wake it, or when a body or a piece of the level one of them touches moves or is removed. **It
wakes on a call and never on a borrow**: a rule that visits every body mutably each tick and calls none of
these leaves a sleeping pile asleep, or nothing would ever sleep. An island nothing reached stays asleep. Sleep is world state. So a settled pile costs a tick
nothing and does not creep, and a ball that lands on a settled pile wakes all of that pile, the far side
with the near. Waking only the bodies near a touch is not built.

**7g. Contact events.** For each pair, in the fixed order: one event when the pair begins to touch, with the
two entities, a point, the normal and the speed of approach; one for each tick its normal impulse is above a
threshold the game sets, with that impulse; and one when it ends. They are the tick's events, as any rule's
are.

**7h. Forces.** A rule sets a body's velocities and applies an impulse or a force, at the centre or at a
point, before the step. It may also apply an acceleration, which changes velocity whatever the mass, as
gravity does. Gravity and the report threshold of 7g are one resource a rule may change, and a body has
its own share of gravity. The sub-steps of 7c are set with them by the scene, and no rule changes them. A
well that pulls toward a planet is the game's rule applying an acceleration.

**In a match** bodies are confirmed state, as a crowd is, and are not run ahead. The kinematic character move
of the SDK is unchanged: a game that wants its character among bodies gives it a body, in
[one of two ways](#through-the-sdk-wp13).

**The names a game writes** are `GAME-SDK`'s, in
[its entry for rigid bodies](../GAME-SDK/DESIGN.md#rigid-bodies-in-2d). WP10 tried the calls proposed on
27 November in two small games, and the entry holds what that trial settled.

### Range and proof

A ball dropped with a bounce of 0, 0.5 and 1; a box on a slope steeper and shallower than its friction
holds; a ball that rolls without slipping; a stack of 10 boxes and a pyramid 10 wide that stand for ten
seconds; 2,000 circles poured into a box, which settle and sleep; two sleeping piles, of which a dropped
ball wakes the one it lands on and not the other; a body at 500 units a second against a wall 0.1 thick;
one body of each shape against each. Each recorded trace gives equal digests at every tick on `mac-metal`,
`chrome-webgpu` and `ios-sim`, after a rewind of eight ticks, and in a world started from a baseline. Costs
are recorded at 500, 2,000 and 5,000 awake circles and for the settled pile, as baselines and tripwires: no
budget is set.

**The bodies package has two recorded traces, and the second is proved by name.** `bodies-2d` registers
WP11's trace, and WP12 adds a second, registered as `piles`: a pyramid struck by a ball at 500 units a
second, and a pile of capsules and convex polygons that settles and sleeps. The conformance run steps every
trace a package registers, and its `--trace` option only names a trace to record. So a run of `bodies-2d`
passes on WP11's trace alone, and WP12's items read the run's record instead: it has rows whose `trace` is
`piles`, and they carry four witnesses, each more than nothing. Each is counted from what the step already
reports, its contact events (7g) and what sleeps (7f): `capsule_contacts`, the contacts begun with a
capsule in the pair; `polygon_contacts`, those begun with a convex polygon in the pair; `fast_contacts`,
those begun at a speed of approach above 100 units a second; and `slept`, the bodies that slept. A run
without the retained `piles` trace, or with one in which none of these happened, fails on each of the
three targets.

### Through the SDK (WP13)

WP13 gives the step, the bodies and the contacts their names in `GAME-SDK`'s crate, under
[seam ruling 5](../ARCHITECTURE.md#the-second-batch-from-all-three-games). The names are in
[`GAME-SDK`'s entry](../GAME-SDK/DESIGN.md#rigid-bodies-in-2d): `Body2d`, `Collider2d::polygon`,
`Physics2d` with `scene.physics2d(..)`, `Contact2d` with its `ContactKind`, and `physics::step`. A spelling
is the builder's to change, in a line of the log and of that entry. What each must do is here.

- **The SDK keeps no body state of its own.** A body, a pair's contacts (7d) and what sleeps (7f) are
  `thrum-sim2d`'s world state, registered in the game's world. The digest, the undo journal, a recording
  and the world image a late joiner receives then cover them with no SDK code. A table the SDK kept beside
  the world would be missed by all four, and would show only as a peer that disagrees.
- **A body is one component, and its shape is the entity's collider.** A dynamic body's mass and inertia
  come from that shape and a density, or from a mass the game gives, and a rule reads the mass in the tick
  the body is spawned, before any step. The collider is centred on its entity. An entity with a body always
  has a collider: a prefab that breaks this is refused at startup by name, and a rule that would is refused
  with its tick. A convex polygon is a collider of its own kind, refused the same way for more than eight
  points or a concave set.
- **The step is a rule the game names** in a scene's written order (7b), once. A scene that does not name
  it does no body work, and a game with no body builds and submits what it did.
- **One resource holds what the step steps with** (7h): gravity and the report threshold, which a rule may
  change, set by one line of the scene with the sub-steps. A scene that names the step and sets nothing
  gets gravity of 9.81 units a second a second downward, four sub-steps and no threshold, and with no
  threshold no press is reported. A scene has one threshold. The step's index is its own (7b), with the
  engine's cell size, and a scene's query grid does not reach it: a game of bodies sets no cell size for
  them.
- **A body moves its entity.** After the step the entity's `Transform2d` holds the body's place and turn,
  so a sprite, a camera and a `Space2d` query find it there. How the unit pair of 7b becomes the
  transform's `Angle` is the builder's, inside the profile's operations; the SDK's `Angle::of` reads a
  direction today.
- **A rule's write to a body's `Transform2d` moves the body**, and the step sees it as a place that differs
  from the one it wrote last. For a dynamic body it is a teleport: the body stands there with the velocity
  it had, and its island wakes. For a kinematic body it is a move the step carries out across the tick, so
  the body pushes what is in its way as one moved by its velocity does, and it ends the tick at exactly the
  place and turn the rule wrote, bit for bit. For a static body it is a move, and what rests on it wakes.
- **The level is met as static shapes** (7a), every solid piece on every layer. A one-way piece is a thin
  solid shelf to a body: it holds what lands on it and stops what rises into it. A piece a rule adds or
  removes wakes the islands that touch it. A contact with the level is world state as any pair's is, in a
  fixed place in the pairs' order, which the builder chooses from the body's identity and the piece's
  place in the level's recipe.
- **A contact event names its entities** (7g): two, or one where a body met the level. It carries the
  kind, a point, the normal, the speed of approach and the tick's normal impulse, which `thrum-sim2d`'s
  event already holds for all three kinds.
- **A collider with no body detects and never pushes,** as before. `Space2d` finds a body as it finds any
  collider: a circle exactly, a rect and a capsule where the entity stands and not turned, and a polygon
  by the circle that bounds it. A layer filters what `Space2d` finds and nothing the step does.
- **In a match no dynamic body is run ahead**: its place on every machine is the confirmed tick's. Where a
  body lands is the step's result over every body, and other machines move those. So a player's character
  among bodies is one of two things, and the game chooses:
  - *A dynamic body, usually upright, that its control function steers by a call on its `Body2d`.* It is
    pushed and pushes with its weight. That function reads what cannot be run ahead, so with multiplayer on
    the game refuses to start until its control line says `.unpredicted()`, by
    [`GAME-SDK`'s startup refusal](../GAME-SDK/DESIGN.md#5-players-actions-and-control), and the character
    answers at the confirmed tick, a round trip late. Alone, nothing is asked.
  - *A kinematic body moved by the SDK's kinematic move against the level.* Its control function writes its
    `Transform2d` and takes no `Body2d`, so it runs ahead as it does today
    ([`SESSION`'s predicted controller](../SESSION/DESIGN.md#11-the-predicted-controller)). On every
    machine the step carries the body to the confirmed place, where it pushes dynamic bodies and is not
    pushed or stopped by them. The step leaves its transform bit for bit as the function wrote it, so the
    prediction is not corrected for having a body.

**What a game is told is not built**, each in a sentence of the chapter: joints; a body of several shapes;
which bodies meet which, by layer; a body's own report threshold (Godot's contact monitor is per body);
passing up through a one-way piece; `Space2d` meeting a turned rect or capsule, or a polygon, exactly; and
two small fast bodies stopping each other (7e).

**Proof.** Tests with no window against the public API. A match of two peers on the SDK's test harness,
with a guest that joins while a pile settles, a character of each of the two kinds, and the startup
refusal. And `bodies-sdk`, a game under `examples/` that names only `thrum`, made from WP10's two programs:
300 rocks under gravity and two wells that pull, shattered by a rule when a contact is hard enough, and a
yard of crates with a stack, a crate an upright character pushes, a lift and a pile that sleeps.
The [conformance run](#6-the-check-that-enforces-the-profile) steps its retained trace of 2,000 ticks on
the three targets, as it steps `crowd-sdk`'s, with a witness for each thing the trace must show happening.
The sizes are WP11's and are not costs. Seen in real time on the Mac, `bodies-sdk` is judged against the
block towers of Angry Birds, a shipped game on Box2D: a stack that stands still, a struck pile that
tumbles with weight and rests, nothing that sinks, creeps or shimmers. `bodies-2d`'s two retained traces
hold with no value changed: holding a turn adds nothing that moves them.

**The run's record names the witnesses.** A row of `bodies-sdk`'s run carries `contacts_begun`,
`contacts_pressed`, `shattered`, `push_ticks` (ticks the character pushed a crate), `lift_ticks` (ticks the
lift carried a crate), `slept`, `woken` and `changed_rewinds`, and WP13.3 to WP13.5 read the record for a
row in which each is more than nothing, as [WP12's items read theirs](#range-and-proof).

**What the trial changed** (20 December 2026). WP13's items were first written before WP10 ran, against the
calls of 27 November. [The trial's friction](../../../.orchestrate/evidence/SIM-2D/WP10/friction.md) and
[its review](../../../.orchestrate/evidence/SIM-2D/WP10-review.md) settled these, and the items were
rewritten from them: one line of the scene and one resource for gravity, the threshold and the sub-steps;
`fixed` for a static body; a polygon as a collider; mass from a density or given, read at the spawn; an
acceleration beside the force and the impulse; an upright body; a write to a body's transform as a move;
waking by a call and never by a borrow; one contact event with a kind; and a control function that takes
its body as not run ahead. The sketch's `hardness()` is not taken: it gave an impulse for one kind and a
speed for the others, and the engine's event carries the impulse on all three. WP10's two programs are
kept in `.orchestrate/evidence/SIM-2D/WP10/trial/` until WP13 is Done.

**A conformance item names no lock.** `scripts/sim2d_conformance.py` takes Chrome and the simulator
itself, for each of its turns. An item that also named the lock would hold it while its own runner waited
for it.
