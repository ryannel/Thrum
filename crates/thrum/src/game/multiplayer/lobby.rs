use std::{any::TypeId, sync::Arc};

mod setup;
pub use setup::HostPanel;
pub(in crate::game) use setup::SetupSelector;
pub(crate) use setup::SetupWire;
mod checkpoint;
pub(in crate::game) use checkpoint::Continue;
pub(crate) use checkpoint::{LobbyCheckpoint, Selector, read_checkpoint};

use thrum_network::session::Refusal;

use super::{Game, MatchScreen, NewGame, Result};
use crate::{
    Error, Players, Request, Scene, SceneType, Screen, TestGame, Ui,
    runtime::{Value, ValueRef},
};

/// The ordinary scene used by the SDK's standard lobby.
///
/// ```
/// use thrum::prelude::*;
/// let _lobby = Lobby::standard();
/// ```
#[derive(crate::Scene, Default)]
pub struct Lobby;

type PanelRegistration = Box<dyn FnOnce(&mut Scene<Lobby>) + Send>;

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
    setup: Option<(SetupWire, ValueRef)>,
    panel: Option<PanelRegistration>,
    selector: Option<SetupSelector>,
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

    /// Select the scene from a validated checkpoint using a named rule function.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Save)] struct Journey(u32);
    /// #[derive(Scene)] struct Region(u32);
    /// fn where_to(save: &Journey) -> Region { Region(save.0) }
    /// let _lobby = Lobby::standard().continues_with(Slot::AUTO, where_to);
    /// ```
    pub fn continues_with<T, S, F>(mut self, slot: crate::Slot, select: F) -> Self
    where
        T: crate::SaveType,
        S: SceneType,
        F: Fn(&T) -> S + Send + Sync + 'static,
    {
        self.checkpoint = Some(Continue::select::<T, S, F>(slot, select));
        self
    }

    /// Draw a panel whose changes are sent as the host's ordered setup choice.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Resource, Default)] struct Setup(u32);
    /// fn panel(ui: &mut Ui<'_>, setup: &mut Setup) {
    ///     if ui.button("Hard").clicked() { setup.0 = 2; }
    /// }
    /// let _lobby = Lobby::standard().host_panel(panel);
    /// ```
    pub fn host_panel<T, M>(mut self, panel: impl HostPanel<T, M> + Send + 'static) -> Self
    where
        T: crate::Resource + Default,
    {
        self.setup = Some((SetupWire::of::<T>(), Arc::new(T::default())));
        self.panel = Some(Box::new(move |scene| panel.add_to(scene)));
        self
    }

    /// Select the fresh starting scene from the lobby setup using a named rule function.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Resource, Default)] struct Setup(u32);
    /// #[derive(Scene)] struct Arena(u32);
    /// fn choose(setup: &Setup) -> Arena { Arena(setup.0) }
    /// let _lobby = Lobby::standard().starts_with(choose);
    /// ```
    pub fn starts_with<T, S, F>(mut self, choose: F) -> Self
    where
        T: crate::Resource + Default,
        S: SceneType,
        F: Fn(&T) -> S + Send + Sync + 'static,
    {
        self.setup
            .get_or_insert_with(|| (SetupWire::of::<T>(), Arc::new(T::default())));
        self.selector = Some(SetupSelector::of::<T, S, F>(choose));
        self.start = None;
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
        self.selector = None;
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
        let continued = lobby
            .checkpoint
            .as_ref()
            .and_then(|save| save.selector.as_ref())
            .map(|select| select.scene);
        let scene_start = start.clone();
        let selected = lobby.selector.as_ref().map(|selector| selector.scene);
        let panel = lobby.panel;
        let mut game = self.scene(move |scene: &mut Scene<Lobby>| {
            if let Some(start) = scene_start {
                scene.accepts_kind(start.id(), start.name());
            }
            if ready {
                scene.resource(ReadyMarks::default());
            }
            if let Some(scene_id) = continued {
                scene.accepts_kind(scene_id, "the lobby's scene");
            }
            if has_checkpoint {
                scene.resource(LobbyCheckpoint::default());
            }
            if let Some(scene_id) = selected {
                scene.accepts_kind(scene_id, "the lobby's scene");
            }
            scene.each_frame(picture);
            if let Some(panel) = panel {
                panel(scene);
            }
        });
        game.description.lobby_start = start;
        game.description.lobby_checkpoint = lobby.checkpoint;
        game.description.lobby_selector = lobby.selector;
        if let Some((wire, default)) = lobby.setup {
            game.description.resources.push(default);
            game.description.lobby_setup = Some(wire);
        }
        game
    }
}

