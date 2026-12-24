# Play together at one screen

Up to four people play at one Mac or page. Each has a device of their own and a player in your world, by
the same rules as [a match](multiplayer.md), and all of them look at one picture.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Runner;

#[derive(Actions)]
struct Run {
    #[bind(Keys::WASD, Keys::ARROWS, Pad::LEFT_STICK)]
    go: Stick,
    #[bind(Key::Space, Pad::SOUTH)]
    dash: Button,
}

fn game() -> Game {
    Game::new("Tag").local_players(LocalPlayers::up_to(4)).scene(yard)
}

fn yard(scene: &mut Scene) {
    scene.camera(Camera2d::fit(24.0, 14.0).keeping_us_in_view(40.0));
    scene.split(Split::shared());
    scene.players().spawn(runner).control(run);
}

fn runner(joined: Joined) -> impl Spawn {
    let place = Transform2d::at(joined.player.index() * 2, 0);
    (Runner, place, Shape2d::circle(0.5).color(Color::rgb(0.9, 0.6, 0.2)))
}

fn run(at: &mut Transform2d, run: &Run, tick: Tick) {
    let speed = if run.dash.held { 12 } else { 5 };
    at.position += run.go * (tick.dt() * speed);
}
```

Start it, press a key, and then press **Start** on a pad. A card asks whether that is one more player.
**A** says yes: `runner` runs for them, as for anyone who joins, and their pad drives their own character.

Notice:

- **Nothing else in the game changes.** A person at this machine is a `Player` like any other: `Players`
  lists them, `Joined` and `PlayerLeft` tell of them, and a recording holds what each of them did.
- `LocalPlayers::up_to(4)` is how many may play here. Without the line one person plays, whatever is
  plugged in, and Start is an ordinary button.
- `scene.split(Split::shared())` says that everybody shares the picture, from one camera. The window
  cannot be split into a part for each yet.
- **A game with `.multiplayer(..)` needs no line of its own** when an action takes a pad and no camera
  turns with a player's look: as many can sit here as its match has seats. `.local_players(..)` says
  otherwise. While a machine is in a match with others it has one seat.

## Who holds what

The first device pressed is the first player's. After that, a pad on which nobody has pressed anything
yet is **free**.

| Moment | What happens |
| --- | --- |
| **Start** is pressed on a free pad | A card asks for five seconds. **A** joins as the next player. **B** says it is your own pad, and that Start then does what it does in your game |
| Anything else is pressed on a free pad | Whoever was at the keyboard has changed to that pad |
| A second has joined | Each has the devices they used last. Keyboard and mouse stay together |
| A pad is unplugged, or its battery dies | Its player keeps the seat and the game pauses. The next free pad that is pressed is theirs |
| Somebody goes home | They choose **Player 2 goes home** in [the pause menu](interface.md#give-the-game-its-options-menu), and the seat is free. In a menu of your own it is `LocalPlayer::leave` |

A saved edit changes none of this: everybody plays on with the device they have. When you rewind to before somebody went
home, the next pad that joins takes up their character.

So somebody alone at the keyboard who picks up a pad and presses Start to pause stays one person: the
card asks, they press **B**, and the game pauses. A scene without `scene.players()`, such as a title, is
all menus, and any pad works it.

## Keep everybody in the picture

`Camera2d::fit(24.0, 14.0).keeping_us_in_view(40.0)` follows everybody at this machine. It shows 24
units across while they are together and up to 40 while they are apart, and somebody who runs further
than that leaves the picture. `Camera3d::looking_at(eye, target).keeping_us_in_view(30.0)` does the same
in 3D: it looks from the same side and stands back until it shows 30 metres where they are. With one
person here both follow them alone.

In the picture they share:

- **Frame functions run once**, as for one player. `frame.my_character()` and `MyInput` are the first
  player's. Loop over `Players` to show something for each.
- **Menus are everybody's.** A key of a `LocalActions` map, and the arrows and buttons that work a modal,
  are heard from whoever presses them.
- `rumble.of(player)` shakes that player's pad. `rumble.pulse(..)` alone is the first player's.
- `MyOffer` holds one question at a time: the first player's, then the next's. `offer.player()` says
  whose it is, for the title of your cards.
- `scene.pause_menu(PauseMenu::new())` is everybody's too. Any of them opens it and works it, and the controls and
  options they change are this machine's.

## Two on one keyboard

`LocalPlayers::up_to(2).halves_of_the_keyboard()` seats a second person at the keyboard, in a game
without a look. **Enter** joins. They have the arrows, Enter and the letters right of T, G and B, and the
first player the rest with the mouse. Bind each action for both hands.

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Paddle {
    #[bind(Keys::W_S, Keys::UP_DOWN, Pad::LEFT_STICK_Y)]
    slide: Axis,
    #[bind(Key::Space, Key::Enter, Pad::SOUTH)]
    serve: Button,
}

#[derive(Component)]
struct Bat {
    served: u32,
}

fn game() -> Game {
    let two = LocalPlayers::up_to(2).halves_of_the_keyboard();
    Game::new("Bats").local_players(two).scene(|scene: &mut Scene| {
        scene.players().spawn(bat).control(slide);
    })
}

fn bat(joined: Joined) -> impl Spawn {
    (Bat { served: 0 }, Transform2d::at(joined.player.index() * 20, 0))
}

fn slide(bat: &mut Bat, at: &mut Transform2d, paddle: &Paddle, tick: Tick) {
    at.position.y += paddle.slide * (tick.dt() * 10);
    if paddle.serve.pressed {
        bat.served += 1;
    }
}
```

