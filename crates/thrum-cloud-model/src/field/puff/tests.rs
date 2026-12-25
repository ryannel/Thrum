use crate::{Field, Profile, Type};

#[test]
fn shape_extent_fits_each_mature_cell() {
    const DEPTH: [f64; 2] = [1450.0, 3800.0];
    // Subtracting a world-space centre from a puff's position can lose a
    // few ulps at the outer lattice sites.
    const ROUNDING_METRES: f64 = 1e-9;
    let weather = Profile {
        pitch: 4600.0,
        period: 1800.0,
        puff_fade: 300.0,
        puff_erosion: 0.85,
        detail_mean: 0.5,
        erosion: 0.61,
    };
    let kind = Type {
        base: 1600.0,
        depth: DEPTH,
        liquid_water: 0.00032,
        droplet_radius: 12e-6,
        deck: 0.0,
        profile: [0.25, 0.47],
    };
    let field = Field::new(39, weather, vec![kind; 2]).expect("fair field");
    for i in -5..=5 {
        for j in -5..=5 {
            let cell = field.cell(i, j, 0);
            let depth = DEPTH[0] + cell.depth * (DEPTH[1] - DEPTH[0]);
            let shape = field.shape(cell, DEPTH, 300.0);
            assert!(shape.spheres.len() > 1);
            for puff in shape.spheres {
                let [x, y, z] = puff.centre;
                let reach = (x - cell.centre[0]).hypot(z - cell.centre[1]) + puff.radius;
                let top = y + puff.radius;
                assert!(
                    reach <= cell.radius + ROUNDING_METRES,
                    "{i}, {j}: {reach} m"
                );
                assert!(top <= depth + ROUNDING_METRES, "{i}, {j}: {top} m");
            }
        }
    }
}

#[test]
fn weak_plume_fringe_does_not_follow_isolated_noise_crossings() {
    use super::{PLUME_THRESHOLD_MEAN, coherent_plume_threshold, plume_edge_density};

    let mean = 0.85 * PLUME_THRESHOLD_MEAN;
    let thresholds = [0.10, 0.58];
    let density = |profile| {
        thresholds.map(|threshold| {
            plume_edge_density(profile, coherent_plume_threshold(profile, threshold, mean))
        })
    };
    let faint = density(0.05);
    assert_eq!(faint[0].to_bits(), faint[1].to_bits());
    let [thin, _] = density(0.18);
    assert!(thin > 0.0 && thin < 0.03, "a wisp, not a dot: {thin}");

    let crown = density(0.44);
    assert!(
        crown[0] > crown[1] + 0.1,
        "the visible billow still has relief"
    );
}
