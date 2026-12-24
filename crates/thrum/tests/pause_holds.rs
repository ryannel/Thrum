//! GAME-SDK WP114: a match stays paused while any player's pausing modal is open, and
//! plays on when the last one closes. Games written against the public API alone, with
//! no window, at 60 ticks a second.

use thrum::prelude::*;
use thrum::{Recording, RulesModule, TestGame};

/// The game's own clock: one per tick that is not paused.
#[derive(Resource, Default)]
struct Night {
    clock: u32,
    hands: u32,
    awarded: [u32; 4],
}

#[derive(Data, Copy)]
enum Gift {
    Ember,
    Wick,
}

#[derive(LocalActions)]
struct Keys {
    #[bind(Key::P)]
    on: Button,
    #[bind(Key::O)]
    off: Button,
}

/// A hand is dealt every three seconds of the game's clock, a second and a half in.
const HAND_EVERY: u32 = 180;
const HAND_AT: u32 = 90;
const TICK: f64 = 1.0 / 60.0;

mod rules {
    use super::{Gift, HAND_AT, HAND_EVERY, Night};
    use thrum::prelude::*;

    pub(super) fn deal(mut night: ResMut<'_, Night>, mut offers: Offers<'_, Gift>) {
        night.clock += 1;
        if night.clock % HAND_EVERY == HAND_AT {
            night.hands += 1;
            offers.open(Offer::to_each_player().choices([Gift::Ember, Gift::Wick]));
        }
    }

    pub(super) fn award(mut offers: Offers<'_, Gift>, mut night: ResMut<'_, Night>) {
        for answer in offers.accept() {
            night.awarded[answer.player.index() as usize] += 1;
        }
    }
}

/// The cards, as the book's interface chapter writes them.
fn cards(mut ui: Ui<'_>, mut offer: MyOffer<'_, Gift>) {
    let Some(hand) = offer.open() else { return };
    ui.modal("Choose a gift", |ui| {
        for gift in hand.choices() {
            let (title, detail) = match gift {
                Gift::Ember => ("Ember", "Burn brighter"),
                Gift::Wick => ("Wick", "Burn longer"),
            };
            if ui.card(title, detail).key(gift).chosen() {
                offer.choose(*gift);
            }
        }
        ui.status(offer.status());
    })
    .pausing();
}

/// Who the match waits for, and the switch on two local keys.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the SDK supplies frame parameters by value"
)]
fn banner(mut ui: Ui<'_>, pause: Pause<'_>, keys: MyInput<'_, Keys>) {
    if keys.on.pressed {
        pause.on();
    }
    if keys.off.pressed {
        pause.off();
    }
    if let Some(player) = pause.by() {
        ui.text(format!("Paused by player {}", player.index() + 1));
    }
}

fn describe(pausing: Pausing, digest: &'static str) -> Game {
    Game::new("Pause holds")
        .add(RulesModule::declared(
            module_path!(),
            "crate::pause_holds::rules",
            Some(digest),
            None,
            (None, None, "it", None),
        ))
        .multiplayer(Multiplayer::players(1..=4).pause(pausing))
        .resource(Night::default())
        .scene(|scene: &mut Scene| {
            scene.rules((rules::deal, rules::award.even_when_paused()));
            scene.each_frame(cards);
            scene.each_frame(banner);
        })
}

fn anyone() -> Game {
    describe(Pausing::Anyone, "pause-holds-anyone")
}

fn host_only() -> Game {
    describe(Pausing::Host, "pause-holds-host")
}

/// A match of `players` with every guest over a 60 ms link, and a screen for each.
struct Table {
    session: TestMatch,
    peers: Vec<Peer>,
    /// The committed tick at which each player's current hand first showed on their screen.
    shown: Vec<Option<u64>>,
    /// The hand each player has chosen in, so it is chosen once.
    chosen: Vec<Option<OfferId>>,
    /// How many hands each screen has shown.
    seen: Vec<u32>,
}

impl Table {
    fn new(factory: fn() -> Game, players: usize) -> Result<Self> {
        let mut table = TestMatch::new(factory)?;
        table.host().start_recording()?;
        let peers = (1..players)
            .map(|_| table.join(Link::delayed(seconds(0.06))))
            .collect::<Result<Vec<_>>>()?;
        // Every guest is seated before the first hand.
        table.step_for(seconds(1))?;
        Ok(Self {
            session: table,
            peers,
            shown: vec![None; players],
            chosen: vec![None; players],
            seen: vec![0; players],
        })
    }

