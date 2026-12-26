pub(crate) mod actions;
pub(crate) mod aim;
pub(crate) mod camera;
pub(crate) mod camera3d;
pub(crate) mod cloth;
pub(crate) mod draw3d;
pub(crate) mod events;
pub(crate) mod figure;
pub(crate) mod held;
pub(crate) mod input;
pub(crate) mod kick;
pub(crate) mod lens;
pub(crate) mod light;
pub(crate) mod light3d;
pub(crate) mod look;
pub(crate) mod menu;
pub(crate) mod model;
pub(crate) mod pad;
pub(crate) mod particle;
mod pose;
pub(crate) mod rendering;
#[cfg(feature = "multiplayer")]
mod renumber;
mod request;
pub(crate) mod seats;
pub(crate) mod shader;
pub(crate) mod shape;
pub(crate) mod sight;
pub(crate) mod sky;
pub(crate) mod spot;
pub(crate) mod standing;
pub(crate) mod touch;
pub(crate) mod ui;
pub(crate) mod window;
pub(crate) mod zoom;
pub use input::{InputContext, MyInput, Pointer, PointerCapture};
pub use menu::{Accessibility, Holding, Options, OptionsPart, PauseMenu, TextSize};
pub use pad::{Binding, Bindings, Device, Pad, PadId, Rumble, RumblePulse};
pub use pose::{Pose2d, Pose3d};
pub use request::{Request, SceneRequest};
pub use seats::{LocalPlayer, LocalSeats};
pub use ui::{
    Align, Anchor, BarView, BoxView, ButtonView, ChoiceView, FieldView, ImageView, Map, MapPlace,
    MapView, MarkView, Modal, OverView, Panel, PromptView, ShownText, Size, Skin, SliderView,
    SlotView, Style, TextView, Theme, ToggleView, Ui, Words,
};

use std::{
    cell::{RefCell, RefMut},
    collections::{HashMap, VecDeque},
    ops::{Deref, DerefMut},
};

use events::{EventCounts, EventRing, at_the_end};

#[cfg(feature = "dev")]
use crate::game::Stopped;
use crate::{
    Cooldown, Data, Error, Event, Events, Res, Result, Tick, TickNumber, Timer, fault::At,
    runtime::State,
};

/// The screen's elapsed time and the game's time at the sampled picture.
///
/// ```
/// fn animate(frame: thrum::Frame) -> f32 { frame.seconds() }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub(crate) tick: Tick,
    pub(crate) behind: f32,
    age: f32,
    dt: f32,
}

impl Frame {
    pub(crate) fn sample(tick: Tick, alpha: f32, adjacent: bool, age: f32, dt: f32) -> Self {
        Self {
            tick,
            behind: if adjacent {
                1.0 - alpha.clamp(0.0, 1.0)
            } else {
                0.0
            },
            age,
            dt,
        }
    }

    /// Seconds since this screen began producing pictures.
    ///
    /// ```
    /// fn age(frame: thrum::Frame) -> f32 { frame.seconds() }
    /// ```
    pub fn seconds(self) -> f32 {
        self.age
    }

    /// Seconds since this screen's previous picture.
    ///
    /// ```
    /// fn step(frame: thrum::Frame) -> f32 { frame.dt() }
    /// ```
    pub fn dt(self) -> f32 {
        self.dt
    }

    /// Sampled seconds from the scene's entry.
    ///
    /// ```
    /// fn age(frame: thrum::Frame) -> f32 { frame.in_scene() }
    /// ```
    pub fn in_scene(self) -> f32 {
        (self.tick.in_scene().num().float() - self.behind * self.tick.dt().float()).max(0.0)
    }

    /// Sampled seconds from the phase's entry.
    ///
    /// ```
    /// fn age(frame: thrum::Frame) -> f32 { frame.in_phase() }
    /// ```
    pub fn in_phase(self) -> f32 {
        (self.tick.in_phase().num().float() - self.behind * self.tick.dt().float()).max(0.0)
    }

    /// Seconds until the supplied game tick.
    ///
    /// ```
    /// fn wait(frame: thrum::Frame, now: thrum::TickNumber) -> f32 { frame.seconds_until(now) }
    /// ```
    #[expect(
        clippy::cast_precision_loss,
        reason = "screen time is a float by design"
    )]
    pub fn seconds_until(self, deadline: TickNumber) -> f32 {
        if deadline < self.tick.number() {
            return 0.0;
        }
        (deadline.0.saturating_sub(self.tick.number.0) as f32 + self.behind)
            * self.tick.dt().float()
    }

    /// Sampled seconds remaining on a timer or cooldown.
    ///
    /// ```
    /// fn wait(frame: thrum::Frame, timer: &thrum::Timer) -> f32 { frame.left(timer) }
    /// ```
    pub fn left(self, time: &impl FrameTime) -> f32 {
        time.bounds()
            .map_or(0.0, |(_, end)| self.seconds_until(end))
    }

    /// Sampled elapsed fraction of a timer or cooldown.
    ///
    /// ```
    /// fn ready(frame: thrum::Frame, gate: &thrum::Cooldown) -> f32 { frame.fraction(gate) }
    /// ```
    #[expect(
        clippy::cast_precision_loss,
        reason = "screen time is a float by design"
    )]
    pub fn fraction(self, time: &impl FrameTime) -> f32 {
        time.bounds().map_or_else(
            || time.idle_fraction(),
            |(start, end)| {
                if self.tick.number > end || start == end {
                    return 1.0;
                }
                let duration = end.0.wrapping_sub(start.0);
                let elapsed = duration.saturating_sub(end.0.saturating_sub(self.tick.number.0));
                ((elapsed as f32 - self.behind) / duration as f32).clamp(0.0, 1.0)
            },
        )
    }
}

/// The tick interval sampled by `Frame`.
///
/// ```
/// fn progress(frame: thrum::Frame) -> f32 { frame.fraction(&thrum::Timer::IDLE) }
/// ```
#[doc(hidden)]
pub trait FrameTime {
    /// The start and deadline, when set.
    ///
    /// ```
    /// use thrum::__derive::FrameTime;
    /// assert_eq!(thrum::Timer::IDLE.bounds(), None);
    /// ```
    fn bounds(&self) -> Option<(TickNumber, TickNumber)>;

    /// The elapsed fraction when no interval is set.
    ///
    /// ```
    /// use thrum::__derive::FrameTime;
    /// assert_eq!(thrum::Cooldown::READY.idle_fraction(), 1.0);
    /// ```
    fn idle_fraction(&self) -> f32;
}

impl FrameTime for Timer {
    fn bounds(&self) -> Option<(TickNumber, TickNumber)> {
        self.bounds()
    }

    fn idle_fraction(&self) -> f32 {
        0.0
    }
}

impl FrameTime for Cooldown {
    fn bounds(&self) -> Option<(TickNumber, TickNumber)> {
        self.bounds()
    }

    fn idle_fraction(&self) -> f32 {
        1.0
    }
}

/// A value belonging to one screen and shared by its frame functions.
///
/// ```
/// fn toggle(mut menu: thrum::Screen<bool>) { *menu = !*menu; }
/// ```
pub struct Screen<'t, T>(
    RefMut<'t, T>,
    #[cfg(feature = "dev")] Option<&'t HandlerTrace>,
);