#[derive(Clone, Default)]
pub(super) struct Panel {
    solo_start: Option<ValueRef>,
    entry: Entry,
    refused: Option<Refusal>,
    enter: Option<Entry>,
    seats: Option<usize>,
    ready: Option<ReadyMarks>,
    local: Option<crate::Player>,
    ready_requested: Option<bool>,
    can_configure: bool,
    setup_requested: Option<ValueRef>,
    paste_prompt: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Entry {
    #[default]
    Unavailable,
    Fresh,
    Checkpoint,
}

#[derive(crate::Resource, Default)]
struct ReadyMarks([Option<crate::Player>; crate::player::SEAT_COUNT]);

pub(in crate::game) fn decode_ready(
    name: &str,
    bytes: &[u8],
    content: &crate::content::Catalog,
) -> Option<std::result::Result<ValueRef, String>> {
    (name == crate::names::type_name::<ReadyMarks>())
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
    #[bind(crate::Key::H)]
    host: crate::Button,
    #[bind(crate::Key::J)]
    join: crate::Button,
    #[bind(crate::Key::B)]
    back: crate::Button,
    #[bind(crate::Key::Y)]
    copy_ticket: crate::Button,
}

fn picture(
    mut ui: Ui<'_>,
    players: Players<'_>,
    mut panel: Screen<'_, Panel>,
    mut request: Request<'_>,
    mut session: super::Session<'_>,
    seats: crate::LocalSeats<'_>,
) {
    if let Some(ticket) = session.dropped_ticket() {
        session.join(ticket);
    }
    if let super::SessionState::Closed { reason } = session.state() {
        ui.title("Lobby");
        ui.text(reason);
        if let Some(label) = session.retry_label()
            && super::closing::retry_helps(reason)
            && ui
                .button(label)
                .pressed_by(if label == "Host again" {
                    LobbyKeys::HOST
                } else {
                    LobbyKeys::JOIN
                })
                .clicked()
        {
            session.retry();
        }
        if ui.button("Back").pressed_by(LobbyKeys::BACK).clicked() {
            session.leave();
        }
        return;
    }
    if let super::SessionState::Joining { progress } = session.state() {
        ui.title("Lobby");
        ui.text(*progress);
        if ui.button("Back").pressed_by(LobbyKeys::BACK).clicked() {
            session.leave();
        }
        return;
    }
    if let Some(refused) = panel.refused {
        ui.title("Lobby");
        ui.text(super::closing::refused(refused));
        return;
    }
    if panel.solo_start.is_some() {
        ui.title("Lobby");
        let together = seats.iter().count() > 1;
        if together {
            people_here(&mut ui, seats);
        } else if seats.have_a_free_pad() && !seats.are_full() {
            ui.text("Press Start on a pad to play together here.");
        }
        // A match has one seat for each machine.
        let far = !together;
        if far && session.can_host() && ui.button("Host").pressed_by(LobbyKeys::HOST).clicked() {
            session.host();
        }
        if far && session.can_join() && ui.button("Join").pressed_by(LobbyKeys::JOIN).clicked() {
            panel.paste_prompt = true;
        }
        if panel.paste_prompt {
            ui.text(if session.has_service() {
                "Paste the invite code or open the invite link."
            } else {
                "Paste the host's ticket."
            });
        }
        if ui
            .button(if together {
                "Play together"
            } else {
                "Play alone"
            })
            .pressed_by(LobbyKeys::START)
            .clicked()
            && let Some(start) = &panel.solo_start
        {
            request.described_scene(Arc::clone(start));
        }
    } else {
        // A full roster, both start options and clipboard feedback do not
        // fit in a single column on the standard Mac game window.
        ui.left(|ui| roster(ui, players, &panel));
        ui.right(|ui| match_actions(ui, &mut panel, &session));
    }
}

/// Who sits at this machine, and a way home for each but the first.
fn people_here(ui: &mut Ui<'_>, seats: crate::LocalSeats<'_>) {
    for here in seats.iter() {
        let who = here.player().index() + 1;
        let device = match here.device() {
            _ if here.needs_a_pad() => "No pad",
            crate::Device::Pad => "Pad",
            _ => "Keyboard",
        };
        ui.text(format!("Player {who} / {device}"));
    }
    for here in seats.iter().skip(1) {
        let who = here.player().index() + 1;
        if ui.button(format!("Player {who} leaves")).clicked() {
            here.leave();
        }
    }
    ui.text("To play over the network, one person sits at each machine.");
}

fn roster(ui: &mut Ui<'_>, players: Players<'_>, panel: &Panel) {
    ui.title("Lobby");
    if let Some(limit) = panel.seats {
        let held = players
            .iter()
            .filter(|&player| {
                matches!(
                    players.status(player),
                    crate::PlayerStatus::Here | crate::PlayerStatus::Away { .. }
                )
            })
            .count();
        ui.text(format!("Seats {held} / {limit}"));
    }
    for player in players.iter() {
        let ready = panel
            .ready
            .as_ref()
            .is_some_and(|marks| marks.ready(player));
        let status = match players.status(player) {
            crate::PlayerStatus::Here => "Here",
            crate::PlayerStatus::Away { .. } => "Away",
            crate::PlayerStatus::Bot => "Bot",
            crate::PlayerStatus::Gone => "Gone",
        };
        ui.text(format!(
            "Player {} / {status}{}",
            player.index() + 1,
            if ready { " / Ready" } else { "" }
        ));
    }
}

fn match_actions(ui: &mut Ui<'_>, panel: &mut Panel, session: &super::Session<'_>) {
    if let Some(invite) = session.invite() {
        // Large enough to read aloud across a room.
        ui.text("Invite code");
        ui.title(invite.code());
        let copy = match (session.ticket_copy_result(), invite.link().is_some()) {
            (Some(true), true) => "Invite link copied.",
            (Some(true), false) => "Invite code copied.",
            (Some(false), _) => "Copy failed. Retry",
            (None, true) => "Copy invite link",
            (None, false) => "Copy invite code",
        };
        if ui.button(copy).pressed_by(LobbyKeys::COPY_TICKET).clicked() {
            session.copy_ticket(invite.shared());
        }
    } else if let super::SessionState::Hosting {
        ticket: Some(ticket),
        ..
    } = session.state()
        && cfg!(all(feature = "play", target_os = "macos"))
    {
        let copy = match session.ticket_copy_result() {
            Some(true) => "Match ticket copied.",
            Some(false) => "Copy failed. Retry",
            None => "Copy match ticket",
        };
        if ui.button(copy).pressed_by(LobbyKeys::COPY_TICKET).clicked() {
            session.copy_ticket(ticket);
        }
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
    if panel.entry == Entry::Checkpoint
        && ui
            .button("Continue")
            .pressed_by(LobbyKeys::RESUME)
            .clicked()
    {
        panel.enter = Some(Entry::Checkpoint);
    }
    if panel.entry != Entry::Unavailable
        && ui.button("Start").pressed_by(LobbyKeys::START).clicked()
    {
        panel.enter.get_or_insert(Entry::Fresh);
    }
}

impl TestGame {
    #[cfg(feature = "play")]
    pub(in crate::game) fn return_to_solo_lobby(&mut self) {
        self.match_screen = None;
        self.screen.player = self.players().iter().next();
        self.screen.match_saves = crate::save::params::ScreenSaveAccess::default();
        self.screen.set_value(Panel::default());
        #[cfg(feature = "dev")]
        {
            self.dev_access = crate::game::dev::Access::Solo;
            self.clear_match_dev_state();
        }
    }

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
            self.choose_start(panel.setup_requested.as_slice())
        } else {
            None
        };
        let required = self
            .multiplayer
            .as_ref()
            .map_or(1, |options| *options.players.start());
        panel.seats = self
            .multiplayer
            .as_ref()
            .map(|options| *options.players.end());
        let here = self
            .players()
            .iter()
            .filter(|&player| self.players().status(player) == crate::PlayerStatus::Here)
            .count();
        panel.local = self.match_screen.and_then(|_| self.my_player().ok());
        panel.ready = self.resource::<ReadyMarks>().ok();
        panel.can_configure = self
            .my_player()
            .is_ok_and(|player| self.controls_lobby(player))
            || self.match_screen.is_none();
        let can_start = self.has_start()
            && here >= required
            && self
                .my_player()
                .is_ok_and(|player| self.controls_lobby(player));
        panel.entry = if !can_start {
            Entry::Unavailable
        } else if self
            .authority
            .state
            .resources
            .get::<LobbyCheckpoint>()
            .is_some_and(LobbyCheckpoint::held)
        {
            Entry::Checkpoint
        } else {
            Entry::Fresh
        };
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
        if let Some(setup) = panel.setup_requested.take()
            && let Some(order) = Sample::lobby_setup(setup.as_ref())
        {
            orders.push(order);
        }
        match panel.enter.take() {
            Some(Entry::Checkpoint) => orders.push(Sample::lobby_continue()),
            Some(Entry::Fresh) => orders.push(Sample::lobby_start()),
            Some(Entry::Unavailable) | None => {}
        }
        if !orders.is_empty() {
            self.screen.set_value(panel);
        }
    }

