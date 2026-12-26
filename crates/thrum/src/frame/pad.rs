//! Gamepads: the pad a screen reads, a player's own bindings and look settings, and rumble.

use std::cell::RefCell;

use crate::{Action, Aim, Error, Key, Result, game::seating::side, input::aim::AimLimits};

use super::{
    EventCursor, FrameArgument, FrameContext,
    input::{Look, ScreenActions, ScreenInput},
};

/// A gamepad control, named the way a binding names it.
///
/// Buttons fill a `Button`, sticks a `Stick`, and the single axes, the triggers among them, an `Axis`.
/// A trigger also fills a `Button` once it is past half its travel.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Actions)]
/// struct Controls {
///     #[bind(Keys::WASD, Pad::LEFT_STICK)] walk: Stick,
///     #[bind(Key::Space, Pad::SOUTH)] jump: Button,
///     #[bind(Pad::RIGHT_TRIGGER)] throttle: Axis,
/// }
/// assert_ne!(Pad::SOUTH, Pad::EAST);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pad(&'static str);

macro_rules! pad_names {
    ($($name:ident),* $(,)?) => {
        impl Pad {
            $(
                #[doc = concat!("The pad's ", stringify!($name), " control.")]
                #[doc = concat!("```\nlet control = thrum::Pad::", stringify!($name), ";\n```")]
                pub const $name: Self = Self(stringify!($name));
            )*

            const ALL: &'static [Self] = &[$(Self::$name),*];
        }
    };
}

pad_names!(
    SOUTH,
    EAST,
    WEST,
    NORTH,
    LEFT_SHOULDER,
    RIGHT_SHOULDER,
    LEFT_TRIGGER,
    RIGHT_TRIGGER,
    START,
    SELECT,
    DPAD_UP,
    DPAD_DOWN,
    DPAD_LEFT,
    DPAD_RIGHT,
    LEFT_STICK,
    RIGHT_STICK,
    DPAD,
    LEFT_STICK_X,
    LEFT_STICK_Y,
    RIGHT_STICK_X,
    RIGHT_STICK_Y,
    DPAD_X,
    DPAD_Y,
);

/// The pad's buttons in the order a shell reports them.
pub(crate) const BUTTONS: [Pad; 14] = [
    Pad::SOUTH,
    Pad::EAST,
    Pad::WEST,
    Pad::NORTH,
    Pad::LEFT_SHOULDER,
    Pad::RIGHT_SHOULDER,
    Pad::LEFT_TRIGGER,
    Pad::RIGHT_TRIGGER,
    Pad::START,
    Pad::SELECT,
    Pad::DPAD_UP,
    Pad::DPAD_DOWN,
    Pad::DPAD_LEFT,
    Pad::DPAD_RIGHT,
];

/// The analogue axes in the order a shell reports them.
pub(crate) const AXES: [Pad; 6] = [
    Pad::LEFT_STICK_X,
    Pad::LEFT_STICK_Y,
    Pad::RIGHT_STICK_X,
    Pad::RIGHT_STICK_Y,
    Pad::LEFT_TRIGGER,
    Pad::RIGHT_TRIGGER,
];

/// The bit a button has in a reading.
pub(crate) fn button_bit(pad: Pad) -> u16 {
    pad.button().map_or(0, |button| 1 << button)
}

const LEFT_TRIGGER_BUTTON: usize = 6;
const RIGHT_TRIGGER_BUTTON: usize = 7;
const STICK_DEAD_ZONE: f32 = 0.15;
const TRIGGER_DEAD_ZONE: f32 = 0.05;
/// How far a stick past half its travel counts as a press: a trigger's button, or a direction in a menu.
const PRESS_TRAVEL: f32 = 0.5;
/// Degrees per second a fully pushed stick turns a `Heading`, before the player's sensitivity.
pub(crate) const STICK_LOOK_RATE: f64 = 180.0;

