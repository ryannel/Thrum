use std::ops::{Index, IndexMut};

use crate::{Component, Data, Entity, Event, Resource, TickNumber};

pub(crate) const SEAT_COUNT: usize = 4;

/// One player's stay in a seat. A later occupant receives a new identity.
#[derive(Data, Copy, Eq, Hash)]
pub struct Player {
    seat: u8,
    stay: u32,
}

impl Player {
    /// The first player of a new game.
    pub const FIRST: Self = Self { seat: 0, stay: 1 };

    /// The zero-based seat index.
    pub const fn index(self) -> u32 {
        self.seat as u32
    }

    pub(crate) const fn seat(self) -> usize {
        self.seat as usize
    }
}

impl Component for Player {}

/// A bounded UTF-8 value.
#[derive(Data, Copy, Eq)]
pub struct Text<const N: usize> {
    bytes: [u8; N],
    length: u32,
}

impl<const N: usize> Default for Text<N> {
    fn default() -> Self {
        Self {
            bytes: [0; N],
            length: 0,
        }
    }
}

impl<const N: usize> From<&str> for Text<N> {
    fn from(value: &str) -> Self {
        let mut text = Self::default();
        let mut length = value.len().min(N).min(u32::MAX as usize);
        while !value.is_char_boundary(length) {
            length -= 1;
        }
        text.bytes[..length].copy_from_slice(&value.as_bytes()[..length]);
        text.length = u32::try_from(length).expect("bounded length");
        text
    }
}

impl<const N: usize> Text<N> {
    /// Read the text, trimmed to its capacity on a character boundary.
    pub fn as_str(&self) -> &str {
        self.bytes
            .get(..self.length as usize)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or_default()
    }

    /// The number of UTF-8 bytes in this text.
    pub fn len(&self) -> usize {
        self.as_str().len()
    }

    /// Whether the text has any bytes.
    pub fn is_empty(&self) -> bool {
        self.as_str().is_empty()
    }
}

/// The current connection or occupation of a player's seat.
#[derive(Data, Copy, Eq)]
pub enum PlayerStatus {
    /// A person is here.
    Here,
    /// A person's seat is being held for them.
    Away {
        /// The tick when the player went away.
        since: TickNumber,
    },
    /// A rule supplies the player's input.
    Bot,
    /// This stay in the seat has ended.
    Gone,
}

/// A player entered the game.
#[derive(Event, Copy)]
pub struct PlayerJoined {
    /// The player who entered.
    pub player: Player,
}

/// A player left the game.
#[derive(Event, Copy)]
pub struct PlayerLeft {
    /// The player who left.
    pub player: Player,
    /// The name they used as they left.
    pub name: Text<24>,
}

/// A player went away while keeping their seat.
#[derive(Event, Copy)]
pub struct PlayerAway {
    /// The player who went away.
    pub player: Player,
}

/// A player returned to their held seat.
#[derive(Event, Copy)]
pub struct PlayerBack {
    /// The player who returned.
    pub player: Player,
}

/// A scene's spawn supplied a player's character.
#[derive(Event, Copy)]
pub struct CharacterSpawned {
    /// The character's player.
    pub player: Player,
    /// The newly spawned character.
    pub character: Entity,
}

/// The player a spawn function is preparing a character for.
#[derive(Clone, Copy)]
pub struct Joined {
    /// The joining player.
    pub player: Player,
}

/// What a scene does with a character while its player is away.
#[derive(Data, Copy, Default, Eq)]
pub enum Away {
    /// Keep the character under idle input.
    #[default]
    Idle,
    /// Remove its character until the player is back.
    Remove,
    /// Let a rule drive the character through `BotInputs`.
    Bot,
}

impl Away {
    pub(crate) fn is_bot(self, status: PlayerStatus) -> bool {
        status == PlayerStatus::Bot
            || self == Self::Bot && matches!(status, PlayerStatus::Away { .. })
    }
}

