# Numbers, time and space

A rule must give the same answer on every machine: on the Mac, in Chrome, on an iPhone and on a
Linux host, in a test and in a replay. That is what lets a recording replay exactly and lets the
players of a match step one world each without sending it to each other. So rules count with the
SDK's portable numbers, measure time on the game's clock, and keep their lists in world data. This
chapter teaches those types. `thrum check` refuses rules that reach for anything else, as
[Play the same game alone or together](multiplayer.md) explains.

## Count with `Num`

`Num` is the number a rule uses for anything with a fraction: positions, speeds, health that drains
smoothly. It is a binary32 number whose every operation rounds the same way on every machine. Write an
authored constant with `num`, which rounds it once. A whole number or a decimal beside a `Num` needs no
`num` around it: `speed * 2`, `1 - speed` and `0.5 * speed` are all `Num`s.

A rule never computes with `f32` or `f64`: `thrum check` refuses float arithmetic in a rule. Decimals
are still welcome in a rule, written beside a `Num`, as a `Num` with `num(0.5)` or as a time with
`seconds(1.5)`, and so is a sum of nothing but written numbers, such as `num(5.0 / 7.0)`. Frame
functions, which only show the world and never change it, compute with `f32`.

```rust
use thrum::prelude::*;

const GRAVITY: Num = num(-30.0);
const JUMP: Num = num(12.5);

#[derive(Component)]
struct Fall {
    speed: Num,
}

fn fall(body: &mut Transform2d, fall: &mut Fall, tick: Tick) {
    fall.speed = (fall.speed + GRAVITY * tick.dt()).max(-40);
    body.position.y += fall.speed * tick.dt();
    if body.position.y < 0 {
        body.position.y = Num::ZERO;
        fall.speed = JUMP;
    }
}

fn halfway(start: Num, end: Num) -> Num {
    start.lerp(end, num(0.5)).round()
}
```

Notice:

- Arithmetic takes anything that becomes a `Num` on the right of one, and a written number or an `i32` on
  the left too: `fall.speed.max(-40)`, `3 - fall.speed`, `fall.speed *= 0.5` and `body.position.y < 0`.
  Any other count, such as a `u32`, goes on the right: `speed * count`.
- A sum needs a `Num` in each step. In `for row in 0..5`, `row * 0.5` is a whole number times a decimal,
  which Rust refuses: write `row * num(0.5)`.
- `speeds.sum::<Num>()` adds an iterator of `Num`s up, and `Vec2` and `Vec3` add up the same way.
- `sqrt`, `abs`, `floor`, `ceil`, `round`, `min`, `max`, `clamp`, `lerp`, `sign` and `powi` are the
  portable operations. There is no `sin` or `cos` on `Num`; turn an `Angle` instead (below).
- `to_i32` drops the fraction when you need a count or an index.
- A rule may not use `f32` or `f64` arithmetic, and world data cannot hold them: a component with an
  `f32` field does not derive. Frame functions draw with `f32` freely, since only one screen sees them.
  When a frame function reads a rule's `Num`, `Vec2` or `Vec3`, call `.f32()` on it (`thrum check`
  refuses `.f32()` inside rules, which keep a `Num`).

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Pulse {
    scale: Num,
    offset: Vec2,
}

fn draw_pulse(pulses: Query<'_, (&Pose2d, &Pulse)>, mut draw: Draw2d<'_>) {
    for (pose, pulse) in &pulses {
        let [dx, dy] = pulse.offset.f32();
        let at = vec2(pose.position[0] + dx, pose.position[1] + dy);
        let _ = draw.sprite(SpriteAsset::new("marks/ring"), at).scale(pulse.scale.f32());
    }
}
```

## Place things with `Vec2`

`Vec2` is two `Num` coordinates, `x` to the right and `y` up. Make one with `vec2`, which takes whole
numbers, `Num` or, in a frame function, `f32`, or as a constant with `Vec2::lit`.

```rust
use thrum::prelude::*;

const SPAWN: Vec2 = Vec2::lit(0.0, 2.5);

#[derive(Component)]
struct Chase {
    speed: Num,
}

fn chase(at: &mut Transform2d, chase: &Chase, tick: Tick) {
    let toward = (SPAWN - at.position).normalized_or_zero();
    let step = toward * (chase.speed * tick.dt());
    if at.position.distance(SPAWN) > 1 {
        at.position += step.clamp_length(num(0.5));
    }
}

