//! A game's actions as its player reads them: what each is bound to, what it clashes with, and how
//! the next press is caught to bind it anew.

use super::{
    input::{InputContext, ScreenActions, ScreenInput, axis_keys, stick_keys},
    pad::{AXES, Binding, Device, FieldBinding, Pad, field_key, source_device},
    zoom::WHEEL,
};
use crate::Key;

/// One action map: its fields and the context they are read in.
///
/// ```
/// fn count(maps: &[thrum::__derive::ActionMap]) -> usize { maps.len() }
/// ```
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct ActionMap {
    pub(crate) name: &'static str,
    pub(crate) context: Option<InputContext>,
    pub(crate) fields: &'static [FieldBinding],
}

impl ActionMap {
    pub(crate) fn of<A: ScreenActions>() -> Self {
        Self {
            name: crate::names::type_name::<A>(),
            context: A::CONTEXT,
            fields: A::FIELDS,
        }
    }

    /// The name of one of its fields in the player's bindings.
    pub(crate) fn key(&self, field: &FieldBinding) -> String {
        field_key(self.name, field.name)
    }
}

/// One action of a game, with what it is bound to now.
pub(crate) struct Row {
    pub(crate) key: String,
    pub(crate) field: FieldBinding,
    context: Option<InputContext>,
    pub(crate) sources: Vec<String>,
}

impl Row {
    /// Whether a player binds it to keys or buttons. A look has a sensitivity instead, and what only
    /// a finger does has its place on the screen.
    pub(crate) fn rebinds(&self) -> bool {
        self.field.kind & (BUTTON | AXIS | STICK | PULL | ZOOM) != 0
            && self
                .field
                .bindings
                .iter()
                .any(|source| matches!(source_device(source), Some(Device::Keys | Device::Pad)))
    }

    /// Whether both can be read at once.
    fn meets(&self, other: &Self) -> bool {
        self.key != other.key
            && match (self.context, other.context) {
                (Some(own), Some(other)) => own == other,
                _ => true,
            }
    }

    /// The other actions that the player has put on one of this action's keys or buttons.
    pub(crate) fn clashes<'a>(&self, rows: &'a [Self]) -> Vec<&'a str> {
        let shares = |own: &[String], others: &[String]| {
            let others: Vec<String> = others.iter().flat_map(|other| parts(other)).collect();
            own.iter()
                .flat_map(|own| parts(own))
                .any(|own| others.contains(&own))
        };
        let authored = |row: &Self| -> Vec<String> {
            row.field.bindings.iter().map(ToString::to_string).collect()
        };
        rows.iter()
            .filter(|other| {
                self.meets(other)
                    && shares(&self.sources, &other.sources)
                    // The game itself puts both there, and means it.
                    && !shares(&authored(self), &authored(other))
            })
            .map(|other| other.field.label)
            .collect()
    }
}

pub(crate) const BUTTON: u8 = 1;
const AXIS: u8 = 2;
const STICK: u8 = 4;
const PULL: u8 = 32;
const ZOOM: u8 = 64;

/// Every action the game reads from a device, in the order its maps declare them.
pub(crate) fn rows(input: &ScreenInput) -> Vec<Row> {
    let remap = input.remap.borrow();
    let mut rows = Vec::new();
    for map in &input.maps {
        for field in map.fields {
            let key = map.key(field);
            let sources = remap.binding(&key).map_or_else(
                || field.bindings.iter().map(ToString::to_string).collect(),
                <[String]>::to_vec,
            );
            rows.push(Row {
                key,
                field: *field,
                context: map.context,
                sources,
            });
        }
    }
    rows
}

/// The keys, the buttons and the ways of a stick that a source reads.
fn parts(source: &str) -> Vec<String> {
    let keys = |keys: &[&str]| keys.iter().map(|key| format!("Key::{key}")).collect();
    let pad = |parts: &[&str]| parts.iter().map(|part| format!("Pad::{part}")).collect();
    if let Some(pair) = axis_keys(source) {
        return keys(&pair);
    }
    if let Some(four) = stick_keys(source) {
        return keys(&four);
    }
    match Pad::parse(source).map(Pad::name) {
        Some("LEFT_STICK") => pad(&["LEFT_STICK_X", "LEFT_STICK_Y"]),
        Some("RIGHT_STICK") => pad(&["RIGHT_STICK_X", "RIGHT_STICK_Y"]),
        Some("DPAD") => pad(&["DPAD_UP", "DPAD_DOWN", "DPAD_LEFT", "DPAD_RIGHT"]),
        Some("DPAD_X") => pad(&["DPAD_LEFT", "DPAD_RIGHT"]),
        Some("DPAD_Y") => pad(&["DPAD_UP", "DPAD_DOWN"]),
        _ => match source {
            "Mouse::LEFT" => keys(&["MouseLeft"]),
            "Mouse::RIGHT" => keys(&["MouseRight"]),
            "Mouse::MIDDLE" => keys(&["MouseMiddle"]),
            WHEEL => keys(&["WheelUp", "WheelDown"]),
            "Mouse::WHEEL_UP" => keys(&["WheelUp"]),
            "Mouse::WHEEL_DOWN" => keys(&["WheelDown"]),
            _ => vec![source.to_owned()],
        },
    }
}

