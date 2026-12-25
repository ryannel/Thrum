use std::ops::Deref;

use crate::{Aim, Angle, Axis, Button, Heading, Num, Pull, Stick};

use super::{
    EventCursor, FrameArgument, FrameContext, MakeValue,
    actions::ActionMap,
    aim::{Aims, LookSource},
};

/// The action maps driven by a screen's devices.
///
/// ```
/// const SHOP: thrum::InputContext = thrum::InputContext::new("shop");
/// assert_ne!(SHOP, thrum::InputContext::PLAY);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputContext(pub(crate) &'static str);

impl InputContext {
    /// The initial context for a shared action map.
    ///
    /// ```
    /// assert_eq!(thrum::InputContext::default(), thrum::InputContext::PLAY);
    /// ```
    pub const PLAY: Self = Self::new("play");

    pub(crate) const MODAL: Self = Self::new("thrum:modal");

    /// Name a context.
    ///
    /// ```
    /// const DIALOGUE: thrum::InputContext = thrum::InputContext::new("dialogue");
    /// ```
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }
}

impl Default for InputContext {
    fn default() -> Self {
        Self::PLAY
    }
}

macro_rules! keys {
    ($($name:ident),+ $(,)?) => {
        /// A physical key used by the local screen.
        ///
        /// ```
        /// let pause = thrum::Key::Escape;
        /// ```
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum Key {
            $(
                #[doc = concat!("The ", stringify!($name), " input.")]
                #[doc = concat!("```\nlet input = thrum::Key::", stringify!($name), ";\n```")]
                $name,
            )+
        }

        impl Key {
            pub(crate) const COUNT: usize = 0 $(+ { let _ = stringify!($name); 1 })+;
            const ALL: [Self; Self::COUNT] = [$(Self::$name),+];

            /// Its name, as a binding writes it after `Key::`.
            pub(crate) const fn name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name),)+ }
            }

            #[cfg(all(feature = "play", target_os = "macos"))]
            pub(crate) fn names() -> impl Iterator<Item = &'static str> {
                [$(stringify!($name)),+].into_iter()
            }

            /// Whether it is a button of the mouse.
            pub(crate) const fn is_mouse(self) -> bool {
                matches!(self, Self::MouseLeft | Self::MouseRight | Self::MouseMiddle)
            }

            /// Whether it is a notch of the mouse's wheel, which is never held.
            pub(crate) const fn is_wheel(self) -> bool {
                matches!(self, Self::WheelUp | Self::WheelDown)
            }

            pub(crate) fn from_index(index: usize) -> Option<Self> {
                Self::ALL.get(index).copied()
            }

            pub(crate) fn named(name: &str) -> Option<Self> {
                match name {
                    $(stringify!($name) => Some(Self::$name),)+
                    "ArrowLeft" => Some(Self::Left),
                    "ArrowRight" => Some(Self::Right),
                    "ArrowUp" => Some(Self::Up),
                    "ArrowDown" => Some(Self::Down),
                    _ => None,
                }
            }
        }
    };
}

keys!(
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Left,
    Right,
    Up,
    Down,
    Escape,
    Space,
    Enter,
    Tab,
    MouseLeft,
    MouseRight,
    MouseMiddle,
    WheelUp,
    WheelDown,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Shift,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Digit0
);

#[expect(
    clippy::struct_excessive_bools,
    reason = "each says one thing about the button, and they change apart"
)]
#[derive(Clone, Copy, Default)]
struct KeyState {
    held: bool,
    epoch: u64,
    shared: bool,
    frames: usize,
    context_frames: usize,
    shared_frames: usize,
    ticks: usize,
    released: bool,
    /// Whether its last press put it on, for a player who presses once in place of holding.
    latched: bool,
}

impl KeyState {
    /// This key together with the same one of somebody else.
    fn with(mut self, other: Self) -> Self {
        self.held |= other.held;
        self.frames = self.frames.saturating_add(other.frames);
        self.ticks = self.ticks.saturating_add(other.ticks);
        self.released |= other.released;
        self.latched |= other.latched;
        self
    }
}

/// A captured pointer's transition requested by the active context.
///
/// ```
/// let request = thrum::PointerCapture::Release;
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerCapture {
    /// Capture on the next gesture if the platform needs one.
    ///
    /// ```
    /// let request = thrum::PointerCapture::Acquire;
    /// ```
    Acquire,
    /// Return the pointer to ordinary movement.
    ///
    /// ```
    /// let request = thrum::PointerCapture::Release;
    /// ```
    Release,
}

/// The keys and pad buttons that the last picture's local actions read, for what explains a press.
#[cfg(feature = "dev")]
#[derive(Default)]
pub(crate) struct ScreenReads {
    keys: std::cell::Cell<u128>,
    buttons: std::cell::Cell<u16>,
}

#[cfg(feature = "dev")]
const _: () = assert!(Key::COUNT <= 128, "one bit for each key");

#[cfg(feature = "dev")]
impl ScreenReads {
    pub(crate) fn clear(&self) {
        self.keys.set(0);
        self.buttons.set(0);
    }

    fn note_key(&self, key: Key) {
        self.keys.set(self.keys.get() | 1 << key as usize);
    }

    /// A pad control read as a button, an axis or a stick.
    fn note_pad(&self, pad: super::pad::Pad) {
        for (bit, button) in super::pad::BUTTONS.into_iter().enumerate() {
            let part = match pad.name() {
                "DPAD" => button.name().starts_with("DPAD"),
                "DPAD_X" => matches!(button.name(), "DPAD_LEFT" | "DPAD_RIGHT"),
                "DPAD_Y" => matches!(button.name(), "DPAD_UP" | "DPAD_DOWN"),
                _ => button == pad,
            };
            self.buttons
                .set(self.buttons.get() | u16::from(part) << bit);
        }
    }

    /// Whether a local action read this key.
    pub(crate) fn key(&self, name: &str) -> bool {
        Key::named(name).is_some_and(|key| self.keys.get() & 1 << key as usize != 0)
    }

