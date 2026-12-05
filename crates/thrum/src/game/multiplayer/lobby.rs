use std::{any::TypeId, sync::Arc};

mod checkpoint;
pub(in crate::game) use checkpoint::Continue;
pub(crate) use checkpoint::{LobbyCheckpoint, read_checkpoint};

use thrum_network::session::Refusal;

use super::{Game, MatchScreen, NewGame, Result};
use crate::{Error, Players, Request, Scene, SceneType, Screen, TestGame, Ui, runtime::ValueRef};

/// The ordinary scene used by the SDK's standard lobby.
///
/// ```
/// use thrum::prelude::*;
/// let _lobby = Lobby::standard();
/// ```
#[derive(crate::Scene, Default)]
pub struct Lobby;

/// The starting scene configuration for the SDK's standard lobby.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Scene)] struct Arena;
/// let _lobby: thrum::StandardLobby = Lobby::standard().starts(Arena);
/// ```
#[derive(Default)]
#[must_use]
pub struct StandardLobby {
    start: Option<ValueRef>,
    ready: bool,
    checkpoint: Option<Continue>,
}

impl Lobby {
    /// Choose the built-in lobby screen and match controls.
    ///
    /// ```
    /// let _lobby = thrum::Lobby::standard();
    /// ```
    pub fn standard() -> StandardLobby {
        StandardLobby::default()
    }
}

impl StandardLobby {
    /// Let each seated player share their ready mark with the lobby.
    ///
    /// ```
    /// let _lobby = thrum::Lobby::standard().ready_up();
    /// ```
    pub const fn ready_up(mut self) -> Self {
        self.ready = true;
        self
    }

    /// Offer Continue from a compatible checkpoint in the host's slot.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Journey(u32);
    /// let _lobby = Lobby::standard().continues::<Journey>(Slot::AUTO);
    /// ```
    pub fn continues<T: crate::SaveType>(mut self, slot: crate::Slot) -> Self {
        self.checkpoint = Some(Continue::of::<T>(slot));
        self
    }

    /// Choose the scene entered when play starts afresh.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Scene)] struct Arena;
    /// let _lobby = Lobby::standard().starts(Arena);
    /// ```
    pub fn starts(mut self, scene: impl SceneType) -> Self {
        self.start = Some(Arc::new(scene));
        self
    }
}

impl NewGame {
    /// Install the standard lobby as the first scene.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Scene)] struct Arena;
    /// let _game = Game::new("Swarm").lobby(Lobby::standard().starts(Arena))
    ///     .scene(|_: &mut Scene<Arena>| {});
    /// ```
    pub fn lobby(self, lobby: StandardLobby) -> Game {
        let start = lobby.start;
        let ready = lobby.ready;
        let has_checkpoint = lobby.checkpoint.is_some();
        let scene_start = start.clone();
        let mut game = self.scene(move |scene: &mut Scene<Lobby>| {
            if let Some(start) = scene_start {
                scene.accepts_id(start.id());
            }
            if ready {
                scene.resource(ReadyMarks::default());
            }
            if has_checkpoint {
                scene.resource(LobbyCheckpoint::default());
            }
            scene.each_frame(picture);
        });
        game.description.lobby_start = start;
        game.description.lobby_checkpoint = lobby.checkpoint;
        game
    }
}

#[derive(Clone, Default)]
pub(super) struct Panel {
    solo_start: Option<ValueRef>,
    can_start: bool,
    refused: Option<Refusal>,
    requested: bool,
    ticket: Option<String>,
    ready: Option<ReadyMarks>,
    local: Option<crate::Player>,
    ready_requested: Option<bool>,
    can_continue: bool,
    continue_requested: bool,
}

#[derive(crate::Resource, Default)]
struct ReadyMarks([Option<crate::Player>; crate::player::SEAT_COUNT]);