#[derive(Data, Copy, Eq)]
pub(crate) struct Occupant {
    pub(crate) player: Player,
    pub(crate) name: Text<24>,
    pub(crate) status: PlayerStatus,
    pub(crate) character: Option<Entity>,
    pub(crate) spawn_pending: bool,
}

#[doc(hidden)]
#[derive(Data)]
pub struct Roster {
    stays: [u32; SEAT_COUNT],
    seats: [Option<Occupant>; SEAT_COUNT],
    pub(crate) announce_first: bool,
}

impl Default for Roster {
    fn default() -> Self {
        let mut roster = Self {
            stays: [0; SEAT_COUNT],
            seats: [None; SEAT_COUNT],
            announce_first: true,
        };
        roster.enter(0, false);
        roster
    }
}

impl Roster {
    pub(crate) fn get(&self, player: Player) -> Option<&Occupant> {
        self.seats
            .get(player.seat())?
            .as_ref()
            .filter(|seat| seat.player == player)
    }

    pub(crate) fn get_mut(&mut self, player: Player) -> Option<&mut Occupant> {
        self.seats
            .get_mut(player.seat())?
            .as_mut()
            .filter(|seat| seat.player == player)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = Occupant> + '_ {
        self.seats.iter().flatten().copied()
    }

    pub(crate) fn person_seat(&self) -> Option<usize> {
        self.seats.iter().position(Option::is_none).or_else(|| {
            self.seats
                .iter()
                .position(|seat| seat.is_some_and(|seat| seat.status == PlayerStatus::Bot))
        })
    }

    pub(crate) fn bot_seat(&self) -> Option<usize> {
        self.seats.iter().rposition(Option::is_none)
    }

    pub(crate) fn occupant(&self, seat: usize) -> Option<Occupant> {
        self.seats[seat]
    }

    pub(crate) fn enter(&mut self, seat: usize, bot: bool) -> Player {
        const PEOPLE: [&str; SEAT_COUNT] = ["Player 1", "Player 2", "Player 3", "Player 4"];
        const BOTS: [&str; SEAT_COUNT] = ["Bot 1", "Bot 2", "Bot 3", "Bot 4"];
        self.stays[seat] = self.stays[seat]
            .checked_add(1)
            .expect("seat identity exhausted");
        let player = Player {
            seat: u8::try_from(seat).expect("valid seat"),
            stay: self.stays[seat],
        };
        self.seats[seat] = Some(Occupant {
            player,
            name: Text::from(if bot { BOTS[seat] } else { PEOPLE[seat] }),
            status: if bot {
                PlayerStatus::Bot
            } else {
                PlayerStatus::Here
            },
            character: None,
            spawn_pending: true,
        });
        player
    }

    pub(crate) fn leave(&mut self, player: Player) -> Option<Occupant> {
        self.get(player)?;
        self.seats[player.seat()].take()
    }
}

/// Read the current roster in seat order.
#[derive(Clone, Copy)]
pub struct Players<'t>(pub(crate) &'t Roster);

impl Players<'_> {
    /// The current players in seat order.
    pub fn iter(self) -> impl Iterator<Item = Player> + use<> {
        self.0
            .seats
            .map(|seat| seat.map(|seat| seat.player))
            .into_iter()
            .flatten()
    }

    /// The number of occupied seats.
    pub fn count(self) -> usize {
        self.iter().count()
    }

    /// The host's player identity.
    pub fn host(self) -> Player {
        self.0
            .iter()
            .find(|seat| seat.status != PlayerStatus::Bot)
            .map_or(Player::FIRST, |seat| seat.player)
    }

    /// The name used by a current player.
    pub fn name(self, player: Player) -> Text<24> {
        self.0
            .get(player)
            .map_or_else(Text::default, |seat| seat.name)
    }

    /// The current character assigned to this player.
    pub fn character(self, player: Player) -> Option<Entity> {
        self.0.get(player)?.character
    }

    /// The current status of this exact stay in the seat.
    pub fn status(self, player: Player) -> PlayerStatus {
        self.0
            .get(player)
            .map_or(PlayerStatus::Gone, |seat| seat.status)
    }
}

