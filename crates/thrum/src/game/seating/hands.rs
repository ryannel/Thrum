//! The game's half of who sits here: each person's seat in the world, and their devices on the screen.
use smallvec::SmallVec;

use super::{KeyTo, Room, Told, Tolds};
use crate::{
    Key, Pad, Player, PlayerStatus, RumblePulse, TestGame,
    frame::{
        input::Friend,
        pad::{PadId, PadIntent, PadReading, take_rumble},
        seats::Wish,
    },
    player::{Roster, RosterChange, SEAT_COUNT},
};

/// Works the interface with a pad's menu control.
pub(in crate::game) type Work<'w> = &'w mut dyn FnMut(&mut TestGame, PadIntent, bool);

/// Work an interface that nobody has laid out.
pub(in crate::game) fn bare(game: &mut TestGame, intent: PadIntent, down: bool) {
    if down {
        game.screen.interface.get_mut().key(intent.key());
    }
}

impl TestGame {
    /// Whether this machine is in a match, where it has one seat.
    #[cfg_attr(
        not(feature = "multiplayer"),
        expect(clippy::unused_self, reason = "only a match has other machines")
    )]
    fn in_a_match(&self) -> bool {
        #[cfg(feature = "multiplayer")]
        return self.match_screen.is_some();
        #[cfg(not(feature = "multiplayer"))]
        false
    }

    /// Whether more than one person may play at this machine now.
    #[cfg(feature = "dev")]
    pub(in crate::game) fn seats_several(&self) -> bool {
        self.screen.seats.seating.most() > 1 && !self.in_a_match()
    }

    /// The player whose window this is, while the machine is in no match.
    pub(in crate::game) fn first_here(&self) -> Player {
        self.screen.seats.seating.people()[0].player
    }

    fn room(&self) -> Room {
        let alone = self.in_a_match();
        let seat = || self.free_seat().is_some() || self.nobodys(&self.input_roster()).is_some();
        Room {
            alone,
            menus: !self.views[self.authority.state.scene].players,
            seat: !alone && seat(),
            own: self.screen.seats.own.get(),
            modal: self.screen.interface.borrow().modal(),
        }
    }

    /// The seat one more person would take: a free one, or else a bot's.
    fn free_seat(&self) -> Option<usize> {
        let limit = self.candidate.seat_limit.unwrap_or(SEAT_COUNT);
        self.input_roster()
            .person_seat()
            .filter(|seat| *seat < limit)
    }

    /// A person in the world whom nobody here plays, as after a rewind to before they went home.
    fn nobodys(&self, roster: &Roster) -> Option<Player> {
        let people = self.screen.seats.seating.people();
        roster
            .iter()
            .filter(|one| one.status != PlayerStatus::Bot)
            .map(|one| one.player)
            .find(|player| !people.iter().any(|one| one.player == *player))
    }

    /// Give one more person somebody to play, with this pad or the right half of the keyboard:
    /// whoever stands in the world with nobody to play them, or else somebody new.
    fn sit_down(&mut self, pad: PadId) {
        if self.in_a_match() || !self.screen.seats.seating.could_seat(pad) {
            return;
        }
        let mut roster = self.input_roster();
        let player = if let Some(player) = self.nobodys(&roster) {
            player
        } else {
            let Some(seat) = self.free_seat() else {
                return;
            };
            let join = RosterChange::Join { seat, bot: false };
            self.inputs.roster.push(join);
            roster.enter(seat, false)
        };
        let input = self.screen.input.for_a_friend();
        self.screen.input.friends.push(Friend { player, input });
        self.screen.seats.seating.seat(player, pad);
    }

    /// Take somebody's devices back. The window passes to the next when it was theirs.
    fn stand_up(&mut self, player: Player) -> bool {
        let Some(place) = self.screen.seats.seating.leave(player) else {
            return false;
        };
        if let Some(friend) = place.checked_sub(1) {
            self.screen.input.friends.remove(friend);
        } else {
            let next = self.screen.input.pass_on();
            self.screen.player = Some(next);
        }
        true
    }

    /// Do what this picture's frame functions asked of the seats.
    pub(in crate::game) fn grant_seat_wishes(&mut self) {
        for wish in std::mem::take(self.screen.seats.wishes.get_mut()) {
            match wish {
                Wish::Join(pad) => self.sit_down(pad),
                Wish::Leave(player) => {
                    if !self.in_a_match() && self.stand_up(player) {
                        self.inputs.roster.push(RosterChange::Leave(player));
                    }
                }
            }
        }
    }

    /// Hold the seats against the world's players, which a rule, a rewind, a saved edit or a match
    /// can change. Whoever is the last here stays, and plays somebody who is in the world.
    pub(in crate::game) fn settle_seats(&mut self) {
        if self.in_a_match() {
            if !self.screen.input.friends.is_empty() {
                self.screen.input.friends.clear();
                let seating = &mut self.screen.seats.seating;
                seating.only_the_first(Player::FIRST);
            }
            return;
        }
        let roster = self.input_roster();
        let people = self.screen.seats.seating.people();
        let gone: SmallVec<[_; SEAT_COUNT]> = people
            .iter()
            .map(|one| one.player)
            .filter(|player| roster.get(*player).is_none())
            .collect();
        for player in gone {
            if !self.stand_up(player)
                && let Some(player) = self.nobodys(&roster)
            {
                self.screen.seats.seating.first_plays(player);
                self.screen.player = Some(player);
            }
        }
    }

    /// Take the reading of every pad that is plugged in, and give each person theirs.
    pub(in crate::game) fn hand_pads(
        &mut self,
        pads: &[(PadId, PadReading)],
        work: Work<'_>,
    ) -> Tolds {
        self.settle_seats();
        let room = self.room();
        let tolds = self.screen.seats.seating.read(pads, room);
        for told in &tolds {
            if let Told::Join(pad) = told {
                self.sit_down(*pad);
            }
        }
        for place in 0..self.screen.seats.seating.people().len() {
            for reading in self.screen.seats.seating.readings(place, room) {
                self.observe_pad(place, reading);
                for (intent, down) in self.screen.input.at(place).pad(reading) {
                    work(self, intent, down);
                }
            }
        }
        tolds
    }

    /// Take the pulses that everybody here was sent, each with the pad that is to shake.
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(in crate::game) fn take_rumbles(&mut self) -> Vec<(PadId, RumblePulse)> {
        let mut sent = Vec::new();
        for place in 0..self.screen.seats.seating.people().len() {
            let pulses = take_rumble(&self.screen.input.at(place).remap);
            if let Some(pad) = self.screen.seats.seating.pad_of(place) {
                sent.extend(pulses.into_iter().map(|pulse| (pad, pulse)));
            }
        }
        sent
    }

    /// Say whose the events are that a recording kept, which come as somebody's own.
    #[cfg(all(feature = "dev", feature = "ui"))]
    pub(in crate::game) fn replay_hands_of(&mut self, place: usize) {
        while self.screen.input.friends.len() < place {
            let seat = self.screen.input.friends.len() + 1;
            let occupant = self
                .authority
                .state
                .roster
                .occupant(seat.min(SEAT_COUNT - 1));
            let player = occupant.map_or(Player::FIRST, |occupant| occupant.player);
            let input = self.screen.input.for_a_friend();
            self.screen.input.friends.push(Friend { player, input });
        }
        self.screen.seats.replayed = Some(place);
    }

    /// Give a key or a mouse button to whoever has it. The answer is their place and whether it went
    /// down, or nothing when the key did something at the seats and is not to do anything else.
    pub(in crate::game) fn hand_key(&mut self, key: Key, pressed: bool) -> Option<(usize, bool)> {
        if let Some(place) = self.screen.seats.replayed {
            return Some((place, self.screen.input.at(place).key(key, pressed)));
        }
        let room = self.room();
        let (to, told) = self.screen.seats.seating.key(key, pressed, room);
        for told in told {
            if let Told::Join(pad) = told {
                self.sit_down(pad);
            }
        }
        match to {
            KeyTo::Spent => None,
            KeyTo::Person(place) => Some((place, self.screen.input.at(place).key(key, pressed))),
        }
    }

    /// Take over who sits where from the build this one replaces, where the world was kept.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(in crate::game) fn carry_seats(&mut self, from: &mut Self) {
        self.pretended = std::mem::take(&mut from.pretended);
        if self.in_a_match() || from.in_a_match() {
            return;
        }
        let friends = std::mem::take(&mut from.screen.input.friends);
        self.screen.input.friends = friends
            .into_iter()
            .map(|friend| {
                let mut input = self.screen.input.for_a_friend();
                input.aims.carry_on(&friend.input.aims);
                input.zooms.carry_on(&friend.input.zooms);
                Friend {
                    player: friend.player,
                    input,
                }
            })
            .collect();
        self.screen.player = from.screen.player;
        self.screen
            .seats
            .seating
            .carry_on(&from.screen.seats.seating);
        self.settle_seats();
    }

    /// Set one of the pads that a test or a tool plugs in. It is not read until the next
    /// [`Self::hand_pads`].
    pub(in crate::game) fn pretend_pad(&mut self, id: PadId, reading: PadReading) {
        let known = self.pretended.iter_mut().find(|(known, _)| *known == id);
        match known {
            Some((_, known)) => *known = reading,
            None => self.pretended.push((id, reading)),
        }
    }

    /// Set such a pad and hand it on at once, beside the machine's own as they were last read.
    #[cfg(feature = "dev")]
    pub(in crate::game) fn press_pad(
        &mut self,
        id: PadId,
        reading: PadReading,
        work: Work<'_>,
    ) -> Tolds {
        self.pretend_pad(id, reading);
        let mut pads = self.screen.seats.seating.plugged_in();
        match pads.iter_mut().find(|(known, _)| *known == id) {
            Some((_, known)) => *known = reading,
            None => pads.push((id, reading)),
        }
        self.hand_pads(&pads, work)
    }

    fn hand_test_pads(&mut self) {
        let pads = std::mem::take(&mut self.pretended);
        self.hand_pads(&pads, &mut bare);
        self.pretended = pads;
    }

    /// Plug one more pad into this machine. Nobody plays with it until something on it is pressed.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn two_play(game: fn() -> Game) -> Result {
    ///     let mut game = game().test()?;
    ///     let pad = game.plug_in_pad();
    ///     for button in [Pad::START, Pad::SOUTH] {
    ///         game.pad(pad).press(button);
    ///         game.step()?;
    ///     }
    ///     assert_eq!(game.players().count(), 2);
    ///     Ok(())
    /// }
    /// ```
    pub fn plug_in_pad(&mut self) -> PadId {
        self.pads_made += 1;
        let id = PadId::new(PadId::PRETENDED + 64 + self.pads_made);
        self.pretend_pad(
            id,
            PadReading {
                connected: true,
                ..PadReading::default()
            },
        );
        self.hand_test_pads();
        id
    }

    /// Pull a pad out, or let its battery die.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// let pad = game.plug_in_pad();
    /// game.unplug(pad);
    /// ```
    pub fn unplug(&mut self, pad: PadId) {
        self.pretended.retain(|(id, _)| *id != pad);
        self.hand_test_pads();
    }

    /// Work a pad that [`plug_in_pad`](Self::plug_in_pad) plugged in.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
    /// let pad = game.plug_in_pad();
    /// game.pad(pad).press(Pad::SOUTH);
    /// ```
    pub fn pad(&mut self, pad: PadId) -> TestPad<'_> {
        TestPad {
            game: self,
            id: pad,
        }
    }
}

