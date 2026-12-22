use thrum::prelude::*;

#[derive(Default, Save)]
pub(super) struct Counter {
    pub(super) steps: u32,
}

pub(super) fn advance(mut counter: ResMut<'_, Counter>, _tick: Tick) {
    counter.steps = counter.steps.saturating_add(1);
}