    /// Whether a local action read one of these pad buttons, a bit for each.
    pub(crate) fn buttons(&self, pressed: u16) -> bool {
        self.buttons.get() & pressed != 0
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "pause, capture and the player's own release of the pointer change independently"
)]
pub(crate) struct ScreenInput {
    keys: [KeyState; Key::COUNT],
    pad_buttons: [KeyState; super::pad::BUTTONS.len()],
    pub(crate) pad: super::pad::PadState,
    pub(crate) device: super::pad::Device,
    pub(crate) remap: std::cell::RefCell<super::pad::Remap>,
    /// Mouse and touch look in degrees, unwrapped, for headings with their own settings.
    look_raw: f64,
    pub(crate) aims: Aims,
    pub(crate) zooms: super::zoom::Zooms,
    /// Every action map the game reads, for the menu that lists them.
    pub(crate) maps: Vec<ActionMap>,
    /// Whether the player presses once where the game's own way is to hold.
    pub(crate) press_once: bool,
    pub(crate) touch: super::touch::TouchState,
    pub(crate) physical: bool,
    /// Where the scene has every player start to look.
    first_look: Option<FirstLook>,
    /// How far a [`Heading`] of a map stands from what its devices have turned, in degrees.
    turned_headings: Vec<(&'static str, &'static str, f64)>,
    /// Whether the scene has turned a look, which rules hear of though nobody touched a device yet.
    pub(crate) aimed: bool,
    /// Whether the camera has the view for a while, and no hand turns a look.
    pub(crate) looks_held: bool,
    pub(crate) context: InputContext,
    epoch: u64,
    paused: bool,
    captured: bool,
    /// Whether Escape gave the pointer back while an aim held it, until a click takes it again.
    freed: bool,
    /// Whether the player took the pointer back since the last picture while the game wanted it: a
    /// browser does so on Escape and does not say which key it was.
    pub(crate) let_go: bool,
    heading: Angle,
    pub(crate) position: [f32; 2],
    #[cfg(feature = "dev")]
    pub(crate) reads: ScreenReads,
    /// The hands of everybody else who shares this picture, in the order they sat down. What this
    /// screen does to its own devices, such as opening a menu over play, it does to theirs.
    pub(crate) friends: Vec<Friend>,
}

/// Where a scene has its players start to look: how far to the left and up, in degrees.
#[derive(Clone, Copy)]
pub(crate) struct FirstLook {
    pub(crate) look: super::aim::LiveLook,
    pub(crate) degrees: [f32; 2],
}

/// Somebody else who plays in this picture, with devices of their own.
pub(crate) struct Friend {
    pub(crate) player: crate::Player,
    pub(crate) input: ScreenInput,
}

/// The buttons of one person with what went down or up since the last picture.
pub(crate) struct Pressed {
    keys: [KeyState; Key::COUNT],
    pad_buttons: [KeyState; super::pad::BUTTONS.len()],
    touch: (
        Vec<super::touch::TouchButtonState>,
        super::touch::TouchButtonState,
    ),
    let_go: bool,
}

impl Default for ScreenInput {
    fn default() -> Self {
        Self {
            keys: [KeyState::default(); Key::COUNT],
            pad_buttons: [KeyState::default(); super::pad::BUTTONS.len()],
            pad: super::pad::PadState::default(),
            device: if cfg!(target_os = "ios") {
                super::pad::Device::Touch
            } else {
                super::pad::Device::Keys
            },
            remap: std::cell::RefCell::default(),
            look_raw: 0.0,
            aims: Aims::default(),
            zooms: super::zoom::Zooms::default(),
            maps: Vec::new(),
            press_once: false,
            touch: super::touch::TouchState::default(),
            physical: false,
            first_look: None,
            turned_headings: Vec::new(),
            aimed: false,
            looks_held: false,
            context: InputContext::PLAY,
            epoch: 0,
            paused: false,
            captured: false,
            freed: false,
            let_go: false,
            heading: Angle::ZERO,
            position: [0.0; 2],
            #[cfg(feature = "dev")]
            reads: ScreenReads::default(),
            friends: Vec::new(),
        }
    }
}

impl ScreenInput {
    /// New hands for somebody who sits down at this screen.
    pub(crate) fn for_a_friend(&self) -> Self {
        let mut hands = Self {
            context: self.context,
            paused: self.paused,
            aims: self.aims.at_rest(),
            zooms: self.zooms.at_rest(),
            remap: std::cell::RefCell::new(self.remap.borrow().shared()),
            press_once: self.press_once,
            ..Self::default()
        };
        hands.look_first(self.first_look);
        hands
    }

    /// A scene begins, and says where its players start to look or nothing of it.
    pub(crate) fn begin_scene(&mut self, first_look: Option<FirstLook>) {
        self.looks_held = false;
        self.look_first(first_look);
        for friend in &mut self.friends {
            friend.input.look_first(first_look);
        }
    }

    /// Whether a camera shows something else, so that no hand here turns a look.
    pub(crate) fn hold_looks(&mut self, held: bool) {
        self.looks_held = held;
        for friend in &mut self.friends {
            friend.input.looks_held = held;
        }
    }

    fn look_first(&mut self, first_look: Option<FirstLook>) {
        self.first_look = first_look;
        let Some(FirstLook { look, degrees }) = first_look else {
            return;
        };
        self.aimed = true;
        if self.aims.begin(look.map, look.field, degrees) {
            return;
        }
        // A heading is counted by everything that turns it, so it keeps how far it is from there.
        let now = look.on_device(self).yaw.signed_turns().float();
        let left = f64::from(degrees[0]) - f64::from(now) * 360.0;
        let known = self.turned_headings.iter_mut();
        let known = known
            .into_iter()
            .find(|(map, field, _)| (*map, *field) == (look.map, look.field));
        match known {
            Some((_, _, right)) => *right -= left,
            None => self.turned_headings.push((look.map, look.field, -left)),
        }
    }