pub(in crate::game) fn decode_ready(
    name: &str,
    bytes: &[u8],
    content: &crate::content::Catalog,
) -> Option<std::result::Result<ValueRef, String>> {
    (name == std::any::type_name::<ReadyMarks>())
        .then(|| crate::game::restart::decode::<ReadyMarks>(bytes, content))
}

impl ReadyMarks {
    fn ready(&self, player: crate::Player) -> bool {
        self.0[player.seat()] == Some(player)
    }
}

#[derive(crate::LocalActions)]
struct LobbyKeys {
    #[bind(crate::Key::F)]
    start: crate::Button,
    #[bind(crate::Key::C)]
    resume: crate::Button,
}

fn picture(
    mut ui: Ui<'_>,
    players: Players<'_>,
    mut panel: Screen<'_, Panel>,
    mut request: Request<'_>,
) {
    ui.title("Lobby");
    if let Some(refused) = panel.refused {
        ui.text(refusal_message(refused));
        return;
    }
    if let Some(ticket) = &panel.ticket {
        ui.text(ticket);
    }
    for player in players.iter() {
        let ready = panel
            .ready
            .as_ref()
            .is_some_and(|marks| marks.ready(player));
        ui.text(format!(
            "Player {} · {:?}{}",
            player.index() + 1,
            players.status(player),
            if ready { " · Ready" } else { "" }
        ));
    }
    if let Some(ready) = panel
        .local
        .and_then(|player| panel.ready.as_ref().map(|marks| marks.ready(player)))
        && ui
            .button(if ready { "Not ready" } else { "Ready" })
            .clicked()
    {
        panel.ready_requested = Some(!ready);
    }
    if panel.can_continue
        && ui
            .button("Continue")
            .pressed_by(LobbyKeys::RESUME)
            .clicked()
    {
        panel.continue_requested = true;
    }
    if let Some(start) = &panel.solo_start {
        if ui
            .button("Play alone")
            .pressed_by(LobbyKeys::START)
            .clicked()
        {
            request.described_scene(Arc::clone(start));
        }
    } else if panel.can_start && ui.button("Start").pressed_by(LobbyKeys::START).clicked() {
        panel.requested = true;
    }
}

pub(super) const fn refusal_message(reason: Refusal) -> &'static str {
    match reason {
        Refusal::Full => "The match is full.",
        Refusal::RuleSet => "This game uses a different rule set.",
        Refusal::Protocol => "This match uses a different protocol.",
    }
}

impl TestGame {
    /// Press Start in the standard lobby. The scene request is admitted on the match clock.
    ///
    /// # Errors
    /// The local screen is not allowed to start this match, or the lobby is not running.
    ///
    /// ```
    /// fn start(game: &mut thrum::TestGame) -> thrum::Result { game.start() }
    /// ```
    pub fn start(&mut self) -> Result {
        if self.match_screen.is_some() && self.in_scene::<Lobby>() {
            return self.screen().click("Start");
        }
        Err(Error::invalid(
            "start match",
            "a match lobby is not running here",
        ))
    }

    /// Press Continue in a lobby with a compatible host checkpoint.
    ///
    /// # Errors
    /// The local player cannot start the match or the lobby has no usable save.
    ///
    /// ```
    /// fn resume(game: &mut thrum::TestGame) -> thrum::Result { game.continue_saved() }
    /// ```
    pub fn continue_saved(&mut self) -> Result {
        self.screen().click("Continue")
    }

    pub(in crate::game) fn prepare_lobby_picture(&mut self) {
        if !self.in_scene::<Lobby>() {
            return;
        }
        let mut panel = self.screen.setting_clone::<Panel>().unwrap_or_default();
        panel.solo_start = if self.match_screen.is_none() {
            self.lobby_start.clone()
        } else {
            None
        };
        let required = self
            .multiplayer
            .as_ref()
            .map_or(1, |options| *options.players.start());
        let here = self
            .players()
            .iter()
            .filter(|&player| self.players().status(player) == crate::PlayerStatus::Here)
            .count();
        panel.local = self.match_screen.and_then(|_| self.my_player().ok());
        panel.ready = self.resource::<ReadyMarks>().ok();
        panel.can_start = self.lobby_start.is_some()
            && here >= required
            && self
                .my_player()
                .is_ok_and(|player| self.controls_lobby(player));
        panel.can_continue = panel.can_start
            && self
                .authority
                .state
                .resources
                .get::<LobbyCheckpoint>()
                .is_some_and(LobbyCheckpoint::held);
        self.screen.set_value(panel);
    }