impl Pad {
    /// Read a binding's pad name, as `Pad::SOUTH` or `Pad :: SOUTH`.
    pub(crate) fn parse(binding: &str) -> Option<Self> {
        let (head, name) = binding.rsplit_once("::")?;
        if head.trim() != "Pad" {
            return None;
        }
        Self::named(name.trim())
    }

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|pad| pad.0 == name)
    }

    /// The control's name, as a binding writes it after `Pad::`.
    ///
    /// ```
    /// assert_eq!(thrum::Pad::SOUTH.name(), "SOUTH");
    /// ```
    pub const fn name(self) -> &'static str {
        self.0
    }

    pub(crate) fn button(self) -> Option<usize> {
        BUTTONS.iter().position(|pad| *pad == self)
    }

    pub(crate) fn axis(self) -> Option<usize> {
        AXES.iter().position(|pad| *pad == self)
    }

    /// The glyph a prompt shows for this control: the face letter of the common layout, or a short name.
    ///
    /// ```
    /// assert_eq!(thrum::Pad::SOUTH.glyph(), "A");
    /// ```
    pub fn glyph(self) -> &'static str {
        match self.0 {
            "SOUTH" => "A",
            "EAST" => "B",
            "WEST" => "X",
            "NORTH" => "Y",
            "LEFT_SHOULDER" => "LB",
            "RIGHT_SHOULDER" => "RB",
            "LEFT_TRIGGER" => "LT",
            "RIGHT_TRIGGER" => "RT",
            "START" => "Menu",
            "SELECT" => "View",
            "DPAD_UP" => "D-pad Up",
            "DPAD_DOWN" => "D-pad Down",
            "DPAD_LEFT" => "D-pad Left",
            "DPAD_RIGHT" => "D-pad Right",
            "LEFT_STICK" | "LEFT_STICK_X" | "LEFT_STICK_Y" => "Left stick",
            "RIGHT_STICK" | "RIGHT_STICK_X" | "RIGHT_STICK_Y" => "Right stick",
            _ => "D-pad",
        }
    }
}

/// The kind of device a player last used on this screen.
///
/// ```
/// use thrum::{Button, Device, LocalActions, MyInput};
/// #[derive(LocalActions)] struct Menu { #[bind(Key::Escape, Pad::EAST)] close: Button }
/// fn on_pad(menu: MyInput<Menu>) -> bool { menu.device() == Device::Pad }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    /// The keyboard and mouse.
    ///
    /// ```
    /// let _ = thrum::Device::Keys;
    /// ```
    #[default]
    Keys,
    /// A gamepad.
    ///
    /// ```
    /// let _ = thrum::Device::Pad;
    /// ```
    Pad,
    /// A touch screen.
    ///
    /// ```
    /// let _ = thrum::Device::Touch;
    /// ```
    Touch,
}

/// One key or pad button a player can bind to an action.
///
/// ```
/// use thrum::{Binding, Key, Pad};
/// assert_eq!(Binding::from(Pad::NORTH), Binding::Pad(Pad::NORTH));
/// assert_eq!(Binding::from(Key::E).label(), "E");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    /// A key or mouse button.
    ///
    /// ```
    /// let _ = thrum::Binding::Key(thrum::Key::E);
    /// ```
    Key(
        /// The key.
        ///
        /// ```
        /// let thrum::Binding::Key(key) = thrum::Binding::Key(thrum::Key::E) else { unreachable!() };
        /// assert_eq!(key, thrum::Key::E);
        /// ```
        Key,
    ),
    /// A pad control.
    ///
    /// ```
    /// let _ = thrum::Binding::Pad(thrum::Pad::NORTH);
    /// ```
    Pad(
        /// The pad control.
        ///
        /// ```
        /// let thrum::Binding::Pad(pad) = thrum::Binding::Pad(thrum::Pad::NORTH) else { unreachable!() };
        /// assert_eq!(pad, thrum::Pad::NORTH);
        /// ```
        Pad,
    ),
}

impl From<Key> for Binding {
    fn from(key: Key) -> Self {
        Self::Key(key)
    }
}

impl From<Pad> for Binding {
    fn from(pad: Pad) -> Self {
        Self::Pad(pad)
    }
}

impl Binding {
    /// The text a prompt shows for this binding.
    ///
    /// ```
    /// assert_eq!(thrum::Binding::Pad(thrum::Pad::EAST).label(), "B");
    /// ```
    pub fn label(self) -> String {
        match self {
            Self::Pad(pad) => pad.glyph().to_owned(),
            Self::Key(key) => key_label(key),
        }
    }

    pub(crate) fn source(self) -> String {
        match self {
            Self::Key(key) => format!("Key::{key:?}"),
            Self::Pad(pad) => format!("Pad::{}", pad.0),
        }
    }

    pub(crate) fn device(self) -> Device {
        match self {
            Self::Key(_) => Device::Keys,
            Self::Pad(_) => Device::Pad,
        }
    }
}

fn key_label(key: Key) -> String {
    match key {
        Key::Escape => "Esc".to_owned(),
        Key::MouseLeft => "Left click".to_owned(),
        Key::MouseRight => "Right click".to_owned(),
        Key::MouseMiddle => "Middle click".to_owned(),
        Key::WheelUp => "Wheel up".to_owned(),
        Key::WheelDown => "Wheel down".to_owned(),
        Key::Left => "←".to_owned(),
        Key::Right => "→".to_owned(),
        Key::Up => "↑".to_owned(),
        Key::Down => "↓".to_owned(),
        key => {
            let name = key.name();
            name.strip_prefix("Digit").unwrap_or(name).to_owned()
        }
    }
}

/// The device family a binding source belongs to, for a rebind and for a prompt.
pub(crate) fn source_device(binding: &str) -> Option<Device> {
    let head = binding.split("::").next().unwrap_or_default().trim();
    match head {
        "Pad" => Some(Device::Pad),
        "Key" | "Keys" | "Mouse" | "Pointer" => Some(Device::Keys),
        "Touch" => Some(Device::Touch),
        _ => None,
    }
}

