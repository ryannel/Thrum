//! Shared proving-ground inputs, independent of presentation and host cadence.
use std::sync::Arc;
use thrum_cloud_model::{DayChange, DayEdit, DayRate, Ground, Parameters, State};

use crate::simulation::{Command, Weather};

const START: f64 = 16.4 / 24.0;
const WIND: [f64; 2] = [2.0, 0.0];

pub(crate) fn weather(ground: &Arc<Ground>) -> Result<Weather, thrum_cloud_model::Error> {
    let mut state = State::new(sky(0.0), 12.0, 0)?;
    state.set_ground(crate::GroundWeather::Clear.targets().state()?);
    Weather::forest(state, Arc::clone(ground), START)
}

fn sky(coverage: f64) -> Parameters {
    Parameters {
        coverage,
        kind: 0.22,
        wind: WIND,
        time_scale: 1.0,
    }
}

pub(crate) fn edits(tick: u64, out: &mut Vec<Command>) {
    use DayChange::{Hold, Jump, LowMist, Rate, Sky};
    let changes: &[DayChange] = match tick {
        50 => &[LowMist(true), Sky(sky(0.18))],
        111 => &[Rate(DayRate::Fastest)],
        119 => &[Hold(true)],
        210 => &[
            Hold(false),
            Rate(DayRate::TimeLapse),
            Sky(Parameters {
                kind: 0.47,
                ..sky(0.44)
            }),
        ],
        260 => &[Sky(sky(0.14))],
        288 => &[Rate(DayRate::Fastest)],
        320 => &[Sky(sky(0.0))],
        380 => &[Jump(6.55 / 24.0), Rate(DayRate::Ordinary), Sky(sky(0.12))],
        _ => &[],
    };
    out.extend(
        changes
            .iter()
            .copied()
            .map(|change| Command::EditForestDay(DayEdit { tick, change })),
    );
}

/// Snapshot only, including the actual engine Sun sampler and the cloud/aerosol
/// values fed by GameScene extraction. Does not advance or predict the world.
#[cfg(any(target_os = "macos", target_arch = "wasm32"))]
pub(crate) fn observe(world: &mut crate::host::GameWorld) -> serde_json::Value {
    use serde_json::json;
    use thrum_render::runtime::FrameWorld as _;
    let Ok(publication) = world.publication() else {
        return serde_json::Value::Null;
    };
    let page = publication.page;
    let (Some(phase), Some(cloud)) = (page.forest_phase(), page.weather()) else {
        return serde_json::Value::Null;
    };
    let tick = page.id().tick;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "matches the actual Sun sampler precision"
    )]
    let sun = crate::clouds::ground::sun(phase.sample(1.0) as f32, tick, 1.0);
    json!({
        "tick": tick,
        "phase_previous": phase.sample(0.0),
        "phase": phase.sample(1.0),
        "control_epoch": phase.control_epoch(),
        "cut_epoch": phase.cut_epoch(),
        "held": phase.held(),
        "preset": format!("{:?}", phase.rate()),
        "travel": cloud.travel(),
        "cloud_evolution": cloud.time(),
        "wind": cloud.parameters().wind,
        "coverage": cloud.parameters().coverage,
        "cooling": cloud.ground().cooling(),
        "mist": cloud.ground().amount(0, true),
        "haze_range": cloud.ground().visual_range(),
        "sun": sun.toward_sun.map(f32::to_bits),
        "lux": sun.top_illuminance_lux,
        "celestial_basis": sun.equatorial_to_world.map(|axis| axis.map(f32::to_bits)),
    })
}
