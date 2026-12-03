use crate::rules::{Results, Score, Start, carry, claim, deal};
use thrum::prelude::*;

fn main() -> Result {
    game().run()
}

pub fn game() -> Game {
    Game::new("Offer restore")
        .add(rules_module!(crate::rules))
        .scene(|scene: &mut Scene<Start>| {
            scene.on_enter(carry);
        })
        .scene(|scene: &mut Scene<Results>| {
            scene.resource(Score::default());
            scene.on_enter(deal);
            scene.rules(claim);
            scene.each_frame(status);
        })
}

fn status(mut ui: Ui<'_>, here: Res<'_, Results>, score: Res<'_, Score>) {
    ui.text("Offer restore before edit");
    ui.text(format!("Carried {:?}, current {:?}", here.0, score.current));
    ui.text(format!(
        "Attempts {}, stale {} / {}, current {} / {}",
        score.attempts,
        score.stale_accepted,
        score.stale_award,
        score.current_accepted,
        score.current_award
    ));
}

mod rules {
    use thrum::prelude::*;

    #[derive(Scene, Default)]
    pub struct Start;

    #[derive(Scene)]
    pub struct Results(pub OfferId);

    #[derive(Resource, Default)]
    pub struct Score {
        pub current: OfferId,
        pub attempts: u32,
        pub stale_accepted: bool,
        pub stale_award: u32,
        pub current_accepted: bool,
        pub current_award: u32,
    }

    pub fn carry(mut offers: Offers<'_, u32>, mut scenes: Scenes<'_>) {
        let old = offers.open(Offer::to_each_player().choices([41]));
        scenes.go_to(Results(old));
    }

    pub fn deal(
        mut offers: Offers<'_, u32>,
        mut players: PlayersMut<'_>,
        mut score: ResMut<'_, Score>,
    ) {
        players.add_bot();
        score.current = offers.open(Offer::to_each_player().choices([41]));
    }

    pub fn claim(
        mut offers: Offers<'_, u32>,
        players: Players<'_>,
        here: Res<'_, Results>,
        mut score: ResMut<'_, Score>,
    ) {
        let Some(bot) = players
            .iter()
            .find(|&p| players.status(p) == PlayerStatus::Bot)
        else {
            return;
        };
        match score.attempts {
            0 => {
                score.stale_accepted = offers.answer_for(bot, here.0, 41);
                score.stale_award = offers.accept().map(|answer| answer.choice).sum();
            }
            1 => {
                score.current_accepted = offers.answer_for(bot, score.current, 41);
                score.current_award = offers.accept().map(|answer| answer.choice).sum();
            }
            _ => return,
        }
        score.attempts += 1;
    }
}
