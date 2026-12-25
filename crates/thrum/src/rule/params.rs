use std::any::TypeId;

use thrum_core::sim::{Executor, WorldRead, WorldTxn};

use crate::{
    Data, Entity, Error, Event, Num, Result, Tick,
    names::type_name,
    runtime::{Candidate, LiveDirectory},
};

use super::access::{Bindings, Exclusive, Kind, Loans, Parameter, Signature};

/// The parameter declarations collected by the SDK for a rule.
/// ```
/// use thrum::{Tick, __derive::{Param, ParameterList}};
/// let mut parameters = ParameterList::default();
/// Tick::describe("tick", &mut parameters);
/// ```
#[doc(hidden)]
#[derive(Default)]
pub struct ParameterList(pub(crate) Signature);

impl ParameterList {
    pub(crate) fn character<T: Data>(&mut self, name: &str, write: bool) {
        self.0.0.push(Parameter::Character(
            name.to_owned(),
            super::access::Column::of::<T>(),
            write,
        ));
    }

    /// Declare that a control parameter reads this player's action map.
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::{Actions, Button, Inputs, Player};
    /// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
    /// thrum::__derive::ParameterList::default().control_input::<Controls>("controls");
    /// ```
    pub fn control_input<A: crate::Actions>(&mut self, name: &str) {
        self.0.0.push(Parameter::Input(
            name.to_owned(),
            crate::input::frame::Map::of::<A>(),
            true,
        ));
    }

    /// Declare a resource that is taken where the scene has it.
    fn optional_resource<T: Data>(&mut self, name: &str, write: bool) {
        self.resource::<T>(name, write);
        if let Some(Parameter::Exclusive(_, access)) = self.0.0.last_mut() {
            (access.needed, access.provided) = (false, || None);
        }
    }

    pub(crate) fn resource<T: Data>(&mut self, name: &str, write: bool) {
        self.0.0.push(Parameter::Exclusive(
            name.to_owned(),
            Exclusive {
                kind: Kind::Resource,
                id: TypeId::of::<T>(),
                name: type_name::<T>(),
                write,
                needed: true,
                column: None,
                provided: || {
                    T::provided()
                        .map(|value| -> crate::runtime::ValueRef { std::sync::Arc::new(value) })
                },
            },
        ));
    }

    pub(crate) fn content<T: 'static>(&mut self) {
        self.0.0.push(Parameter::Content(TypeId::of::<T>()));
    }

    pub(crate) fn family(&mut self) {
        self.0.0.push(Parameter::Family);
    }

    pub(crate) fn phase<P: crate::PhaseType>(&mut self, name: &str) {
        let (id, kind) = (TypeId::of::<P>(), type_name::<P>());
        self.0.0.push(Parameter::Phase(name.to_owned(), id, kind));
    }

    pub(crate) fn writer<T: 'static>(&mut self, name: &str) {
        self.exclusive_writer::<T>(name, Kind::Writer);
    }

    pub(crate) fn event_writer<E: Event>(&mut self, name: &str) {
        self.exclusive_writer::<E>(name, Kind::EventWriter);
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn confirmed_only(&mut self, name: &'static str) {
        self.0.0.push(Parameter::ConfirmedOnly(name));
    }

    fn exclusive_writer<T: 'static>(&mut self, name: &str, kind: Kind) {
        self.0.0.push(Parameter::Exclusive(
            name.to_owned(),
            Exclusive {
                kind,
                id: TypeId::of::<T>(),
                name: type_name::<T>(),
                write: true,
                needed: true,
                column: None,
                provided: || None,
            },
        ));
    }
}