    fn game(&mut self, who: usize) -> &mut TestGame {
        if who == 0 {
            self.session.host()
        } else {
            self.session.peer(self.peers[who - 1])
        }
    }

    fn players(&self) -> usize {
        self.shown.len()
    }

    fn committed(&mut self) -> u64 {
        self.session.host().committed_tick()
    }

    fn clock(&mut self, who: usize) -> Result<u32> {
        Ok(self.game(who).resource::<Night>()?.clock)
    }

    fn awarded(&mut self) -> Result<[u32; 4]> {
        Ok(self.session.host().resource::<Night>()?.awarded)
    }

    /// Whether this player's screen shows their cards.
    fn shows_cards(&mut self, who: usize) -> bool {
        self.game(who).screen().has_text("Choose a gift")
    }

    /// Draw every screen, then commit one tick. `choose(who, ticks_shown)` says whether
    /// a player whose cards have shown for that many committed ticks chooses now.
    fn tick(&mut self, choose: &mut dyn FnMut(usize, u64) -> bool) -> Result {
        let committed = self.committed();
        for who in 0..self.players() {
            self.game(who).screen().advance(seconds(TICK))?;
            let hand = {
                let game = self.game(who);
                // A guest coming back is still loading the world.
                let Ok(me) = game.my_player() else { continue };
                game.offer::<Gift>(me)
            };
            let Some(hand) = hand.filter(|hand| self.chosen[who] != Some(hand.offer)) else {
                self.shown[who] = None;
                continue;
            };
            if !self.shows_cards(who) {
                continue;
            }
            if self.shown[who].is_none() {
                self.seen[who] += 1;
            }
            let since = *self.shown[who].get_or_insert(committed);
            if choose(who, committed - since) {
                let pick = hand.choices()[0];
                self.game(who).screen().choose(pick)?;
                self.chosen[who] = Some(hand.offer);
            }
        }
        self.session.step_for(seconds(TICK))
    }

    fn ticks(&mut self, count: u64, choose: &mut dyn FnMut(usize, u64) -> bool) -> Result {
        for _ in 0..count {
            self.tick(choose)?;
        }
        Ok(())
    }

    /// Play until the host's world has awarded `total` to every player.
    fn until_awarded(
        &mut self,
        total: u32,
        limit: u64,
        choose: &mut dyn FnMut(usize, u64) -> bool,
    ) -> Result<u64> {
        for _ in 0..limit {
            let awarded = self.awarded()?;
            if awarded[..self.players()]
                .iter()
                .all(|count| *count >= total)
            {
                return Ok(self.committed());
            }
            self.tick(choose)?;
        }
        panic!("not every player was awarded {total} within {limit} ticks");
    }

    /// Committed ticks until the game's clock moves on every machine.
    fn ticks_until_it_plays(&mut self, choose: &mut dyn FnMut(usize, u64) -> bool) -> Result<u64> {
        let start = self.committed();
        let before = (0..self.players())
            .map(|who| self.clock(who))
            .collect::<Result<Vec<_>>>()?;
        for _ in 0..120 {
            self.tick(choose)?;
            let moved = (0..self.players())
                .map(|who| Ok(self.clock(who)? > before[who]))
                .collect::<Result<Vec<_>>>()?;
            if moved.iter().all(|moved| *moved) {
                return Ok(self.committed() - start);
            }
        }
        panic!("the game's clock did not move within 120 committed ticks");
    }

    /// Commit ticks and check that the game's clock stands on every machine: the host's
    /// at every tick, and a guest's, which predicts ahead of what it has heard, once it
    /// has heard of the pause.
    fn stands_for(&mut self, count: u64, choose: &mut dyn FnMut(usize, u64) -> bool) -> Result {
        const HEARD: u64 = 15;
        let frozen = self.clock(0)?;
        for tick in 0..count {
            self.tick(choose)?;
            assert_eq!(self.clock(0)?, frozen, "the host played on");
            if tick >= HEARD.min(count - 1) {
                for who in 1..self.players() {
                    assert_eq!(self.clock(who)?, frozen, "player {} played on", who + 1);
                }
            }
        }
        Ok(())
    }