    /// Go on looking where the last build's player looked. Their devices say nothing until touched.
    #[cfg(all(
        feature = "dev",
        feature = "play",
        any(target_os = "macos", target_arch = "wasm32")
    ))]
    pub(crate) fn carry_looks(&mut self, from: &Self) {
        self.aims.carry_on(&from.aims);
        self.zooms.carry_on(&from.zooms);
        self.turned_headings.clone_from(&from.turned_headings);
        (self.look_raw, self.heading) = (from.look_raw, from.heading);
        self.aimed = false;
    }

    /// The devices of the first person here, or of a friend by their place in the list of people.
    pub(crate) fn at(&mut self, place: usize) -> &mut Self {
        match place.checked_sub(1) {
            None => self,
            Some(friend) => &mut self.friends[friend].input,
        }
    }

    /// The first person goes home, and the next has this screen: its mouse, its touches and the
    /// controls that this machine keeps.
    pub(crate) fn pass_on(&mut self) -> crate::Player {
        let mut next = self.friends.remove(0);
        next.input.friends = std::mem::take(&mut self.friends);
        std::mem::swap(&mut next.input.remap, &mut self.remap);
        std::mem::swap(&mut next.input.touch, &mut self.touch);
        std::mem::swap(&mut next.input.maps, &mut self.maps);
        next.input.position = self.position;
        (next.input.captured, next.input.freed) = (self.captured, self.freed);
        *self = next.input;
        next.player
    }

    /// The devices of somebody who plays in this picture. `first` has the screen's own.
    pub(crate) fn hands_of(&self, first: crate::Player, player: crate::Player) -> Option<&Self> {
        if player == first {
            return Some(self);
        }
        let friend = self.friends.iter().find(|friend| friend.player == player);
        friend.map(|friend| &friend.input)
    }

    /// Whether the devices of anybody who plays in this picture have something to say. They have
    /// not yet in a build that a saved edit has just made.
    pub(crate) fn anybody_played(&self) -> bool {
        self.speaks() || self.friends.iter().any(|friend| friend.input.speaks())
    }

    /// Whether this person's devices have anything to say to the rules.
    pub(crate) const fn speaks(&self) -> bool {
        self.physical || self.aimed
    }

    pub(crate) fn key(&mut self, key: Key, pressed: bool) -> bool {
        self.physical = true;
        if pressed {
            self.device = super::pad::Device::Keys;
            // The click that takes the pointer back is not also a shot. A browser frees and takes
            // the pointer itself.
            if self.freed && key.is_mouse() {
                self.freed = false;
                return false;
            }
            self.freed |= key == Key::Escape
                && self.captured
                && self.aim_holds_mouse()
                && !cfg!(target_arch = "wasm32");
        }
        let accepts_press = self.accepts_play_presses();
        transition(
            &mut self.keys[key as usize],
            pressed,
            self.epoch,
            accepts_press,
        )
    }

    /// Take a shell's reading of the pad. Returns the menu intents its new presses and releases make.
    pub(crate) fn pad(
        &mut self,
        reading: super::pad::PadReading,
    ) -> smallvec::SmallVec<[(super::pad::PadIntent, bool); 4]> {
        self.pad.raw = reading;
        let reading = reading.conditioned();
        let before = self.pad.reading;
        self.pad.reading = reading;
        let mut intents = smallvec::SmallVec::new();
        let accepts_press = self.accepts_play_presses();
        let mut pressed = false;
        for (button, entry) in self.pad_buttons.iter_mut().enumerate() {
            let held = reading.held(button);
            if held != before.held(button) {
                self.physical = true;
                let down = transition(entry, held, self.epoch, accepts_press);
                pressed |= down;
                if let Some(intent) = super::pad::button_intent(button) {
                    intents.push((intent, held));
                }
            }
        }
        let (released, now) = self.pad.stick_direction();
        if let Some(intent) = released {
            intents.push((intent, false));
        }
        if let Some(intent) = now {
            intents.push((intent, true));
        }
        // Any change of a connected pad is player input; only a press or a full push switches
        // the device, so a drifting stick inside its dead zone does not take the prompts.
        if reading != before {
            self.physical = true;
        }
        if pressed || (self.pad.pushed() && reading != before) {
            self.device = super::pad::Device::Pad;
        }
        intents
    }

    /// Turn the look of each stick for the frame's elapsed time.
    pub(crate) fn turn_sticks(&mut self, dt: f32) {
        if !self.looks_held {
            self.pad.turn(dt);
            self.aims.turn_sticks(
                &self.pad.reading.axes,
                dt,
                self.context,
                &self.remap.borrow(),
            );
        }
        self.hold_zooms(dt);
        for friend in &mut self.friends {
            friend.input.turn_sticks(dt);
        }
    }

    /// Whether a key is down, and was pressed in the context the screen is in now.
    pub(super) fn holds(&self, key: Key) -> bool {
        let state = self.keys[key as usize];
        state.held && state.epoch == self.epoch
    }

    /// Whether an aim in the active context turns with the mouse, from its raw movement.
    pub(crate) fn aim_holds_mouse(&self) -> bool {
        self.aims.holds_mouse(self.context, &self.remap.borrow())
    }

    /// Whether anybody at this screen pressed this key since the last picture, whatever the context
    /// is.
    pub(crate) fn went_down(&self, key: Key) -> bool {
        #[cfg(feature = "dev")]
        self.reads.note_key(key);
        self.everybody()
            .any(|one| one.keys[key as usize].frames != 0)
    }

    /// As [`Self::went_down`], for a button of the pad.
    pub(crate) fn pad_went_down(&self, pad: super::pad::Pad) -> bool {
        #[cfg(feature = "dev")]
        self.reads.note_pad(pad);
        pad.button().is_some_and(|button| {
            self.everybody()
                .any(|one| one.pad_buttons[button].frames != 0)
        })
    }

    /// The key or pad button that anybody at this screen newly pressed in this frame.
    pub(crate) fn pressed_this_frame(&self) -> Option<super::pad::Binding> {
        self.everybody().find_map(Self::own_press)
    }

    fn own_press(&self) -> Option<super::pad::Binding> {
        let pad = self
            .pad_buttons
            .iter()
            .position(|state| state.frames != 0)
            .map(|button| super::pad::Binding::Pad(super::pad::BUTTONS[button]));
        let key = || {
            self.keys
                .iter()
                .position(|state| state.frames != 0)
                .and_then(Key::from_index)
                .map(super::pad::Binding::Key)
        };
        match self.device {
            super::pad::Device::Pad => pad.or_else(key),
            _ => key().or(pad),
        }
    }

    /// The prompt text for an action, the device it is for, and the pad control it names.
    pub(crate) fn prompt_glyph<A: ScreenActions, T>(
        &self,
        action: crate::Action<A, T>,
    ) -> (String, super::pad::Device, Option<super::pad::Pad>) {
        let device = self.device;
        let Some(field) = super::pad::field_of(action) else {
            return (String::new(), device, None);
        };
        let key = super::pad::field_key(crate::names::type_name::<A>(), field.name);
        let remap = self.remap.borrow();
        let owned: Vec<&str>;
        let sources: &[&str] = if let Some(sources) = remap.binding(&key) {
            owned = sources.iter().map(String::as_str).collect();
            &owned
        } else {
            field.bindings
        };
        let source = sources
            .iter()
            .find(|source| super::pad::source_device(source) == Some(device))
            .or_else(|| sources.first());
        let Some(source) = source else {
            return (String::new(), device, None);
        };
        let shown = super::pad::source_device(source).unwrap_or(device);
        (
            super::pad::source_label(source).unwrap_or_default(),
            shown,
            super::pad::Pad::parse(source),
        )
    }

    /// The prompt text for an action, and the device it is for.
    pub(crate) fn prompt<A: ScreenActions, T>(
        &self,
        action: crate::Action<A, T>,
    ) -> (String, super::pad::Device) {
        let (label, device, _) = self.prompt_glyph(action);
        (label, device)
    }

    /// A heading's value in degrees under its look setting, and the raw turn it reads.
    pub(crate) fn heading_parts(&self, field: &str, bindings: &[&str]) -> (f64, f64) {
        let (mouse, axes) = look_sources(bindings);
        let raw = self.raw_look(mouse, axes);
        let remap = self.remap.borrow();
        let degrees = match remap.look(field) {
            Some(look) => look_degrees(look, raw),
            None if axes == 0 && mouse => f64::from(self.heading.turns_f32()) * 360.0,
            None => raw,
        };
        (degrees, raw)
    }

    fn raw_look(&self, mouse: bool, axes: u8) -> f64 {
        let mut raw = if mouse { self.look_raw } else { 0.0 };
        for (axis, turned) in self.pad.turned.iter().enumerate() {
            if axes & (1 << axis) != 0 {
                raw += turned;
            }
        }
        raw
    }

    pub(crate) fn context(&mut self, context: InputContext) {
        if self.context != context {
            self.epoch = self.epoch.wrapping_add(1);
            // A menu that Escape opened gives the pointer back to the view when it closes.
            self.freed = false;
            self.context = context;
            for key in self.keys.iter_mut().chain(&mut self.pad_buttons) {
                key.context_frames = 0;
                key.shared_frames = 0;
                key.ticks = 0;
            }
            self.touch.context_changed();
        }
        for friend in &mut self.friends {
            friend.input.context(context);
        }
    }

    pub(crate) fn binding_epoch(&self, context: Option<InputContext>) -> Option<u64> {
        match context {
            None => Some(0),
            Some(context) if context == self.context => Some(self.epoch),
            Some(_) => None,
        }
    }

    pub(crate) const fn accepts_play_presses(&self) -> bool {
        !self.paused
    }

    pub(crate) fn paused(&mut self, paused: bool) {
        self.paused = paused;
        for friend in &mut self.friends {
            friend.input.paused(paused);
        }
    }

    /// The hands of everybody in this picture, the first player's first. A menu hears them all.
    pub(crate) fn everybody(&self) -> impl Iterator<Item = &Self> {
        std::iter::once(self).chain(self.friends.iter().map(|friend| &friend.input))
    }

    /// Say whether whoever plays here presses once where the game's own way is to hold.
    pub(crate) fn press_once(&mut self, once: bool) {
        self.press_once = once;
        for friend in &mut self.friends {
            friend.input.press_once = once;
        }
    }

    /// Put by what everybody pressed since the last picture, so that a function run now sees none of it.
    /// The next picture is to have it back.
    pub(crate) fn put_presses_by(&mut self) -> Vec<Pressed> {
        let friends = self.friends.iter().map(|friend| &friend.input);
        let pressed = std::iter::once(&*self).chain(friends).map(|one| Pressed {
            keys: one.keys,
            pad_buttons: one.pad_buttons,
            touch: one.touch.pressed(),
            let_go: one.let_go,
        });
        let pressed = pressed.collect();
        self.finish_frame();
        pressed
    }

    /// Have everybody's presses back as they were put by.
    pub(crate) fn give_presses_back(&mut self, mut pressed: Vec<Pressed>) {
        let friends = pressed.split_off(1);
        let own = pressed.pop().expect("the screen's own player");
        self.take_back(own);
        for (friend, own) in self.friends.iter_mut().zip(friends) {
            friend.input.take_back(own);
        }
    }

    fn take_back(&mut self, pressed: Pressed) {
        self.keys = pressed.keys;
        self.pad_buttons = pressed.pad_buttons;
        self.touch.take_back(pressed.touch);
        self.let_go = pressed.let_go;
    }

    pub(crate) fn finish_frame(&mut self) {
        for key in self.keys.iter_mut().chain(&mut self.pad_buttons) {
            key.frames = 0;
            key.context_frames = 0;
            key.shared_frames = 0;
            key.released = false;
        }
        self.let_go = false;
        self.touch.finish_frame();
        for friend in &mut self.friends {
            friend.input.finish_frame();
        }
    }

    pub(crate) fn finish_tick(&mut self) {
        for key in self.keys.iter_mut().chain(&mut self.pad_buttons) {
            key.ticks = 0;
        }
        self.touch.finish_tick();
        for friend in &mut self.friends {
            friend.input.finish_tick();
        }
    }

    pub(crate) fn sync_touch_bindings<'a>(
        &mut self,
        bindings: impl Iterator<Item = (Option<InputContext>, &'a [super::touch::TouchBinding])>,
    ) {
        self.touch.sync_bindings(self.context, bindings);
    }

    /// This screen is one to touch: show the controls on it, and say how to touch in every prompt
    /// until the player uses something else.
    pub(crate) fn show_touch(&mut self) {
        if !self.touch.visible {
            self.touch.visible = true;
            self.device = super::pad::Device::Touch;
        }
    }

    pub(crate) fn touch_down(&mut self, id: u64, pos: [f32; 2]) {
        self.physical = true;
        self.device = super::pad::Device::Touch;
        let accepts = self.accepts_play_presses();
        self.touch.down(id, pos, self.epoch, accepts);
    }

    pub(crate) fn touch_move(&mut self, id: u64, pos: [f32; 2]) {
        self.physical = true;
        let turned = self.touch.moved(id, pos);
        if let Some([delta_deg, down_deg]) = turned.filter(|_| !self.looks_held) {
            self.aims.turn(
                LookSource::Touch,
                [f64::from(delta_deg), -f64::from(down_deg)],
                self.context,
                &self.remap.borrow(),
            );
            self.heading += Angle::degrees(num_or_zero(delta_deg));
            if delta_deg.is_finite() {
                self.look_raw += f64::from(delta_deg);
            }
        }
        if let Some(times) = self.touch.pinched() {
            self.pinch_fingers(times);
        }
    }

    pub(crate) fn touch_up(&mut self, id: u64) {
        self.physical = true;
        self.touch.up(id);
    }

    pub(crate) fn touch_cancel(&mut self, id: u64) {
        self.touch.up(id);
    }

    pub(crate) fn needs_capture(&self, maps: impl Iterator<Item = CaptureBinding>) -> bool {
        !self.freed
            && maps.into_iter().any(|(context, wants)| {
                wants && context.is_none_or(|context| context == self.context)
            })
    }

    pub(crate) fn pointer(&mut self, position: [f32; 2], dx: f32) {
        self.position = position;
        self.movement([dx, 0.0]);
    }

    /// Turn the looks by the captured pointer's movement, right and down.
    pub(crate) fn movement(&mut self, [dx, dy]: [f32; 2]) {
        if self.captured && !self.looks_held {
            self.aims
                .turn_mouse([dx, dy], self.context, &self.remap.borrow());
            self.physical = true;
            self.heading += Angle::degrees(num_or_zero(dx * 0.15));
            if dx.is_finite() {
                self.look_raw += f64::from(dx * 0.15);
                if dx != 0.0 || (dy != 0.0 && self.aim_holds_mouse()) {
                    self.device = super::pad::Device::Keys;
                }
            }
        }
    }

    pub(crate) fn request(&self, wants_capture: bool) -> Option<PointerCapture> {
        match (self.captured, wants_capture) {
            (false, true) => Some(PointerCapture::Acquire),
            (true, false) => Some(PointerCapture::Release),
            _ => None,
        }
    }

    pub(crate) fn release_all(&mut self) {
        self.keys.fill(KeyState::default());
        self.pad_buttons.fill(KeyState::default());
        self.pad.reading.buttons = 0;
        self.touch.release_all();
        for friend in &mut self.friends {
            friend.input.release_all();
        }
    }

    pub(crate) fn captured(&mut self, captured: bool, wanted: bool) {
        self.let_go |= self.captured && !captured && wanted;
        self.captured = captured;
    }
}

