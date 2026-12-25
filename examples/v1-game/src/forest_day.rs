//! Shared proving-ground inputs, independent of presentation and host cadence.
use std::sync::Arc;
use thrum_cloud_model::{
    DayChange, DayEdit, DayRate, Ground, GroundState, Parameters, State, WeatherSelection,
};

use crate::simulation::{Command, Weather};

const START: f64 = 16.4 / 24.0;
const RAIN_START: f64 = 16.0 / 24.0;
const WIND: [f64; 2] = [2.0, 0.0];
pub(crate) const DAWN_TICK: u64 = 411;
pub(crate) const RAIN_SKIP_TICK: u64 = 416;

pub(crate) fn weather(ground: &Arc<Ground>) -> Result<Weather, thrum_cloud_model::Error> {
    let mut state = State::new(sky(0.0), 12.0, 0)?;
    state.set_ground(GroundState::new(
        vec![0.0; ground.rows().len()],
        0.0,
        244_000.0,
    )?);
    Weather::forest(state, Arc::clone(ground), START)
}

pub(crate) fn rain_weather(
    ground: &Arc<Ground>,
    rain: crate::rain::ForestRain,
) -> Result<Weather, thrum_cloud_model::Error> {
    let mut state = State::new(sky(0.0), 0.7, 0)?;
    state.set_ground(GroundState::new(
        vec![0.0; ground.rows().len()],
        0.0,
        244_000.0,
    )?);
    Weather::forest_with_rain(state, Arc::clone(ground), RAIN_START, Some(rain))
}

fn sky(coverage: f64) -> Parameters {
    Parameters {
        coverage,
        kind: 0.66,
        wind: WIND,
        time_scale: 1.0,
        tower: None,
    }
}

fn span(tick: u64, first: u64, last: u64, from: f64, to: f64) -> f64 {
    let tick_count = |n| f64::from(u16::try_from(n).expect("dusk spans fit in u16"));
    let fraction = tick_count(tick - first) / tick_count(last - first);
    // Bank density is nonlinear at emergence. Give the first and last
    // weather keys a zero coverage slope so lobes form and disperse.
    let eased = fraction * fraction * (3.0 - 2.0 * fraction);
    eased.mul_add(to - from, from)
}

pub(crate) fn edits(tick: u64, out: &mut Vec<Command>) {
    use DayChange::{Hold, Jump, LowMist, Rate, Sky};
    let changes: &[DayChange] = match tick {
        50 => &[LowMist(true), Sky(sky(0.25))],
        85 => &[Sky(sky(0.66))],
        111 | 327 => &[Rate(DayRate::Fastest)],
        119 => &[Hold(true)],
        210 => &[Hold(false), Rate(DayRate::TimeLapse)],
        211..=275 => &[Sky(sky(span(tick, 210, 275, 0.66, 0.74)))],
        // A small coverage change near the deck threshold opens a wide
        // area. Ease across just that narrow interval through twilight,
        // then clear the remaining optical depth once the sky is dark.
        300..=344 => &[Sky(sky(span(tick, 299, 344, 0.74, 0.66)))],
        345..=373 => &[Sky(sky(span(tick, 344, 373, 0.66, 0.0)))],
        DAWN_TICK => &[Jump(6.55 / 24.0), Rate(DayRate::Ordinary), Sky(sky(0.12))],
        _ => &[],
    };
    out.extend(
        changes
            .iter()
            .copied()
            .map(|change| Command::EditForestDay(DayEdit { tick, change })),
    );
}

pub(crate) fn rain_edits(tick: u64, out: &mut Vec<Command>) {
    use DayChange::{Hold, Jump, Rate, Weather as Select};
    let changes: &[DayChange] = match tick {
        35 => &[Hold(true), Select(WeatherSelection::Clear)],
        45 => &[Select(WeatherSelection::LowMist)],
        100 => &[Select(WeatherSelection::Fog)],
        165 => &[Select(WeatherSelection::Overcast)],
        210 => &[Select(WeatherSelection::Rain)],
        315 => &[
            Select(WeatherSelection::Overcast),
            Hold(false),
            Rate(DayRate::TimeLapse),
        ],
        375 => &[
            Select(WeatherSelection::Rain),
            Jump(23.5 / 24.0),
            Rate(DayRate::Fastest),
        ],
        RAIN_SKIP_TICK => &[
            Select(WeatherSelection::Overcast),
            Jump(15.5 / 24.0),
            Rate(DayRate::Ordinary),
        ],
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
    let env_tick_samples = world.drain_env_tick_samples();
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
    let rain = page.forest_rain().map(|rain| {
        let ex = rain.exchange();
        let receipt = ex.last_receipt();
        let cursor = ex.cursor();
        let open = ex.stores().store(0, 0);
        json!({
            "flux": rain.page().record.flux,
            "drying": rain.page().record.drying,
            "incident_kg": receipt.incident_kg,
            "canopy_sink_kg": receipt.canopy_sink_kg,
            "first_receiver_kg": receipt.first_receiver_kg,
            "cursor_tick": cursor.applied_tick,
            "stream_digest": cursor.stream_digest,
            "open_surface_m": open.surface,
            "open_pores_fill": open.fill,
        })
    });
    json!({
        "tick": tick,
        "phase_previous": phase.sample(0.0),
        "phase": phase.sample(1.0),
        "control_epoch": phase.control_epoch(),
        "cut_epoch": phase.cut_epoch(),
        "held": phase.held(),
        "preset": format!("{:?}", phase.rate()),
        "weather": phase.weather().name(),
        "travel": cloud.travel(),
        "cloud_evolution": cloud.time(),
        "wind": cloud.parameters().wind,
        "coverage": cloud.parameters().coverage,
        "cooling": cloud.ground().cooling(),
        "mist": cloud.ground().amount(0, true),
        "fog_bank": cloud.ground().amount(1, false),
        "haze_range": cloud.ground().visual_range(),
        "sun": sun.toward_sun.map(f32::to_bits),
        "lux": sun.top_illuminance_lux,
        "celestial_basis": sun.equatorial_to_world.map(|axis| axis.map(f32::to_bits)),
        "rain": rain,
        "fauna": page.fauna().map(|f| crate::fauna::observe(f)),
        "env_tick_samples": env_tick_samples,
    })
}