#[cfg(feature = "dev")]
type HandlerTrace = std::sync::Mutex<Vec<serde_json::Value>>;

impl<T> Deref for Screen<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for Screen<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        #[cfg(feature = "dev")]
        if let Some(trace) = self.1 {
            trace
                .lock()
                .expect("frame trace")
                .push(serde_json::json!({"screen_write":crate::names::type_name::<T>()}));
        }
        &mut self.0
    }
}

/// The pause switch supplied to a frame function.
///
/// ```
/// fn toggle(pause: thrum::Pause) { pause.toggle(); }
/// ```
pub struct Pause<'t> {
    current: Option<crate::Player>,
    requested: &'t std::cell::Cell<Option<bool>>,
}

impl Pause<'_> {
    /// Turn the pause switch on at the next committed tick.
    ///
    /// ```
    /// fn menu(pause: thrum::Pause) { pause.on(); }
    /// ```
    pub fn on(&self) {
        self.requested.set(Some(true));
    }

    /// Turn the pause switch off at the next committed tick. The game stays
    /// paused until the last pausing modal closes.
    ///
    /// ```
    /// fn play(pause: thrum::Pause) { pause.off(); }
    /// ```
    pub fn off(&self) {
        self.requested.set(Some(false));
    }

    /// Request the opposite pause state.
    ///
    /// ```
    /// fn menu(pause: thrum::Pause) { pause.toggle(); }
    /// ```
    pub fn toggle(&self) {
        self.requested
            .set(Some(!self.requested.get().unwrap_or_else(|| self.is_on())));
    }

    /// Whether the sampled world is paused, by the switch or any pausing modal.
    ///
    /// ```
    /// fn paused(pause: thrum::Pause) -> bool { pause.is_on() }
    /// ```
    pub fn is_on(&self) -> bool {
        self.current.is_some()
    }

    /// The player who turned the switch on, or else the player whose pausing
    /// modal has held longest.
    ///
    /// ```
    /// fn who(pause: thrum::Pause) -> Option<thrum::Player> { pause.by() }
    /// ```
    pub fn by(&self) -> Option<crate::Player> {
        self.current
    }
}

type Value = Box<dyn std::any::Any + Send>;
type Values = HashMap<std::any::TypeId, RefCell<Value>>;
#[doc(hidden)]
/// An initializer for one screen-local value.
///
/// ```
/// let _initializer: Option<thrum::__derive::MakeValue> = None;
/// ```
pub type MakeValue = (std::any::TypeId, fn() -> RefCell<Value>);
type FrameCall = dyn FnMut(&FrameContext<'_>, &mut EventCursor) -> Result + Send;

#[doc(hidden)]
/// Compiled argument loans for one frame function.
///
/// ```
/// use thrum::__derive::FrameFunction;
/// let _ = (|_: thrum::Frame| {}).compile();
/// ```
pub struct FrameCallback {
    pub(crate) name: &'static str,
    call: Box<FrameCall>,
    screens: Vec<MakeValue>,
    cursor: EventCursor,
    pub(crate) reads_events: bool,
    #[cfg(all(
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) uses_ui: bool,
    pub(crate) columns: Vec<crate::rule::access::Column>,
    pub(crate) needs: Vec<Need>,
    capture: Vec<(Option<InputContext>, bool)>,
    pub(crate) touch: Vec<(Option<InputContext>, &'static [touch::TouchBinding])>,
    pub(crate) actions: Vec<actions::ActionMap>,
    /// Whether it is the scene's own [`PauseMenu`].
    is_menu: bool,
}

#[doc(hidden)]
/// The parameter types a function is written with, whether or not a frame function can take them.
///
/// Asked first, so that the compiler knows each type and names the one that is wrong.
///
/// ```
/// fn view(_: thrum::Frame) {}
/// fn shaped<M>(_: impl thrum::__derive::FrameShape<M>) {}
/// shaped((view, view));
/// ```
#[diagnostic::on_unimplemented(
    message = "this is not a frame function, or a tuple of them",
    note = "A frame function returns nothing and takes up to eight parameters of `thrum docs interface`. One can be a `#[derive(Params)]` struct that holds more. A tuple holds up to seven functions."
)]
pub trait FrameShape<M> {}

impl<F: FnMut()> FrameShape<crate::rule::Function<()>> for F {}

#[doc(hidden)]
/// A callable made entirely of frame parameters.
///
/// ```
/// fn view(_: thrum::Frame, _: thrum::Tick) {}
/// let _ = thrum::__derive::FrameFunction::compile(view);
/// ```
#[diagnostic::on_unimplemented(
    message = "this is not a frame function",
    note = "A frame function returns nothing and takes up to eight parameters of `thrum docs interface`. One can be a `#[derive(Params)]` struct that holds more."
)]
pub trait FrameFunction<M>: FrameShape<crate::rule::Function<M>> {
    /// Compile the argument loans.
    ///
    /// ```
    /// use thrum::__derive::FrameFunction;
    /// let _ = (|| {}).compile();
    /// ```
    fn compile(self) -> FrameCallback;
}

#[doc(hidden)]
/// A frame function, or a nested tuple of them that run in the written order.
///
/// ```
/// use thrum::{Frame, Scene};
/// fn draw(_: Frame) {}
/// Scene::<()>::default().each_frame((draw, || {}));
/// ```
#[diagnostic::on_unimplemented(
    message = "this is not a frame function, or a tuple of them",
    note = "A frame function returns nothing and takes up to eight parameters of `thrum docs interface`. One can be a `#[derive(Params)]` struct that holds more. A tuple holds up to seven functions."
)]
pub trait FrameFunctions<M>: FrameShape<M> {
    /// Compile each function, in the written order.
    ///
    /// ```
    /// use thrum::__derive::FrameFunctions;
    /// let mut all = Vec::new();
    /// (|| {}, || {}).compile_into(&mut all);
    /// assert_eq!(all.len(), 2);
    /// ```
    fn compile_into(self, out: &mut Vec<FrameCallback>);
}

impl<M, F: FrameFunction<M>> FrameFunctions<crate::rule::Function<M>> for F {
    fn compile_into(self, out: &mut Vec<FrameCallback>) {
        out.push(self.compile());
    }
}

macro_rules! function_tuples {
    ($(($($ty:ident $marker:ident $binding:ident),+)),+ $(,)?) => {$(
        impl<$($ty: FrameShape<$marker>, $marker,)+>
            FrameShape<crate::rule::Group<($($marker,)+)>> for ($($ty,)+) {}

        impl<$($ty: FrameFunctions<$marker>, $marker,)+>
            FrameFunctions<crate::rule::Group<($($marker,)+)>> for ($($ty,)+)
        {
            fn compile_into(self, out: &mut Vec<FrameCallback>) {
                let ($($binding,)+) = self;
                $($binding.compile_into(out);)+
            }
        }
    )+};
}

function_tuples!((A MA a), (A MA a, B MB b), (A MA a, B MB b, C MC c),
    (A MA a, B MB b, C MC c, D MD d), (A MA a, B MB b, C MC c, D MD d, E ME e),
    (A MA a, B MB b, C MC c, D MD d, E ME e, F MF f),
    (A MA a, B MB b, C MC c, D MD d, E ME e, F MF f, G MG g));

