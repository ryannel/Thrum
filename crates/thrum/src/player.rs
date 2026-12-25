use std::ops::{Index, IndexMut};

use crate::{Component, Data, Entity, Event, Resource, TickNumber};

#[cfg(feature = "multiplayer")]
mod seated;
#[cfg(feature = "multiplayer")]
pub(crate) use seated::Seated;

pub(crate) const SEAT_COUNT: usize = 16;

/// The seats every world has had since matches held four, and all that a game has which says nothing of a match.
///
/// Whatever is kept for each seat is written for these as it always was. What further seats hold is written behind
/// it once somebody has sat there, so a world of four keeps its bytes and its digest.
pub(crate) const FIRST_SEATS: usize = 4;

/// The people who can play at one machine.
pub(crate) const PLACES: usize = 4;

/// One player's stay in a seat. A later occupant receives a new identity.
#[derive(Data, Copy, Eq, Hash)]
#[data(codec = Self)]
///
/// ```
/// assert_eq!(thrum::Player::FIRST.index(), 0);
/// ```
pub struct Player {
    seat: u8,
    stay: u32,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "Player")]
pub(crate) struct RecordingPlayer {
    seat: u8,
    stay: u32,
}

impl Player {
    #[cfg_attr(
        not(target_arch = "wasm32"),
        expect(
            clippy::trivially_copy_pass_by_ref,
            reason = "the Data derive lends the value to its alternate codec"
        )
    )]
    fn write_fields(&self, writer: &mut crate::data::DataWriter<'_, '_>) {
        self.seat.write(writer);
        self.stay.write(writer);
    }

    fn read_fields(
        reader: &mut crate::data::DataReader<'_, '_>,
    ) -> Result<Self, crate::data::InvalidData> {
        let seat: u8 = reader.field("seat")?;
        let stay: u32 = reader.field("stay")?;
        if usize::from(seat) >= SEAT_COUNT || stay == 0 {
            return Err(crate::data::InvalidData);
        }
        Ok(Self { seat, stay })
    }

    /// The first player of a new game.
    ///
    /// ```
    /// assert_eq!(thrum::Player::FIRST.index(), 0);
    /// ```
    pub const FIRST: Self = Self { seat: 0, stay: 1 };

    /// The zero-based seat index.
    ///
    /// ```
    /// assert_eq!(thrum::Player::FIRST.index(), 0);
    /// ```
    pub const fn index(self) -> u32 {
        self.seat as u32
    }

    pub(crate) fn control_stream(self) -> u64 {
        // Keep player stays distinct and in a separate domain from per-tick run counts.
        (1 << 63) | (u64::from(self.stay) << 8) | u64::from(self.seat)
    }

    pub(crate) const fn seat(self) -> usize {
        self.seat as usize
    }
}

impl Component for Player {}
impl crate::data::FrameComponent for Player {}

/// A bounded UTF-8 value.
#[derive(Data, Copy, Eq)]
///
/// ```
/// let text = thrum::Text::<8>::from("Mina");
/// assert_eq!(text.as_str(), "Mina");
/// ```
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
    /// A word and a number after it. Rules call this, so it allocates nothing.
    fn numbered(word: &str, number: usize) -> Self {
        use std::io::Write as _;
        let mut text = Self::default();
        let mut rest = &mut text.bytes[..];
        // What does not fit is left out.
        write!(rest, "{word} {number}").ok();
        let left = rest.len();
        text.length = u32::try_from(N - left).expect("bounded length");
        text
    }

    /// Read the text, trimmed to its capacity on a character boundary.
    ///
    /// ```
    /// assert_eq!(thrum::Text::<2>::from("Ada").as_str(), "Ad");
    /// ```
    pub fn as_str(&self) -> &str {
        self.bytes
            .get(..self.length as usize)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .unwrap_or_default()
    }

    /// The number of UTF-8 bytes in this text.
    ///
    /// ```
    /// assert_eq!(thrum::Text::<8>::from("Ada").len(), 3);
    /// ```
    pub fn len(&self) -> usize {
        self.as_str().len()
    }

    /// Whether the text has any bytes.
    ///
    /// ```
    /// assert!(thrum::Text::<8>::default().is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.as_str().is_empty()
    }
}

/// The current connection or occupation of a player's seat.
#[derive(Data, Copy, Eq)]
///
/// ```
/// use thrum::PlayerStatus;
/// assert_ne!(PlayerStatus::Here, PlayerStatus::Gone);
/// ```
pub enum PlayerStatus {
    /// A person is here.
    ///
    /// ```
    /// assert!(matches!(thrum::PlayerStatus::Here, thrum::PlayerStatus::Here));
    /// ```
    Here,
    /// A person's seat is being held for them.
    ///
    /// ```
    /// let now = thrum::Tick::test(8).number();
    /// let status = thrum::PlayerStatus::Away { since: now };
    /// assert!(matches!(status, thrum::PlayerStatus::Away { since } if since == now));
    /// ```
    Away {
        /// The tick when the player went away.
        ///
        /// ```
        /// let now = thrum::Tick::test(8).number();
        /// let status = thrum::PlayerStatus::Away { since: now };
        /// assert!(matches!(status, thrum::PlayerStatus::Away { since } if since == now));
        /// ```
        since: TickNumber,
    },
    /// A rule supplies the player's input.
    ///
    /// ```
    /// assert_eq!(thrum::PlayerStatus::Bot, thrum::PlayerStatus::Bot);
    /// ```
    Bot,
    /// This stay in the seat has ended.
    ///
    /// ```
    /// assert_eq!(thrum::PlayerStatus::Gone, thrum::PlayerStatus::Gone);
    /// ```
    Gone,
}

