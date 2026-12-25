use std::collections::VecDeque;

use thrum_core::sim::InputFrame;

use super::{Settings, World, wire::SlotResult};

/// The input available to a controller rule. Axes have passed wire conversion.
pub struct ControllerInput<'a, A> {
    /// Canonical normalized axes.
    pub axes: [f32; 3],
    /// Timed actions in authoring order. A held frame has none.
    pub actions: &'a [A],
}

/// A game's self-contained character rule and its read-only confirmed endpoint.
pub trait PredictedController<W: World> {
    /// Complete, independently owned snapshot for one step. Clones must keep
    /// their values when the world or another snapshot changes. They may share
    /// immutable backing.
    type State: Clone;
    /// Immutable constants of the declared rule.
    type Rules;

    /// Read an owned snapshot for a slot from the committed world.
    fn read(world: &W, slot: usize) -> Option<Self::State>;
    /// Apply the same deterministic rule the authority uses.
    fn step(
        state: Self::State,
        input: ControllerInput<'_, W::Action>,
        rules: &Self::Rules,
    ) -> Self::State;
    /// Compare the complete deterministic encodings exactly, regardless of
    /// storage identity.
    fn same_bits(first: &Self::State, second: &Self::State) -> bool;
}

/// The controller type of a client constructed without prediction.
pub enum NoPrediction {}

impl<W: World> PredictedController<W> for NoPrediction {
    type State = ();
    type Rules = ();

    fn read(_: &W, _: usize) -> Option<()> {
        None
    }

    fn step((): (), _: ControllerInput<'_, W::Action>, (): &()) {}

    fn same_bits((): &(), (): &()) -> bool {
        true
    }
}

/// Adjacent controller endpoints for local presentation.
#[derive(Clone, Copy, Debug)]
pub struct ControllerView<S> {
    /// Tick of the newer endpoint.
    pub tick: u64,
    /// State one tick before the newer endpoint, or that endpoint at a baseline.
    pub previous: S,
    /// State at the newer endpoint.
    pub current: S,
    /// Fraction of travel from previous to current, sampled from playout.
    pub interpolation: f64,
    /// Whether these endpoints are speculative. A dropped branch uses confirmed endpoints.
    pub predicted: bool,
}

/// Evidence available at the confirmed tick that caused a correction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorrectionCause {
    /// The authority held or replaced the locally authored frame.
    HeldFrame,
    /// The authoring clock left a gap between authored ticks.
    AuthoringGap,
    /// An admitted ordered command also acted on the controller.
    Command,
    /// The confirmed rule produced a different state with the same timed input.
    Rule,
    /// Another player did something else than they were last known to do, or came or went.
    Others,
}

/// Reconciliation at a confirmed tick, and its effect at the drawn horizon.
#[derive(Clone, Copy, Debug)]
pub struct Correction<S> {
    /// Confirmed tick which exposed the mismatch.
    pub tick: u64,
    /// Tick whose old and replacement predicted states are supplied.
    pub horizon: u64,
    /// Predicted state before restoring and replaying.
    pub before: S,
    /// Replacement state at the same horizon.
    pub after: S,
    /// Number of later ticks replayed.
    pub replayed: usize,
    /// Observed cause.
    pub cause: CorrectionCause,
}

/// Observation emitted synchronously during a prediction-enabled advance.
#[derive(Clone, Copy, Debug)]
pub enum PredictionEvent<S> {
    /// A committed tick for which a predicted endpoint was retained.
    Compared {
        /// Committed tick.
        tick: u64,
        /// Whether the host admitted the authored timed frame for this tick.
        admitted: bool,
        /// Whether the recorded state equalled the committed state bit for bit.
        equal: bool,
    },
    /// The branch was restored and replayed.
    Corrected(Correction<S>),
    /// A world played ahead was taken back and stepped again, because a guess was wrong.
    Replayed {
        /// The confirmed tick that said something else than its guess.
        tick: u64,
        /// The guesses taken back.
        ticks: u64,
        /// What the guess had wrong.
        cause: CorrectionCause,
    },
}

