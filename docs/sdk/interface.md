# Show a game's interface

A rule changes the world. A frame function reads the latest world and describes what this player sees.
Put the frame function on the scene with `scene.each_frame`. The default SDK features draw its `Ui`
on the Mac and in Chrome. The same description runs without a window in tests.

Start with a crowd and status display, or add the following functions to a game you already have.

```sh
thrum new crowd --template top-down
cd crowd
thrum check
thrum run
```

## Show status over play

Keep the wave and health in a resource. Read the game's clock from `Frame` instead of counting
pictures or copying time from a rule. The displayed clock stops when the game pauses.

```rust
use thrum::prelude::*;

#[derive(Resource)]
struct Run { wave: u32, health: u16 }

fn arena(scene: &mut Scene) {
    scene.resource(Run { wave: 1, health: 100 });
    scene.each_frame(status);
}

fn status(mut ui: Ui<'_>, run: Res<'_, Run>, frame: Frame) {
    ui.top_left(|ui| {
        ui.text(format!("Wave {}", run.wave));
        ui.bar(f32::from(run.health) / 100.0);
        ui.time(frame.in_scene());
    });
}
```

A frame function reads the world as the last tick left it: `Query` for components, `Res` for resources,
`Phase` for [the scene's phase](rules.md#split-a-scene-into-phases) and `Events` for what rules sent.

## Style a line and fade it in

`ui.text` and `ui.title` return a `TextView`. Call `.style(s)` on it to give that line a `Style` for
this picture: `.color(c)`, `.alpha(a)` from 0 to 1, `.align(Align::Center)` or `Align::Right`,
`.size(Size::Title)` or `Size::Text`, `.tabular()` for digits that keep their width, and
`.panel(Panel::None)` or `.panel(Panel::Color(c))` in place of the default dark panel. A line with no
style is drawn as before. `ui.styled(s, |ui| ..)` gives a style to every text and title described
inside it; a control's label, a bar, a prompt and a modal's title keep their looks.

A style lasts one picture, so a line fades when a frame function sets its opacity from a clock the
world already keeps. Start a `Timer` in a rule and read its fraction in the frame:

```rust
use thrum::prelude::*;

const GOLD: Color = Color::rgb(1.0, 0.7, 0.2);

#[derive(Resource)]
struct Story { shown: Timer }

fn shore(scene: &mut Scene) {
    scene.resource(Story { shown: Timer::IDLE });
    scene.rules(begin);
    scene.each_frame(title);
    scene.each_frame(story);
}

fn begin(tick: Tick, mut story: ResMut<'_, Story>) {
    if tick.in_scene() == seconds(1) {
        story.shown.start(tick, seconds(2));
    }
}

fn title(mut ui: Ui<'_>) {
    ui.top_center(|ui| {
        ui.title("The Long Tide")
            .style(Style::new().color(GOLD).align(Align::Center).panel(Panel::None));
    });
}

fn story(mut ui: Ui<'_>, story: Res<'_, Story>, frame: Frame) {
    let line = Style::new().align(Align::Center).panel(Panel::None);
    ui.bottom_center(|ui| {
        ui.text("The lamps went out one by one.")
            .style(line.alpha(frame.fraction(&story.shown)));
    });
}
```

- The timer is idle until the rule starts it, and an idle timer's fraction is 0, so the line is not
  drawn before then. At opacity 0 a line and its panel add nothing to the picture.
- Colours are linear values, and the interface blends in linear light, as sprites do: white at half
  opacity over black shows as 188 of 255, not 128, and a fading line keeps its hue.
- Alignment places the line's advance box, so the ink of a centred line stands off its place by the
  side bearings of its first and last letters.
- What is described later is drawn over what is described earlier, so a caption described after the
  status display covers its panel where they overlap.
- The SDK's font draws the Latin letters of Western and Central Europe and common punctuation, the
  middle dot among them. A character it lacks draws as an empty box.
- `screen.texts()` in a test lists each text in the picture as a `ShownText`, with its colour,
  opacity, alignment, size, digits and panel; [Test a game](testing.md) shows the test screen.

## Pause and resume

Use a context-free local action so Escape works both in play and in the menu. A modal keeps direction
and activation with the menu. Add `.pausing()` when play should stand still as well.

```rust
use thrum::prelude::*;

#[derive(LocalActions)]
struct Local {
    #[bind(Key::Escape)]
    menu: Button,
}

fn arena(scene: &mut Scene) {
    scene.each_frame(menu);
}

fn menu(mut ui: Ui<'_>, input: MyInput<'_, Local>, mut open: Screen<'_, bool>) {
    if input.menu.pressed {
        *open = !*open;
    }
    if *open {
        ui.modal("Paused", |ui| {
            if ui.button("Resume").clicked() {
                *open = false;
            }
        }).pausing();
    }
}
```

## Let the player choose an upgrade

Open offers in rules. The player chooses one of the offered values, and a rule awards only the
accepted answer. A card's key comes from its value so adding a neighbour doesn't change its identity.
Use `.even_when_paused()` on the award rule when the modal pauses play. Without it, a valid reply
waits until the game resumes.

```rust
use thrum::prelude::*;

#[derive(Data, Copy)]
enum Upgrade { Shield, Speed }

#[derive(Resource, Default)]
struct Build { shields: u32, speed: u32 }

fn arena(scene: &mut Scene) {
    scene.resource(Build::default());
    scene.on_enter(ask);
    scene.rules(award.even_when_paused());
    scene.each_frame(cards);
}

fn ask(mut offers: Offers<'_, Upgrade>) {
    offers.open(Offer::to_each_player().choices([Upgrade::Shield, Upgrade::Speed]));
}

fn award(mut offers: Offers<'_, Upgrade>, mut build: ResMut<'_, Build>) {
    for answer in offers.accept() {
        match answer.choice {
            Upgrade::Shield => build.shields += 1,
            Upgrade::Speed => build.speed += 1,
        }
    }
}

fn cards(mut ui: Ui<'_>, mut offer: MyOffer<'_, Upgrade>) {
    let Some(hand) = offer.open() else { return };
    ui.modal("Choose an upgrade", |ui| {
        for upgrade in hand.choices() {
            let (title, detail) = match upgrade {
                Upgrade::Shield => ("Shield", "Take another hit"),
                Upgrade::Speed => ("Speed", "Move faster"),
            };
            if ui.card(title, detail).key(upgrade).chosen() {
                offer.choose(*upgrade);
            }
        }
        ui.status(offer.status());
    }).pausing();
}
```

Notice:

- `ui.modal` returns a `Modal`. Its one option, `.pausing()`, holds the game clock while the modal
  is shown. In a match every player's pausing modal holds it, and the match plays on when the last
  closes ([Let players pause a match](multiplayer.md#let-players-pause-a-match)). `Pause::off()` ends
  no modal's hold. A modal takes the keys and the pad for itself: the play action map reads idle, the D-pad
  moves the focus, `Pad::SOUTH` activates and `Pad::EAST` cancels.
- `ui.button` and `ui.card` return a `ButtonView`. Configure it before you read it:
  `.key(value)` gives the control a stable identity in its group, `.enabled(false)` greys it out, and
  `.pressed_by(Menu::SELECT)` also activates it from a local action. Then `.clicked()` for a button
  or `.chosen()` for a card reads and consumes the activation.
- An offer is world state. `offers.open` returns its `OfferId`; keep it to `close` the offer early.
  `Offer::to(player)` asks one player and `Offer::to_all()` puts one question to everyone as a vote,
  whose `Tally` counts the answers. `expires(tick)` and `until_phase_ends()` close an offer on their
  own.
- Each `Answer` from `offers.accept()` carries the `player`, the `offer` and the `choice`. A reply to
  a closed offer, or a choice that was not dealt, is never accepted, so the award rule needs no checks
  of its own.
- On the screen, `offer.open()` returns the player's oldest open question as a `Pending` hand, and
  `offer.status()` is an `OfferStatus`: `Waiting`, `Sending` while the reply is on its way, then
  `Taken`. `ui.status` shows it.
- To deal each player a different hand when their question comes up, use `choices_with` and a
  dealing function that takes `Asked`. [Read the player's controls](input.md) shows it with a vote.

## Show which button does what

A prompt shows the key or pad button for an action on the device the player last used.
`ui.prompt(Walk::JUMP)` draws one, where `Walk::JUMP` is the typed name of the `jump` field of the
`Walk` action map. It returns a `PromptView`; call `.caption("Jump")` on it to name what the action
does. The prompt shows `Space` until the player touches the pad, then the pad's face glyph, and it
follows the player's own bindings after a remap. See
[Show which button does what](input.md#show-which-button-does-what) for an example.

## Make a title page and result page

Use scenes for whole pages. Set `accepts` on a scene that lets its screen start or restart play.
Rules end the run through `Scenes`, passing the score to the result scene. The result retains that
value until Play again requests a new run.

```rust
use thrum::prelude::*;

#[derive(Scene, Default)]
struct Title;
#[derive(Scene)]
struct Play;
#[derive(Scene)]
struct Results { points: u32 }

fn game() -> Game {
    Game::new("Courier").scene(title).scene(play).scene(results)
}

fn title(scene: &mut Scene<Title>) {
    scene.accepts::<Play>();
    scene.each_frame(start);
}

fn start(mut ui: Ui<'_>, mut request: Request<'_>) {
    ui.modal("Courier", |ui| {
        if ui.button("Play").clicked() {
            request.scene(Play);
        }
    });
}

fn play(scene: &mut Scene<Play>) {
    scene.rules(finish);
}

fn finish(tick: Tick, mut scenes: Scenes<'_>) {
    if tick.in_scene() >= seconds(10) {
        scenes.go_to(Results { points: 12 });
    }
}

fn results(scene: &mut Scene<Results>) {
    scene.accepts::<Play>();
    scene.each_frame(score);
}

fn score(mut ui: Ui<'_>, result: Res<'_, Results>, mut request: Request<'_>) {
    ui.modal("Run complete", |ui| {
        ui.text(format!("Points {}", result.points));
        if ui.button("Play again").clicked() {
            request.scene(Play);
        }
    });
}
```

Put named rules such as `ask`, `award` and `finish` inside your declared rules module when
running the game from the tool. See [Write your first rule](rules.md) for the module declaration.
Use [Run on the Mac and in Chrome](run.md) to play both versions.

```sh
thrum run --web
```