/// The text a prompt shows for one binding source.
pub(crate) fn source_label(binding: &str) -> Option<String> {
    if let Some(pad) = Pad::parse(binding) {
        return Some(pad.glyph().to_owned());
    }
    if let Some(label) = super::touch::parse_button_label(binding) {
        return Some(label.to_owned());
    }
    let (head, name) = binding.rsplit_once("::")?;
    let name = name.trim();
    Some(match (head.trim(), name) {
        ("Key", name) => Key::named(name).map_or_else(|| name.to_owned(), key_label),
        ("Mouse", "LEFT") => "Left click".to_owned(),
        ("Mouse", "RIGHT") => "Right click".to_owned(),
        ("Mouse", "MIDDLE") => "Middle click".to_owned(),
        ("Mouse", "WHEEL_UP") => "Wheel up".to_owned(),
        ("Mouse", "WHEEL_DOWN") => "Wheel down".to_owned(),
        ("Mouse", "wheel()") => "Wheel".to_owned(),
        ("Mouse" | "Pointer", _) => "Mouse".to_owned(),
        ("Keys", "WASD") => "WASD".to_owned(),
        ("Keys", "ARROWS") => "Arrows".to_owned(),
        ("Keys", "A_D") => "A/D".to_owned(),
        ("Keys", "W_S") => "W/S".to_owned(),
        ("Keys", "LEFT_RIGHT") => "←/→".to_owned(),
        ("Keys", "UP_DOWN") => "↑/↓".to_owned(),
        ("Touch", "look()") => "Drag".to_owned(),
        ("Touch", "pinch()") => "Pinch".to_owned(),
        // The keys a player chose one by one, from the lesser way to the greater.
        ("Keys", keys) if keys.contains('+') => {
            let keys: Vec<String> = keys
                .split('+')
                .filter_map(Key::named)
                .map(key_label)
                .collect();
            match keys.as_slice() {
                [left, right, down, up] => [up, left, down, right].map(String::as_str).join(" "),
                keys => keys.join("/"),
            }
        }
        (_, name) => name.to_owned(),
    })
}

/// One pad, from when it is plugged in until it goes. A pad that comes back is another one, because
/// neither a Mac nor a browser says which it was.
///
/// ```
/// use thrum::prelude::*;
/// fn sit_down(mut seats: LocalSeats) {
///     if let Some(pad) = seats.waiting() { seats.join(pad); }
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PadId(u64);

impl PadId {
    /// The right half of the keyboard, for a second person on it.
    pub(crate) const KEYS: Self = Self(u64::MAX);
    /// The first of the pads a tool or a test plugs in, apart from those of the machine.
    pub(crate) const PRETENDED: u64 = 1 << 32;

    pub(crate) const fn new(id: u64) -> Self {
        Self(id)
    }

    /// The number that a shell gave it.
    #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
    pub(crate) const fn number(self) -> u64 {
        self.0
    }

    /// Whether this is the right half of the keyboard and not a pad.
    ///
    /// ```
    /// fn asks(pad: thrum::PadId) -> &'static str { if pad.is_keys() { "Enter" } else { "A" } }
    /// ```
    pub fn is_keys(self) -> bool {
        self == Self::KEYS
    }
}

/// One pad's state as a shell reads it, once a frame.
///
/// ```
/// let _ = thrum::__derive::PadReading::default();
/// ```
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadReading {
    /// Whether a pad is connected.
    ///
    /// ```
    /// assert!(!thrum::__derive::PadReading::default().connected);
    /// ```
    pub connected: bool,
    /// The held buttons, one bit each in the order `SOUTH, EAST, WEST, NORTH, LEFT_SHOULDER,
    /// RIGHT_SHOULDER, LEFT_TRIGGER, RIGHT_TRIGGER, START, SELECT, DPAD_UP, DPAD_DOWN, DPAD_LEFT,
    /// DPAD_RIGHT`. A trigger's bit is also set from its travel.
    ///
    /// ```
    /// assert_eq!(thrum::__derive::PadReading::default().buttons, 0);
    /// ```
    pub buttons: u16,
    /// `LEFT_STICK_X, LEFT_STICK_Y, RIGHT_STICK_X, RIGHT_STICK_Y` from −1 to 1, up and right positive,
    /// then `LEFT_TRIGGER, RIGHT_TRIGGER` from 0 to 1.
    ///
    /// ```
    /// assert_eq!(thrum::__derive::PadReading::default().axes, [0.0; 6]);
    /// ```
    pub axes: [f32; 6],
}

impl PadReading {
    pub(crate) fn held(&self, button: usize) -> bool {
        self.buttons & (1 << button) != 0
    }

