//! Who sits at this machine, and which devices are whose.
//!
//! [`Seating`] is plain logic: pads and presses go in, and what came of them comes out. The game's
//! half, which gives a person a seat in the world and hands each their own reading, is in `hands`.
//! [`LocalSeats`](crate::LocalSeats) is what a frame function sees of it.
use smallvec::SmallVec;

use crate::{
    Key, Player,
    frame::{
        input::{axis_keys, button_key, stick_keys},
        pad::{PadId, PadReading, button_bit},
    },
    player::SEAT_COUNT,
};

pub(super) mod hands;
pub use hands::TestPad;

/// How long a card asks.
const ASKING: f32 = 5.0;

/// How many people may play at one machine, for [`Game::local_players`](crate::Game::local_players).
///
/// ```
/// use thrum::prelude::*;
/// let _game = Game::new("Duel").local_players(LocalPlayers::up_to(4)).scene(|_: &mut Scene| {});
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub struct LocalPlayers {
    pub(crate) most: usize,
    pub(crate) halves: bool,
}

impl LocalPlayers {
    /// One person plays at a machine, whatever devices it has. A game that says nothing, and has no
    /// matches, is for one.
    ///
    /// ```
    /// assert_eq!(thrum::LocalPlayers::one(), thrum::LocalPlayers::up_to(1));
    /// ```
    pub const fn one() -> Self {
        Self::up_to(1)
    }

    /// As many as this may play at one machine, from one to four. More than that are held to four,
    /// and `thrum check` says so.
    ///
    /// ```
    /// let _four = thrum::LocalPlayers::up_to(4);
    /// ```
    pub const fn up_to(most: usize) -> Self {
        Self {
            most,
            halves: false,
        }
    }

    /// Seat a second person on the right half of the keyboard. They join with Enter, and have the
    /// arrows, Enter and the letters right of T, G and B. Bind each action for both hands.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)]
    /// struct Walk {
    ///     #[bind(Keys::WASD, Keys::ARROWS)] go: Stick,
    ///     #[bind(Key::Space, Key::Enter)] jump: Button,
    /// }
    /// let _two = LocalPlayers::up_to(2).halves_of_the_keyboard();
    /// ```
    pub const fn halves_of_the_keyboard(mut self) -> Self {
        self.halves = true;
        self
    }
}

/// How people at one machine share a scene's picture, for [`Scene::split`](crate::Scene::split).
///
/// ```
/// use thrum::prelude::*;
/// fn arena(scene: &mut Scene) { scene.split(Split::shared()); }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub struct Split(());

impl Split {
    /// One picture for everyone, from one camera. Frame functions run once, for the first player.
    /// Give the scene a camera that keeps everybody in view, or one that stands still.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn arena(scene: &mut Scene) {
    ///     scene.camera(Camera2d::fit(24.0, 14.0).keeping_us_in_view(40.0));
    ///     scene.split(Split::shared());
    /// }
    /// ```
    pub const fn shared() -> Self {
        Self(())
    }
}

/// Whether a key is on the right half of the keyboard: right of T, G and B, with the arrows and Enter.
pub(crate) const fn on_the_right(key: Key) -> bool {
    matches!(
        key,
        Key::Left
            | Key::Right
            | Key::Up
            | Key::Down
            | Key::Enter
            | Key::Y
            | Key::U
            | Key::I
            | Key::O
            | Key::P
            | Key::H
            | Key::J
            | Key::K
            | Key::L
            | Key::N
            | Key::M
    )
}

/// The half of the keyboard a source is on, and whether that is the right. The mouse is the first
/// player's.
pub(crate) fn side(source: &str) -> Option<bool> {
    let keys = axis_keys(source).map(|keys| keys[0]);
    let keys = keys.or_else(|| stick_keys(source).map(|keys| keys[0]));
    let head = source.split("::").next().unwrap_or_default().trim();
    let key = keys.or_else(|| matches!(head, "Key" | "Mouse").then(|| button_key(source)))?;
    Key::named(key).map(on_the_right)
}

/// The part of the keyboard somebody has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keys {
    None,
    Whole,
    Left,
    Right,
}

/// The device somebody used last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum At {
    Nothing,
    Keys,
    Pad(PadId),
}

/// One person at this machine.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Person {
    pub(crate) player: Player,
    pub(crate) at: At,
    keys: Keys,
    /// The pad they hold. While they are at the keys a pad they only tried is free all the same.
    pad: Option<PadId>,
    /// How long they have been without the pad they played with.
    pub(crate) without: Option<f32>,
}