/// A player entered the game.
#[derive(Event, Copy)]
///
/// ```
/// let event = thrum::PlayerJoined { player: thrum::Player::FIRST };
/// assert_eq!(event.player, thrum::Player::FIRST);
/// ```
pub struct PlayerJoined {
    /// The player who entered.
    ///
    /// ```
    /// let event = thrum::PlayerJoined { player: thrum::Player::FIRST };
    /// assert_eq!(event.player, thrum::Player::FIRST);
    /// ```
    pub player: Player,
}

/// A player left the game.
#[derive(Event, Copy)]
///
/// ```
/// let event = thrum::PlayerLeft { player: thrum::Player::FIRST, name: thrum::Text::from("Mina") };
/// assert_eq!(event.player, thrum::Player::FIRST);
/// assert_eq!(event.name.as_str(), "Mina");
/// ```
pub struct PlayerLeft {
    /// The player who left.
    ///
    /// ```
    /// let event = thrum::PlayerLeft { player: thrum::Player::FIRST, name: thrum::Text::from("Mina") };
    /// assert_eq!(event.player, thrum::Player::FIRST);
    /// assert_eq!(event.name.as_str(), "Mina");
    /// ```
    pub player: Player,
    /// The name they used as they left.
    ///
    /// ```
    /// let event = thrum::PlayerLeft { player: thrum::Player::FIRST, name: thrum::Text::from("Mina") };
    /// assert_eq!(event.player, thrum::Player::FIRST);
    /// assert_eq!(event.name.as_str(), "Mina");
    /// ```
    pub name: Text<24>,
}

/// A player went away while keeping their seat.
#[derive(Event, Copy)]
///
/// ```
/// let event = thrum::PlayerAway { player: thrum::Player::FIRST };
/// assert_eq!(event.player, thrum::Player::FIRST);
/// ```
pub struct PlayerAway {
    /// The player who went away.
    ///
    /// ```
    /// let event = thrum::PlayerAway { player: thrum::Player::FIRST };
    /// assert_eq!(event.player, thrum::Player::FIRST);
    /// ```
    pub player: Player,
}

/// A player returned to their held seat.
#[derive(Event, Copy)]
///
/// ```
/// let event = thrum::PlayerBack { player: thrum::Player::FIRST };
/// assert_eq!(event.player, thrum::Player::FIRST);
/// ```
pub struct PlayerBack {
    /// The player who returned.
    ///
    /// ```
    /// let event = thrum::PlayerBack { player: thrum::Player::FIRST };
    /// assert_eq!(event.player, thrum::Player::FIRST);
    /// ```
    pub player: Player,
}

/// A scene's spawn supplied a player's character.
#[derive(Event, Copy)]
///
/// ```
/// use thrum::{CharacterSpawned, Entity, Player};
/// fn character(event: CharacterSpawned) -> (Player, Entity) { (event.player, event.character) }
/// ```
pub struct CharacterSpawned {
    /// The character's player.
    ///
    /// ```
    /// use thrum::{CharacterSpawned, Entity, Player};
    /// fn character(event: CharacterSpawned) -> (Player, Entity) { (event.player, event.character) }
    /// ```
    pub player: Player,
    /// The newly spawned character.
    ///
    /// ```
    /// use thrum::{CharacterSpawned, Entity, Player};
    /// fn character(event: CharacterSpawned) -> (Player, Entity) { (event.player, event.character) }
    /// ```
    pub character: Entity,
}

/// The player a spawn function is preparing a character for.
#[derive(Clone, Copy)]
///
/// ```
/// let joined = thrum::Joined { player: thrum::Player::FIRST };
/// assert_eq!(joined.player.index(), 0);
/// ```
pub struct Joined {
    /// The joining player.
    ///
    /// ```
    /// let joined = thrum::Joined { player: thrum::Player::FIRST };
    /// assert_eq!(joined.player.index(), 0);
    /// ```
    pub player: Player,
}

