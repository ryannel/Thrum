use std::{ops::RangeInclusive, sync::Arc};

use super::{Description, Game, NewGame};
use crate::{Error, Result, Seconds, seconds};

mod closing;
#[cfg(any(feature = "play", test))]
pub(super) mod courier;
mod drive;
mod harness;
pub(super) mod identity;
#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    all(feature = "play", any(target_arch = "wasm32", target_os = "ios"))
))]
pub(super) mod live;
pub(crate) mod lobby;
pub(crate) mod prediction;
pub(crate) mod screen;
pub(crate) mod service;
mod world;

pub use harness::{Link, Peer, TestMatch, TestMatchSetup, TestService};
pub use lobby::{HostPanel, Lobby, StandardLobby};
pub use prediction::MatchPose;
pub use screen::{Session, SessionState};
pub use service::Invite;

/// Which players may ask to pause a match.
///
/// ```
/// use thrum::Pausing;
/// assert_eq!(Pausing::default(), Pausing::Nobody);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pausing {
    /// Play keeps running, including behind a player's own menu.
    ///
    /// ```
    /// let _ = thrum::Pausing::Nobody;
    /// ```
    #[default]
    Nobody,
    /// Only the host's player may pause.
    ///
    /// ```
    /// let _ = thrum::Pausing::Host;
    /// ```
    Host,
    /// Any player may pause.
    ///
    /// ```
    /// let _ = thrum::Pausing::Anyone;
    /// ```
    Anyone,
}

/// Match options declared beside the game's scenes and rules.
///
/// ```
/// use thrum::prelude::*;
/// let game = Game::new("Arena").multiplayer(Multiplayer::players(1..=4))
///     .scene(|_: &mut Scene| {});
/// let _solo = game.test().unwrap();
/// ```
#[derive(Clone, Debug)]
#[must_use]
pub struct Multiplayer {
    players: RangeInclusive<usize>,
    pub(super) pausing: Pausing,
    grace: Seconds,
    service: Option<String>,
    page: Option<String>,
}

impl Multiplayer {
    pub(super) fn seat_limit(&self) -> usize {
        *self.players.end()
    }

    /// Declare the range of players for a match, between one and four.
    ///
    /// ```
    /// let _two_players = thrum::Multiplayer::players(2..=2);
    /// ```
    pub fn players(players: RangeInclusive<usize>) -> Self {
        Self {
            players,
            pausing: Pausing::Nobody,
            grace: seconds(30),
            service: None,
            page: None,
        }
    }

    /// Name the match service where this game's matches are found. Its lobby then
    /// hosts by asking the service and joins by invite code. The address is no part
    /// of the rule-set identity and no rule can see it.
    ///
    /// ```
    /// let _ = thrum::Multiplayer::players(2..=4).service("https://matches.example.org");
    /// ```
    pub fn service(mut self, address: impl Into<String>) -> Self {
        self.service = Some(address.into());
        self
    }

    /// Name the whole public address of this game's web build, path included. The
    /// invite link is this address with the invite code as its fragment.
    ///
    /// ```
    /// let _ = thrum::Multiplayer::players(2..=4)
    ///     .service("https://matches.example.org")
    ///     .page("https://play.example.org/games/swarm/");
    /// ```
    pub fn page(mut self, address: impl Into<String>) -> Self {
        self.page = Some(address.into());
        self
    }

    pub(in crate::game) fn service_line(&self) -> Option<service::Line> {
        self.service.as_ref().map(|service| service::Line {
            service: service.trim_end_matches('/').to_owned(),
            page: self.page.clone(),
        })
    }

    /// Choose which players can ask to pause the match. The default is nobody.
    ///
    /// ```
    /// use thrum::{Multiplayer, Pausing};
    /// let _ = Multiplayer::players(1..=4).pause(Pausing::Host);
    /// ```
    pub const fn pause(mut self, permission: Pausing) -> Self {
        self.pausing = permission;
        self
    }