/// One saved value for each occupied seat, with departed values retained for the tick.
#[derive(Data)]
struct SeatValues<T> {
    players: [Option<Player>; SEAT_COUNT],
    values: [T; SEAT_COUNT],
    departed: [Option<(Player, T)>; SEAT_COUNT],
}

/// One saved value for each occupied seat, with departed values retained for the tick.
#[derive(Clone, Debug, PartialEq)]
pub struct PerPlayer<T: Data>(SeatValues<T>);

impl<T: Data + Default> Default for PerPlayer<T> {
    fn default() -> Self {
        Self(SeatValues {
            players: [None; SEAT_COUNT],
            values: std::array::from_fn(|_| T::default()),
            departed: std::array::from_fn(|_| None),
        })
    }
}

impl<T: Data + Default> Resource for PerPlayer<T> {}

impl<T: Data + Default> Data for PerPlayer<T> {
    const SCHEMA: &'static str = "thrum::PerPlayer";
    const SCHEMA_ID: u128 = crate::__derive::schema_id(Self::SCHEMA, &[T::SCHEMA_ID]);

    fn same_encoding(&self, other: &Self) -> bool {
        self.0.same_encoding(&other.0)
    }

    fn write(&self, writer: &mut crate::__derive::DataWriter<'_, '_>) {
        self.0.write(writer);
    }

    fn read(
        reader: &mut crate::__derive::DataReader<'_, '_>,
    ) -> Result<Self, crate::__derive::InvalidData> {
        SeatValues::read(reader).map(Self)
    }

    fn update_players(&mut self, players: Players<'_>, new_tick: bool) {
        if new_tick {
            self.0.departed = std::array::from_fn(|_| None);
        }
        for seat in 0..SEAT_COUNT {
            let current = players.0.occupant(seat).map(|entry| entry.player);
            if current == self.0.players[seat] {
                continue;
            }
            if let Some(leaver) = self.0.players[seat] {
                let value = std::mem::take(&mut self.0.values[seat]);
                self.0.departed[seat] = Some((leaver, value));
            }
            self.0.players[seat] = current;
        }
    }
}

impl<T: Data> PerPlayer<T> {
    /// The current player's value.
    pub fn get(&self, player: Player) -> Option<&T> {
        (self.0.players.get(player.seat())? == &Some(player)).then(|| &self.0.values[player.seat()])
    }

    /// The current player's value, for a rule to change.
    pub fn get_mut(&mut self, player: Player) -> Option<&mut T> {
        (self.0.players.get(player.seat())? == &Some(player))
            .then(|| &mut self.0.values[player.seat()])
    }

    /// The value this player held before leaving in the current tick.
    pub fn departed(&self, player: Player) -> Option<&T> {
        let (leaver, value) = self.0.departed.get(player.seat())?.as_ref()?;
        (*leaver == player).then_some(value)
    }

    /// The values of current players in seat order.
    pub fn iter(&self) -> impl Iterator<Item = (Player, &T)> {
        self.0
            .players
            .iter()
            .zip(&self.0.values)
            .filter_map(|(player, value)| Some(((*player)?, value)))
    }

    /// Writable values of current players in seat order.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Player, &mut T)> {
        self.0
            .players
            .iter()
            .zip(&mut self.0.values)
            .filter_map(|(player, value)| Some(((*player)?, value)))
    }
}

impl<T: Data> Index<Player> for PerPlayer<T> {
    type Output = T;

    fn index(&self, player: Player) -> &T {
        self.get(player)
            .expect("player no longer occupies this seat")
    }
}

impl<T: Data> IndexMut<Player> for PerPlayer<T> {
    fn index_mut(&mut self, player: Player) -> &mut T {
        self.get_mut(player)
            .expect("player no longer occupies this seat")
    }
}

