//! One population of background particles for the outdoor weather
//! passages. The same incoming air drives aerosol and surface exchange.
use super::{Sounding, State};
use thrum_cloud_model::{Error, GroundState, visual_range};

/// Green gas extinction in the Earth profile, in inverse metres.
pub(super) const GAS: f64 = 11.6e-6;

// Representative boreal background extinction at 550 nm. Use projected
// area for the loading change. The spectral slope falls with size.
// These two optical closures are approximations, not a Mie solver.
fn haze(air: Sounding) -> Result<(f64, f64), Error> {
    let growth = air.aerosol_growth(0.1e-6, 0.3)?;
    let range = visual_range(20.1e-6 * growth * growth, GAS)?;
    Ok((range, 1.5 / growth))
}

pub(super) fn initial(air: Sounding) -> Result<GroundState, Error> {
    let (range, exponent) = haze(air)?;
    GroundState::new(vec![], 0., range)?.with_angstrom_exponent(exponent)
}

pub(super) fn change(state: &mut State, air: Sounding) -> Result<(), Error> {
    let (range, exponent) = haze(air)?;
    let ground = state.ground_mut();
    ground.set_targets(&[], 0., range)?;
    ground.set_angstrom_target(exponent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clouds::passage::Passage;

    #[test]
    fn drier_inflow_changes_the_published_range_without_a_camera_or_a_condensate_count() {
        let take = "drift".parse::<Passage>().unwrap();
        let (_, mut state) = take.weather().unwrap();
        let mut still = state.clone();
        let ground = take.mist_ground().unwrap();
        let incoming = take.forcing().change.unwrap().inflow;
        let start = state.ground().visual_range();
        let slope = state.ground().angstrom_exponent();
        assert!((21_000.0..22_000.0).contains(&start));
        assert!((0.50..0.53).contains(&slope));
        change(&mut state, incoming).unwrap();
        assert_eq!(state.ground().visual_range(), start);
        for tick in 1..=240 {
            state.step_day(tick, 1. / 60., 15., &ground).unwrap();
            still.step_day(tick, 1. / 60., 15., &ground).unwrap();
        }
        assert_eq!(still.ground().visual_range(), start);
        assert!(state.ground().visual_range() > 100_000.);
        assert!(state.ground().angstrom_exponent() > 1.3);
        assert_eq!(still.ground().surface_air(0), state.ground().surface_air(0));
    }
}