/// An action that waits for what its player presses next.
#[derive(Clone)]
pub(crate) struct Catch {
    pub(crate) key: String,
    field: FieldBinding,
    /// The keys pressed so far, for an action that takes one for each way.
    keys: Vec<Key>,
    /// When the screen began to wait, in its own seconds.
    since: f32,
    /// Whether every stick has been at rest since.
    rested: bool,
}

/// What a wait came to.
pub(crate) enum Caught {
    /// Nothing yet.
    Waits,
    /// The player let it be.
    LetBe,
    /// These are the action's sources on this device now.
    Bound(Device, String),
}

/// How long a wait lasts, so that who began one by mistake, with nothing to end it, is not held.
const PATIENCE: f32 = 8.0;

/// How far a stick is pushed to say that it is the one.
const PUSHED: f32 = 0.6;

impl Catch {
    pub(crate) fn begin(row: &Row, seconds: f32) -> Self {
        Self {
            key: row.key.clone(),
            field: row.field,
            keys: Vec::new(),
            since: seconds,
            rested: false,
        }
    }

    /// The ways the action goes in the order they are asked for. A button and a pedal have none.
    fn ways(&self) -> &'static [&'static str] {
        let upright = |source: &&str| {
            matches!(source.rsplit("::").next(), Some("W_S" | "UP_DOWN"))
                || source.ends_with("STICK_Y")
                || source.ends_with("DPAD_Y")
        };
        if self.field.kind & STICK != 0 {
            &["up", "left", "down", "right"]
        } else if self.field.kind & (BUTTON | PULL) != 0 {
            &[]
        } else if self.field.kind & ZOOM != 0 {
            &["out", "in"]
        } else if self.field.bindings.iter().any(upright) {
            &["down", "up"]
        } else {
            &["left", "right"]
        }
    }

    /// Whether a button of the mouse is an answer. It is no way for a stick to go.
    pub(crate) fn takes_mouse(&self) -> bool {
        self.ways().is_empty()
    }

    /// What to press, as the row says it.
    pub(crate) fn asks(&self) -> String {
        match (self.ways().get(self.keys.len()), self.keys.is_empty()) {
            (None, _) => "Press a key or a button".to_owned(),
            (Some(way), true) => format!("Press a key for {way}, or push a stick"),
            (Some(way), false) => format!("Press a key for {way}"),
        }
    }

    /// Look at what was pressed since the last picture.
    pub(crate) fn take(&mut self, input: &ScreenInput, seconds: f32) -> Caught {
        let pushes = |axis: &usize| {
            let mut sticks = input.everybody().map(|one| one.pad.axis(*axis).abs());
            sticks.any(|travel| travel > PUSHED)
        };
        let pushed = (0..4).find(pushes);
        self.rested |= pushed.is_none();
        match input.pressed_this_frame() {
            Some(Binding::Key(Key::Escape) | Binding::Pad(Pad::START)) => return Caught::LetBe,
            Some(Binding::Pad(pad)) => {
                let across = matches!(pad, Pad::DPAD_LEFT | Pad::DPAD_RIGHT);
                let ways = pad.name().starts_with("DPAD");
                let source = match self.ways().len() {
                    0 => pad,
                    4 if ways => Pad::DPAD,
                    2 if ways && across => Pad::DPAD_X,
                    2 if ways => Pad::DPAD_Y,
                    // B is no way to go, so it leaves the wait as it leaves a page.
                    _ if pad == Pad::EAST => return Caught::LetBe,
                    _ => return Caught::Waits,
                };
                return Caught::Bound(Device::Pad, Binding::Pad(source).source());
            }
            Some(Binding::Key(key)) if self.ways().is_empty() => {
                return Caught::Bound(Device::Keys, Binding::Key(key).source());
            }
            Some(Binding::Key(key))
                if !key.is_mouse() && !key.is_wheel() && !self.keys.contains(&key) =>
            {
                self.keys.push(key);
                self.since = seconds;
                let at = |way: &str| {
                    let at = self.ways().iter().position(|other| *other == way)?;
                    self.keys.get(at).map(|key| format!("{key:?}"))
                };
                // As `axis_keys` and `stick_keys` read them: from the lesser to the greater.
                let order: &[&str] = match self.ways().len() {
                    2 => self.ways(),
                    _ => &["left", "right", "down", "up"],
                };
                let keys: Option<Vec<String>> = order.iter().map(|way| at(way)).collect();
                if let Some(keys) = keys {
                    return Caught::Bound(Device::Keys, format!("Keys::{}", keys.join("+")));
                }
            }
            _ => {}
        }
        if self.rested
            && let Some(axis) = pushed
            && !self.ways().is_empty()
        {
            let source = match (self.ways().len(), axis) {
                (4, 0 | 1) => Pad::LEFT_STICK,
                (4, _) => Pad::RIGHT_STICK,
                (_, axis) => AXES[axis],
            };
            return Caught::Bound(Device::Pad, Binding::Pad(source).source());
        }
        if seconds - self.since > PATIENCE {
            return Caught::LetBe;
        }
        Caught::Waits
    }
}
