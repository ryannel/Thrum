//! What a pointer, a finger, a wheel and held keys do beyond a press: they slide a value, and they
//! scroll a column longer than the room it has.

use std::{collections::HashMap, time::Duration};

use thrum_ui::{Contact, Direction, Event, Intent};

use super::super::mouse_key;
use super::{
    Display, TestGame, UiKey,
    layout::{Band, BandKey, Part},
};
use crate::frame::{pad::PadIntent, ui::Edit};

/// How far a finger moves before it slides or scrolls, in points.
const SLOP: f64 = 8.0;
/// When a held pad direction is taken again, and how often after that.
const AGAIN: Duration = Duration::from_millis(380);
const OFTEN: Duration = Duration::from_millis(95);

/// A pointer or a finger that went down on a slider or a column that scrolls.
#[derive(Clone, Copy)]
struct Drag {
    contact: Contact<UiKey>,
    from: [f64; 2],
    at: [f64; 2],
    when: Duration,
    /// How fast it moves down, in pixels a second.
    speed: f64,
    slider: Option<u64>,
    band: Option<BandKey>,
    /// Whether it has moved far enough to be one or the other.
    settled: bool,
}

#[derive(Default)]
pub(super) struct Reaching {
    /// How far each column on the screen is scrolled, and how far it is on its way to.
    pub(super) scrolled: HashMap<BandKey, f64>,
    going: HashMap<BandKey, f64>,
    drag: Option<Drag>,
    /// The key that moves the focused value, and by how much.
    stepping: Option<(Contact<UiKey>, i16)>,
    /// A direction held on the pad, and when it is next taken.
    held: Option<(PadIntent, Duration)>,
    /// Bring the focused control into sight.
    pub(super) follow: bool,
    /// A finger has moved a column since the last picture.
    pub(super) dragged: bool,
    now: Duration,
    painted: Duration,
}

impl Reaching {
    /// Move each column on toward where it is going. Whether any stands elsewhere now, and the time
    /// since the last picture.
    pub(super) fn ease(&mut self) -> (bool, Duration) {
        let since = self.now.saturating_sub(self.painted);
        let passed = since.as_secs_f64().min(0.1);
        self.painted = self.now;
        let share = 1.0 - (-18.0 * passed).exp();
        let mut moved = false;
        for (key, at) in &mut self.scrolled {
            let to = self.going.get(key).copied().unwrap_or(*at);
            let before = at.round();
            *at = if (to - *at).abs() < 0.6 {
                to
            } else {
                (to - *at).mul_add(share, *at)
            };
            moved |= at.round().to_bits() != before.to_bits();
        }
        (moved, since.min(Duration::from_millis(100)))
    }

    fn scroll(&mut self, band: &Band, by: f64) {
        let going = self.going.entry(band.key).or_insert(band.at);
        *going = (*going + by).clamp(0.0, band.most);
    }

    /// Take over what a layout made of the columns: one that is new begins at its top, or where
    /// the focus is.
    pub(super) fn laid_out(&mut self, bands: &[Band], focus: Option<u64>) -> bool {
        let new = |key: &BandKey| bands.iter().any(|band| band.key == *key);
        self.going.retain(|key, _| new(key));
        self.scrolled.retain(|key, _| new(key));
        let mut again = false;
        for band in bands {
            let first = !self.scrolled.contains_key(&band.key);
            let going = self.going.entry(band.key).or_insert(band.at);
            *going = going.clamp(0.0, band.most);
            let row = focus.and_then(|id| band.rows.iter().position(|(row, _)| *row == id));
            if let Some(row) = row.filter(|_| self.follow || first) {
                let [_, _, _, high] = band.view;
                let [top, bottom] = band.rows[row].1;
                *going = in_sight(&band.rows, row, high, *going).clamp(0.0, band.most);
                // What stands over the first control and under the last is read with them. Those
                // beside one another are one row.
                let [first, last] = [0, band.rows.len() - 1].map(|row| band.rows[row].1);
                if top < first[1] && bottom <= high {
                    *going = 0.0;
                } else if bottom > last[0] && band.most - top <= 0.0 {
                    *going = band.most;
                }
            }
            let at = self.scrolled.entry(band.key).or_insert(band.at);
            *at = at.clamp(0.0, band.most);
            if first && at.to_bits() != going.to_bits() {
                *at = *going;
                again = true;
            }
        }
        self.follow &= bands.is_empty();
        again
    }
}