fn num_or_zero(value: f32) -> Num {
    if value.is_finite() {
        crate::num(value)
    } else {
        Num::ZERO
    }
}

type CaptureBinding = (Option<InputContext>, bool);

/// Record a key or pad button going down or up. Returns whether it went down.
fn transition(entry: &mut KeyState, pressed: bool, epoch: u64, accepts_press: bool) -> bool {
    let down = pressed && !entry.held;
    if down {
        entry.latched = entry.epoch != epoch || !entry.latched;
        entry.epoch = epoch;
        entry.shared = accepts_press;
        entry.frames = entry.frames.saturating_add(1);
        entry.context_frames = entry.context_frames.saturating_add(1);
        if entry.shared {
            entry.shared_frames = entry.shared_frames.saturating_add(1);
            entry.ticks = entry.ticks.saturating_add(1);
        }
    } else if !pressed && entry.held {
        entry.released = true;
    }
    entry.held = pressed;
    down
}

/// Whether a heading's bindings read the mouse or touch look, and which pad stick axes they turn by.
fn look_sources(bindings: &[&str]) -> (bool, u8) {
    let mut mouse = false;
    let mut axes = 0_u8;
    for binding in bindings {
        if let Some(pad) = super::pad::Pad::parse(binding) {
            let axis = match pad.name() {
                "LEFT_STICK" => Some(0),
                "RIGHT_STICK" => Some(2),
                _ => pad.axis().filter(|axis| *axis < 4),
            };
            if let Some(axis) = axis {
                axes |= 1 << axis;
            }
        } else if matches!(
            super::pad::source_device(binding),
            Some(super::pad::Device::Keys | super::pad::Device::Touch)
        ) {
            mouse = true;
        }
    }
    (mouse, axes)
}