/// What a scene does with a character while its player is away.
#[derive(Data, Copy, Default, Eq)]
///
/// ```
/// assert!(thrum::Away::default() == thrum::Away::Idle);
/// ```
pub enum Away {
    /// Keep the character under idle input.
    #[default]
    ///
    /// ```
    /// let policy = thrum::Away::Idle;
    /// assert!(matches!(policy, thrum::Away::Idle));
    /// ```
    Idle,
    /// Remove its character until the player is back.
    ///
    /// ```
    /// let policy = thrum::Away::Remove;
    /// assert!(matches!(policy, thrum::Away::Remove));
    /// ```
    Remove,
    /// Let a rule drive the character through `BotInputs`.
    ///
    /// ```
    /// let policy = thrum::Away::Bot;
    /// assert!(matches!(policy, thrum::Away::Bot));
    /// ```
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

/// Who holds each seat. Every tick copies this with its world, so the seats past the first four take no room until
/// somebody has sat in one of them.
#[derive(Debug)]
struct Chairs {
    first: [Option<Occupant>; FIRST_SEATS],
    further: Vec<Option<Occupant>>,
}

impl Chairs {
    const EMPTY: Self = Self {
        first: [None; FIRST_SEATS],
        further: Vec::new(),
    };

    fn at(&self, seat: usize) -> Option<&Occupant> {
        let chair = (self.first.get(seat)).or_else(|| self.further.get(seat - FIRST_SEATS));
        chair?.as_ref()
    }

    fn at_mut(&mut self, seat: usize) -> &mut Option<Occupant> {
        if seat < FIRST_SEATS {
            return &mut self.first[seat];
        }
        self.further.resize(SEAT_COUNT - FIRST_SEATS, None);
        &mut self.further[seat - FIRST_SEATS]
    }

    fn iter(&self) -> impl Iterator<Item = &Option<Occupant>> {
        self.first.iter().chain(&self.further)
    }
}

impl Clone for Chairs {
    fn clone(&self) -> Self {
        Self {
            first: self.first,
            further: self.further.clone(),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.first = source.first;
        self.further.clone_from(&source.further);
    }
}

impl PartialEq for Chairs {
    fn eq(&self, other: &Self) -> bool {
        (0..SEAT_COUNT).all(|seat| self.at(seat) == other.at(seat))
    }
}

#[doc(hidden)]
#[derive(Debug, PartialEq)]
///
/// ```
/// use thrum::{Players, __derive::Param};
/// let _: <Players<'static> as Param>::State = Default::default();
/// ```
pub struct Roster {
    stays: [u32; SEAT_COUNT],
    seats: Chairs,
    pub(crate) announce_first: bool,
}

impl Clone for Roster {
    fn clone(&self) -> Self {
        Self {
            stays: self.stays,
            seats: self.seats.clone(),
            announce_first: self.announce_first,
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.stays = source.stays;
        self.seats.clone_from(&source.seats);
        self.announce_first = source.announce_first;
    }
}

impl Default for Roster {
    fn default() -> Self {
        let mut roster = Self::empty();
        roster.announce_first = true;
        roster.enter(0, false);
        roster
    }
}

impl Roster {
    pub(crate) const fn empty() -> Self {
        Self {
            stays: [0; SEAT_COUNT],
            seats: Chairs::EMPTY,
            announce_first: false,
        }
    }

    fn is_whole(&self) -> bool {
        self.seats.iter().enumerate().all(|(seat, entry)| {
            entry.as_ref().is_none_or(|entry| {
                entry.player.seat() == seat
                    && entry.player.stay == self.stays[seat]
                    && entry.status != PlayerStatus::Gone
            })
        })
    }

    pub(crate) fn identity_counts(&self) -> [u32; SEAT_COUNT] {
        self.stays
    }

    /// Whether anybody has had a seat past the first four.
    pub(crate) fn is_wide(&self) -> bool {
        self.stays[FIRST_SEATS..].iter().any(|stay| *stay != 0)
    }

    pub(crate) fn write(&self, writer: &mut crate::data::DataWriter<'_, '_>) {
        let (stays, further_stays) = self.stays.split_at(FIRST_SEATS);
        for stay in stays {
            stay.write(writer);
        }
        for seat in &self.seats.first {
            seat.write(writer);
        }
        let wide = self.is_wide();
        (u8::from(self.announce_first) | u8::from(wide) << 1).write(writer);
        if wide {
            for (stay, seat) in std::iter::zip(further_stays, FIRST_SEATS..) {
                stay.write(writer);
                self.seats.at(seat).copied().write(writer);
            }
        }
    }

    pub(crate) fn read(
        reader: &mut crate::data::DataReader<'_, '_>,
    ) -> Result<Self, crate::data::InvalidData> {
        let mut roster = Self::empty();
        for stay in &mut roster.stays[..FIRST_SEATS] {
            *stay = u32::read(reader)?;
        }
        for seat in &mut roster.seats.first {
            *seat = Data::read(reader)?;
        }
        let holds = u8::read(reader)?;
        if holds > 3 {
            return Err(crate::data::InvalidData);
        }
        roster.announce_first = holds & 1 != 0;
        if holds & 2 != 0 {
            for seat in FIRST_SEATS..SEAT_COUNT {
                roster.stays[seat] = u32::read(reader)?;
                *roster.seats.at_mut(seat) = Data::read(reader)?;
            }
        }
        if roster.is_wide() != (holds & 2 != 0) || !roster.is_whole() {
            return Err(crate::data::InvalidData);
        }
        Ok(roster)
    }

