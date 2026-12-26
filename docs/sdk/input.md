# Read the player's controls

Rules never read a key. A game names what a player can do, such as walk, jump or aim, as the fields of
an action map, and binds each field to keys, the mouse, touch and the pad. Each tick, every player's
map is admitted to the world, and rules read the map. The same rule then works on the Mac, in Chrome,
on a touch screen, in a match and in a test with no window.

This chapter starts with a shared action map and the rules that read it, then moves to the screen:
menu keys, input contexts, the pointer, touch, the pad, remapping and prompts, bots, and commands a
screen sends to the rules. It ends with offers, the choices a rule deals to a player.

## Bind keys to an action

Derive `Actions` on a struct to declare an action map. Each field is one action, and its
`#[bind(...)]` attribute lists the sources that drive it. The field's type says what kind of value
it holds.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK, Touch::stick())]
    direction: Stick,
    #[bind(Key::Space, Pad::SOUTH, Touch::button("Jump"))]
    jump: Button,
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
    lean: Axis,
}

fn arena(scene: &mut Scene) {
    scene.players().spawn(hero).control(walk);
}

fn hero(joined: Joined) -> impl Spawn {
    (Transform2d::at(joined.player.index(), 0), Shape2d::circle(0.5))
}

fn walk(at: &mut Transform2d, input: &Walk, tick: Tick) {
    at.position += input.direction * (Num::from(6) * tick.dt());
    if input.jump.pressed {
        at.position.y += Num::ONE;
    }
}
```

Notice:

- A `Button` is digital. `held` says it is down, `pressed` says it went down this tick, `released`
  says it came up this tick, and `presses` counts the presses admitted this tick, so a quick double
  tap between two ticks is not lost.
- An `Axis` is one value from −1 to 1. Multiply it by a number, or compare it with one.
- A `Pull` goes from 0 to 1, for a pedal, a throttle or a bowstring. A trigger gives how far it is pulled, and a key or a
  button gives all of it. Multiply and compare it as an `Axis`.
- A `Stick` is two axes whose length is never more than one, so a diagonal is no faster than a
  straight line. `Stick::ZERO`, `Stick::RIGHT`, `Stick::LEFT`, `Stick::UP` and `Stick::DOWN` name the
  idle and pushed positions, and `Stick::toward` makes one from any direction.
- `scene.players().control(walk)` runs `walk` once for each player's character and hands it that
  player's map. See [Write your first rule](rules.md).
- Every field needs a binding. A field with no `#[bind(...)]` is the compile error T0231.

The sources a binding can name:

| Source | Fills | Meaning |
| --- | --- | --- |
| `Key::A` … `Key::Z`, `Key::Space`, `Key::Enter`, `Key::Escape`, `Key::Tab`, `Key::Shift` (either one), `Key::Left` … `Key::Down`, `Key::F1` … `Key::F12`, `Key::Digit0` … `Key::Digit9` in the row of numbers | `Button`, `Pull` | One key. |
| `Mouse::LEFT`, `Mouse::RIGHT`, `Mouse::MIDDLE` (or `Key::MouseLeft` and its neighbours) | `Button`, `Pull` | A mouse button. |
| `Mouse::WHEEL_UP`, `Mouse::WHEEL_DOWN` | `Button` | One press for each notch of the wheel. |
| `Keys::WASD`, `Keys::ARROWS` | `Stick` | Four keys as a stick. |
| `Keys::A_D`, `Keys::LEFT_RIGHT`, `Keys::W_S`, `Keys::UP_DOWN` | `Axis`, `Zoom` | Two keys as an axis; right and up are positive. |
| `Pad::SOUTH`, `Pad::EAST`, `Pad::WEST`, `Pad::NORTH`, the shoulders, `Pad::START`, `Pad::SELECT`, `Pad::DPAD_UP` … `Pad::DPAD_RIGHT` | `Button`, `Pull` | A pad button, named by position. |
| `Pad::LEFT_TRIGGER`, `Pad::RIGHT_TRIGGER` | `Pull`, `Axis` or `Button` | A trigger's travel, or a press past half its travel. |
| `Pad::LEFT_STICK`, `Pad::RIGHT_STICK`, `Pad::DPAD` | `Stick` | A stick, or the D-pad as one. |
| `Pad::LEFT_STICK_X`, `Pad::LEFT_STICK_Y`, `Pad::RIGHT_STICK_X`, `Pad::RIGHT_STICK_Y`, `Pad::DPAD_X`, `Pad::DPAD_Y` | `Axis`, `Zoom` | One axis of a stick or the D-pad. |
| `Mouse::look_x()`, `Touch::look_x()`, `Pad::RIGHT_STICK_X` | `Heading` | A turn. See [Aim with the mouse or a stick](#aim-with-the-mouse-or-a-stick). |
| `Mouse::look()`, `Touch::look()`, `Pad::RIGHT_STICK`, `Pad::LEFT_STICK` | `Aim` | A turn and a lift. See [Look up, down and around](#look-up-down-and-around). |
| `Mouse::wheel()`, `Touch::pinch()` | `Zoom` | How far in the player has gone. See [Zoom with a wheel, a trackpad or two fingers](#zoom-with-a-wheel-a-trackpad-or-two-fingers). |
| `Touch::stick()`, `Touch::stick_x()`, `Touch::drag_x()`, `Touch::button("Label")`, `Touch::tap()` | see [Add touch controls](#add-touch-controls) | On-screen touch controls. |

`Key` is a real type, and so is `Pad`. `Keys`, `Mouse` and `Touch` are names only a binding uses.
A source that isn't in this table is the compile error T0244, which names the nearest one that is. So is
one that fills another kind of action, such as `Keys::WASD` on a `Button`.

## Read every player's actions in a rule

A control function sees one player's map. A rule that needs every player's map, or a map other than
the one its characters are controlled by, takes `Inputs`.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Vote {
    #[bind(Key::Y, Pad::SOUTH)]
    yes: Button,
}

#[derive(Resource, Default)]
struct Ready { host: bool, everyone: bool, votes: u32 }

fn lobby(scene: &mut Scene) {
    scene.resource(Ready::default());
    scene.rules(ready);
}

fn ready(input: Inputs<'_, Vote>, mut ready: ResMut<'_, Ready>) {
    ready.host = input.of(Player::FIRST).yes.held;
    ready.everyone = input.iter().all(|(_, map)| map.yes.held);
    if input.any(|map| map.yes.pressed) {
        ready.votes += 1;
    }
}
```

Notice:

- `input.of(player)` reads one player's map. A seat with no player reads as an idle map, with every
  button up and every axis at zero.
- `input.iter()` yields each current player with its map, in seat order. `input.any(...)` asks whether
  any current player's map passes a test.
- While the game is paused, every map a rule reads is idle.

## Aim with the mouse or a stick

A `Heading` is an angle the player's machine turns: the mouse moving sideways, a drag on a touch
screen, or a pad stick held over. The angle is sampled on the player's machine and admitted like any
other action, so every copy of the world turns the same way.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Turn {
    #[bind(Mouse::look_x(), Touch::look_x(), Pad::RIGHT_STICK_X)]
    look: Heading,
    #[bind(Mouse::LEFT, Pad::RIGHT_TRIGGER)]
    fire: Button,
}

#[derive(Component)]
struct Turret { facing: Angle }

fn aim(turret: &mut Turret, input: &Turn) {
    turret.facing = input.look.angle();
}

fn arena(scene: &mut Scene) {
    scene.players().spawn(|| (Transform2d::at(0, 0), Turret { facing: Angle::ZERO })).control(aim);
}
```

Notice:

- `look.angle()` reads the angle. `look.direction()` reads it as a unit vector in the plane, where
  zero turns point along positive x.
- A map that binds `Mouse::look_x()` asks the platform to capture the mouse while its context is
  active. The pointer is then hidden and its sideways motion turns the heading. See
  [Read the pointer](#read-the-pointer).
- A stick turns the heading while it is held over, faster the further it is pushed. The player can change the
  sensitivity and invert it; see [Let the player remap controls](#let-the-player-remap-controls).

## Look up, down and around

A first-person or third-person view also looks up and down. An `Aim` is a yaw and a pitch that the
player's machine keeps, and it travels, records and replays as a `Heading` does. Rules read it as one
value.

```rust
use thrum::prelude::*;

#[derive(Actions)]
pub struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK, Touch::stick())]
    pub go: Stick,
    #[bind(Mouse::look(), Pad::RIGHT_STICK, Touch::look())]
    #[aim(pitch = -80.0..=80.0)]
    pub look: Aim,
    #[bind(Mouse::LEFT, Pad::RIGHT_TRIGGER, Touch::button("Fire"))]
    pub fire: Button,
}

#[derive(Component)]
struct Shot { velocity: Vec3 }

fn walk(at: &mut Transform3d, input: &Walk, tick: Tick) {
    let forward = input.look.direction_xz();
    at.position += (forward * input.go.y + forward.right() * input.go.x) * (tick.dt() * 4);
    at.rotation = Rot3::about_y(input.look.yaw);
}

fn shoot(people: Query<'_, (&Player, &Transform3d)>, input: Inputs<'_, Walk>, mut entities: Entities<'_>) {
    for (player, at) in &people {
        let walk = input.of(*player);
        if walk.fire.pressed {
            let eye = Transform3d { position: at.position + vec3(0, num(1.6), 0), ..*at };
            entities.spawn((eye, Shot { velocity: walk.look.direction() * 40 }));
        }
    }
}

fn fly(mut shots: Query<'_, (&mut Transform3d, &Shot)>, tick: Tick) {
    for (mut at, shot) in &mut shots {
        at.position += shot.velocity * tick.dt();
    }
}

fn valley(scene: &mut Scene) {
    scene.players().spawn(|| (Transform3d::at(0, 0, 0),)).control(walk);
    scene.rules((shoot, fly));
}

#[test]
fn a_shot_follows_the_look() -> Result {
    let mut game = Game::new("Valley").scene(valley).test()?;
    game.steer(Walk::LOOK, (Angle::degrees(90), Angle::degrees(30)));
    game.press(Walk::FIRE);
    game.step()?;
    let shot = game.single::<With<Shot>>()?;
    assert!(game.get::<Shot>(shot)?.velocity.y > 19);
    Ok(())
}

#[test]
fn the_mouse_and_the_stick_turn_the_look() -> Result {
    let mut game = Game::new("Valley").scene(valley).test()?;
    game.screen().pointer_captured(true);
    game.screen().move_pointer(100.0, -50.0);
    let look = game.screen().look(Walk::LOOK);
    assert!(look.yaw.sin() < 0 && look.pitch.sin() > 0, "right and up");

    game.screen().pad_connected(true);
    game.screen().pad_stick(Pad::RIGHT_STICK, 0.0, -1.0);
    game.screen().advance(seconds(1))?;
    assert!(game.screen().look(Walk::LOOK).pitch.sin() < 0, "down");
    Ok(())
}
```

Notice:

- `look.direction()` points where the player looks, for a shot. `look.direction_xz()` is level, for
  walking. `look.rotation()` faces along the look. `look.yaw` and `look.pitch` are the two angles: a
  positive yaw turns left and a positive pitch looks up.
- A push to the right lowers an `Aim`'s yaw, but it raises a `Heading`'s angle. Check the signs when you
  change a `Heading` into an `Aim`.
- `#[aim(pitch = -80.0..=80.0)]` stops the pitch, in degrees. A hand that pushes past the limit and
  turns round moves the view back at once. Without the attribute the pitch stops at 89 degrees either
  way. The yaw goes round for ever. The limits are written as numbers, because the attribute cannot read
  a constant.
- The mouse turns by the same amount for the same movement, with no pointer acceleration where the
  platform allows it. A stick has a dead zone and turns faster the further it is pushed, gently at
  first, so a small push makes a small correction. Neither depends on the picture rate.
- The look holds still while its context is not active, such as while a menu is open.
- A map that binds `Mouse::look()` captures the mouse while its context is active. Escape gives the
  pointer back, and a click takes it again; that click presses no button. An open modal, another input
  context and losing focus give it back too. In Chrome the browser itself uses Escape to free the
  pointer, so a menu bound to Escape may need a second press.
- Give a title scene its own context with `scene.input_context(..)`. In `InputContext::PLAY` it would
  hold the pointer, and after Escape its first click would only take the pointer back.
- `game.steer(Walk::LOOK, (yaw, pitch))` sets it in a test and `Aim::of(yaw, pitch)` in a bot's map.
  Both stop at the limits.
- To test the devices themselves, move them on `game.screen()`: `move_pointer(right, down)` in mouse
  counts, once `pointer_captured(true)` says the platform gave the mouse, and `pad_stick(stick, x, y)`
  with `advance` to let time pass.
- The look belongs to the player's hand, so no rule sets it. To face a set way at a start or after a
  teleport, or to add recoil, keep an offset in a component and add it to `look.yaw` or `look.pitch`
  wherever rules read the look. A frame function gives a [`Camera3d`](scenes3d.md#cameras) the same
  offset in its `yaw` and `pitch`, in degrees. [A recoil](feel.md#make-the-player-pull-against-a-recoil)
  is a whole example.
- A frame function that takes `MyInput<Walk>` reads this screen's look as it is now, ahead of the
  tick. A test reads the same value from `game.screen().look(Walk::LOOK)`.
- One device turns one look in a map. Two looks bound to the same device are the compile error T0243,
  and a wrong `#[aim]` or source is T0242. Two maps active in one context share the hand, so a look in
  each turns with the same mouse. A look in another context starts from its own zero.
- Leave the look's stick out of a map's other actions. A `Stick` bound to it too compiles, and one push
  then moves both.

## Zoom with a wheel, a trackpad or two fingers

A `Zoom` is how many times larger the player wants things: 1 at the start, 2 for twice as large. The player's
machine keeps it, as it keeps an `Aim`, and it stays where it was left.

```rust
use thrum::prelude::*;

#[derive(LocalActions)]
struct View {
    #[bind(Mouse::wheel(), Touch::pinch(), Keys::UP_DOWN, Pad::DPAD_Y)]
    #[zoom(0.5..=4.0)]
    zoom: Zoom,
}

fn zoom(view: MyInput<'_, View>, mut camera: Screen<'_, Camera2d>) {
    camera.rig().zoom = view.zoom.times().f32();
}

fn map(scene: &mut Scene) {
    scene.camera(Camera2d::fit_height(20.0));
    scene.each_frame(zoom);
}

#[test]
fn the_wheel_comes_nearer() -> Result {
    let mut game = Game::new("Map").scene(map).test()?;
    game.screen().wheel(3.0);
    assert!(game.screen().zoom(View::ZOOM).times() > num(1.3));
    game.screen().wheel(-100.0);
    assert_eq!(game.screen().zoom(View::ZOOM).times(), num(0.5));
    Ok(())
}
```

Notice:

- `Mouse::wheel()` is the wheel, two fingers moving over a trackpad and two fingers closing or opening on one.
  Away from the player is nearer. Seven notches double the size, and a trackpad gets there by degrees.
- `Touch::pinch()` is two fingers on a touch screen, where neither is on a button or the stick. As the second one
  lands, a look or a drag of the first one stops, and it goes on when the second is lifted.
- A pair of keys or an axis of the pad doubles it, or halves it, for each second it is held all the way.
- `#[zoom(0.5..=4.0)]` stops it at both ends, and a wheel turned past an end comes back at once. Without the
  attribute it goes from 0.25 to 4. The limits are written as numbers.
- In 3D, divide the camera's distance by it: `Camera3d::looking_at(eye, target)` with an `eye` that is
  `away / view.zoom.times().f32()` metres off. For a scope, divide the field of view.
- A list or a menu under the pointer that is too tall for the picture scrolls first, and then the game's zoom
  stays. In Chrome, a wheel that no list, zoom or button of the game reads scrolls the page around it, and a
  pinch on a trackpad that no list or zoom reads makes that page larger.
- Rules can read a `Zoom` too, from a map with `#[derive(Actions)]`: a scope that steadies the hand, say.
  `game.steer(Walk::SCOPE, 2)` sets it in a test. Steering to 1 gives it back to the test's own wheel and keys,
  because 1 is what a zoom that nobody steers says.
- To change weapons with the wheel, bind two buttons to `Mouse::WHEEL_UP` and `Mouse::WHEEL_DOWN`. Each notch is
  one press, and it is never held.
- In the pause menu the player chooses other keys or another stick for it. The wheel and the pinch go on
  working beside those.

## Keep menu keys on the screen

Some keys matter only to one screen: open the menu, close the map, page through a shop. Derive
`LocalActions` for those. A local map is never admitted to the world, so a rule cannot read it, and
only frame functions see it through `MyInput`.

```rust
use thrum::prelude::*;

#[derive(LocalActions)]
struct Menu {
    #[bind(Key::Escape, Pad::START)]
    open: Button,
}

fn arena(scene: &mut Scene) {
    scene.each_frame(menu);
}

fn menu(mut ui: Ui<'_>, input: MyInput<'_, Menu>, mut open: Screen<'_, bool>) {
    if input.open.pressed {
        *open = !*open;
    }
    if *open {
        ui.modal("Menu", |ui| {
            if ui.button("Close").clicked() {
                *open = false;
            }
        });
    }
}
```

Notice:

- `MyInput<'_, Menu>` dereferences to the map, sampled for this picture. `pressed` here means pressed
  since the last picture.
- A frame function can also take `MyInput` of a shared map, to show what the player is holding now.
- Reading a local map in a rule through `Inputs` is the compile error T0230.

## Switch what the keys do with an input context

One key can do two things: Space jumps in play and buys in a shop. An `InputContext` names which maps
the screen's keys, pointer and touches drive at the moment. A shared map belongs to
`InputContext::PLAY` unless its `#[context(...)]` attribute says otherwise. A local map with no
`#[context(...)]` works in every context, which is why the menu key above always works.

```rust
use thrum::prelude::*;

const SHOP: InputContext = InputContext::new("shop");

#[derive(Actions)]
struct Play {
    #[bind(Key::Space)]
    jump: Button,
}

#[derive(LocalActions)]
#[context(SHOP)]
struct Shop {
    #[bind(Key::Space)]
    buy: Button,
    #[bind(Key::Tab)]
    leave: Button,
}

#[derive(LocalActions)]
struct Anywhere {
    #[bind(Key::Tab)]
    shop: Button,
}

fn market(scene: &mut Scene) {
    scene.input_context(InputContext::PLAY);
    scene.each_frame(switch);
}

fn switch(
    anywhere: MyInput<'_, Anywhere>,
    shop: MyInput<'_, Shop>,
    mut context: Screen<'_, InputContext>,
) {
    if *context == InputContext::PLAY && anywhere.shop.pressed {
        *context = SHOP;
    } else if *context == SHOP && shop.leave.pressed {
        *context = InputContext::PLAY;
    }
}
```

Notice:

- The screen's context is a `Screen<'_, InputContext>` value. A frame function sets it, and no rule
  reads it.
- `scene.input_context` chooses the context at the scene's first picture.
- While the shop is open, Space drives `Shop::buy` and the `Play` map reads idle, so the world keeps
  ticking but the character does not jump. A key held across the switch does not carry over.
- A map whose context nothing enters is a note of `thrum check`, and so is a context whose name is
  nearly that of a map's. A context with no map at all is a way to take the controls away, so
  nothing is said of it.
- An open modal from `ui.modal` takes the keys for itself in the same way. Local maps with no context
  still work, which is how Escape closes it.

## Read the pointer

A frame function takes `Pointer` to read where the mouse or the last touch is.

```rust
use thrum::prelude::*;

fn arena(scene: &mut Scene) {
    scene.each_frame(cursor);
}

fn cursor(mut ui: Ui<'_>, pointer: Pointer) {
    if !pointer.captured() {
        let [x, y] = pointer.position();
        ui.bottom_left(|ui| ui.text(format!("Pointer {x:.0}, {y:.0}")));
    }
}
```

Notice:

- `pointer.position()` is the last pointer position, in the picture's physical pixels.
- `pointer.captured()` is true while the platform holds the mouse for a heading or an aim. A captured pointer
  is hidden and its position does not move.
- The screen asks for capture itself when the active context has a `Mouse::look_x()` or `Mouse::look()` binding, and
  releases it when no active map wants one. A platform that needs a gesture, such as Chrome,
  captures on the player's next click. A test reads the pending request as a `PointerCapture`,
  `PointerCapture::Acquire` or `PointerCapture::Release`, from `game.screen().pointer_capture()`.

## Add touch controls

On a touch screen, the `Touch::` bindings draw their own controls. No extra code shows them.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Run {
    #[bind(Keys::WASD, Touch::stick())]
    direction: Stick,
    #[bind(Keys::A_D, Touch::drag_x())]
    swerve: Axis,
    #[bind(Key::Space, Touch::button("Jump"))]
    jump: Button,
    #[bind(Mouse::LEFT, Touch::tap())]
    tap: Button,
}

fn arena(scene: &mut Scene) {
    scene.players().spawn(|| (Transform2d::at(0, 0),)).control(run);
}

fn run(at: &mut Transform2d, input: &Run, tick: Tick) {
    at.position += input.direction * (Num::from(5) * tick.dt());
    at.position.x += input.swerve * tick.dt();
}
```

Notice:

- `Touch::stick()` is a thumb stick that appears where the player touches the left half of the
  screen. `Touch::stick_x()` reads only its sideways axis, for an `Axis`.
- `Touch::drag_x()` is a sideways drag anywhere, for an `Axis`. `Touch::look_x()` is a sideways
  drag on the half of the screen without the stick, for a `Heading`, and `Touch::look()` is a drag any
  way there, for an `Aim`.
- `Touch::button("Jump")` draws a button with that label. `Touch::tap()` is a tap that no button or
  stick took.
- `MyInput::device()` returns `Device::Touch` once the player has touched the screen.

## Support game pads

Bind `Pad::` sources beside the keys, and the same map works on a pad. Read which device the player
last used from `MyInput::device()`, and shake the pad with `Rumble`.

```rust
use thrum::prelude::*;
use thrum::RumblePulse;

#[derive(Actions)]
struct Ride {
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
    steer: Axis,
    #[bind(Keys::W_S, Pad::RIGHT_TRIGGER)]
    throttle: Axis,
    #[bind(Key::Space, Pad::SOUTH)]
    boost: Button,
}

fn track(scene: &mut Scene) {
    scene.each_frame(feel);
}

fn feel(mut ui: Ui<'_>, input: MyInput<'_, Ride>, mut rumble: Rumble<'_>) {
    if input.boost.pressed {
        rumble.pulse(0.6, 0.15);
    }
    if input.device() == Device::Pad && rumble.connected() {
        ui.top_right(|ui| ui.text("Pad"));
    }
}

#[test]
fn boost_rumbles_the_pad() -> Result {
    let mut game = Game::new("Ride").scene(track).test()?;
    game.screen().pad_connected(true);
    game.screen().pad_hold(Pad::SOUTH, true);
    game.screen().advance(seconds(0.02))?;
    let pulses: Vec<RumblePulse> = game.screen().rumbles();
    assert!(pulses.iter().any(|pulse| pulse.strength > 0.5 && pulse.seconds > 0.1));
    Ok(())
}
```

Notice:

- `Device` is `Device::Keys` (keyboard and mouse), `Device::Pad` or `Device::Touch`. It changes when
  the player uses another device, so prompts can follow.
- `Rumble` is a frame-function argument. `rumble.pulse(strength, seconds)` takes a strength from 0
  to 1. With no pad connected a pulse does nothing, and `rumble.connected()` says whether one will be
  felt.
- A test connects a pad, holds its buttons and reads each `RumblePulse`, with its `strength` and
  `seconds`, from `game.screen().rumbles()`.
- In a browser a pad is read if the browser knows its layout (its `mapping` is `standard`). Any other
  does nothing, as its buttons could be anywhere.
- One person plays, whichever pad they press, unless the game says
  [`.local_players(..)`](together.md). Then each pad has its player, and `rumble.of(player)` shakes theirs.
- An open modal also answers to the pad: the D-pad or left stick moves the focus, `Pad::SOUTH`
  activates and `Pad::EAST` cancels.

## Let the player remap controls

[The options menu](menus.md#give-the-game-its-options-menu) has a page for this. One line on the scene lists
every look and action of the game with its key and button, takes the new one the player presses, and names a clash:

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Key::Space, Pad::SOUTH)]
    jump: Button,
    #[bind(Key::R, Pad::LEFT_TRIGGER)]
    #[label("Run")]
    #[hold]
    sprint: Button,
}

fn arena(scene: &mut Scene) {
    scene.pause_menu(PauseMenu::new());
}
```

- `#[label("Run")]` names the action in the menu. Without it the field's own name does.
- `#[hold]` marks a button that works for as long as it is held. A player who chose "Press once" presses it to
  start and again to end, and `held` reads the same in your rules.
- A button takes the next key, button of the mouse or button of the pad, the shoulders too. A stick takes four keys, one
  after the other, or a stick of the pad pushed any way. Escape or the pad's menu button leaves things as they were.

For a controls screen of your own, `Bindings` is a frame-function argument. Each field of a map has a typed name: the
field's name in capitals, such as
`Walk::JUMP`, an `Action` naming that field of that map. Pass it to `Bindings` to say which action you
mean.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Key::Space, Pad::SOUTH)]
    jump: Button,
    #[bind(Mouse::look_x(), Pad::RIGHT_STICK_X)]
    look: Heading,
}

fn controls(scene: &mut Scene) {
    scene.each_frame(remap);
}

fn remap(mut ui: Ui<'_>, mut bindings: Bindings<'_>, mut listening: Screen<'_, bool>) {
    ui.modal("Controls", |ui| {
        let jump = bindings.prompt(Walk::JUMP);
        if ui.button(format!("Jump: {jump}")).clicked() {
            *listening = true;
        }
        if *listening && let Some(input) = bindings.listen() {
            if input != Binding::Key(Key::Escape) {
                bindings.rebind(Walk::JUMP, input);
            }
            *listening = false;
        }
        let inverted = bindings.inverted_x(Walk::LOOK);
        let mut other_way = inverted;
        if ui.toggle("Look the other way", &mut other_way).changed() {
            bindings.invert_x(Walk::LOOK, other_way);
        }
        if ui.button("Faster look").clicked() {
            let scale = bindings.sensitivity_of(Walk::LOOK);
            bindings.sensitivity(Walk::LOOK, scale * 1.25);
        }
        if ui.button("Defaults").clicked() {
            bindings.reset();
        }
    });
}
```

Notice:

- `bindings.listen()` returns the key or pad button pressed in this picture, as a `Binding`:
  `Binding::Key(..)` or `Binding::Pad(..)`. `Binding::label()` is its prompt text.
- `bindings.rebind(action, input)` replaces the action's bindings from the same device only. Binding
  `Pad::NORTH` to jump leaves Space in place. It takes a `Key`, a `Pad` or a `Binding`.
- `bindings.prompt(action)` is the action's key or button as text, for the device the player last
  used: `Space` on the keyboard, `A` on a pad.
- `sensitivity`, `invert_x`, `sensitivity_of` and `inverted_x` change and read the look of a `Heading` or
  an `Aim`. `invert_y` and `inverted_y` do the same for an `Aim`'s pitch. A look starts at a
  sensitivity of 1 and is not inverted.
- An `Aim` can move to `Pad::LEFT_STICK` or `Pad::RIGHT_STICK`. `rebind` ignores a key or another pad
  button for it, so a player cannot leave the look with nothing to turn it. `listen` hears no stick, so
  offer the two sticks as buttons. Move whatever uses the other stick as well, or one stick does both.
- The bindings and look settings belong to this machine, and to everybody who plays at it. They are kept across restarts with the
  player's settings and never travel to a match, so each player has their own.
- The same typed names drive a map in a test, as in `game.player(player).press(Walk::JUMP)`. See
  [Test a game with no window](testing.md).

## Show which button does what

A prompt is a glyph in the interface that shows how to do an action on the device the player last
used. `ui.prompt` draws one and returns a `PromptView`; its `caption` names what the action does.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Key::E, Pad::WEST)]
    open: Button,
}

fn hall(scene: &mut Scene) {
    scene.each_frame(hint);
}

fn hint(mut ui: Ui<'_>) {
    ui.bottom_center(|ui| ui.prompt(Walk::OPEN).caption("Open the door"));
}
```

Notice:

- The prompt shows `E` until the player touches the pad, then the pad's face glyph, `X` for
  `Pad::WEST`. After a remap it shows the new binding. On a touch screen it names the touch control from the
  first picture on, so give an action with a prompt a `Touch::` binding too: one without shows its key.
- `Pad::WEST.glyph()` reads a pad control's glyph yourself. A test reads every prompt on screen, with
  the `Device` it was drawn for, from `game.screen().prompts()`.

## Drive a player with a rule

A bot is a seat a rule plays. Add one with `PlayersMut::add_bot`, then supply its action map each tick
through `BotInputs`. The bot's map goes through the same admission as a person's, so a control
function cannot tell them apart.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD)]
    direction: Stick,
    #[bind(Key::Space)]
    jump: Button,
}