struct Entry<A, S> {
    tick: u64,
    frame: Option<InputFrame<A>>,
    axes: [f32; 3],
    state: Option<S>,
}

pub(super) struct Prediction<W: World, P: PredictedController<W>> {
    rules: P::Rules,
    entries: VecDeque<Entry<W::Action, P::State>>,
    confirmed: Option<ControllerView<P::State>>,
    confirmed_axes: [f32; 3],
    recover_through: u64,
    /// The most entries kept, from the match's settings.
    span: usize,
    live: bool,
}

impl<W: World, P: PredictedController<W>> Prediction<W, P> {
    pub(super) fn new(rules: P::Rules) -> Self {
        Self {
            rules,
            entries: VecDeque::new(),
            confirmed: None,
            confirmed_axes: [0.0; 3],
            recover_through: 0,
            span: Settings::default().prediction_ticks(),
            live: false,
        }
    }

    pub(super) fn follow(&mut self, settings: Settings) {
        self.span = settings.prediction_ticks();
    }

    pub(super) fn suspend(&mut self, discard: bool) {
        self.live = false;
        self.recover_through = 0;
        if discard {
            self.entries.clear();
        }
    }

    pub(super) fn install(&mut self, tick: u64, state: Option<P::State>, axes: [f32; 3]) {
        self.live = false;
        self.recover_through = 0;
        self.confirmed = state.map(|state| ControllerView {
            tick,
            previous: state.clone(),
            current: state,
            interpolation: 1.0,
            predicted: false,
        });
        self.confirmed_axes = axes;
        self.entries.retain(|entry| entry.tick > tick);
    }

    // The client calls this only once playout is back in step.
    pub(super) fn resume(&mut self) {
        if !self.live {
            self.replay();
        }
    }

    pub(super) fn view(&self, interpolation: f64) -> Option<ControllerView<P::State>> {
        let confirmed = self.confirmed.as_ref()?;
        if self.live
            && let Some(entry) = self.entries.back()
            && let Some(state) = &entry.state
        {
            let previous = self
                .entries
                .iter()
                .rev()
                .nth(1)
                .and_then(|previous| previous.state.as_ref())
                .unwrap_or(&confirmed.current);
            return Some(ControllerView {
                tick: entry.tick,
                previous: previous.clone(),
                current: state.clone(),
                interpolation,
                predicted: true,
            });
        }
        Some(ControllerView {
            interpolation,
            ..confirmed.clone()
        })
    }

    pub(super) fn author(&mut self, authored: InputFrame<W::Action>, stalled: bool) {
        let target = authored.tick;
        let Some(last) = self
            .entries
            .back()
            .map(|entry| entry.tick)
            .or_else(|| self.confirmed.as_ref().map(|state| state.tick))
        else {
            return;
        };
        if target <= last {
            return;
        }
        let first_retained = target.saturating_sub(self.span as u64 - 1);
        if first_retained > self.entries.front().map_or(last + 1, |entry| entry.tick) {
            self.live = false;
            if stalled {
                // A burst can drain to the buffer edge before the rest arrives.
                // Wait until the world has crossed the input authored in the stall.
                self.recover_through = target;
            }
            while self
                .entries
                .front()
                .is_some_and(|entry| entry.tick < first_retained)
            {
                self.entries.pop_front();
            }
        }
        for tick in (last + 1).max(first_retained)..target {
            self.push(tick, None);
        }
        self.push(target, Some(authored));
    }

    fn push(&mut self, tick: u64, frame: Option<InputFrame<W::Action>>) {
        let previous = self.entries.back();
        let mut entry = Entry {
            tick,
            frame,
            axes: previous.map_or(self.confirmed_axes, |entry| entry.axes),
            state: None,
        };
        if self.live
            && let Some(state) = previous
                .and_then(|entry| entry.state.as_ref())
                .or_else(|| self.confirmed.as_ref().map(|state| &state.current))
        {
            let held = entry.axes;
            Self::predict(&self.rules, &mut entry, state, held);
        }
        self.entries.push_back(entry);
    }