    /// Choose how long a lost connection reserves its player's seat.
    ///
    /// ```
    /// use thrum::{Multiplayer, seconds};
    /// let _ = Multiplayer::players(1..=4).grace(seconds(10));
    /// ```
    pub const fn grace(mut self, duration: Seconds) -> Self {
        self.grace = duration;
        self
    }

    fn validate(&self, game: &Description) -> Result {
        if self.players.is_empty()
            || *self.players.start() == 0
            || *self.players.end() > thrum_network::session::SLOTS
        {
            return Err(Error::invalid(
                &game.name,
                "match player range must be within 1..=4",
            ));
        }
        self.settings(game.rate)?;
        self.validate_addresses(game)
    }

    /// The settings a match of this game runs on, at its tick rate.
    fn settings(&self, rate: u32) -> Result<thrum_network::session::Settings> {
        let rate = rate.max(1);
        let settings = thrum_network::session::Settings {
            // SESSION releases an away seat on a commit, with one tick the
            // shortest possible reservation.
            grace: u16::try_from(self.grace.ticks(rate).max(1)).map_err(|_| {
                Error::invalid(
                    "match grace period",
                    format!(
                        "Multiplayer::grace is longer than a match can keep a seat, {} seconds at {rate} ticks a second",
                        u32::from(u16::MAX) / rate
                    ),
                )
            })?,
            ..usual(rate)
        };
        if settings.valid() {
            Ok(settings)
        } else {
            Err(Error::invalid(
                "match tick rate",
                "a match runs at 10 to 1,000 ticks a second",
            ))
        }
    }

    pub(super) fn validate_addresses(&self, game: &Description) -> Result {
        let address = |what: &str, address: &Option<String>, page: bool| {
            address.as_deref().map_or(Ok(()), |address| {
                service::check_address(what, address, page)
                    .map_err(|why| Error::invalid(&game.name, why))
            })
        };
        address("match service", &self.service, false)?;
        address("game page", &self.page, true)?;
        Ok(())
    }
}

/// SESSION's usual bounds at `rate` ticks a second.
fn usual(rate: u32) -> thrum_network::session::Settings {
    let rate = rate.max(1);
    thrum_network::session::Settings::at((1_000_000 + rate / 2) / rate)
}

/// The longest a guest's screen runs ahead of the host, in ticks of a game at `rate`.
pub(crate) fn prediction_ticks(rate: u32) -> u64 {
    usual(rate).prediction_ticks() as u64
}

impl NewGame {
    /// Register the options used when playing in a match.
    ///
    /// ```
    /// use thrum::{Game, Multiplayer, Scene};
    /// let _ = Game::new("Arena").multiplayer(Multiplayer::players(1..=2))
    ///     .scene(|_: &mut Scene| {});
    /// ```
    pub fn multiplayer(mut self, options: Multiplayer) -> Self {
        self.0.multiplayer = Some(options);
        self
    }
}

impl Game {
    /// Register the options used when playing in a match.
    ///
    /// ```
    /// use thrum::{Game, Multiplayer, Scene};
    /// let _ = Game::new("Arena").scene(|_: &mut Scene| {})
    ///     .multiplayer(Multiplayer::players(1..=2));
    /// ```
    pub fn multiplayer(mut self, options: Multiplayer) -> Self {
        self.description.multiplayer = Some(options);
        self
    }