#[doc(hidden)]
/// Published state and screen-local outputs for one frame invocation.
///
/// ```
/// fn view(_: &thrum::__derive::FrameContext<'_>) {}
/// ```
pub struct FrameContext<'a> {
    #[cfg(feature = "dev")]
    trace: Option<&'a HandlerTrace>,
    pub(crate) frame: Frame,
    pub(crate) world: &'a State,
    /// What the host of a match last confirmed, where the world is played ahead of it.
    pub(crate) confirmed: Option<&'a State>,
    pub(crate) names: &'a crate::scene::Names,
    pub(crate) events: &'a EventRing,
    /// The last [moment](events) that this picture has reached.
    pub(crate) reached: u64,
    pub(crate) page: &'a thrum_core::sim::PublicationPage,
    /// Where the picture's entities stand.
    pub(crate) standing: standing::Standing<'a>,
    pub(crate) alpha: f32,
    #[cfg(feature = "multiplayer")]
    pub(crate) predicted_events: &'a crate::game::multiplayer::prediction::ScreenEmissions,
    pub(crate) pose_cuts: &'a std::collections::HashSet<crate::Entity>,
    pub(crate) screens: &'a Values,
    pub(crate) requested_pause: &'a std::cell::Cell<Option<bool>>,
    tool_hold: Option<bool>,
    pub(crate) player: crate::Player,
    pub(crate) replies: &'a RefCell<Vec<crate::input::offer::Reply>>,
    pub(crate) outbox: &'a RefCell<VecDeque<crate::input::command::Message>>,
    pub(crate) outbox_closed: bool,
    #[cfg(feature = "multiplayer")]
    pub(crate) session: &'a crate::game::multiplayer::screen::ScreenSession,
    interface: &'a RefCell<ui::Interface>,
    offered: menu::Offered<'a>,
    /// Whether the scene has a [`PauseMenu`].
    has_menu: bool,
    asked_options: &'a RefCell<Vec<crate::runtime::ValueRef>>,
    window: &'a RefCell<window::Window>,
    requested_scene: &'a RefCell<Option<crate::runtime::ValueRef>>,
    pub(crate) saves: &'a crate::game::save::Storage,
    pub(crate) save_content: &'a crate::content::Catalog,
    pub(crate) save_prefabs: &'a crate::prefab::Catalog,
    pub(crate) save_requests: &'a RefCell<Vec<crate::save::params::SaveRequest>>,
    pub(crate) requested_restore: &'a RefCell<Option<crate::save::params::RestoreRequest>>,
    #[cfg(feature = "multiplayer")]
    pub(crate) match_saves: &'a crate::save::params::ScreenSaveAccess,
    pub(crate) input: &'a input::ScreenInput,
    seats: &'a seats::Seats,
    pub(crate) looks: &'a RefCell<look::Looks>,
    pub(crate) speaker: &'a RefCell<crate::sound::Speaker>,
}

type Runtime = thrum_core::sim::GameRuntime<crate::runtime::Authority>;

/// What one picture shows its frame functions of the world, and how far it has got.
#[derive(Clone, Copy)]
pub(crate) struct Picture<'a> {
    pub(crate) world: &'a State,
    /// What the host of a match last confirmed, where the world is played ahead of it.
    pub(crate) confirmed: Option<&'a State>,
    pub(crate) names: &'a crate::scene::Names,
    pub(crate) events: &'a EventRing,
    /// The last [moment](events) that it has reached.
    pub(crate) reached: u64,
    pub(crate) frame: Frame,
    pub(crate) runtime: &'a Runtime,
    pub(crate) page: &'a thrum_core::sim::PublicationPage,
    pub(crate) alpha: f32,
    pub(crate) saves: (
        &'a crate::game::save::Storage,
        &'a crate::content::Catalog,
        &'a crate::prefab::Catalog,
    ),
    pub(crate) offered: menu::Offered<'a>,
}

#[derive(Default)]
#[doc(hidden)]
/// One frame function's place in the event stream.
///
/// ```
/// let _ = thrum::__derive::EventCursor::default();
/// ```
pub struct EventCursor {
    /// The last [moment](events) it read.
    last: Option<u64>,
    branch: u64,
    baseline: Option<std::sync::Arc<EventCounts>>,
}

impl EventCursor {
    /// How far a picture reads that has reached this moment. A clock that goes on after a pause can
    /// show a tick from its middle again, and nothing is read twice for that.
    fn reaches(&self, reached: u64) -> u64 {
        self.last.map_or(reached, |last| last.max(reached))
    }
}

#[doc(hidden)]
/// Something a frame function reads and its scene has to provide.
///
/// ```
/// let _needs: Vec<thrum::__derive::Need> = Vec::new();
/// ```
#[derive(Clone, Copy)]
pub struct Need {
    /// Whether a scene without it is refused.
    pub(crate) optional: bool,
    pub(crate) kind: NeedKind,
    pub(crate) id: std::any::TypeId,
    pub(crate) name: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NeedKind {
    Phase,
    Resource,
    /// The records a frame function reads.
    Content,
    /// The action map a frame function reads, and the input context it works in.
    Actions(Option<InputContext>),
    /// The events a frame function reads, which some rule has to send.
    Event,
    /// The offers a frame function shows, which some rule has to open.
    Offer,
    /// A parameter that draws in a 2D game alone.
    Flat,
    /// A parameter that draws in a 3D game alone.
    Deep,
    /// Where the pointer is.
    Pointer,
}

impl Need {
    pub(crate) fn of<T: ?Sized + 'static>(kind: NeedKind) -> Self {
        Self {
            kind,
            optional: false,
            id: std::any::TypeId::of::<T>(),
            name: crate::names::type_name::<T>(),
        }
    }

    pub(crate) fn draws3d(&self) -> bool {
        self.id == std::any::TypeId::of::<draw3d::Draw3d<'static>>()
    }
}

#[doc(hidden)]
/// An argument lent to a frame function for one picture.
///
/// ```
/// use thrum::__derive::FrameArgument;
/// assert!(!<thrum::Frame as FrameArgument>::READS_EVENTS);
/// ```
#[diagnostic::on_unimplemented(
    message = "T0102: a frame function cannot take `{Self}`",
    label = "this parameter is not one a frame function can take",
    note = "It reads what a picture shows and edits the screen: `Query`, `Res`, `Phase`, `Events`, `Frame`, `Ui`, `Screen`, `Shown`, `Draw2d` and the rest of `thrum docs interface`.",
    note = "To change the world, send a `Command` with `Outbox` and read it in a rule, or move the work into a rule.",
    note = "A struct of parameters needs `#[derive(Params)]`, and holds what a frame function takes and nothing that changes the world."
)]
pub trait FrameArgument {
    /// Storage kept by the invocation.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// let _: <thrum::Frame as FrameArgument>::Scratch = ();
    /// ```
    type Scratch: Default + Send;
    /// The argument with the lifetime of the invocation.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// fn frame(_: <thrum::Frame as FrameArgument>::Item<'_>) {}
    /// ```
    type Item<'a>;