fn look_degrees(look: &super::pad::LookSetting, raw: f64) -> f64 {
    let (base, anchor) = look.base.unwrap_or((0.0, 0.0));
    let sign = if look.invert_x { -1.0 } else { 1.0 };
    base + (raw - anchor) * look.sensitivity * sign
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a heading is kept as an f32 turn; the unwrapped degrees only feed its fraction"
)]
pub(super) fn degrees_angle(degrees: f64) -> Angle {
    Angle::degrees(num_or_zero(degrees.rem_euclid(360.0) as f32))
}

/// Device input at one read of an action map.
///
/// ```
/// fn record(_: &thrum::__derive::DeviceInput<'_>) {}
/// ```
#[doc(hidden)]
pub struct DeviceInput<'a> {
    screen: &'a ScreenInput,
    context: Option<InputContext>,
    at_tick: bool,
    local: bool,
}

impl<'a> DeviceInput<'a> {
    pub(crate) fn frame<A: ScreenActions>(screen: &'a ScreenInput) -> Self {
        Self {
            screen,
            context: A::CONTEXT,
            local: A::LOCAL,
            at_tick: false,
        }
    }

    pub(crate) fn tick<A: ScreenActions>(screen: &'a ScreenInput) -> Self {
        Self {
            screen,
            context: A::CONTEXT,
            local: false,
            at_tick: true,
        }
    }

    fn active(&self) -> bool {
        self.screen.binding_epoch(self.context).is_some()
    }

    fn key(&self, name: &str) -> KeyState {
        let Some(key) = Key::named(name) else {
            return KeyState::default();
        };
        #[cfg(feature = "dev")]
        if self.local && self.active() {
            self.screen.reads.note_key(key);
        }
        self.everybody(|screen| screen.keys[key as usize])
    }

    /// Whatever a binding names that is up or down: a key, a pad's button or one on the screen.
    fn button(&self, binding: &str) -> KeyState {
        if let Some(label) = super::touch::parse_button_label(binding) {
            self.touch_button(label)
        } else if super::touch::is_touch_call(binding, "tap") {
            self.touch_tap()
        } else if let Some(pad) = super::pad::Pad::parse(binding) {
            self.pad_button(pad)
        } else {
            self.key(button_key(binding))
        }
    }

    fn pad_button(&self, pad: super::pad::Pad) -> KeyState {
        #[cfg(feature = "dev")]
        self.note_pad(pad);
        pad.button().map_or_else(KeyState::default, |button| {
            self.everybody(|screen| screen.pad_buttons[button])
        })
    }

    #[cfg(feature = "dev")]
    fn note_pad(&self, pad: super::pad::Pad) {
        if self.local && self.active() {
            self.screen.reads.note_pad(pad);
        }
    }

