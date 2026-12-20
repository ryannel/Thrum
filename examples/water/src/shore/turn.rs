//! The weather and the body of water read the same wind publication.
//! Prepare both sets of powers before the first tick. Neither rendering
//! nor worker completion time chooses when the new air arrives.

use crate::clouds::passage::WindChange;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use thrum_render::extract::SourceTick;
use thrum_sea::PreparedForcing;
use thrum_sea_model::{Forcing, Spectrum};
use thrum_water::LiveForcing;
use thrum_water_model::Map;

pub(crate) struct Turn {
    pub(crate) field: Arc<Mutex<Option<LiveForcing>>>,
    first: PreparedForcing,
    last: PreparedForcing,
    change: WindChange,
}

impl Turn {
    pub(super) fn prepare(
        forcing: &Forcing,
        basis: &Spectrum,
        wind: [f64; 2],
        change: WindChange,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let [x, z] = change.wind;
        let mut next = forcing.clone();
        next.wind_speed = x.hypot(z);
        next.wind_direction = z.atan2(x);
        let target = thrum_water_model::wind_chop(&next)?;
        Ok(Self {
            field: Arc::new(Mutex::new(None)),
            first: PreparedForcing::new(basis.clone())?.with_wind(wind)?,
            last: PreparedForcing::new(target)?.with_wind(change.wind)?,
            change,
        })
    }

    pub(crate) fn at(
        &mut self,
        endpoint: SourceTick,
        step: Duration,
        water: &Map,
    ) -> ([f64; 2], f64) {
        let mut slot = self.field.lock().expect("wind publication");
        if endpoint.tick == 0 {
            // The one open basin uses the whole declared fetch. There is
            // no extra shelter response and the ambient spectrum is live.
            *slot = Some(
                LiveForcing::new(
                    endpoint,
                    self.first.clone(),
                    vec![],
                    step,
                    12,
                    self.change.response,
                )
                .expect("lake wind"),
            );
        }
        let field = slot.as_mut().expect("release before the passage");
        if endpoint.tick == self.change.tick {
            field
                .commit(endpoint, 1, self.last.clone(), vec![], self.change.response)
                .expect("fixed wave basis");
        }
        field.record_map(endpoint, water);
        let now = endpoint.tick as f64 * step.as_secs_f64();
        let change = field
            .at(endpoint.epoch, endpoint.timeline, now)
            .expect("current lake wind");
        let share = if change.revision() == 0 {
            0.
        } else {
            change.transition().weight_at(now).expect("wind response")
        };
        (change.wind_at(now).expect("current wind"), share)
    }
}