    /// Whether this parameter reads the event ring.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// fn uses_events<A: FrameArgument>() -> bool { A::READS_EVENTS }
    /// ```
    const READS_EVENTS: bool = false;
    /// Whether this parameter describes the interface.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// fn draws_ui<A: FrameArgument>() -> bool { A::USES_UI }
    /// assert!(draws_ui::<thrum::Ui>());
    /// ```
    const USES_UI: bool = false;
    /// A pointer capture binding, if any.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// assert_eq!(<thrum::Frame as FrameArgument>::CAPTURE, (None, false));
    /// ```
    const CAPTURE: (Option<InputContext>, bool) = (None, false);

    /// One screen value required by an individual parameter.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// assert!(<thrum::Frame as FrameArgument>::screen().is_none());
    /// ```
    fn screen() -> Option<MakeValue> {
        None
    }

    /// Screen values required by the parameter.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// let mut values = Vec::new();
    /// <thrum::Frame as FrameArgument>::screens(&mut values);
    /// assert!(values.is_empty());
    /// ```
    fn screens(values: &mut Vec<MakeValue>) {
        values.extend(Self::screen());
    }

    /// Pointer capture bindings required by the parameter.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// let mut bindings = Vec::new();
    /// <thrum::Frame as FrameArgument>::captures(&mut bindings);
    /// assert!(bindings.is_empty());
    /// ```
    fn captures(bindings: &mut Vec<(Option<InputContext>, bool)>) {
        if Self::CAPTURE.1 {
            bindings.push(Self::CAPTURE);
        }
    }

    /// Touch control bindings declared by the parameter's action map.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// let mut bindings = Vec::new();
    /// <thrum::Frame as FrameArgument>::touch_bindings(&mut bindings);
    /// assert!(bindings.is_empty());
    /// ```
    fn touch_bindings(_bindings: &mut Vec<(Option<InputContext>, &'static [touch::TouchBinding])>) {
    }

    /// The action maps the parameter reads.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// let mut maps = Vec::new();
    /// <thrum::Frame as FrameArgument>::actions(&mut maps);
    /// assert!(maps.is_empty());
    /// ```
    fn actions(_maps: &mut Vec<actions::ActionMap>) {}

    /// Columns this argument reads from the published world.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// let mut columns = Vec::new();
    /// <thrum::Frame as FrameArgument>::columns(&mut columns);
    /// assert!(columns.is_empty());
    /// ```
    fn columns(_: &mut Vec<crate::rule::access::Column>) {}

    /// What the scene has to provide for this argument.
    ///
    /// ```
    /// use thrum::__derive::FrameArgument;
    /// let mut needs = Vec::new();
    /// <thrum::Frame as FrameArgument>::needs(&mut needs);
    /// assert!(needs.is_empty());
    /// ```
    fn needs(_: &mut Vec<Need>) {}

    /// Prepare and lend the argument.
    ///
    /// ```
    /// use thrum::__derive::{FrameArgument, FrameContext, EventCursor};
    /// fn take_frame(context: &FrameContext, cursor: &EventCursor) -> thrum::Result<thrum::Frame> {
    ///     thrum::Frame::item(&mut (), context, cursor)
    /// }
    /// ```
    ///
    /// # Errors
    /// The requested view could not be prepared.
    fn item<'a>(
        scratch: &'a mut Self::Scratch,
        context: &'a FrameContext<'_>,
        cursor: &EventCursor,
    ) -> Result<Self::Item<'a>>;
}

impl FrameArgument for Frame {
    type Scratch = ();
    type Item<'a> = Self;

    fn item<'a>((): &'a mut (), context: &'a FrameContext<'_>, _: &EventCursor) -> Result<Self> {
        Ok(context.frame)
    }
}

/// The player of this screen, for a frame function that shows one player what is theirs.
///
/// ```
/// use thrum::prelude::*;
/// fn no_own_body(me: Me, mut shown: Shown<Model>) {
///     if let Some(character) = me.character() {
///         shown.of(character).hide();
///     }
/// }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Me {
    player: crate::Player,
    character: Option<crate::Entity>,
}

impl Me {
    /// The player who looks at this screen.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Gun { owner: Player }
    /// fn mine(me: Me, gun: &Gun) -> bool { gun.owner == me.player() }
    /// ```
    pub const fn player(self) -> crate::Player {
        self.player
    }

    /// Their character, as the world has it, or `None` while they have none.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Health(u32);
    /// fn health(me: Me, all: Query<&Health>) -> Option<u32> { Some(all.get(me.character())?.0) }
    /// ```
    pub const fn character(self) -> Option<crate::Entity> {
        self.character
    }
}

impl FrameArgument for Me {
    type Scratch = ();
    type Item<'a> = Self;

    fn item<'a>((): &'a mut (), context: &'a FrameContext<'_>, _: &EventCursor) -> Result<Self> {
        Ok(Self {
            player: context.player,
            character: crate::Players(&context.world.roster).character(context.player),
        })
    }
}

impl FrameArgument for Tick {
    type Scratch = ();
    type Item<'a> = Self;

    fn item<'a>((): &'a mut (), context: &'a FrameContext<'_>, _: &EventCursor) -> Result<Self> {
        Ok(context.frame.tick)
    }
}

impl<T: Data> FrameArgument for Res<'_, T> {
    type Scratch = ();
    type Item<'a> = Res<'a, T>;

    fn needs(needs: &mut Vec<Need>) {
        needs.push(Need::of::<T>(NeedKind::Resource));
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Res<'a, T>> {
        let confirmed = context.confirmed.and_then(State::resource::<T>);
        let value = context.world.resource::<T>().ok_or_else(|| {
            Error::invalid(
                crate::names::type_name::<T>(),
                "the published world has no such resource",
            )
        })?;
        Ok(Res::guessed(value, confirmed))
    }
}

impl<T: Data> FrameArgument for Option<Res<'_, T>> {
    type Scratch = ();
    type Item<'a> = Option<Res<'a, T>>;

    fn needs(needs: &mut Vec<Need>) {
        needs.push(Need {
            optional: true,
            ..Need::of::<T>(NeedKind::Resource)
        });
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Option<Res<'a, T>>> {
        let confirmed = context.confirmed.and_then(State::resource::<T>);
        let value = context.world.resource::<T>();
        Ok(value.map(|value| Res::guessed(value, confirmed)))
    }
}

impl<P: crate::PhaseType> FrameArgument for Option<crate::Phase<'_, P>> {
    type Scratch = crate::scene::PhaseRequests<P>;
    type Item<'a> = Option<crate::Phase<'a, P>>;

    fn item<'a>(
        scratch: &'a mut Self::Scratch,
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Self::Item<'a>> {
        let phase =
            crate::Phase::published(scratch, context.world, context.names, context.frame.tick);
        Ok(phase.ok())
    }
}

impl<P: crate::PhaseType> FrameArgument for crate::Phase<'_, P> {
    type Scratch = crate::scene::PhaseRequests<P>;
    type Item<'a> = crate::Phase<'a, P>;

    fn needs(needs: &mut Vec<Need>) {
        needs.push(Need::of::<P>(NeedKind::Phase));
    }

    fn item<'a>(
        scratch: &'a mut Self::Scratch,
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Self::Item<'a>> {
        crate::Phase::published(scratch, context.world, context.names, context.frame.tick)
    }
}