    /// Play until every screen has shown a hand it had not shown before.
    fn until_cards(&mut self, choose: &mut dyn FnMut(usize, u64) -> bool) -> Result {
        let start = self.seen.clone();
        for _ in 0..600 {
            if self.seen.iter().zip(&start).all(|(now, then)| now > then) {
                return Ok(());
            }
            self.tick(choose)?;
        }
        panic!("the cards never showed on every screen");
    }

    fn says(&mut self, who: usize, text: &str) -> bool {
        self.game(who).screen().has_text(text)
    }

    fn finish(mut self) -> (Recording, u64) {
        assert!(self.session.digests_agree(), "the worlds disagree");
        let digest = self.session.host().digest();
        let run = self.session.host().finish_recording().expect("a recording");
        (run, digest)
    }
}

fn at_once(_: usize, _: u64) -> bool {
    true
}

fn never(_: usize, _: u64) -> bool {
    false
}

/// A recording replays to the run's digest at every committed tick.
fn replays(factory: fn() -> Game, run: Recording, digest: u64) -> Result {
    let ticks = run.digests().count();
    assert!(ticks > 200, "a recording of {ticks} commits");
    let last = run.digests().last().expect("a digest").1;
    assert_eq!(last, digest, "the recording ends at the run's digest");
    let replay = factory().play_run(run)?;
    assert_eq!(replay.digest(), digest);
    Ok(())
}

/// (1) Both choose in the picture that first shows their cards, for four hands.
fn both_at_once() -> Result<(Recording, u64)> {
    let mut table = Table::new(anyone, 2)?;
    for hand in 1..=4 {
        let awarded = table.until_awarded(hand, 600, &mut at_once)?;
        assert_eq!(
            table.awarded()?[..2],
            [hand, hand],
            "each choice is awarded once"
        );
        let waited = table.ticks_until_it_plays(&mut at_once)?;
        let committed = table.committed();
        assert!(
            committed - awarded <= 30,
            "hand {hand}: the game's tick moved on {waited} ticks after the later award"
        );
        assert!(table.session.digests_agree());
    }
    assert_eq!(table.session.host().resource::<Night>()?.hands, 4);
    Ok(table.finish())
}

#[test]
fn pause_holds_while_both_choose_at_once() -> Result {
    both_at_once().map(drop)
}

/// (2) and (3): one player chooses half a second after the cards show, the other two
/// seconds later.
fn one_later(later: usize) -> Result<(Recording, u64)> {
    let sooner = 1 - later;
    let mut table = Table::new(anyone, 2)?;
    let mut choose = |who: usize, shown: u64| shown >= if who == later { 150 } else { 30 };
    table.until_cards(&mut choose)?;
    // Both modals are open and held: the host held first, so it is named on both screens.
    table.ticks(20, &mut choose)?;
    for who in 0..2 {
        assert!(
            table.says(who, "Paused by player 1"),
            "screen {who} names the host"
        );
    }
    // The sooner player chooses; the game's tick stands for the two seconds that follow.
    while table.awarded()?[sooner] == 0 {
        table.tick(&mut choose)?;
    }
    table.stands_for(30, &mut choose)?;
    let only = format!("Paused by player {}", later + 1);
    for who in 0..2 {
        assert!(
            table.says(who, &only),
            "screen {who} names the player still choosing"
        );
    }
    // The game's tick stands until the later player's award.
    let frozen = table.clock(0)?;
    let mut stood = 30;
    while table.awarded()?[later] == 0 {
        table.tick(&mut choose)?;
        stood += 1;
        for who in 0..2 {
            assert_eq!(table.clock(who)?, frozen, "player {} played on", who + 1);
        }
    }
    assert!(
        stood >= 100,
        "the tick stood {stood} ticks while the later player chose"
    );
    let awarded = table.committed();
    let waited = table.ticks_until_it_plays(&mut choose)?;
    assert!(
        table.committed() - awarded <= 30,
        "the game's tick moved on {waited} ticks after the later award"
    );
    table.ticks(30, &mut choose)?;
    Ok(table.finish())
}

#[test]
fn pause_holds_until_the_guest_chooses_two_seconds_later() -> Result {
    one_later(1).map(drop)
}

#[test]
fn pause_holds_until_the_host_chooses_two_seconds_later() -> Result {
    one_later(0).map(drop)
}

