use thrum::prelude::*;

mod art;
mod rules;

pub fn game() -> Game {
    Game::new("Swarm")
        .add(rules_module!(crate::rules))
        .max_entities(736)
        .multiplayer(Multiplayer::players(1..=4))
        .save(rules::capture)
        .lobby(
            Lobby::standard()
                .ready_up()
                .starts(rules::Arena)
                .continues::<rules::Journey>(Slot::AUTO),
        )
        .scene((rules::arena, screen))
        .scene(ended)
}

fn ended(scene: &mut Scene<rules::Ended>) {
    scene.background(Color::rgb(0.030, 0.044, 0.071));
    scene.each_frame(|mut ui: Ui<'_>| {
        ui.center(|ui| {
            ui.banner("Defeat");
            ui.text("The last hero fell.");
        });
    });
}

fn screen(scene: &mut Scene<rules::Arena>) {
    scene.background(Color::rgb(0.030, 0.044, 0.071));
    scene.camera(Camera2d::fit(24.0, 17.0));
    scene.each_frame(hud);
    scene.each_frame(upgrade_cards);
    // Escape, a pad's menu button or the button on a phone opens the player's options.
    scene.pause_menu(PauseMenu::new());
}

fn hud(
    mut ui: Ui<'_>,
    wave: Res<'_, rules::Wave>,
    players: Players<'_>,
    heroes: Query<'_, (&Player, &rules::Hero)>,
) {
    ui.top_left(|ui| {
        ui.title(format!("Wave {}", wave.number));
        let count = players.count();
        let label = if count == 1 { "player" } else { "players" };
        ui.text(format!("{count} {label} / {} followers", wave.count));
        ui.text(format!("Hits {} / Kills {}", wave.hits, wave.kills));
        ui.text(format!("Gems {}", wave.gems));
        ui.text(format!("Upgrades {:?}", wave.upgrades));
        let mut damage = [0; 4];
        for (player, hero) in &heroes {
            damage[player.index() as usize] = hero.damage;
        }
        ui.text(format!("Damage {damage:?}"));
    });
}

#[derive(LocalActions)]
struct UpgradeKeys {
    #[bind(Key::U)]
    more_damage: Button,
}

fn upgrade_cards(mut ui: Ui<'_>, mut offer: MyOffer<'_, rules::Upgrade>, players: Players<'_>) {
    let Some(open) = offer.open() else { return };
    let title = if players.count() > 1 {
        format!("Player {}, choose an upgrade", offer.player().index() + 1)
    } else {
        "Choose an upgrade".to_owned()
    };
    ui.modal(title, |ui| {
        for upgrade in open.choices() {
            let (label, detail) = match upgrade {
                rules::Upgrade::FasterFire => ("Faster fire", "Shorter time between shots"),
                rules::Upgrade::MoreDamage => ("More damage", "A stronger shot (U)"),
                rules::Upgrade::Heal => ("Heal", "Restore full health"),
            };
            let card = ui.card(label, detail).key(upgrade);
            let chosen = if matches!(upgrade, rules::Upgrade::MoreDamage) {
                card.pressed_by(UpgradeKeys::MORE_DAMAGE).chosen()
            } else {
                card.chosen()
            };
            if chosen {
                offer.choose(upgrade.clone());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crowd_plays_alone() -> Result {
        let mut game = game().test()?;
        game.screen().click("Play alone")?;
        game.step_for(seconds(5.5))?;
        assert!(game.in_scene::<rules::Arena>());
        assert_eq!(game.players().count(), 1);
        assert!(game.my_character().is_ok());
        assert!(game.resource::<rules::Wave>()?.kills > 0);
        game.screen().choose(rules::Upgrade::MoreDamage)?;
        game.step_for(seconds(4.5))?;
        assert_eq!(game.resource::<rules::Wave>()?.number, 2);
        assert_eq!(game.resource::<rules::Wave>()?.upgrades, [1, 0, 0, 0]);
        Ok(())
    }

    #[test]
    fn crowd_ends_after_the_last_hero_falls_alone_and_in_a_match() -> Result {
        let mut solo = game().test()?;
        solo.screen().click("Play alone")?;
        solo.step_until(seconds(60), |game| Ok(game.in_scene::<rules::Ended>()))?;
        let ended = solo.scene::<rules::Ended>()?;
        assert!(ended.wave > 0 && ended.kills > 0);
        println!("Solo defeat at tick {}: {ended:?}", solo.committed_tick());
        solo.step_for(seconds(10))?;
        assert_eq!(solo.scene::<rules::Ended>()?, ended);

        let mut table = TestMatch::new(game)?;
        let guest = table.join(Link::delayed(seconds(0.12)))?;
        table.step_for(seconds(0.5))?;
        table.host().start()?;
        for _ in 0..60 {
            table.step_for(seconds(1))?;
            if table.host().in_scene::<rules::Ended>() {
                break;
            }
        }
        let ended = table.host().scene::<rules::Ended>()?;
        assert!(ended.wave > 0 && ended.kills > 0);
        println!(
            "Match defeat at tick {}: {ended:?}",
            table.host().committed_tick()
        );
        table.step_for(seconds(10))?;
        assert_eq!(table.host().scene::<rules::Ended>()?, ended);
        assert_eq!(table.peer(guest).scene::<rules::Ended>()?, ended);
        assert!(table.digests_agree());
        println!("Host and delayed guest still agree on the defeat and digest ten seconds later");
        Ok(())
    }

    #[test]
    fn crowd_keeps_playing_while_one_hero_is_up() -> Result {
        let mut table = TestMatch::new(game)?;
        let guest = table.join(Link::default())?;
        table.step_for(seconds(0.5))?;
        table.host().start()?;
        table.step_for(seconds(0.5))?;
        let first = table.host().my_character()?;
        let last = table.peer(guest).my_character()?;
        table.set(first, rules::Health(0))?;
        table.step_for(seconds(0.5))?;
        assert!(table.host().in_scene::<rules::Arena>());
        assert!(table.peer(guest).in_scene::<rules::Arena>());
        assert!(table.host().get::<rules::Health>(last)?.0 > 0);
        table.set(last, rules::Health(0))?;
        table.step_for(seconds(0.5))?;
        assert_eq!(
            table.host().scene::<rules::Ended>()?,
            table.peer(guest).scene::<rules::Ended>()?
        );
        assert!(table.digests_agree());
        Ok(())
    }
}