/// The view used to prepare rule parameters.
/// ```
/// use thrum::{Tick, __derive::{Param, ReadContext}};
/// fn prepare_tick(context: &ReadContext<'_>) -> thrum::Result {
///     Tick::read(&mut (), context)
/// }
/// ```
#[doc(hidden)]
pub struct ReadContext<'a> {
    pub(crate) world: Option<&'a WorldRead<'a>>,
    pub(crate) loans: Option<&'a Loans>,
    #[cfg(feature = "multiplayer")]
    pub(crate) controller: Option<&'a crate::game::multiplayer::prediction::Columns>,
    #[cfg(feature = "multiplayer")]
    pub(crate) controller_resources: Option<&'a crate::runtime::Resources>,
    pub(crate) columns: &'a [super::access::Column],
    pub(crate) bindings: &'a Bindings,
    pub(crate) entities: &'a LiveDirectory,
    pub(crate) executor: Executor,
    pub(crate) candidate: &'a Candidate,
    pub(crate) tick: Tick,
    pub(crate) name: &'a str,
    pub(crate) seed: u64,
    pub(crate) stage: crate::scene::Landing,
    pub(crate) names: &'a std::sync::Arc<crate::scene::Names>,
    pub(crate) stream: u64,
    pub(crate) run: u64,
    pub(crate) read_answers: crate::input::offer::ReadAnswers,
    pub(crate) player: Option<(crate::Player, Option<Entity>)>,
}

impl ReadContext<'_> {
    /// Copy this player's current action before calling its control function.
    ///
    /// # Errors
    /// This parameter was used outside a control function.
    #[doc(hidden)]
    ///
    /// ```
    /// use thrum::{Actions, Button, Inputs, Player};
    /// #[derive(Actions)] struct Controls { #[bind(Key::Space)] jump: Button }
    /// fn read(context: &thrum::__derive::ReadContext<'_>) -> thrum::Result<Controls> { context.control_input() }
    /// ```
    pub fn control_input<A: crate::Actions>(&self) -> Result<A> {
        let (player, _) = self.player.ok_or_else(|| character_only(self.name))?;
        let input = self.candidate.state.input.read::<A>(player.seat());
        if input.is_some_and(A::changed_by_a_press) {
            self.candidate.hear_a_hand();
        }
        Ok(input.cloned().unwrap_or_default())
    }

    pub(crate) fn character_component<T: Data>(&self) -> Result<T> {
        let (_, entity) = self.player.ok_or_else(|| character_only(self.name))?;
        #[cfg(feature = "multiplayer")]
        if let Some(columns) = self.controller {
            return columns.get::<T>().cloned().ok_or_else(|| {
                Error::invalid(
                    self.name,
                    format!("the character lacks {}", type_name::<T>()),
                )
            });
        }
        let world = self.world.expect("reading control parameter");
        entity
            .and_then(|entity| world.handle(entity.stable()))
            .and_then(|handle| {
                world
                    .with(self.bindings.read::<T>(), handle, |component| {
                        component.0.clone()
                    })
                    .ok()
            })
            .ok_or_else(|| {
                let who = entity.map_or_else(
                    || "the seat has no character with".to_owned(),
                    |entity| format!("the character, entity {entity}, lacks"),
                );
                Error::refused(
                    "T0234",
                    self.name,
                    format!("{who} {}", type_name::<T>()),
                    "Spawn or possess a character with the control function's components.",
                )
            })
    }
}

pub(crate) fn character_only(name: &str) -> Error {
    Error::refused(
        "T0235",
        name,
        "this parameter needs a player character",
        "Use it on a scene.players().control(..) or spawn(..) line.",
    )
}

/// The view used to submit a rule's changes.
/// ```
/// use thrum::{Tick, __derive::{Context, Param}};
/// fn submit_tick(context: &mut Context<'_, '_>) -> thrum::Result {
///     Tick::write(&mut (), context)
/// }
/// ```
#[doc(hidden)]
pub struct Context<'a, 'w> {
    pub(crate) world: Option<&'a mut WorldTxn<'w>>,
    #[cfg(feature = "multiplayer")]
    pub(crate) controller: Option<&'a mut crate::game::multiplayer::prediction::Columns>,
    #[cfg(feature = "multiplayer")]
    pub(crate) controller_resources: Option<&'a crate::runtime::Resources>,
    pub(crate) bindings: &'a Bindings,
    pub(crate) candidate: &'a mut Candidate,
    pub(crate) columns: &'a [super::access::Column],
    pub(crate) changes: &'a mut crate::entity::Changes,
    pub(crate) name: &'a str,
}