    #[cfg(target_os = "macos")]
    pub(super) fn lobby_ticket(&mut self, ticket: String) {
        let mut panel = self.screen.setting_clone::<Panel>().unwrap_or_default();
        panel.ticket = Some(ticket);
        self.screen.set_value(panel);
    }

    pub(super) fn lobby_orders(&mut self, orders: &mut Vec<crate::input::frame::session::Sample>) {
        use crate::input::frame::session::Sample;
        let Some(mut panel) = self.screen.setting_clone::<Panel>() else {
            return;
        };
        if let Some(ready) = panel.ready_requested.take() {
            orders.push(Sample::lobby_ready(ready));
        }
        if std::mem::take(&mut panel.continue_requested) {
            orders.push(Sample::lobby_continue());
        }
        if std::mem::take(&mut panel.requested) {
            orders.push(Sample::lobby_start());
        }
        if !orders.is_empty() {
            self.screen.set_value(panel);
        }
    }

    pub(super) fn admit_ready(
        &self,
        ready: bool,
        player: crate::Player,
        input: &mut crate::player::TickInputs,
    ) {
        if !self.in_scene::<Lobby>() {
            return;
        }
        let Some(mut marks) = self.authority.state.resources.get::<ReadyMarks>().cloned() else {
            return;
        };
        let pending = input
            .settings
            .iter()
            .position(|value| value.id() == TypeId::of::<ReadyMarks>());
        if let Some(index) = pending {
            marks = input
                .settings
                .remove(index)
                .any()
                .downcast_ref::<ReadyMarks>()
                .expect("typed ready marks")
                .clone();
        }
        marks.0[player.seat()] = ready.then_some(player);
        input.settings.push(Arc::new(marks));
    }

    pub(super) fn lobby_refused(&mut self, reason: Refusal) {
        self.screen.set_value(Panel {
            refused: Some(reason),
            ..Panel::default()
        });
        self.match_screen = Some(MatchScreen::Loading);
    }

    pub(super) fn controls_lobby(&self, player: crate::Player) -> bool {
        if self.lobby_start.is_none() || !self.in_scene::<Lobby>() {
            return false;
        }
        if matches!(
            self.screen.match_saves.role,
            crate::save::params::ScreenSaveRole::WindowlessMatch
        ) {
            self.players()
                .iter()
                .find(|&player| self.players().status(player) == crate::PlayerStatus::Here)
                == Some(player)
        } else {
            player == crate::Player::FIRST
        }
    }

    pub(super) fn lobby_destination(&self, player: crate::Player) -> Option<ValueRef> {
        if !self.controls_lobby(player) {
            return None;
        }
        let required = self
            .multiplayer
            .as_ref()
            .map_or(1, |options| *options.players.start());
        let players = self.players();
        let count = players
            .iter()
            .filter(|&player| players.status(player) == crate::PlayerStatus::Here)
            .count();
        (count >= required)
            .then(|| self.lobby_start.clone())
            .flatten()
    }
}

pub(super) fn validate(game: &Game, start: &dyn crate::runtime::Value) -> Result {
    if start.id() == TypeId::of::<Lobby>()
        || !game
            .description
            .scenes
            .iter()
            .filter_map(|scene| scene.as_ref().ok())
            .any(|(names, _)| names.id == start.id())
    {
        return Err(Error::invalid(
            "lobby",
            "the Start scene must be a registered play scene",
        ));
    }
    Ok(())
}
