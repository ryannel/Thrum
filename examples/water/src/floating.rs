//! Game-owned buoyancy, drag, propulsion and rigid-body integration.
pub mod dock;
mod draw;
pub(crate) use draw::{Clearance, Landscape};
mod rain;
pub(crate) use rain::{DeckRain, Setup as RainSetup};
mod scene;
mod section;
mod stone;
pub(crate) use scene::{
    Launch, YardFloat, install_channel_float, install_mirror_craft, install_moored_craft,
    install_river_floats,
};

use glam::{DQuat, DVec2, DVec3};
pub use scene::{
    CraftAndFloats, FloatingScene, OPTICS_COST_CASTER, WakeDemo, WakeView, WhitewaterDemo, build,
    build_optics_arm, build_paired, build_wake, build_wake_paired,
};
use section::load::CRAFT;
use std::time::Duration;
use thrum_sea_model::{LongWaves, Spectrum};
use thrum_water::query::{BodyAnswers, BodyQuery, QueryMailbox, QueryPoint};
use thrum_water_model::{Field, Surface};

const GRAVITY: f64 = 9.80665;
const SAMPLES: usize = 6;
const STATION_WEIGHT: f64 = 1.0 / 6.0;

/// Appearance and waterplane of an example body.
#[derive(Clone, Copy, Debug)]
pub enum Hull {
    /// Small cabin launch.
    Craft,
    /// Painted mooring buoy.
    Float,
}

impl Hull {
    fn mass(self) -> f64 {
        match self {
            Self::Craft => 3600.,
            Self::Float => 75.,
        }
    }

    /// Distance below the hydrostatic station that still has wetted hull area.
    pub fn keel_depth(self) -> f64 {
        match self {
            Self::Craft => f64::from(section::KEEL),
            Self::Float => 0.1,
        }
    }

    fn dimensions(self) -> (f64, f64, f64) {
        match self {
            Self::Craft => (2.6, 0.87, CRAFT.level),
            Self::Float => (0.40, 0.40, 0.33),
        }
    }

    // Each station carries an equal share of the immersed hull. Load
    // and work are normalized by the displaced volume at rest.
    fn head(self) -> f64 {
        match self {
            Self::Craft => CRAFT.head,
            Self::Float => self.dimensions().2,
        }
    }

    fn lift(self, immersion: f64) -> f64 {
        match self {
            Self::Craft => CRAFT.lift(immersion),
            Self::Float => (immersion / self.head()).clamp(0., 3.5),
        }
    }

    fn work(self, immersion: f64) -> f64 {
        match self {
            Self::Craft => CRAFT.work(immersion),
            Self::Float => {
                let h = immersion.max(0.);
                let spring = h.min(3.5 * self.head());
                0.5 * spring.powi(2) / self.head() + 3.5 * (h - spring)
            }
        }
    }

    fn lever(self, index: usize) -> DVec3 {
        let (length, width, _) = self.dimensions();
        let x = [-1.0, 0.0, 1.0][index / 2] * length * 0.78;
        let z = [-1.0, 1.0][index % 2] * width * if index >= 4 { 0.67 } else { 0.86 };
        DVec3::new(x, 0.0, z)
    }
}

/// One rigid body in the example's fixed-step world.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Game identity.
    pub id: u32,
    /// Hull whose waterplane and weight displace water.
    pub hull: Hull,
    /// World-space body datum at the six station origins.
    pub position: DVec3,
    /// Proper rotation from the hull to the world.
    pub rotation: DQuat,
    /// Linear velocity in metres per second.
    pub velocity: DVec3,
    /// World angular velocity in radians per second.
    pub angular: DVec3,
    /// Commanded speed in world x/z. Only a craft has a motor.
    pub propulsion: DVec3,
    /// Most recent vertical water force per kilogram, before ground contact.
    pub water_reaction: f64,
    /// Latest horizontal drag dissipation in watts per kilogram.
    pub drag_power: f64,
    // The governor supplies the force. The aft waterline supplies hub depth.
    propeller: Option<thrum_water::foam::Propeller>,
    // Pair means of the same readings that produced this tick's thrust.
    contact_heads: [f64; 3],
    query_slope_limit: f64,
}