fn arena(scene: &mut Scene) {
    scene.on_enter(seat_bots);
    scene.rules(think);
    scene.players().spawn(|| (Transform2d::at(0, 0),)).control(walk).when_away(Away::Bot);
}

fn seat_bots(mut players: PlayersMut<'_>) {
    let _ = players.add_bot();
}

fn think(players: Players<'_>, mut bots: BotInputs<'_, Walk>, tick: Tick) {
    for player in players.iter() {
        if bots.is_bot(player) {
            let jump = tick.every(seconds(2));
            bots.set(player, Walk { direction: Stick::LEFT, jump: Button::held(jump) });
        }
    }
}

fn walk(at: &mut Transform2d, input: &Walk, tick: Tick) {
    at.position += input.direction * (Num::from(4) * tick.dt());
}
```

Notice:

- `bots.is_bot(player)` is true for a bot's seat, and, with `.when_away(Away::Bot)`, for a person
  who is away. `bots.set` does nothing for any other seat.
- Set a button with `Button::held(true)` or `Button::held(false)`. The edges, `pressed` and
  `released`, follow from the change, as they do for a person.
- Put the bot rule before the rules and control functions that read the map, since rules run in the
  order the scene writes them.

## Send a command from the screen

An action is a state sampled every tick. A command is a message the player sends once, such as
"buy this" from a shop button. A frame function sends it through `Outbox`; a rule reads it through
`Commands`. Each admitted command reaches the rules once, after the same player's earlier commands.

```rust
use thrum::prelude::*;