fn spread(index: u32) -> Vec2 {
    vec2(Num::from(index) * num(1.5) - 3, 0)
}
```

Notice:

- `+`, `-`, `+=` and `-=` work between vectors, and `*`, `/`, `*=` and `/=` scale by a number,
  which may stand first: `2 * step`.
- `length`, `length_squared`, `distance`, `dot`, `normalized_or_zero`, `clamp_length`, `lerp`
  and `clamp_to` (inside a `Rect`) cover most movement. `normalized_or_zero` returns zero for a zero
  vector, so a standing chaser never divides by zero.

## Turn with `Angle`

An `Angle` counts in turns: one turn is a full circle, and an angle always lies within one turn. Make one
with `Angle::degrees` or `Angle::turns`. An angle turns anticlockwise from the `x` axis.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Turret {
    aim: Angle,
}

fn track(turret: &mut Turret, at: &Transform2d, tick: Tick) {
    let target = vec2(4, 3);
    let wanted = Angle::of(target - at.position);
    // Turn at most a quarter turn a second.
    let most = Angle::degrees(90) * tick.dt();
    turret.aim = turret.aim.toward(wanted, most);
}

fn muzzle(turret: &Turret, at: &Transform2d) -> Vec2 {
    at.position + turret.aim.direction() * num(0.8)
}

fn side(turret: &Turret) -> Vec2 {
    Angle::degrees(90).rotate(turret.aim.direction())
}
```

Notice:

- `Angle::of` reads the direction of a vector, `direction` gives the unit vector back, and `rotate`
  turns any vector.
- `toward` takes the shorter way round and never turns further than its limit.
- `sin` and `cos` are on the angle: `Angle::degrees(30).sin()`. `Angle::between` gives the turn from one
  direction to another.

## Move, turn and size an entity with `Transform2d`

`Transform2d` holds an entity's `position`, its `turn` and its uniform `scale`. A child's transform is
relative to its parent's. Build one with `Transform2d::at`, `turned` and `scaled`.

```rust
use thrum::prelude::*;

fn crate_box() -> impl Spawn {
    (
        Transform2d::at(3, 0).turned(Angle::degrees(45)).scaled(num(1.5)),
        Shape2d::rect(1.0, 1.0),
    )
}

fn spin(at: &mut Transform2d, tick: Tick) {
    at.turn += Angle::turns(num(0.25)) * tick.dt();
}

fn portal(at: &mut Transform2d) {
    if at.position.x > 20 {
        at.teleport(vec2(-20, at.position.y));
    }
}
```

Notice:

- Assigning `position` moves an entity smoothly from where it was drawn last tick. `teleport` moves it
  with a cut, so the picture jumps instead of sliding across the screen.
- `Transform2d::ORIGIN` is the unturned origin at scale one.

## Measure time with `Tick` and `Seconds`

A rule asks for `Tick` to learn the game's time. The game steps a fixed number of ticks a second, 60
unless the game sets `tick_rate`, and `tick.dt()` is the length of one tick as a `Num`. `Seconds` is a
duration counted in whole nanoseconds; make one with `seconds`, which takes an `i32` or an `f64` number
of seconds, or as a constant with `Seconds::lit`.

```rust
use thrum::prelude::*;

const WAVE_GAP: Seconds = Seconds::lit(4.5);

#[derive(Resource, Default)]
struct Waves {
    count: u32,
    next: TickNumber,
}

fn waves(mut waves: ResMut<'_, Waves>, tick: Tick) {
    if tick.reached(waves.next) {
        waves.count += 1;
        waves.next = tick.after(WAVE_GAP);
    }
    if tick.every(seconds(1)) {
        // Once a second, counted from the scene's entry.
    }
}

fn share(tick: Tick) -> Num {
    tick.in_scene() / seconds(60)
}
```

Notice:

- `tick.number()` is a `TickNumber`, a point on the game's clock. `tick.after(wait)` gives the first tick
  at or after a wait, and `tick.reached(deadline)` tells you when it has come.
- `tick.seconds()`, `tick.in_scene()` and `tick.in_phase()` are elapsed `Seconds`. Dividing two
  durations gives a `Num`, and `seconds.num()` turns one into a number of seconds.
- `Tick::test(n)` makes the tick `n` at 60 Hz, for calling a rule by hand in a test.

## Wait with `Timer` and `Cooldown`