/// One pad of a windowless game. A pad that was pulled out does nothing.
///
/// ```
/// use thrum::prelude::*;
/// let mut game = Game::new("Room").scene(|_: &mut Scene| {}).test().unwrap();
/// let pad = game.plug_in_pad();
/// let _pad: thrum::TestPad = game.pad(pad);
/// ```
pub struct TestPad<'t> {
    game: &'t mut TestGame,
    id: PadId,
}

impl TestPad<'_> {
    fn change(&mut self, change: impl FnOnce(&mut PadReading)) {
        let pads = &mut self.game.pretended;
        if let Some((_, reading)) = pads.iter_mut().find(|(id, _)| *id == self.id) {
            change(reading);
            self.game.hand_test_pads();
        }
    }

    /// Press a button and let it go.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn join(game: &mut thrum::TestGame, pad: PadId) { game.pad(pad).press(Pad::START); }
    /// ```
    pub fn press(&mut self, button: Pad) {
        self.hold(button, true);
        self.hold(button, false);
    }

    /// Hold a button or let it go. A trigger held is pressed all the way.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn run(game: &mut thrum::TestGame, pad: PadId) { game.pad(pad).hold(Pad::WEST, true); }
    /// ```
    pub fn hold(&mut self, button: Pad, held: bool) {
        self.change(|reading| {
            if let Some(axis) = button.axis().filter(|axis| *axis >= 4) {
                reading.axes[axis] = f32::from(u8::from(held));
            }
            if let Some(index) = button.button() {
                reading.set(index, held);
            }
        });
    }

    /// Push `Pad::LEFT_STICK` or `Pad::RIGHT_STICK` to `x` and `y` from −1 to 1, up positive.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn right(game: &mut thrum::TestGame, pad: PadId) { game.pad(pad).stick(Pad::LEFT_STICK, 1.0, 0.0); }
    /// ```
    pub fn stick(&mut self, stick: Pad, x: f32, y: f32) {
        let first = match stick {
            Pad::LEFT_STICK => 0,
            Pad::RIGHT_STICK => 2,
            _ => return,
        };
        self.change(|reading| reading.axes[first..first + 2].copy_from_slice(&[x, y]));
    }

    /// Take the pulses this pad was sent since the last call.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn felt(game: &mut thrum::TestGame, pad: PadId) -> bool { !game.pad(pad).rumbles().is_empty() }
    /// ```
    pub fn rumbles(&mut self) -> Vec<RumblePulse> {
        let seating = &self.game.screen.seats.seating;
        let holder = (0..seating.people().len()).find(|&one| seating.pad_of(one) == Some(self.id));
        holder.map_or_else(Vec::new, |place| {
            take_rumble(&self.game.screen.input.at(place).remap)
        })
    }
}
