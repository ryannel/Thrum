use rules::{Award, Upgrade, deal, hero, steer, take};
use thrum::prelude::*;

fn main() -> Result {
    game().run()
}

pub fn game() -> Game {
    Game::new("Upgrade Cards")
        .add(rules_module!(crate::rules))
        .resource(Award::default())
        .scene(|scene: &mut Scene| {
            scene.background(Color::rgb(0.041, 0.083, 0.125));
            scene.camera(Camera2d::fit(14.0, 9.0));
            scene.players().spawn(hero).control(steer);
            scene.on_enter(deal);
            scene.rules(take.even_when_paused());
            scene.each_frame(score);
            scene.each_frame(show);
        })
}

#[derive(LocalActions)]
struct Local {
    #[bind(Key::C)]
    insert: Button,
    #[bind(Key::Escape)]
    menu: Button,
}

fn score(mut ui: Ui<'_>, award: Res<'_, Award>) {
    ui.top_left(|ui| ui.text(format!("Award {} / {}", award.value, award.count)));
}

fn show(
    mut ui: Ui<'_>,
    mut offer: MyOffer<'_, Upgrade>,
    keys: MyInput<'_, Local>,
    mut state: Screen<'_, Menu>,
) {
    if keys.insert.pressed {
        state.insert = true;
    }
    if keys.menu.pressed {
        state.menu = !state.menu;
    }
    if let Some(hand) = offer.open() {
        ui.modal("Choose an upgrade", |ui| {
            for upgrade in hand.choices() {
                let (name, detail) = match upgrade {
                    Upgrade::A => ("A  /  Aegis", "Block another hit"),
                    Upgrade::C if state.insert => ("C  /  Current", "Move through the crowd"),
                    Upgrade::C => continue,
                    Upgrade::B => ("B  /  Bloom", "Recover one shield"),
                };
                if ui.card(name, detail).key(upgrade).chosen() {
                    offer.choose(*upgrade);
                }
            }
        })
        .pausing();
    } else if state.menu {
        ui.modal("Paused", |ui| {
            if ui.button("Resume").clicked() {
                state.menu = false;
            }
        })
        .pausing();
    }
}

#[derive(Default)]
struct Menu {
    insert: bool,
    menu: bool,
}

mod rules {
    use thrum::prelude::*;

    #[derive(Data, Copy)]
    pub enum Upgrade {
        A,
        C,
        B,
    }

    #[derive(Resource, Default)]
    pub struct Award {
        pub value: u32,
        pub count: u32,
    }

    #[derive(Actions)]
    pub struct Walk {
        #[bind(Keys::WASD, Keys::ARROWS)]
        pub direction: Stick,
        #[bind(Mouse::look_x())]
        pub heading: Heading,
    }

    pub fn deal(mut offers: Offers<'_, Upgrade>) {
        offers.open(Offer::to(Player::FIRST).choices([Upgrade::A, Upgrade::C, Upgrade::B]));
    }

    pub fn take(mut offers: Offers<'_, Upgrade>, mut award: ResMut<'_, Award>) {
        for answer in offers.accept() {
            award.count += 1;
            award.value = match answer.choice {
                Upgrade::A => 17,
                Upgrade::C => 23,
                Upgrade::B => 41,
            };
        }
    }

    pub fn hero() -> impl Spawn {
        (
            Transform2d::at(-4, 0),
            Shape2d::triangle(1.0).color(Color::rgb(0.18, 0.93, 0.8)),
        )
    }

    pub fn steer(at: &mut Transform2d, walk: &Walk, tick: Tick) {
        at.position += walk.direction * (Num::from(7) * tick.dt());
    }
}