#[test]
fn pause_holds_until_the_third_of_three_chooses() -> Result {
    let mut table = Table::new(anyone, 3)?;
    let mut choose = |who: usize, shown: u64| shown >= 30 * (who as u64 + 1);
    table.until_cards(&mut choose)?;
    table.stands_for(20, &mut choose)?;
    let frozen = table.clock(0)?;
    while table.awarded()?[2] == 0 {
        table.tick(&mut choose)?;
        for who in 0..3 {
            assert_eq!(table.clock(who)?, frozen, "player {} played on", who + 1);
        }
    }
    let awarded = table.committed();
    assert_eq!(table.awarded()?[..3], [1, 1, 1]);
    let waited = table.ticks_until_it_plays(&mut choose)?;
    assert!(
        table.committed() - awarded <= 30,
        "the game's tick moved on {waited} ticks after the third award"
    );
    assert!(table.session.digests_agree());
    Ok(())
}

fn press(game: &mut TestGame, key: Key) -> Result {
    game.screen().key(key, true);
    game.screen().advance(seconds(TICK))?;
    game.screen().key(key, false);
    Ok(())
}

#[test]
fn pause_holds_through_the_switch_off_while_a_guest_chooses() -> Result {
    let mut table = Table::new(anyone, 2)?;
    let mut host_first = |who: usize, _: u64| who == 0;
    table.until_cards(&mut host_first)?;
    while table.awarded()?[0] == 0 {
        table.tick(&mut host_first)?;
    }
    // The guest's hold lands a round trip after its cards show.
    table.ticks(20, &mut host_first)?;
    table.stands_for(20, &mut host_first)?;
    // Pause::off() from the host's frame function, then TestGame::unpause on the host.
    press(table.game(0), Key::O)?;
    table.stands_for(40, &mut host_first)?;
    table.game(0).unpause();
    table.stands_for(40, &mut host_first)?;
    let waited = table.ticks_until_it_plays(&mut at_once)?;
    assert!(
        waited <= 40,
        "the match played {waited} ticks after the modal closed"
    );
    assert!(table.session.digests_agree());
    Ok(())
}

#[test]
fn pause_holds_one_players_switch_until_another_turns_it_off() -> Result {
    let mut table = Table::new(anyone, 2)?;
    table.ticks(5, &mut never)?;
    press(table.game(0), Key::P)?;
    table.ticks(15, &mut never)?;
    table.stands_for(60, &mut never)?;
    for who in 0..2 {
        assert!(table.says(who, "Paused by player 1"));
    }
    press(table.game(1), Key::O)?;
    let waited = table.ticks_until_it_plays(&mut never)?;
    assert!(
        waited <= 30,
        "the guest's switch resumed the match after {waited} ticks"
    );
    assert!(table.session.digests_agree());
    Ok(())
}

#[test]
fn pause_holds_no_longer_for_a_guest_away_and_again_when_they_return() -> Result {
    let mut table = Table::new(anyone, 2)?;
    let mut host_only_chooses = |who: usize, _: u64| who == 0;
    table.until_cards(&mut host_only_chooses)?;
    while table.awarded()?[0] == 0 {
        table.tick(&mut host_only_chooses)?;
    }
    table.ticks(20, &mut host_only_chooses)?;
    table.stands_for(30, &mut host_only_chooses)?;
    let guest = table.game(1).my_player()?;
    let peer = table.peers[0];
    table.session.disconnect(peer);
    let mut away_at = None;
    for _ in 0..600 {
        table.session.host().screen().advance(seconds(TICK))?;
        table.session.step_for(seconds(TICK))?;
        if matches!(
            table.session.host().players().status(guest),
            PlayerStatus::Away { .. }
        ) {
            away_at = Some(table.committed());
            break;
        }
    }
    let away_at = away_at.expect("the roster shows the guest away");
    let clock = table.clock(0)?;
    let mut moved = None;
    for _ in 0..60 {
        table.session.host().screen().advance(seconds(TICK))?;
        table.session.step_for(seconds(TICK))?;
        if table.clock(0)? > clock {
            moved = Some(table.committed());
            break;
        }
    }
    let moved = moved.expect("the game's tick moves on without the away guest");
    assert!(
        moved - away_at <= 30,
        "moved {} ticks after away",
        moved - away_at
    );
    // Back inside the grace, with the modal still open: paused again until they choose.
    table.session.reconnect(peer)?;
    table.chosen[1] = None;
    table.shown[1] = None;
    while table.shown[1].is_none() {
        table.tick(&mut never)?;
    }
    table.ticks(30, &mut never)?;
    table.stands_for(60, &mut never)?;
    let waited = table.ticks_until_it_plays(&mut at_once)?;
    assert!(
        waited <= 40,
        "played {waited} ticks after the returning guest chose"
    );
    assert_eq!(table.awarded()?[..2], [1, 1]);
    assert!(table.session.digests_agree());
    Ok(())
}