    pub(crate) fn set(&mut self, button: usize, held: bool) {
        if held {
            self.buttons |= 1 << button;
        } else {
            self.buttons &= !(1 << button);
        }
    }

    /// Whether a stick or a trigger is past half its travel.
    pub(crate) fn pushed(&self) -> bool {
        self.axes.iter().any(|axis| axis.abs() > PRESS_TRAVEL)
    }

    /// This reading with some buttons let go.
    pub(crate) fn without(mut self, buttons: u16) -> Self {
        self.buttons &= !buttons;
        for (axis, button) in [(4, LEFT_TRIGGER_BUTTON), (5, RIGHT_TRIGGER_BUTTON)] {
            if buttons & (1 << button) != 0 {
                self.axes[axis] = 0.0;
            }
        }
        self
    }

    /// Add what another pad says, for a menu that every pad works.
    pub(crate) fn lay_over(&mut self, other: Self) {
        self.connected |= other.connected;
        self.buttons |= other.buttons;
        for (axis, value) in self.axes.iter_mut().zip(other.axes) {
            if value.abs() > axis.abs() {
                *axis = value;
            }
        }
    }

    /// Apply dead zones and derive the trigger buttons from their travel.
    pub(crate) fn conditioned(mut self) -> Self {
        for stick in [0, 2] {
            let [x, y] = [self.axes[stick], self.axes[stick + 1]].map(finite);
            let length = x.hypot(y);
            let scale = if length <= STICK_DEAD_ZONE {
                0.0
            } else {
                ((length - STICK_DEAD_ZONE) / (1.0 - STICK_DEAD_ZONE)).min(1.0) / length
            };
            self.axes[stick] = x * scale;
            self.axes[stick + 1] = y * scale;
        }
        for (axis, button) in [(4, LEFT_TRIGGER_BUTTON), (5, RIGHT_TRIGGER_BUTTON)] {
            let travel = finite(self.axes[axis]).clamp(0.0, 1.0);
            self.axes[axis] = if travel <= TRIGGER_DEAD_ZONE {
                0.0
            } else {
                travel
            };
            self.set(button, travel > PRESS_TRAVEL);
        }
        if !self.connected {
            return Self::default();
        }
        self
    }
}

fn finite(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

/// A focus move or choice a pad makes in a modal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PadIntent {
    Up,
    Down,
    Left,
    Right,
    Activate,
    Cancel,
}

impl PadIntent {
    pub(crate) fn key(self) -> Key {
        match self {
            Self::Up => Key::Up,
            Self::Down => Key::Down,
            Self::Left => Key::Left,
            Self::Right => Key::Right,
            Self::Activate => Key::Enter,
            Self::Cancel => Key::Escape,
        }
    }
}

/// The pad as the screen last read it.
#[derive(Default)]
pub(crate) struct PadState {
    /// The shell's last reading as it arrived, before dead zones.
    pub(crate) raw: PadReading,
    pub(crate) reading: PadReading,
    /// Integrated stick turns in degrees, one for each stick axis.
    pub(crate) turned: [f64; 4],
    stick_direction: Option<PadIntent>,
}

impl PadState {
    pub(crate) fn connected(&self) -> bool {
        self.reading.connected
    }

    pub(crate) fn axis(&self, axis: usize) -> f32 {
        self.reading.axes[axis]
    }

    pub(crate) fn dpad(&self) -> [f32; 2] {
        let held = |button: Pad| {
            f32::from(u8::from(
                self.reading.held(button.button().expect("button")),
            ))
        };
        [
            held(Pad::DPAD_RIGHT) - held(Pad::DPAD_LEFT),
            held(Pad::DPAD_UP) - held(Pad::DPAD_DOWN),
        ]
    }

    pub(crate) fn turn(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        for (axis, turned) in self.turned.iter_mut().enumerate() {
            *turned += f64::from(self.reading.axes[axis]) * STICK_LOOK_RATE * f64::from(dt);
        }
    }

    /// The left stick as a menu direction, held past half its travel.
    pub(crate) fn stick_direction(&mut self) -> (Option<PadIntent>, Option<PadIntent>) {
        let [x, y] = [self.reading.axes[0], self.reading.axes[1]];
        let now = if y.abs() >= x.abs() && y.abs() > PRESS_TRAVEL {
            Some(if y > 0.0 {
                PadIntent::Up
            } else {
                PadIntent::Down
            })
        } else if x.abs() > PRESS_TRAVEL {
            Some(if x > 0.0 {
                PadIntent::Right
            } else {
                PadIntent::Left
            })
        } else {
            None
        };
        let before = std::mem::replace(&mut self.stick_direction, now);
        if before == now {
            (None, None)
        } else {
            (before, now)
        }
    }

    /// Whether the reading moved a stick or a trigger past half its travel.
    pub(crate) fn pushed(&self) -> bool {
        self.reading.pushed()
    }
}

