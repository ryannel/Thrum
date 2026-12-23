# The performance policy

Thrum aims to run faster than an engine that people alone could keep up. Agents can write and maintain more specialised code
than a human team can afford: layouts, shaders and paths made for one device. The public [Game SDK](../sdk/README.md) stays
small all the same. A game should not need to know which path it got.

<a id="performance-investment-from-the-first-design"></a>

## Three rules

1. **Design for speed up front.** Some choices cost a rewrite to change: data layout, who owns memory, threading, what the
   GPU decides for itself, what is read back. Choose those by best practice before writing, without waiting for a benchmark.
   In a frame, reuse buffers and read nothing back that the frame waits for.
2. **Build with tripwires, not gates.** Look into a visible stutter, a slow start, a cost that grows faster than its
   workload, or a rise of about 25% over the last comparable measurement. Go on building meanwhile. Fixed limits
   in milliseconds and allocations were tried and dropped, because invented numbers held up working features.
3. **Tune later, on whole frames.** Profile a real scene on the real device, and give tuning its own time.

[The hardware-native decision](decisions/HARDWARE-NATIVE-ENGINE.md) says how a path made for one device earns its place.

**When two methods look the same to a player, take the faster one.** An exact `f64` reference helps to find why something
looks wrong. It is never a mark that a shader must reach. Stay strict where a fault makes no picture: determinism, the
network, cooked formats and the contracts.

**Expensive quality becomes a setting.** It is not deleted, because a stronger machine can use it.

## The cost account in each owning design

Before you fix a layout or a public boundary, answer these in the design. A few lines will do.

- **How much?** The normal case, the largest case, and the worst moment, such as a cold start or a cut.
- **What multiplies?** Count × how often × cost of one, for CPU, GPU, memory and bandwidth. Include cheap work done every
  frame. It is the usual surprise.
- **What is not done?** What is cached, batched, culled or skipped. A feature that is off costs nothing.
- **What lost, and what would change your mind?**

## Technique register

The `techniques` list in [maturity.json](maturity.json) names each specialised technique, its paper or source, its owner and
the capability it serves. Add one when a reader would otherwise not recognise the method. Take a claim of speed away when the
win is gone.

## Proving a gain

- **Start from what is measured already.** [Paired timing](../PAIRED-TIMING.md) lists the tool for each kind of cost.
  `sh scripts/check_g5_tripwires.sh` times a saved asset reaching the picture and the hitch it causes.
- **Compare like with like.** `scripts/paired_timing.py` alternates two versions on one device
  ([how](../PAIRED-TIMING.md)). Two runs taken an hour apart mostly measure what else the Mac was doing.
- **Say what you kept fixed.** Either the picture is the same and the cost fell, or the cost is the same and the picture
  improved. A cheaper look is not a speed-up.
- **Judge the whole frame.** A faster pass can cost more elsewhere. Apple GPU passes overlap, so their times do not add up
  to the frame.
- **Name the device, recipe, workload and load** beside every number. One device says nothing about another, and the iPhone
  simulator says nothing about speed.
- **Keep the judge apart from the work.** Do not tune a candidate and its measurement together.
- **Count the cost to people too:** compile time, cook time, binary size and how hard the result is to debug.