    fn predict<'a>(
        rules: &P::Rules,
        entry: &'a mut Entry<W::Action, P::State>,
        state: &P::State,
        held: [f32; 3],
    ) -> (&'a P::State, [f32; 3]) {
        let input = entry.frame.as_ref().map_or(
            ControllerInput {
                axes: held,
                actions: &[],
            },
            |frame| ControllerInput {
                axes: frame.axes,
                actions: &frame.actions,
            },
        );
        entry.axes = input.axes;
        (
            entry.state.insert(P::step(state.clone(), input, rules)),
            entry.axes,
        )
    }

    fn replay(&mut self) {
        let Some(confirmed) = self.confirmed.as_ref().filter(|confirmed| {
            confirmed.tick >= self.recover_through
                && self
                    .entries
                    .front()
                    .is_none_or(|entry| entry.tick == confirmed.tick + 1)
        }) else {
            self.live = false;
            return;
        };
        let mut state = &confirmed.current;
        let mut axes = self.confirmed_axes;
        for entry in &mut self.entries {
            (state, axes) = Self::predict(&self.rules, entry, state, axes);
        }
        self.live = true;
    }

    pub(super) fn confirm(
        &mut self,
        tick: u64,
        actual: Option<P::State>,
        axes: [f32; 3],
        verified: Option<SlotResult>,
        observe: &mut impl FnMut(PredictionEvent<P::State>),
    ) {
        let Some(actual) = actual else {
            self.install(tick, None, axes);
            return;
        };
        let previous = self
            .confirmed
            .take()
            .map_or_else(|| actual.clone(), |view| view.current);
        self.confirmed = Some(ControllerView {
            tick,
            previous,
            current: actual,
            interpolation: 1.0,
            predicted: false,
        });
        self.confirmed_axes = axes;
        let entry = self.entries.pop_front_if(|entry| entry.tick == tick);
        let Some(result) = verified else {
            self.suspend(false);
            return;
        };
        let Some(entry) = entry.filter(|_| self.live) else {
            return;
        };
        let predicted = entry.state.expect("live prediction has endpoints");
        let admitted = entry
            .frame
            .as_ref()
            .is_some_and(|frame| frame.origin.sequence == result.frame);
        let confirmed = &self
            .confirmed
            .as_ref()
            .expect("confirmed controller")
            .current;
        let equal = P::same_bits(&predicted, confirmed);
        observe(PredictionEvent::Compared {
            tick,
            admitted,
            equal,
        });
        if equal && entry.axes.map(f32::to_bits) == axes.map(f32::to_bits) {
            return;
        }
        // The last speculative endpoint is about to be replaced. On the exact
        // match path above we neither clone it nor walk the retained history.
        let (horizon, before) = self.entries.back().map_or_else(
            || (tick, predicted),
            |head| {
                (
                    head.tick,
                    head.state.clone().expect("live prediction has endpoints"),
                )
            },
        );
        self.replay();
        let after = self
            .entries
            .back()
            .filter(|_| self.live)
            .and_then(|head| head.state.as_ref())
            .unwrap_or_else(|| {
                &self
                    .confirmed
                    .as_ref()
                    .expect("confirmed controller")
                    .current
            });
        if !equal || !P::same_bits(&before, after) {
            let cause = if result.commands != 0 {
                CorrectionCause::Command
            } else if entry.frame.is_none() {
                CorrectionCause::AuthoringGap
            } else if !admitted {
                CorrectionCause::HeldFrame
            } else {
                CorrectionCause::Rule
            };
            observe(PredictionEvent::Corrected(Correction {
                tick,
                horizon,
                before,
                after: after.clone(),
                replayed: self.entries.len(),
                cause,
            }));
        }
    }
}
