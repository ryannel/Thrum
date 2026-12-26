use std::{
    any::{Any, TypeId},
    collections::HashMap,
    sync::{Arc, Mutex},
};

use crate::{Error, Result, Seconds, names::type_name};

pub(crate) mod access;
pub(crate) mod looked;
pub(crate) mod params;
pub(crate) mod query;

use access::{Loans, Signature};
use params::{Context, Param, ParameterList, ReadContext, ReadOnly};

type Invoke<O> = dyn FnMut(&mut Context<'_, '_>, &ReadContextParts<'_>) -> Result<O> + Send;

/// A compiled callback prepared from a Rust rule.
/// ```
/// use thrum::__derive::{Invocation, RuleFunction};
/// let _: Invocation<u32> = (|| 7_u32).compile();
/// ```
#[doc(hidden)]
pub struct Invocation<O> {
    pub(crate) name: &'static str,
    pub(crate) signature: Signature,
    pub(crate) stream: u64,
    pub(crate) identity: RuleIdentity,
    pub(crate) invoke: Box<Invoke<O>>,
}

#[derive(Clone, Copy)]
pub(crate) struct RuleIdentity(Option<TypeId>);

impl<O> Invocation<O> {
    /// Name a rule that the SDK makes for a scene, which `T` stands for.
    pub(crate) fn is_own<T: 'static>(&mut self, name: &'static str) {
        self.name = name;
        self.identity = RuleIdentity(Some(TypeId::of::<T>()));
    }
}

impl RuleIdentity {
    pub(crate) fn id(self) -> Option<TypeId> {
        self.0
    }
    pub(crate) fn of<F: 'static>() -> Self {
        // A named function item has its own zero-sized type. Closures and
        // function pointers cannot supply a distinct, portable name.
        let named = size_of::<F>() == 0 && !type_name::<F>().ends_with("::{{closure}}");
        Self(named.then(TypeId::of::<F>))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum RuleOrigin {
    Scene(&'static str, u32),
    Manual,
}

impl std::fmt::Display for RuleOrigin {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scene(scene, slot) => write!(out, "scene {scene}, callback {slot}"),
            Self::Manual => out.write_str("game.run"),
        }
    }
}

#[derive(Default)]
pub(crate) struct RuleNames(HashMap<&'static str, (TypeId, RuleOrigin)>);

impl RuleNames {
    pub(crate) fn check(&self, name: &str, identity: TypeId, origin: RuleOrigin) -> Result {
        if let Some(&(known, first)) = self.0.get(name)
            && known != identity
        {
            return Err(Error::refused(
                "T0206",
                name,
                format!("two functions taking Random share this name at {first} and {origin}"),
                "Give one of the two functions another name.",
            ));
        }
        Ok(())
    }

    pub(crate) fn remember(&mut self, name: &'static str, identity: TypeId, origin: RuleOrigin) {
        self.0.entry(name).or_insert((identity, origin));
    }

    pub(crate) fn register<O>(&mut self, invocation: &Invocation<O>, origin: RuleOrigin) -> Result {
        if let Some(identity) = invocation.random_identity()? {
            self.check(invocation.name, identity, origin)?;
            self.remember(invocation.name, identity, origin);
        }
        Ok(())
    }

    pub(crate) fn run_counters(&self) -> Vec<(&'static str, u64)> {
        let mut counts: Vec<_> = self.0.keys().map(|&name| (name, 0)).collect();
        counts.sort_unstable_by_key(|&(name, _)| name);
        counts
    }
}

pub(crate) struct ReadContextParts<'a> {
    pub(crate) entities: &'a crate::runtime::LiveDirectory,
    pub(crate) executor: thrum_core::sim::Executor,
    pub(crate) tick: crate::Tick,
    pub(crate) seed: u64,
    pub(crate) stream: u64,
    pub(crate) run: u64,
    pub(crate) stage: crate::scene::Landing,
    pub(crate) names: &'a Arc<crate::scene::Names>,
    pub(crate) read_answers: crate::input::offer::ReadAnswers,
    pub(crate) player: Option<(crate::Player, Option<crate::Entity>)>,
}

impl<O> Invocation<O> {
    pub(crate) fn check_module(&self, module: crate::RulesModule, route: &str) -> Result {
        module.check(self.name, self.identity.0.is_some(), route)
    }