/// The intent a pad button gives a modal.
pub(crate) fn button_intent(button: usize) -> Option<PadIntent> {
    match BUTTONS[button].0 {
        "DPAD_UP" => Some(PadIntent::Up),
        "DPAD_DOWN" => Some(PadIntent::Down),
        "DPAD_LEFT" => Some(PadIntent::Left),
        "DPAD_RIGHT" => Some(PadIntent::Right),
        "SOUTH" => Some(PadIntent::Activate),
        "EAST" => Some(PadIntent::Cancel),
        _ => None,
    }
}

/// A rumble pulse a frame function sent to this screen's pad.
///
/// ```
/// fn felt(pulses: &[thrum::RumblePulse]) -> bool { pulses.iter().any(|p| p.strength > 0.5) }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RumblePulse {
    /// How strongly, from 0 to 1.
    ///
    /// ```
    /// fn strong(pulse: thrum::RumblePulse) -> bool { pulse.strength > 0.5 }
    /// ```
    pub strength: f32,
    /// For how many seconds.
    ///
    /// ```
    /// fn long(pulse: thrum::RumblePulse) -> bool { pulse.seconds > 0.5 }
    /// ```
    pub seconds: f32,
}

/// A player's own look settings for one `Heading` or `Aim`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct LookSetting {
    pub(crate) field: String,
    pub(crate) sensitivity: f64,
    pub(crate) invert_x: bool,
    #[serde(default)]
    pub(crate) invert_y: bool,
    /// The heading this setting continues from, in degrees, and the raw turn it was taken at.
    #[serde(skip)]
    pub(crate) base: Option<(f64, f64)>,
}

/// A player's bindings and look settings on this machine, kept across restarts.
#[derive(Default, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Remap {
    #[serde(default)]
    pub(crate) bindings: Vec<(String, Vec<String>)>,
    #[serde(default)]
    pub(crate) looks: Vec<LookSetting>,
    #[serde(skip)]
    pub(crate) changed: bool,
    #[serde(skip)]
    pub(crate) rumble: Vec<RumblePulse>,
}

impl Remap {
    pub(crate) fn is_plain(&self) -> bool {
        self.bindings.is_empty() && self.looks.is_empty()
    }

    /// The same controls for somebody else at this machine, whose pad shakes for them alone.
    pub(crate) fn shared(&self) -> Self {
        Self {
            bindings: self.bindings.clone(),
            looks: self.looks.clone(),
            ..Self::default()
        }
    }

    pub(crate) fn binding(&self, field: &str) -> Option<&[String]> {
        self.bindings
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, sources)| sources.as_slice())
    }

    pub(crate) fn look(&self, field: &str) -> Option<&LookSetting> {
        self.looks.iter().find(|look| look.field == field)
    }

    /// Give an action one source on a device, in place of those it has there. Where two people share
    /// the keyboard, by `halves`, the one at the other half keeps theirs.
    pub(crate) fn bind(
        &mut self,
        key: String,
        field: &FieldBinding,
        (device, source): (Device, String),
        halves: bool,
    ) {
        let theirs = |other: &str| halves && device == Device::Keys && side(other) != side(&source);
        let current: Vec<String> = self.binding(&key).map_or_else(
            || field.bindings.iter().map(ToString::to_string).collect(),
            <[String]>::to_vec,
        );
        let mut next: Vec<String> = current
            .into_iter()
            .filter(|other| {
                source_device(other) != Some(device)
                    || theirs(other)
                    // Keys for a zoom are beside the wheel, which has nothing better to do.
                    || other == super::zoom::WHEEL
            })
            .collect();
        next.push(source);
        if self.binding(&key) == Some(next.as_slice()) {
            return;
        }
        self.bindings.retain(|(name, _)| *name != key);
        self.bindings.push((key, next));
        self.changed = true;
    }

    /// Go back to the game's own bindings and looks.
    pub(crate) fn reset(&mut self) {
        if !self.is_plain() {
            self.bindings.clear();
            self.looks.clear();
            self.changed = true;
        }
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    pub(crate) fn decode(bytes: &[u8]) -> Result<Self> {
        let mut remap: Self = serde_json::from_slice(bytes)
            .map_err(|error| Error::invalid("bindings", error.to_string()))?;
        remap
            .looks
            .retain(|look| look.sensitivity.is_finite() && look.sensitivity > 0.0);
        Ok(remap)
    }
}

/// The key naming one field of an action map in the remap table.
pub(crate) fn field_key(map: &str, field: &str) -> String {
    format!("{map}.{field}")
}

