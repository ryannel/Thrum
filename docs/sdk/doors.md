# A door

A door is one component on its leaf. Whoever walks by himself stops before it, opens it and goes through. A player opens
it with a button. Shut, it hides who is behind it and muffles what he says. The words here are for 3D games.

## Hang one

Spawn the leaf where it stands shut, with a box for a collider and a `Door3d`, and name `doors3d::step` among the
scene's rules, after the rules that open doors and before `walkers3d::step`.

```rust
use thrum::prelude::*;

const GROUND: Layer = Layer::new("ground");

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK)]
    look: Aim,
    #[bind(Key::E, Pad::WEST)]
    hand: Button,
}

/// A wall with an opening of 0.9 by 2.1 m in its middle, the door in it, and a guard behind.
fn build(mut level: LevelMut3d, mut entities: Entities) {
    for x in [-2.95, 2.95] {
        level.add(Model::cuboid(5, 2.8, 0.2).standing(), vec3(x, 0, 0), GROUND);
    }
    level.add(Model::cuboid(0.9, 0.7, 0.2).standing(), vec3(0, 2.1, 0), GROUND);
    entities.spawn((
        Transform3d::at(0, 0, 0),
        Model::cuboid(0.9, 2.1, 0.05).standing().material(Color::hex(0x6b4a33)),
        Collider3d::cuboid(0.9, 2.1, 0.05).standing().on(GROUND),
        Door3d::swings(),
    ));
    let body = Collider3d::capsule(0.3, 1.8).standing();
    entities.spawn((Transform3d::at(0, 0, -4), body, Walker3d::new()));
}

/// The button opens the door that the player looks at, and shuts one that is open.
fn hand(people: Query<(&Player, &Transform3d)>, input: Inputs<Walk>, mut doors: Doors3d) {
    for (player, at) in &people {
        let walk = input.of(*player);
        let eyes = at.position + Vec3::UP * num(1.6);
        if walk.hand.pressed && let Some((_, door)) = doors.ahead(eyes, walk.look.direction(), 1.6) {
            door.toggle(at.position);
        }
    }
}

fn send(mut guards: Query<&mut Walker3d>) {
    for walker in &mut guards {
        walker.walk_to(vec3(0, 0, 4));
    }
}

fn house(scene: &mut Scene) {
    scene.ground(Ground::flat().on(GROUND));
    scene.on_enter(build);
    scene.rules((hand, send, doors3d::step, walkers3d::step));
}
```

The guard needs nothing: every `Walker3d` opens doors. `thrum new night --template stealth` starts a game with two double
doors, guards who use them and a thief who hides behind them.

| A door that | Is |
|---|---|
| swings on its left edge, away from whoever opens it | `Door3d::swings()` |
| hangs on its right edge | `.on_the_right()` |
| swings only the way it faces, as a cupboard's does | `.one_way()` |
| slides into the wall to its left, or goes up | `Door3d::slides()`, `Door3d::lifts()` |
| is double | Two leaves that meet in the middle, the right one `.on_the_right()`. They open, shut and lock together |
| is locked | `.locked()`, later `door.unlock()` and `door.lock()` |
| shuts by itself | `.shuts_after(seconds(2))` |
| is heavy | `.takes(seconds(3))` |
| stands open at first | `.opened()` |

A leaf faces -z before it is turned, and its left is -x. It is as large as its collider. Leave the opening as wide as the
leaf. The walls may be pieces of the level or entities with `Body3d::fixed()`: the frame at the hinge is in no leaf's way,
and one that slides goes into the wall. A wall beside the door stops the swing, and a door that has no room in the level
on one side opens to the other.

**A rule** opens a door with `door.open(from)`, away from that place, and has `shut()`, `toggle(from)` and `burst(from)`,
which forces a locked one too. It asks `is_open()`, which means that somebody can walk through, `is_shut()` and
`is_locked()`. Give a rule `Query<&mut Door3d>` or `Doors3d`.

## Say what a walker does with doors

