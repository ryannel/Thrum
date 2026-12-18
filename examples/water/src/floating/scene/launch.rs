//! A launch crossing the lake in the weather comparison. The same six
//! stations drive heave, roll, pitch, propeller load and the displaced air.
use super::{Body, CraftAndFloats, Hull, foam_hull, pressure};
use glam::DVec3;
use thrum_cloud_model::AirMotion;
use thrum_water::{foam, interaction};
use thrum_water_model::{Field, Map};

pub(crate) struct Launch {
    craft: CraftAndFloats,
    field: Field,
    waves: interaction::Mailbox,
    foam: foam::Input,
}

fn underway() -> Body {
    let mut launch = Body::new(0, Hull::Craft, [8.8, 21.], 0., std::f64::consts::FRAC_PI_2);
    launch.velocity = -4.7 * DVec3::Z;
    launch
}

fn centre(body: &Body) -> [f64; 3] {
    // Centroid of the frontal area of the topsides and cabin.
    (body.position + body.rotation * (DVec3::Y * 1.36)).to_array()
}

impl Launch {
    pub(crate) fn new(
        water: &thrum_water::Water,
        field: Field,
        waves: interaction::Mailbox,
        foam: foam::Input,
    ) -> (Self, Box<dyn thrum_render::contribution::SceneContribution>) {
        let (craft, draw) = CraftAndFloats::new(vec![underway()], water.optics_bodies());
        (
            Self {
                craft,
                field,
                waves,
                foam,
            },
            draw,
        )
    }

    pub(crate) fn step(&mut self, tick: u64, dt: f64, lake: &Map) -> AirMotion {
        let mut fleet = self.craft.fleet.lock().expect("launch");
        fleet.tick = tick;
        if tick == 0 {
            fleet.current[0] = underway();
        }
        let previous = fleet.current[0];
        fleet.previous[0] = previous;
        let launch = &mut fleet.current[0];
        if tick != 0 {
            // Ease off before the far bank. Resolve each station against
            // the incident waves at the simulation clock so matched
            // controls also work with sparse or absent GPU submissions.
            launch.propulsion = -DVec3::Z * ((launch.position.z + 21.) * 1.1).clamp(0., 4.7);
            launch.advance(dt, |_, point| {
                let xz = [point.x, point.z];
                let surface = lake
                    .surface(&self.field, xz, tick as f64 * dt)
                    .expect("lake crossing");
                (surface, lake.bed().height(xz))
            });
        }
        self.waves
            .post_bodies(tick, Some(launch.id), vec![pressure(launch)]);
        self.foam.post(tick, [foam_hull(launch)]);
        AirMotion {
            id: u64::from(launch.id),
            from: centre(&previous),
            to: centre(launch),
            // 2.0 × 0.75 m topsides and 1.3 × 1.1 m cabin.
            radius: ((2.0 * 0.75 + 1.3 * 1.1) / std::f64::consts::PI).sqrt(),
        }
    }
}