/// Implements one parameter or a struct of parameters accepted by a rule.
///
/// # Safety
///
/// An adapter must declare all of its accesses exactly once and delegate
/// preparation, lending and journaling to the same parameters and scratch in
/// the same order. A loan must stay within the invocation that prepared it.
/// Use `#[derive(Params)]` to implement these invariants.
/// ```
/// use thrum::{Tick, __derive::{Param, ParameterList}};
/// fn declare<P: Param>(list: &mut ParameterList) { P::describe("parameter", list); }
/// declare::<Tick>(&mut ParameterList::default());
/// ```
#[doc(hidden)]
#[expect(
    unsafe_code,
    reason = "parameter adapters preserve scoped column disjointness"
)]
#[diagnostic::on_unimplemented(
    message = "T0102: a rule cannot take `{Self}`",
    label = "this parameter is not one a rule can take",
    note = "It reads and changes the world: `Query`, `Res`, `ResMut`, `Entities`, `Emit`, `Events`, `Tick`, `Random` and the rest of `thrum docs rules`.",
    note = "Take `Ui`, `Outbox`, `Screen`, `Shown`, `Draw2d` or `Me` in a frame function registered with Scene::each_frame. A rule works for every player: in a `control` function, `me: Entity` is the character of the one it runs for.",
    note = "A struct of parameters needs `#[derive(Params)]`."
)]
pub unsafe trait Param {
    /// Reusable scratch for one rule parameter.
    /// ```
    /// use thrum::{Tick, __derive::Param};
    /// let _: <Tick as Param>::State = ();
    /// ```
    type State: Default + Send + 'static;

    /// The parameter lent to one invocation.
    /// ```
    /// use thrum::{Tick, __derive::Param};
    /// fn use_tick(tick: <Tick as Param>::Item<'_>) -> thrum::TickNumber { tick.number() }
    /// ```
    type Item<'t>;

    /// Declare the rule's accesses before compiling the schedule.
    /// ```
    /// use thrum::{Tick, __derive::{Param, ParameterList}};
    /// Tick::describe("tick", &mut ParameterList::default());
    /// ```
    fn describe(name: &str, list: &mut ParameterList);

    /// Prepare the parameter against the world at rule entry.
    ///
    /// # Errors
    /// The world cannot supply the parameter, such as an empty Single query.
    /// ```
    /// use thrum::{Tick, __derive::{Param, ReadContext}};
    /// fn prepare_tick(context: &ReadContext<'_>) -> thrum::Result {
    ///     Tick::read(&mut (), context)
    /// }
    /// ```
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result;

    /// Lend the prepared parameter to the rule.
    /// ```
    /// use thrum::{Tick, __derive::{Param, ReadContext}};
    /// fn tick(context: &ReadContext<'_>) -> Tick { Tick::item(&mut (), context) }
    /// ```
    fn item<'t>(state: &'t mut Self::State, context: &ReadContext<'_>) -> Self::Item<'t>;

    /// Journal any component references handed to the rule, including on unwind.
    ///
    /// # Errors
    /// Lent values must remain finite.
    /// ```
    /// use thrum::{Component, Query, __derive::{Context, Param}};
    /// #[derive(Component)] struct Health(u32);
    /// type Bodies = Query<'static, &'static mut Health>;
    /// fn journal(state: &mut <Bodies as Param>::State, context: &mut Context<'_, '_>) -> thrum::Result {
    ///     Bodies::journal(state, context)
    /// }
    /// ```
    fn journal(_: &mut Self::State, _: &mut Context<'_, '_>) -> Result {
        Ok(())
    }

    /// Submit the parameter's effects at the end of the rule.
    ///
    /// # Errors
    /// A proposed change is invalid.
    /// ```
    /// use thrum::{Resource, ResMut, __derive::{Context, Param}};
    /// #[derive(Resource)] struct Score(u32);
    /// type Points = ResMut<'static, Score>;
    /// fn submit(state: &mut <Points as Param>::State, context: &mut Context<'_, '_>) -> thrum::Result {
    ///     Points::write(state, context)
    /// }
    /// ```
    fn write(_: &mut Self::State, _: &mut Context<'_, '_>) -> Result {
        Ok(())
    }
}

