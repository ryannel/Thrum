# Make a person walk

A `Figure` is a model with legs that walks by itself. Your rule moves the entity, as
[levels in 3D](levels3d.md) teaches, and the figure works out the steps: which foot goes where, when to
break into a run, how to lean into a turn and how to stop. `thrum new island --template 3d`
starts with one, so take that when you begin a game.

Put a rigged glTF with an idle and a walk in `assets/`, here `person.glb`, and give the entity a
`Figure` beside its `Model`:

```rust
use thrum::prelude::*;

mod art;

const GROUND: Layer = Layer::new("ground");
const PEOPLE: Layer = Layer::new("people");

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK)]
    look: Aim,
    #[bind(Key::Space, Pad::SOUTH)]
    jump: Button,
}

#[derive(Component, Default)]
struct Walker {
    velocity: Vec3,
    on_floor: bool,
}

fn yard(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.camera(Camera3d::orbiting_my_character().look(Walk::LOOK).distance(4.0).height(1.6));
    scene.players().spawn(hero).control(walk);
}

fn hero(joined: Joined) -> impl Spawn {
    let body = Collider3d::capsule(0.35, 1.7).standing().on(PEOPLE);
    let at = Transform3d::at(joined.player.index(), 0, 6);
    (at, body, Walker::default(), Model::new(art::PERSON), Figure::new().on(GROUND))
}

fn walk(
    at: &mut Transform3d,
    walker: &mut Walker,
    shape: &Collider3d,
    walk: &Walk,
    level: Level3d,
    tick: Tick,
) {
    let go = walk.look.walk(walk.go);
    if go != Vec3::ZERO {
        at.face(go);
    }
    let run = vec3(walker.velocity.x, 0, walker.velocity.z);
    let mut velocity = run + (go * 5 - run).clamp_length(tick.dt() * 25);
    velocity.y = walker.velocity.y - tick.dt() * 20;
    if walk.jump.pressed && walker.on_floor {
        velocity.y = num(7.0);
    }
    let moved = level.move_shape(at.position, shape, velocity * tick.dt()).on(GROUND);
    walker.velocity = moved.slide(velocity);
    walker.on_floor = moved.on_floor();
    at.follow(&moved);
}
```

The walking rule says nothing to the figure. It sees where the body went and what is under it.

- **You set the speed and the figure takes the steps.** A body held back by a wall does not walk on
  the spot.
- **Give it weight in the rule.** `clamp_length(tick.dt() * 25)` lets the speed change by 25 metres a
  second each second. A body that goes from nothing to full speed in one tick looks light.
- **Turn it as sharply as you like.** After `at.face(go)` the rules see the new direction at once,
  and the picture turns as fast as a person could.
- **Face it elsewhere to have it aim.** Leave `at.face(go)` out, or face what it aims at, and it steps
  sideways and walks backwards.
- **The picture never moves the body.** A clip that travels is played on the spot. So a figure moves
  the same in a match, in a replay and in a test, and none of its steps are saved or sent.
- **Say what it stands on.** `Figure::new()` stands on the level and on every entity's collider except
  sensors and other figures. `.on((GROUND, BRIDGE))` names up to four layers instead.
- **Have a crowd if you want one.** A figure costs about 15 microseconds a picture on an M3 Max, and 200 of
  them 3 milliseconds. In Chrome it is about twice that. A [cloak](cloth.md) costs more than ten figures.
- **Change its size while it stands.** A new `scale` on the entity, or a new `Figure`, starts the body
  again from its idle. One that grows at every tick glides with its legs still.

## Jump, ride and climb

Your rule sends the body up, and the figure plays the clips for leaving the ground, falling and
landing. If the model has none of them, it tucks its legs up, and its knees give as it lands.

On a lift or a deck, a figure stands still and only what it walks over the deck counts as walking. Your rule
still has to carry the body along, as [levels in 3D](levels3d.md) shows.

A rule that has it on a ladder, a wall or a rope says so with `climbing`. The figure then plays its climb at
the pace the body goes up or down, and looks for no ground:

```rust
use thrum::prelude::*;

const RUNGS: Layer = Layer::new("rungs");

fn climb(space: Space3d, mut climbers: Query<(&mut Transform3d, &mut Figure)>, tick: Tick) {
    for (at, figure) in &mut climbers {
        figure.climbing = space.within(at.position, 0.6).on(RUNGS).any();
        if figure.climbing {
            at.position.y += tick.dt() * num(1.2);
        }
    }
}
```

Its hands and feet follow the clip and do not find the rungs. Set your rungs as far apart as the clip
reaches; the template's person climbs 0.6 metres in one round of hers. For a model on two legs without a
climb, the tool writes one, hand over hand, that goes up by 0.6 of the leg's length in a round.

[Waving, crouching, carrying, aiming and falling](acting.md) have a chapter of their own. While a rule or a frame
function [plays a clip](models.md#play-a-clip) on the model, that clip has the whole body; `model.rest()`
gives the legs back.

A mesh called Cloak in the figure's model [swings as it walks](cloth.md).

## Name the clips

A clip that repeats a way of going, such as a walk or a trot, is called a gait. The tool finds what the
figure walks with by name:

| It becomes | Names it knows |
|---|---|
| Standing | `Idle` |
| A gait | `Walk`, `Jog`, `Run`, `Sprint`, `Trot`, `Canter`, `Gallop`, each also with `Fwd` |
| A gait backwards | The same with `Back`, `Backward` or `Backwards`. Without one it plays its walk in reverse. |
| Leaving the ground | `Jump_Start` |
| Falling | `Fall`, `Falling`, `Jump_Loop`, `Jump_Idle` |
| Landing | `Land`, `Landing`, `Jump_Land`, `Jump_End` |
| Climbing | `Climb`, `Climbing` |
| [A stance](acting.md#wave-crouch-and-roll) | An idle and a gait that share another word: `Crouch_Idle` and `Crouch_Walk` |

`Walking` counts as `Walk`. Capitals, `_Loop`, and an exporter's prefix such as `Armature|` do not
matter. Of `Walk_A` and `Walk_B` it takes the first by letter. Any other word makes a clip of its own:
`Walk_Formal` is not the walk. An idle and one gait are enough near that gait's own speed. Between gaits the
figure takes longer or shorter steps, and takes them faster or slower. A walk alone does not carry a run of
5 metres a second.

The tool finds the legs by their bones, and the front of the model by the way its planted feet sweep, so
the file may face any way. `art::person::RUN.pace()` is a gait's own speed in metres a second, so a rule
can move as fast as the clip was made for:

```rust
use thrum::prelude::*;

mod art;

fn top_speed(hurt: bool) -> Num {
    if hurt { art::person::WALK.pace() } else { art::person::RUN.pace() }
}
```

A model that cannot walk stands still, and [T0624](errors.md) says once what it lacks.

`thrum figure person` prints what the tool found, and `thrum figure` does so for every model that walks:

```text
person: 19 joints, 2 legs (thigh_l > shin_l > foot_l, thigh_r > shin_r > foot_r), neck and head neck, head
clip        used as  seconds  speed    feet slide  note
Idle        idle     4.00     -        0 mm
Walk        gait     1.02     1.4 m/s  43 mm       foot_l slides at 0.49-0.66 s: it moves off before it lifts
Run         gait     0.62     5.0 m/s  25 mm       foot_r slides at 0.46-0.52 s: it moves off before it lifts
Jump_Start  jump     0.50     -        -
```

`feet slide` is how far a foot moves over the ground in the file itself while it is down. The figure holds
each foot by its heel and its ball, so a few centimetres do not show.

## Say which clip is which

When the names say something else, write `person.figure.ron` beside `person.glb`. Leave out what the names
already say:

```ron
Figure(
    idle: "Breathing",
    gaits: ["Stroll", "Hurry", "Dash"],
    back: "Retreat",
    jump: "Leap",
    fall: "Airborne",
    land: "Touchdown",
    climb: "Ladder",
    stances: { "SNEAKING": (idle: "Lurk", gaits: ["Creep"]) },
    sockets: { "BACK": "spine_03" },
)
```

`stances` name ways to stand and go, and `sockets` name bones that carry things. Both become constants of the model:
`art::person::SNEAKING` and `art::person::BACK`, for [people who act](acting.md).

A name that no clip or bone has is [T0625](errors.md), with its line.

## Borrow motion from another file

Many packs keep their characters in some files and the motion in others. Name the files of motion, from the
folder the `.figure.ron` is in:

```ron
Figure(motion: ["../motion/General.glb", "../motion/Movement.glb"], clips: ["PickUp"])
```

The figure takes from them the clips it walks with. `clips` lists what to ship besides, for a rule to play.
A file named under `motion` is not made into a model of its own. One that holds motion alone and that no
figure names stops `thrum check`, which says where to name it.

Both files need the same skeleton: the same bones' names, hanging from the same bones and resting in the same
pose. The two people may differ in size. With another skeleton the check stops with T0625 and the
first bones that differ.

## Write the motion yourself

A model that comes with clips needs nothing more. With no motion at all, start from the `3d`
template: `assets/person.py` writes the whole person, body and clips, and needs only Python. Its gaits
are a few numbers:

```python
WALK = Gait(seconds=1.02, stride=1.45, on_ground=0.62, lift=0.10, lean=3, arm_swing=24, bounce=0.035)
```

Change a number, run `python3 assets/person.py`, and the running game shows the new walk.

## Test that it never skates

`game.screen().figure(entity)` reads how the last picture had the figure, with no window:

```rust
use thrum::{TestGame, prelude::*};

fn walks_a_second(game: &mut TestGame, hero: Entity) -> Result {
    for _ in 0..60 {
        game.step()?;
        game.screen().picture(true)?;
        let look = game.screen().figure(hero).expect("the hero walks");
        assert!(look.planted().all(|foot| foot.slide < 0.01 && foot.gap.abs() < 0.02), "{look:?}");
    }
    Ok(())
}
```

Call it after each `game.steer(Walk::GO, vec2(0, 1))`, with a few hard turns and a stop among them. A
`FigureLook` has the `clip` that plays, the `speed` over the ground, the way the picture has the body
`facing`, whether it is `in_air`, and its `feet`. `planted()` gives the feet that are down. Each
`FootLook` says whether it is `planted`, its `place` in the world, how far it has made a `slide` since
it came down and the `gap` between it and the ground, in metres.

## When a step looks wrong

`thrum mcp` finds the bad one. Its `figure` tool with `worst: 5` gives the five worst steps of the last eight seconds of
play: whose foot, the clip, how far it slid and how far it was off the ground, each with its tick. To see one again,
[go back](compare.md#go-to-any-tick-of-the-play) to a second before it with `time` and
`{"operation":"go","tick":1140}`, step 60 ticks and take a `picture`. The figure needs that second to walk into the step
as it did. Without `worst` the tool tells how the last picture had every figure.

| What you see | Usual cause |
|---|---|
| It skates | The rule moves faster than the fastest gait can go. Compare your speed with `art::person::RUN.pace()`, and add a faster gait. |
| It stands with bent knees | The capsule's foot is not at the entity. Add `.standing()` to the collider. |
| It stands on something it should fall through | Say what it stands on: `Figure::new().on(GROUND)`. |
| It hangs its legs on a lift or a crate | The collider is a sensor, or on a layer that `.on(..)` leaves out. |
| It walks on the spot on a deck | The rule moves the body over the deck. Carry it by `space.motion_of(deck)`. |
| It skates in one clip only | The clip does so in its file. `thrum figure person` says which foot and when. |
| Its feet land on a small step half on, half off | A foot is held by two points, and stands on the one with ground under it. |
| It glides while it grows | Each new `scale` starts its body again. Change it while the figure stands. |
| It slides along with its legs still | A rule or a frame function plays a clip on its model. Call `model.rest()`. |
| It walks backwards or sideways when it should turn | The rule does not face it the way it goes. Call `at.face(go)`. |
| A distant one skates | Small in the picture, a figure plays its gait and does not place its feet. |