/// One pad that is plugged in.
#[derive(Clone, Copy, Debug)]
struct Held {
    id: PadId,
    /// As the shell read it.
    raw: PadReading,
    /// With dead zones, to tell a press by.
    now: PadReading,
    /// The person whose own pad it is: they pressed it first, joined with it or said so.
    owner: Option<Player>,
    /// Buttons that already did something here, until they are let go.
    spent: u16,
    /// Buttons to press once more: a card held them back.
    tap: u16,
}

/// Somebody who may be one more person.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ask {
    pub(crate) pad: PadId,
    pub(crate) left: f32,
}

/// What a reading or a key brought about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Told {
    /// This pad may be one more person's.
    Ask(PadId),
    /// One more person plays, with this pad.
    Join(PadId),
    /// Somebody plays with this pad from here on.
    Move(Player, PadId),
    /// Somebody's pad has gone.
    Lost(Player),
    /// Somebody who had lost their pad plays again.
    Back(Player),
}

/// What the scene allows while a reading is taken.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each says one thing of the scene that the others do not"
)]
pub(crate) struct Room {
    /// The machine has one seat, whatever the game allows.
    pub(crate) alone: bool,
    /// The scene has nobody to play, only menus, and any pad works them.
    pub(crate) menus: bool,
    /// A seat is free.
    pub(crate) seat: bool,
    /// The game's own screen asks, so no card reads an answer.
    pub(crate) own: bool,
    /// A menu has the keys.
    pub(crate) modal: bool,
}

/// Where a key goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyTo {
    /// To this person, by their place in the list.
    Person(usize),
    /// Nowhere: it answered a card or brought somebody back.
    Spent,
}

type Tolds = SmallVec<[Told; 2]>;

/// Who sits here. The first has the window: its menus, its sound and its camera are theirs.
#[derive(Clone, Debug)]
pub(crate) struct Seating {
    most: usize,
    halves: bool,
    people: SmallVec<[Person; SEAT_COUNT]>,
    pads: SmallVec<[Held; SEAT_COUNT]>,
    ask: Option<Ask>,
    /// How long the card still says that no seat is free.
    full: f32,
    /// The person at the keyboard has said that its right half is theirs too.
    one_at_the_keys: bool,
    /// Keys that already did something here, until they are let go.
    spent: SmallVec<[Key; 2]>,
}

impl Default for Seating {
    fn default() -> Self {
        Self::new(LocalPlayers::one())
    }
}

impl Seating {
    pub(crate) fn new(players: LocalPlayers) -> Self {
        Self {
            most: players.most.clamp(1, SEAT_COUNT),
            halves: players.halves,
            people: SmallVec::from_slice(&[Person {
                player: Player::FIRST,
                at: At::Nothing,
                keys: Keys::Whole,
                pad: None,
                without: None,
            }]),
            pads: SmallVec::new(),
            ask: None,
            full: 0.0,
            one_at_the_keys: false,
            spent: SmallVec::new(),
        }
    }

    pub(crate) const fn most(&self) -> usize {
        self.most
    }

    /// Whether a second person may sit at the right half of the keyboard, so that each action has a
    /// key on both.
    pub(crate) const fn halves(&self) -> bool {
        self.halves
    }

    pub(crate) fn people(&self) -> &[Person] {
        &self.people
    }

    pub(crate) const fn asking(&self) -> Option<Ask> {
        self.ask
    }

    pub(crate) const fn says_full(&self) -> bool {
        self.full > 0.0
    }

    /// Whether a pad is plugged in that nobody plays with.
    pub(crate) fn has_a_free_pad(&self) -> bool {
        self.pads.iter().any(|pad| self.is_free(pad))
    }