    pub(crate) fn restarting(stays: [u32; SEAT_COUNT]) -> Self {
        let mut roster = Self {
            stays,
            seats: Chairs::EMPTY,
            announce_first: true,
        };
        roster.stays[0] = roster.stays[0].saturating_sub(1);
        roster.enter(0, false);
        roster
    }

    pub(crate) fn get(&self, player: Player) -> Option<&Occupant> {
        let seat = self.seats.at(player.seat());
        seat.filter(|seat| seat.player == player)
    }

    pub(crate) fn get_mut(&mut self, player: Player) -> Option<&mut Occupant> {
        self.get(player)?;
        self.seats.at_mut(player.seat()).as_mut()
    }

    /// The seats up to the last that anybody holds.
    pub(crate) fn seated(&self) -> usize {
        let held = self.iter().map(|occupant| occupant.player.seat() + 1);
        held.last().unwrap_or(0)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = Occupant> + '_ {
        self.seats.iter().flatten().copied()
    }

    pub(crate) fn person_seat(&self, limit: usize) -> Option<usize> {
        let mut seats = (0..limit.min(SEAT_COUNT)).map(|seat| self.seats.at(seat));
        let bot = |seat: Option<&Occupant>| seat.is_some_and(|it| it.status == PlayerStatus::Bot);
        let free = seats.clone().position(|seat| seat.is_none());
        free.or_else(|| seats.position(bot))
    }

    pub(crate) fn bot_seat(&self, reserved: [bool; SEAT_COUNT], limit: usize) -> Option<usize> {
        (0..limit.min(SEAT_COUNT))
            .rev()
            .find(|&seat| self.seats.at(seat).is_none() && !reserved[seat])
    }

    /// Every player who has a character, with it.
    pub(crate) fn characters(&self) -> impl Iterator<Item = (Player, Entity)> + '_ {
        self.iter()
            .filter_map(|seat| Some((seat.player, seat.character?)))
    }

    pub(crate) fn occupant(&self, seat: usize) -> Option<Occupant> {
        self.seats.at(seat).copied()
    }

    pub(crate) fn enter(&mut self, seat: usize, bot: bool) -> Player {
        self.stays[seat] = self.stays[seat]
            .checked_add(1)
            .expect("seat identity exhausted");
        let player = Player {
            seat: u8::try_from(seat).expect("valid seat"),
            stay: self.stays[seat],
        };
        *self.seats.at_mut(seat) = Some(Occupant {
            player,
            name: Text::numbered(if bot { "Bot" } else { "Player" }, seat + 1),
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
        self.seats.at_mut(player.seat()).take()
    }
}

/// Read the current roster in seat order.
#[derive(Clone, Copy)]
///
/// ```
/// use thrum::Players;
/// fn occupied(players: Players<'_>) -> usize { players.count() }
/// ```
pub struct Players<'t>(pub(crate) &'t Roster);

impl Players<'_> {
    /// The current players in seat order.
    ///
    /// ```
    /// use thrum::{Players, Entity, Player, PlayerStatus, Text};
    /// fn read(players: Players<'_>) -> Vec<Player> { players.iter().collect() }
    /// ```
    pub fn iter(self) -> impl Iterator<Item = Player> + use<> {
        let mut players = [None; SEAT_COUNT];
        for (seat, player) in players.iter_mut().enumerate().take(self.0.seated()) {
            *player = self.0.seats.at(seat).map(|occupant| occupant.player);
        }
        players.into_iter().flatten()
    }

    /// The number of occupied seats.
    ///
    /// ```
    /// use thrum::{Players, Entity, Player, PlayerStatus, Text};
    /// fn read(players: Players<'_>) -> usize { players.count() }
    /// ```
    pub fn count(self) -> usize {
        self.iter().count()
    }

    /// The host's player identity.
    ///
    /// ```
    /// use thrum::{Players, Entity, Player, PlayerStatus, Text};
    /// fn read(players: Players<'_>) -> Player { players.host() }
    /// ```
    pub fn host(self) -> Player {
        self.0
            .iter()
            .find(|seat| seat.status != PlayerStatus::Bot)
            .map_or(Player::FIRST, |seat| seat.player)
    }

    /// The name used by a current player.
    ///
    /// ```
    /// use thrum::{Players, Entity, Player, PlayerStatus, Text};
    /// fn read(players: Players<'_>) -> Text<24> { players.name(Player::FIRST) }
    /// ```
    pub fn name(self, player: Player) -> Text<24> {
        self.0
            .get(player)
            .map_or_else(Text::default, |seat| seat.name)
    }

    /// The current character assigned to this player.
    ///
    /// ```
    /// use thrum::{Players, Entity, Player, PlayerStatus, Text};
    /// fn read(players: Players<'_>) -> Option<Entity> { players.character(Player::FIRST) }
    /// ```
    pub fn character(self, player: Player) -> Option<Entity> {
        self.0.get(player)?.character
    }