| `Walker3d::new()` with | At a shut door he |
|---|---|
| nothing | stands for 0.4 s, opens it and goes through. A locked one he tries once and goes another way |
| `.opens_doors(seconds(1.5))` | stands that long first |
| `.shuts_doors()` | shuts it behind him, unless somebody comes after him |
| `.unlocks_doors()` | opens locked ones too: he has the keys |
| `.forces_doors(seconds(1.5))` | beats on it twice a second for so long, and then it flies open, locked or not |
| `.passes_doors()` | goes through it as if it were not there, as a ghost does |
| `.leaves_doors()` | takes it for a wall, as a dog does. An open one he goes through |

His mood may change it: `*walker = walker.forces_doors(seconds(1.5))` while he hunts, and `.opens_doors(seconds(0.4))`
when he is calm.

`going()` is `AtDoor(door)` while he stands there. When a door stays shut he goes round it for twelve seconds, or until
it is unlocked. If there is no other way, or he has found every one shut, `going()` is `NoWay` and the terminal says which
door it is: *Entity(3) finds no way to (0, 0, -4): the door Entity(1) on the way there stays shut.*

## Hear what happens at a door

`doors3d::step` and the walkers send a `DoorUsed3d` with the `door`, its `place`, the walker it was done `by` and `how`:

| `DoorUse` | When |
|---|---|
| `Reached` | A walker stands before it and is about to open it |
| `Opened`, `Shut` | It leaves its frame, and is back in it |
| `Locked` | Somebody tried it, and it is locked |
| `Struck` | Somebody who forces it beats on it |
| `Burst` | It flies open |
| `Blocked` | A crate or a cupboard behind it has kept it from opening for 1.5 s |

```rust
use thrum::prelude::*;

/// A door that is beaten on is heard by the other guards, and by the player as well.
fn alarm(used: Events<DoorUsed3d>, mut noises: ResMut<Noises3d>) {
    for used in used.read() {
        let Some(who) = used.by else { continue };
        match used.how {
            DoorUse::Struck => noises.make_by(who, used.place, 15),
            DoorUse::Burst => noises.make_by(who, used.place, 30),
            _ => {}
        }
    }
}

fn sounds(used: Events<DoorUsed3d>, mut audio: Audio) {
    for used in used.read() {
        let sound = match used.how {
            DoorUse::Opened => SoundAsset::new("sounds/creak"),
            DoorUse::Shut => SoundAsset::new("sounds/latch"),
            DoorUse::Locked => SoundAsset::new("sounds/rattle"),
            DoorUse::Struck | DoorUse::Burst => SoundAsset::new("sounds/thud"),
            _ => continue,
        };
        audio.play(sound).at(used.place);
    }
}
```

## What a leaf does to people and things

- **It never pushes anybody.** A leaf that opens onto somebody waits a second for him to step aside and then goes on
  through him, solid again once he is clear. One that shuts waits until he is out of the doorway. Forced, it waits for
  nobody.
- **People** are walkers, the players' characters and every other upright capsule that no force moves.
- **Things stop it.** What has a `Body3d::dynamic()`, a crate or a cupboard that stands there keeps it where it is.
- **It hides and muffles.** [Senses](minds.md#a-guard-who-looks-and-listens) do not see through it, and
  [`Acoustics`](sound.md) takes 0.7 of what sounds behind it, less as it opens. A guard hears half as far when only shut
  doors lead from the noise to him. A blow on the leaf itself is heard in full on both sides.
- **Lamps shine through as it opens,** for the leaf is a model like any other, and its shadow turns with it.
- **A player's own walk** has to meet it: `Space3d::move_shape` does, with the leaf's layer in `.on(..)`, and
  `Level3d::move_shape` knows only the level.
- **In a match** everybody has the same doors, open at the same tick. A leaf moves as everybody's input comes in, so a
  player's walk that meets one takes `Space3d` and is
  [`.unpredicted()`](multiplayer.md#one-controller).

A door that hangs loose, creaks in the wind and is pushed by what bumps into it is [a hinge](joints.md#hang-a-door), and
walkers do not open it. In 2D there are no walkers and no `Door3d`.

[Run on the Mac, in Chrome and on the simulator](run.md)