    pub(crate) fn random_identity(&self) -> Result<Option<TypeId>> {
        let Some(parameter) = self.signature.random_parameter() else {
            return Ok(None);
        };
        self.identity.0.map(Some).ok_or_else(|| {
            Error::refused(
                "T0204",
                format!("{}, {parameter}", self.name),
                "only a named function has a portable identity for Random",
                "Write a named function and pass it directly.",
            )
        })
    }

    pub(crate) fn call(
        &mut self,
        context: &mut Context<'_, '_>,
        parts: &ReadContextParts<'_>,
    ) -> Result<O> {
        (self.invoke)(context, parts)
    }
}

/// Marker used to infer rule parameter types.
/// ```
/// use thrum::{Rules, Tick, __derive::Function};
/// fn require_rule(_: impl Rules<Function<((Tick,), ())>>) {}
/// require_rule(|_: Tick| {});
/// ```
#[doc(hidden)]
pub struct Function<M>(std::marker::PhantomData<M>);

/// Marker used to infer a tuple of rules.
/// ```
/// use thrum::{Rules, __derive::{Function, Group}};
/// type NoArgs = Function<((), ())>;
/// fn require_pair(_: impl Rules<Group<(NoArgs, NoArgs)>>) {}
/// require_pair((|| {}, || {}));
/// ```
#[doc(hidden)]
pub struct Group<M>(std::marker::PhantomData<M>);

/// The parameter types a function is written with, whether or not a rule can take them.
///
/// Asked first, so that the compiler knows each type and names the one that is wrong.
/// ```
/// use thrum::{Tick, __derive::RuleShape};
/// fn shaped<M>(_: impl RuleShape<M, ()>) {}
/// shaped(|_: Tick| {});
/// ```
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "this is not one plain function",
    note = "Give one function, not a tuple. It takes up to eight parameters of `thrum docs rules`. One can be a `#[derive(Params)]` struct that holds more."
)]
pub trait RuleShape<M, O> {}

impl<F: FnMut() -> O, O> RuleShape<(), O> for F {}

/// Parameter and return-type information inferred from a plain Rust function.
/// ```
/// use thrum::{Tick, __derive::RuleFunction};
/// fn require_tick(_: impl RuleFunction<(Tick,), ()>) {}
/// require_tick(|_: Tick| {});
/// ```
#[doc(hidden)]
pub trait RuleFunction<M, O>: RuleShape<M, O> {
    /// Compile the function's parameter adapters.
    /// ```
    /// use thrum::{Tick, __derive::RuleFunction};
    /// fn tick_number(tick: Tick) -> thrum::TickNumber { tick.number() }
    /// let _compiled = tick_number.compile();
    /// ```
    fn compile(self) -> Invocation<O>;
}

/// A function whose parameters permit reads alone.
/// ```
/// use thrum::{Tick, __derive::ReadFunction};
/// fn require_condition(_: impl ReadFunction<(Tick,), bool>) {}
/// require_condition(|_: Tick| true);
/// ```
#[doc(hidden)]
pub trait ReadFunction<M, O>: ScheduledFunction<M, O> {}

/// A scheduled rule cannot mutate captured state.
/// ```
/// use thrum::{Tick, __derive::ScheduledFunction};
/// fn require_scheduled(_: impl ScheduledFunction<(Tick,), ()>) {}
/// let limit = 5;
/// require_scheduled(move |_: Tick| assert_eq!(limit, 5));
/// ```
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "this is not a rule: one function whose every parameter a rule may take",
    note = "A rule takes up to eight parameters: queries, resources, `Tick`, `Entities`, `Level3d` and the rest of `thrum docs rules`.",
    note = "A `control` function may also take the character's own components, such as `&mut Transform3d`, and its player's actions. Give `control` one function, not a tuple.",
    note = "Take Ui, Outbox or anything of the screen in a frame function registered with Scene::each_frame."
)]
pub trait ScheduledFunction<M, O>: RuleFunction<M, O> {}

impl<F, O: 'static> RuleFunction<(), O> for F
where
    F: FnMut() -> O + Send + 'static,
{
    fn compile(mut self) -> Invocation<O> {
        Invocation {
            name: type_name::<F>(),
            identity: RuleIdentity::of::<F>(),
            stream: 0,
            signature: Signature::default(),
            invoke: Box::new(move |_, _| crate::fault::caught(&mut self)),
        }
    }
}