    /// The current status of this exact stay in the seat.
    ///
    /// ```
    /// use thrum::{Players, Entity, Player, PlayerStatus, Text};
    /// fn read(players: Players<'_>) -> PlayerStatus { players.status(Player::FIRST) }
    /// ```
    pub fn status(self, player: Player) -> PlayerStatus {
        self.0
            .get(player)
            .map_or(PlayerStatus::Gone, |seat| seat.status)
    }
}

/// One saved value for each occupied seat, with departed values retained for the tick.
#[derive(Debug, PartialEq)]
///
/// ```
/// let values = thrum::PerPlayer::<u32>::default();
/// assert!(values.iter().next().is_none());
/// ```
pub struct PerPlayer<T: Data> {
    /// Who sits in each seat and their value: the first four seats, and as many more as have been needed.
    seats: Vec<(Option<Player>, T)>,
    departed: Vec<(Player, T)>,
}

/// Set on the count of departed values when further seats than the first four follow it.
const FURTHER: u64 = 1 << 63;

// Every tick copies the world's resources, and a copy that has the room allocates none.
impl<T: Data> Clone for PerPlayer<T> {
    fn clone(&self) -> Self {
        Self {
            seats: self.seats.clone(),
            departed: self.departed.clone(),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.seats.clone_from(&source.seats);
        self.departed.clone_from(&source.departed);
    }
}

impl<T: Data + Default> Default for PerPlayer<T> {
    fn default() -> Self {
        Self {
            seats: (0..FIRST_SEATS).map(|_| (None, T::default())).collect(),
            departed: Vec::new(),
        }
    }
}

impl<T: Data + Default> Resource for PerPlayer<T> {}

impl<T: Data + Default> Data for PerPlayer<T> {
    const SCHEMA: &'static str = "thrum::PerPlayer";
    const SCHEMA_ID: u128 = crate::__derive::schema_id(Self::SCHEMA, &[T::SCHEMA_ID, 2]);
    const SAVED_ID: u128 = crate::__derive::schema_id(Self::SCHEMA, &[T::SAVED_ID, 2]);

    fn same_encoding(&self, other: &Self) -> bool {
        let alike = |left: &(Option<Player>, T), right: &(Option<Player>, T)| {
            left.0 == right.0 && left.1.same_encoding(&right.1)
        };
        self.seats.len() == other.seats.len()
            && std::iter::zip(&self.seats, &other.seats).all(|(left, right)| alike(left, right))
            && self.departed.len() == other.departed.len()
            && std::iter::zip(&self.departed, &other.departed)
                .all(|(left, right)| left.same_encoding(right))
    }

    fn write(&self, writer: &mut crate::__derive::DataWriter<'_, '_>) {
        let (first, further) = self.seats.split_at(FIRST_SEATS);
        for (player, _) in first {
            player.write(writer);
        }
        for (_, value) in first {
            value.write(writer);
        }
        let departed = u64::try_from(self.departed.len()).expect("departure count fits");
        if further.is_empty() {
            departed.write(writer);
        } else {
            (departed | FURTHER).write(writer);
            (further.len() as u64).write(writer);
            for (player, value) in further {
                player.write(writer);
                value.write(writer);
            }
        }
        for departure in &self.departed {
            departure.write(writer);
        }
    }

    fn read(
        reader: &mut crate::__derive::DataReader<'_, '_>,
    ) -> Result<Self, crate::__derive::InvalidData> {
        use crate::__derive::InvalidData;

        let mut players = [None; FIRST_SEATS];
        for player in &mut players {
            *player = Option::<Player>::read(reader)?;
        }
        let mut seats = Vec::with_capacity(FIRST_SEATS);
        for player in players {
            seats.push((player, T::read(reader)?));
        }
        let count = u64::read(reader)?;
        if count & FURTHER != 0 {
            let further = usize::try_from(u64::read(reader)?).map_err(|_| InvalidData)?;
            if !(1..=SEAT_COUNT - FIRST_SEATS).contains(&further) {
                return Err(InvalidData);
            }
            for _ in 0..further {
                seats.push((Option::<Player>::read(reader)?, T::read(reader)?));
            }
        }
        let count = usize::try_from(count & !FURTHER).map_err(|_| InvalidData)?;
        let bytes = count
            .checked_mul(size_of::<(Player, T)>())
            .ok_or(InvalidData)?;
        reader.0.charge_allocation(bytes).map_err(|_| InvalidData)?;
        let mut departed = Vec::with_capacity(count);
        for _ in 0..count {
            departed.push(<(Player, T)>::read(reader)?);
        }
        Ok(Self { seats, departed })
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        let mut fields: serde_json::Map<_, _> = self
            .iter()
            .map(|(player, value)| (player.seat().to_string(), player_value(player, value)))
            .collect();
        fields.insert(
            "departed".to_owned(),
            serde_json::Value::Array(
                self.departed
                    .iter()
                    .map(|(player, value)| player_value(*player, value))
                    .collect(),
            ),
        );
        serde_json::Value::Object(fields)
    }