    pub(in crate::game) fn admit_solo_lobby_setup(&mut self) {
        let Some(mut panel) = self.screen.setting_clone::<Panel>() else {
            return;
        };
        if panel.solo_start.is_some()
            && self.screen.requested_scene.get_mut().is_some()
            && let Some(setup) = panel.setup_requested.take()
        {
            self.inputs.settings.push(setup);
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
        self.screen.session.state = super::SessionState::Closed {
            reason: super::closing::refused(reason).into(),
        };
    }

    /// A new link asks the host again, so an earlier refusal no longer stands.
    pub(super) fn lobby_asks_again(&mut self) {
        if let Some(mut panel) = self.screen.setting_clone::<Panel>()
            && panel.refused.take().is_some()
        {
            self.screen.set_value(panel);
        }
    }

    pub(super) fn controls_lobby(&self, player: crate::Player) -> bool {
        if !self.has_start() || !self.in_scene::<Lobby>() {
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

    fn choose_start(&self, setups: &[ValueRef]) -> Option<ValueRef> {
        if let Some(selector) = &self.lobby_selector {
            let kind = selector.setup.kind;
            let state = &self.authority.state;
            let staged = setups
                .iter()
                .rev()
                .find(|value| value.id() == kind)
                .map(Arc::as_ref);
            return selector.pick(staged.or_else(|| state.resources.value(kind))?);
        }
        self.lobby_start.clone()
    }

    fn has_start(&self) -> bool {
        self.lobby_start.is_some() || self.lobby_selector.is_some()
    }

    /// Send a new host setup value through the lobby's ordered input path.
    ///
    /// # Errors
    /// The local player does not control the lobby, or the value is invalid.
    ///
    /// ```
    /// use thrum::{TestGame, prelude::*};
    /// #[derive(Resource)] struct Setup(u32);
    /// fn edit(game: &mut TestGame) -> Result { game.set_setup(Setup(3)) }
    /// # fn main() {}
    /// ```
    pub fn set_setup(&mut self, setup: impl crate::Resource) -> Result {
        let player = self.my_player()?;
        let wire = self
            .authority
            .program
            .lobby_setup
            .ok_or_else(|| Error::invalid("lobby setup", "the game has no setup"))?;
        if !self.controls_lobby(player) || wire.kind != setup.id() {
            return Err(Error::invalid(
                "lobby setup",
                "the local player or setup type does not match the lobby",
            ));
        }
        self.authority
            .program
            .content
            .check_value(&setup, || wire.name.to_owned())?;
        crate::runtime::check_value(&setup)?;
        if crate::input::frame::session::Sample::lobby_setup(&setup).is_none() {
            return Err(Error::invalid(
                wire.name,
                "the lobby setup exceeds one ordered action",
            ));
        }
        let mut panel = self.screen.setting_clone::<Panel>().unwrap_or_default();
        panel.setup_requested = Some(Arc::new(setup));
        self.screen.set_value(panel);
        Ok(())
    }

    pub(super) fn lobby_destination(
        &self,
        player: crate::Player,
        input: &crate::player::TickInputs,
    ) -> Option<ValueRef> {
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
            .then(|| self.choose_start(&input.settings))
            .flatten()
    }
}

pub(super) fn validate(game: &Game, start: &dyn Value) -> Result {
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