/// A parameter suitable for a read-only condition or duration.
/// ```
/// use thrum::{Tick, __derive::ReadOnly};
/// fn require_read_only<P: ReadOnly>() {}
/// require_read_only::<Tick>();
/// ```
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "T0240: `{Self}` is not a read-only rule parameter",
    note = "A spawn function or condition may only read the world. Move writes to an ordinary rule."
)]
pub trait ReadOnly: Param {}

// SAFETY: A shared control reference lends a copy in this parameter's scratch.
#[expect(unsafe_code, reason = "trusted SDK control adapter")]
unsafe impl<T: Data> Param for &T {
    type State = Option<T>;
    type Item<'t> = &'t T;
    fn describe(name: &str, list: &mut ParameterList) {
        T::describe_control(name, list);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = Some(T::read_control(context)?);
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Self::Item<'t> {
        state.as_ref().expect("prepared control component")
    }
}

// SAFETY: This is a private scratch copy until the only exclusive write is journaled.
#[expect(unsafe_code, reason = "trusted SDK control adapter")]
unsafe impl<T: crate::data::WritableComponent> Param for &mut T {
    type State = Option<(Entity, Option<thrum_core::Handle>, T)>;
    type Item<'t> = &'t mut T;
    fn describe(name: &str, list: &mut ParameterList) {
        list.character::<T>(name, true);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        let value = context.character_component::<T>()?;
        let entity = context
            .player
            .and_then(|(_, entity)| entity)
            .expect("prepared character");
        let handle = context
            .world
            .map(|world| world.handle(entity.stable()).expect("live character"));
        *state = Some((entity, handle, value));
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Self::Item<'t> {
        let (entity, _, value) = state.as_mut().expect("prepared control component");
        if crate::space::path::tracks::<T>() {
            crate::space::path::lend(value, *entity);
        }
        value
    }
    fn journal(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        if let Some((entity, _, value)) = state.as_ref()
            && context.candidate.tracks_paths()
        {
            crate::space::path::submit(value, *entity, context.candidate);
        }
        let (_, handle, mut value) = state.take().expect("prepared control component");
        #[cfg(feature = "multiplayer")]
        if let Some(columns) = &mut context.controller {
            crate::runtime::check_value(&value)?;
            columns.set(value);
            return Ok(());
        }
        let handle = handle.expect("live character");
        let written = std::iter::once((handle, &mut value));
        let reshaped = crate::physics::settle_written(context, written)?;
        let permit = context.bindings.write::<T>();
        // SAFETY: The registered control projection exclusively owns this character
        // row, and all references to the world from the rule have ended.
        unsafe {
            context
                .world
                .as_mut()
                .expect("control world")
                .apply_rule_column(
                    permit,
                    std::iter::once((handle, crate::data::Stored(value))),
                    thrum_core::profile::StateEncode::is_finite,
                )
        }
        .map_err(|error| Error::invalid(context.name, error.to_string()))?;
        if let Some(write) = reshaped {
            write(context)?;
        }
        Ok(())
    }
}

// SAFETY: This adapter copies the spawn's identity without any world loan.
#[expect(unsafe_code, reason = "trusted SDK character adapter")]
unsafe impl Param for crate::Joined {
    type State = Option<Self>;
    type Item<'t> = Self;
    fn describe(name: &str, list: &mut ParameterList) {
        list.0.0.push(Parameter::SpawnIdentity(name.to_owned()));
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        let (player, _) = context.player.ok_or_else(|| character_only(context.name))?;
        *state = Some(Self { player });
        Ok(())
    }
    fn item(state: &mut Self::State, _: &ReadContext<'_>) -> Self {
        state.expect("prepared spawn identity")
    }
}

impl ReadOnly for crate::Joined {}

// SAFETY: The current character's identity is a value.
#[expect(unsafe_code, reason = "trusted SDK character adapter")]
unsafe impl Param for Entity {
    type State = Option<Self>;
    type Item<'t> = Self;
    fn describe(name: &str, list: &mut ParameterList) {
        list.0.0.push(Parameter::CharacterIdentity(name.to_owned()));
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = Some(
            context
                .player
                .and_then(|(_, entity)| entity)
                .ok_or_else(|| character_only(context.name))?,
        );
        Ok(())
    }
    fn item(state: &mut Self::State, _: &ReadContext<'_>) -> Self {
        state.expect("prepared character identity")
    }
}