`thrum check` refuses an action that lacks a key in either half and names it
([T0224](errors.md)). A key that one of them chooses in the options replaces the one on their own half. A pad that one of the two picks up is the second player's, and the keyboard is then
the first's alone.

## Draw your own lobby

The [standard lobby](multiplayer.md) lists who sits here and asks for pads. A lobby or a pause menu of
your own takes `LocalSeats`.

```rust
use thrum::prelude::*;

fn couch(mut ui: Ui, mut seats: LocalSeats) {
    ui.left(|ui| {
        for here in seats.iter() {
            let who = here.player().index() + 1;
            let with = match here.device() {
                _ if here.needs_a_pad() => "no pad",
                Device::Pad => "a pad",
                _ => "the keyboard",
            };
            ui.text(format!("Player {who} has {with}"));
            if who > 1 && ui.button(format!("Player {who} goes home")).clicked() {
                here.leave();
            }
        }
        if !seats.are_full() && seats.have_a_free_pad() {
            ui.text("Press Start to join");
        }
    });
    if let Some(pad) = seats.waiting() {
        seats.join(pad);
    }
}
```

- `iter()` is who sits here, the first player first, each a `LocalPlayer`. `leave()` frees their seat from
  the next tick on. When the first goes, the next has their place. The last one here stays.
- `waiting()` is the `PadId` of the pad that asks. **In a picture that reads it the question is yours, and no card is
  drawn**: the lobby above seats people as soon as they press Start. `join(pad)` seats them, and does
  nothing once the pad has a player or every seat is taken.

## Test it

A test plugs pads in and works each by itself. Nobody has a pad until something on it is pressed.

```rust
use thrum::prelude::*;

#[derive(Component)]
struct Runner;

#[derive(Actions)]
struct Run {
    #[bind(Keys::A_D, Pad::LEFT_STICK_X)]
    go: Axis,
}

fn game() -> Game {
    Game::new("Two").local_players(LocalPlayers::up_to(2)).scene(|scene: &mut Scene| {
        scene.players().spawn(runner).control(run);
    })
}

fn runner() -> impl Spawn {
    (Runner, Transform2d::at(0, 0))
}

fn run(at: &mut Transform2d, run: &Run) {
    at.position.x += *run.go;
}

#[test]
fn a_friend_joins_and_runs_the_other_way() -> Result {
    let mut game = game().test()?;
    game.screen().key(Key::D, true);
    game.step()?;

    let pad = game.plug_in_pad();
    for button in [Pad::START, Pad::SOUTH] {
        game.pad(pad).press(button);
        game.step()?;
    }
    let friend = game.players().iter().nth(1).expect("a second player");
    game.pad(pad).stick(Pad::LEFT_STICK, -1.0, 0.0);
    game.step_ticks(10)?;
    let theirs = game.get::<Transform2d>(game.character(friend)?)?;
    let mine = game.get::<Transform2d>(game.character(Player::FIRST)?)?;
    assert!(theirs.position.x < 0 && mine.position.x > 0);

    game.unplug(pad);
    game.screen().advance(seconds(0.02))?;
    assert!(game.screen().has_text("Player 2 has no pad"));
    Ok(())
}
```

`plug_in_pad` gives the pad's `PadId`, and `game.pad(pad)` is a `TestPad`: `press`, `hold`, `stick`, and `rumbles` for the pulses that pad was sent.
The keys of `game.screen()` are the keyboard's, whoever sits at it. An agent plays a second pad with
`"with_pad": 2` in [the `screen` tool](agent.md#play-as-a-player-does).

Next: [Invite friends to a match](invites.md)
