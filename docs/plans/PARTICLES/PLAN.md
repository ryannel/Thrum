# PARTICLES plan

Short-lived particles that any module or game throws into the air, born from causes, lit by the one sky and
thinned by a quality knob. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-11-water-to-the-bar-of-grand-theft-auto-vi)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff) and
[the seam rulings for track 11](../ARCHITECTURE.md#seam-rulings-for-track-11).

The owner assigned WP1, WP3, WP4 and WP5 to the visual battery Codex session alone.
The lead reserves these for that session. WP2 stays open to orchestrate's builders.
Build in the order below. [The loading ledge](DESIGN.md#the-loading-ledge) explains why the first
two hits need no field or budget.

## Open for the user

- Assumption: particles are a module of their own, `PARTICLES`, the engine requirements' V5 Effects, and not part of water. Water is its first user.
- Assumption: a particle never reacts after it is born. It flies, slows, drifts with the wind and ends; it does not bounce, get pushed by a hull or follow a river. That keeps it cheap and makes it hold still when time is held. Particles that react would be a later plan beside this.
- Assumption: particles are a picture only. Nothing a game reads, floats on or scores by comes from one.
- Assumption: spray takes no lamps, smoke takes the scene flash, and particles cast no shadow and show in no reflection.
- Assumption: rain falling in the air, the spray at a waterfall's foot, racing dust and sparks, bubbles and drops on the lens are not planned here. Each is for its own module to plan on this one when the owner asks.
- Assumption: the iPhone simulator is not a target, as it is not for `WATERS`.

## WP1 A fountain throws lit drops and mist that arc, drift with the wind and fall back, on the Mac and in Chrome, and the picture holds still when time is held

Visual battery Codex session. The module's own example scene is new and small: a fountain on bare ground with a wall that shades half of
it, a wind control and a hold control, under the engine's sky. `examples/mirror` and `examples/water` show how
an example takes the sky, the typed controls and T2 capture. Births here are records only; the field is WP2.
Build the [late compute Sun read](DESIGN.md#sun-visibility-in-compute) with the fountain. Use the
shared repaired filter and prove the wall shadow with no Sun-path provider. The water lens mask
belongs to the first water adoption.
`CookedAssets` in `thrum-asset-gpu` and `Shade` in `thrum-clouds` show a contribution with candidate
preparation, and `RAY-TRACING` WP3.15's test how a traced attempt is made to fail.

## WP3 A blow on a crate lights the ledge and throws sparks from the struck corner

Visual battery Codex session. Use WP1 records in a small engine example with the rule and body from
`DYNAMICS-3D:WP3`. Reuse the local-light sampling hook in `thrum-render` and the existing lit crate
assets. Show the common call from two strikes before building the blast. Record interface problems in the log.

## WP4 A larger blast leaves lit smoke that the player can enter and see from cover

Visual battery Codex session. Exercise the blast from a stronger rule hit while the stack is unavailable.
Show cover at three depths and a camera crossing. Keep the high-quality lighting and density option.
The lower setting changes sampling work, leaving WP2 the only owner of count thinning.

## WP2 Particles are born from a field on the GPU with nothing read back, a quality knob and the governor thin them without moving a birth, and what they cost is on record

`WATERS` WP40 is the field's first user and gives its foam births beside it, so shape the field's channels
with [the water's births](../WATERS/DESIGN.md#whitewater) in view. `WATERS` WP11.3 shows how the governor
steps a knob and how a test proves it.

## WP5 The falling crate strikes a stack and the whole ledge journey replays across particle budgets

Visual battery Codex session. Use the actual stack in `DYNAMICS-3D:WP5` and WP2's budget, including
the governor. The battery session adds the completed eight-second route under a new identity and keeps
the earlier free-flight control. No SDK workshop or fast shot is needed.