#[test]
fn pause_holds_only_for_the_host_when_only_the_host_may_pause() -> Result {
    let mut table = Table::new(host_only, 2)?;
    // The host chooses at once; the guest's open modal pauses nothing.
    let mut host_first = |who: usize, _: u64| who == 0;
    table.until_cards(&mut host_first)?;
    while table.awarded()?[0] == 0 {
        table.tick(&mut host_first)?;
    }
    let waited = table.ticks_until_it_plays(&mut host_first)?;
    assert!(
        waited <= 30,
        "the guest's modal held the match for {waited} ticks"
    );
    table.ticks(30, &mut never)?;
    // The next hand: the guest chooses at once and the host's modal holds the match.
    let mut guest_first = |who: usize, _: u64| who == 1;
    while table.awarded()?[1] < 2 {
        table.tick(&mut guest_first)?;
    }
    table.ticks(20, &mut guest_first)?;
    table.stands_for(60, &mut guest_first)?;
    let waited = table.ticks_until_it_plays(&mut at_once)?;
    assert!(waited <= 30, "played {waited} ticks after the host chose");
    assert!(table.session.digests_agree());
    Ok(())
}

#[test]
fn pause_holds_alone_through_the_switch_off() -> Result {
    let mut game = anyone().test()?;
    let me = game.my_player()?;
    while game.offer::<Gift>(me).is_none() {
        game.screen().advance(seconds(TICK))?;
        game.step()?;
    }
    for _ in 0..3 {
        game.screen().advance(seconds(TICK))?;
        game.step()?;
    }
    let clock = game.resource::<Night>()?.clock;
    press(&mut game, Key::O)?;
    game.unpause();
    for _ in 0..60 {
        game.screen().advance(seconds(TICK))?;
        game.step()?;
        assert_eq!(
            game.resource::<Night>()?.clock,
            clock,
            "the modal holds alone"
        );
    }
    let pick = game.offer::<Gift>(me).expect("the hand").choices()[0];
    game.screen().choose(pick)?;
    for _ in 0..5 {
        game.screen().advance(seconds(TICK))?;
        game.step()?;
    }
    assert!(
        game.resource::<Night>()?.clock > clock,
        "the game runs once the modal closes"
    );
    Ok(())
}

#[test]
fn pause_holds_recordings_replay_at_every_committed_tick() -> Result {
    let (run, digest) = both_at_once()?;
    replays(anyone, run, digest)?;
    let (run, digest) = one_later(1)?;
    replays(anyone, run, digest)
}

/// (11) A solo game that paused once with a pausing modal and once with `Pause::on()`,
/// saved by the revision before modal holds, and recorded again when digests began to leave out
/// what no entity holds.
mod kept {
    use super::{TICK, cards};
    use thrum::prelude::*;
    use thrum::{Recording, RulesModule, TestGame};

    #[derive(Resource, Default)]
    pub(super) struct Steps(pub(super) u32);

    #[derive(Data, Copy)]
    pub(super) enum Pick {
        Left,
        Right,
    }

    #[derive(LocalActions)]
    struct Switch {
        #[bind(Key::P)]
        on: Button,
        #[bind(Key::O)]
        off: Button,
    }

    pub(super) mod rules {
        use super::{Pick, Steps};
        use thrum::prelude::*;

        pub(in crate::pause_holds) fn walk(
            mut steps: ResMut<'_, Steps>,
            mut offers: Offers<'_, Pick>,
        ) {
            steps.0 += 1;
            if steps.0 == 20 {
                offers.open(Offer::to(Player::FIRST).choices([Pick::Left, Pick::Right]));
            }
        }

        pub(in crate::pause_holds) fn take(
            mut offers: Offers<'_, Pick>,
            mut steps: ResMut<'_, Steps>,
        ) {
            for _ in offers.accept() {
                steps.0 += 1000;
            }
        }
    }

