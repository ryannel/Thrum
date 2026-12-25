//! What stands on the screen, told to the shell in words: for the reader of a player who does not see
//! it, and so that the system's own keyboard comes up for a field. What either asks comes back here.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use thrum_app::KeyCode;
use thrum_ui::{Ask, Box2, Contact, Event, Spoken, SpokenPart, SpokenRole, TextSource};

use super::{Display, Duration, Identity, TestGame};
use crate::{
    Spot3d,
    frame::{
        spot::Spot,
        ui::{Control, END, Element, Group, Interface, START, Thing, Works, key_id},
    },
    game::screen_events::ScreenEvent as Raw,
};

/// How often a reader is told of a screen on which only the words change, such as a clock's.
const OFTEN: Duration = Duration::from_millis(250);

/// The one place where a shell reads what its game says.
#[derive(Clone, Default)]
pub(in crate::game::play) struct Reader(Arc<Shared>);

#[derive(Default)]
struct Shared {
    /// Whether anybody listens, and not only the system's keyboard.
    wanted: AtomicBool,
    /// What the shell has not taken yet.
    latest: Mutex<Option<Spoken>>,
}

impl Reader {
    /// Whether a reader listens from here on.
    pub(in crate::game::play) fn want(&self, wanted: bool) {
        self.0.wanted.store(wanted, Ordering::Relaxed);
    }

    /// What the screen says now, once each time it says another thing.
    pub(in crate::game::play) fn take(&self) -> Option<Spoken> {
        self.0.latest.lock().expect("spoken screen").take()
    }
}

/// What the shell was last told.
#[derive(Default)]
pub(super) struct Told {
    pub(super) reader: Reader,
    spoken: Spoken,
    at: Duration,
    whole: bool,
}

impl Display {
    /// The same display, which speaks to the shell through this reader.
    pub(in crate::game::play) fn read_by(mut self, reader: &Reader) -> Self {
        self.told.reader = reader.clone();
        self
    }

    /// Tell the shell what the picture on the screen says, if anybody listens and it is another
    /// thing than before.
    pub(in crate::game::play) fn tell(&mut self, interface: &Interface, now: Duration) {
        let whole = self.told.reader.0.wanted.load(Ordering::Relaxed);
        let writing = interface.writing();
        let same = writing == self.told.spoken.writing
            && (!whole || interface.focus == self.told.spoken.focus);
        let soon = now.saturating_sub(self.told.at) < OFTEN;
        // A field on its own is told of at once and only while it is written in.
        if same && (soon && whole == self.told.whole || !whole && writing.is_none()) {
            return;
        }
        let spoken = self.spoken(interface, whole);
        (self.told.at, self.told.whole) = (now, whole);
        if spoken != self.told.spoken {
            self.told.spoken.clone_from(&spoken);
            *self.told.reader.0.latest.lock().expect("spoken screen") = Some(spoken);
        }
    }

    pub(super) fn spoken(&self, interface: &Interface, whole: bool) -> Spoken {
        let writing = interface.writing();
        let modal = interface.modal();
        let mut parts = Vec::new();
        let mut same = HashMap::new();
        let groups = interface.submitted.iter().enumerate();
        let groups = groups.filter(|(_, group)| !modal || group.exclusive());
        for (number, group) in groups {
            if !whole {
                let field = group.elements.iter().find_map(|element| match element {
                    Element::Control(control) if Some(control.id) == writing.map(|(id, _)| id) => {
                        Some(control)
                    }
                    _ => None,
                });
                parts.extend(field.and_then(|field| self.control(field)));
                continue;
            }
            // What is said keeps its number as names over heads come and go.
            let over = group.over.and_then(|over| match over.thing {
                Thing::Entity(entity) | Thing::Spot(Spot3d(Spot::On(entity, _))) => Some(entity),
                _ => None,
            });
            let count = same.entry(over).or_insert(0_u64);
            *count += 1;
            self.speak_group(&mut parts, (number, key_id((over, *count))), group);
        }
        Spoken {
            parts,
            focus: interface.focus,
            writing,
            menu: interface.modal_title().filter(|_| whole).map(str::to_owned),
        }
    }