/// Where a column scrolls to for one of its rows to be in sight. It stops where a row begins, so that
/// none is left half faded, and a row brings the heading over it.
pub(super) fn in_sight(rows: &[(u64, [f64; 2])], row: usize, high: f64, at: f64) -> f64 {
    // Those beside one another are one row, and the one before ends over all of them.
    let before = |row: usize| {
        rows[..row]
            .iter()
            .rev()
            .find(|(_, one)| one[1] <= rows[row].1[0])
    };
    let apart = (0..rows.len()).filter_map(|row| Some(rows[row].1[0] - before(row)?.1[1]));
    let apart = apart.fold(f64::INFINITY, f64::min);
    let begins = |row: usize| match before(row) {
        Some((_, before)) => rows[row].1[0].min(before[1] + apart),
        None => 0.0,
    };
    let [top, bottom] = rows[row].1;
    if bottom - high > at {
        let mut starts = (0..=row).flat_map(|row| [begins(row), rows[row].1[0]]);
        starts.find(|start| *start >= bottom - high).unwrap_or(top)
    } else if begins(row) < at {
        // A heading is given up before the row itself.
        begins(row).max((bottom - high).min(top))
    } else {
        at
    }
}

impl Display {
    /// The column that scrolls under a point, of those a pointer can reach now.
    fn band_at(&self, at: [f64; 2]) -> Option<&Band> {
        self.placed.bands.iter().rev().find(|band| {
            band.over == self.open
                && (0..2).all(|axis| {
                    (band.view[axis]..=band.view[axis] + band.view[axis + 2]).contains(&at[axis])
                })
        })
    }

    fn menu_band(&self) -> Option<&Band> {
        let mut bands = self.placed.bands.iter();
        // The menu's own, and else a list in it.
        let whole = |band: &&Band| band.key.0.exclusive() && band.over;
        let whole = bands.clone().rfind(whole);
        whole
            .or_else(|| bands.find(|band| band.over))
            .filter(|_| self.open)
    }

    /// The slider whose track is under a point, with a fingertip's room round it.
    fn slider_at(&self, at: [f64; 2]) -> Option<u64> {
        let room = 14.0 * f64::from(self.scale);
        self.placed.grips.iter().find_map(|grip| match grip.part {
            Part::Track([x, y, wide, high])
                if (x - room..=x + wide + room).contains(&at[0])
                    && (y - room / 2.0..=y + high + room / 2.0).contains(&at[1]) =>
            {
                Some(grip.id)
            }
            _ => None,
        })
    }

    fn slide(&self, id: u64, at: [f64; 2], game: &mut TestGame) {
        let track = self.placed.grips.iter().find_map(|grip| match grip.part {
            Part::Track(track) if grip.id == id => Some(track),
            _ => None,
        });
        if let Some([x, _, wide, _]) = track
            && enabled(id, game)
        {
            #[expect(clippy::cast_possible_truncation, reason = "a share fits f32")]
            let share = ((at[0] - x) / wide.max(1.0)).clamp(0.0, 1.0) as f32;
            let interface = game.screen.interface.get_mut();
            // A finger that moves on before the next picture only says where it is now.
            interface
                .edits
                .retain(|(of, edit)| *of != id || !matches!(edit, Edit::Along(_)));
            interface.edits.push((id, Edit::Along(share)));
        }
    }

    pub(super) fn focused(&self) -> Option<u64> {
        let node = self.router.focus()?;
        self.submitted_keys.get(&node).copied()
    }

    /// What a press where it is in the control does: go back one, or open that page.
    pub(super) fn pressed_part(&self, id: u64, at: [f64; 2]) -> Edit {
        let inside = |[x, y, wide, high]: [f64; 4]| {
            (x..=x + wide).contains(&at[0]) && (y..=y + high).contains(&at[1])
        };
        let grip = self.placed.grips.iter().find(|grip| grip.id == id);
        match grip.map(|grip| &grip.part) {
            Some(Part::Before([x, _, wide, _])) if (*x..=x + wide).contains(&at[0]) => {
                Edit::Step(-1)
            }
            Some(Part::Pages(pages)) => pages
                .iter()
                .position(|page| inside(*page))
                .map_or(Edit::Press, Edit::Pick),
            _ => Edit::Press,
        }
    }

