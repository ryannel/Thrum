# PLAYTEST: a game played thousands of times with no window, and the result a designer can open

20 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md#balance-and-autonomous-playtests), whose labels
P1 to P8 and H26 the work packages carry. C02, C03, C10 and C12 in [CONTRACTS](../../design/CONTRACTS.md)
bind it.

## The request

The owner, in chat on 20 December 2026, on making Thrum AI native: "Getting feedback both in a playable game
but also in terms of balance simulations and simulated play tests, etc." The vision and scope document asks
to "compare balance variants on paired seeds and inputs with the game's rules headless", to "explore
uncovered routes and game states with scripted and goal-directed players", to "separate privileged probes
from player-visible tests", and to "reproduce a representative result and a failure in the playable build,
let the designer take over, then keep the failure as a regression case. The designer judges fun."

## Purpose and scope

An agent asks whether a change is better and gets numbers with their uncertainty from the game's own rules,
run many times with no window. For any number it can open the run behind it in the playable game, hand the
controls to the designer just before the failure, and keep the failure as a test.

**Consumers.** Agents and designers. `PLAY-REVIEW`, which shows a balance report (its WP6). `BENCHMARKS`,
which measures throughput. `DYNAMICS-3D`, whose workshop it stresses (WP9 here).

**What exists.** A game's rules run with no window and step identically everywhere
([the rules profile](../SIM-2D/DESIGN.md#mechanisms)). [Game tests](../../sdk/testing.md) step a game, press
its controls and read its world. A shared [setting](../GLOSSARY.md#setting) is world state a rule reads.
Recordings replay. `SESSION` runs several seats.

**Commissioned.** A new crate, `thrum-playtest`, with no GPU, audio-device or network-host dependency, a
small course game in the proving ground, and this module's folder in the tool.

**Not built:**

- **No genre rule in the engine.** Win conditions, metrics and what counts as failure are the game's. The
  fixtures that show reuse (an economy, a puzzle, a loadout, a lap) are games in the proving ground.
- **No judgement of fun.** The report gives numbers and playable links.
- **No model in the runtime.** A visual player's inference runs outside the game, and a recorded action
  path replays offline.
- **No privileged read by a player-visible test.** A visual player gets submitted images and ordinary
  controls.

## Mechanisms

### 1. A scenario and a trial (WP1)

A **scenario** is everything that decides a run: the game's rule-set identity, a seed, a start state, an
input plan or a player, parameter values, and a stop condition. Parameters are the game's shared settings,
so a sweep needs no recompile. A **trial** is one run of a scenario. Its result is keyed by the scenario,
so the order trials run in and the number of workers cannot change any result.

A trial ends one of two ways, kept apart everywhere:

- **An outcome**: the game's own metrics at the stop condition. A run that reaches the tick limit without
  meeting its goal is an outcome, such as a ship that never settles.
- **An infrastructure failure**: a worker that was killed or timed out. It is reported with its scenario,
  left out of every statistic and can be run again.

Workers are processes of the game's headless build, each given scenarios and returning compact results: a
digest, the metrics, the ticks run. Rendering, device audio and network hosts are not in that build's
dependency tree.

### The course

The first fixture is a game in the proving ground, `examples/helm-course`, beside the stock 2D starter's
ship, which moves directly with input and stays as the displacement control. The course's ship has
inertia and drag, and a lateral gust on ticks 7 to 10 whose sign and strength come from the seed, with one
seed class that has no wind. It starts at x = 0, steers right for six ticks, releases, and is observed to
tick 120. The target is x = 1, and the baseline visibly crosses it by tick 12. **Overshoot** is the
positive part of peak x minus 1. **Settling** starts at the first of ten consecutive ticks within 0.05 of
the target. These are the sample game's values and no engine crate knows them.

### 2. Comparing variants (WP2)

A sweep runs each variant on the same seeds. The report gives, for each metric and variant, the
distribution, the paired difference from the baseline seed by seed with its uncertainty and the method
used, the sample count and the failures. It never orders two variants whose difference includes zero. A
compact result is kept for every trial and a full trace only for the runs someone will open: the median,
the worst failure and an outlier.

### 3. Opening a run (WP3)

Any trial can be opened in the playable build through [a marker](../PLAY-REVIEW/DESIGN.md#2-a-marker-wp2):
the digest is checked just before the failure, the designer takes control on a new branch of the run, and
the original becomes a regression test in the game's own test folder. Rules that no longer match the trial
are named, and nothing is replayed under them.

### 4. Players (WP4 to WP8)

| Player | Reads | For |
|---|---|---|
| Scripted, random and hesitant | Ordinary controls | A missed jump, reduced to the shortest input that still fails; coverage by checkpoint |
| Goal-directed walker | The world, as a privileged probe | Reachable, visited, attempted and blocked areas, each counted only when the real controller got there |
| Strategy search | The game's metrics | A dominant strategy under a fixed budget, held out on seeds it never saw |
| Seats in a match | `SESSION`'s host | Spawn advantage, corrections and confirmed outcomes under delay, loss and reconnect |
| Visual | Submitted images only | Whether a prompt or objective can be found by looking |

## Range and proof

The course gives known answers: a no-wind run that settles, a gust that never does, and one deliberately
impossible course. Determinism is proved by running the same scenarios in reverse order and on 1, 2 and 8
workers. Statistics are proved on synthetic outcomes whose true difference is known. Throughput is a
record `BENCHMARKS` takes, with hardware, work per tick and worker count named, and no target.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **Scenarios and trials** | A game's tests, agents through the tool, `BENCHMARKS` | Mechanism 1 |
| **Sweep reports** | Agents, `PLAY-REVIEW` | Mechanism 2 |
| **The course** | `PLAY-REVIEW`, `BENCHMARKS` | The fixture, with its tick 12 and its metrics |

**Used.** `GAME-SDK`'s headless build, tests, settings, recordings and command table. `SIM-2D`'s seeded
draws. `PLAY-REVIEW`'s takes and markers from WP3. `SESSION`, `NAVIGATION` and `DYNAMICS-3D` for later
players. This module's files in the tool are `tools/thrum-cli/src/playtest/`. No contract's text changes.

## Risks

- **A metric defined in the engine** would make every game's balance the engine's opinion. The ask on WP1
  guards it.
- **A worker count that changes a result** means shared state between trials. The reversed and re-split
  runs catch it.
- **Sweeps that outgrow the Mac while builders share it.** Throughput is recorded under load and a sweep's
  size is the caller's.

## Proof and builder handoff

Register the crate and the course in `.config/architecture.toml`. Keep every assertion on the smallest
sweep that shows it. Write each landing's ledger line by
[the five rules](../../design/MATURITY.md#what-a-landing-writes).

## Open questions

None for the owner.