    fn speak_group(
        &self,
        parts: &mut Vec<SpokenPart>,
        (number, whose): (usize, u64),
        group: &Group,
    ) {
        // What stands on a tile is said with it, up to the close of its box.
        let mut tile: Option<(usize, usize)> = None;
        let mut deep = 0_usize;
        for (at, element) in group.elements.iter().enumerate() {
            match element {
                Element::Open(_) => deep += 1,
                Element::Close => {
                    tile = tile.filter(|(_, of)| *of < deep);
                    deep = deep.saturating_sub(1);
                }
                _ => {}
            }
            if let Element::Control(control) = element {
                parts.extend(self.control(control));
                let on = matches!(control.works, Works::Tile) && !parts.is_empty();
                tile = on.then(|| (parts.len() - 1, deep)).or(tile);
                continue;
            }
            if let Some((tile, _)) = tile {
                if let Some(words) = element.words() {
                    add(&mut parts[tile], words);
                }
                continue;
            }
            let mut words = element.words().unwrap_or_default().to_owned();
            let (role, value) = match element {
                Element::Text(_, rank, _) if rank.heading() => (SpokenRole::Heading, None),
                Element::Text(..) => (SpokenRole::Text, None),
                Element::Image(_) | Element::Mark(_) if !words.is_empty() => {
                    (SpokenRole::Picture, None)
                }
                Element::Bar(bar) => (SpokenRole::Meter(f64::from(bar.fraction)), None),
                Element::Prompt(prompt) => {
                    // What it does comes first, and then the key that does it.
                    let value = prompt
                        .caption
                        .clone()
                        .map(|does| std::mem::replace(&mut words, does));
                    (SpokenRole::Text, value)
                }
                _ => continue,
            };
            let Some(bounds) = self.place_of_element(number, at) else {
                continue;
            };
            parts.push(SpokenPart {
                id: key_id((whose, at, "part")),
                role,
                words,
                value,
                enabled: true,
                chosen: false,
                bounds,
            });
        }
    }

    fn control(&self, control: &Control) -> Option<SpokenPart> {
        let bounds = self.place_of_control(control.id)?;
        let role = match &control.works {
            Works::Toggle(on) => SpokenRole::Switch(*on),
            Works::Slider(track) => SpokenRole::Slider {
                low: f64::from(track.low),
                high: f64::from(track.high),
                now: f64::from(track.value),
            },
            Works::Field(_) => SpokenRole::Field,
            works if works.holds_value() => SpokenRole::Choice,
            _ => SpokenRole::Button,
        };
        let chosen = matches!(&control.works, Works::Slot(cell) if cell.selected);
        // One of a thing goes without saying, as it does without a number.
        let value = match &control.works {
            Works::Slot(cell) => cell
                .count
                .filter(|count| *count > 1 || *count == 0 && cell.picture.is_some())
                .map(|count| count.to_string()),
            works => works.shown(),
        };
        Some(SpokenPart {
            id: control.id,
            role,
            words: control.label.clone(),
            value: value.or_else(|| control.detail.clone()),
            enabled: control.enabled,
            chosen,
            bounds,
        })
    }

    /// Where a control stands, in output pixels: its left and top edge, width and height.
    pub(super) fn place_of_control(&self, id: u64) -> Option<[f64; 4]> {
        let (node, _) = self.submitted_keys.iter().find(|(_, key)| **key == id)?;
        let Box2 { origin, size } = self.router.bounds(*node)?;
        Some([origin[0], origin[1], size[0], size[1]])
    }