impl<T: crate::ContentType> FrameArgument for crate::Content<'_, T> {
    type Scratch = ();
    type Item<'a> = crate::Content<'a, T>;

    fn needs(needs: &mut Vec<Need>) {
        needs.push(Need::of::<T>(NeedKind::Content));
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Self::Item<'a>> {
        Ok(context.save_content.read())
    }
}

impl FrameArgument for crate::Players<'_> {
    type Scratch = ();
    type Item<'a> = crate::Players<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Self::Item<'a>> {
        Ok(crate::Players(&context.world.roster))
    }
}

impl FrameArgument for Pause<'_> {
    type Scratch = ();
    type Item<'a> = Pause<'a>;

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Pause<'a>> {
        Ok(Pause {
            current: context
                .world
                .pause
                .as_ref()
                .and_then(|pause| pause.shown(context.tool_hold)),
            requested: context.requested_pause,
        })
    }
}

impl<T: Default + Send + 'static> FrameArgument for Screen<'_, T> {
    type Scratch = ();
    type Item<'a> = Screen<'a, T>;

    fn screen() -> Option<MakeValue> {
        Some((std::any::TypeId::of::<T>(), || {
            RefCell::new(Box::new(T::default()))
        }))
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> Result<Screen<'a, T>> {
        let name = crate::names::type_name::<T>();
        let value = context.screens[&std::any::TypeId::of::<T>()]
            .try_borrow_mut()
            .map_err(|_| {
                Error::invalid(name, "this frame function already takes this screen value")
            })?;
        Ok(Screen(
            RefMut::map(value, |value| {
                value.downcast_mut().expect("typed screen value")
            }),
            #[cfg(feature = "dev")]
            context.trace,
        ))
    }
}

#[doc(hidden)]
/// Reusable event scratch for a frame function.
///
/// ```
/// use thrum::{Event, Events, __derive::FrameArgument};
/// #[derive(Event)] struct Point;
/// let _: <Events<'static, Point> as FrameArgument>::Scratch = Default::default();
/// ```
pub struct FrameEvents<E> {
    events: Vec<E>,
    #[cfg(feature = "multiplayer")]
    predicted_through: u64,
    /// Those the match has borne out, on a screen that hears of some before.
    #[cfg(feature = "multiplayer")]
    certain: Vec<E>,
    #[cfg(feature = "multiplayer")]
    certain_through: u64,
    /// The last [moment](events) it read, and the events of its type to there.
    moment: Option<u64>,
    read: u64,
    branch: u64,
}

impl<E> Default for FrameEvents<E> {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            #[cfg(feature = "multiplayer")]
            predicted_through: 0,
            #[cfg(feature = "multiplayer")]
            certain: Vec::new(),
            #[cfg(feature = "multiplayer")]
            certain_through: 0,
            moment: None,
            read: 0,
            branch: 0,
        }
    }
}

impl<E: Event> FrameArgument for Events<'_, E> {
    type Scratch = FrameEvents<E>;
    type Item<'a> = Events<'a, E>;
    const READS_EVENTS: bool = true;

    fn needs(needs: &mut Vec<Need>) {
        needs.push(Need::of::<E>(NeedKind::Event));
    }

    fn item<'a>(
        scratch: &'a mut FrameEvents<E>,
        context: &'a FrameContext<'_>,
        cursor: &EventCursor,
    ) -> Result<Events<'a, E>> {
        if scratch.branch != cursor.branch {
            scratch.moment = cursor.last;
            scratch.read = cursor
                .baseline
                .as_ref()
                .and_then(|counts| counts.get(&std::any::TypeId::of::<E>()))
                .copied()
                .unwrap_or(0);
            scratch.branch = cursor.branch;
        }
        let missed = context
            .events
            .read(cursor.last, cursor.reaches(context.reached), scratch);
        #[cfg(feature = "multiplayer")]
        context
            .predicted_events
            .append(&mut scratch.predicted_through, &mut scratch.events);
        #[cfg(feature = "multiplayer")]
        {
            scratch.certain.clear();
            context
                .predicted_events
                .append_certain(&mut scratch.certain_through, &mut scratch.certain);
            let certain = context.predicted_events.early;
            let certain = certain.then_some(scratch.certain.as_slice());
            Ok(Events(&scratch.events, missed, certain))
        }
        #[cfg(not(feature = "multiplayer"))]
        Ok(Events(&scratch.events, missed, None))
    }
}

impl FrameCallback {
    pub(crate) fn enter_scene(&mut self, tick: u64, before: &std::sync::Arc<EventCounts>) {
        self.set_event_cursor(tick.checked_sub(1).map(at_the_end), before);
    }

    pub(crate) const fn is_menu(&self) -> bool {
        self.is_menu
    }

    /// Whether it reads events and has yet to be told of one as far as this moment.
    pub(crate) fn waits_for(&self, events: &EventRing, through: u64) -> bool {
        self.reads_events && events.tells_between(self.cursor.last, through)
    }

    /// The types that the function takes as `Screen<T>`.
    #[cfg(feature = "dev")]
    pub(crate) fn screen_types(&self) -> impl Iterator<Item = std::any::TypeId> + '_ {
        self.screens.iter().map(|&(kind, _)| kind)
    }

    /// Whether the function takes `Screen<T>` for the type with this identity.
    pub(crate) fn takes_screen(&self, kind: std::any::TypeId) -> bool {
        self.screens.iter().any(|&(screen, _)| screen == kind)
    }

    fn set_event_cursor(&mut self, last: Option<u64>, baseline: &std::sync::Arc<EventCounts>) {
        if self.reads_events {
            self.cursor.last = last;
            self.cursor.branch = self.cursor.branch.wrapping_add(1);
            self.cursor.baseline = Some(std::sync::Arc::clone(baseline));
        }
    }

    pub(crate) fn rewind(
        &mut self,
        tick: u64,
        restored: &std::sync::Arc<EventCounts>,
        lost_counts: bool,
    ) {
        let end = at_the_end(tick);
        if lost_counts || self.cursor.last.is_some_and(|last| last > end) {
            self.set_event_cursor(Some(end), restored);
        }
    }
}

impl FrameCallback {
    /// One that does nothing and reads nothing yet.
    fn named(name: &'static str) -> Self {
        Self {
            name,
            call: Box::new(|_, _| Ok(())),
            screens: Vec::new(),
            needs: Vec::new(),
            cursor: EventCursor::default(),
            reads_events: false,
            #[cfg(all(
                feature = "ui",
                any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
            ))]
            uses_ui: false,
            columns: Vec::new(),
            capture: Vec::new(),
            touch: Vec::new(),
            actions: Vec::new(),
            is_menu: false,
        }
    }
}

impl<F: FnMut() + Send + 'static> FrameFunction<()> for F {
    fn compile(mut self) -> FrameCallback {
        FrameCallback {
            call: Box::new(move |_, _| {
                self();
                Ok(())
            }),
            ..FrameCallback::named(crate::names::type_name::<F>())
        }
    }
}