    #[cfg(feature = "dev")]
    fn dev_field(&self, field: &[String]) -> crate::Result<crate::dev::FieldValue> {
        let Some((seat, rest)) = field.split_first() else {
            return Ok(self.dev_read());
        };
        let (player, value, rest) = if seat == "departed" {
            let Some((index, path)) = rest.split_first() else {
                return Ok(serde_json::Value::Array(
                    self.departed
                        .iter()
                        .map(|(player, value)| player_value(*player, value))
                        .collect(),
                ));
            };
            let (player, value) = index
                .parse::<usize>()
                .ok()
                .and_then(|index| self.departed.get(index))
                .ok_or_else(|| crate::dev::field_missing(field))?;
            (*player, value, path)
        } else {
            let player = self
                .dev_player(seat)
                .ok_or_else(|| crate::dev::field_missing(field))?;
            (player, &self[player], rest)
        };
        match rest.split_first() {
            None => Ok(player_value(player, value)),
            Some((name, path)) if name == "value" => value.dev_field(path),
            Some((name, path)) if name == "player" => player.dev_field(path),
            _ => Err(crate::dev::field_missing(field)),
        }
    }

    #[cfg(feature = "dev")]
    fn dev_edit(&mut self, field: &[String], value: &crate::dev::FieldValue) -> crate::Result {
        if let [seat, name, path @ ..] = field
            && name == "value"
            && let Some(player) = self.dev_player(seat)
        {
            return self[player].dev_edit(path, value);
        }
        Err(crate::dev::field_missing(field))
    }

    #[cfg(feature = "dev")]
    fn dev_shape() -> crate::dev::FieldValue {
        let row = || crate::dev::fields_value([("value", T::dev_shape())]);
        crate::dev::fields_value([("<seat>", row()), ("departed", serde_json::json!([row()]))])
    }

    fn update_players(&mut self, players: Players<'_>, new_tick: bool) {
        if new_tick {
            self.departed.clear();
        }
        let seated = players.0.seated().max(FIRST_SEATS);
        while self.seats.len() < seated {
            self.seats.push((None, T::default()));
        }
        for (seat, (holder, value)) in self.seats.iter_mut().enumerate() {
            let current = players.0.occupant(seat).map(|entry| entry.player);
            if current == *holder {
                continue;
            }
            if let Some(leaver) = *holder {
                self.departed.push((leaver, std::mem::take(value)));
            }
            *holder = current;
        }
        self.seats.truncate(seated);
    }
}

#[cfg(feature = "dev")]
fn player_value<T: Data>(player: Player, value: &T) -> crate::dev::FieldValue {
    crate::dev::fields_value([("player", player.dev_read()), ("value", value.dev_read())])
}

impl<T: Data> PerPlayer<T> {
    #[cfg(feature = "dev")]
    fn dev_player(&self, seat: &str) -> Option<Player> {
        self.seats.get(seat.parse::<usize>().ok()?)?.0
    }

    /// The current player's value.
    ///
    /// ```
    /// fn points(tally: &thrum::PerPlayer<u32>, p: thrum::Player) -> u32 {
    ///     tally.get(p).copied().unwrap_or_default()
    /// }
    /// ```
    pub fn get(&self, player: Player) -> Option<&T> {
        let (holder, value) = self.seats.get(player.seat())?;
        (*holder == Some(player)).then_some(value)
    }

    /// The current player's value, for a rule to change.
    ///
    /// ```
    /// fn award(tally: &mut thrum::PerPlayer<u32>, p: thrum::Player) {
    ///     if let Some(points) = tally.get_mut(p) { *points += 1; }
    /// }
    /// ```
    pub fn get_mut(&mut self, player: Player) -> Option<&mut T> {
        let (holder, value) = self.seats.get_mut(player.seat())?;
        (*holder == Some(player)).then_some(value)
    }

    /// The value this player held before leaving in the current tick.
    ///
    /// ```
    /// fn previous(tally: &thrum::PerPlayer<u32>, p: thrum::Player) -> Option<u32> {
    ///     tally.departed(p).copied()
    /// }
    /// ```
    pub fn departed(&self, player: Player) -> Option<&T> {
        self.departed
            .iter()
            .find_map(|(leaver, value)| (*leaver == player).then_some(value))
    }

    /// The values of current players in seat order.
    ///
    /// ```
    /// let tally = thrum::PerPlayer::<u32>::default();
    /// assert_eq!(tally.iter().count(), 0);
    /// ```
    pub fn iter(&self) -> impl Iterator<Item = (Player, &T)> {
        self.seats
            .iter()
            .filter_map(|(player, value)| Some(((*player)?, value)))
    }