    /// Take an event that slides, scrolls or changes a value, or give back what is left of it.
    pub(super) fn reach(
        &mut self,
        event: Event<UiKey>,
        now: Duration,
        game: &mut TestGame,
    ) -> Option<Event<UiKey>> {
        self.reaching.now = self.reaching.now.max(now);
        match event {
            Event::Scroll(at, by) => {
                let band = self.band_at(at).or_else(|| self.menu_band()).cloned();
                let Some(band) = band else {
                    return Some(event);
                };
                let pixels = by[1] * f64::from(self.scale);
                self.reaching.scroll(&band, -pixels);
                None
            }
            Event::Press {
                contact: contact @ (Contact::Pointer(0) | Contact::Touch(_)),
                position: Some(at),
                ..
            } if self.reaching.drag.is_none() => {
                let slider = self
                    .slider_at(at)
                    .filter(|_| self.band_at(at).is_some() || !self.hidden(at));
                let band = self
                    .band_at(at)
                    .filter(|_| matches!(contact, Contact::Touch(_)));
                let band = band.map(|band| band.key);
                if slider.is_none() && band.is_none() {
                    return Some(event);
                }
                let pointer = matches!(contact, Contact::Pointer(_));
                self.reaching.drag = Some(Drag {
                    contact,
                    from: at,
                    at,
                    when: now,
                    speed: 0.0,
                    slider,
                    band,
                    settled: pointer,
                });
                if let Some(id) = slider.filter(|_| pointer) {
                    self.slide(id, at, game);
                }
                Some(event)
            }
            Event::Move(contact, at) => self.drag(event, contact, at, now, game),
            Event::Release(contact, at) => {
                self.let_go(contact);
                let Some(drag) = self.reaching.drag.take_if(|drag| drag.contact == contact) else {
                    return Some(event);
                };
                if drag.settled && drag.band.is_some() {
                    // A flick goes on a little way.
                    if let Some(band) = self.band(drag.band)
                        && now.saturating_sub(drag.when) < Duration::from_millis(80)
                    {
                        self.reaching.scroll(&band, -drag.speed * 0.22);
                    }
                    return None;
                }
                if let Some(id) = drag.slider {
                    self.slide(id, at.unwrap_or(drag.at), game);
                }
                Some(event)
            }
            Event::Cancel(contact) => {
                self.let_go(contact);
                self.reaching.drag.take_if(|drag| drag.contact == contact);
                Some(event)
            }
            Event::Interrupted => {
                self.reaching.drag = None;
                self.reaching.stepping = None;
                self.reaching.held = None;
                Some(event)
            }
            Event::Press {
                contact: contact @ Contact::Key(_),
                position,
                intent: Some(intent),
            } => {
                if game.screen.interface.borrow().waits_for_binding() {
                    // Whatever is pressed now is the answer, and works nothing.
                    return Some(Event::Press {
                        contact,
                        position,
                        intent: None,
                    });
                }
                let steps = match intent {
                    Intent::Direction(Direction::Left) => -1,
                    Intent::Direction(Direction::Right) => 1,
                    _ => 0,
                };
                if steps != 0
                    && let Some(id) = self.focused()
                    && game.screen.interface.get_mut().step(id, steps)
                {
                    self.reaching.stepping = Some((contact, steps));
                    self.reaching.follow = true;
                    return Some(Event::Press {
                        contact,
                        position,
                        intent: None,
                    });
                }
                Some(event)
            }
            Event::Repeat(contact) => match self.reaching.stepping {
                Some((held, steps)) if held == contact => {
                    if let Some(id) = self.focused() {
                        game.screen.interface.get_mut().step(id, steps);
                    }
                    None
                }
                _ => Some(event),
            },
            _ => Some(event),
        }
    }

    /// Whether nothing of the interface can be pressed at a point, for a value out of sight.
    fn hidden(&self, at: [f64; 2]) -> bool {
        self.placed.bands.iter().any(|band| {
            let [x, y, wide, high] = band.view;
            (x..=x + wide).contains(&at[0]) && !(y..=y + high).contains(&at[1])
        })
    }

    fn let_go(&mut self, contact: Contact<UiKey>) {
        self.reaching.stepping.take_if(|(held, _)| *held == contact);
    }

    fn band(&self, key: Option<BandKey>) -> Option<Band> {
        let mut bands = self.placed.bands.iter();
        bands.find(|band| Some(band.key) == key).cloned()
    }