/// Actual positive work supplied to the normalized rigid-body state by water and motor.
#[derive(Default, Debug)]
pub struct Work {
    /// Positive work in joules per kilogram from the moving surface.
    pub water: f64,
    /// Positive work in joules per kilogram from the motor.
    pub motor: f64,
}

/// One observed rigid-body step, measured at the stations used by the force law.
pub struct BodyStep {
    /// End of the fixed step being integrated.
    pub tick: u64,
    /// Game body that took the step.
    pub id: u32,
    /// Mechanical energy before integration at this tick's waterline.
    pub energy: f64,
    /// Positive external work supplied over this step.
    pub work: Work,
    /// Deepest station's immersion, including its remaining wetted keel.
    pub contact: f64,
    /// Mean height of the six station samples.
    pub waterline: f64,
    /// Body origin height plus the equilibrium draft.
    pub heave: f64,
    /// World-up component of the hull's up axis.
    pub up: f64,
    /// Number of the six stations driven by the GPU answer.
    pub gpu_points: u32,
}

impl Body {
    /// Place a body at its hydrostatic draft with zero velocity.
    pub fn new(id: u32, hull: Hull, position: [f64; 2], level: f64, heading: f64) -> Self {
        let (_, _, draft) = hull.dimensions();
        Self {
            id,
            hull,
            position: DVec3::new(position[0], level - draft, position[1]),
            rotation: DQuat::from_rotation_y(heading),
            velocity: DVec3::ZERO,
            angular: DVec3::ZERO,
            propulsion: DVec3::ZERO,
            water_reaction: GRAVITY,
            drag_power: 0.0,
            propeller: None,
            contact_heads: [draft; 3],
            query_slope_limit: f64::INFINITY,
        }
    }

    /// Equilibrium waterline above the station origins, in metres.
    pub fn draft(&self) -> f64 {
        self.hull.dimensions().2
    }

