# PARTICLES plan

Short-lived particles that any module or game throws into the air, born from causes, lit by the one sky and
thinned by a quality knob. [Design](DESIGN.md) · [done-when file](DONE.json), which owns the criteria ·
[log](LOG.md) · [module list](../ARCHITECTURE.md#track-11-water-to-the-bar-of-grand-theft-auto-vi)

Before any work package, read [Proof and builder handoff](DESIGN.md#proof-and-builder-handoff) and
[the seam rulings for track 11](../ARCHITECTURE.md#seam-rulings-for-track-11).

## Open for the user

- Assumption: particles are a module of their own, `PARTICLES`, the engine requirements' V5 Effects, and not part of water. Water is its first user.
- Assumption: a particle never reacts after it is born. It flies, slows, drifts with the wind and ends; it does not bounce, get pushed by a hull or follow a river. That keeps it cheap and makes it hold still when time is held. Particles that react would be a later plan beside this.
- Assumption: particles are a picture only. Nothing a game reads, floats on or scores by comes from one.
- Assumption: lamps do not light particles, and particles cast no shadow and show in no reflection.
- Assumption: rain falling in the air, the spray at a waterfall's foot, dust, sparks, bubbles and drops on the lens are not planned here. Each is for its own module to plan on this one when the owner asks.
- Assumption: the iPhone simulator is not a target, as it is not for `WATERS`.

## WP1 A fountain throws lit drops and mist that arc, drift with the wind and fall back, on the Mac and in Chrome, and the picture holds still when time is held

The module's own example scene is new and small: a fountain on bare ground with a wall that shades half of
it, a wind control and a hold control, under the engine's sky. `examples/mirror` and `examples/water` show how
an example takes the sky, the typed controls and T2 capture. Births here are records only; the field is WP2.
`CookedAssets` in `thrum-asset-gpu` and `Shade` in `thrum-clouds` show a contribution with candidate
preparation, and `RAY-TRACING` WP3.15's test how a traced attempt is made to fail.

## WP2 Particles are born from a field on the GPU with nothing read back, a quality knob and the governor thin them without moving a birth, and what they cost is on record

`WATERS` WP40 is the field's first user and gives its foam births beside it, so shape the field's channels
with [the water's births](../WATERS/DESIGN.md#whitewater) in view. `WATERS` WP11.3 shows how the governor
steps a knob and how a test proves it.