#[derive(Clone, Copy)]
pub(crate) enum RosterChange {
    Join { seat: usize, bot: bool },
    Leave(Player),
    Away(Player),
    Back(Player),
}

impl RosterChange {
    pub(crate) fn preview(self, roster: &mut Roster) {
        match self {
            Self::Join { seat, bot } => {
                roster.enter(seat, bot);
            }
            Self::Leave(player) => {
                roster.leave(player);
            }
            Self::Away(player) => {
                if let Some(entry) = roster.get_mut(player)
                    && entry.status == PlayerStatus::Here
                {
                    entry.status = PlayerStatus::Away {
                        since: TickNumber::default(),
                    };
                }
            }
            Self::Back(player) => {
                if let Some(entry) = roster.get_mut(player)
                    && matches!(entry.status, PlayerStatus::Away { .. })
                {
                    entry.status = PlayerStatus::Here;
                }
            }
        }
    }

    pub(crate) fn apply(
        self,
        roster: &mut Roster,
        events: &mut crate::runtime::EventBuffers,
        tick: TickNumber,
        away: Away,
    ) -> Option<Entity> {
        match self {
            Self::Join { seat, bot } => {
                let replaced = roster.occupant(seat);
                let retired = replaced
                    .and_then(|old| Self::Leave(old.player).apply(roster, events, tick, away));
                let player = roster.enter(seat, bot);
                events.extend(std::iter::once(PlayerJoined { player }));
                retired
            }
            Self::Leave(player) => {
                let old = roster.leave(player)?;
                events.extend(std::iter::once(PlayerLeft {
                    player,
                    name: old.name,
                }));
                old.character
            }
            Self::Away(player) => {
                let entry = roster.get_mut(player)?;
                if entry.status != PlayerStatus::Here {
                    return None;
                }
                entry.status = PlayerStatus::Away { since: tick };
                events.extend(std::iter::once(PlayerAway { player }));
                (away == Away::Remove)
                    .then(|| entry.character.take())
                    .flatten()
            }
            Self::Back(player) => {
                let entry = roster.get_mut(player)?;
                if matches!(entry.status, PlayerStatus::Away { .. }) {
                    entry.status = PlayerStatus::Here;
                    entry.spawn_pending |= away == Away::Remove && entry.character.is_none();
                    events.extend(std::iter::once(PlayerBack { player }));
                }
                None
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct TickInputs {
    pub(crate) roster: Vec<RosterChange>,
    pub(crate) frames: Box<[crate::input::frame::OfferedFrame; SEAT_COUNT]>,
}

impl Clone for TickInputs {
    fn clone(&self) -> Self {
        Self {
            roster: self.roster.clone(),
            frames: self.frames.clone(),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.roster.clone_from(&source.roster);
        self.frames.copy_from_slice(source.frames.as_slice());
    }
}

use crate::rule::params::{Param, ParameterList, ReadContext, ReadOnly};

// SAFETY: This adapter only copies the roster into its own invocation scratch.
#[expect(unsafe_code, reason = "trusted SDK roster adapter")]
unsafe impl Param for Players<'_> {
    type State = Roster;
    type Item<'t> = Players<'t>;

    fn describe(_: &str, _: &mut ParameterList) {}

    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> crate::Result {
        state.clone_from(&context.candidate.state.roster);
        Ok(())
    }

    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Players<'t> {
        Players(state)
    }
}

impl ReadOnly for Players<'_> {}

/// Change the roster or the character a player controls.
pub struct PlayersMut<'t>(&'t mut RosterWrites);

impl PlayersMut<'_> {
    /// The current players by seat. The iterator owns its small snapshot.
    pub fn iter(&self) -> impl Iterator<Item = Player> + use<> {
        Players(&self.0.roster).iter()
    }

    /// The number of occupied seats.
    pub fn count(&self) -> usize {
        Players(&self.0.roster).count()
    }

    /// The host's player identity.
    pub fn host(&self) -> Player {
        Players(&self.0.roster).host()
    }

    /// The name used by a current player.
    pub fn name(&self, player: Player) -> Text<24> {
        Players(&self.0.roster).name(player)
    }

    /// The current character assigned to this player.
    pub fn character(&self, player: Player) -> Option<Entity> {
        Players(&self.0.roster).character(player)
    }

    /// The current status of this exact stay in the seat.
    pub fn status(&self, player: Player) -> PlayerStatus {
        Players(&self.0.roster).status(player)
    }

    /// Add a bot in the highest free seat, or return `None` when full.
    pub fn add_bot(&mut self) -> Option<Player> {
        let seat = self.0.roster.bot_seat()?;
        let command = RosterChange::Join { seat, bot: true };
        command.preview(&mut self.0.roster);
        self.0.commands.push(PlayerEdit::Roster(command));
        self.0.roster.occupant(seat).map(|occupant| occupant.player)
    }

    /// Remove a bot and its character.
    pub fn remove_bot(&mut self, player: Player) {
        if self.status(player) == PlayerStatus::Bot {
            let command = RosterChange::Leave(player);
            command.preview(&mut self.0.roster);
            self.0.commands.push(PlayerEdit::Roster(command));
        }
    }

    /// Request a fresh character from the scene's spawn.
    pub fn respawn(&mut self, player: Player) {
        if let Some(entry) = self.0.roster.get_mut(player) {
            entry.spawn_pending = true;
            self.0.commands.push(PlayerEdit::Respawn(player));
        }
    }

    /// Give an unclaimed live entity to the player.
    pub fn possess(&mut self, player: Player, entity: Entity) -> bool {
        if self
            .0
            .roster
            .iter()
            .any(|seat| seat.character == Some(entity))
            || !self
                .0
                .live
                .as_ref()
                .is_some_and(|live| live.binary_search_by_key(&entity, |row| row.0).is_ok())
        {
            return false;
        }
        let Some(occupant) = self.0.roster.get_mut(player) else {
            return false;
        };
        occupant.character = Some(entity);
        occupant.spawn_pending = false;
        self.0.commands.push(PlayerEdit::Possess(player, entity));
        true
    }
}

/// Scratch used by one invocation of a roster writer.
#[doc(hidden)]
#[derive(Default)]
pub struct RosterWrites {
    roster: Roster,
    live: Option<crate::runtime::LiveDirectory>,
    commands: Vec<PlayerEdit>,
}

#[derive(Clone, Copy)]
pub(crate) enum PlayerEdit {
    Roster(RosterChange),
    Respawn(Player),
    Possess(Player, Entity),
}

// SAFETY: This writer only lends its own commands and roster scratch.
#[expect(unsafe_code, reason = "trusted SDK roster writer")]
unsafe impl Param for PlayersMut<'_> {
    type State = RosterWrites;
    type Item<'t> = PlayersMut<'t>;

    fn describe(name: &str, list: &mut ParameterList) {
        list.writer::<RosterWrites>(name);
    }

    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> crate::Result {
        state.roster.clone_from(&context.candidate.state.roster);
        state.live = Some(std::sync::Arc::clone(context.entities));
        state.commands.clear();
        Ok(())
    }

    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> PlayersMut<'t> {
        PlayersMut(state)
    }

    fn journal(state: &mut Self::State, _: &mut crate::__derive::Context<'_, '_>) -> crate::Result {
        state.live = None;
        Ok(())
    }

    fn write(
        state: &mut Self::State,
        context: &mut crate::__derive::Context<'_, '_>,
    ) -> crate::Result {
        context.candidate.player_edits.append(&mut state.commands);
        Ok(())
    }
}

pub(crate) fn mutates_roster(signature: &crate::rule::access::Signature) -> bool {
    signature.0.iter().any(|parameter| {
        matches!(parameter,
        crate::rule::access::Parameter::Exclusive(_, access)
        if access.id == std::any::TypeId::of::<RosterWrites>())
    })
}