    /// Everybody whose devices this map hears: a menu in a picture that several people share hears
    /// them all, and an action of play only the person it is read for.
    fn heard(&self) -> impl Iterator<Item = &'a ScreenInput> {
        let friends = self.screen.friends.iter().filter(|_| self.local);
        std::iter::once(self.screen).chain(friends.map(|friend| &friend.input))
    }

    fn everybody(&self, read: impl Fn(&ScreenInput) -> KeyState) -> KeyState {
        self.heard()
            .map(|screen| self.button_state(screen, read(screen)))
            .reduce(KeyState::with)
            .unwrap_or_default()
    }

    fn button_state(&self, screen: &ScreenInput, mut state: KeyState) -> KeyState {
        if !self.active() {
            return KeyState::default();
        }
        state.frames = if !self.local {
            state.shared_frames
        } else if self.context.is_some() {
            state.context_frames
        } else {
            state.frames
        };
        if (self.context.is_some() && state.epoch != screen.epoch) || (!self.local && !state.shared)
        {
            state.held = false;
            state.released = false;
            state.latched = false;
        }
        state
    }

    fn held(&self, key: &str) -> i32 {
        i32::from(self.key(key).held)
    }

    fn axis(&self, negative: &str, positive: &str) -> Num {
        Num::from(self.held(positive) - self.held(negative))
    }

    fn touch_button_state(&self, state: super::touch::TouchButtonState) -> KeyState {
        if !self.active() {
            return KeyState::default();
        }
        let mut key = KeyState {
            held: state.held,
            epoch: state.epoch,
            shared: state.shared,
            frames: if !self.local {
                state.shared_frames
            } else if self.context.is_some() {
                state.context_frames
            } else {
                state.frames
            },
            context_frames: state.context_frames,
            shared_frames: state.shared_frames,
            ticks: state.ticks,
            released: state.released,
            latched: state.latched,
        };
        if (self.context.is_some() && key.epoch != self.screen.epoch)
            || (!self.local && !key.shared)
        {
            key.held = false;
            key.released = false;
            key.latched = false;
        }
        key
    }

    fn touch_button(&self, label: &str) -> KeyState {
        self.screen
            .touch
            .button(label)
            .map_or_else(KeyState::default, |state| self.touch_button_state(state))
    }

    fn touch_tap(&self) -> KeyState {
        self.touch_button_state(self.screen.touch.tap)
    }

    fn touch_stick(&self) -> crate::Vec2 {
        if !self.active() {
            return crate::Vec2::ZERO;
        }
        self.screen.touch.stick.map_or(crate::Vec2::ZERO, |stick| {
            crate::vec2(num_or_zero(stick.vector[0]), num_or_zero(stick.vector[1]))
        })
    }

    fn touch_drag_x(&self) -> Num {
        if !self.active() {
            return Num::ZERO;
        }
        num_or_zero(self.screen.touch.drag_x)
    }

    /// A pad control read as one axis: a stick's axis, a trigger's travel or the D-pad's direction.
    fn pad_axis(&self, pad: super::pad::Pad) -> Num {
        if !self.active() {
            return Num::ZERO;
        }
        #[cfg(feature = "dev")]
        self.note_pad(pad);
        let read = |screen: &ScreenInput| match pad.name() {
            "DPAD_X" => screen.pad.dpad()[0],
            "DPAD_Y" => screen.pad.dpad()[1],
            _ => pad.axis().map_or(0.0, |axis| screen.pad.axis(axis)),
        };
        num_or_zero(self.heard().map(read).sum())
    }

    /// A pad control read as a stick.
    fn pad_stick(&self, pad: super::pad::Pad) -> crate::Vec2 {
        if !self.active() {
            return crate::Vec2::ZERO;
        }
        #[cfg(feature = "dev")]
        self.note_pad(pad);
        let read = |screen: &ScreenInput| match pad.name() {
            "LEFT_STICK" => [screen.pad.axis(0), screen.pad.axis(1)],
            "RIGHT_STICK" => [screen.pad.axis(2), screen.pad.axis(3)],
            "DPAD" => screen.pad.dpad(),
            _ => [0.0; 2],
        };
        let [x, y] = self
            .heard()
            .map(read)
            .fold([0.0; 2], |sum, one| [sum[0] + one[0], sum[1] + one[1]]);
        crate::vec2(num_or_zero(x), num_or_zero(y))
    }

    /// The device this screen's player last used.
    ///
    /// ```
    /// fn device(input: &thrum::__derive::DeviceInput<'_>) -> thrum::Device { input.device() }
    /// ```
    pub fn device(&self) -> super::pad::Device {
        self.screen.device
    }

    /// Sample one field from the player's bindings for it, or the map's own.
    ///
    /// ```
    /// use thrum::{Button, LocalActions, __derive::DeviceInput};
    /// #[derive(LocalActions)] struct Menu { #[bind(Key::Escape)] close: Button }
    /// fn sample(menu: &mut Menu, input: &DeviceInput<'_>) {
    ///     input.sample_field::<Menu, _>(&mut menu.close, "close", &["Key::Escape"]);
    /// }
    /// ```
    pub fn sample_field<A: ScreenActions, F: BoundField>(
        &self,
        value: &mut F,
        name: &'static str,
        bindings: &[&str],
    ) {
        self.with_field::<A>(name, bindings, |field| value.sample(field, self));
    }

    #[cfg(feature = "dev")]
    #[doc(hidden)]
    /// Restore a field's device state after a linked edit.
    ///
    /// ```
    /// fn restore(_: &thrum::__derive::DeviceInput<'_>) {}
    /// ```
    pub fn restore_field<A: ScreenActions, F: BoundField>(
        &self,
        value: &mut F,
        name: &'static str,
        bindings: &[&str],
    ) {
        self.with_field::<A>(name, bindings, |field| value.restore_device(field, self));
    }

    pub(crate) fn with_field<A: ScreenActions>(
        &self,
        name: &'static str,
        bindings: &[&str],
        sample: impl FnOnce(&Field<'_>),
    ) {
        let map = crate::names::type_name::<A>();
        let once = self.screen.press_once
            && A::FIELDS
                .iter()
                .any(|field| field.holds && field.name == name);
        let remap = self.screen.remap.borrow();
        if remap.is_plain() {
            drop(remap);
            sample(&Field {
                map,
                key: None,
                name,
                bindings,
                once,
            });
            return;
        }
        let key = super::pad::field_key(map, name);
        if let Some(sources) = remap.binding(&key) {
            let sources: Vec<String> = sources.to_vec();
            drop(remap);
            let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
            sample(&Field {
                map,
                key: Some(&key),
                name,
                bindings: &sources,
                once,
            });
        } else {
            drop(remap);
            sample(&Field {
                map,
                key: Some(&key),
                name,
                bindings,
                once,
            });
        }
    }

    /// Where the player has turned an aim to. It holds still while its context is not active.
    fn aim(&self, field: &Field<'_>) -> Option<Aim> {
        self.screen.aims.value(field.map, field.name)
    }

    fn heading(&self, field: &Field<'_>) -> Angle {
        let turned = self.screen.turned_headings.iter();
        let turned = turned.filter(|(map, name, _)| (*map, *name) == (field.map, field.name));
        let turned: f64 = turned.map(|(_, _, right)| right).sum();
        self.own_heading(field) + degrees_angle(turned)
    }

    fn own_heading(&self, field: &Field<'_>) -> Angle {
        let (mouse, axes) = look_sources(field.bindings);
        let remap = self.screen.remap.borrow();
        let look = field.key.and_then(|key| remap.look(key));
        match look {
            None if axes == 0 => {
                if mouse {
                    self.screen.heading
                } else {
                    Angle::ZERO
                }
            }
            None => degrees_angle(self.screen.raw_look(mouse, axes)),
            Some(look) => degrees_angle(look_degrees(look, self.screen.raw_look(mouse, axes))),
        }
    }
}

/// One field of an action map as a sample reads it: its name and the bindings that fill it.
///
/// ```
/// fn bindings<'a>(field: &'a thrum::__derive::Field<'a>) -> &'a [&'a str] { field.bindings }
/// ```
#[doc(hidden)]
pub struct Field<'a> {
    map: &'static str,
    key: Option<&'a str>,
    /// The field's name in its map.
    ///
    /// ```
    /// fn name<'a>(field: &'a thrum::__derive::Field<'a>) -> &'a str { field.name }
    /// ```
    pub name: &'a str,
    /// The sources bound to the field.
    ///
    /// ```
    /// fn bindings<'a>(field: &'a thrum::__derive::Field<'a>) -> &'a [&'a str] { field.bindings }
    /// ```
    pub bindings: &'a [&'a str],
    /// Whether the player presses this button once to hold it and once more to let it go.
    once: bool,
}

impl<'a> Field<'a> {
    /// A field read with the given bindings and no player settings.
    ///
    /// ```
    /// let _ = thrum::__derive::Field::new("jump", &["Key::Space"]);
    /// ```
    pub const fn new(name: &'a str, bindings: &'a [&'a str]) -> Self {
        Self {
            map: "",
            key: None,
            name,
            bindings,
            once: false,
        }
    }
}

/// An action map a screen can fill from its devices.
///
/// ```
/// use thrum::{Button, LocalActions, __derive::ScreenActions};
/// #[derive(LocalActions)] struct Keys { #[bind(Key::Escape)] close: Button }
/// assert!(Keys::LOCAL);
/// ```
#[doc(hidden)]
pub trait ScreenActions: Default + Send + 'static {
    /// Restrict the device bindings to this context.
    ///
    /// ```
    /// use thrum::{Button, Actions, InputContext, __derive::ScreenActions};
    /// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
    /// assert_eq!(Controls::CONTEXT, Some(InputContext::PLAY));
    /// ```
    const CONTEXT: Option<InputContext>;

    /// Whether the map is exclusive to the screen.
    ///
    /// ```
    /// fn local<A: thrum::__derive::ScreenActions>() -> bool { A::LOCAL }
    /// ```
    const LOCAL: bool;

    /// Whether these bindings acquire the mouse.
    ///
    /// ```
    /// fn capture<A: thrum::__derive::ScreenActions>() -> bool { A::MOUSE_LOOK }
    /// ```
    const MOUSE_LOOK: bool;

