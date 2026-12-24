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
  and the picture turns as fast as a person could. Always face it the way it goes: a figure has no
  sideways or backward walk yet.
- **The picture never moves the body.** A clip that travels is played on the spot. So a figure moves
  the same in a match, in a replay and in a test, and none of its steps are saved or sent.
- **Say what it stands on.** `Figure::new()` stands on everything in the level, and
  `.on((GROUND, BRIDGE))` on up to four layers. It does not find the colliders of entities, so on a
  lift that is an entity it hangs its legs as if it fell.
- **Change its size while it stands.** A new `scale` on the entity, or a new `Figure`, starts the body
  again from its idle. One that grows at every tick glides with its legs still.

In the air the figure tucks its legs up, and its knees give as it lands. While a rule or a frame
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

`Walking` counts as `Walk`. Capitals, `_Loop`, and an exporter's prefix such as `Armature|` do not
matter. Of `Walk_A` and `Walk_B` it takes the first by letter. Any other word makes a clip of its own:
`Walk_Formal` is not the walk. An idle and one gait are enough near that gait's own speed. A walk alone
does not carry a run of 5 metres a second, whose feet then sink into slopes.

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

| What you see | Usual cause |
|---|---|
| It skates | The rule moves faster than the fastest gait can go. Compare your speed with `art::person::RUN.pace()`, and add a faster gait. |
| It stands with bent knees | The capsule's foot is not at the entity. Add `.standing()` to the collider. |
| It stands on something it should fall through | Say what it stands on: `Figure::new().on(GROUND)`. |
| It hangs its legs on a lift or a crate | It stands only on what is in the level. |
| A toe goes into the next step, or a heel hangs over an edge | A foot is placed by one point, its ankle, and not yet by its heel and toe. |
| It glides while it grows | Each new `scale` starts its body again. Change it while the figure stands. |
| It slides along with its legs still | A rule or a frame function plays a clip on its model. Call `model.rest()`. |
| It goes backwards with its legs going forward | The rule does not face it the way it goes. Call `at.face(go)`. |
| A distant one skates | Small in the picture, a figure plays its gait and does not place its feet. |
