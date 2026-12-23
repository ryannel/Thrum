# AI-driven performance engineering

Thrum's performance ambition is to push harder than any human-maintained engine can afford to: leveraging AI agents to
design, verify, and sustain specialised, hardware-native data layouts, algorithms, shaders, and per-device recipes
across platforms while keeping the public [Game SDK](../sdk/README.md) clean and small.

## Performance investment from the first design

Follow the three rules from [the performance philosophy](decisions/PERFORMANCE-PHILOSOPHY-2026-11-06.md) alongside
[the hardware-native decision](decisions/HARDWARE-NATIVE-ENGINE.md):

1. **Design for speed up front.** Give hard-to-reverse choices the most care from day one: compact/SoA storage,
   GPU-driven visibility and drawing, threading, hot-path buffer reuse, zero per-frame readbacks, and hardware-native
   recipe seams with portable WebGPU fallbacks.
2. **Build with tripwires, not arbitrary gates.** Investigate visible stutter, dropped frames, startup delays,
   hitches, ~25% comparable regressions, or unexpected algorithmic growth without stalling feature delivery on invented
   numeric caps. Record timings with exact revision, workload, device, recipe, and load metadata.
3. **Tune deeply in dedicated phases.** Profile whole frames on real devices (Mac Metal, Chrome WebGPU, and additional
   native targets as added) and run focused optimisation passes against real workloads.

**Plausible and fast, AAA visual bar:** prefer the faster mechanism whenever two approaches achieve the same shipped
high-end game look. Use physical/`f64` references to diagnose visual defects, never as accuracy gates that force slower
shaders. Keep strict correctness proofs where silent failures are costly (determinism, networking, cooked formats,
module contracts).

**AI-maintained specialisation:** specialised native paths, SIMD kernels, shader variants, pass fusion, and bounded
profile-specific fast paths are explicitly encouraged when they deliver measured wins, preserve public semantics and
portable fallbacks, and stay verifiable. Count binary size, compile/cook time, and debugging clarity as real costs so
iteration speed stays fast.

### Capability investment map

Every major engine layer warrants first-principles cost design:

| Layer | Primary cost drivers |
| --- | --- |
| **Runtime & world** | Memory layout, scheduling, publication/snapshot churn, allocation-free hot paths |
| **Content & residency** | Fast incremental cook, memory-mapped zero-copy loading, bounded streaming/uploads |
| **Geometry & GPU execution** | GPU culling, indirect/mesh-shader drawing, overdraw, reconstruction, tile/memoryless passes |
| **Lighting & materials** | Shadow caster filtering, GI/probe reuse, reflection budgets, non-blocking optional bakes |
| **Simulation, physics & AI** | Broadphase/island locality, deterministic step throughput, headless multi-thousand-run scaling |
| **Audio, UI & networking** | Virtual voices, retained UI invalidation, compact delta/residual wire state |
| **Creator & AI iteration** | Cold/warm compile, cook, reload, capture, and headless playtest latency |

### Technique register

Notable specialised techniques are tracked in the `techniques` list of [maturity.json](maturity.json), each naming its
paper or production source, owning module, and capability row. Detailed measurements and why a technique benefits from
AI maintenance live in the owning module's design or work-package evidence. Retire any speed claim if its measured win
disappears.

### The cost account in each owning design

Before committing layouts or public boundaries for a performance-sensitive capability, include a concise cost account
in the module's `DESIGN.md`:

- **Workload & target envelope:** normal use, scale/churn, and cold/transition cases on named targets.
- **Work multipliers:** count × frequency × unit cost across CPU, GPU, memory, and bandwidth (remembering that elapsed
  latency follows critical paths, not sums of overlapping Apple GPU pass intervals).
- **Eliminated work & disabled cost:** what is cached, batched, culled, or skipped — including zero cost when a feature
  is turned off.
- **Alternatives & verification:** why the chosen representation beats credible alternatives, what tripwire or paired
  benchmark proves it, and when to revisit.

## Optimisation campaigns and fair measurement

When running dedicated optimisation passes:
- **Two valid goals:** (1) *reduce cost at fixed experience* (same semantics, visual bar, and numerical stability), or
  (2) *improve experience at fixed cost* (explicitly reported, never disguised as a speedup).
- **Fair, isolated evaluation:** alternate baseline and candidate runs (`paired timing`), separate cold startup from
  steady state, measure on real hardware (never substitute desktop numbers for Mac/Chrome/mobile), and keep evaluator
  rules and references outside candidate tuning.
- **Promote by integrated win:** local micro-speedups must survive full-scene integration without regressions in frame
  tails, memory, visual stability, or iteration speed.
