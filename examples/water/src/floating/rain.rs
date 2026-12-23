//! The launch uses its displacement shell, wheelhouse and panes for rain.

mod lake;
use super::{
    draw,
    section::{self, KEEL, shell},
};
use glam::DVec3;
pub(crate) use lake::{DeckRain, Setup};
use std::sync::Arc;
use thrum_rain_model::{
    GroundClass, MovingPatch, MovingReceiver, Profile, RainError, Shelter, ShelterGrid,
};

const PLANK: usize = 0;
const SEAM: usize = 1;
const CABIN: usize = 2;
const SCUPPER: usize = 3;
const CAULK_SHARE: f64 = 0.0038 / 0.098;

// Quadrature over the actual triangles, with neither a second profile
// for the bow nor a flat plane bridging the sheer. A seam and its plank
// are subareas of one sample, so together they admit one patch of rain.
fn samples(faces: &mut Vec<MovingPatch>, [a, b, c]: [DVec3; 3], deck: bool) {
    let edge = [
        a.distance_squared(b),
        b.distance_squared(c),
        c.distance_squared(a),
    ];
    let longest = if edge[0] >= edge[1].max(edge[2]) {
        0
    } else if edge[1] >= edge[2] {
        1
    } else {
        2
    };
    if edge[longest] > 0.19 * 0.19 {
        let [u, v, w] = match longest {
            0 => [a, b, c],
            1 => [b, c, a],
            _ => [c, a, b],
        };
        let mid = u.midpoint(v);
        samples(faces, [u, mid, w], deck);
        samples(faces, [mid, v, w], deck);
        return;
    }
    let area_vector = (b - a).cross(c - a) * 0.5;
    let area = area_vector.length();
    if area < 1e-10 {
        return;
    }
    let normal = area_vector / area;
    if normal.y < -0.5 {
        return;
    }
    let q = (a + b + c) / 3.;
    let mut add = |share, class| {
        faces.push(MovingPatch {
            local: q.to_array(),
            normal: normal.to_array(),
            area: area * share,
            class,
        });
    };
    if deck {
        let edge = section::OFFSETS
            .array_windows()
            .find(|[a, b]| f64::from(a.0) <= q.x && q.x <= f64::from(b.0))
            .is_some_and(|[a, b]| {
                let u = (q.x - f64::from(a.0)) / f64::from(b.0 - a.0);
                let half = 1.01 * f64::from(a.1).mul_add(1. - u, f64::from(b.1) * u);
                half - q.z.abs() < 0.052
            });
        add(1. - CAULK_SHARE, if edge { SCUPPER } else { PLANK });
        add(CAULK_SHARE, SEAM);
    } else {
        add(1., CABIN);
    }
}

fn receiver(dt: f64) -> Result<MovingReceiver, RainError> {
    let mut cabin = draw::rain_shell();
    let mut patches = Vec::new();
    for &face in &cabin {
        samples(&mut patches, face.map(DVec3::from_array), false);
    }
    draw::rain_hatches(|face, lid| {
        samples(&mut patches, face.map(DVec3::from_array), lid);
        cabin.push(face);
    });
    let rows = shell::rings(KEEL);
    shell::deck(rows.last().expect("upper ring"), |p| {
        samples(&mut patches, p.map(glam::Vec3::as_dvec3), true);
    });
    let grid = ShelterGrid::prepare(
        [-2.6, -1.1],
        [56, 22],
        &[
            Shelter {
                name: "launch hull".into(),
                share: 0.,
                triangles: shell::geometry(KEEL),
            },
            Shelter {
                name: "wheelhouse and hatches".into(),
                share: 0.,
                triangles: cabin,
            },
        ],
        &Profile {
            canopy_cell: 0.1,
            edge_width: 0.,
            ..Profile::default()
        },
    )?;
    // The thin optical layer on finished timber takes a few microns
    // before the relief starts filling. Rates are kg/(m² s), depths m.
    let wood = GroundClass {
        soak: 0.006,
        pores: 0.000_010,
        porosity: 0.78,
        relief: 0.000_036,
        ..GroundClass::bare(0.)
    };
    let caulk = GroundClass {
        relief: 0.000_005,
        ..GroundClass::bare(0.)
    };
    // A non-porous finish holds a thin adherent film even on a vertical
    // pane. There is no colour absorption. Excess drains overboard.
    let finish = GroundClass {
        soak: 0.008,
        pores: 0.000_008,
        relief: 0.000_012,
        ..GroundClass::bare(0.)
    };
    let scupper = GroundClass {
        pores: 0.000_004,
        relief: 0.000_009,
        ..wood
    };
    MovingReceiver::new(
        Arc::new(grid),
        patches,
        vec![wood, caulk, finish, scupper],
        dt,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DQuat;
    use thrum_rain_model::{RainInterval, ReceiverMotion};

    #[test]
    fn wet_planks_and_a_dry_cabin_share_the_launch_silhouette() {
        let dt = 1. / 60.;
        let mut boat = receiver(dt).expect("prepare launch");
        let pose = ReceiverMotion {
            position: [0.; 3],
            rotation: DQuat::IDENTITY.to_array(),
            velocity: [11., 0., 0.],
            angular: [0.; 3],
        };
        let interval = RainInterval {
            from_tick: 0,
            to_tick: 1,
            source_revision: 1,
            control_epoch: 0,
            product_revisions: [1, 1],
            flux: 0.03,
            drying: 0.,
            world_dt: dt,
        };
        let receipt = boat.apply(interval, pose, [11., -7., 0.]).unwrap();
        assert!(receipt.balance_error().abs() < 1e-9);
        let mut exposed = [0.; 2];
        let mut covered = 0.;
        let mut hatch = [0.; 2];
        let mut roof = 0.;
        let mut seams = 0.;
        for ((p, mass), store) in boat
            .patches()
            .iter()
            .zip(boat.received())
            .zip(boat.stores())
        {
            let [x, y, z] = p.local;
            if p.class == PLANK {
                if x.abs() < 0.65 && z.abs() < 0.48 {
                    assert_eq!(*mass, 0., "water inside wheelhouse at {p:?}");
                    covered += p.area;
                } else if (-2.35..-1.43).contains(&x) && z.abs() < 0.5 && y < 1.55 {
                    assert_eq!(*mass, 0., "water through the after hatch at {p:?}");
                    hatch[0] += p.area;
                } else if (1.49..1.87).contains(&x) && z.abs() < 0.30 && y < 1.4 {
                    assert_eq!(*mass, 0., "water through the fore hatch at {p:?}");
                } else if x.abs() > 1.4 && z.abs() < 0.5 && *mass > 0. {
                    if x < 0. && y > 1.62 {
                        hatch[1] += p.area;
                    }
                    assert!(*mass > 0. && store.fill > 0., "dry open plank at {p:?}");
                    exposed[usize::from(x > 0.)] += p.area;
                }
            } else if p.class == SEAM && *mass > 0. {
                seams += p.area;
                assert!(store.surface > 0.);
            }
            if y > 2.37 && *mass > 0. {
                roof += p.area;
            }
        }
        assert!(
            covered > 0.9 && roof > 1.8 && exposed.iter().all(|v| *v > 0.65) && seams > 0.08,
            "covered {covered} roof {roof} exposed {exposed:?} caulk {seams}"
        );
        assert!(
            hatch.iter().all(|&a| a > 0.70),
            "covered timber and wet lid {hatch:?}"
        );
        assert_eq!(boat.water_exposure([0., 0., 0.]), 0.);
        assert_eq!(boat.water_exposure([0., 0., 1.1]), 1.);
    }
}