/// Read a game resource, a scene resource, or the current scene's value.
/// ```
/// use thrum::{Res, Resource};
/// #[derive(Resource)] struct Score(u32);
/// fn score(score: Res<Score>) -> u32 { score.0 }
/// ```
///
/// Where nothing provides it, the scene is refused. A function that several scenes share takes
/// `Option<Res<Score>>`, which is `None` in a scene without it.
pub struct Res<'t, T: Data>(&'t T, Option<&'t T>);

impl<'t, T: Data> Res<'t, T> {
    pub(crate) fn new(value: &'t T) -> Self {
        Self(value, None)
    }

    /// The value, and what it was when the host last confirmed it.
    pub(crate) fn guessed(value: &'t T, confirmed: Option<&'t T>) -> Self {
        Self(value, confirmed)
    }

    /// The value as the host of a match last confirmed it, for a picture that must never take anything back,
    /// such as the score on the board. A guest's world is played ahead of the host, and a goal in it can still turn
    /// out to be a miss. Everywhere else, in a rule too, this is the value itself.
    ///
    /// ```
    /// use thrum::{Res, Resource, Ui};
    /// #[derive(Resource)] struct Score(u32);
    /// fn board(mut ui: Ui<'_>, score: Res<'_, Score>) {
    ///     ui.top_center(|ui| ui.text(format!("{}", score.confirmed().0)));
    /// }
    /// ```
    pub fn confirmed(&self) -> &T {
        self.1.unwrap_or(self.0)
    }
}

impl<T: Data> std::ops::Deref for Res<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0
    }
}

/// Read and change a game or scene resource.
/// ```
/// use thrum::{ResMut, Resource};
/// #[derive(Resource)] struct Score(u32);
/// fn point(mut score: ResMut<Score>) { score.0 += 1; }
/// ```
///
/// `Option<ResMut<Score>>` is `None` in a scene without it, where this one is refused.
pub struct ResMut<'t, T: crate::Resource>(&'t mut T);

impl<T: crate::Resource> std::ops::Deref for ResMut<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0
    }
}

impl<T: crate::Resource> std::ops::DerefMut for ResMut<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.0
    }
}

/// How to give a scene the resource that a rule names.
pub(crate) fn provide_hint(kind: TypeId) -> &'static str {
    if kind == TypeId::of::<crate::Weather>() {
        "Give the scene weather: scene.weather(Weather::fair())."
    } else if kind == TypeId::of::<crate::Noises3d>() {
        "Name walkers3d::step in scene.rules, after the rules that make noises. It brings them and hears them."
    } else {
        "Register it with scene.resource(..) or Game::resource(..)."
    }
}

fn get_resource<T: Data>(value: Option<&T>, name: &str) -> Result<T> {
    value.cloned().ok_or_else(|| {
        Error::refused(
            "T0201",
            name,
            format!("resource {} has no value in this scene", type_name::<T>()),
            provide_hint(TypeId::of::<T>()),
        )
    })
}

// SAFETY: This parameter only lends its typed resource scratch.
#[expect(unsafe_code, reason = "trusted SDK resource adapter")]
unsafe impl<T: Data> Param for Res<'_, T> {
    type State = Option<T>;
    type Item<'t> = Res<'t, T>;
    fn describe(name: &str, list: &mut ParameterList) {
        list.resource::<T>(name, false);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = Some(get_resource(resource_now(context), context.name)?);
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Res<'t, T> {
        Res::new(state.as_ref().expect("resource was prepared"))
    }
}

impl<T: Data> ReadOnly for Res<'_, T> {}

// SAFETY: This parameter only lends its typed resource scratch.
#[expect(unsafe_code, reason = "trusted SDK resource adapter")]
unsafe impl<T: Data> Param for Option<Res<'_, T>> {
    type State = Option<T>;
    type Item<'t> = Option<Res<'t, T>>;
    fn describe(name: &str, list: &mut ParameterList) {
        list.optional_resource::<T>(name, false);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = resource_now(context).cloned();
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Option<Res<'t, T>> {
        state.as_ref().map(Res::new)
    }
}

