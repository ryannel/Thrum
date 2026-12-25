# Show a game's interface

A rule changes the world. A frame function reads the latest world and describes what this player sees.
Put the frame function on the scene with `scene.each_frame`. Its `Ui` is drawn on the Mac, in Chrome
and on the iPhone. The same description runs without a window in tests.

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

## Say what is there, and where

A frame function describes groups in nine places: `ui.top_left`, `ui.top_center`, `ui.center`,
`ui.bottom_right` and the others. The SDK sets them. You need to say nothing for these to hold:

- A line takes the width it needs. Past about sixty letters it wraps, balanced where it is centred.
- Groups make room for each other. Two in one place stand one under the other, one that would cover
  another moves up or down past it, and status that is too much for the screen is set smaller, to about
  half size. Text that is still cut or covered then is named on the console and
  [in your tests](#style-a-line-and-fade-it-in).
- A menu, a page or a list of buttons too tall for the picture keeps its size and scrolls: by a wheel, a
  finger, the keys and a pad. Its title stays, and the control with the focus is always in sight.
- Text keeps its share of the picture: 16 points of a wide picture's 720 from top to bottom, or of a
  tall one's 420 across. It never falls below what reads on the display in hand.
- Letters are drawn at the size they are shown, so a banner on a 4K screen is as sharp as a caption.

`ui.text`, `ui.title` and `ui.banner` say how much a line matters. A `Style` can name a size from the
same scale:

| Size | Points | For |
|---|---|---|
| `Size::Small` | 13 | a credit, a footnote |
| `Size::Text` | 16 | `ui.text`: hints, status, captions |
| `Size::Large` | 20 | a score, a line to read first |
| `Size::Title` | 28 | `ui.title`: a menu's name |
| `Size::Banner` | 56 | `ui.banner`: a level's name, a win |
| `Size::Poster` | 96 | a page's title: the name of the game |

A group with a banner stands on the scene with no panel, and its letters cast a soft shadow. A banner
too wide for a phone is drawn smaller before it wraps.

To see a screen as another display shows it, ask for the picture:

```sh
thrum shot target/wide.png --size 1920x1080
thrum shot target/phone.png --size 1170x2532 --density 3
```

## Choose how it all looks

Every panel, button, prompt and bar takes its look from one `Theme`, set on the game. Name what should
differ from the SDK's own look and leave the rest:

```rust
use thrum::prelude::*;

fn game() -> Game {
    Game::new("Lanterns")
        .theme(
            Theme::new()
                .ink(Color::hex(0xfff3e0))
                .accent(Color::hex(0xffb347))
                .panel(Color::hex(0x24160f))
                .border(2.0, Color::hex(0x8a5a34))
                .corner(4.0),
        )
        .scene(|scene: &mut Scene| { scene.each_frame(status); })
}

fn status(mut ui: Ui<'_>) {
    ui.top_left(|ui| ui.text("Lanterns 3 of 8"));
}
```

`.padding(points)` sets the space inside a panel and `.scale(1.25)` draws the whole interface larger.
A player who needs larger words has [their own option](#give-the-game-its-options-menu) for it.
`.font(include_bytes!("../assets/Nunito.ttf"))` sets every text in your own TrueType or OpenType file,
and `.heading_font(..)` gives titles, buttons and keys another. A picture drawn while you edit the
theme takes it at the next reload.

## Style a line and fade it in

`ui.text`, `ui.title` and `ui.banner` return a `TextView`. Call `.style(s)` on it to give that line a
`Style` for this picture: `.color(c)`, `.alpha(a)` from 0 to 1, `.align(Align::Left)`, `Align::Center`
or `Align::Right`, `.size(Size::Large)`, `.tabular()` for digits that keep their width, and
`.panel(Panel::None)` or `.panel(Panel::Color(c))` in place of the theme's panel. Text is centred in
the middle column, a modal and a page, and at the left elsewhere, unless a style says otherwise.
`ui.styled(s, |ui| ..)` gives a style to every text and title described inside it; a control's label,
a bar, a prompt and the title of a modal or page keep their looks.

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
        ui.banner("The Long Tide").style(Style::new().color(GOLD));
    });
}