macro_rules! functions {
    ($(($($p:ident $v:ident $i:tt),+)),+ $(,)?) => {$(
        impl<F: FnMut($($p),+), $($p,)+> FrameShape<crate::rule::Function<($($p,)+)>> for F {}

        impl<F, $($p,)+> FrameFunction<($($p,)+)> for F
        where
            F: FnMut($($p),+) + for<'a> FnMut($($p::Item<'a>),+) + Send + 'static,
            $($p: FrameArgument + 'static,)+
        {
            fn compile(mut self) -> FrameCallback {
                let mut scratch: ($($p::Scratch,)+) = Default::default();
                let mut columns = Vec::new();
                let mut screens = Vec::new();
                let mut capture = Vec::new();
                let mut touch = Vec::new();
                let mut actions = Vec::new();
                let mut needs = Vec::new();
                $($p::columns(&mut columns); $p::screens(&mut screens); $p::captures(&mut capture); $p::touch_bindings(&mut touch); $p::actions(&mut actions); $p::needs(&mut needs);)+
                FrameCallback {
                    name: crate::names::type_name::<F>(),
                    call: Box::new(move |context, cursor| {
                        $(let $v = $p::item(&mut scratch.$i, context, cursor)?;)+
                        self($($v),+);
                        Ok(())
                    }),
                    screens,
                    needs,
                    cursor: EventCursor::default(),
                    reads_events: false $(|| $p::READS_EVENTS)+,
                    #[cfg(all(
                        feature = "ui",
                        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
                    ))]
                    uses_ui: false $(|| $p::USES_UI)+,
                    columns,
                    capture,
                    touch,
                    actions,
                    is_menu: false,
                }
            }
        }
    )+};
}

functions!((A a 0), (A a 0, B b 1), (A a 0, B b 1, C c 2),
    (A a 0, B b 1, C c 2, D d 3), (A a 0, B b 1, C c 2, D d 3, E e 4),
    (A a 0, B b 1, C c 2, D d 3, E e 4, G g 5),
    (A a 0, B b 1, C c 2, D d 3, E e 4, G g 5, H h 6),
    (A a 0, B b 1, C c 2, D d 3, E e 4, G g 5, H h 6, I i 7));

#[derive(Default)]
pub(crate) struct ScreenState {
    #[cfg(feature = "dev")]
    pub(crate) trace: Option<Box<HandlerTrace>>,
    values: Values,
    pub(crate) input: input::ScreenInput,
    /// Who sits at this machine, and the devices each has.
    pub(crate) seats: seats::Seats,
    pub(crate) looks: RefCell<look::Looks>,
    places: standing::Kept,
    pub(crate) speaker: RefCell<crate::sound::Speaker>,
    /// What the game's events did for its sound, once somebody listens to it.
    #[cfg(feature = "sound")]
    pub(crate) sounded: Option<events::Sounded>,
    pub(crate) requested_pause: std::cell::Cell<Option<bool>>,
    /// A tool holds the game's clock with the pause switch. The value is where the game's own
    /// switch would be, which is what its screen sees.
    pub(crate) tool_hold: Option<bool>,
    /// What went wrong in the game's own code, and whether the game waits for a correction.
    #[cfg(feature = "dev")]
    pub(crate) stopped: Option<Box<Stopped>>,
    /// The frame functions that failed, which are left out of the pictures until the game tries again.
    /// None in a game that no tool looks at, because that one ends.
    #[cfg(feature = "dev")]
    pub(crate) left_out: Option<Vec<&'static str>>,
    pub(crate) player: Option<crate::Player>,
    pub(crate) warned_commands: HashMap<usize, crate::input::command::Message>,
    /// What the maker is told once.
    #[cfg(feature = "multiplayer")]
    pub(crate) told: std::collections::HashSet<&'static str>,
    pub(crate) diagnostics: Vec<String>,
    pub(crate) replies: RefCell<Vec<crate::input::offer::Reply>>,
    pub(crate) outbox: RefCell<VecDeque<crate::input::command::Message>>,
    pub(crate) outbox_closed: bool,
    #[cfg(feature = "multiplayer")]
    pub(crate) session: crate::game::multiplayer::screen::ScreenSession,
    pub(crate) interface: RefCell<ui::Interface>,
    /// The options of the world with what waits to go there, as a menu of them changes them.
    pub(crate) asked_options: RefCell<Vec<crate::runtime::ValueRef>>,
    pub(crate) window: RefCell<window::Window>,
    pub(crate) requested_scene: RefCell<Option<crate::runtime::ValueRef>>,
    pub(crate) requested_restore: RefCell<Option<crate::save::params::RestoreRequest>>,
    #[cfg(feature = "multiplayer")]
    pub(crate) match_saves: crate::save::params::ScreenSaveAccess,
    pub(crate) save_requests: RefCell<Vec<crate::save::params::SaveRequest>>,
    pub(crate) seconds: f32,
    pub(crate) seconds_f64: f64,
    /// The last picture's two clocks, `thrum.time` and `thrum.scene_time` in its sprite shader.
    pub(crate) shader_clocks: [f32; 2],
    pub(crate) last_page: Option<(thrum_core::sim::SnapshotId, u64)>,
    pub(crate) since_tick: f32,
    /// The world that the last picture showed: its branch, and its time in ticks.
    shown_world: Option<(u64, f64)>,
    #[cfg(feature = "multiplayer")]
    pub(crate) predicted_events: crate::game::multiplayer::prediction::ScreenEmissions,
    #[cfg(feature = "multiplayer")]
    pub(crate) prediction: crate::game::multiplayer::prediction::Presentation,
    pub(crate) pending_pose_cuts: std::collections::HashSet<crate::Entity>,
    #[cfg(all(
        feature = "play",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) observed: std::time::Duration,
    /// Cuts the camera rig has not yet shown in a submitted picture.
    pub(crate) pending_camera_cuts: std::collections::HashSet<crate::Entity>,
    pub(crate) submitted_camera_character: Option<crate::Entity>,
    /// The character the rig followed in the last drawn picture.
    pub(crate) drawn_camera_character: Option<crate::Entity>,
    /// The next picture lands the rig on its target, as a shot's picture,
    /// which stands alone with no picture before it in its run.
    pub(crate) snap_camera: bool,
    /// The next picture keeps the rig where the last one left it although it
    /// has no screen time of its own: a trace's picture after its tick, in a
    /// recording whose own pictures gave the rig a place (WP117). A cut still
    /// lands it.
    pub(crate) keep_camera: bool,
    /// Where the last picture of a 3D scene was seen from.
    pub(crate) view3d: Option<camera3d::View>,
    /// Where the last picture of a 3D scene was heard from: its view before any kick or shake.
    pub(crate) heard3d: Option<camera3d::View>,
    /// The weight of what this screen holds in front of that view.
    pub(crate) sway: held::Sway,
    /// The fraction between ticks the last picture was drawn at.
    pub(crate) drawn_alpha: Option<f32>,
    /// Counts the cuts of the 3D view: a picture after a cut keeps nothing of the one before.
    pub(crate) view3d_cuts: u64,
    /// The figures of a 3D scene, on this screen alone.
    pub(crate) figures: crate::game::figures::Figures,
    /// The window size a windowless test draws its pictures for.
    pub(crate) test_window: Option<[f32; 2]>,
}

