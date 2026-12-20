//! One population of background particles for the outdoor weather
//! passages. The same incoming air drives aerosol and surface exchange.
use super::{Sounding, State};
use thrum_cloud_model::{Error, GroundState, aerosol_extinction, visual_range};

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

// A well-mixed column loses a fraction of its old particles each time
// the wind crosses the fetch. Mix optical cross sections, then take the
// logarithmic wavelength derivative at green for the effective exponent.
pub(super) fn change(state: &mut State, air: Sounding, crossings: f64) -> Result<(), Error> {
    let (range, exponent) = haze(air)?;
    let ground = state.ground_mut();
    let range_now = ground.visual_range();
    let slope = ground.angstrom_exponent();
    if crossings == 0.
        || (range_now.to_bits() == range.to_bits() && slope.to_bits() == exponent.to_bits())
    {
        return Ok(());
    }
    let old = aerosol_extinction(range_now, GAS)?;
    let incoming = aerosol_extinction(range, GAS)?;
    let replaced = -(-crossings).exp_m1();
    let mixed = old + replaced * (incoming - old);
    ground.set_targets(&[], 0., visual_range(mixed, GAS)?)?;
    ground.set_angstrom_target(slope + (replaced * incoming / mixed) * (exponent - slope))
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
        let dt = 1. / 60.;
        let fraction = 3.8 * dt / take.forcing().surface.unwrap().1;
        change(&mut state, incoming, fraction).unwrap();
        assert_eq!(state.ground().visual_range(), start);
        for tick in 1..=240 {
            if tick > 1 {
                change(&mut state, incoming, fraction).unwrap();
            }
            state.step_day(tick, dt, 15., &ground).unwrap();
            still.step_day(tick, 1. / 60., 15., &ground).unwrap();
        }
        assert_eq!(still.ground().visual_range(), start);
        let (range, exponent) = haze(incoming).unwrap();
        let initial = aerosol_extinction(start, GAS).unwrap();
        let final_air = aerosol_extinction(range, GAS).unwrap();
        let held = (-240. * fraction).exp();
        let b = held * initial + (1. - held) * final_air;
        let power = (held * initial * slope + (1. - held) * final_air * exponent) / b;
        assert!(state.ground().visual_range() > start);
        assert!(state.ground().visual_range() < range);
        assert!((state.ground().visual_range() - visual_range(b, GAS).unwrap()).abs() < 1e-6);
        assert!((state.ground().angstrom_exponent() - power).abs() < 1e-10);
        assert_eq!(still.ground().surface_air(0), state.ground().surface_air(0));
    }
}
