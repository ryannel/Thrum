# PLAYTEST: a game played thousands of times with no window, and the result a designer can open

20 December 2026. [Plan](PLAN.md) · [done-when file](DONE.json) · [log](LOG.md) ·
[module list](../ARCHITECTURE.md#track-15-creative-development-and-first-class-3d-physics) ·
[the brief](../../design/NEXT-GOAL-CREATIVE-DEVELOPMENT.md#balance-and-autonomous-playtests), whose labels
P1 to P8 and H26 the work packages carry. C02, C03, C10 and C12 in [CONTRACTS](../../design/CONTRACTS.md)
bind it.

## The request

The owner, in chat on 20 December 2026, on making Thrum AI native: "Getting feedback both in a playable game
but also in terms of balance simulations and simulated play tests, etc." The vision and scope document asks
under [decision 10](../VISION.md#creative-development-after-v1) to "compare balance variants on paired
seeds and inputs with the game's rules headless", to "record outcomes, uncertainty, costs and failures",
to "explore uncovered routes and game states with scripted and goal-directed players", to "separate privileged probes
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

**Commissioned.** A new crate, `thrum-playtest`, with no GPU, audio-device or network-host dependency,
small proving-ground games (`examples/helm-course` and `examples/ledge-course`), and this module's
folder in the tool.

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

The worker loads the supplied start and settings before the first step. For a fixed input plan it
delivers the specified actions at their ticks through the game's ordinary controls, including releases.
It stops at the game's stop condition or the tick limit, whichever comes first.

A trial ends one of two ways, kept apart everywhere:

- **An outcome**: the game's own metrics at the stop condition. A run that reaches the tick limit without
  meeting its goal is an outcome, such as a ship that never settles.
- **An infrastructure failure**: a worker that was killed or timed out. It is reported with its scenario
  and supplies no metrics. The scenario can be run again.

Workers are processes of the game's headless build, each given scenarios and returning compact results: a
digest, the metrics, the ticks run. Rendering, device audio and network hosts are not in that build's
dependency tree.

### The course

The first fixture is a game in the proving ground, `examples/helm-course`, beside the stock 2D starter's
ship, which moves directly with input and stays as the displacement control. The course's ship has
inertia and drag, and a lateral gust on ticks 7 to 10 whose sign and strength come from the seed, with one
seed class that has no wind. The reference scenario starts at x = 0, steers right for six ticks, releases,
and runs to tick 120. The target is x = 1, and the baseline visibly crosses it by tick 12. **Overshoot** is the
positive part of peak x minus 1. **Settling** starts at the first of ten consecutive ticks within 0.05 of
the target. These are the sample game's values and no engine crate knows them.

### 2. Comparing settings (WP2)

For each seed the sweep holds the rules, start, input plan and stop condition fixed. Only the steering
setting varies. Each ship receives the same planned actions through the ticks it shares with the others,
even if one stops early. Adaptive players (WP6) can respond differently to the same seed. Report their
comparisons separately with the policy versions and actions.

The report counts outcomes, shows how many missed the goal and lists infrastructure failures separately.
Each setting's distribution uses all its observed values for that metric. Match by seed within the
sweep and subtract baseline from candidate only where both supply that metric. A ship that never
settles contributes overshoot but no settling tick. A failed worker contributes neither. Report the
pair count, mean difference and interval calculated from those same differences, with the method named.
Zero pairs give no mean. With fewer than two pairs, or too few for the method, mark uncertainty
unavailable. Give no ranking when the interval is unavailable or includes zero.

The sweep records requested trials, outcomes (including misses), infrastructure failures and total
ticks run by completed trials alongside its results. Count each scenario once. Work lost with a worker
is unknown. Keep a compact result per trial and full traces only for the median, worst failure in play
and farthest outlier per setting.

#### Mixed outcomes for the report

| Seed | Baseline settling tick | Candidate settling tick | Baseline overshoot | Candidate overshoot |
|---|---|---|---|---|
| A | 10 | Never | 0.1 | 0.2 |
| B | 20 | 21 | 0.2 | 0.3 |
| C | Never | 50 | 0.3 | 0.4 |
| D | 90 | Worker killed | 0.8 | Worker killed |

Only B pairs for settling, giving +1 tick with insufficient pairs for an interval. A, B and C pair
for overshoot, giving +0.1 with a zero-width interval. D still counts in both baseline distributions.

### 3. Opening a run (WP3)

The report identifies each choice by the shared setting's name and value in the scenario. Opening a
completed trial carries that name and value into the [take](../GLOSSARY.md#take) under the original
build. Three values under one source revision require no separate [source variants](../GLOSSARY.md#variant).

Any completed trial from a sweep — whether one of the retained full traces (the median run, the worst
failure in play, the farthest outlier) or a compact trial result reconstructed from its scenario — can
be opened in the playable build through [a marker](../PLAY-REVIEW/DESIGN.md#2-a-marker-wp2). An
infrastructure failure produced no outcome and is refused by name. Before replaying or stepping, the
tool checks the trial's `rule_set` identity against the game's current rule-set identity; rules that no
longer match the trial are refused with both rule-set identities named, and nothing is replayed under
them.

Opening a failing trial at a tick just before the failure verifies that the playable build's committed
world digest matches the headless trial's digest at that tick. From that paused state the designer or
agent applies ordinary controls on a new branch of play without altering the original trial result, its
retained take or its marker. Turning the original failure into a regression case writes the reproducible
scenario or SDK [recording](../../sdk/saves.md#record-a-run-and-replay-it) and a `#[test]` into the
game's own `tests/` folder, with no second recording format: under the unfixed rules that test
reproduces the failing run and fails the game's goal assertion, and once a fix makes that scenario meet
the goal, the unmodified test passes `cargo test`.

### 4. Players (WP4 to WP8)

| Player | Reads | For |
|---|---|---|
| Scripted, random and hesitant | Ordinary controls | A missed jump, reduced to the shortest input that still fails; coverage by checkpoint |
| Goal-directed walker | The world, as a privileged probe | Reachable, visited, attempted and blocked areas, each counted only when the real controller got there |
| Strategy search | The game's metrics | A dominant strategy under a fixed budget, held out on seeds it never saw |
| Seats in a match | `SESSION`'s host | Spawn advantage, corrections and confirmed outcomes under delay, loss and reconnect |
| Visual | Submitted images only | Whether a prompt or objective can be found by looking |

#### Ordinary-control players, input reduction and checkpoint coverage (WP4)

Scripted, random and hesitant players drive the game through ordinary controls alone and read no world
state, collision or internal game data, keeping player-input exploration apart from privileged probes
(WP5):

- A **scripted player** delivers an authored sequence of timed control actions.
- A **random player** draws control actions and durations over the game's declared control alphabet
  from a deterministic stream keyed solely by the scenario and player seeds.
- A **hesitant player** perturbs a base action plan or generates control inputs under explicit,
  parameterized hesitation rules — such as reaction delay in ticks, shortened hold duration (early
  release), and brief movement pauses before an action — keyed deterministically by seed. Because
  random and hesitant runs are synthetic control models rather than human playtesters, every cohort and
  coverage report labels their configured parameters explicitly as synthetic assumptions about
  inexperienced play.

When a trial satisfies a caller-supplied **failure predicate** that identifies a specific failure (such
as missing a particular jump after clearing an earlier checkpoint, rather than any non-win), the
**input reducer** first shortens `max_ticks` to the earliest tick at which that predicate holds, then
runs delta debugging (`ddmin`) over the action events within a caller-supplied trial budget. Each
candidate is run deterministically through the game's rules and kept only if the same failure predicate
still holds. Reduction yields a sequence that reproduces that exact failure at its earliest failing tick
(one tick earlier has not yet triggered it) and is 1-minimal on action events (deleting any single
remaining event no longer triggers that failure, unless the trial budget ran out first, in which case
the report marks budget exhaustion and retains the shortest verified failure found), alongside the
reduction trials and ticks spent.

For **checkpoint coverage**, the game declares its ordered or named checkpoints and reports in each
completed trial's outcome which checkpoints were reached. The coverage report lists every declared
checkpoint — including checkpoints reached by zero trials — with reached count, share of completed
outcomes and drop-off before the next checkpoint, per player cohort and overall, keeping infrastructure
failures separate from outcomes and recording requested trials, completed ticks and each synthetic
cohort's labelled assumptions.

#### The platformer course

The second fixture is a 2D platformer in the proving ground, `examples/ledge-course`, built on the
portable rules profile with horizontal run, gravity, variable jump height (early release cuts upward
velocity), coyote time, ordered checkpoints across gaps, gap hazards that identify which jump was
missed, and an upper checkpoint unreached by the baseline cohorts. A scripted run clears the main route
to the finish; seeded random and hesitant runs reproduce a missed jump after the first checkpoint.
All platformer rules, controls, checkpoints and failure predicates stay in `examples/ledge-course`,
and its headless worker build links no renderer, GPU, audio-device or network-host package.

## Range and proof

The course gives known answers: a no-wind run that settles, a gust that never does, and one deliberately
impossible course. Determinism is proved by running the same scenarios in reverse order and on 1, 2 and 8
workers. Direct game steps check a changed start and a changed plan independently. Synthetic outcomes
check the paired statistics. A 2,100-trial sweep checks coverage and tick totals. WP3 opens a
non-default steering setting's median run, worst missed-goal failure and a compact-only completed trial
in the playable build (`mac-metal` offscreen) on an isolated scratch copy of `examples/helm-course`,
checks refusal of an infrastructure failure and of mismatched rule sets, verifies the pre-failure
digest and branched takeover without mutating the original take or marker, and checks that the exported
regression test in `tests/` fails before a fix and passes after one while `helm-course`'s headless
worker tree stays clean. WP4 proves synthetic reducer and zero-visit checkpoint-coverage edge cases in
`thrum-playtest`, 48-seed determinism across orders and 1, 2 and 8 workers on `examples/ledge-course`,
earliest-tick and 1-minimal reduction of a noisy missed-jump trace, labelled inexperienced-play
assumptions, and `ledge-course`'s headless worker dependency tree. Throughput is a record `BENCHMARKS`
takes, with hardware, work per tick and worker count named, and no target.

## Interfaces

**Provided.**

| Interface | To | What it is |
|---|---|---|
| **Scenarios and trials** | A game's tests, agents through the tool, `BENCHMARKS` | Mechanism 1 |
| **Sweep reports** | Agents, `PLAY-REVIEW` | Mechanism 2 |
| **Playable trial opening and regression export** | Designers, agents, `PLAY-REVIEW` | Mechanism 3, through the crate and `tools/thrum-cli/src/playtest/` |
| **Control players, input reduction and checkpoint coverage** | A game's tests, agents, WP5 | Mechanism 4 (WP4) |
| **The course and the platformer course** | `PLAY-REVIEW`, `BENCHMARKS`, `PLAYTEST` | `examples/helm-course` (tick 12 and its metrics) and `examples/ledge-course` (checkpoints and missed jumps) |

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