impl<T: Data> ReadOnly for Option<Res<'_, T>> {}

/// The value a rule reads, if its scene or the match it is played ahead for has one.
fn resource_now<'a, T: Data>(context: &ReadContext<'a>) -> Option<&'a T> {
    let value = context.candidate.state.resource::<T>();
    #[cfg(feature = "multiplayer")]
    let value = value.or_else(|| {
        context
            .controller_resources
            .and_then(crate::runtime::Resources::get::<T>)
    });
    value
}

// SAFETY: This parameter only lends its typed resource scratch.
#[expect(unsafe_code, reason = "trusted SDK resource adapter")]
unsafe impl<T: crate::Resource> Param for ResMut<'_, T> {
    type State = Option<T>;
    type Item<'t> = ResMut<'t, T>;
    fn describe(name: &str, list: &mut ParameterList) {
        list.resource::<T>(name, true);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = Some(get_resource(
            context.candidate.state.resources.get::<T>(),
            context.name,
        )?);
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> ResMut<'t, T> {
        ResMut(state.as_mut().expect("resource was prepared"))
    }
    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        put_back(state.take().expect("resource was prepared"), context)
    }
}

// SAFETY: This parameter only lends its typed resource scratch.
#[expect(unsafe_code, reason = "trusted SDK resource adapter")]
unsafe impl<T: crate::Resource> Param for Option<ResMut<'_, T>> {
    type State = Option<T>;
    type Item<'t> = Option<ResMut<'t, T>>;
    fn describe(name: &str, list: &mut ParameterList) {
        list.optional_resource::<T>(name, true);
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        *state = context.candidate.state.resources.get::<T>().cloned();
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Option<ResMut<'t, T>> {
        state.as_mut().map(ResMut)
    }
    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        state
            .take()
            .map_or(Ok(()), |value| put_back(value, context))
    }
}

/// Keep what a rule made of a resource.
fn put_back<T: crate::Resource>(mut value: T, context: &mut Context<'_, '_>) -> Result {
    crate::runtime::check_value(&value)?;
    let any: &mut dyn std::any::Any = &mut value;
    let resources = &context.candidate.state.resources;
    if let Some(physics) = any.downcast_mut::<crate::Physics2d>()
        && let Some(current) = resources.get::<crate::Physics2d>()
    {
        physics.keep_substeps(current.substeps_now());
    } else if let Some(physics) = any.downcast_mut::<crate::Physics3d>()
        && let Some(current) = resources.get::<crate::Physics3d>()
    {
        physics.keep_substeps(current.substeps_now());
    } else if let Some(weather) = any.downcast_mut::<crate::Weather>()
        && let Some(current) = resources.get::<crate::Weather>()
    {
        weather.join(current.air());
    }
    context.candidate.state.resources.replace(value);
    Ok(())
}

/// Events sent by rules that finished earlier in this tick.
///
/// A frame function reads each one once, in the picture that shows the moment it tells of, and in the first
/// one after the tick where a rule sent it because of a button or a command.
/// ```
/// use thrum::{Event, Events};
/// #[derive(Event)] struct Scored;
/// fn scored(events: Events<Scored>) -> bool { events.read().next().is_some() }
/// ```
pub struct Events<'t, E: Event>(
    pub(crate) &'t [E],
    pub(crate) u32,
    pub(crate) Option<&'t [E]>,
);