/// One bound field of an action map, as the derive declares it.
///
/// ```
/// use thrum::{Button, LocalActions, __derive::ScreenActions};
/// #[derive(LocalActions)] struct Menu { #[bind(Key::Escape)] close: Button }
/// assert_eq!(Menu::FIELDS[0].name, "close");
/// ```
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct FieldBinding {
    /// The field's name.
    ///
    /// ```
    /// fn name(field: &thrum::__derive::FieldBinding) -> &'static str { field.name }
    /// ```
    pub name: &'static str,
    /// The field's offset in the map.
    ///
    /// ```
    /// fn offset(field: &thrum::__derive::FieldBinding) -> usize { field.offset }
    /// ```
    pub offset: usize,
    /// The bindings the map authored.
    ///
    /// ```
    /// fn bindings(field: &thrum::__derive::FieldBinding) -> &'static [&'static str] { field.bindings }
    /// ```
    pub bindings: &'static [&'static str],
    /// The pitch limits of an `Aim` field.
    ///
    /// ```
    /// fn aims(field: &thrum::__derive::FieldBinding) -> bool { field.aim.is_some() }
    /// ```
    pub aim: Option<AimLimits>,
    /// How far a `Zoom` field goes out and in.
    ///
    /// ```
    /// fn zooms(field: &thrum::__derive::FieldBinding) -> bool { field.zoom.is_some() }
    /// ```
    pub zoom: Option<crate::input::zoom::ZoomLimits>,
    /// What kind of action it is, as `BoundField::KIND`.
    ///
    /// ```
    /// fn turns(field: &thrum::__derive::FieldBinding) -> bool { field.kind == 8 }
    /// ```
    pub kind: u8,
    /// What a player reads for it.
    ///
    /// ```
    /// use thrum::{Button, LocalActions, __derive::ScreenActions};
    /// #[derive(LocalActions)] struct Menu { #[bind(Key::Escape)] go_back: Button }
    /// assert_eq!(Menu::FIELDS[0].label, "Go back");
    /// ```
    pub label: &'static str,
    /// Whether it is a button that does its work for as long as it is held.
    ///
    /// ```
    /// use thrum::{Button, LocalActions, __derive::ScreenActions};
    /// #[derive(LocalActions)] struct Eyes { #[bind(Key::Z)] #[hold] squint: Button }
    /// assert!(Eyes::FIELDS[0].holds);
    /// ```
    pub holds: bool,
}

impl FieldBinding {
    /// Whether it is a look, whose sensitivity and direction are the player's.
    pub(crate) const fn turns(&self) -> bool {
        self.kind & (8 | 16) != 0
    }
}

/// The field an action names.
pub(crate) fn field_of<A: ScreenActions, T>(action: Action<A, T>) -> Option<&'static FieldBinding> {
    let mut map = A::default();
    let base = std::ptr::from_ref(&map).addr();
    let at = std::ptr::from_mut((action.get_mut)(&mut map)).addr();
    let offset = at.checked_sub(base)?;
    A::FIELDS.iter().find(|field| field.offset == offset)
}

/// A player's bindings on this screen: what remaps an action, what a prompt shows, and how a look turns.
///
/// A remap screen listens for the next key or pad button and binds it. The bindings and the look
/// settings are this machine's, kept across a restart with its settings, and never travel.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Actions)]
/// pub struct Walk {
///     #[bind(Key::Space, Pad::SOUTH)] pub jump: Button,
///     #[bind(Mouse::look_x(), Pad::RIGHT_STICK_X)] pub look: Heading,
/// }
/// fn remap(mut bindings: Bindings<'_>) {
///     if let Some(input) = bindings.listen() { bindings.rebind(Walk::JUMP, input); }
///     bindings.sensitivity(Walk::LOOK, 1.4);
///     bindings.invert_x(Walk::LOOK, true);
/// }
/// ```
pub struct Bindings<'a> {
    input: &'a ScreenInput,
    halves: bool,
}

