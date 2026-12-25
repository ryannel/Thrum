use std::{
    any::TypeId,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex},
};

use thrum_core::sim::Executor;

use super::{Landing, Names, Program, Step};
use crate::game::multiplayer::prediction::Snapshot;
use crate::{
    Error, Result, Tick, TickNumber,
    entity::Changes,
    rule::{
        Invocation, ReadContextParts,
        access::{Bindings, Column},
        params::Context,
    },
    runtime::Candidate,
};

#[derive(Default)]
pub(crate) struct Reads {
    pub(crate) columns: Vec<Column>,
    pub(crate) resources: Vec<TypeId>,
}

pub(crate) struct ControllerRules {
    scenes: Vec<Vec<(usize, Arc<Mutex<Step>>)>>,
    reads: Vec<Reads>,
    /// The first control function that a copy of its character alone cannot answer, and what in it asks for more.
    waits: Option<(&'static str, String)>,
    names: Arc<Names>,
    content: Arc<crate::content::Catalog>,
    rate: u32,
}

impl Program {
    pub(crate) fn controller_rules(&self) -> ControllerRules {
        let mut scenes = vec![Vec::new(); self.scenes.len()];
        let mut reads: Vec<_> = (0..scenes.len()).map(|_| Reads::default()).collect();
        let mut waits = None;
        for (id, slot) in self.slots.iter().enumerate() {
            let step = slot.step.lock().expect("registered step");
            let Step::Main(scene, _, rule) = &*step else {
                continue;
            };
            if !rule.control || rule.unpredicted {
                continue;
            }
            if let Some(more) = std::iter::once(&rule.invoke.signature)
                .chain(rule.conditions.iter().map(|condition| &condition.signature))
                .find_map(|signature| signature.needs_the_world())
            {
                waits.get_or_insert_with(|| (rule.invoke.name, more.to_owned()));
                continue;
            }
            scenes[*scene].push((id, Arc::clone(&slot.step)));
            let reads = &mut reads[*scene];
            for signature in std::iter::once(&rule.invoke.signature)
                .chain(rule.conditions.iter().map(|condition| &condition.signature))
            {
                for (column, _) in signature.columns() {
                    if !reads.columns.iter().any(|entry| entry.key == column.key) {
                        reads.columns.push(column);
                    }
                }
                for kind in signature.prediction_resources() {
                    if !reads.resources.contains(&kind) {
                        reads.resources.push(kind);
                    }
                }
            }
        }
        ControllerRules {
            scenes,
            reads,
            waits,
            names: Arc::clone(&self.names),
            content: Arc::clone(&self.content),
            rate: self.rate,
        }
    }
}

impl ControllerRules {
    pub(crate) fn reads(&self, scene: usize) -> &Reads {
        &self.reads[scene]
    }

    pub(crate) fn waits(&self) -> Option<&(&'static str, String)> {
        self.waits.as_ref()
    }

    pub(crate) fn enabled(&self) -> bool {
        self.scenes.iter().any(|scene| !scene.is_empty())
    }

    pub(crate) fn step(&self, snapshot: &mut Snapshot) -> Result {
        let state = std::mem::take(&mut snapshot.state);
        let mut candidate = Candidate {
            state,
            content: Arc::clone(&self.content),
            control_emissions: Some(Vec::new()),
            ..Candidate::default()
        };
        let result = if candidate.state.rules_wait() {
            Ok(())
        } else {
            self.run(snapshot, &mut candidate)
        };
        candidate
            .space
            .get_mut()
            .expect("prediction paths")
            .cuts(&mut candidate.state.cuts);
        candidate
            .space3d
            .get_mut()
            .expect("prediction paths")
            .cuts(&mut candidate.state.cuts);
        let still = candidate
            .requests
            .lock()
            .expect("prediction requests")
            .still;
        candidate.state.stand_still(still, snapshot.tick);
        snapshot.state = candidate.state;
        if result.is_ok() {
            snapshot.emissions.record(
                snapshot.tick,
                crate::game::multiplayer::prediction_ticks(self.rate),
                candidate.events,
                candidate.control_emissions.expect("predicted emissions"),
                candidate.answered,
            );
        }
        result
    }

    fn run(&self, snapshot: &mut Snapshot, candidate: &mut Candidate) -> Result {
        let scene = candidate.state.scene;
        let phase = candidate.state.phase;
        let mut changes = Changes::default();
        for (id, slot) in &self.scenes[scene] {
            let mut slot = slot.lock().expect("registered control step");
            let Step::Main(_, when_phase, rule) = &mut *slot else {
                unreachable!("controller schedule holds only control steps");
            };
            if when_phase.is_some() && *when_phase != phase {
                continue;
            }
            let state = &candidate.state;
            let elapsed = if when_phase.is_some() {
                state.phase_clock.elapsed
            } else {
                state
                    .tick_number(snapshot.tick)
                    .saturating_sub(state.scene_entered)
            };
            if !rule.active(&self.names, state, elapsed, self.rate) {
                continue;
            }

            candidate.heard_a_hand();
            let before = candidate.events.lengths().collect::<Vec<_>>();
            let result = catch_unwind(AssertUnwindSafe(|| {
                for condition in &rule.conditions {
                    if !condition.predict(|invocation| {
                        self.invoke(invocation, snapshot, candidate, &mut changes)
                    })? {
                        return Ok(());
                    }
                }
                self.invoke(&mut rule.invoke, snapshot, candidate, &mut changes)
            }));
            result.unwrap_or_else(|_| {
                Err(Error::invalid(rule.invoke.name, "predicted rule panicked"))
            })?;
            crate::game::multiplayer::prediction::EmissionRange::record(
                candidate
                    .control_emissions
                    .as_mut()
                    .expect("predicted emissions"),
                snapshot.player,
                *id,
                &before,
                &candidate.events,
            );
        }
        if candidate.state.phase_clock.remaining == Some(0) {
            candidate.state.phase_clock.remaining = None;
        }
        Ok(())
    }

    fn invoke<O>(
        &self,
        invocation: &mut Invocation<O>,
        snapshot: &mut Snapshot,
        candidate: &mut Candidate,
        changes: &mut Changes,
    ) -> Result<O> {
        let state = &candidate.state;
        let parts = ReadContextParts {
            entities: &Arc::default(),
            executor: Executor::serial(),
            tick: Tick {
                number: TickNumber(state.tick_number(snapshot.tick)),
                rate: self.rate,
                scene_entered: TickNumber(state.scene_entered),
                phase_time: state.phase_clock.time(self.rate),
            },
            seed: state.seed,
            stage: Landing::Rules,
            stream: invocation.stream,
            run: snapshot.player.control_stream(),
            names: &self.names,
            read_answers: crate::input::offer::ReadAnswers::None,
            player: Some((snapshot.player, Some(snapshot.entity))),
        };
        let mut context = Context {
            world: None,
            controller: Some(&mut snapshot.columns),
            controller_resources: Some(&snapshot.resources),
            bindings: &Bindings::default(),
            candidate,
            columns: &[],
            changes,
            name: invocation.name,
        };
        let output = catch_unwind(AssertUnwindSafe(|| invocation.call(&mut context, &parts)))
            .unwrap_or_else(|_| Err(Error::invalid(invocation.name, "predicted rule panicked")))?;
        if let Some(error) = candidate
            .requests
            .lock()
            .expect("prediction requests")
            .error
            .take()
        {
            return Err(error);
        }
        Ok(output)
    }
}
