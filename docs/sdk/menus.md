# Make menus and pages

[Show a game's interface](interface.md) is about what is on the screen during play. This chapter is about what
stops it: the options menu, an inventory, a shop, a name to write, an upgrade to choose, and the pages before
and after a game.

A menu takes the keys and the pad for itself. You need to say nothing for these to hold:

- The focus begins on the first control and goes where an eye would go: up, down, left and right to the nearest
  one that way. `Pad::SOUTH` and Enter press it, `Pad::EAST` and Escape cancel.
- In a menu that [fades or slides in](interface.md#let-things-move-fade-and-answer), the first control has the focus as
  soon as it can be seen, unless the player has moved on by then.
- A direction that is held goes on. What is cut off, greyed out or faded away is never chosen.
- A menu, a page or a list of buttons too tall for the picture keeps its size and scrolls: by a wheel, a
  finger, the keys and a pad. Its title stays, and the control with the focus is always in sight.
- A finger, a pointer, the keys and a pad may be used in turn. The marks on prompts follow the last one.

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
| Picture | Full screen, brightness in a lit scene, how many particles, and on a Mac with a fast display 60 pictures a second to save power, or [every second picture made up](light3d.md#make-up-every-second-picture) |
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

## Show an inventory

Slots in a grid, and beside them what the chosen one is. `.focused()` says which slot the player is on, with any
device:

```rust
use thrum::prelude::*;

struct Item { picture: SpriteAsset, name: &'static str, says: &'static str }

const ITEMS: [Item; 2] = [
    Item { picture: SpriteAsset::new("items/lantern"), name: "Lantern", says: "Burns all night." },
    Item { picture: SpriteAsset::new("items/potion"), name: "Red potion", says: "Gives back a third of your health." },
];

#[derive(Resource)]
struct Bag { counts: [u32; 2] }

#[derive(Command)]
enum Wish { Use(u8) }

fn bag(mut ui: Ui<'_>, bag: Res<'_, Bag>, mut chosen: Screen<'_, usize>, mut outbox: Outbox<'_>) {
    ui.modal("Your bag", |ui| {
        ui.row(|ui| {
            ui.grid(4, |ui| {
                for at in 0..12 {
                    let item = ITEMS.get(at).filter(|_| bag.counts[at] > 0);
                    let slot = ui.slot(item.map(|item| item.picture)).key(at);
                    let slot = match item {
                        Some(item) => slot.called(item.name).count(bag.counts[at]),
                        None => slot,
                    };
                    if slot.focused() {
                        *chosen = at;
                    }
                    if slot.clicked() && item.is_some() {
                        let _ = outbox.send(Wish::Use(at as u8));
                    }
                }
            });
            ui.column(|ui| {
                if let Some(item) = ITEMS.get(*chosen) {
                    ui.image(item.picture).size(84.0);
                    ui.text(Words::new().strong(item.name));
                    ui.text(item.says);
                }
            })
            .width(190.0)
            .align(Align::Center);
        })
        .gap(20.0);
    });
}
```

- `ui.grid(4, ..)` stands four across, and three where that is all a phone has room for. Every cell is as wide as the
  widest.
- What the player does goes to a rule as [a command](multiplayer.md), so that the same bag works in a match.

## Make a list that scrolls

`ui.list(height, ..)` sets things under one another in no more height than that, and scrolls when there are more.
A tile is a button with whatever you like on it:

```rust
use thrum::prelude::*;

const COIN: SpriteAsset = SpriteAsset::new("items/coin");
const WARES: [(SpriteAsset, &str, u32); 3] = [
    (SpriteAsset::new("items/lantern"), "Lantern", 12),
    (SpriteAsset::new("items/potion"), "Red potion", 6),
    (SpriteAsset::new("items/sword"), "Short sword", 25),
];

#[derive(Command)]
enum Wish { Buy(u8) }

fn shop(mut ui: Ui<'_>, coins: Screen<'_, u32>, mut outbox: Outbox<'_>) {
    ui.modal("Oda's counter", |ui| {
        ui.list(300.0, |ui| {
            for (at, (picture, name, price)) in WARES.into_iter().enumerate() {
                let tile = ui.tile(name, |ui| {
                    ui.row(|ui| {
                        ui.image(picture).size(40.0);
                        ui.text(Words::new().strong(name));
                        ui.space();
                        ui.text(Words::new().strong(price.to_string()).picture(COIN));
                    });
                });
                if tile.key(name).enabled(*coins >= price).clicked() {
                    let _ = outbox.send(Wish::Buy(at as u8));
                }
            }
        })
        .width(400.0);
        if ui.button("Leave").clicked() { /* close the shop */ }
    });
}
```

The first words of `ui.tile` are what the button is called to tests, agents and a player who can't see it.
A button takes a picture before its words with `.icon(picture)`.

All of a list is laid out again whenever it scrolls or something in it changes, also what is out of sight. On a
Mac a hundred tiles like these take about a millisecond and a thousand take 14, so give a longer list pages or a
search.

## Let the player write a name

`ui.field` is a line to write in. It changes a `String` that you keep:

```rust
use thrum::prelude::*;

#[derive(Command)]
enum Wish { Call(Text<16>) }

fn who(mut ui: Ui<'_>, mut name: Screen<'_, String>, mut outbox: Outbox<'_>) {
    ui.modal("Who are you?", |ui| {
        let done = ui.field("Your name", &mut name).hint("Captain").most(16).entered();
        if ui.button("Begin").enabled(!name.is_empty()).clicked() || done {
            let _ = outbox.send(Wish::Call(Text::from(name.as_str())));
        }
    });
}
```

- With a keyboard the player types as soon as the field has the focus. The arrows, Home, End, backspace and
  pasting work, and none of it reaches the hero.
- On a phone the system's own keyboard comes up when the field is touched, and the menu moves up so that the field stays
  in sight above it. Held sideways, a phone has less than half of its picture left then, and a logo over the field
  scrolls away until the player is done.
- With a pad, `Pad::SOUTH` opens a sheet of letters. `Pad::EAST` puts it away with what was written, and so does a letter
  typed on a keyboard, which goes into the field.
- `.entered()` says that the player is done: Enter, or Done on a phone or on the sheet. A `FieldView` also has
  `.changed()`, `.enabled(false)` and `.key(..)`. `.most(letters)` is 32 unless it says so, and `.hint(words)` stands
  there faintly while nothing is written.
- During play, press the field to write in it. Escape gives the keys back.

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

For a drawn logo in place of the written title, start the page with a picture and say what it is called. Pictures
and fields stand among the buttons, and `ui.at` puts a line in a corner of the page:

```rust
use thrum::prelude::*;

const LOGO: SpriteAsset = SpriteAsset::new("title/beacon");

fn front(mut ui: Ui<'_>, mut name: Screen<'_, String>) {
    let new = ui.arriving("logo");
    ui.page("", |ui| {
        ui.image(LOGO).size(560.0).alpha(new).called("Beacon");
        ui.field("Your name", &mut name).hint("Ada").most(14);
        if ui.button("Play").icon(SpriteAsset::new("hud/play")).clicked() { /* go to the play scene */ }
        ui.at([1.0, 1.0], |ui| ui.text("Version 0.3").style(Style::new().size(Size::Small)));
    });
}
```

## Know what a player who can't see it hears

VoiceOver on the Mac and the iPhone, and a screen reader in Chrome, read every menu, page and status of a game and
press its controls. You write nothing for it. What they say is what you wrote: a text's words, a button's label, a
slider and its value, and a picture by its name or by what `.called(..)` says. An agent reads the same words with the
[`screen` tool](agent.md), and a test with `screen.texts()`, so a picture with no good name is hard for all of them.

- Call an image by what it means, `.called("Three lives left")`, and not by what it looks like.
- An image that only decorates has `.called("")` and is left out.
- During play the status, the slots and the names over heads are there to be read too, and nothing speaks by itself.

```sh
thrum run --web
```