impl<F: Fn() -> O + Copy + Send + 'static, O: 'static> ScheduledFunction<(), O> for F {}
impl<F: Fn() -> O + Copy + Send + 'static, O: 'static> ReadFunction<(), O> for F {}

fn stream(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

macro_rules! functions {
    ($(($($parameter:ident $value:ident $index:tt),*)),+ $(,)?) => {$(
        impl<F: FnMut($($parameter),*) -> O, O, $($parameter,)*> RuleShape<($($parameter,)*), O> for F {}

        impl<F, O: 'static, $($parameter,)*> RuleFunction<($($parameter,)*), O> for F
        where
            F: FnMut($($parameter),*) -> O + for<'t> FnMut($($parameter::Item<'t>),*) -> O + Send + 'static,
            $($parameter: Param + 'static,)*
        {
            fn compile(mut self) -> Invocation<O> {
                let mut list = ParameterList::default();
                $($parameter::describe(&format!("parameter {} ({})", $index + 1, type_name::<$parameter>()), &mut list);)*
                let name = type_name::<F>();
                let stream = list.0.random_parameter().map_or(0, |_| stream(name));
                let loan_types = list.0.loan_types();
                let writes_paths = list.0.writes_transforms();
                let mut loans = Loans::new(&list.0);
                let mut state: ($($parameter::State,)*) = Default::default();
                Invocation {
                    name,
                    identity: RuleIdentity::of::<F>(),
                    stream,
                    signature: list.0,
                    invoke: Box::new(move |context, parts| {
                        let read = ReadContext {
                            world: None,
                            loans: None,
                            #[cfg(feature = "multiplayer")]
                            controller: context.controller.as_deref(),
                            #[cfg(feature = "multiplayer")]
                            controller_resources: context.controller_resources,
                            columns: context.columns,
                            bindings: context.bindings,
                            candidate: context.candidate,
                            entities: parts.entities,
                            executor: parts.executor,
                            tick: parts.tick,
                            name,
                            seed: parts.seed,
                            stream: parts.stream,
                            run: parts.run,
                            stage: parts.stage,
                            names: parts.names,
                            player: parts.player,
                            read_answers: parts.read_answers,
                        };
                        {
                            let world = context.world.as_deref().map(thrum_core::sim::WorldTxn::read);
                            let preparing = ReadContext { world: world.as_ref(), ..read };
                            $($parameter::read(&mut state.$index, &preparing)?;)*
                        }
                        if let Some(world) = &mut context.world {
                            context.bindings.prepare_loans(world, &loan_types, &mut loans);
                        }
                        let read = ReadContext { loans: Some(&loans), ..read };
                        let tracks_paths = writes_paths && read.candidate.tracks_paths();
                        let output = crate::fault::caught(|| {
                            let mut call = || {
                                $(let $value = $parameter::item(&mut state.$index, &read);)*
                                self($($value),*)
                            };
                            if tracks_paths {
                                crate::space::path::scope(crate::space::path::Scope::new(read.candidate), call)
                            } else {
                                call()
                            }
                        });
                        loans.clear();
                        let journal = Ok(());
                        $(let journal = journal.and($parameter::journal(&mut state.$index, context));)*
                        if tracks_paths {
                            context.candidate.path_writes.clear();
                        }
                        let output = output?;
                        journal?;
                        $($parameter::write(&mut state.$index, context)?;)*
                        Ok(output)
                    }),
                }
            }
        }

        impl<F, O, $($parameter,)*> ScheduledFunction<($($parameter,)*), O> for F
        where
            F: Fn($($parameter),*) -> O + Copy + RuleFunction<($($parameter,)*), O>,
        {}

        impl<F, O, $($parameter,)*> ReadFunction<($($parameter,)*), O> for F
        where
            F: ScheduledFunction<($($parameter,)*), O>,
            $($parameter: ReadOnly,)*
        {}
    )+};
}

functions!(
    (A a 0),
    (A a 0, B b 1),
    (A a 0, B b 1, C c 2),
    (A a 0, B b 1, C c 2, D d 3),
    (A a 0, B b 1, C c 2, D d 3, E e 4),
    (A a 0, B b 1, C c 2, D d 3, E e 4, F0 f 5),
    (A a 0, B b 1, C c 2, D d 3, E e 4, F0 f 5, G g 6),
    (A a 0, B b 1, C c 2, D d 3, E e 4, F0 f 5, G g 6, H h 7),
);