fn story(mut ui: Ui<'_>, story: Res<'_, Story>, frame: Frame) {
    let line = Style::new().panel(Panel::None);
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
- The SDK's font, Roboto, draws Latin with its accents, Greek, Cyrillic, Vietnamese, currency signs,
  common punctuation and the arrows. A character it lacks draws as an empty box, so a game in another
  script brings a font that has it.
- `screen.texts()` in a test lists each text in the picture as a `ShownText`, with its colour,
  opacity, alignment, size, digits and panel; [Test a game](testing.md) shows the test screen.
- `screen.cut_text([1170, 2532], 3.0)?` names each text that is cut or covered in a picture of that
  size on a display of that density, the numbers a shot's `--size` and `--density` give. This only
  happens when a screen says far too much at once. A game that runs says the same on the console.
  Hold every screen to it on the displays you ship to, with a phone's own density, since a phone sets
  text larger for its size:

```rust
use thrum::prelude::*;

fn hint(mut ui: Ui<'_>) {
    ui.bottom_center(|ui| ui.text("Push the weight onto the plate to open the gate"));
}

#[test]
fn nothing_is_cut_on_any_screen() {
    let mut game = Game::new("Rollaway")
        .scene(|scene: &mut Scene| { scene.each_frame(hint); })
        .test()
        .unwrap();
    let laptop = [([960, 540], 1.0), ([1920, 1080], 1.0), ([3840, 2160], 2.0)];
    let phone = [([1170, 2532], 3.0), ([2532, 1170], 3.0)];
    for (size, density) in laptop.into_iter().chain(phone) {
        assert!(game.screen().cut_text(size, density).unwrap().is_empty());
    }
}
```

## Give the game its options menu

A player expects Escape, the menu button of a pad and a button on a phone to stop the game and offer its
options. One line on the scene gives them all of it:

```rust
use thrum::prelude::*;

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK, Touch::stick())]
    go: Stick,
    #[bind(Key::Space, Pad::SOUTH, Touch::button("Jump"))]
    jump: Button,
    #[bind(Key::R, Pad::LEFT_TRIGGER)]
    #[label("Run")]
    #[hold]
    sprint: Button,
}

fn island(scene: &mut Scene) {
    scene.pause_menu(PauseMenu::new());
}
```

The pause has **Resume**, **Options** and, in a window of its own, **Quit**. Where several [play
together](together.md) it has a way home for each friend. The options have a page for each part that this game
and this device can really offer:

| Page | What is on it |
|---|---|
| Sound | The three volumes of [`Mix`](sound.md#let-the-player-set-the-volume), in a game with sound |
| Controls | How fast each look turns and which way, then every action with its key and its button. The player chooses one and presses the new one; a clash names the other action |
| Picture | Full screen, brightness in a lit scene, how many particles, and on a Mac with a fast display 60 pictures a second to save power |
| Accessibility | The size of the words, how much shakes and flashes, and pressing once instead of holding |
| Game | [The game's own options](#offer-the-games-own-options) |

Every page ends with **Reset to defaults**. What the player chooses is kept on their machine. A page with nothing
to change is left out, so a phone has no key to choose.

- An action is named by its field, `jump` as "Jump", unless `#[label("..")]` gives other words. `#[hold]` marks
  a button that is held for as long as it works, such as a sprint or an aim. A player who can't hold a button
  presses it once to start and again to end, and the rules see no difference.
- The camera's `shake` and a look's `flash` are scaled by the player's choice before they are drawn. A shake or a
  flash of your own making, such as one in a shader, reads `Screen<Accessibility>`: its `shake` and `flashes` run
  from none to all, `text_size` is a `TextSize` and `hold` a `Holding`.
- `.without(OptionsPart::Picture)` leaves a part out. `.page("Credits", credits)` adds a page of your own after
  the others, and `.button("Give up", give_up)` a button to the pause. Both take an ordinary frame function.

On a title page there is nothing to pause. Put the same line on its scene and open the options from a button:

```rust
use thrum::prelude::*;

fn title(scene: &mut Scene) {
    scene.each_frame(front);
    scene.pause_menu(PauseMenu::new().page("Credits", credits));
}

fn front(mut ui: Ui<'_>, mut options: Options<'_>) {
    ui.page("Skylark", |ui| {
        if ui.button("Options").clicked() {
            options.open();
        }
    });
}

fn credits(mut ui: Ui<'_>) {
    ui.text("Made by two people and a dog");
}
```

The menu stands alone: while it is open, no page, status or prompt of yours is drawn. `options.is_open()` says so to a
frame function that draws something else over the scene, such as a crosshair of its own.

For a menu of your own, `Options` draws each part where you want it: `options.sound(ui)`, `controls`, `picture`,
`accessibility`, `game`, and `options.show::<Rules>(ui)` for one type.

## Offer the game's own options

An option is a value the player chooses, such as subtitles or the difficulty. Declare the values together as
`#[derive(Settings)]` and register the type: `.local_options` for what changes this screen, `.options` for what
changes the world.

```rust
use thrum::prelude::*;

#[derive(Data, Default, Copy)]
enum Difficulty {
    Gentle,
    #[default]
    Fair,
    #[label("Without mercy")]
    Hard,
}

#[derive(Settings)]
struct Rules {
    #[choice]
    difficulty: Difficulty,
    #[slider(1..=9, step = 1, default = 3)]
    lives: Num,
}

#[derive(Settings)]
#[label("Words")]
struct Subtitles {
    #[toggle(default = true, label = "Show subtitles")]
    shown: bool,
    #[slider(0.0..=1.0, step = 0.1, default = 0.6)]
    backdrop: f32,
}

fn game() -> Game {
    Game::new("Skylark")
        .options::<Rules>()
        .local_options::<Subtitles>()
        .scene(play)
}

fn play(scene: &mut Scene) {
    scene.pause_menu(PauseMenu::new());
    scene.each_frame(speech);
}

fn speech(mut ui: Ui<'_>, subtitles: Screen<'_, Subtitles>) {
    if subtitles.shown {
        ui.bottom_center(|ui| ui.text("Mind the third stone").style(
            Style::new().panel(Panel::Color(Color::rgba(0.0, 0.0, 0.0, subtitles.backdrop))),
        ));
    }
}
```

- A rule reads the world's options as `Res<Rules>`, and a frame function reads the screen's as
  `Screen<Subtitles>`. In a match everybody plays by the host's `Rules`, and only the host can change them.
- They are read back before the first tick, so a game starts as its player left it. A stored value outside today's
  range moves to the nearest one in it.
- `.settings` and `.local_settings` are for you: [values you tune](tools.md#tune-the-controls-already-in-your-game)
  while the game runs. A player never sees them, they are not kept, and an exported game has no panel for them.

`Ui` has the three controls themselves. Each takes the value it changes:

```rust
use thrum::prelude::*;

#[derive(Data, Default, Copy)]
enum Ship { #[default] Kestrel, Heron }

struct Hangar { ship: Ship, fuel: f32, lights: bool }

impl Default for Hangar {
    fn default() -> Self { Self { ship: Ship::Kestrel, fuel: 60.0, lights: true } }
}

fn hangar(mut ui: Ui<'_>, mut hangar: Screen<'_, Hangar>) {
    ui.modal("Hangar", |ui| {
        ui.choice("Ship", &mut hangar.ship);
        ui.slider("Fuel", &mut hangar.fuel, 0.0..=100.0).step(5.0).unit("%");
        ui.toggle("Lights", &mut hangar.lights);
    });
}
```

A pointer or a finger drags a slider and presses the rest. With keys or a pad, up and down move the focus, left and
right change the value, and `Pad::SOUTH` turns a toggle or takes the next choice. `ui.slider`, `ui.toggle` and
`ui.choice` return a `SliderView`, a `ToggleView` and a `ChoiceView`. Each has `.enabled(false)`, a `.key(..)` of its
own as a button has, and `.changed()`.

An enum without fields that derives `Data` is a `Choice`. A player reads its variants as words, `VeryFast` as "Very
fast", unless `#[label("..")]` gives others. With `use thrum::Choice`, `Ship::LABELS` has them all.

## Make a menu of your own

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

`ui.page` takes the whole screen for a title page, a result page or an ending. Its title is a poster,
and what follows stands under it on the scene, which darkens a little so that everything reads. It
holds the keys, the pad and the pointer as a modal does, so its buttons work with all three at once.

Use a scene for each page. Set `accepts` on a scene that lets its screen start or restart play. Rules
end the run through `Scenes`, passing the score to the result scene, which keeps it until Play again
asks for a new run. This is the frame of a whole game, with the same island behind each page:

```rust
use thrum::prelude::*;

#[derive(Scene, Default)]
struct Title;
#[derive(Scene)]
struct Play;
#[derive(Scene)]
struct Results { embers: u32, time: Seconds }

#[derive(Actions)]
struct Walk {
    #[bind(Keys::WASD, Pad::LEFT_STICK)]
    step: Stick,
    #[bind(Key::Space, Pad::SOUTH)]
    jump: Button,
}

const FLAME: Color = Color::hex(0xffb347);

fn game() -> Game {
    Game::new("Beacon")
        .theme(Theme::new().accent(FLAME))
        .scene(title)
        .scene(play)
        .scene(results)
}

fn title(scene: &mut Scene<Title>) {
    scene.accepts::<Play>();
    island(scene);
    scene.each_frame(front);
}

fn front(mut ui: Ui<'_>, mut request: Request<'_>) {
    ui.page("Beacon", |ui| {
        ui.text("Carry five embers up the ridge before the Sun goes down");
        if ui.button("Play").clicked() {
            request.scene(Play);
        }
        ui.prompt(Walk::STEP).caption("Walk");
        ui.prompt(Walk::JUMP).caption("Jump");
    });
}

fn play(scene: &mut Scene<Play>) {
    island(scene);
    scene.rules(finish);
}

fn finish(tick: Tick, mut scenes: Scenes<'_>) {
    if tick.in_scene() >= seconds(10) {
        scenes.go_to(Results { embers: 5, time: tick.in_scene() });
    }
}

fn results(scene: &mut Scene<Results>) {
    scene.accepts::<Play>();
    island(scene);
    scene.each_frame(score);
}

fn score(mut ui: Ui<'_>, result: Res<'_, Results>, mut request: Request<'_>) {
    ui.page("Beacon lit", |ui| {
        ui.time(result.time.num().f32()).style(Style::new().size(Size::Banner).color(FLAME));
        ui.text(format!("{} embers carried", result.embers));
        if ui.button("Play again").clicked() {
            request.scene(Play);
        }
    });
}

/// The same place behind every page.
fn island<S: thrum::SceneType>(scene: &mut Scene<S>) {
    scene.sky(Sky::clear().sun(14.0, 120.0));
    scene.ground(Ground::flat().material(Material::matte(Color::hex(0x0f4a57)).roughness(0.15)));
    scene.camera(Camera3d::looking_at([5.0, 2.2, 11.0], [0.0, 2.8, 0.0]));
    scene.on_enter(build);
}

fn build(mut entities: Entities<'_>) {
    for (x, height, z) in [(-4, 3, -5), (0, 5, -8), (4, 2, -4)] {
        entities.spawn((
            Transform3d::at(x, Num::from(height) / 2, z),
            Model::cuboid(3, height, 3).material(Material::matte(Color::hex(0xd8583a))),
        ));
    }
}
```

Put named rules such as `ask`, `award`, `finish` and `build` inside your declared rules module when
running the game from the tool. See [Write your first rule](rules.md) for the module declaration.
Use [Run on the Mac and in Chrome](run.md) to play both versions.

```sh
thrum run --web
```