    /// Query columns at the planned point of use, two ticks ahead.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "GPU positions and footprints use presentation precision"
    )]
    pub fn request(&self, tick: u64, step: Duration) -> BodyQuery {
        let dt = 2.0 * step.as_secs_f64();
        let (_, width, _) = self.hull.dimensions();
        BodyQuery {
            id: self.id,
            generation: 0,
            points: (0..SAMPLES)
                .map(|index| {
                    let offset = self.rotation * self.hull.lever(index);
                    let p =
                        self.position + offset + (self.velocity + self.angular.cross(offset)) * dt;
                    QueryPoint {
                        position: [p.x as f32, p.z as f32],
                        radius: (width * 0.32) as f32,
                        use_tick: tick.saturating_add(2),
                    }
                })
                .collect(),
        }
    }

    fn inertia(&self) -> DVec3 {
        let (length, width, draft) = self.hull.dimensions();
        let half_height = match self.hull {
            Hull::Craft => 0.5 * f64::from(section::DECK + section::KEEL),
            Hull::Float => draft,
        };
        DVec3::new(
            width * width + half_height * half_height,
            length * length + width * width,
            length * length + half_height * half_height,
        ) / 3.0
    }

    /// World position of one of the six hydrostatic stations.
    ///
    /// # Panics
    /// Panics if the station is outside zero through five.
    pub fn station(&self, index: usize) -> DVec3 {
        self.position + self.rotation * self.hull.lever(index)
    }

    /// Specific mechanical energy including gravitational, translational,
    /// angular and hydrostatic elastic energy at the supplied waterline.
    pub fn mechanical_energy(&self, mut height: impl FnMut(DVec3) -> f64) -> f64 {
        self.energy_at_stations(|index| height(self.station(index)))
    }

    fn energy_at_stations(&self, mut height: impl FnMut(usize) -> f64) -> f64 {
        let omega = self.rotation.conjugate() * self.angular;
        let hydrostatic: f64 = (0..SAMPLES)
            .map(|i| GRAVITY * STATION_WEIGHT * self.hull.work(height(i) - self.station(i).y))
            .sum();
        GRAVITY * self.position.y
            + self
                .velocity
                .length_squared()
                .midpoint(omega.dot(self.inertia() * omega))
            + hydrostatic
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded scene metres and newtons fit the foam record"
    )]
    fn drive(&self, thrust: DVec3, depth: f64) -> thrum_water::foam::Propeller {
        let force = self.hull.mass() * thrust;
        thrum_water::foam::Propeller {
            thrust: [force.x as f32, force.z as f32],
            depth: depth as f32,
        }
    }

    /// Integrate the body's force and torque from the water supplied by the game.
    /// The sampler returns water at the body point for this tick.
    pub fn advance(
        &mut self,
        dt: f64,
        mut water: impl FnMut(usize, DVec3) -> (Surface, Option<f64>),
    ) -> Work {
        let (length, beam, draft) = self.hull.dimensions();
        let head = self.hull.head();
        let damping = 2.05 * (GRAVITY / head).sqrt() * STATION_WEIGHT;
        let waterline_speed_limit = 2.0 * (GRAVITY * head).sqrt();
        let keel = self.hull.keel_depth();
        let forward = self.rotation * DVec3::X;
        let lateral = self.rotation * DVec3::Z;
        let mut force = -GRAVITY * DVec3::Y;
        let mut torque = DVec3::ZERO;
        let mut buoyancy = 0.0;
        let mut work = Work::default();
        self.water_reaction = 0.0;
        self.drag_power = 0.0;
        self.propeller = None;
        self.contact_heads = [0.; 3];
        for i in 0..SAMPLES {
            let lever = self.rotation * self.hull.lever(i);
            let position = self.position + lever;
            let (surface, bed) = water(i, position);
            let v = self.velocity + self.angular.cross(lever);
            let mut reaction = DVec3::ZERO;
            if surface.wet {
                let immersion = surface.sample.height - position.y;
                self.contact_heads[i / 2] += 0.5 * immersion;
                if immersion > -keel {
                    let flow = DVec3::from_array(surface.sample.velocity);
                    let slope = DVec3::new(surface.sample.slope[0], 0.0, surface.sample.slope[1]);
                    let encounter_rate = surface.sample.height_dt + slope.dot(v);
                    // A driven hull crosses the water plane as well as moving
                    // with the fluid. Damping follows the local waterline's
                    // encounter rate at each of its stations.
                    let waterline_rate = match self.hull {
                        Hull::Craft => {
                            // The wetted keel can follow a descending wave face
                            // faster than a rising crest can drive the hull.
                            // Fade that extra response on slopes above 1:1,
                            // where a steep wake can dominate the local gradient.
                            let wave_face = (2.0 - slope.length()).clamp(0.0, 1.0);
                            let fall_limit = waterline_speed_limit * (1.0 + 2.0 * wave_face);
                            encounter_rate.clamp(-fall_limit, waterline_speed_limit)
                        }
                        Hull::Float => flow.y + 0.31 * slope.dot(v - flow),
                    };
                    // A submerged station has finite displacement and wetted area.
                    // Bound the impulse of a broken-up short crest on a small hull.
                    let fraction = self.hull.lift(immersion);
                    let lift = GRAVITY * STATION_WEIGHT * fraction;
                    buoyancy += lift;
                    // The wetted keel can drag down on a rising hull as long
                    // as the waterline still crosses some of it.
                    let wetted = (1.0 + immersion / keel).clamp(0.0, 1.0);
                    let displacement = fraction.min(1.5);
                    let relative = (flow - v).with_y(0.0);
                    // Water passing under a hull replaces one displaced mass
                    // per transit. Resolve that flux along the hull and across
                    // its beam. Project the velocity deficit onto the water
                    // normal and the resulting impulse back onto vertical.
                    let exchange = match self.hull {
                        Hull::Craft => {
                            let fore = relative.dot(forward) / (2.0 * length);
                            let side = relative.dot(lateral) / (2.0 * beam);
                            let rate = (fore * fore + side * side).sqrt();
                            STATION_WEIGHT * displacement * rate / (1.0 + slope.length_squared())
                        }
                        Hull::Float => 0.0,
                    };
                    let resistance = damping * wetted + exchange;
                    let vertical_drag = resistance * (waterline_rate - v.y);
                    let along = relative.dot(forward.with_y(0.0)) * forward.with_y(0.0);
                    let drag = match self.hull {
                        Hull::Craft => 0.55 * along + 1.8 * (relative - along),
                        Hull::Float => 1.4 * relative,
                    };
                    reaction +=
                        (lift + vertical_drag) * DVec3::Y + drag * (displacement * STATION_WEIGHT);
                    self.drag_power += drag.dot(relative) * displacement * STATION_WEIGHT;
                    work.water += dt
                        * ((lift * encounter_rate).max(0.0)
                            + (resistance * waterline_rate * v.y).max(0.0)
                            + (drag.dot(flow.with_y(0.0)) * displacement * STATION_WEIGHT)
                                .max(0.0));
                }
            }
            self.water_reaction += reaction.y;
            if let Some(ground) = bed.filter(|ground| *ground > position.y) {
                let support = ((ground - position.y) * 160.0 - v.y * 10.0).max(0.0) / 6.0;
                reaction += DVec3::Y * support - v.with_y(0.0) * 2.0;
            }
            force += reaction;
            torque += lever.cross(reaction);
        }
        let inertia = self.inertia();
        if matches!(self.hull, Hull::Craft) {
            // The ballasted hull's centre of buoyancy sits above its centre
            // of mass. The keel also resists roll when the hull is in contact
            // with the water. Both moments disappear when it leaves the water.
            let up = self.rotation * DVec3::Y;
            torque += (CRAFT.buoyancy_height * buoyancy) * up.cross(DVec3::Y);
            let roll_rate = self.angular.dot(forward);
            let support = (buoyancy / GRAVITY).min(1.0);
            torque -= forward * (2.5 * inertia.x * support * roll_rate);

            // The speed governor acts along the shaft. Feed forward the
            // resistance at the currently wetted stations, which varies
            // considerably between the crest and trough of a head sea.
            let (thrust, yaw_torque) = if let Some(shaft) = self.propulsion.try_normalize() {
                let error = (self.propulsion - self.velocity).dot(shaft);
                // A powered launch holds course against the sideways drag of
                // an oblique wave. Damp the heading correction through the
                // turn so that the launch does not overshoot into broadside.
                let course_error = forward.cross(shaft).y;
                let yaw_acceleration = 8.0 * course_error - 4.0 * self.angular.y;
                (
                    shaft * (3.5 * error - force.dot(shaft)).clamp(-16.0, 16.0),
                    inertia.y * yaw_acceleration,
                )
            } else {
                // The zero-speed inspection uses a moored craft, with heave,
                // pitch and roll free and only its horizontal drift held.
                (
                    -(force + 3.5 * self.velocity)
                        .with_y(0.0)
                        .clamp_length_max(16.0),
                    -2.2 * self.angular.y,
                )
            };
            if self.propulsion != DVec3::ZERO {
                let depth = self.contact_heads[0] - 0.25 * draft;
                if depth > 0.0 {
                    self.propeller = Some(self.drive(thrust, depth));
                }
            }
            force += thrust;
            work.motor =
                (thrust.dot(self.velocity) + (yaw_torque * self.angular.y).max(0.0)).max(0.0) * dt;
            torque.y += yaw_torque;
        }
        let inverse = self.rotation.conjugate();
        let omega = inverse * self.angular;
        let body_torque = inverse * torque - omega.cross(inertia * omega);
        self.velocity += force * dt;
        self.angular += self.rotation * (body_torque / inertia) * dt;
        self.position += self.velocity * dt;
        self.rotation = (DQuat::from_scaled_axis(self.angular * dt) * self.rotation).normalize();
        work
    }
}