    /// Writable values of current players in seat order.
    ///
    /// ```
    /// fn reset(tally: &mut thrum::PerPlayer<u32>) {
    ///     for (_, points) in tally.iter_mut() { *points = 0; }
    /// }
    /// ```
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Player, &mut T)> {
        self.seats
            .iter_mut()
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

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) enum RosterChange {
    Join { seat: usize, bot: bool },
    Leave(#[serde(with = "RecordingPlayer")] Player),
    Away(#[serde(with = "RecordingPlayer")] Player),
    Back(#[serde(with = "RecordingPlayer")] Player),
}

impl RosterChange {
    pub(crate) const fn valid_seat(self) -> bool {
        match self {
            Self::Join { seat, .. } => seat < SEAT_COUNT,
            Self::Leave(player) | Self::Away(player) | Self::Back(player) => {
                player.seat() < SEAT_COUNT
            }
        }
    }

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
        mut waiting_joins: Option<&mut Vec<Player>>,
    ) -> Option<Entity> {
        match self {
            Self::Join { seat, bot } => {
                let replaced = roster.occupant(seat);
                let retired = replaced.and_then(|old| {
                    Self::Leave(old.player).apply(
                        roster,
                        events,
                        tick,
                        away,
                        waiting_joins.as_deref_mut(),
                    )
                });
                let player = roster.enter(seat, bot);
                if let Some(waiting) = waiting_joins {
                    waiting.push(player);
                } else {
                    events.extend(std::iter::once(PlayerJoined { player }));
                }
                retired
            }
            Self::Leave(player) => {
                let old = roster.leave(player)?;
                if let Some(waiting) = waiting_joins {
                    waiting.retain(|&waiting_player| waiting_player != player);
                }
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
    pub(crate) settings: Vec<crate::runtime::ValueRef>,
    #[cfg(feature = "dev")]
    pub(crate) edit: Option<crate::dev::WorldEdit>,
    #[cfg(feature = "dev")]
    pub(crate) recorded_edit: Option<crate::game::recording::DevEdit>,
    #[cfg(feature = "dev")]
    pub(crate) time_step: bool,
    /// Pause requests in the order admitted, each applied to the record as it stands.
    pub(crate) pause: Vec<crate::runtime::PauseRequest>,
    pub(crate) scene: Option<crate::runtime::ValueRef>,
    pub(crate) restore: Option<crate::game::save::Piece>,
    pub(crate) cancel_restore: bool,
    #[cfg(feature = "multiplayer")]
    pub(crate) lobby_continue: bool,
    #[cfg(feature = "multiplayer")]
    pub(crate) profile: crate::game::save::profile::Input,
    pub(crate) commands: Vec<crate::input::command::Message>,
    pub(crate) replies: Vec<crate::input::offer::Reply>,
    pub(crate) roster: Vec<RosterChange>,
    pub(crate) frames: Box<[crate::input::frame::OfferedFrame; SEAT_COUNT]>,
}

impl TickInputs {
    /// Whether it has something for the rules that run in a pause.
    pub(crate) fn admits_in_a_pause(&self) -> bool {
        !self.pause.is_empty()
            || self.scene.is_some()
            || !self.commands.is_empty()
            || !self.replies.is_empty()
            || !self.roster.is_empty()
            || self.admits_settings_or_edit()
    }

    pub(crate) fn admits_settings_or_edit(&self) -> bool {
        #[cfg(feature = "dev")]
        if self.edit.is_some() {
            return true;
        }
        !self.settings.is_empty()
    }
}

impl Clone for TickInputs {
    fn clone(&self) -> Self {
        Self {
            settings: self.settings.clone(),
            #[cfg(feature = "dev")]
            edit: self.edit.clone(),
            #[cfg(feature = "dev")]
            recorded_edit: self.recorded_edit.clone(),
            #[cfg(feature = "dev")]
            time_step: self.time_step,
            pause: self.pause.clone(),
            scene: self.scene.clone(),
            restore: self.restore.clone(),
            cancel_restore: self.cancel_restore,
            #[cfg(feature = "multiplayer")]
            lobby_continue: self.lobby_continue,
            #[cfg(feature = "multiplayer")]
            profile: self.profile.clone(),
            commands: self.commands.clone(),
            replies: self.replies.clone(),
            roster: self.roster.clone(),
            frames: self.frames.clone(),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.pause.clone_from(&source.pause);
        self.settings.clone_from(&source.settings);
        #[cfg(feature = "dev")]
        {
            self.edit.clone_from(&source.edit);
            self.recorded_edit.clone_from(&source.recorded_edit);
            self.time_step = source.time_step;
        }
        self.scene.clone_from(&source.scene);
        self.restore.clone_from(&source.restore);
        self.cancel_restore = source.cancel_restore;
        #[cfg(feature = "multiplayer")]
        {
            self.lobby_continue = source.lobby_continue;
            self.profile.clone_from(&source.profile);
        }
        self.commands.clone_from(&source.commands);
        self.replies.clone_from(&source.replies);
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

    fn describe(_: &str, list: &mut ParameterList) {
        #[cfg(not(feature = "multiplayer"))]
        let _ = list;
        #[cfg(feature = "multiplayer")]
        list.confirmed_only("Players");
    }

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
///
/// ```
/// use thrum::PlayersMut;
/// fn occupied(players: PlayersMut<'_>) -> usize { players.count() }
/// ```
pub struct PlayersMut<'t>(&'t mut RosterWrites);

impl PlayersMut<'_> {
    /// The current players by seat. The iterator owns its small snapshot.
    ///
    /// ```
    /// use thrum::{PlayersMut, Entity, Player, PlayerStatus, Text};
    /// fn read(players: PlayersMut<'_>) -> Vec<Player> { players.iter().collect() }
    /// ```
    pub fn iter(&self) -> impl Iterator<Item = Player> + use<> {
        Players(&self.0.roster).iter()
    }

    /// The number of occupied seats.
    ///
    /// ```
    /// use thrum::{PlayersMut, Entity, Player, PlayerStatus, Text};
    /// fn read(players: PlayersMut<'_>) -> usize { players.count() }
    /// ```
    pub fn count(&self) -> usize {
        Players(&self.0.roster).count()
    }

    /// The host's player identity.
    ///
    /// ```
    /// use thrum::{PlayersMut, Entity, Player, PlayerStatus, Text};
    /// fn read(players: PlayersMut<'_>) -> Player { players.host() }
    /// ```
    pub fn host(&self) -> Player {
        Players(&self.0.roster).host()
    }

    /// The name used by a current player.
    ///
    /// ```
    /// use thrum::{PlayersMut, Entity, Player, PlayerStatus, Text};
    /// fn read(players: PlayersMut<'_>) -> Text<24> { players.name(Player::FIRST) }
    /// ```
    pub fn name(&self, player: Player) -> Text<24> {
        Players(&self.0.roster).name(player)
    }

    /// The current character assigned to this player.
    ///
    /// ```
    /// use thrum::{PlayersMut, Entity, Player, PlayerStatus, Text};
    /// fn read(players: PlayersMut<'_>) -> Option<Entity> { players.character(Player::FIRST) }
    /// ```
    pub fn character(&self, player: Player) -> Option<Entity> {
        Players(&self.0.roster).character(player)
    }

    /// The current status of this exact stay in the seat.
    ///
    /// ```
    /// use thrum::{PlayersMut, Entity, Player, PlayerStatus, Text};
    /// fn read(players: PlayersMut<'_>) -> PlayerStatus { players.status(Player::FIRST) }
    /// ```
    pub fn status(&self, player: Player) -> PlayerStatus {
        Players(&self.0.roster).status(player)
    }

    /// Add a bot in the highest free seat, or return `None` when full.
    ///
    /// ```
    /// fn fill(mut players: thrum::PlayersMut<'_>) {
    ///     while players.add_bot().is_some() {}
    /// }
    /// ```
    pub fn add_bot(&mut self) -> Option<Player> {
        let seat = self.0.roster.bot_seat(
            self.0.reserved_seats,
            self.0.seat_limit.unwrap_or(FIRST_SEATS),
        )?;
        let command = RosterChange::Join { seat, bot: true };
        command.preview(&mut self.0.roster);
        self.0.commands.push(PlayerEdit::Roster(command));
        self.0.roster.occupant(seat).map(|occupant| occupant.player)
    }

    /// Remove a bot and its character.
    ///
    /// ```
    /// fn retire(mut players: thrum::PlayersMut<'_>, player: thrum::Player) {
    ///     players.remove_bot(player);
    /// }
    /// ```
    pub fn remove_bot(&mut self, player: Player) {
        if self.status(player) == PlayerStatus::Bot {
            let command = RosterChange::Leave(player);
            command.preview(&mut self.0.roster);
            self.0.commands.push(PlayerEdit::Roster(command));
        }
    }

    /// Request a fresh character from the scene's spawn.
    ///
    /// ```
    /// fn restart(mut players: thrum::PlayersMut<'_>) { players.respawn(thrum::Player::FIRST); }
    /// ```
    pub fn respawn(&mut self, player: Player) {
        if let Some(entry) = self.0.roster.get_mut(player) {
            entry.spawn_pending = true;
            self.0.commands.push(PlayerEdit::Respawn(player));
        }
    }

    /// Give an unclaimed live entity to the player.
    ///
    /// ```
    /// fn board(mut players: thrum::PlayersMut<'_>, vehicle: thrum::Entity) -> bool {
    ///     players.possess(thrum::Player::FIRST, vehicle)
    /// }
    /// ```
    pub fn possess(&mut self, player: Player, entity: Entity) -> bool {
        if self
            .0
            .roster
            .iter()
            .any(|seat| seat.character == Some(entity))
            || self
                .0
                .live
                .as_ref()
                .is_none_or(|live| live.binary_search_by_key(&entity, |row| row.0).is_err())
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
///
/// ```
/// use thrum::{PlayersMut, __derive::Param};
/// let _: <PlayersMut<'static> as Param>::State = Default::default();
/// ```
pub struct RosterWrites {
    roster: Roster,
    reserved_seats: [bool; SEAT_COUNT],
    seat_limit: Option<usize>,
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
        state.reserved_seats = context.candidate.reserved_seats;
        state.seat_limit = context.candidate.seat_limit;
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