    /// What the card tells somebody whose pad has gone.
    pub(crate) fn how_to_come_back(&self, player: Player) -> &'static str {
        let has_keys = self
            .place(player)
            .is_some_and(|place| self.people[place].keys != Keys::None);
        if has_keys {
            "Press a button on a pad, or any key, to play on."
        } else if self.halves && !self.people.iter().any(|one| one.keys == Keys::Right) {
            "Press a button on a pad, or Enter, to play on."
        } else {
            "Press a button on a pad to play on."
        }
    }

    fn is_free(&self, pad: &Held) -> bool {
        pad.owner.is_none()
            && !self
                .people
                .iter()
                .any(|person| person.at == At::Pad(pad.id))
    }

    fn place(&self, player: Player) -> Option<usize> {
        self.people.iter().position(|one| one.player == player)
    }

    /// Whoever is at the keyboard: with two on it, the second, who has the smaller half.
    fn at_the_keys(&self) -> Option<usize> {
        self.people.iter().rposition(|one| one.at == At::Keys)
    }

    /// Give this person the pad to play with. Their own pad stays theirs.
    fn take_up(&mut self, person: usize, pad: usize, own: bool, told: &mut Tolds) {
        let id = self.pads[pad].id;
        for (other, one) in self.people.iter_mut().enumerate() {
            if other != person && one.pad == Some(id) {
                one.pad = None;
            }
        }
        let one = &mut self.people[person];
        if one.without.take().is_some() {
            told.push(Told::Back(one.player));
        } else if one.at != At::Pad(id) {
            told.push(Told::Move(one.player, id));
        }
        one.pad = Some(id);
        one.at = At::Pad(id);
        // Somebody who shared the keyboard leaves it whole to the other, and has this pad alone.
        let shared = one.keys == Keys::Right;
        if own || shared {
            self.pads[pad].owner = Some(one.player);
        }
        if shared {
            one.keys = Keys::None;
            self.one_keyboard(Keys::Left);
        }
    }

    /// Give the whole keyboard to whoever has this half of it.
    fn one_keyboard(&mut self, half: Keys) {
        for one in &mut self.people {
            if one.keys == half {
                one.keys = Keys::Whole;
            }
        }
    }

    fn ask(&mut self, pad: PadId, room: Room, told: &mut Tolds) {
        if self.ask.is_some() {
            return;
        }
        if room.seat && self.people.len() < self.most {
            self.ask = Some(Ask { pad, left: ASKING });
            self.full = 0.0;
            told.push(Told::Ask(pad));
        } else {
            self.full = ASKING;
        }
    }

    /// Take every plugged-in pad's reading.
    pub(crate) fn read(&mut self, pads: &[(PadId, PadReading)], room: Room) -> Tolds {
        let mut told = Tolds::new();
        self.unplug(pads, room, &mut told);
        for &(id, raw) in pads {
            let now = raw.conditioned();
            let index = self.pads.iter().position(|pad| pad.id == id);
            let index = index.unwrap_or_else(|| {
                self.pads.push(Held {
                    id,
                    raw,
                    now: PadReading::default(),
                    owner: None,
                    spent: 0,
                    tap: 0,
                });
                self.pads.len() - 1
            });
            let pad = &mut self.pads[index];
            let fresh = now.buttons & !pad.now.buttons;
            let pushed = now.pushed() && !pad.now.pushed();
            pad.spent &= now.buttons;
            (pad.raw, pad.now) = (raw, now);
            if fresh != 0 || pushed {
                self.pressed(index, fresh, room, &mut told);
            }
        }
        told
    }

    fn unplug(&mut self, pads: &[(PadId, PadReading)], room: Room, told: &mut Tolds) {
        let gone = |id: PadId| !pads.iter().any(|(here, _)| *here == id);
        self.pads.retain(|pad| !gone(pad.id));
        if self
            .ask
            .is_some_and(|ask| ask.pad != PadId::KEYS && gone(ask.pad))
        {
            self.ask = None;
        }
        for one in &mut self.people {
            if one.pad.is_none_or(|id| !gone(id)) {
                continue;
            }
            // Somebody with another pad of their own has only to press it.
            let other = self.pads.iter().find(|pad| pad.owner == Some(one.player));
            one.pad = other.map(|pad| pad.id);
            if matches!(one.at, At::Pad(id) if gone(id)) {
                one.at = one.pad.map_or(At::Nothing, At::Pad);
                if one.pad.is_none() && self.most > 1 && !room.alone {
                    one.without = Some(0.0);
                    told.push(Told::Lost(one.player));
                }
            }
        }
    }

    /// Somebody pressed or pushed something on a pad.
    fn pressed(&mut self, index: usize, fresh: u16, room: Room, told: &mut Tolds) {
        let Held { id, owner, .. } = self.pads[index];
        let held = self.pads[index].now.buttons;
        if let Some(person) = owner.and_then(|player| self.place(player)) {
            return self.take_up(person, index, true, told);
        }
        if self.people.iter().any(|one| one.at == At::Pad(id)) {
            return;
        }
        if self.ask.is_some_and(|ask| ask.pad == id) {
            let answers = |pad| !room.own && fresh & button_bit(pad) != 0;
            if answers(crate::Pad::SOUTH) {
                self.ask = None;
                told.push(Told::Join(id));
            } else if answers(crate::Pad::EAST) {
                self.ask = None;
                let person = self.at_the_keys().unwrap_or(0);
                self.take_up(person, index, true, told);
                self.pads[index].tap = button_bit(crate::Pad::START);
            }
            self.pads[index].spent |= held;
            return;
        }
        if self.most == 1 || room.alone {
            return self.take_up(0, index, false, told);
        }
        if self.people.len() == 1 && self.people[0].at == At::Nothing {
            let spent = self.people[0].without.is_some();
            self.take_up(0, index, true, told);
            if spent {
                self.pads[index].spent |= held;
            }
            return;
        }
        if let Some(person) = self.people.iter().position(|one| one.without.is_some()) {
            // The press that picks a pad up does nothing else.
            self.take_up(person, index, true, told);
            self.pads[index].spent |= held;
            return;
        }
        if fresh & button_bit(crate::Pad::START) != 0 {
            self.pads[index].spent |= held;
            self.ask(id, room, told);
        } else if room.menus {
            // Any pad works a menu, and stays free.
        } else if let Some(person) = self.at_the_keys() {
            self.take_up(person, index, false, told);
        } else if fresh != 0 {
            // Nobody has put the keyboard down for it, so it is likely somebody else's.
            self.pads[index].spent |= held;
            self.ask(id, room, told);
        }
    }

    /// Take a key or a mouse button, and say whose it is.
    pub(crate) fn key(&mut self, key: Key, down: bool, room: Room) -> (KeyTo, Tolds) {
        let mut told = Tolds::new();
        if !down && let Some(index) = self.spent.iter().position(|spent| *spent == key) {
            self.spent.swap_remove(index);
            return (KeyTo::Spent, told);
        }
        let halved = self.people.iter().any(|one| one.keys == Keys::Right);
        let right = self.halves && on_the_right(key);
        let missed = self.people.iter().any(|one| one.without.is_some());
        let free = !halved && (!room.modal || missed);
        if down && self.halves && free && self.half(key, room, &mut told) {
            self.spent.push(key);
            return (KeyTo::Spent, told);
        }
        let side = if halved && right {
            Keys::Right
        } else if halved {
            Keys::Left
        } else {
            Keys::Whole
        };
        let owner = self.people.iter().position(|one| one.keys == side);
        let person = owner.unwrap_or(0);
        if !down {
            return (KeyTo::Person(person), told);
        }
        let one = &mut self.people[person];
        one.at = At::Keys;
        if one.without.take().is_some() {
            told.push(Told::Back(one.player));
            self.spent.push(key);
            return (KeyTo::Spent, told);
        }
        (KeyTo::Person(person), told)
    }

    /// Take a press as somebody who sits down at the right half of the keyboard. Whether it was one.
    fn half(&mut self, key: Key, room: Room, told: &mut Tolds) -> bool {
        let asks = self.ask.is_some_and(|ask| ask.pad == PadId::KEYS);
        match key {
            Key::Enter if asks => {
                if !room.own {
                    self.ask = None;
                    told.push(Told::Join(PadId::KEYS));
                }
                true
            }
            Key::Escape if asks && !room.own => {
                self.ask = None;
                self.one_at_the_keys = true;
                true
            }
            Key::Enter => {
                // Somebody whose pad has gone may sit down here instead.
                let without = self.people.iter().skip(1).position(|p| p.without.is_some());
                if let Some(person) = without {
                    self.sit_at_the_right(person + 1);
                    told.push(Told::Back(self.people[person + 1].player));
                    return true;
                }
                if self.one_at_the_keys || self.people.len() >= self.most || !room.seat {
                    return false;
                }
                self.ask(PadId::KEYS, room, told);
                true
            }
            _ => false,
        }
    }

    fn sit_at_the_right(&mut self, person: usize) {
        for one in &mut self.people {
            if one.keys == Keys::Whole {
                one.keys = Keys::Left;
            }
        }
        let one = &mut self.people[person];
        (one.keys, one.at, one.without) = (Keys::Right, At::Keys, None);
    }

    /// Seat one more person with the pad that asked, or at the right half of the keyboard.
    pub(crate) fn seat(&mut self, player: Player, pad: PadId) {
        if self.ask.is_some_and(|ask| ask.pad == pad) {
            self.ask = None;
        }
        self.people.push(Person {
            player,
            at: At::Nothing,
            keys: Keys::None,
            pad: None,
            without: None,
        });
        let person = self.people.len() - 1;
        if pad == PadId::KEYS {
            self.sit_at_the_right(person);
        } else if let Some(index) = self.pads.iter().position(|held| held.id == pad) {
            self.take_up(person, index, true, &mut Tolds::new());
            self.pads[index].spent |= self.pads[index].now.buttons;
        }
    }

    /// Whether this pad, or the right half of the keyboard, asks or could be given to somebody new.
    pub(crate) fn could_seat(&self, pad: PadId) -> bool {
        self.people.len() < self.most
            && if pad == PadId::KEYS {
                self.halves && !self.people.iter().any(|one| one.keys == Keys::Right)
            } else {
                let held = self.pads.iter().find(|held| held.id == pad);
                held.is_some_and(|held| self.is_free(held))
            }
    }

    /// Let somebody go home. Returns their place in the list, or nothing if they are not here or are
    /// the last.
    pub(crate) fn leave(&mut self, player: Player) -> Option<usize> {
        let place = self.place(player).filter(|_| self.people.len() > 1)?;
        let gone = self.people.remove(place);
        for pad in &mut self.pads {
            if pad.owner == Some(player) {
                pad.owner = None;
                pad.spent |= pad.now.buttons;
            }
        }
        match gone.keys {
            Keys::None => {}
            Keys::Left => self.one_keyboard(Keys::Right),
            Keys::Right => self.one_keyboard(Keys::Left),
            Keys::Whole => self.people[0].keys = Keys::Whole,
        }
        Some(place)
    }

    /// Everybody but the first has gone, as when the machine enters a match with one seat in it.
    pub(crate) fn only_the_first(&mut self, player: Player) {
        for one in self.people.iter().skip(1) {
            for pad in &mut self.pads {
                if pad.owner == Some(one.player) {
                    pad.owner = None;
                }
            }
        }
        self.people.truncate(1);
        self.first_plays(player);
        self.people[0].keys = Keys::Whole;
        self.ask = None;
    }

    /// The first person here plays this player from now on, with the devices they have.
    pub(crate) fn first_plays(&mut self, player: Player) {
        let before = std::mem::replace(&mut self.people[0].player, player);
        for pad in &mut self.pads {
            if pad.owner == Some(before) {
                pad.owner = Some(player);
            }
        }
    }

    /// Take over the people and pads of another build of the game, and as many as it allows.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(crate) fn carry_on(&mut self, from: &Self) {
        (self.people, self.pads) = (from.people.clone(), from.pads.clone());
    }

    /// The scene is another. Who has the right half of the keyboard may be asked again.
    pub(crate) fn enter_scene(&mut self) {
        self.one_at_the_keys = false;
    }

    /// Let screen time pass.
    pub(crate) fn pass(&mut self, dt: f32) {
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        self.full = (self.full - dt).max(0.0);
        self.ask = self.ask.take().and_then(|mut ask| {
            ask.left -= dt;
            (ask.left > 0.0).then_some(ask)
        });
        for one in &mut self.people {
            if let Some(without) = &mut one.without {
                *without += dt;
            }
        }
    }

    /// Every pad that is plugged in, as it was last read.
    #[cfg(feature = "dev")]
    pub(crate) fn plugged_in(&self) -> Vec<(PadId, PadReading)> {
        self.pads.iter().map(|pad| (pad.id, pad.raw)).collect()
    }

    /// The pad this person plays with, which is the one that shakes.
    pub(crate) fn pad_of(&self, person: usize) -> Option<PadId> {
        let one = self.people.get(person)?;
        // With one person at a machine, any pad is theirs.
        let any = || self.pads.first().filter(|_| self.most == 1).map(|p| p.id);
        one.pad.or_else(any)
    }

    /// What this person's pad says now, in the order their screen should hear it.
    pub(crate) fn readings(&mut self, person: usize, room: Room) -> SmallVec<[PadReading; 2]> {
        let pad = self.pad_of(person);
        let mut reading = PadReading::default();
        let mut tap = 0;
        for held in &mut self.pads {
            let theirs = pad == Some(held.id);
            let asks = self.ask.is_some_and(|ask| ask.pad == held.id);
            let free =
                held.owner.is_none() && !self.people.iter().any(|one| one.at == At::Pad(held.id));
            let works_menus = person == 0 && room.menus && self.most > 1;
            if !asks && (theirs || works_menus && free) {
                reading.lay_over(held.raw.without(held.spent));
                tap |= std::mem::take(&mut held.tap);
            }
        }
        let mut readings = SmallVec::new();
        if tap != 0 {
            let mut tapped = reading;
            tapped.buttons |= tap;
            readings.push(tapped);
        }
        readings.push(reading);
        readings
    }
}