    pub(super) fn check_multiplayer(&self) -> Result {
        let Some(options) = &self.description.multiplayer else {
            return Ok(());
        };
        options.validate(&self.description)?;
        for scene in &self.description.scenes {
            let (_, scene) = scene
                .as_ref()
                .map_err(|why| Error::invalid(&self.description.name, why.to_string()))?;
            for (_, rule) in &scene.main {
                if rule.control && !rule.unpredicted {
                    rule.invoke
                        .signature
                        .validate_prediction(rule.invoke.name)?;
                    for condition in &rule.conditions {
                        condition.signature.validate_prediction(condition.name)?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn require_multiplayer(&self) -> Result {
        if self.description.multiplayer.is_none() {
            return Err(Error::invalid(
                "match",
                "declare Multiplayer::players before starting a match",
            ));
        }
        self.check_multiplayer()
    }
}

#[derive(Clone, Copy)]
pub(super) enum MatchScreen {
    Loading,
    Seated(usize),
    NoWindow,
}

impl super::TestGame {
    pub(super) fn match_identity(&self) -> Result<thrum_core::sim::RuleSetIdentity> {
        self.match_identity
            .ok_or_else(|| Error::invalid("match", "multiplayer was not declared at startup"))
    }

    /// Read the local picture pose. The replica uses SESSION's controller
    /// endpoints for its own character and the committed endpoints otherwise.
    ///
    /// # Errors
    /// The entity has no transform of the requested dimension.
    ///
    /// ```
    /// fn pose(game: &thrum::TestGame, hero: thrum::Entity) -> thrum::Result<thrum::Pose3d> {
    ///     game.shown(hero)
    /// }
    /// ```
    pub fn shown<P: MatchPose>(&self, entity: crate::Entity) -> Result<P> {
        P::read(self, entity)
    }

    /// Return the local player, even while the seat has no character.
    ///
    /// # Errors
    /// The local match player has not entered or the host has no screen.
    ///
    /// ```
    /// fn mine(game: &thrum::TestGame) -> thrum::Result<thrum::Player> { game.my_player() }
    /// ```
    pub fn my_player(&self) -> Result<crate::Player> {
        let seat = match self.match_screen {
            None => return Ok(self.screen.player.unwrap_or(crate::Player::FIRST)),
            Some(MatchScreen::Seated(seat)) => seat,
            Some(MatchScreen::NoWindow) => {
                return Err(Error::invalid(
                    "local player",
                    "the host has no local screen",
                ));
            }
            Some(MatchScreen::Loading) => {
                return Err(Error::invalid(
                    "local player",
                    "the peer is still loading the world",
                ));
            }
        };
        self.authority
            .state
            .roster
            .occupant(seat)
            .map(|entry| entry.player)
            .ok_or_else(|| {
                Error::invalid("local player", "the local seat is not present at this tick")
            })
    }

    /// Return the local player's current character. This needs the `multiplayer` feature; a game
    /// for one player asks for `character(Player::FIRST)`.
    ///
    /// # Errors
    /// The local player has not entered or has no character.
    ///
    /// ```
    /// fn mine(game: &thrum::TestGame) -> thrum::Result<thrum::Entity> { game.my_character() }
    /// ```
    pub fn my_character(&self) -> Result<crate::Entity> {
        self.character(self.my_player()?)
    }

    #[cfg(any(
        target_os = "macos",
        target_os = "linux",
        all(feature = "play", any(target_arch = "wasm32", target_os = "ios"))
    ))]
    pub(super) fn match_witness(&self) -> Option<serde_json::Value> {
        self.match_screen?;
        let players = self.players();
        let roster = players.iter().map(|player| {
            let hero = players.character(player);
            let pose = hero.and_then(|hero| self.committed().stands::<crate::Transform2d>(hero));
            serde_json::json!({"seat": player.index(), "player": format!("{player:?}"),
                "status": format!("{:?}", players.status(player)), "hero": hero.map(|hero| format!("{hero:?}")),
                "position": pose.map(|pose| [pose.position.x.float(), pose.position.y.float()])})
        }).collect::<Vec<_>>();
        Some(serde_json::json!({
            "commit_tick": self.committed_tick(), "digest": format!("{:016x}", self.digest()),
            "scene_type": self.authority.state.scene_value.as_ref().map(|value| value.0.name()),
            "local_seat": self.my_player().ok().map(crate::Player::index),
            "roster": roster,
        }))
    }

    // Listen hosts and replicas admit the same sampled frame types that a
    // solo world receives. In particular a held frame is not a new sample.
    #[expect(
        clippy::too_many_lines,
        reason = "barrier admission and dev-reply dispatch"
    )]
    fn commit_session_input(
        &mut self,
        frames: &[thrum_core::sim::InputFrame<crate::input::frame::session::Sample>;
             thrum_network::session::SLOTS],
        events: thrum_network::session::RosterEvents,
        windowed_host: bool,
    ) -> Result {
        use crate::player::RosterChange;
        let mut input =
            crate::player::TickInputs {
                frames: Box::new(frames.each_ref().map(|frame| {
                    crate::input::frame::session::admitted(frame.axes, &frame.actions)
                })),
                ..crate::player::TickInputs::default()
            };
        let has_profiles = !self.authority.program.profiles.is_empty();
        if has_profiles {
            input.profile.left = events.left;
        }
        for seat in 0..thrum_network::session::SLOTS {
            let bit = 1 << seat;
            let occupant = self.authority.state.roster.occupant(seat);
            if let Some(occupant) = occupant {
                let player = occupant.player;
                if events.left & bit != 0 {
                    input.roster.push(RosterChange::Leave(player));
                } else if events.away & bit != 0 {
                    input.roster.push(RosterChange::Away(player));
                } else if events.back & bit != 0 {
                    input.roster.push(RosterChange::Back(player));
                }
            }
            if events.joined & bit != 0
                && (occupant.is_none_or(|entry| entry.status == crate::PlayerStatus::Bot)
                    || events.left & bit != 0)
            {
                if has_profiles {
                    input.profile.begin |= bit;
                } else {
                    input.roster.push(RosterChange::Join { seat, bot: false });
                }
            }
        }
        if has_profiles {
            for (seat, frame) in frames.iter().enumerate() {
                input.profile.pieces.extend(
                    frame
                        .actions
                        .iter()
                        .filter_map(|action| action.admitted_profile(seat)),
                );
            }
        }
        #[cfg(feature = "dev")]
        let mut setting_replies: Vec<(u64, Result)> = Vec::new();
        #[cfg(feature = "dev")]
        let mut edit_replies: Vec<(u64, Result)> = Vec::new();
        if frames
            .iter()
            .flat_map(|frame| &frame.actions)
            .any(crate::input::frame::session::Sample::is_ordered)
        {
            // Associate actions with the stay at this commit's barrier,
            // including a person replacing a bot in the same commit.
            let mut roster = self.authority.state.roster.clone();
            for change in &input.roster {
                change.preview(&mut roster);
            }
            let pausing = self
                .multiplayer
                .as_ref()
                .map_or(Pausing::Nobody, |options| options.pausing);
            #[cfg(feature = "dev")]
            let local_seat = self.my_player().ok().map(crate::Player::seat);
            for (seat, frame) in frames.iter().enumerate() {
                let Some(entry) = roster.occupant(seat) else {
                    continue;
                };
                if entry.status != crate::PlayerStatus::Here {
                    continue;
                }
                for action in &frame.actions {
                    if let Some(ask) = action.admitted_pause() {
                        let may_pause = pausing == Pausing::Anyone
                            || (pausing == Pausing::Host && windowed_host && seat == 0);
                        // Each request says its sender's own part, and is applied to
                        // the record as it stands, in the order admitted.
                        if may_pause {
                            input.pause.push(crate::runtime::PauseRequest {
                                player: entry.player,
                                ask,
                            });
                        }
                    } else if let Some(ready) = action.admits_ready() {
                        self.admit_ready(ready, entry.player, &mut input);
                    } else if let Some(setup) = action.admitted_setup() {
                        if self.controls_lobby(entry.player) {
                            input.settings.push(Arc::clone(setup));
                        }
                    } else if let Some(resume) = action.lobby_entry() {
                        if input.scene.is_none()
                            && (!resume
                                || self
                                    .authority
                                    .state
                                    .resources
                                    .get::<lobby::LobbyCheckpoint>()
                                    .is_some_and(lobby::LobbyCheckpoint::held))
                        {
                            input.scene = self.lobby_destination(entry.player, &input);
                            input.lobby_continue = resume && input.scene.is_some();
                        }
                    } else if action.is_restore() {
                        if windowed_host && seat == 0 {
                            crate::input::frame::session::take_restore(
                                &mut input,
                                action,
                                &self.authority.program,
                            );
                        }
                    } else if let Some((offer, index)) = action.admitted_reply() {
                        if let Some(reply) =
                            self.authority
                                .state
                                .offers
                                .reply_at(entry.player, offer, index)
                        {
                            input.replies.push(reply);
                        }
                    } else if windowed_host
                        && seat == 0
                        && input.scene.is_none()
                        && let Some(scene) = action.admitted_scene_request(&self.authority.program)
                    {
                        input.scene = Some(scene);
                    } else if let Some(setting) = action.admitted_shared_setting() {
                        let allowed = if windowed_host {
                            seat == 0
                        } else {
                            roster
                                .iter()
                                .find(|occupant| occupant.status == crate::PlayerStatus::Here)
                                .is_some_and(|occupant| occupant.player.seat() == seat)
                        };
                        if allowed {
                            input.settings.push(Arc::clone(setting));
                        }
                        #[cfg(feature = "dev")]
                        if local_seat == Some(seat)
                            && let Some(Some(id)) = self.in_flight_setting_replies.pop_front()
                        {
                            let outcome = if allowed {
                                Ok(())
                            } else if windowed_host {
                                Err(Error::invalid(
                                    "set_setting",
                                    "only the host may change shared settings in a match",
                                ))
                            } else {
                                Err(Error::invalid(
                                    "set_setting",
                                    "only the lowest seat may change shared settings in a windowless match",
                                ))
                            };
                            setting_replies.push((id, outcome));
                        }
                    } else if let Some(command) = action.admitted_command(entry.player) {
                        input.commands.push(command);
                    }
                    #[cfg(feature = "dev")]
                    if let Some(edit) = action.admitted_dev_edit() {
                        let reply_id = if local_seat == Some(seat) {
                            self.in_flight_edit_replies.pop_front()
                        } else {
                            None
                        };
                        let outcome = if !windowed_host {
                            Err(Error::invalid(
                                "dev edit",
                                "a windowless match does not accept dev edits",
                            ))
                        } else if seat != 0 {
                            Err(Error::invalid(
                                "dev edit",
                                "only the host may send dev edits in a match",
                            ))
                        } else {
                            self.prepare_recorded_edit(&edit).map(|world_edit| {
                                input.edit = Some(world_edit);
                                if self.recording.is_some() {
                                    input.recorded_edit = Some(edit);
                                }
                            })
                        };
                        if let Some(id) = reply_id {
                            edit_replies.push((id, outcome));
                        }
                    }
                }
            }
        }
        if let Err(error) = self.step_admitted(&input) {
            let Some(piece) = input.restore.take() else {
                return Err(error);
            };
            self.storage.fail(&piece.slot, error.to_string());
            self.restore = None;
            input.scene = None;
            input.cancel_restore = true;
            self.step_admitted(&input)?;
        }
        if self.recording.is_some() {
            match super::recording::Input::capture(&input) {
                Ok(recording) => self.record_commit(recording),
                Err(error) => {
                    // An input that cannot be recorded cannot refuse a tick already committed by
                    // the world or leave the peers waiting for its set.
                    self.recording = None;
                    #[cfg(all(feature = "play", target_os = "macos"))]
                    self.recorded_file.take();
                    self.restart_warning = Some(error.to_string());
                }
            }
        }
        #[cfg(feature = "dev")]
        self.send_match_dev_replies(setting_replies, edit_replies);
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    pub(super) mod baseline;
    mod build_identity;
    mod catalog_identity;
    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    mod dev_authority;
    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    mod dev_network;
    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    mod dev_reads;
    mod listen;
    mod live;
    mod pause;
    mod saves;
    pub(super) mod seats;
    // platform-only tests: only the Mac hosts from a window
    #[cfg(all(feature = "play", target_os = "macos"))]
    mod together;
    use crate::prelude::*;

    pub(super) fn fixture_game(game: Game) -> Game {
        if game.description.rules_module.is_some() {
            return game;
        }
        game.add(crate::RulesModule::declared(
            module_path!(),
            "crate::game::multiplayer",
            None,
            None,
            (None, None, "thrum-engine", None),
        ))
    }

    fn headless(
        game: Game,
        identity: thrum_core::sim::RuleSetIdentity,
        seed: u64,
        limit: usize,
    ) -> Result<super::world::MatchWorld> {
        game.check_multiplayer()?;
        let value = (game.first)();
        let game = game.start_with_entry(
            value,
            seed,
            crate::game::DEFAULT_HISTORY,
            &crate::game::restart::Entry::Match {
                headless: true,
                startup_slot: true,
            },
        )?;
        Ok(super::world::MatchWorld::new(
            game,
            identity,
            limit,
            super::world::Role::Headless,
        ))
    }

    fn client(
        world: super::world::MatchWorld,
        link: thrum_transport::Link,
        now: u64,
    ) -> thrum_network::session::Client<super::world::MatchWorld, crate::input::frame::session::Wire>
    {
        let wire = world.wire();
        thrum_network::session::Client::adaptive(world, wire, link, now)
    }

    #[derive(Event)]
    struct Dust;

    #[derive(Resource)]
    struct Speed(u32);

    fn stands() -> impl Spawn {
        (Transform2d::ORIGIN,)
    }

    fn reads_crowd(_: Query<'_, &Transform2d>) {}

    fn moves_using_confirmed_reads(
        _: &mut Transform2d,
        _: Level2d<'_>,
        _: Res<'_, Speed>,
        _: Tick,
        _: Emit<'_, Dust>,
    ) {
    }

    fn reads_events(_: Events<'_, Dust>) {}

    #[test]
    fn multiplayer_admission_requires_explicit_opt_out_for_queries_and_event_reads() {
        fn illegal() -> Game {
            Game::new("Arena")
                .multiplayer(Multiplayer::players(1..=4))
                .scene(|scene: &mut Scene| {
                    scene.players().spawn(stands);
                    scene.players().control(reads_crowd);
                })
        }
        fn opt_out() -> Game {
            Game::new("Arena")
                .multiplayer(Multiplayer::players(1..=4))
                .scene(|scene: &mut Scene| {
                    scene.players().spawn(stands);
                    scene.players().control(reads_crowd).unpredicted();
                })
        }
        let Err(error) = TestMatch::new(|| fixture_game(illegal())) else {
            panic!("a match cannot predict through Query");
        };
        let error = error.to_string();
        assert!(error.contains("Query"), "{error}");
        assert!(error.contains(".unpredicted()"), "{error}");
        println!("Match refused Query with an explicit opt-out: {error}");
        illegal()
            .test()
            .expect("this declaration can still play alone");

        TestMatch::new(|| fixture_game(opt_out())).expect("match starts with the explicit opt-out");

        let reads_events = Game::new("Arena")
            .multiplayer(Multiplayer::players(1..=4))
            .scene(|scene: &mut Scene| {
                scene.players().control(reads_events);
            });
        let error = reads_events.check_multiplayer().unwrap_err().to_string();
        assert!(error.contains("Events"), "{error}");
    }

    #[test]
    fn controller_can_read_confirmed_dependencies_and_emit() {
        let game = Game::new("Arena")
            .multiplayer(Multiplayer::players(1..=4))
            .resource(Speed(4))
            .scene(|scene: &mut Scene| {
                scene.players().control(moves_using_confirmed_reads);
            });
        game.check_multiplayer().expect("depth-one control");
    }

    #[test]
    fn a_grace_no_match_can_keep_is_refused_by_the_check() {
        let game = |grace| {
            Game::new("Arena")
                .multiplayer(Multiplayer::players(1..=4).grace(grace))
                .scene(|_: &mut Scene| {})
        };
        // 65,535 ticks at the default 60 a second.
        game(seconds(1_092)).check_multiplayer().unwrap();
        let error = game(seconds(1_093)).check_multiplayer().unwrap_err();
        assert!(error.to_string().contains("grace"), "{error}");
    }

    #[test]
    fn invalid_match_seat_ranges_are_refused() {
        for range in [0..=2, 1..=5, RangeInclusive::new(4, 2)] {
            let game = Game::new("Arena")
                .multiplayer(Multiplayer::players(range))
                .scene(|_: &mut Scene| {});
            let error = game.check_multiplayer().unwrap_err().to_string();
            assert!(error.contains("1..=4"), "{error}");
        }
    }

    use std::ops::RangeInclusive;
}