impl<E: Event> Events<'_, E> {
    /// Traverse events in send order.
    /// ```
    /// use thrum::{Event, Events};
    /// #[derive(Event)] struct Scored;
    /// fn count(events: Events<Scored>) -> usize { events.read().len() }
    /// ```
    pub fn read(&self) -> std::slice::Iter<'_, E> {
        self.0.iter()
    }

    /// The events that the host of a match has confirmed since the last picture, for what cannot be taken back
    /// once it is shown: a goal's fanfare, a kill on the board.
    ///
    /// A guest's world is played ahead of the host. [`read`](Self::read) gives an event as soon as it happens there,
    /// which is what a shot or a bounce should sound by. This gives each one later, by the time a message takes
    /// there and back, and gives none that did not happen. Everywhere else, in a rule too, the two are the same.
    /// ```
    /// use thrum::{Event, Events};
    /// #[derive(Event)] struct Goal;
    /// fn cheers(goals: Events<Goal>) -> usize { goals.confirmed().len() }
    /// ```
    pub fn confirmed(&self) -> std::slice::Iter<'_, E> {
        self.2.unwrap_or(self.0).iter()
    }

    /// Count how many events of this type the frame's bounded history missed.
    ///
    /// ```
    /// use thrum::{Event, Events};
    /// #[derive(Event)] struct Scored;
    /// fn skipped(events: Events<Scored>) -> u32 { events.missed() }
    /// ```
    pub fn missed(&self) -> u32 {
        self.1
    }
}

/// The events a rule sends to later rules of this tick.
/// ```
/// use thrum::{Emit, Event};
/// #[derive(Event)] struct Scored;
/// fn score(mut emit: Emit<Scored>) { emit.send(Scored); }
/// ```
pub struct Emit<'t, E: Event>(&'t mut Vec<E>);

impl<E: Event> Emit<'_, E> {
    /// Send an event which becomes visible when this rule finishes.
    /// ```
    /// use thrum::{Emit, Event};
    /// #[derive(Event)] struct Scored;
    /// fn score(mut emit: Emit<Scored>) { emit.send(Scored); }
    /// ```
    pub fn send(&mut self, event: E) {
        self.0.push(event);
    }
}

// SAFETY: This parameter only lends its own typed event scratch.
#[expect(unsafe_code, reason = "trusted SDK event adapter")]
unsafe impl<E: Event> Param for Events<'_, E> {
    type State = Vec<E>;
    type Item<'t> = Events<'t, E>;
    fn describe(name: &str, list: &mut ParameterList) {
        #[cfg(feature = "multiplayer")]
        list.confirmed_only("Events");
        list.0.0.push(Parameter::Events(
            name.to_owned(),
            TypeId::of::<E>(),
            type_name::<E>(),
        ));
    }
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state.clear();
        state.extend_from_slice(context.candidate.events.read::<E>());
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Events<'t, E> {
        Events(state, 0, None)
    }
}
impl<E: Event> ReadOnly for Events<'_, E> {}

// SAFETY: This parameter only lends its own typed event scratch.
#[expect(unsafe_code, reason = "trusted SDK event adapter")]
unsafe impl<E: Event> Param for Emit<'_, E> {
    type State = Vec<E>;
    type Item<'t> = Emit<'t, E>;
    fn describe(name: &str, list: &mut ParameterList) {
        list.event_writer::<E>(name);
    }
    fn read(state: &mut Self::State, _: &ReadContext<'_>) -> Result {
        state.clear();
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> Emit<'t, E> {
        Emit(state)
    }
    fn write(state: &mut Self::State, context: &mut Context<'_, '_>) -> Result {
        context.candidate.send_events(state);
        Ok(())
    }
}

// SAFETY: This parameter lends no references to a component column.
#[expect(unsafe_code, reason = "trusted SDK value adapter")]
unsafe impl Param for Tick {
    type State = ();
    type Item<'t> = Tick;
    fn describe(_: &str, _: &mut ParameterList) {}
    fn read((): &mut (), _: &ReadContext<'_>) -> Result {
        Ok(())
    }
    fn item((): &mut (), context: &ReadContext<'_>) -> Tick {
        context.tick
    }
}

impl ReadOnly for Tick {}

/// A reproducible stream of draws for the current rule and tick.
///
/// Pass a named function directly. Closures and function pointers that take
/// this parameter are refused with T0204. Distinct named functions sharing a
/// qualified path are refused with T0206.
/// ```
/// use thrum::{Num, Random};
/// fn roll(mut random: Random) -> Num { random.between(Num::ZERO, Num::ONE) }
/// ```
pub struct Random {
    rule_origin: u64,
    counter: u64,
    stream: u32,
}