    /// Where an element stands, by its group and its place in it.
    pub(super) fn place_of_element(&self, group: usize, element: usize) -> Option<[f64; 4]> {
        let &(over, group) = self.order.get(group)?;
        let (items, by) = if over {
            self.labels.of(group)?
        } else {
            let items = if self.placed.over.is_empty() {
                &self.placed.items
            } else {
                &self.placed.over
            };
            (&items[..], [0.0; 2])
        };
        // A label is laid out by itself, whatever its number was then.
        let own = |item: &&super::Item| matches!(item.key, Identity::Element(of, at, _) if at == element && (over || of == group));
        let parts = items.iter().filter(own).map(|item| {
            let [x, y, wide, high] = item.seen();
            let low = [x + by[0], y + by[1]];
            [low, [low[0] + wide, low[1] + high]]
        });
        let [low, high] = parts.reduce(|[low, high], [from, to]| {
            [
                [low[0].min(from[0]), low[1].min(from[1])],
                [high[0].max(to[0]), high[1].max(to[1])],
            ]
        })?;
        Some([low[0], low[1], high[0] - low[0], high[1] - low[1]])
    }
}

/// Take what is for the field the player writes in, and what a reader asks. What is left goes on
/// to the rest of the interface and to play.
pub(super) fn write(event: Event<KeyCode>, game: &mut TestGame) -> Option<Event<KeyCode>> {
    if let Event::Press {
        contact: Contact::Key(code),
        ..
    }
    | Event::Repeat(Contact::Key(code)) = &event
        && for_the_line(*code, game)
    {
        return None;
    }
    match event {
        Event::Ask(ask) => asked(ask, game),
        Event::Text(text, TextSource::Typed | TextSource::Paste) => {
            typed(&text, game);
        }
        Event::Press {
            contact: Contact::Key(code),
            ..
        } => {
            let key = super::super::key(code);
            if !game.screen.interface.get_mut().writes_with(key) {
                return Some(event);
            }
            if let Some(key) = key {
                game.observe_input(|| Raw::Key(format!("{key:?}"), true));
            }
        }
        Event::Repeat(Contact::Key(code)) => {
            let key = super::super::key(code);
            if !game.screen.interface.get_mut().writes_with(key) {
                return Some(event);
            }
        }
        event => return Some(event),
    }
    None
}

/// Take a key that is only for writing, and is none of a game's own. False if nobody writes.
fn for_the_line(code: KeyCode, game: &mut TestGame) -> bool {
    match code {
        KeyCode::Home => typed(START.encode_utf8(&mut [0; 4]), game),
        KeyCode::End => typed(END.encode_utf8(&mut [0; 4]), game),
        KeyCode::Escape if game.screen.interface.get_mut().close_letters().is_some() => {
            game.observe_input(|| Raw::Key(format!("{:?}", crate::Key::Escape), true));
            true
        }
        _ => false,
    }
}

/// Letters for the field the player writes in. Nobody else has them. False if there is no field.
pub(super) fn typed(text: &str, game: &mut TestGame) -> bool {
    let taken = game.screen.interface.get_mut().typed(text);
    if taken {
        // A phone's keyboard is still the finger's.
        if game.screen.input.device == crate::Device::Pad {
            game.screen.input.device = crate::Device::Keys;
        }
        game.observe_input(|| Raw::Typed(text.to_owned()));
    }
    taken
}

/// Take what a reader or the system's keyboard asks.
fn asked(ask: Ask, game: &mut TestGame) {
    let (Ask::Press(id) | Ask::Focus(id) | Ask::Step(id, _) | Ask::Write(id, ..) | Ask::Enter(id)) =
        ask;
    let label = {
        let interface = game.screen.interface.borrow();
        let mut controls = interface.controls();
        let Some(control) = controls.find(|control| control.id == id && control.enabled) else {
            return;
        };
        control.label.clone()
    };
    let raw = match &ask {
        Ask::Press(_) => Some(Raw::ClickLabel(label)),
        Ask::Enter(_) => Some(Raw::Key("Enter".to_owned(), true)),
        Ask::Write(_, text, _) => Some(Raw::SetValue(label, text.clone())),
        Ask::Focus(_) | Ask::Step(..) => None,
    };
    if let Some(raw) = raw {
        game.observe_input(|| raw);
    }
    game.screen.interface.get_mut().asked(ask);
}

fn add(part: &mut SpokenPart, words: &str) {
    if part.words.contains(words) {
        return;
    }
    let value = part.value.get_or_insert_default();
    if !value.is_empty() {
        value.push_str(", ");
    }
    value.push_str(words);
}