impl ScreenState {
    /// Show the next picture at this many seconds of the screen's clock.
    pub(crate) fn set_clock(&mut self, seconds: f64) {
        self.seconds_f64 = seconds;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "screen clock exposed as f32"
        )]
        {
            self.seconds = seconds as f32;
        }
    }

    /// Where the world's entities stand on this screen.
    pub(crate) fn standing<'a>(
        &'a self,
        world: &'a State,
        runtime: &'a Runtime,
        source: standing::Source<'a>,
    ) -> standing::Standing<'a> {
        standing::Standing::new(
            world,
            runtime,
            source,
            #[cfg(feature = "multiplayer")]
            &self.prediction,
            &self.places,
        )
    }

    /// Going back in time leaves no kick or mark of what has not happened yet.
    pub(crate) fn drop_kicks(&mut self) {
        let looks = self.looks.get_mut();
        looks.models.still();
        if let Some(drawn) = &mut looks.drawn3d {
            drawn.rewind();
        }
        if let Some(mut camera) = self.value::<crate::Camera3d>() {
            camera.still();
            self.set_value(camera);
        }
        if let Some(mut lens) = self.value::<crate::Lens>() {
            lens.still();
            self.set_value(lens);
        }
    }

    /// The screen's own clocks go on by a picture's time.
    pub(crate) fn clocks_go_on(&mut self, dt: f32) {
        self.since_tick += dt;
        self.set_clock(self.seconds_f64 + f64::from(dt));
    }

    /// How far a picture with no word of its own is from the last tick to this one.
    pub(crate) fn way_through(&self, tick: Tick) -> f32 {
        #[cfg(feature = "multiplayer")]
        if self.prediction.whole.on() {
            return self.prediction.whole.alpha();
        }
        (self.since_tick / tick.dt().float()).clamp(0.0, 1.0)
    }

    /// The world as the host of a match last confirmed it, on a screen that shows it further on.
    #[cfg_attr(
        not(feature = "multiplayer"),
        expect(clippy::unused_self, reason = "only a match is confirmed")
    )]
    pub(crate) fn confirmed_state<'a, R>(
        &self,
        history: &'a thrum_core::sim::RuntimeHistory<State, R>,
    ) -> Option<&'a State> {
        #[cfg(feature = "multiplayer")]
        let guessed = self.prediction.whole.guessed();
        #[cfg(not(feature = "multiplayer"))]
        let guessed = 0;
        (guessed != 0).then(|| history.state_behind(guessed))?
    }

    /// How many seconds the world went on from the last picture to this one, which is none while it
    /// stands still, or `None` when what the last one showed does not lead up to this.
    pub(crate) fn world_went(&mut self, frame: Frame, timeline: u64) -> Option<f32> {
        // A world played ahead of its match goes over the same ticks again, which its pictures do not.
        #[cfg(feature = "multiplayer")]
        let timeline = timeline.wrapping_sub(self.prediction.whole.retaken());
        #[expect(clippy::cast_precision_loss, reason = "ticks of months are exact")]
        let now = frame.tick.number.0 as f64 - f64::from(frame.behind);
        let (branch, last) = self.shown_world.replace((timeline, now))?;
        #[expect(clippy::cast_possible_truncation, reason = "a few ticks")]
        let ticks = (now - last).max(0.0) as f32;
        (branch == timeline).then(|| ticks * frame.tick.dt().float())
    }

    pub(crate) fn reset_pose_cuts(&mut self) {
        self.pending_pose_cuts.clear();
        self.pending_camera_cuts.clear();
    }

    pub(crate) fn setting(
        &self,
        kind: std::any::TypeId,
    ) -> std::cell::Ref<'_, Box<dyn std::any::Any + Send>> {
        self.values[&kind].borrow()
    }

    pub(crate) fn setting_mut(&mut self, kind: std::any::TypeId) -> &mut dyn std::any::Any {
        self.values
            .get_mut(&kind)
            .expect("registered setting")
            .get_mut()
            .as_mut()
    }

    pub(crate) fn set_value<T: Send + 'static>(&mut self, value: T) {
        let kind = std::any::TypeId::of::<T>();
        if let Some(slot) = self.values.get_mut(&kind) {
            *slot
                .get_mut()
                .downcast_mut::<T>()
                .expect("typed screen value") = value;
        } else {
            self.values.insert(kind, RefCell::new(Box::new(value)));
        }
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn setting_clone<T: Clone + Send + 'static>(&self) -> Option<T> {
        let slot = self.values.get(&std::any::TypeId::of::<T>())?.borrow();
        slot.downcast_ref::<T>().cloned()
    }

    pub(crate) fn with_value<T: Send + 'static, R>(&self, read: impl FnOnce(Option<&T>) -> R) -> R {
        let slot = self
            .values
            .get(&std::any::TypeId::of::<T>())
            .map(RefCell::borrow);
        read(slot.as_ref().and_then(|slot| slot.downcast_ref::<T>()))
    }

    /// Whether a frame function of this screen takes a sound parameter.
    pub(crate) fn makes_sound(callbacks: &[FrameCallback]) -> bool {
        let kinds = [
            std::any::TypeId::of::<crate::sound::UsesSound>(),
            std::any::TypeId::of::<crate::Music>(),
            std::any::TypeId::of::<crate::Mix>(),
        ];
        callbacks.iter().any(|callback| {
            callback
                .screens
                .iter()
                .any(|(kind, _)| kinds.contains(kind))
        })
    }

    /// What a frame function that takes `Draw3d` brought with it.
    pub(crate) fn draws3d(callbacks: &[FrameCallback]) -> Option<draw3d::UsesDraw3d> {
        let kind = std::any::TypeId::of::<draw3d::UsesDraw3d>();
        let mut screens = callbacks.iter().flat_map(|callback| &callback.screens);
        let &(_, make) = screens.find(|(screen, _)| *screen == kind)?;
        let made = make().into_inner().downcast::<draw3d::UsesDraw3d>();
        made.ok().map(|made| *made)
    }

    /// Change a value this screen holds, if it has one.
    #[cfg(all(feature = "play", any(target_os = "macos", target_arch = "wasm32")))]
    pub(crate) fn change_value<T: Send + 'static>(&mut self, change: impl FnOnce(&mut T)) {
        let slot = self.values.get_mut(&std::any::TypeId::of::<T>());
        if let Some(value) = slot.and_then(|slot| slot.get_mut().downcast_mut::<T>()) {
            change(value);
        }
    }

    /// What this player needs of the engine to play in comfort.
    pub(crate) fn comfort(&self) -> Accessibility {
        self.with_value(|comfort: Option<&Accessibility>| comfort.cloned().unwrap_or_default())
    }

    /// How much of a camera's shake the player wants to see.
    pub(crate) fn shake(&self) -> f32 {
        self.comfort().shake
    }

    pub(crate) fn value<T: Copy + Send + 'static>(&self) -> Option<T> {
        let slot = self.values.get(&std::any::TypeId::of::<T>())?.borrow();
        slot.downcast_ref::<T>().copied()
    }

    pub(crate) fn wants_capture(
        &self,
        callbacks: &[FrameCallback],
        shared: impl Iterator<Item = (Option<InputContext>, bool)>,
    ) -> bool {
        self.input.needs_capture(
            shared.chain(
                callbacks
                    .iter()
                    .flat_map(|callback| callback.capture.iter().copied()),
            ),
        )
    }

    pub(crate) fn sync_touch_bindings(
        &mut self,
        callbacks: &[FrameCallback],
        shared: impl Iterator<Item = (Option<InputContext>, &'static [touch::TouchBinding])>,
    ) {
        self.input.sync_touch_bindings(
            shared.chain(
                callbacks
                    .iter()
                    .flat_map(|callback| callback.touch.iter().copied()),
            ),
        );
    }

    pub(crate) fn draw(&mut self, callbacks: &mut [FrameCallback], picture: Picture<'_>) -> Result {
        let Picture { frame, page, .. } = picture;
        let endpoint = (page.id(), page.timeline());
        self.last_page = Some(endpoint);
        let comfort = self.comfort();
        self.input.press_once(comfort.hold == Holding::PressOnce);
        self.looks.get_mut().flashes = look::Flashes(comfort.flashes);
        self.looks.get_mut().begin(frame.seconds());
        self.speaker.get_mut().begin();
        #[cfg(feature = "sound")]
        if self.speaker.get_mut().is_kept() {
            let sounded = self.sounded.get_or_insert_default();
            sounded.count(picture.events, picture.reached);
        }
        let device = self.input.device;
        self.interface.get_mut().begin(frame.dt(), device);
        self.seats.own.set(false);
        let (kind, initialize) = input::context_value();
        self.values.entry(kind).or_insert_with(initialize);
        let has_menu = callbacks.iter().any(|callback| callback.is_menu);
        self.call(callbacks.iter_mut(), has_menu, picture)?;
        self.interface.get_mut().settle();
        let value = self.values[&kind].borrow();
        let context = *value.downcast_ref::<InputContext>().expect("typed context");
        self.input.context(if self.interface.get_mut().modal() {
            InputContext::MODAL
        } else {
            context
        });
        self.input.finish_frame();
        let interface = self.interface.get_mut();
        interface.activation = None;
        interface.edits.clear();
        self.pending_pose_cuts.clear();
        Ok(())
    }

    /// Run frame functions for a picture, each with what it reads from there.
    pub(crate) fn call<'a>(
        &mut self,
        callbacks: impl Iterator<Item = &'a mut FrameCallback>,
        has_menu: bool,
        picture: Picture<'_>,
    ) -> Result {
        let Picture {
            world,
            confirmed,
            names,
            events,
            reached,
            frame,
            runtime,
            page,
            alpha,
            saves,
            offered,
        } = picture;
        for callback in callbacks {
            for &(kind, make) in &callback.screens {
                self.values.entry(kind).or_insert_with(make);
            }
            #[cfg(feature = "dev")]
            if (self.left_out.iter().flatten()).any(|name| *name == callback.name) {
                continue;
            }
            #[cfg(feature = "dev")]
            let observation = self.trace.as_ref().map(|trace| {
                trace
                    .lock()
                    .expect("frame trace")
                    .push(serde_json::json!({"handler":callback.name}));
                FrameEffects::before(self)
            });
            let context = FrameContext {
                #[cfg(feature = "dev")]
                trace: self.trace.as_deref(),
                frame,
                world,
                confirmed,
                names,
                events,
                reached,
                page,
                standing: self.standing(world, runtime, standing::Source::Page(page)),
                alpha,
                #[cfg(feature = "multiplayer")]
                predicted_events: &self.predicted_events,
                pose_cuts: &self.pending_pose_cuts,
                screens: &self.values,
                requested_pause: &self.requested_pause,
                tool_hold: self.tool_hold,
                requested_scene: &self.requested_scene,
                requested_restore: &self.requested_restore,
                #[cfg(feature = "multiplayer")]
                match_saves: &self.match_saves,
                save_requests: &self.save_requests,
                saves: saves.0,
                save_content: saves.1,
                save_prefabs: saves.2,
                interface: &self.interface,
                offered,
                has_menu,
                asked_options: &self.asked_options,
                window: &self.window,
                player: self.player.unwrap_or(crate::Player::FIRST),
                outbox: &self.outbox,
                outbox_closed: self.outbox_closed,
                #[cfg(feature = "multiplayer")]
                session: &self.session,
                replies: &self.replies,
                input: &self.input,
                seats: &self.seats,
                looks: &self.looks,
                speaker: &self.speaker,
            };
            context.speaker.borrow_mut().speaking = callback.name;
            #[cfg(feature = "sound")]
            let plays = context.speaker.borrow().plays();
            let at = At::picture(callback.name, page.id().tick);
            let call = || (callback.call)(&context, &mut callback.cursor);
            let ran = crate::fault::run(at, call).flatten();
            #[cfg(feature = "sound")]
            if let Some(sounded) = &mut self.sounded
                && self.speaker.get_mut().plays() > plays
            {
                sounded.played(callback, events, reached);
            }
            let fault = self.interface.get_mut().fault.take();
            if let Err(error) = ran.and_then(|()| fault.map_or(Ok(()), Err)) {
                let error = error.failed(at);
                #[cfg(feature = "dev")]
                if let Some(left_out) = &mut self.left_out {
                    // The rest of the picture is drawn without it.
                    left_out.push(callback.name);
                    self.interface.get_mut().leave_part();
                    self.stopped = Some(Box::new(Stopped::by(&error)));
                    continue;
                }
                return Err(error);
            }
            #[cfg(feature = "dev")]
            if let Some(before) = observation {
                before.record(self);
            }
            callback.cursor.last = Some(callback.cursor.reaches(reached));
            callback.cursor.baseline = None;
        }
        Ok(())
    }
}