    /// Touch controls declared on this action map.
    ///
    /// ```
    /// fn touch<A: thrum::__derive::ScreenActions>() -> &'static [thrum::__derive::TouchBinding] {
    ///     A::TOUCH_CONTROLS
    /// }
    /// ```
    const TOUCH_CONTROLS: &'static [super::touch::TouchBinding] = &[];

    /// The map's bound fields, with their offsets and authored bindings.
    ///
    /// ```
    /// fn names<A: thrum::__derive::ScreenActions>() -> usize { A::FIELDS.len() }
    /// ```
    const FIELDS: &'static [super::pad::FieldBinding] = &[];

    /// Apply the sampled device bindings to the map.
    ///
    /// ```
    /// fn sample<A: thrum::__derive::ScreenActions>(map: &mut A, input: &thrum::__derive::DeviceInput<'_>) {
    ///     map.sample(input);
    /// }
    /// ```
    fn sample(&mut self, input: &DeviceInput<'_>);

    /// The map's `Heading` or `Aim` of this name, as an aim.
    ///
    /// ```
    /// fn look<A: thrum::__derive::ScreenActions>(map: &A) -> Option<thrum::Aim> { map.look("look") }
    /// ```
    fn look(&self, _: &str) -> Option<Aim> {
        None
    }
}

/// Assign a typed action field from its authored bindings.
///
/// ```
/// fn field<F: thrum::__derive::BoundField>() {}
/// field::<thrum::Axis>();
/// ```
#[doc(hidden)]
pub trait BoundField {
    /// Which kind of action this is, as one bit: 1 a `Button`, 2 an `Axis`, 4 a `Stick`, 8 a `Heading`,
    /// 16 an `Aim`, 32 a `Pull` and 64 a `Zoom`. The compiler checks it against what each source of a map fills.
    ///
    /// ```
    /// use thrum::__derive::BoundField;
    /// assert_ne!(<thrum::Button as BoundField>::KIND, <thrum::Stick as BoundField>::KIND);
    /// ```
    const KIND: u8;

    /// Whether the action is a look that a device turns: a `Heading` or an `Aim`.
    ///
    /// ```
    /// use thrum::__derive::BoundField;
    /// assert!(<thrum::Heading as BoundField>::TURNS && !<thrum::Stick as BoundField>::TURNS);
    /// ```
    const TURNS: bool = false;

    /// Whether the look also has a pitch.
    ///
    /// ```
    /// use thrum::__derive::BoundField;
    /// assert!(<thrum::Aim as BoundField>::AIMS && !<thrum::Heading as BoundField>::AIMS);
    /// ```
    const AIMS: bool = false;

    /// This look as an aim, level for a `Heading`.
    ///
    /// ```
    /// use thrum::__derive::BoundField;
    /// assert_eq!(thrum::Heading::default().as_aim(), Some(thrum::Aim::default()));
    /// ```
    fn as_aim(&self) -> Option<Aim> {
        None
    }

    /// Apply one field's combined bindings.
    ///
    /// ```
    /// use thrum::{Axis, __derive::{BoundField, DeviceInput, Field}};
    /// fn steer(axis: &mut Axis, input: &DeviceInput<'_>) {
    ///     axis.sample(&Field::new("steer", &["Keys::A_D"]), input);
    /// }
    /// ```
    fn sample(&mut self, field: &Field<'_>, input: &DeviceInput<'_>);

    #[cfg(feature = "dev")]
    #[doc(hidden)]
    fn restore_device(&mut self, field: &Field<'_>, input: &DeviceInput<'_>) {
        self.sample(field, input);
    }
}

pub(crate) fn button_key(binding: &str) -> &str {
    match binding {
        "Mouse :: LEFT" | "Mouse::LEFT" => "MouseLeft",
        "Mouse :: RIGHT" | "Mouse::RIGHT" => "MouseRight",
        "Mouse :: MIDDLE" | "Mouse::MIDDLE" => "MouseMiddle",
        "Mouse::WHEEL_UP" => "WheelUp",
        "Mouse::WHEEL_DOWN" => "WheelDown",
        key => key.rsplit_once("::").map_or("", |(_, key)| key.trim()),
    }
}

impl BoundField for Button {
    const KIND: u8 = 1;

    #[cfg(feature = "dev")]
    fn restore_device(&mut self, field: &Field<'_>, input: &DeviceInput<'_>) {
        // Device edges were counted during polling. Keep those and any linked
        // edges from this batch, restoring only the device's down state.
        let presses = self.presses;
        self.sample(field, input);
        self.presses = presses;
    }

    fn sample(&mut self, field: &Field<'_>, input: &DeviceInput<'_>) {
        let mut count = 0;
        let mut held = false;
        let mut released = false;
        for binding in field.bindings {
            let state = input.button(binding);
            let presses = if input.at_tick {
                state.ticks
            } else {
                state.frames
            };
            if field.once {
                // The press that lets it go is no press of the action.
                count += if state.latched { presses } else { 0 };
                held |= state.latched;
                released |= presses != 0 && !state.latched;
            } else {
                count += presses;
                held |= state.held;
                released |= state.released;
            }
        }
        self.held = held;
        self.pressed = count != 0;
        self.released = released && !held;
        let count = u8::try_from(count & 3).unwrap_or_default();
        self.presses = if input.at_tick {
            self.presses.wrapping_add(count) & 3
        } else {
            count
        };
    }
}

impl BoundField for Pull {
    const KIND: u8 = 32;

    fn sample(&mut self, field: &Field<'_>, input: &DeviceInput<'_>) {
        let mut value = Num::ZERO;
        for binding in field.bindings {
            let pad = super::pad::Pad::parse(binding);
            value = value.max(match pad {
                Some(pad) if pad.axis().is_some() => input.pad_axis(pad),
                _ if input.button(binding).held => Num::ONE,
                _ => Num::ZERO,
            });
        }
        *self = Self::of(value);
    }
}

/// The names of the keys that a player chose one by one, as `Keys::A+D`.
fn chosen_keys<const N: usize>(binding: &str) -> Option<[&'static str; N]> {
    let keys = binding.strip_prefix("Keys::")?.split('+');
    let keys: Vec<_> = keys
        .map(|key| Key::named(key).map(Key::name))
        .collect::<Option<_>>()?;
    keys.try_into().ok()
}

pub(crate) fn axis_keys(binding: &str) -> Option<[&'static str; 2]> {
    if let Some(chosen) = chosen_keys(binding) {
        return Some(chosen);
    }
    Some(
        match binding.rsplit_once("::").map(|(_, name)| name.trim()) {
            Some("A_D") => ["A", "D"],
            Some("LEFT_RIGHT") => ["Left", "Right"],
            Some("W_S") => ["S", "W"],
            Some("UP_DOWN") => ["Down", "Up"],
            _ => return None,
        },
    )
}

impl BoundField for Axis {
    const KIND: u8 = 2;