    fn drag(
        &mut self,
        event: Event<UiKey>,
        contact: Contact<UiKey>,
        at: [f64; 2],
        now: Duration,
        game: &mut TestGame,
    ) -> Option<Event<UiKey>> {
        let slop = SLOP * f64::from(self.scale);
        let Some(mut drag) = self.reaching.drag.filter(|drag| drag.contact == contact) else {
            return Some(event);
        };
        let mut starts = false;
        if !drag.settled {
            let [across, down] = [0, 1].map(|axis| (at[axis] - drag.from[axis]).abs());
            if across.max(down) < slop {
                return Some(event);
            }
            // A finger does one thing: along a slider, or with the list.
            if drag.slider.is_some() && (across > down || drag.band.is_none()) {
                drag.band = None;
            } else {
                drag.slider = None;
                starts = drag.band.is_some();
            }
            drag.settled = true;
        }
        let moved = at[1] - drag.at[1];
        let passed = now.saturating_sub(drag.when).as_secs_f64();
        if passed > 0.0 {
            drag.speed = f64::midpoint(drag.speed, moved / passed);
        }
        (drag.at, drag.when) = (at, now);
        self.reaching.drag = Some(drag);
        if let Some(id) = drag.slider {
            self.slide(id, at, game);
            return Some(event);
        }
        let Some(band) = self.band(drag.band) else {
            return Some(event);
        };
        // The list stays under the finger.
        self.reaching.scroll(&band, -moved);
        let going = self.reaching.going[&band.key];
        self.reaching.scrolled.insert(band.key, going);
        self.reaching.dragged = true;
        starts.then_some(Event::Cancel(contact))
    }

    /// Up and down with nowhere to go read on in the column instead.
    pub(super) fn read_on(&mut self, down: bool) {
        if let Some(band) = self.menu_band().cloned() {
            let by = band.view[3] * 0.5;
            self.reaching.scroll(&band, if down { by } else { -by });
        }
    }

    /// Hold a pad's direction, or let it go.
    pub(super) fn hold_pad(&mut self, intent: PadIntent, down: bool, now: Duration) {
        if down && !matches!(intent, PadIntent::Activate | PadIntent::Cancel) {
            self.reaching.held = Some((intent, now + AGAIN));
        } else {
            self.reaching.held.take_if(|(held, _)| *held == intent);
        }
    }

    /// Take a direction held on the pad again, as a keyboard's own repeat is.
    pub(in crate::game::play::hosted) fn hold_on(&mut self, now: Duration, game: &mut TestGame) {
        self.reaching.now = self.reaching.now.max(now);
        if let Some((intent, next)) = self.reaching.held
            && now >= next
        {
            self.reaching.held = Some((intent, now + OFTEN));
            let contact = Contact::Key(UiKey::Pad(intent as u8));
            self.deliver(Event::Repeat(contact), None, now, game);
        }
    }

    /// Press a control by its name where no pointer reaches it now.
    #[cfg(feature = "dev")]
    pub(super) fn out_of_sight(&self, id: u64) -> bool {
        self.placed.bands.iter().any(|band| {
            let [_, _, _, high] = band.view;
            band.rows.iter().any(|(row, [top, bottom])| {
                *row == id
                    && (f64::midpoint(*top, *bottom) < band.at
                        || f64::midpoint(*top, *bottom) > band.at + high)
            })
        })
    }
}

/// Give a button of the mouse to the action that waits for one, and not to what is under it. The
/// focus stays on the action meanwhile.
pub(super) fn answer(event: &Event<UiKey>, game: &mut TestGame) -> bool {
    let pressed = match event {
        Event::Hover(_) => None,
        Event::Press {
            contact: Contact::Pointer(button),
            ..
        } => mouse_key(usize::from(*button)),
        _ => return false,
    };
    if !game.screen.interface.borrow().waits_for_mouse() {
        return false;
    }
    let Some(key) = pressed else {
        return true;
    };
    // The menu is all that hears it. So it is let go at once, and holds nothing in the play
    // that goes on.
    for down in [true, false] {
        game.screen.input.key(key, down);
    }
    true
}

#[cfg(target_arch = "wasm32")]
impl super::super::World {
    /// Whether a turn of the wheel with the pointer here is the game's: over a list, or anywhere while
    /// a menu is open or the game reads the wheel. Otherwise it scrolls the page that the game stands in.
    pub(in crate::game::play) fn takes_wheel(&self, at: [f64; 2]) -> bool {
        self.game.borrow_mut().screen.input.takes_wheel() || self.interface_takes(at)
    }

    /// As [`Self::takes_wheel`], for a pinch on a trackpad, which otherwise makes that page larger.
    pub(in crate::game::play) fn takes_pinch(&self, at: [f64; 2]) -> bool {
        self.game.borrow_mut().screen.input.takes_pinch() || self.interface_takes(at)
    }

    fn interface_takes(&self, at: [f64; 2]) -> bool {
        self.interface.as_ref().is_some_and(|display| {
            let display = display.borrow_mut();
            display.open || display.band_at(at).is_some()
        })
    }
}

fn enabled(id: u64, game: &TestGame) -> bool {
    let interface = game.screen.interface.borrow();
    let mut controls = interface.controls();
    controls.any(|control| control.id == id && control.enabled)
}
