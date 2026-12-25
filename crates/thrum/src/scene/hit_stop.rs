//! A few still moments that make a blow land.
use std::sync::{Arc, Mutex, PoisonError};

use crate::{
    Result, Seconds,
    rule::params::{Param, ParameterList, ReadContext},
    runtime::Requests,
};

/// The longest a blow holds the world: half a second.
const LONGEST: Seconds = Seconds::lit(0.5);

/// Hold the world still for a moment, to make a blow land.
///
/// From the next tick the scene's rules wait, and everything they move stands still with every
/// timer. The camera, particles, sound and interface go on. A button pressed meanwhile counts when
/// the rules go on, up to three times.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Component)] struct Hammer { landed: bool }
/// fn strike(hammer: &mut Hammer, mut stop: HitStop) {
///     if std::mem::take(&mut hammer.landed) { stop.hold(seconds(0.06)); }
/// }
/// ```
pub struct HitStop<'t>(&'t mut StillRequests);

impl HitStop<'_> {
    /// Hold the world still for this long, from the next tick on. The longest hold that anybody
    /// asks for wins, and none lasts more than half a second. A scene that is entered meanwhile,
    /// or in the tick that asks, begins at once.
    ///
    /// ```
    /// fn thud(mut stop: thrum::HitStop) { stop.hold(thrum::seconds(0.1)); }
    /// ```
    pub fn hold(&mut self, time: Seconds) {
        let ticks = time.min(LONGEST).ticks(self.0.rate);
        let ticks = u16::try_from(ticks).unwrap_or(u16::MAX);
        let mut requests = self
            .0
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        requests.still = requests.still.max(ticks);
    }
}

#[derive(Default)]
#[doc(hidden)]
/// The SDK's prepared hold.
/// ```
/// use thrum::{HitStop, __derive::{Param, StillRequests}};
/// let _: <HitStop<'static> as Param>::State = StillRequests::default();
/// ```
pub struct StillRequests {
    requests: Arc<Mutex<Requests>>,
    rate: u32,
}

// SAFETY: This adapter only lends its own scratch and acquires no column loans.
#[expect(unsafe_code, reason = "trusted SDK parameter adapter")]
unsafe impl Param for HitStop<'_> {
    type State = StillRequests;
    type Item<'t> = HitStop<'t>;
    // Rules that hold the world need no order among them: the longest wins.
    fn describe(_: &str, _: &mut ParameterList) {}
    fn read(state: &mut Self::State, context: &ReadContext<'_>) -> Result {
        state.requests = Arc::clone(&context.candidate.requests);
        state.rate = context.tick.rate;
        Ok(())
    }
    fn item<'t>(state: &'t mut Self::State, _: &ReadContext<'_>) -> HitStop<'t> {
        HitStop(state)
    }
}