/// An ordinary rule returns nothing or a Thrum result.
/// ```
/// use thrum::__derive::RuleOutput;
/// fn require_output(_: impl RuleOutput) {}
/// require_output(());
/// require_output(thrum::Result::Ok(()));
/// ```
#[doc(hidden)]
pub trait RuleOutput: 'static {
    /// Resolve the outcome of the rule.
    /// ```
    /// use thrum::__derive::RuleOutput;
    /// assert!(().result().is_ok());
    /// let refused: thrum::Result = Err(thrum::Error::invalid("score", "overflow"));
    /// assert_eq!(refused.result().unwrap_err().code(), "T0401");
    /// ```
    /// # Errors
    /// A rule can refuse a tick.
    fn result(self) -> Result;
}

impl RuleOutput for () {
    fn result(self) -> Result {
        Ok(())
    }
}

impl RuleOutput for Result {
    fn result(self) -> Result {
        self
    }
}

/// One registered rule and its activation condition.
/// ```
/// use thrum::{Rules, __derive::Rule};
/// let mut rules: Vec<Rule> = Vec::new();
/// (|| {}).into_rules(&mut rules);
/// assert_eq!(rules.len(), 1);
/// ```
#[doc(hidden)]
pub struct Rule {
    #[cfg(feature = "dev")]
    pub(crate) written_order: usize,
    pub(crate) invoke: Invocation<()>,
    pub(crate) cadence: Option<Seconds>,
    pub(crate) conditions: Vec<Arc<Condition>>,
    pub(crate) control: bool,
    #[cfg(feature = "multiplayer")]
    pub(crate) unpredicted: bool,
    pub(crate) even_when_paused: bool,
    pub(crate) phases: Vec<Arc<dyn PhaseSelection>>,
}

impl Rule {
    pub(crate) fn allows_phase(&self, phase: Option<&dyn Any>) -> bool {
        self.phases.is_empty()
            || phase.is_some_and(|phase| self.phases.iter().all(|selection| selection.has(phase)))
    }
}

pub(crate) struct Condition {
    pub(crate) name: &'static str,
    pub(crate) signature: Signature,
    state: Mutex<ConditionState>,
}

struct ConditionState {
    invocation: Invocation<bool>,
    value: Option<(u64, (bool, bool))>,
}

impl Condition {
    /// Name the condition of a rule that the SDK makes for a scene.
    pub(crate) fn is_own<T: 'static>(&mut self, name: &'static str) {
        self.name = name;
        let state = self.state.get_mut();
        let state = state.unwrap_or_else(std::sync::PoisonError::into_inner);
        state.invocation.is_own::<T>(name);
    }

    fn new(invocation: Invocation<bool>) -> Self {
        Self {
            name: invocation.name,
            signature: invocation.signature.clone(),
            state: Mutex::new(ConditionState {
                invocation,
                value: None,
            }),
        }
    }

    pub(crate) fn register(
        &self,
        names: &mut RuleNames,
        origin: RuleOrigin,
        module: Option<crate::RulesModule>,
    ) -> Result {
        let state = self.state.lock().expect("condition scratch");
        state
            .invocation
            .signature
            .validate_route(state.invocation.name, "condition")?;
        if let Some(module) = module {
            state.invocation.check_module(module, "condition")?;
        }
        names.register(&state.invocation, origin)
    }

    #[cfg(feature = "multiplayer")]
    pub(crate) fn predict(
        &self,
        invoke: impl FnOnce(&mut Invocation<bool>) -> Result<bool>,
    ) -> Result<bool> {
        invoke(&mut self.state.lock().expect("condition scratch").invocation)
    }

    /// Whether it holds in this tick, and whether it read what a player did.
    pub(crate) fn evaluate(
        &self,
        attempt: u64,
        invoke: impl FnOnce(&mut Invocation<bool>) -> Result<(bool, bool)>,
    ) -> Result<(bool, bool)> {
        let mut state = self.state.lock().expect("condition scratch");
        if let Some((current, value)) = state.value
            && current == attempt
        {
            return Ok(value);
        }
        let value = invoke(&mut state.invocation)?;
        state.value = Some((attempt, value));
        Ok(value)
    }
}