/// Long-wave fallback through the public CPU map model.
/// # Errors
/// Rejects an invalid wave spectrum or choppiness.
pub fn fallback(spectrum: &Spectrum, choppiness: f64) -> Result<Field, thrum_sea_model::SeaError> {
    let calm = LongWaves::new(Vec::new(), 0.0)?;
    Ok(Field {
        layers: [
            LongWaves::new(spectrum.long.clone(), choppiness)?,
            calm.clone(),
            calm.clone(),
            calm,
        ],
    })
}

/// Use a completed query at the predicted column and account for position error to first order.
pub fn sample_answer(
    answer: Option<&BodyAnswers>,
    index: usize,
    position: DVec3,
) -> Option<(Surface, Option<f64>)> {
    sample_station(answer, index, position, f64::INFINITY)
}

fn sample_station(
    answer: Option<&BodyAnswers>,
    index: usize,
    position: DVec3,
    slope_limit: f64,
) -> Option<(Surface, Option<f64>)> {
    let answer = answer?.points.get(index)?;
    let mut surface = answer.surface;
    let offset = position
        - DVec3::new(
            f64::from(answer.point.position[0]),
            position.y,
            f64::from(answer.point.position[1]),
        );
    if offset.length_squared() > 4.0 {
        return None;
    }
    let [sx, sz] = DVec2::from_array(surface.sample.slope)
        .clamp_length_max(slope_limit)
        .to_array();
    surface.sample.slope = [sx, sz];
    surface.sample.height += sx * offset.x + sz * offset.z;
    let bed = answer.bed.map(f64::from);
    surface.wet = surface.body.is_some() && bed.is_none_or(|bed| surface.sample.height > bed);
    Some((surface, bed))
}