// The SplitMix64 finalizer permutes all 64 bits. Mixing each field before
// adding the next keeps two fields with the same bits from cancelling out.
fn mix_random_key(mut key: u64) -> u64 {
    key = (key ^ (key >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    key = (key ^ (key >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    key ^ (key >> 31)
}

impl Random {
    /// The chances of a playtest's bot, apart from every rule's.
    #[cfg(all(feature = "dev", not(target_arch = "wasm32")))]
    pub(crate) fn for_bot(seed: u64) -> Self {
        const BOT: u64 = 0x626f_7462_6f74_626f;
        let origin = mix_random_key(mix_random_key(seed ^ BOT).wrapping_add(BOT));
        Self {
            rule_origin: origin,
            counter: origin,
            stream: 0x626f_7421,
        }
    }

    fn word(&mut self) -> u64 {
        // Philox2x32 consumes the full counter and a 32-bit key. Keep the
        // game's seed in the counter origin, and advance it in draw order.
        let value = thrum_core::profile::philox2x32_10(self.counter, self.stream);
        self.counter = self.counter.wrapping_add(1);
        value
    }

    fn unit(&mut self) -> Num {
        Num(thrum_core::profile::random_fraction(self.word()))
    }

    /// A draw between two numbers, whole or not.
    /// ```
    /// use thrum::{Num, Random};
    /// fn rock_speed(mut random: Random) -> Num { random.between(4, 9.5) }
    /// ```
    pub fn between(&mut self, low: impl Into<Num>, high: impl Into<Num>) -> Num {
        let (low, high) = (low.into(), high.into());
        low + (high - low) * self.unit()
    }

    /// An integer below the exclusive upper bound, or zero for an empty range.
    /// ```
    /// fn die(mut random: thrum::Random) -> u32 { 1 + random.below(6) }
    /// ```
    pub fn below(&mut self, high: u32) -> u32 {
        let bits = self.word();
        u32::try_from((u128::from(bits) * u128::from(high)) >> 64).unwrap_or(high)
    }

    /// Draw whether an event happens at the supplied probability.
    /// ```
    /// fn coin(mut random: thrum::Random) -> bool { random.chance(0.5) }
    /// ```
    pub fn chance(&mut self, probability: impl Into<Num>) -> bool {
        self.unit() < probability.into()
    }

    /// Choose an item uniformly from this slice, or return none when it is empty.
    /// ```
    /// fn choose(mut random: thrum::Random) -> Option<i32> { random.pick(&[2, 3, 5]).copied() }
    /// ```
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        let index = (u128::from(self.word()) * items.len() as u128) >> 64;
        items.get(usize::try_from(index).ok()?)
    }

    /// Start an independent stream for an entity, suitable for a parallel rule.
    /// ```
    /// fn choose(random: thrum::Random, entity: thrum::Entity) -> u32 {
    ///     random.for_entity(entity).below(10)
    /// }
    /// ```
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "split the entity into two words"
    )]
    pub fn for_entity(&self, entity: Entity) -> Self {
        let key = mix_random_key(self.rule_origin ^ (entity.0 >> 64) as u64);
        Self {
            rule_origin: self.rule_origin,
            counter: mix_random_key(key ^ entity.0 as u64),
            stream: self.stream,
        }
    }
}

// SAFETY: This parameter lends no references to a component column.
#[expect(unsafe_code, reason = "trusted SDK value adapter")]
unsafe impl Param for Random {
    type State = ();
    type Item<'t> = Self;
    fn describe(name: &str, list: &mut ParameterList) {
        list.0.0.push(Parameter::Random(name.to_owned()));
    }
    fn read((): &mut (), _: &ReadContext<'_>) -> Result {
        Ok(())
    }
    fn item((): &mut (), context: &ReadContext<'_>) -> Self {
        let key = mix_random_key(context.seed ^ context.stream);
        let key = mix_random_key(key ^ context.tick.number().0);
        let origin = mix_random_key(key ^ context.run);
        Self {
            rule_origin: origin,
            counter: origin,
            stream: u32::try_from(context.stream >> 32).expect("high word"),
        }
    }
}
impl ReadOnly for Random {}