Most waits are one of two shapes. A `Timer` is a deadline you set and clear, such as a shot's lifetime
or a respawn delay. A `Cooldown` is a gate you take at most once a wait, such as a gun's rate of fire.
Both are world data, so they belong in components and survive a save and a replay.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Gun {
    fire: Cooldown,
    reload: Timer,
    shots: u32,
}

fn trigger(gun: &mut Gun, tick: Tick) {
    if gun.reload.running(tick) {
        return;
    }
    if gun.reload.finished(tick) {
        gun.reload.clear();
        gun.shots = 6;
    }
    if gun.shots > 0 && gun.fire.take(tick, seconds(0.25)) {
        gun.shots -= 1;
        if gun.shots == 0 {
            gun.reload.start(tick, seconds(2));
        }
    }
}

fn reload_bar(gun: &Gun, tick: Tick) -> Num {
    gun.reload.fraction(tick)
}

fn new_gun(tick: Tick) -> Gun {
    Gun { fire: Cooldown::ready_after(tick, seconds(1)), reload: Timer::IDLE, shots: 6 }
}
```

Notice:

- `Timer::after(tick, wait)` and `timer.start(tick, wait)` set a deadline; `Timer::IDLE` has none.
  `running`, `finished`, `left` and `fraction` read it.
- `cooldown.take(tick, every)` returns true and starts the next wait only when the gate is ready.
  `Cooldown::READY` can be taken at once; `ready_after` waits first. `left` and `fraction` drive a
  cooldown ring on screen.

## Read and resume a phase's clock

A phase that `lasts` a time keeps its own clock. A rule reads it from `Phase` as a `PhaseClock`: the
elapsed `time()` and, when the phase has an end, the time `left()`. A `PhaseClock` is world data, so a
save can keep it, and a scene-enter rule can resume the phase from it with `PhaseMut::resume`.

```rust
use thrum::prelude::*;

#[derive(Phase)]
enum Round {
    Fight,
    Rest,
}

#[derive(Resource, Default)]
struct Kept {
    clock: Option<PhaseClock>,
}

fn arena(scene: &mut Scene) {
    scene.resource(Kept::default());
    scene.on_enter(resume);
    scene.phases(Round::Fight);
    scene.phase(Round::Fight).rules(remember).lasts(seconds(30)).then(Round::Rest);
    scene.phase(Round::Rest).lasts(seconds(5)).then(Round::Fight);
}

fn remember(phase: Phase<'_, Round>, mut kept: ResMut<'_, Kept>) {
    let clock = phase.clock();
    if clock.left().is_some_and(|left| left < seconds(10)) {
        // The last ten seconds of the fight.
    }
    kept.clock = Some(clock);
}

fn resume(mut phase: PhaseMut<'_, Round>, kept: Res<'_, Kept>) {
    if let Some(clock) = kept.clock {
        phase.resume(Round::Fight, clock);
    }
}

fn halfway() -> PhaseClock {
    PhaseClock::at(seconds(15)).ending_in(seconds(15))
}
```

`PhaseClock::at` and `ending_in` make a clock by hand, for a test or a level that starts part way
through a phase.

## Keep a list in world data with `List`

World data has a fixed size, so a resource cannot hold a `Vec`. A `List<T, N>` is an ordered list of
up to `N` values that can. `push` and `insert` return false when the list is full rather than growing.

```rust
use thrum::prelude::*;

#[derive(Resource, Default)]
struct Trail {
    points: List<Vec2, 8>,
}

#[derive(Component)]
struct Leader;

fn record(mut trail: ResMut<'_, Trail>, leader: Query<'_, &Transform2d, With<Leader>>, tick: Tick) {
    let Some(at) = leader.iter().next() else { return };
    if tick.every(seconds(0.1)) {
        if trail.points.is_full() {
            trail.points.remove(0);
        }
        trail.points.push(at.position);
    }
}

fn near_start(mut trail: ResMut<'_, Trail>) {
    trail.points.retain(|point| point.length() < 10);
}
```

Notice:

- A `List` reads like a slice: index it, iterate it, `len`, `is_empty`, `pop`, `clear`, `retain`.
- Choose `N` for the most the game ever needs. A fixed array `[T; N]` and `Option<T>` are world data
  too.
- A `List` can be kept in a resource, a scene, content or a save. Components must be `Copy`, which a
  `List` is not, so give a component a fixed array instead.

Spatial questions, such as the nearest enemy or what a moving body hit, are answered by the level's
space, taught in [Levels and character moves in 2D](levels.md).

[How do I](howto.md)
