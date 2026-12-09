use std::ops::Deref;

use crate::{Angle, Axis, Button, Heading, Num, Stick};

use super::{EventCursor, FrameArgument, FrameContext, MakeValue};

/// The action maps driven by a screen's devices.
///
/// ```
/// const SHOP: thrum::InputContext = thrum::InputContext::new("shop");
/// assert_ne!(SHOP, thrum::InputContext::PLAY);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputContext(&'static str);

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
            const COUNT: usize = 0 $(+ { let _ = stringify!($name); 1 })+;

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
    F12
);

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

pub(crate) struct ScreenInput {
    keys: [KeyState; Key::COUNT],
    pub(crate) touch: super::touch::TouchState,
    pub(crate) physical: bool,
    context: InputContext,
    epoch: u64,
    paused: bool,
    captured: bool,
    heading: Angle,
    position: [f32; 2],
}

impl Default for ScreenInput {
    fn default() -> Self {
        Self {
            keys: [KeyState::default(); Key::COUNT],
            touch: super::touch::TouchState::default(),
            physical: false,
            context: InputContext::PLAY,
            epoch: 0,
            paused: false,
            captured: false,
            heading: Angle::ZERO,
            position: [0.0; 2],
        }
    }
}

impl ScreenInput {
    pub(crate) fn key(&mut self, key: Key, pressed: bool) -> bool {
        self.physical = true;
        let accepts_press = self.accepts_play_presses();
        let entry = &mut self.keys[key as usize];
        let down = pressed && !entry.held;
        if down {
            entry.epoch = self.epoch;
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

    pub(crate) fn context(&mut self, context: InputContext) {
        if self.context != context {
            self.epoch = self.epoch.wrapping_add(1);
            self.context = context;
            for key in &mut self.keys {
                key.context_frames = 0;
                key.shared_frames = 0;
                key.ticks = 0;
            }
            self.touch.context_changed();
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
    }

    pub(crate) fn finish_frame(&mut self) {
        for key in &mut self.keys {
            key.frames = 0;
            key.context_frames = 0;
            key.shared_frames = 0;
            key.released = false;
        }
        self.touch.finish_frame();
    }

    pub(crate) fn finish_tick(&mut self) {
        for key in &mut self.keys {
            key.ticks = 0;
        }
        self.touch.finish_tick();
    }

    pub(crate) fn sync_touch_bindings<'a>(
        &mut self,
        bindings: impl Iterator<Item = (Option<InputContext>, &'a [super::touch::TouchBinding])>,
    ) {
        self.touch.sync_bindings(self.context, bindings);
    }

    pub(crate) fn touch_down(&mut self, id: u64, pos: [f32; 2]) {
        self.physical = true;
        let accepts = self.accepts_play_presses();
        self.touch.down(id, pos, self.epoch, accepts);
    }

    pub(crate) fn touch_move(&mut self, id: u64, pos: [f32; 2]) {
        self.physical = true;
        if let Some(delta_deg) = self.touch.moved(id, pos) {
            self.heading = self.heading + Angle::degrees(num_or_zero(delta_deg));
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
        maps.into_iter()
            .any(|(context, wants)| wants && context.is_none_or(|context| context == self.context))
    }

    pub(crate) fn pointer(&mut self, position: [f32; 2], dx: f32) {
        self.position = position;
        if self.captured {
            self.physical = true;
            self.heading = self.heading + Angle::degrees(num_or_zero(dx * 0.15));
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
        self.touch.release_all();
    }

    pub(crate) fn movement(&mut self, delta: [f32; 2]) {
        self.pointer(self.position, delta[0]);
    }

    pub(crate) fn captured(&mut self, captured: bool) {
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
        if !self.active() {
            return KeyState::default();
        }
        let mut state = self.screen.keys[key as usize];
        state.frames = if !self.local {
            state.shared_frames
        } else if self.context.is_some() {
            state.context_frames
        } else {
            state.frames
        };
        if (self.context.is_some() && state.epoch != self.screen.epoch)
            || (!self.local && !state.shared)
        {
            state.held = false;
            state.released = false;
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
        };
        if (self.context.is_some() && key.epoch != self.screen.epoch)
            || (!self.local && !key.shared)
        {
            key.held = false;
            key.released = false;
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

    /// Apply the sampled device bindings to the map.
    ///
    /// ```
    /// fn sample<A: thrum::__derive::ScreenActions>(map: &mut A, input: &thrum::__derive::DeviceInput<'_>) {
    ///     map.sample(input);
    /// }
    /// ```
    fn sample(&mut self, input: &DeviceInput<'_>);
}

/// Assign a typed action field from its authored bindings.
///
/// ```
/// fn field<F: thrum::__derive::BoundField>() {}
/// field::<thrum::Axis>();
/// ```
#[doc(hidden)]
pub trait BoundField {
    /// Apply one field's combined bindings.
    ///
    /// ```
    /// use thrum::{Axis, __derive::{BoundField, DeviceInput}};
    /// fn steer(axis: &mut Axis, input: &DeviceInput<'_>) { axis.sample(&["Keys::A_D"], input); }
    /// ```
    fn sample(&mut self, bindings: &[&str], input: &DeviceInput<'_>);

    #[cfg(feature = "dev")]
    #[doc(hidden)]
    fn restore_device(&mut self, bindings: &[&str], input: &DeviceInput<'_>) {
        self.sample(bindings, input);
    }
}

impl BoundField for Button {
    #[cfg(feature = "dev")]
    fn restore_device(&mut self, bindings: &[&str], input: &DeviceInput<'_>) {
        // Device edges were counted during polling. Keep those and any linked
        // edges from this batch, restoring only the device's down state.
        let presses = self.presses;
        self.sample(bindings, input);
        self.presses = presses;
    }

    fn sample(&mut self, bindings: &[&str], input: &DeviceInput<'_>) {
        let mut count = 0;
        let mut held = false;
        let mut released = false;
        for binding in bindings {
            let state = if let Some(label) = super::touch::parse_button_label(binding) {
                input.touch_button(label)
            } else if super::touch::is_touch_call(binding, "tap") {
                input.touch_tap()
            } else {
                let name = match *binding {
                    "Mouse :: LEFT" | "Mouse::LEFT" => "MouseLeft",
                    "Mouse :: RIGHT" | "Mouse::RIGHT" => "MouseRight",
                    "Mouse :: MIDDLE" | "Mouse::MIDDLE" => "MouseMiddle",
                    key => key.rsplit_once("::").map_or("", |(_, key)| key.trim()),
                };
                input.key(name)
            };
            count += if input.at_tick {
                state.ticks
            } else {
                state.frames
            };
            held |= state.held;
            released |= state.released;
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

impl BoundField for Axis {
    fn sample(&mut self, bindings: &[&str], input: &DeviceInput<'_>) {
        let mut value = Num::ZERO;
        for binding in bindings {
            if super::touch::is_touch_call(binding, "stick_x") {
                value += input.touch_stick().x;
                continue;
            }
            if super::touch::is_touch_call(binding, "drag_x") {
                value += input.touch_drag_x();
                continue;
            }
            let pair = match binding.rsplit_once("::").map(|(_, name)| name.trim()) {
                Some("A_D") => ["A", "D"],
                Some("LEFT_RIGHT") => ["Left", "Right"],
                Some("W_S") => ["S", "W"],
                Some("UP_DOWN") => ["Down", "Up"],
                _ => continue,
            };
            value += input.axis(pair[0], pair[1]);
        }
        *self = Self::of(value);
    }
}

impl BoundField for Stick {
    fn sample(&mut self, bindings: &[&str], input: &DeviceInput<'_>) {
        let mut value = crate::Vec2::ZERO;
        for binding in bindings {
            if super::touch::is_touch_call(binding, "stick") {
                value += input.touch_stick();
                continue;
            }
            let axes = match binding.rsplit_once("::").map(|(_, name)| name.trim()) {
                Some("WASD") => ["A", "D", "S", "W"],
                Some("ARROWS") => ["Left", "Right", "Down", "Up"],
                _ => continue,
            };
            value += crate::vec2(input.axis(axes[0], axes[1]), input.axis(axes[2], axes[3]));
        }
        *self = Self::toward(value);
    }
}

impl BoundField for Heading {
    fn sample(&mut self, _bindings: &[&str], input: &DeviceInput<'_>) {
        *self = if input.active() {
            Self::of(input.screen.heading)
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
pub struct MyInput<'a, A>(&'a A);

impl<A> Deref for MyInput<'_, A> {
    type Target = A;

    fn deref(&self) -> &A {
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

    fn item<'a>(
        scratch: &'a mut Self::Scratch,
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Self::Item<'a>> {
        scratch.sample(&DeviceInput::frame::<A>(context.input));
        Ok(MyInput(scratch))
    }
}

impl FrameArgument for Pointer {
    type Scratch = ();
    type Item<'a> = Self;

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
