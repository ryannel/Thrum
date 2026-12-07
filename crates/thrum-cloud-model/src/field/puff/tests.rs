use crate::{Field, Profile, Type};

#[test]
fn cluster_extent_fits_each_mature_cell() {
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
            let cluster = field.cluster(cell, 0.5, 1.0, DEPTH, 300.0);
            assert!(!cluster.puffs.is_empty());
            for puff in cluster.puffs {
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
    let weak = thresholds
        .map(|threshold| plume_edge_density(0.18, coherent_plume_threshold(0.18, threshold, mean)));
    assert_eq!(weak[0].to_bits(), weak[1].to_bits());
    assert!(weak[0] > 0.0, "the connected thin fringe remains");

    let crown = thresholds
        .map(|threshold| plume_edge_density(0.44, coherent_plume_threshold(0.44, threshold, mean)));
    assert!(
        crown[0] > crown[1] + 0.1,
        "the visible billow still has relief"
    );
}