impl Rule {
    pub(crate) fn new<M, O: RuleOutput>(function: impl ScheduledFunction<M, O>) -> Self {
        let Invocation {
            name,
            signature,
            stream,
            identity,
            mut invoke,
        } = function.compile();
        Self {
            invoke: Invocation {
                name,
                signature,
                stream,
                identity,
                invoke: Box::new(move |ctx, parts| invoke(ctx, parts)?.result()),
            },
            #[cfg(feature = "dev")]
            written_order: 0,
            cadence: None,
            conditions: Vec::new(),
            control: false,
            #[cfg(feature = "multiplayer")]
            unpredicted: false,
            even_when_paused: false,
            phases: Vec::new(),
        }
    }
}

/// A plain function, configured rule, or nested tuple of rules.
/// ```
/// use thrum::{Rules, Scene};
/// fn add<M>(scene: &mut Scene, rules: impl Rules<M>) {
///     scene.rules(rules);
/// }
/// add(&mut Scene::default(), (|| {}, || {}));
/// ```
#[diagnostic::on_unimplemented(
    message = "this is not a rule, or a tuple of rules",
    note = "A rule is a plain function that returns nothing or `thrum::Result`, and takes up to eight parameters of `thrum docs rules`. One can be a `#[derive(Params)]` struct that holds more. A tuple holds up to seven rules."
)]
pub trait Rules<M>: Scheduling<M> {
    /// Build the ordered list of registered rules.
    /// ```
    /// use thrum::Rules;
    /// let mut rules = Vec::new();
    /// (|| {}, || {}).into_rules(&mut rules);
    /// assert_eq!(rules.len(), 2);
    /// ```
    #[doc(hidden)]
    fn into_rules(self, out: &mut Vec<Rule>);
}

/// When a rule, or a tuple of rules, runs: how often, in which phases and on what condition.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Phase)] enum Stage { Play }
/// fn drain() {}
/// let _ = drain.every(seconds(1)).during(Stage::Play);
/// ```
#[diagnostic::on_unimplemented(
    message = "this is not a rule, or a tuple of rules",
    note = "A rule is a plain function that returns nothing or `thrum::Result`, and takes up to eight parameters of `thrum docs rules`. One can be a `#[derive(Params)]` struct that holds more. A tuple holds up to seven rules."
)]
pub trait Scheduling<M>: Sized {
    /// Run this rule or group once at the end of each interval.
    /// ```
    /// use thrum::prelude::*;
    /// fn advance(_: Tick) {}
    /// let _ = advance.every(seconds(2));
    /// ```
    fn every(self, interval: Seconds) -> ConfiguredRules
    where
        Self: Rules<M>,
    {
        let mut rules = Vec::new();
        self.into_rules(&mut rules);
        for rule in &mut rules {
            rule.cadence = Some(interval);
        }
        ConfiguredRules(rules)
    }

    /// Run this rule or group only during the given phase or tuple of phases.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Phase)] enum Stage { Play, Overtime }
    /// let _ = (|| {}, || {}).during((Stage::Play, Stage::Overtime));
    /// ```
    fn during(self, phases: impl PhaseSelection) -> ConfiguredRules
    where
        Self: Rules<M>,
    {
        let mut rules = Vec::new();
        self.into_rules(&mut rules);
        let phases: Arc<dyn PhaseSelection> = Arc::new(phases);
        for rule in &mut rules {
            rule.phases.push(Arc::clone(&phases));
        }
        ConfiguredRules(rules)
    }

    /// Run this rule or group in ticks where a read-only condition holds.
    /// ```
    /// use thrum::prelude::*;
    /// fn advance(_: Tick) {}
    /// fn active(_: Tick) -> bool { true }
    /// let _ = (advance, advance).when(active);
    /// ```
    fn when<C, CM>(self, condition: C) -> ConfiguredRules
    where
        Self: Rules<M>,
        C: RuleShape<CM, bool> + ReadFunction<CM, bool>,
    {
        let mut rules = Vec::new();
        self.into_rules(&mut rules);
        let condition = Arc::new(Condition::new(condition.compile()));
        for rule in &mut rules {
            rule.conditions.push(Arc::clone(&condition));
        }
        ConfiguredRules(rules)
    }

    /// Run these rules when a paused tick admits input.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn accept_join() {}
    /// let _game = Game::new("Room").scene(|scene: &mut Scene| {
    ///     scene.rules(accept_join.even_when_paused());
    /// });
    /// ```
    fn even_when_paused(self) -> ConfiguredRules
    where
        Self: Rules<M>,
    {
        let mut rules = Vec::new();
        self.into_rules(&mut rules);
        for rule in &mut rules {
            rule.even_when_paused = true;
        }
        ConfiguredRules(rules)
    }
}

