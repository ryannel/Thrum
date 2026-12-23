# Sea: the wind's waves as one field

The sea module works out what the wind does to open water: swell and wind sea, from glassy calm to a gale. It gives a height,
a slope and a movement for any place and time. It draws nothing and does not know where water is.
[WATERS](../WATERS/DESIGN.md) reads the field for every body of water, scales it for shelter and depth, and draws it.

Two crates hold it. `thrum-sea-model` is the physics on the CPU, in `f64`, with no GPU. `thrum-sea` works out the same field on
the GPU for each frame. Their READMEs hold the exact layouts: [the model](../../../crates/thrum-sea-model/README.md) and
[the GPU field](../../../crates/thrum-sea/README.md). This page says why it is built this way.

## The shape

One **spectrum** says how much energy each wave carries (`Spectrum::build` in `thrum-sea-model/src/spectrum.rs`). A game gives
it wind speed and direction, the distance the wind has blown over, and a list of swells (`Forcing`). It is cut into two layers.

| Layer | Holds | How it is worked out | Repeats |
|---|---|---|---|
| Long waves | wavelengths of 20 m and more | 192 separate waves, summed exactly where they are needed | never |
| Cascades | shorter waves, down to the finest texel | three tiles of 256 × 256, about 160, 37 and 9 m wide, by Fourier transform | in space, and in time after 1,024 s |

Waves too short for the finest tile add a fixed roughness.

Each frame, `Ambient` in `thrum-sea` does this:

1. The CPU reduces each long wave's phase in `f64` to within one turn, near a point close to the camera, and uploads it.
2. The GPU sums the long waves into a **cache**: eight square levels round the camera, 128 × 128 each, from 1 m a texel
   outward. It also answers up to 4,096 query points.
3. The GPU moves the three tiles to the frame's time and transforms them.
4. It builds smaller versions that keep averages of the slopes and of their squares.

`Ambient` can also carry rain rings (`rain.rs`) and river flow bands (`flow.rs`) in the same texture array, so a surface that
reads all three binds one texture.

| State | Owner |
|---|---|
| Spectrum, and the response to a change of wind | `thrum-sea-model`, and `ForcingField` in `thrum-sea/src/forcing.rs` for a world that changes it |
| The GPU field | `Ambient`. It can be rebuilt from the model at any time |
| Where water lies, and every use of the field | `thrum-water` |
| Named sea states | the game |

## Decisions that bind

**Long and short waves are separate layers.** Few long waves carry boats and fill the view, so they must be exact at a point,
must not repeat, and must be answerable on a CPU. Short waves are many and matter only as a texture. One method for both fails
one of them. A sea made only of tiles spans about 1.3 km while still showing a 20 m wave, so a 20 km view would repeat fifteen
times.

**Every wave belongs to exactly one layer.** The bands meet and do not overlap, or its energy would count twice.

**The field is a function of time.** It is worked out for the moment on display (`display_seconds`), not stepped and blended.
A pause, a hitch, a capture or a jump back in time therefore needs no special case. Blending two stored ticks lost. It is
slightly wrong for short waves, and every water pixel would read every layer twice.

`WATERS` may refresh a tile or the cache less often to save time (`set_display_work`). A layer left out keeps its last values,
so a skipped layer is not at the frame's time. **Never skip a tile that pushes bodies.** `WATERS` skips only a tile whose
longest wave is shorter than the shortest wave it uses for forces.

**Tile waves turn a whole number of times in 1,024 seconds.** The phase is then a whole-number product that wraps exactly. With
seconds in `f32`, a 7 cm wave was a quarter of a radian wrong after a day. The rounding changes a wave's speed by less than
the eye can see. The CPU model uses the same rounded speeds, so the two agree.

**A change of wind changes power, never phase or direction** (`Transition`). Waves grow and fade in place. A new set of waves
would jump.

**Nothing that pushes a body reads the cache.** The cache leaves out waves its texels cannot hold. Queries sum the long waves
themselves, through the same shader function.

**Long waves may not fold.** The surface squeezes sideways to make sharp crests. The long waves' total squeeze must stay under 1
on the CPU, or a place has no single height. The GPU allows 0.9 (`LONG_WAVE_CONTRACTION_LIMIT`), which leaves room for its
rounding. A sea that breaks the limit is refused. The tiles have no such check.

## Rules and numbers

- The GPU must match the model within 2 mm of height and 0.002 of slope for long waves, and 0.0004 for the tiles
  (`thrum-sea/tests/support.rs`). The test runs a day into the sea and far from the origin.
- Queries must lie within 8,192 m of the anchor.
- The number of waves and the tiles' count and size are fixed by `Profile`. They are physics and never a quality setting. How
  far the cache reaches is one: `WATERS` may use its nearest six, seven or eight levels (`set_active_cache_levels`).
- It must fit WebGPU's default limits (`tests/portable_limits_gpu.rs`). A device that is too small is refused by name.
- `ForcingField` accepts changes in tick order, and restores an earlier tick for a replay.

## Known limits

- The waves know nothing of land. Shelter, shoaling, turning and breaking are all `WATERS`'.
- The largest tile repeats every 160 m, which can show from high above a calm sea.
- Only gravity waves are modelled. The smallest ripples are roughness, cut off at 1 cm.