impl Bindings<'_> {
    /// The key or pad button the player pressed in this frame, for a remap screen that is listening.
    ///
    /// ```
    /// fn heard(mut bindings: thrum::Bindings) -> Option<thrum::Binding> { bindings.listen() }
    /// ```
    pub fn listen(&mut self) -> Option<Binding> {
        self.input.pressed_this_frame()
    }

    /// Bind an action to a key or a pad button in place of its bindings from the same device.
    ///
    /// An `Aim` takes `Pad::LEFT_STICK` or `Pad::RIGHT_STICK`, and keeps its bindings for any other input.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Key::Space, Pad::SOUTH)] pub jump: Button }
    /// fn remap(mut bindings: Bindings) { bindings.rebind(Walk::JUMP, Pad::NORTH); }
    /// ```
    pub fn rebind<A: ScreenActions, T>(&mut self, action: Action<A, T>, input: impl Into<Binding>) {
        let input = input.into();
        let Some(field) = field_of(action) else {
            return;
        };
        // Only a stick can stand in for an aim's devices; a key would leave it with nothing to turn it.
        // Nor does a key or a button make a zoom go both ways.
        if field.zoom.is_some() {
            return;
        }
        if field.aim.is_some() && !matches!(input, Binding::Pad(Pad::LEFT_STICK | Pad::RIGHT_STICK))
        {
            return;
        }
        let key = field_key(crate::names::type_name::<A>(), field.name);
        let mut remap = self.input.remap.borrow_mut();
        remap.bind(key, field, (input.device(), input.source()), self.halves);
    }

    /// Return every action and look setting to the game's defaults.
    ///
    /// ```
    /// fn defaults(mut bindings: thrum::Bindings) { bindings.reset(); }
    /// ```
    pub fn reset(&mut self) {
        self.input.remap.borrow_mut().reset();
    }

    /// The key or pad button an action shows in a prompt, for the device the player last used.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Key::Space, Pad::SOUTH)] pub jump: Button }
    /// fn hint(bindings: Bindings) -> String { bindings.prompt(Walk::JUMP) }
    /// ```
    #[must_use]
    pub fn prompt<A: ScreenActions, T>(&self, action: Action<A, T>) -> String {
        self.input.prompt(action).0
    }

    /// Scale how far a look action turns for the same movement of the mouse, a stick or a drag.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Mouse::look_x())] pub look: Heading }
    /// fn faster(mut bindings: Bindings) { bindings.sensitivity(Walk::LOOK, 1.4); }
    /// ```
    pub fn sensitivity<A: ScreenActions, T: Look>(&mut self, action: Action<A, T>, scale: f32) {
        if !scale.is_finite() || scale <= 0.0 {
            return;
        }
        self.look(action, |look| look.sensitivity = f64::from(scale));
    }

    /// Turn a look action the other way for the same movement.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Mouse::look_x())] pub look: Heading }
    /// fn inverted(mut bindings: Bindings) { bindings.invert_x(Walk::LOOK, true); }
    /// ```
    pub fn invert_x<A: ScreenActions, T: Look>(&mut self, action: Action<A, T>, inverted: bool) {
        self.look(action, |look| look.invert_x = inverted);
    }

    /// Look down for a push up, and up for a push down.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Mouse::look(), Pad::RIGHT_STICK)] pub look: Aim }
    /// fn inverted(mut bindings: Bindings) { bindings.invert_y(Walk::LOOK, true); }
    /// ```
    pub fn invert_y<A: ScreenActions>(&mut self, action: Action<A, Aim>, inverted: bool) {
        self.look(action, |look| look.invert_y = inverted);
    }

    /// The look action's sensitivity, 1 unless the player changed it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Mouse::look_x())] pub look: Heading }
    /// fn scale(bindings: Bindings) -> f32 { bindings.sensitivity_of(Walk::LOOK) }
    /// ```
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "sensitivity is set from an f32 and kept as f64 only for integration"
    )]
    pub fn sensitivity_of<A: ScreenActions, T: Look>(&self, action: Action<A, T>) -> f32 {
        self.setting(action)
            .map_or(1.0, |look| look.sensitivity as f32)
    }

    /// Whether the look action turns the other way.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Mouse::look_x())] pub look: Heading }
    /// fn inverted(bindings: Bindings) -> bool { bindings.inverted_x(Walk::LOOK) }
    /// ```
    #[must_use]
    pub fn inverted_x<A: ScreenActions, T: Look>(&self, action: Action<A, T>) -> bool {
        self.setting(action).is_some_and(|look| look.invert_x)
    }

    /// Whether the look action's pitch is turned the other way.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Actions)] pub struct Walk { #[bind(Mouse::look(), Pad::RIGHT_STICK)] pub look: Aim }
    /// fn inverted(bindings: Bindings) -> bool { bindings.inverted_y(Walk::LOOK) }
    /// ```
    #[must_use]
    pub fn inverted_y<A: ScreenActions>(&self, action: Action<A, Aim>) -> bool {
        self.setting(action).is_some_and(|look| look.invert_y)
    }

    fn setting<A: ScreenActions, T: Look>(&self, action: Action<A, T>) -> Option<LookSetting> {
        let field = field_of(action)?;
        self.input
            .remap
            .borrow()
            .look(&field_key(crate::names::type_name::<A>(), field.name))
            .cloned()
    }

    fn look<A: ScreenActions, T: Look>(
        &mut self,
        action: Action<A, T>,
        edit: impl FnOnce(&mut LookSetting),
    ) {
        if let Some(field) = field_of(action) {
            let key = field_key(crate::names::type_name::<A>(), field.name);
            self.input.set_look(&key, field.bindings, edit);
        }
    }
}

impl ScreenInput {
    /// Change how one look turns for this player.
    pub(crate) fn set_look(
        &self,
        key: &str,
        bindings: &[&str],
        edit: impl FnOnce(&mut LookSetting),
    ) {
        // Continue from the heading the player sees now, so a change turns only what moves after it.
        let (now, raw) = self.heading_parts(key, bindings);
        let mut remap = self.remap.borrow_mut();
        let mut look = remap.look(key).cloned().unwrap_or(LookSetting {
            field: key.to_owned(),
            sensitivity: 1.0,
            invert_x: false,
            invert_y: false,
            base: None,
        });
        let before = look.clone();
        edit(&mut look);
        if look == before && look.base.is_some() {
            return;
        }
        look.base = Some((now, raw));
        remap.looks.retain(|other| other.field != key);
        remap.looks.push(look);
        remap.changed = true;
    }
}