    fn sample(&mut self, field: &Field<'_>, input: &DeviceInput<'_>) {
        let mut value = Num::ZERO;
        for binding in field.bindings {
            if super::touch::is_touch_call(binding, "stick_x") {
                value += input.touch_stick().x;
                continue;
            }
            if super::touch::is_touch_call(binding, "drag_x") {
                value += input.touch_drag_x();
                continue;
            }
            if let Some(pad) = super::pad::Pad::parse(binding) {
                value += input.pad_axis(pad);
                continue;
            }
            let Some(pair) = axis_keys(binding) else {
                continue;
            };
            value += input.axis(pair[0], pair[1]);
        }
        *self = Self::of(value);
    }
}

pub(crate) fn stick_keys(binding: &str) -> Option<[&'static str; 4]> {
    if let Some(chosen) = chosen_keys(binding) {
        return Some(chosen);
    }
    Some(
        match binding.rsplit_once("::").map(|(_, name)| name.trim()) {
            Some("WASD") => ["A", "D", "S", "W"],
            Some("ARROWS") => ["Left", "Right", "Down", "Up"],
            _ => return None,
        },
    )
}

impl BoundField for Stick {
    const KIND: u8 = 4;

    fn sample(&mut self, field: &Field<'_>, input: &DeviceInput<'_>) {
        let mut value = crate::Vec2::ZERO;
        for binding in field.bindings {
            if super::touch::is_touch_call(binding, "stick") {
                value += input.touch_stick();
                continue;
            }
            if let Some(pad) = super::pad::Pad::parse(binding) {
                value += input.pad_stick(pad);
                continue;
            }
            let Some(axes) = stick_keys(binding) else {
                continue;
            };
            value += crate::vec2(input.axis(axes[0], axes[1]), input.axis(axes[2], axes[3]));
        }
        *self = Self::toward(value);
    }
}

/// A look the player turns, whose sensitivity and direction are theirs to set.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a look",
    note = "Name a `Heading` or an `Aim` field of the action map."
)]
#[doc(hidden)]
///
/// ```
/// fn look<T: thrum::__derive::Look>() {}
/// look::<thrum::Aim>();
/// ```
pub trait Look: BoundField + Copy + 'static {}

impl Look for Heading {}
impl Look for Aim {}

impl BoundField for Aim {
    const KIND: u8 = 16;
    const TURNS: bool = true;
    const AIMS: bool = true;

    fn as_aim(&self) -> Option<Aim> {
        Some(*self)
    }

    fn sample(&mut self, field: &Field<'_>, input: &DeviceInput<'_>) {
        if let Some(aim) = input.aim(field) {
            *self = aim;
        }
    }
}

impl BoundField for crate::Zoom {
    const KIND: u8 = 64;

    fn sample(&mut self, field: &Field<'_>, input: &DeviceInput<'_>) {
        if let Some(zoom) = input.screen.zooms.value(field.map, field.name) {
            *self = zoom;
        }
    }
}

impl BoundField for Heading {
    const KIND: u8 = 8;
    const TURNS: bool = true;

    fn as_aim(&self) -> Option<Aim> {
        // A heading grows to the right, as a compass bearing does, and a yaw to the left.
        Some(Aim::of(self.angle() * -1, Angle::ZERO))
    }

    fn sample(&mut self, field: &Field<'_>, input: &DeviceInput<'_>) {
        *self = if input.active() {
            Self::of(input.heading(field))
        } else {
            Self::default()
        };
    }
}

/// The current screen's sampled shared or local action map.
///
/// ```
/// use thrum::{Button, LocalActions, MyInput};
/// #[derive(LocalActions)] struct Menu { #[bind(Key::Escape)] pub close: Button }
/// fn closes(menu: MyInput<Menu>) -> bool { menu.close.pressed }
/// ```
pub struct MyInput<'a, A>(
    &'a A,
    super::pad::Device,
    #[cfg(feature = "dev")] Option<&'a super::HandlerTrace>,
);

impl<A> MyInput<'_, A> {
    /// The kind of device this player last used: keys, a pad or touch.
    ///
    /// ```
    /// use thrum::{Button, Device, LocalActions, MyInput};
    /// #[derive(LocalActions)] struct Menu { #[bind(Key::Escape)] close: Button }
    /// fn on_pad(menu: MyInput<Menu>) -> bool { menu.device() == Device::Pad }
    /// ```
    pub fn device(&self) -> super::pad::Device {
        self.1
    }
}

impl<A> Deref for MyInput<'_, A> {
    type Target = A;

    fn deref(&self) -> &A {
        #[cfg(feature = "dev")]
        if let Some(trace) = self.2 {
            trace
                .lock()
                .expect("frame trace")
                .push(serde_json::json!({"input_read":crate::names::type_name::<A>()}));
        }
        self.0
    }
}

impl<A: ScreenActions> FrameArgument for MyInput<'_, A> {
    type Scratch = A;
    type Item<'a> = MyInput<'a, A>;

    const CAPTURE: CaptureBinding = (A::CONTEXT, A::MOUSE_LOOK);

    fn touch_bindings(
        bindings: &mut Vec<(Option<InputContext>, &'static [super::touch::TouchBinding])>,
    ) {
        if !A::TOUCH_CONTROLS.is_empty() {
            bindings.push((A::CONTEXT, A::TOUCH_CONTROLS));
        }
    }

    fn actions(maps: &mut Vec<ActionMap>) {
        maps.push(ActionMap::of::<A>());
    }

    fn needs(needs: &mut Vec<super::Need>) {
        needs.push(super::Need::of::<A>(super::NeedKind::Actions(A::CONTEXT)));
    }

    fn item<'a>(
        scratch: &'a mut Self::Scratch,
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Self::Item<'a>> {
        scratch.sample(&DeviceInput::frame::<A>(context.input));
        Ok(MyInput(
            scratch,
            context.input.device,
            #[cfg(feature = "dev")]
            context.trace,
        ))
    }
}

impl FrameArgument for Pointer {
    type Scratch = ();
    type Item<'a> = Self;

    fn needs(needs: &mut Vec<super::Need>) {
        needs.push(super::Need::of::<Self>(super::NeedKind::Pointer));
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Self> {
        Ok(Self {
            position: context.input.position,
            captured: context.input.captured,
        })
    }
}

/// Pointer state on the screen, in physical output pixels.
///
/// ```
/// fn visible(pointer: thrum::Pointer) -> bool { !pointer.captured() }
/// ```
#[derive(Clone, Copy)]
pub struct Pointer {
    position: [f32; 2],
    captured: bool,
}

impl Pointer {
    /// The last pointer position in output pixels.
    ///
    /// ```
    /// fn at(pointer: thrum::Pointer) -> [f32; 2] { pointer.position() }
    /// ```
    pub fn position(self) -> [f32; 2] {
        self.position
    }

    /// Whether the platform has captured this pointer.
    ///
    /// ```
    /// fn captured(pointer: thrum::Pointer) -> bool { pointer.captured() }
    /// ```
    pub fn captured(self) -> bool {
        self.captured
    }
}

pub(super) fn context_value() -> MakeValue {
    (std::any::TypeId::of::<InputContext>(), || {
        std::cell::RefCell::new(Box::new(InputContext::PLAY))
    })
}