#[doc(hidden)]
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Phase)] enum Stage { Play }
/// fn needs_phases(_: impl thrum::__derive::PhaseSelection) {}
/// needs_phases(Stage::Play);
/// ```
pub trait PhaseSelection: Send + Sync + 'static {
    ///
    /// ```
    /// use thrum::prelude::*;
    /// use thrum::__derive::PhaseSelection;
    /// #[derive(Phase)] enum Stage { Play, Rest }
    /// assert!(Stage::Play.has(&Stage::Play));
    /// ```
    fn has(&self, phase: &dyn Any) -> bool;

    /// The type and value of the first phase here that is none of the declared ones.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// use thrum::__derive::PhaseSelection;
    /// #[derive(Phase)] enum Stage { Play, Rest }
    /// assert!(Stage::Play.missing(&[&Stage::Play]).is_none());
    /// assert!((Stage::Play, Stage::Rest).missing(&[&Stage::Play]).is_some());
    /// ```
    fn missing(&self, declared: &[&dyn Any]) -> Option<(&'static str, String)>;
}

impl<P: crate::PhaseType> PhaseSelection for P {
    fn has(&self, phase: &dyn Any) -> bool {
        phase.downcast_ref() == Some(self)
    }

    fn missing(&self, declared: &[&dyn Any]) -> Option<(&'static str, String)> {
        let known = declared.iter().any(|phase| self.has(*phase));
        (!known).then(|| (type_name::<P>(), format!("{self:?}")))
    }
}

macro_rules! phase_selections {
    ($(($($phase:ident $index:tt),+)),+ $(,)?) => {$(
        impl<P: crate::PhaseType> PhaseSelection for ($(phase_selections!(@type P, $phase),)+) {
            fn has(&self, phase: &dyn Any) -> bool {
                let Some(phase) = phase.downcast_ref::<P>() else { return false; };
                $(phase == &self.$index)||+
            }

            fn missing(&self, declared: &[&dyn Any]) -> Option<(&'static str, String)> {
                None$(.or_else(|| self.$index.missing(declared)))+
            }
        }
    )+};
    (@type $ty:ty, $phase:ident) => { $ty };
}
phase_selections!((A 0, B 1), (A 0, B 1, C 2), (A 0, B 1, C 2, D 3));

/// An ordered rule or group with a cadence or condition.
/// ```
/// use thrum::{ConfiguredRules, prelude::*};
/// let updates: ConfiguredRules = (|| {}).every(seconds(2)).when(|| true);
/// Scene::<()>::default().rules(updates);
/// ```
pub struct ConfiguredRules(Vec<Rule>);

impl Scheduling<()> for ConfiguredRules {}
impl Rules<()> for ConfiguredRules {
    fn into_rules(self, out: &mut Vec<Rule>) {
        out.extend(self.0);
    }
}

impl<F: RuleShape<M, O>, M, O> Scheduling<Function<(M, O)>> for F {}

impl<F, M, O> Rules<Function<(M, O)>> for F
where
    F: ScheduledFunction<M, O>,
    O: RuleOutput,
{
    fn into_rules(self, out: &mut Vec<Rule>) {
        out.push(Rule::new(self));
    }
}

macro_rules! rule_tuples {
    ($(($($ty:ident $marker:ident $binding:ident),+)),+ $(,)?) => {$(
        impl<$($ty: Scheduling<$marker>, $marker,)+> Scheduling<Group<($($marker,)+)>> for ($($ty,)+) {}

        impl<$($ty: Rules<$marker>, $marker,)+> Rules<Group<($($marker,)+)>> for ($($ty,)+) {
            fn into_rules(self, out: &mut Vec<Rule>) {
                let ($($binding,)+) = self;
                $($binding.into_rules(out);)+
            }
        }
    )+};
}

rule_tuples!((A MA a), (A MA a, B MB b), (A MA a, B MB b, C MC c), (A MA a, B MB b, C MC c, D MD d), (A MA a, B MB b, C MC c, D MD d, E ME e), (A MA a, B MB b, C MC c, D MD d, E ME e, F MF f), (A MA a, B MB b, C MC c, D MD d, E ME e, F MF f, G MG g));