#[cfg(feature = "dev")]
struct FrameEffects {
    commands: usize,
    replies: usize,
    saves: usize,
    pause: Option<bool>,
    scene: bool,
    context: InputContext,
}

#[cfg(feature = "dev")]
impl FrameEffects {
    fn before(screen: &ScreenState) -> Self {
        Self {
            commands: screen.outbox.borrow().len(),
            replies: screen.replies.borrow().len(),
            saves: screen.save_requests.borrow().len(),
            pause: screen.requested_pause.get(),
            scene: screen.requested_scene.borrow().is_some(),
            context: screen.value::<InputContext>().unwrap_or_default(),
        }
    }

    fn record(self, screen: &ScreenState) {
        use crate::Data;
        use serde_json::json;
        let mut rows = screen
            .trace
            .as_ref()
            .expect("tracing")
            .lock()
            .expect("frame trace");
        for msg in screen.outbox.borrow().iter().skip(self.commands) {
            rows.push(json!({"command":msg.name(),"fields":msg.value.read_fields(),"seat":msg.player.seat()}));
        }
        for r in screen.replies.borrow().iter().skip(self.replies) {
            rows.push(json!({"reply":r.key().1.dev_read(),"choice":r.choice().read_fields(),"seat":r.player.seat()}));
        }
        for save in screen.save_requests.borrow().iter().skip(self.saves) {
            rows.push(json!({"request":"save","type":save.name,"slot":format!("{:?}",save.slot)}));
        }
        if let Some(value) = screen.requested_pause.get()
            && self.pause != Some(value)
        {
            rows.push(json!({"request":if value{"pause"}else{"resume"}}));
        }
        if !self.scene
            && let Some(scene) = screen.requested_scene.borrow().as_ref()
        {
            rows.push(json!({"request":"scene","scene":scene.name(),"fields":scene.read_fields()}));
        }
        if let Some(context) = screen.value::<InputContext>()
            && context != self.context
        {
            rows.push(json!({"request":"context","before":self.context.0,"after":context.0}));
        }
    }
}
