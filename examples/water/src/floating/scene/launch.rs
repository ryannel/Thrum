//! A launch crossing the lake in the weather comparison. The same six
//! stations drive heave, roll, pitch, propeller load and the displaced air.
mod radiation;

use super::{Body, CraftAndFloats, Hull, foam_contact};
use crate::floating::section::{DECK, Front};
use glam::DVec3;
use thrum_cloud_model::AirMotion;
use thrum_water::{foam, interaction};
use thrum_water_model::{Field, Map};

pub(crate) struct Launch {
    front: Front,
    response: radiation::Response,
    entry: [interaction::Entry; 2],
    craft: CraftAndFloats,
    field: Field,
    waves: interaction::Mailbox,
    foam: foam::Input,
}

fn course(id: u32) -> ([f64; 2], f64) {
    if id == 0 {
        ([8.8, 21.], 4.7)
    } else {
        ([14., 29.], 4.5)
    }
}

fn underway(id: u32) -> Body {
    let (release, speed) = course(id);
    let mut launch = Body::new(id, Hull::Craft, release, 0., std::f64::consts::FRAC_PI_2);
    launch.velocity = -speed * DVec3::Z;
    launch
}

fn helm(launch: &Body, paired: bool, seconds: f64) -> DVec3 {
    let (_, speed) = course(launch.id);
    // Steer the lead launch out across the bow of its companion. Apply
    // the command to the motor. The hull still has to make the turn.
    let (axis, remaining) = if paired && launch.id == 0 {
        let q = ((seconds - 1.8) / 3.4).clamp(0., 1.);
        let (x, z) = (q * std::f64::consts::FRAC_PI_2).sin_cos();
        (DVec3::new(x, 0., -z), 56. - launch.position.x)
    } else {
        (-DVec3::Z, launch.position.z + 21.)
    };
    axis * (remaining * 1.1).clamp(0., speed)
}

impl Launch {
    pub(crate) fn new(
        water: &thrum_water::Water,
        field: Field,
        waves: interaction::Mailbox,
        foam: foam::Input,
        paired: bool,
    ) -> (Self, Box<dyn thrum_render::contribution::SceneContribution>) {
        let mut bodies = vec![underway(0)];
        if paired {
            bodies.push(underway(1));
        }
        let (craft, draw) = CraftAndFloats::new(bodies, water.optics_bodies());
        (
            Self {
                front: Front::underway(),
                response: radiation::Response::new(),
                entry: [interaction::Entry::new(0), interaction::Entry::new(1)],
                craft,
                field,
                waves,
                foam,
            },
            draw,
        )
    }

    // The rain samples exactly the same endpoint as the rigid body
    // and its water contacts. The draw interpolates those endpoints.
    pub(crate) fn rain_poses(
        &self,
    ) -> impl Fn() -> [thrum_rain_model::ReceiverMotion; 2] + Send + use<> {
        let fleet = std::sync::Arc::clone(&self.craft.fleet);
        move || {
            let fleet = fleet.lock().expect("launch");
            std::array::from_fn(|i| {
                let b = &fleet.current[i];
                thrum_rain_model::ReceiverMotion {
                    position: b.position.to_array(),
                    rotation: b.rotation.to_array(),
                    velocity: b.velocity.to_array(),
                    angular: b.angular.to_array(),
                }
            })
        }
    }

    // Mount a stabilised camera on the hull. Use the same two simulation
    // endpoints and the same interpolation as the draw contribution.
    pub(crate) fn lookout(&self, quarter: bool) -> impl Fn(f32) -> [f32; 3] + use<> {
        let fleet = std::sync::Arc::clone(&self.craft.fleet);
        move |alpha| {
            let fleet = fleet.lock().expect("launch");
            let i = if quarter { 0 } else { fleet.current.len() - 1 };
            let (last, now) = (&fleet.previous[i], &fleet.current[i]);
            let t = f64::from(alpha);
            let position = last.position.lerp(now.position, t);
            if quarter {
                // Look across the lead boat toward the Sun. Holding that
                // bearing shows both the wet seams and the lee moving as
                // the boat turns. The onboard view looks the other way.
                return (position + DVec3::new(-3.4, 3.4, -2.656))
                    .as_vec3()
                    .to_array();
            }
            let attitude = last.rotation.slerp(now.rotation, t);
            // The bracket is fixed 59 cm above the deck datum.
            let eye = f64::from(DECK) + 0.59;
            let mount = if i == 0 {
                DVec3::new(-1.30, eye, -1.20)
            } else {
                DVec3::new(1.35, eye, 1.08)
            };
            (position + attitude * mount).as_vec3().to_array()
        }
    }

    pub(crate) fn step(&mut self, tick: u64, dt: f64, lake: &Map) -> [Option<AirMotion>; 2] {
        let mut fleet = self.craft.fleet.lock().expect("launch");
        fleet.tick = tick;
        let paired = fleet.current.len() == 2;
        if tick == 0 {
            for body in &mut fleet.current {
                *body = underway(body.id);
            }
        }
        // The last completed endpoint drives every station before either
        // hull moves. Replaying a seek resets both the bodies and the load.
        let mut response = self.response.advance(&fleet.current, dt, tick == 0);
        if tick != 0 {
            for (body, heads) in fleet.current.iter().zip(&mut response) {
                for (i, head) in heads.iter_mut().enumerate() {
                    let p = body.station(i);
                    for entry in &self.entry[..fleet.current.len()] {
                        *head += entry.head([p.x, p.z]);
                    }
                }
            }
        }
        let mut sweeps = [None; 2];
        let mut contacts = [None; 2];
        let seconds = tick as f64 * dt;
        for (i, sweep) in sweeps.iter_mut().enumerate().take(fleet.current.len()) {
            let previous = fleet.current[i];
            fleet.previous[i] = previous;
            let launch = &mut fleet.current[i];
            if tick != 0 {
                launch.propulsion = helm(launch, paired, seconds);
                launch.advance(dt, |station, point| {
                    let xz = [point.x, point.z];
                    let mut surface = lake
                        .surface(&self.field, xz, seconds)
                        .expect("lake crossing");
                    // Add dynamic pressure head to the displaced column.
                    // Damping still uses the incident encounter velocity.
                    surface.sample.height += response[i][station];
                    (surface, lake.bed().height(xz))
                });
            }
            let contact = foam_contact(launch);
            contacts[i] = Some(contact);
            if let Some(sample) = lake.sample(contact.hull.place.map(f64::from)) {
                self.entry[i].post(&self.waves, tick, dt, contact, sample.row.current);
            }
            *sweep = Some(self.front.sweep(&previous, launch));
        }
        let bodies = &fleet.current;
        let planes = [
            radiation::plane(&bodies[0]),
            radiation::plane(bodies.last().expect("launch")),
        ];
        self.waves.post_loads(
            tick,
            bodies.last().map(|b| b.id),
            Vec::new(),
            &planes[..bodies.len()],
        );
        self.foam
            .post_contacts(tick, contacts.into_iter().flatten());
        sweeps
    }
}