#[derive(Command)]
enum Shop { Buy { item: u8 }, Sell { item: u8 } }

#[derive(Resource, Default)]
struct Purse { coins: u32, items: u32 }

fn market(scene: &mut Scene) {
    scene.resource(Purse { coins: 30, items: 0 });
    scene.rules(trade);
    scene.each_frame(counter);
}

fn counter(mut ui: Ui<'_>, mut outbox: Outbox<'_>, purse: Res<'_, Purse>) {
    ui.right(|ui| {
        ui.text(format!("{} coins", purse.coins));
        if ui.button("Buy a lamp").enabled(purse.coins >= 10).clicked()
            && outbox.send(Shop::Buy { item: 1 }) == Delivery::Closed
        {
            ui.text("The shop is closed");
        }
    });
}

fn trade(mut commands: Commands<'_, Shop>, mut purse: ResMut<'_, Purse>) {
    for (_player, command) in commands.read() {
        match *command {
            Shop::Buy { .. } if purse.coins >= 10 => {
                purse.coins -= 10;
                purse.items += 1;
            }
            Shop::Sell { .. } if purse.items > 0 => {
                purse.items -= 1;
                purse.coins += 5;
            }
            _ => {}
        }
    }
}
```

Notice:

- `#[derive(Command)]` makes a portable value, like `#[derive(Data)]`, that a screen may send.
- `outbox.send` returns a `Delivery`. `Delivery::Queued` means it will be offered to the game.
  `Delivery::Closed` means it cannot be sent: a match's link has closed, or the value encodes to more
  than 256 bytes.
