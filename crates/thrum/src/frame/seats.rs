//! Who sits at this machine, as a frame function sees it, and the card that asks.
use std::cell::{Cell, RefCell};

use crate::{
    Pad, Player, Result, Ui,
    game::seating::{At, Seating},
};

use super::{EventCursor, FrameArgument, FrameContext, pad::Device, pad::PadId};

/// What a frame function asked of the seats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wish {
    Join(PadId),
    Leave(Player),
}

/// The seats at this machine and what this picture's frame functions said about them.
#[derive(Default)]
pub(crate) struct Seats {
    pub(crate) seating: Seating,
    pub(crate) wishes: RefCell<Vec<Wish>>,
    /// A frame function of this picture asks for itself, so no card does.
    pub(crate) own: Cell<bool>,
    /// The events are a recording's, and those of the person in this place.
    pub(crate) replayed: Option<usize>,
}

/// Who plays at this machine, for a lobby or a menu of your own.
///
/// ```
/// use thrum::prelude::*;
/// fn couch(mut ui: Ui, mut seats: LocalSeats) {
///     ui.top_right(|ui| {
///         for here in seats.iter() {
///             ui.text(format!("Player {}", here.player().index() + 1));
///         }
///     });
///     if let Some(pad) = seats.waiting() {
///         seats.join(pad);
///     }
/// }
/// ```
#[derive(Clone, Copy)]
pub struct LocalSeats<'a>(&'a Seats);

impl<'a> LocalSeats<'a> {
    pub(super) const fn of(context: &'a FrameContext<'_>) -> Self {
        Self(context.seats)
    }

    /// Everybody who plays at this machine, the first of them first.
    ///
    /// ```
    /// fn together(seats: thrum::LocalSeats) -> bool { seats.iter().count() > 1 }
    /// ```
    pub fn iter(self) -> impl Iterator<Item = LocalPlayer<'a>> + use<'a> {
        let seats = self.0;
        (0..seats.seating.people().len()).map(move |place| LocalPlayer { seats, place })
    }

    /// Whether as many play here as the game allows.
    ///
    /// ```
    /// fn hint(seats: thrum::LocalSeats) -> &'static str {
    ///     if seats.are_full() { "" } else { "Press Start on a pad to join" }
    /// }
    /// ```
    pub fn are_full(self) -> bool {
        self.0.seating.people().len() >= self.0.seating.most()
    }

    /// Whether a pad is plugged in that nobody plays with.
    ///
    /// ```
    /// fn hint(seats: thrum::LocalSeats) -> bool { seats.have_a_free_pad() && !seats.are_full() }
    /// ```
    pub fn have_a_free_pad(self) -> bool {
        self.0.seating.has_a_free_pad()
    }

    /// The pad on which somebody asks to play, for five seconds after they pressed Start. In a
    /// picture that reads this, the question is yours and no card is drawn.
    ///
    /// ```
    /// fn anybody(seats: thrum::LocalSeats) -> bool { seats.waiting().is_some() }
    /// ```
    pub fn waiting(self) -> Option<PadId> {
        self.0.own.set(true);
        self.0.seating.asking().map(|ask| ask.pad)
    }

    /// Seat one more person with this pad. Nothing happens if somebody has it or no seat is free.
    ///
    /// ```
    /// fn at_once(mut seats: thrum::LocalSeats) {
    ///     if let Some(pad) = seats.waiting() { seats.join(pad); }
    /// }
    /// ```
    pub fn join(&mut self, pad: PadId) {
        self.0.wishes.borrow_mut().push(Wish::Join(pad));
    }
}

/// One person who plays at this machine.
///
/// ```
/// fn others(seats: thrum::LocalSeats) -> usize {
///     seats.iter().filter(|here: &thrum::LocalPlayer| here.player().index() > 0).count()
/// }
/// ```
#[derive(Clone, Copy)]
pub struct LocalPlayer<'a> {
    seats: &'a Seats,
    place: usize,
}

impl LocalPlayer<'_> {
    /// Which player of the game they are.
    ///
    /// ```
    /// fn seat(here: thrum::LocalPlayer) -> u32 { here.player().index() }
    /// ```
    pub fn player(self) -> Player {
        self.seats.seating.people()[self.place].player
    }

    /// The device they used last.
    ///
    /// ```
    /// fn on_a_pad(here: thrum::LocalPlayer) -> bool { here.device() == thrum::Device::Pad }
    /// ```
    pub fn device(self) -> Device {
        match self.seats.seating.people()[self.place].at {
            At::Pad(_) => Device::Pad,
            At::Keys | At::Nothing => Device::Keys,
        }
    }

    /// Whether their pad has gone and they have taken up no other device.
    ///
    /// ```
    /// fn waits(here: thrum::LocalPlayer) -> bool { here.needs_a_pad() }
    /// ```
    pub fn needs_a_pad(self) -> bool {
        self.seats.seating.people()[self.place].without.is_some()
    }

    /// Let them go home. Their seat is free from the next tick. The last person here stays.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn go_home(mut ui: Ui, seats: LocalSeats) {
    ///     for here in seats.iter().skip(1) {
    ///         if ui.button(format!("Player {} leaves", here.player().index() + 1)).clicked() {
    ///             here.leave();
    ///         }
    ///     }
    /// }
    /// ```
    pub fn leave(self) {
        let wish = Wish::Leave(self.player());
        self.seats.wishes.borrow_mut().push(wish);
    }
}

impl FrameArgument for LocalSeats<'_> {
    type Scratch = ();
    type Item<'a> = LocalSeats<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<LocalSeats<'a>> {
        Ok(LocalSeats::of(context))
    }
}

/// How long a button that sends somebody home waits, so that no press meant for the game works it.
const BEFORE_LEAVING: f32 = 1.5;

/// The card that asks whether a pad is somebody new, and the one that waits for a lost pad.
pub(crate) fn card(mut ui: Ui<'_>, seats: LocalSeats<'_>) {
    let Seats { seating, own, .. } = seats.0;
    let person = |player: Player| format!("Player {}", player.index() + 1);
    let missed = seating.people().iter().find_map(|one| {
        let waited = one.without?;
        Some((one.player, waited))
    });
    if let Some((player, waited)) = missed {
        if ui.has_a_modal() {
            return;
        }
        let together = seating.people().len() > 1;
        let who = person(player);
        ui.modal(format!("{who} has no pad"), |ui| {
            ui.text(seating.how_to_come_back(player));
            if together {
                let leave = ui.button(format!("Play on without {who}"));
                if leave.enabled(waited > BEFORE_LEAVING).clicked() {
                    seats.0.wishes.borrow_mut().push(Wish::Leave(player));
                }
            }
        })
        .pausing();
        return;
    }
    if own.get() {
        return;
    }
    if let Some(ask) = seating.asking() {
        ui.bottom_center(|ui| {
            ui.title("One more player?");
            if ask.pad.is_keys() {
                ui.key_prompt(crate::Key::Enter).caption("Join");
                ui.key_prompt(crate::Key::Escape).caption("It is me");
            } else {
                ui.pad_prompt(Pad::SOUTH).caption("Join");
                ui.pad_prompt(Pad::EAST).caption("It is my own pad");
            }
        });
    } else if seating.says_full() {
        let most = seating.most();
        ui.bottom_center(|ui| {
            ui.text(format!(
                "This game seats {most} at one screen, and they are here."
            ))
        });
    }
}