    fn picks(mut ui: Ui<'_>, mut offer: MyOffer<'_, Pick>) {
        let Some(hand) = offer.open() else { return };
        ui.modal("Pick", |ui| {
            for pick in hand.choices() {
                if ui.card("Pick", "One").key(pick).chosen() {
                    offer.choose(*pick);
                }
            }
        })
        .pausing();
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the SDK supplies frame parameters by value"
    )]
    fn switch(pause: Pause<'_>, keys: MyInput<'_, Switch>) {
        if keys.on.pressed {
            pause.on();
        }
        if keys.off.pressed {
            pause.off();
        }
    }

    pub(super) fn game() -> Game {
        let _ = cards;
        Game::new("Kept pause")
            .add(RulesModule::declared(
                module_path!(),
                "crate::pause_holds::kept::rules",
                Some("pause-holds-kept"),
                None,
                (None, None, "it", None),
            ))
            .resource(Steps::default())
            .scene(|scene: &mut Scene| {
                scene.rules((rules::walk, rules::take.even_when_paused()));
                scene.each_frame(picks);
                scene.each_frame(switch);
            })
    }

    fn frame(game: &mut TestGame) -> Result {
        game.screen().advance(seconds(TICK))?;
        game.step()
    }

    fn press(game: &mut TestGame, key: Key) -> Result {
        game.screen().key(key, true);
        frame(game)?;
        game.screen().key(key, false);
        Ok(())
    }

    /// The run the kept recording and save were made from: the modal holds for 30
    /// ticks, then the switch for 30, then a save while paused.
    pub(super) fn play() -> Result<TestGame> {
        let mut game = game().test()?;
        game.start_recording()?;
        while game.offer::<Pick>(Player::FIRST).is_none() {
            frame(&mut game)?;
        }
        for _ in 0..30 {
            frame(&mut game)?;
        }
        game.screen().choose(Pick::Right)?;
        for _ in 0..30 {
            frame(&mut game)?;
        }
        press(&mut game, Key::P)?;
        for _ in 0..30 {
            frame(&mut game)?;
        }
        Ok(game)
    }

    fn folder() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pause_holds")
    }

    /// Writes the kept recording and world image. Run by hand at the revision before modal
    /// holds: `cargo nextest run -p thrum-engine --features multiplayer,dev
    /// -E 'test(/pause_holds_write/)' --run-ignored only`.
    #[test]
    #[ignore = "writes the kept fixtures from the revision before modal holds"]
    fn pause_holds_write_kept_fixtures() -> Result {
        let mut game = play()?;
        assert!(game.resource::<Steps>()?.0 > 1000, "the pick was awarded");
        let run = game.finish_recording().expect("a recording");
        std::fs::create_dir_all(folder()).expect("fixture folder");
        run.write(folder().join("kept.thrum-rec"))?;
        // The world as a code reload hands it over: the one kept form of the pause record.
        let image = game.__take_reload_handoff()?;
        std::fs::write(folder().join("kept-world.json"), image).expect("write the world");
        Ok(())
    }

    #[test]
    fn pause_holds_kept_recording_replays_to_its_digests() -> Result {
        let run = Recording::read(folder().join("kept.thrum-rec"))?;
        let digests = run.digests().collect::<Vec<_>>();
        assert!(digests.len() > 100, "{} commits", digests.len());
        // Replay compares the digest at every committed tick: the rules are the same.
        let replay = game().play_run(run)?;
        assert_eq!(replay.digest(), digests.last().expect("a digest").1);
        assert!(replay.resource::<Steps>()?.0 > 1000);
        Ok(())
    }

    #[test]
    fn pause_holds_kept_world_loads_paused_as_saved() -> Result {
        let image =
            std::fs::read_to_string(folder().join("kept-world.json")).expect("the kept world");
        let (mut game, kept, refusal, _, _) = game().__start_for_reload(&image)?;
        assert!(kept, "the kept world was not loaded: {refusal:?}");
        let steps = game.resource::<Steps>()?.0;
        for _ in 0..30 {
            frame(&mut game)?;
            assert_eq!(
                game.resource::<Steps>()?.0,
                steps,
                "the kept world plays on"
            );
        }
        // The switch was on, turned on by the one player: it turns off as it was turned on.
        press(&mut game, Key::O)?;
        for _ in 0..5 {
            frame(&mut game)?;
        }
        assert!(
            game.resource::<Steps>()?.0 > steps,
            "the switch did not end the kept pause"
        );
        Ok(())
    }
}