- `commands.read()` yields each command with the `Player` who sent it, in admission order, and takes
  them: a second read in the same rule is empty.
- The rule checks the purse again. The button's `enabled` is only what this screen saw; the rule
  decides with the world as it is at the tick.
- A test sends a command as the first player with `game.send(Shop::Buy { item: 1 })`.

## Deal each player a hand of choices

An offer is a question rules put to one player or to all of them, answered once. It is world state,
so a dropped connection does not lose it. [Show a game's interface](interface.md) shows the simplest
offer: the same upgrade cards for everyone. Here each player gets their own hand, dealt when their
question reaches the front, and the table also votes on the next map.

```rust
use thrum::prelude::*;

#[derive(Data, Copy)]
enum Card { Sword, Shield, Boots }

#[derive(Data, Copy)]
enum Map { Forest, Caves }

#[derive(Resource, Default)]
struct Table { vote: Option<OfferId>, next: Option<Map>, cards: u32 }

fn camp(scene: &mut Scene) {
    scene.resource(Table::default());
    scene.deals(hand);
    scene.on_enter(ask);
    scene.rules((take, count));
    scene.each_frame(show);
}

fn hand(asked: Asked) -> [Card; 2] {
    if asked.player.index() % 2 == 0 {
        [Card::Sword, Card::Shield]
    } else {
        [Card::Shield, Card::Boots]
    }
}

fn ask(mut cards: Offers<'_, Card>, mut maps: Offers<'_, Map>, mut table: ResMut<'_, Table>) {
    cards.open(Offer::to_each_player().choices_with(hand));
    table.vote = Some(maps.open(Offer::to_all().choices([Map::Forest, Map::Caves]).until_phase_ends()));
}

fn take(mut cards: Offers<'_, Card>, mut table: ResMut<'_, Table>) {
    for answer in cards.accept() {
        let _ = (answer.player, answer.offer, answer.choice);
        table.cards += 1;
    }
}

fn count(maps: Offers<'_, Map>, mut table: ResMut<'_, Table>) {
    let Some(vote) = table.vote else { return };
    let tally: Tally<Map> = maps.tally(vote);
    if tally.everyone_answered() {
        table.next = tally.leading();
    }
}

fn show(mut ui: Ui<'_>, mut card: MyOffer<'_, Card>, mut map: MyOffer<'_, Map>) {
    if let Some(hand) = card.open() {
        ui.modal("Take a card", |ui| {
            for choice in hand.choices() {
                let name = match choice {
                    Card::Sword => "Sword",
                    Card::Shield => "Shield",
                    Card::Boots => "Boots",
                };
                if ui.card(name, "Keep it for the next fight").key(choice).chosen() {
                    card.choose(*choice);
                }
            }
            ui.status(card.status());
        });
    } else if let Some(ballot) = map.open() {
        ui.center(|ui| {
            for choice in ballot.choices() {
                let label = match choice { Map::Forest => "Forest", Map::Caves => "Caves" };
                if ui.button(label).key(choice).enabled(map.status() == OfferStatus::Waiting).clicked() {
                    map.choose(*choice);
                }
            }
        });
    }
}
```

Notice:

- `Offer::to(player)` asks one player, `Offer::to_each_player()` asks each player their own question,
  and `Offer::to_all()` puts one question to everyone as a vote.
- `choices([...])` fixes the choices when the offer opens. `choices_with(hand)` deals them later, when
  a player's question reaches the front. List the dealing function with `scene.deals` too. It reads
  the world like a read-only rule, and its `Asked` argument names the `player` and the `offer`.
- `offers.open` returns the offer's `OfferId`. Keep it to `close` the offer, or to read a vote's
  `Tally`. `expires(tick)` and `until_phase_ends()` close an offer on their own.
- `accept()` yields each accepted `Answer` once, with its `player`, `offer` and `choice`. A reply to a
  closed offer, or one that is not among the choices dealt, is never accepted.
- A `Tally` counts a vote: `count(choice)`, `leading()`, `answered()`, `waiting()` and
  `everyone_answered()`.
- On the screen, `MyOffer::open` returns the player's oldest open question as a `Pending` hand, whose
  `choices()` keep the dealt order. `choose` queues the reply, and `status()` is an `OfferStatus`:
  `Waiting`, `Sending` or `Taken`.
- A rule answers for a bot with `offers.answer_for(player, offer, choice)`, through the same checks
  as a person's reply. `offers.pending(player)` reads a player's open hand from a rule.

[Make things from prefabs](prefabs.md)