impl FrameArgument for Bindings<'_> {
    type Scratch = ();
    type Item<'a> = Bindings<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Bindings<'a>> {
        Ok(Bindings {
            input: context.input,
            halves: context.seats.seating.halves(),
        })
    }
}

/// Rumble on a player's pad. A pulse is nothing where no pad is connected.
///
/// ```
/// fn landed(mut rumble: thrum::Rumble) { rumble.pulse(0.6, 0.15); }
/// ```
pub struct Rumble<'a> {
    input: &'a ScreenInput,
    first: crate::Player,
    /// Whose pad it is, or nobody who plays at this machine.
    of: Option<&'a ScreenInput>,
}

impl Rumble<'_> {
    /// The rumble of one player's pad, for a picture that several people share. For somebody who
    /// plays at another machine it does nothing.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Event)] struct Hit { player: Player }
    /// fn hits(hits: Events<Hit>, mut rumble: Rumble) {
    ///     for hit in hits.read() { rumble.of(hit.player).pulse(0.8, 0.2); }
    /// }
    /// ```
    #[must_use]
    pub fn of(&mut self, player: crate::Player) -> Rumble<'_> {
        Rumble {
            of: self.input.hands_of(self.first, player),
            ..*self
        }
    }

    /// Send a pulse of a strength from 0 to 1 for some seconds to the pad.
    ///
    /// ```
    /// fn bump(mut rumble: thrum::Rumble) { rumble.pulse(0.6, 0.15); }
    /// ```
    pub fn pulse(&mut self, strength: f32, seconds: f32) {
        let Some(input) = self.of else { return };
        if !input.pad.connected()
            || !strength.is_finite()
            || !seconds.is_finite()
            || strength <= 0.0
            || seconds <= 0.0
        {
            return;
        }
        input.remap.borrow_mut().rumble.push(RumblePulse {
            strength: strength.min(1.0),
            seconds: seconds.min(5.0),
        });
    }

    /// Whether the player's pad will feel a pulse.
    ///
    /// ```
    /// fn felt(rumble: thrum::Rumble) -> bool { rumble.connected() }
    /// ```
    #[must_use]
    pub fn connected(&self) -> bool {
        self.of.is_some_and(|input| input.pad.connected())
    }
}

impl FrameArgument for Rumble<'_> {
    type Scratch = ();
    type Item<'a> = Rumble<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Rumble<'a>> {
        Ok(Rumble {
            input: context.input,
            first: context.player,
            of: Some(context.input),
        })
    }
}

#[cfg(all(
    feature = "dev",
    feature = "ui",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
pub(crate) fn clear_pulses(remap: &RefCell<Remap>) {
    remap.borrow_mut().rumble.clear();
}

/// Take the rumble pulses sent since the last call.
pub(crate) fn take_rumble(remap: &RefCell<Remap>) -> Vec<RumblePulse> {
    std::mem::take(&mut remap.borrow_mut().rumble)
}

#[cfg(test)]
mod tests {
    use super::{Key, Pad};
    use crate::frame::{
        input::{axis_keys, stick_keys},
        touch::{is_touch_call, parse_button_label},
    };

    /// The derive refuses a source that is not in its table, so the table holds what the screen reads: no
    /// more, and for the keys and pad controls no less.
    #[test]
    fn the_sources_a_binding_can_name_are_the_ones_the_screen_reads() {
        let families: &[(&str, &[&str])] = &thrum_derive::input_sources!();
        for &(family, names) in families {
            for &name in names {
                let source = format!("{family}::{name}");
                let known = match family {
                    "Key" => Key::named(name).is_some(),
                    "Pad" => Pad::parse(&source).is_some(),
                    "Keys" => axis_keys(&source).is_some() || stick_keys(&source).is_some(),
                    "Mouse" | "Pointer" => [
                        "LEFT",
                        "RIGHT",
                        "MIDDLE",
                        "WHEEL_UP",
                        "WHEEL_DOWN",
                        "look_x()",
                        "look()",
                        "wheel()",
                        "LOOK",
                    ]
                    .contains(&name),
                    "Touch" => {
                        parse_button_label(&source).is_some()
                            || name
                                .split_once('(')
                                .is_some_and(|(call, _)| is_touch_call(&source, call))
                    }
                    _ => false,
                };
                assert!(known, "{source}");
            }
            let count = names.len();
            match family {
                "Key" => assert_eq!(count, Key::COUNT),
                "Pad" => assert_eq!(count, Pad::ALL.len()),
                _ => {}
            }
        }
    }
}
