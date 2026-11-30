use super::*;

#[test]
fn high_lake_trade_and_strong_keep_the_basis_and_select_distinct_powers() {
    let site = DiveSite::HighLake;
    let trade = dive_forcing(Wind::Trade, site, true);
    let strong = dive_forcing(Wind::Strong, site, true);
    let physical = |forcing: &Forcing| {
        let swell = forcing.swells[0];
        [
            forcing.wind_speed,
            forcing.wind_direction,
            swell.significant_height,
            swell.wavelength,
            swell.direction,
        ]
        .map(f64::to_bits)
    };
    assert_eq!(physical(&trade), physical(&strong));

    let trade_waves = dive_spectrum(Wind::Trade, site, true, &trade).unwrap();
    let strong_waves = dive_spectrum(Wind::Strong, site, true, &strong).unwrap();
    let ordinary = Spectrum::build(&strong).unwrap();
    let power = |spectrum: &Spectrum, lattice: [i32; 2]| {
        let band = &spectrum.cascades[0];
        let vector = lattice.map(|axis| f64::from(axis) * (std::f64::consts::TAU / band.length()));
        let mode = band
            .components()
            .iter()
            .find(|wave| wave.wave_vector.map(f64::to_bits) == vector.map(f64::to_bits))
            .unwrap();
        0.5 * mode.amplitude.powi(2)
    };
    for (lattice, designed) in [([65, -9], 0.0060), ([68, 8], 0.0042), ([58, 22], 0.0031)] {
        assert!((power(&trade_waves, lattice) - designed).abs() < 1e-14);
        assert_eq!(
            power(&strong_waves, lattice).to_bits(),
            power(&ordinary, lattice).to_bits()
        );
        assert_ne!(
            power(&strong_waves, lattice).to_bits(),
            power(&trade_waves, lattice).to_bits()
        );
    }
    thrum_sea_model::Transition::new(trade_waves, strong_waves, 1.0, 0.85)
        .expect("the authored cold-start endpoints share all wave identities");
}

#[test]
fn high_lake_startup_shelters_every_band_except_the_authored_trade_short_modes() {
    let site = DiveSite::HighLake;
    let forcing = dive_forcing(Wind::Strong, site, true);
    let strong_waves = dive_spectrum(Wind::Strong, site, true, &forcing).unwrap();
    let trade_waves = dive_spectrum(Wind::Trade, site, true, &forcing).unwrap();
    let strong = dive_map(Wind::Strong, site, true, &forcing, &strong_waves, 0.0).unwrap();
    let trade = dive_map(Wind::Trade, site, true, &forcing, &trade_waves, 0.0).unwrap();
    let lake = strong.body(1).unwrap();
    let ordinary = thrum_water_model::shelter(&forcing, lake.fetch).unwrap();
    assert!(ordinary[1] < 1.0);
    assert_eq!(lake.gains.map(f64::to_bits), ordinary.map(f64::to_bits));
    let mut authored = ordinary;
    authored[1] = 1.0;
    assert_eq!(
        trade.body(1).unwrap().gains.map(f64::to_bits),
        authored.map(f64::to_bits)
    );
}