/// Advance every body at the world tick and return the deliveries for diagnostics.
fn advance_fleet(
    bodies: &mut [Body],
    endpoint: thrum_render::extract::SourceTick,
    step: Duration,
    mailbox: &QueryMailbox,
    map: &std::sync::Mutex<thrum_water_model::Map>,
    field: &Field,
    mut observe: Option<&mut (dyn FnMut(BodyStep) + Send + 'static)>,
) -> Vec<BodyAnswers> {
    let dt = step.as_secs_f64();
    let tick = endpoint.tick;
    let answers = if tick == 0 {
        Vec::new()
    } else {
        mailbox.drain(endpoint, step)
    };
    if tick != 0 {
        let map = map.lock().expect("water map");
        for body in bodies.iter_mut() {
            let answer = answers.iter().find(|answer| answer.id == body.id);
            let slope_limit = body.query_slope_limit;
            let mut gpu_points = 0;
            let mut sample = |index, position: DVec3| {
                if let Some(result) = sample_station(answer, index, position, slope_limit) {
                    gpu_points += 1;
                    result
                } else {
                    mailbox.report_unavailable();
                    let p = [position.x, position.z];
                    let sample = map.surface(field, p, tick as f64 * dt).unwrap_or_default();
                    (sample, map.bed().height(p))
                }
            };
            if let Some(observer) = observe.as_deref_mut() {
                let stations: [_; SAMPLES] = std::array::from_fn(|i| sample(i, body.station(i)));
                let energy = body.energy_at_stations(|i| stations[i].0.sample.height);
                let waterline =
                    stations.iter().map(|s| s.0.sample.height).sum::<f64>() * STATION_WEIGHT;
                let contact = stations
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.0.wet)
                    .map(|(i, s)| s.0.sample.height - body.station(i).y + body.hull.keel_depth())
                    .fold(f64::NEG_INFINITY, f64::max);
                let heave = body.position.y + body.draft();
                let up = (body.rotation * DVec3::Y).y;
                let work = body.advance(dt, |i, _| stations[i]);
                observer(BodyStep {
                    tick,
                    id: body.id,
                    energy,
                    work,
                    contact,
                    waterline,
                    heave,
                    up,
                    gpu_points,
                });
            } else {
                body.advance(dt, sample);
            }
        }
    }
    answers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launch_carries_its_mass_at_the_drawn_displacement() {
        let water = Surface {
            wet: true,
            ..Surface::default()
        };
        let mut boat = Body::new(1, Hull::Craft, [0.; 2], 0., 0.);
        // Independent clipped tetrahedra on this shell, with the original
        // keel fan and sheer. The loaded volume is 3.512195 m³.
        assert!((boat.draft() - 0.378_005).abs() < 1e-5);
        assert!((boat.hull.head() - 3.512_195 / 6.612_37).abs() < 0.001);
        assert!(CRAFT.lift(0.52) > 1.27);
        assert!(CRAFT.lift(-0.2) > 0. && CRAFT.lift(-boat.hull.keel_depth()) < 1e-10);
        let dt = 1. / 60.;
        boat.advance(dt, |_, _| (water, None));
        assert!(boat.velocity.length() < 1e-10 && boat.angular.length() < 1e-10);
        // Vertical work must use the same displaced volume, even while
        // the water level is crossing the bottom of the former springs.
        for h in [-0.32, 0., 0.22, 0.64, 1.05] {
            let at = |dy| {
                let mut trial = boat;
                trial.position.y = -h + dy;
                trial.mechanical_energy(|_| 0.)
            };
            let gradient = (at(1e-6) - at(-1e-6)) / 2e-6;
            boat.position.y = -h;
            let mut probe = boat;
            probe.advance(dt, |_, _| (water, None));
            assert!((gradient + probe.water_reaction - GRAVITY).abs() < 1e-6);
        }
    }

    #[test]
    fn one_hull_transit_exchanges_the_loaded_mass() {
        let dt = 1.0 / 60.0;
        let measure = |speed: DVec3, current: DVec3, rise: f64, wet: bool| {
            let mut boat = Body::new(0, Hull::Craft, [0.; 2], 0., 0.);
            boat.velocity = speed + DVec3::Y;
            let mut sea = Surface {
                wet,
                ..Surface::default()
            };
            sea.sample.velocity = current.with_y(rise).to_array();
            sea.sample.height_dt = rise;
            let work = boat.advance(dt, |_, _| (sea, None));
            (boat.water_reaction, work.water)
        };
        // One transit per second in either direction. A co-moving
        // current removes this term, even if the ground speed is high.
        let rest = measure(DVec3::ZERO, DVec3::ZERO, 0., true).0;
        for speed in [5.2 * DVec3::X, -1.74 * DVec3::Z] {
            let load = measure(speed, DVec3::ZERO, 0., true).0;
            assert!((rest - load - 1.0).abs() < 1e-8);
            assert!((measure(speed, speed, 0., true).0 - rest).abs() < 1e-8);
            assert_eq!(measure(speed, DVec3::ZERO, 0., false), (0., 0.));
        }
        let moving = measure(5.2 * DVec3::X, DVec3::ZERO, 0.5, true);
        let still = measure(DVec3::ZERO, DVec3::ZERO, 0.5, true);
        assert!((still.0 - moving.0 - 0.5).abs() < 1e-8);
        assert!(((moving.1 - still.1) / dt - 0.5).abs() < 1e-8);
    }

    #[test]
    fn only_a_driven_submerged_shaft_posts_its_actual_thrust() {
        let water = Surface {
            wet: true,
            ..Surface::default()
        };
        let mut boat = Body::new(1, Hull::Craft, [0.0; 2], 0.0, 0.0);
        let dt = 1.0 / 60.0;
        boat.propulsion = DVec3::X;
        boat.advance(dt, |_, _| (water, None));
        let drive = boat.propeller.expect("a wet start");
        assert!((f64::from(drive.depth) - 0.75 * boat.draft()).abs() < 1e-6);
        let force = boat.hull.mass() * boat.velocity / dt;
        assert!((f64::from(drive.thrust[0]) - force.x).abs() < 1e-4);
        assert!(force.x > 0.0 && drive.thrust[1].abs() < 1e-6);

        // Only the two aft stations miss the water.
        boat.advance(dt, |i, _| {
            (
                Surface {
                    wet: i >= 2,
                    ..water
                },
                None,
            )
        });
        assert!(boat.propeller.is_none());
        // Mooring can apply a force to stop a moving boat.
        boat.propulsion = DVec3::ZERO;
        boat.advance(dt, |_, _| (water, None));
        assert!(boat.propeller.is_none());
    }
}
