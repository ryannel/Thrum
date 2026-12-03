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
