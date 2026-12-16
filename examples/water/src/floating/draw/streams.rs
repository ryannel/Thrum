//! The visible skin is built from accepted transfers. Each section of a jet
//! follows the velocity at release, retaining its tail after the port dries.
mod tap;
use crate::floating::dock::{BARREL_RADIUS, BASE, Dock, FLOOR, HOLE_X, RAIL, SIDE, Snapshot};
use glam::{Vec3, vec3};
use std::f32::consts::{PI, TAU};
use thrum_water::liquid::Vertex;

const G: f32 = 9.81;
use crate::floating::dock::tap::SIDES;

#[derive(Clone, Copy)]
struct Impact {
    point: Vec3,
    energy: f32,
}

fn point(position: Vec3, normal: Vec3, thickness: f32, aeration: f32, curved: f32) -> Vertex {
    Vertex {
        position: position.to_array(),
        material: [position.x, position.z],
        turbulence: [0.; 2],
        normal: normal.to_array(),
        thickness,
        aeration,
        curved,
        displacement: [0.0; 3],
    }
}

fn strip<const N: usize>(out: &mut Vec<Vertex>, a: [Vertex; N], b: [Vertex; N]) {
    for i in 0..N {
        let j = (i + 1) % N;
        let close = |mut v: Vertex| {
            // Do not interpolate a turn backwards across the wrap.
            if j == 0 && v.turbulence[0] > 0. {
                v.material[0] = TAU;
            }
            v
        };
        let end = close(a[j]);
        out.extend([a[i], end, b[i], end, close(b[j]), b[i]]);
    }
}

fn moving(mut v: Vertex, delta: Vec3) -> Vertex {
    v.displacement = delta.to_array();
    v
}

fn drop(out: &mut Vec<Vertex>, centre: Vec3, velocity: Vec3, radius: f32, air: f32, elapsed: f32) {
    let axis = velocity.normalize_or(Vec3::Y);
    let u = axis.any_orthonormal_vector();
    let v = axis.cross(u);
    let motion = (velocity + Vec3::Y * (0.5 * G * elapsed)) * elapsed;
    let at = |n: Vec3, stretch: f32| {
        moving(
            point(centre + n * radius * stretch, n, radius * 1.6, air, 1.0),
            motion,
        )
    };
    let tip = at(axis, 1.75);
    let tail = at(-axis, 1.75);
    for [a, b] in [[u, v], [v, -u], [-u, -v], [-v, u]] {
        let (a, b) = (at(a, 1.0), at(b, 1.0));
        out.extend([a, b, tip, b, a, tail]);
    }
}

fn splash(out: &mut Vec<Vertex>, hit: Impact, t: f32, dt: f32) {
    let energy = hit.energy;
    let spread = 0.042 + 0.026 * energy;
    // The thin crown turns upward at the impact. Corrugations propagate
    // around its lip and lose height as the incoming speed falls.
    let crown = |ring: f32| -> [Vertex; 40] {
        std::array::from_fn(|i| {
            let angle = i as f32 * TAU / 40.0;
            let (s, c) = angle.sin_cos();
            let radial = vec3(s, 0.0, c);
            let edge = (0.5 + 0.5 * (angle * 7.0 - t * 16.0).sin())
                * (0.5 + 0.5 * (angle * 13.0 + t * 11.0).sin());
            let displacement = spread * ring * (1.0 + edge * 0.52);
            let lip = (ring * ring) * (energy * energy / (2.0 * G)) * (0.09 + 0.46 * edge);
            let pos = hit.point + radial * displacement + Vec3::Y * (lip - 0.015);
            let n = (Vec3::Y * (1.0 - ring) + radial * (0.24 - ring)).normalize();
            moving(
                point(pos, n, 0.028, 0.59 + 0.28 * edge, 0.85),
                (radial * 0.67 + Vec3::Y * edge) * energy * dt,
            )
        })
    };
    strip(out, crown(0.05), crown(0.57));
    strip(out, crown(0.57), crown(1.0));
    // A spread of launch speeds gives separate, ballistic arrivals.
    for i in 0..110 {
        let phi = i as f32 * 2.399_963;
        let v = energy * (0.57 + 0.42 * (phi * 12.7).cos());
        let life = 2.0 * v / G;
        let phase = (t / life + phi * 2.71).fract();
        let age = life * phase;
        let radial = vec3(phi.sin(), 0.0, phi.cos());
        let launch = radial * (0.26 + 0.49 * (phi * 2.1).cos().abs()) * v + Vec3::Y * v;
        let centre =
            hit.point + radial * spread * 0.65 + age * (launch - Vec3::Y * (0.5 * G * age));
        let velocity = launch - Vec3::Y * (G * age);
        let radius = (0.0035 + 0.008 * (0.5 + 0.5 * (phi * 15.3).sin()))
            * (1.0 - phase * phase)
            * (0.6 + 0.22 * energy);
        drop(
            out,
            centre,
            velocity,
            radius,
            0.32 + 0.46 * phase,
            dt.min(age),
        );
    }
}

// A section is perpendicular to the actual trajectory, including
// the list of the hull. The same inlet modes drive slots and round
// openings. The centroid remains on the ballistic query.
struct Outflow {
    inlet: crate::floating::dock::tap::Inlet,
    centre: Vec3,
    velocity: Vec3,
    radius: f32,
    age: f32,
    travel: f64,
    slotted: bool,
}

impl Outflow {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "metre offsets and local material labels"
    )]
    fn surface(&self, dt: f32) -> [Vertex; SIDES] {
        let tangent = self.velocity.normalize_or(Vec3::Z);
        let right = (Vec3::X - tangent.x * tangent).normalize_or(Vec3::Y);
        let across = tangent.cross(right);
        let age = f64::from(self.age);
        let local = self
            .inlet
            .section(self.travel, age, f64::from(self.radius), self.slotted);
        let positions = local.map(|[x, y]| self.centre + right * x as f32 + across * y as f32);
        let turbulence = self.inlet.spectrum(age);
        let motion = dt.min(self.age);
        let delta = (self.velocity + Vec3::Y * (0.5 * G * motion)) * motion;
        std::array::from_fn(|i| {
            let turn = positions[(i + 1) % SIDES] - positions[(i + SIDES - 1) % SIDES];
            let outward = (positions[i] - self.centre).normalize_or(right);
            let normal = turn.cross(tangent).normalize_or(outward);
            let thickness = 2. * (positions[i] - self.centre).dot(normal).abs();
            let mut v = moving(point(positions[i], normal, thickness, 0., 1.), delta);
            v.material = [TAU * i as f32 / SIDES as f32, -(self.travel as f32)];
            v.turbulence = turbulence;
            v
        })
    }

    // Only a protrusion that can pay for its new free surface can
    // separate. Spend at most one turnover's transverse energy per
    // unit mass. These drops sample the stream's visual coverage.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded local radius and velocity"
    )]
    fn shedding(&self, out: &mut Vec<Vertex>, ring: &[Vertex; SIDES], dt: f32) {
        let [we, age] = self.inlet.spectrum(f64::from(self.age));
        if age <= 1. || we <= 6. {
            return;
        }
        let rms = self.inlet.rms as f32;
        let length = we * 0.000_072_8 / (rms * rms);
        let speed = rms * (1. - 6. / we).sqrt();
        let elapsed = self.age * (1. - 1. / age);
        for j in 0..3 {
            let strip = &ring[j * SIDES / 3..(j + 1) * SIDES / 3];
            let distance =
                |v: &Vertex| (Vec3::from_array(v.position) - self.centre).length_squared();
            let lead = strip
                .iter()
                .max_by(|a, b| distance(a).total_cmp(&distance(b)))
                .expect("angular sector");
            let n = Vec3::from_array(lead.normal);
            let kick = n * speed;
            let position = Vec3::from_array(lead.position) + kick * elapsed;
            let radius = length;
            drop(
                out,
                position,
                self.velocity + kick,
                radius,
                0.,
                dt.min(elapsed),
            );
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "local world coordinates and bounded display clock"
)]
fn jet(
    out: &mut Vec<Vertex>,
    dock: &Dock,
    s: Snapshot,
    index: usize,
    water: f32,
    dt: f32,
) -> Option<Impact> {
    let t = s.time as f32;
    let mut previous = None;
    let mut last_time = f32::INFINITY;
    for parcel in std::iter::once(&s).chain(dock.history.iter()) {
        let birth = parcel.time as f32;
        if birth > t || birth >= last_time - 0.0001 {
            continue;
        }
        last_time = birth;
        let age = t - birth;
        let (origin, velocity, area) = match index {
            i if dock.boat && parcel.speeds[i] > 0.0 && parcel.areas[i] > 1e-8 => (
                parcel.pose().as_mat4().transform_point3(vec3(
                    HOLE_X[i] as f32,
                    (FLOOR + parcel.port_level(i)) as f32,
                    -0.702,
                )),
                parcel
                    .pose()
                    .as_mat4()
                    .transform_vector3(Vec3::Z * parcel.speeds[i] as f32),
                parcel.areas[i] as f32,
            ),
            0 if !dock.boat && parcel.speeds[0] < 0.0 && parcel.areas[0] > 1e-8 => (
                vec3(
                    0.0,
                    (BASE + parcel.sill) as f32,
                    crate::floating::dock::contact::NOZZLE as f32,
                ),
                -Vec3::Z * parcel.speeds[0] as f32,
                parcel.areas[0] as f32,
            ),
            _ => {
                previous = None;
                continue;
            }
        };
        let height = origin.y - water;
        if height < 0.0 {
            if dock.boat && height > -0.19 {
                return Some(Impact {
                    point: origin.with_y(water) + Vec3::Z * 0.095,
                    energy: (1.0 + height / 0.19) * 0.78 + 0.08,
                });
            }
            return None;
        }
        let flight = if dock.boat {
            (velocity.y + (velocity.y * velocity.y + 2.0 * G * height).sqrt()) / G
        } else {
            parcel.landed.map_or(f32::INFINITY, |t| t as f32)
        };
        let elapsed = age.min(flight);
        let speed = velocity - Vec3::Y * (G * elapsed);
        let centre = origin + elapsed * (velocity - Vec3::Y * (0.5 * G * elapsed));
        // Q = A u is the accepted transfer. Contract only the section
        // area as gravity accelerates the stream.
        let radius = (area * velocity.length() / (PI * speed.length())).sqrt();
        let source = Outflow {
            inlet: crate::floating::dock::tap::Inlet::port(
                parcel.areas[index],
                parcel.speeds[index].abs(),
                dock.boat,
            ),
            centre,
            velocity: speed,
            radius,
            age: elapsed,
            travel: parcel.travel[index],
            slotted: dock.boat,
        };
        let next = source.surface(dt);
        if age == 0.0 {
            let from = next.map(|mut p| {
                // Extend through the cut to the source water.
                let throat = if dock.boat { 0.098 } else { 0.028 };
                p.position =
                    (Vec3::from_array(p.position) - throat * velocity.normalize()).to_array();
                p
            });
            strip(out, from, next);
        }
        source.shedding(out, &next, dt);
        if let Some(old) = previous {
            strip(out, old, next);
        }
        previous = Some(next);
        if age >= flight {
            // A closing tail stops producing impacts once the last parcel lands.
            if age - flight > 0.018 {
                break;
            }
            return Some(Impact {
                point: if dock.boat {
                    centre.with_y(water)
                } else {
                    centre
                },
                energy: (0.44 * speed.length()).clamp(0.52, if dock.boat { 1.15 } else { 2.32 }),
            });
        }
    }
    None
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "dock geometry in local graphics precision"
)]
fn spill(out: &mut Vec<Vertex>, s: Snapshot, dt: f32) {
    const W: usize = 21;
    let pose = s.pose().as_mat4();
    for (i, [x, z, length]) in RAIL.into_iter().enumerate() {
        let x = x as f32;
        let z = z as f32;
        let inward = if i < 6 {
            -z.signum() * Vec3::Z
        } else {
            -x.signum() * Vec3::X
        };
        let axis = if i < 6 { Vec3::X } else { Vec3::Z };
        let origin = pose.transform_point3(vec3(x, SIDE as f32, z));
        let axis = pose.transform_vector3(axis);
        let inward = pose.transform_vector3(inward);
        let profile: [_; W] = std::array::from_fn(|j| {
            let u = j as f64 / (W - 1) as f64;
            let [h, speed, time] = s.spill_at(i, u).map(|a| a as f32);
            let d = ((u - 0.5) * length) as f32;
            (origin + axis * d, h, speed, time)
        });
        if profile.iter().all(|p| p.1 <= 0.0) {
            continue;
        }
        // Vary the reach along the rail. One panel's end is its
        // neighbour's start, even at the last wetted fraction.
        let row = |r: usize| -> [Vertex; W] {
            let f = (r.saturating_sub(1)) as f32 / 8.0;
            std::array::from_fn(|j| {
                let (p, head, speed, fall) = profile[j];
                let age = f * fall;
                let flow = inward * speed - Vec3::Y * (G * age);
                let n = (inward * (G * age) + Vec3::Y * speed).normalize_or(Vec3::Y);
                let breadth = head * speed / flow.length().max(0.001);
                let reach = if r == 0 { 0.0 } else { 0.115 + speed * age };
                let centre = p + inward * reach + Vec3::Y * (head - 0.5 * G * age * age);
                let travel = s.time as f32 - age;
                let d = p.dot(axis);
                // Keep the outside edge continuous with the rail. Limit
                // the corrugation to wavelengths the span can resolve.
                let (a, da) = (9.1 * d + travel * 5.2).sin_cos();
                let (b, db) = (16.3 * d - travel * 8.6 + a).sin_cos();
                let (c, dc) = (31.7 * d + travel * 15.3 + b).sin_cos();
                let ripple = a * 0.49 + b * 0.32 + c * 0.19;
                let slope = da * 4.459
                    + db * (16.3 + 9.1 * da) * 0.32
                    + dc * (31.7 + db * (16.3 + 9.1 * da)) * 0.19;
                let edge = smooth(0.0, 0.06, head);
                let amplitude = breadth.min(0.16) * 0.088 * f;
                let point_on_face =
                    centre + n * (amplitude * ripple) - Vec3::Y * (f.powi(5) * 0.026);
                let normal = (n - axis * (amplitude * slope)).normalize();
                let air = f.powi(4) * (0.31 + 0.27 * ripple) * edge;
                let mut v = moving(point(point_on_face, normal, breadth, air, 0.65), flow * dt);
                v.material = [d, travel * 1.65];
                v
            })
        };
        let mut a = row(0);
        for r in 1..=9 {
            let b = row(r);
            for j in 0..W - 1 {
                if profile[j].1.max(profile[j + 1].1) > 0.0005 {
                    out.extend([a[j], a[j + 1], b[j], b[j], a[j + 1], b[j + 1]]);
                }
            }
            a = b;
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded local presentation geometry"
)]
pub(in crate::floating) fn liquid_mesh(out: &mut Vec<Vertex>, dock: &Dock, alpha: f32, dt: f32) {
    let s = dock.display(alpha);
    if dock.boat && s.submerged() {
        return;
    }
    let t = s.time as f32;
    let pose = s.pose().as_mat4();
    let y = (s.depth + if dock.boat { FLOOR } else { 0.0 }) as f32;
    let mut impacts = [None; 3];
    if dock.boat {
        spill(out, s, dt);
        for (i, hit) in impacts.iter_mut().enumerate() {
            if !s.open(i) {
                continue;
            }
            let point = [HOLE_X[i], -0.60];
            let column = dock
                .slosh
                .as_ref()
                .and_then(|v| v.elevation_m(point))
                .unwrap_or(0.0);
            let surface =
                pose.transform_point3(vec3(point[0] as f32, y + column as f32, point[1] as f32));
            *hit = jet(out, dock, s, i, surface.y, dt);
        }
    } else {
        impacts[0] = tap::fall(out, dock.barrel.as_ref().expect("round tank"), s, dt);
        if let Some(hit) = jet(out, dock, s, 0, s.sea as f32, dt) {
            splash(out, hit, t, dt);
        }
    }
    for hit in impacts.into_iter().flatten() {
        splash(out, hit, t, dt);
    }
    if s.depth < 0.0005 {
        return;
    }
    let prior = dock
        .history
        .iter()
        .find(|p| p.time <= s.time - f64::from(dt));
    let last = if dt > 0.0 {
        prior.copied().unwrap_or(s)
    } else {
        s
    };
    let from = last.pose().as_mat4();
    let dy = (last.depth - s.depth) as f32;
    let skin = |x: f32, z: f32, field: [f64; 3], air: f32| {
        let local = vec3(x, y, z);
        let p = pose.transform_point3(local);
        let h = field[1] as f32;
        let slope = vec3(field[0] as f32, 0.0, field[2] as f32);
        let mut v = moving(
            point(
                p + pose.y_axis.truncate() * h,
                pose.transform_vector3((Vec3::Y - slope).normalize()),
                (s.depth as f32 + h).max(0.),
                air,
                0.0,
            ),
            p - from.transform_point3(local + Vec3::Y * dy),
        );
        v.material = [x, z];
        v
    };
    if let Some(ref waves) = dock.slosh {
        let field = waves.field::<49, 25>(f64::from(alpha));
        let row = |i: usize| -> [Vertex; 25] {
            let x = i as f32 / 48.0 * 3.0 - 1.5;
            std::array::from_fn(|j| {
                skin(
                    x,
                    j as f32 / 24.0 * 1.4 - 0.7,
                    field[i][j],
                    dock.froth.as_ref().map_or(0.0, |f| f.coverage(i, j, alpha)),
                )
            })
        };
        let mut a = row(0);
        for i in 1..=48 {
            let b = row(i);
            for j in 0..24 {
                out.extend([a[j], a[j + 1], b[j], b[j], a[j + 1], b[j + 1]]);
            }
            a = b;
        }
    } else {
        // Below the free surface the cut exposes liquid as well as wood.
        // Keep the side just inside the polygonal stave on both sides
        // of a seam. The cut geometry clips this patch in every view.
        if s.open(0) {
            let r = BARREL_RADIUS as f32 - 0.004;
            let lo = (s.sill as f32 - 0.064).max(0.);
            let hi = (s.sill as f32 + 0.064).min(y);
            if hi > lo {
                let edge = |i: usize, h: f32| {
                    let x = 0.07 * (i as f32 / 4.0 - 1.0);
                    let z = (r * r - x * x).sqrt();
                    let p = pose.transform_point3(vec3(x, h, z));
                    let mut v = point(p, vec3(x / r, 0., z / r), 2. * z, 0., 0.);
                    v.material = [x, h];
                    v
                };
                for i in 0..8 {
                    let a = edge(i, lo);
                    let b = edge(i + 1, lo);
                    let c = edge(i, hi);
                    let d = edge(i + 1, hi);
                    out.extend([a, b, c, c, b, d]);
                }
            }
        }
        let barrel = dock.barrel.as_ref().expect("round tank");
        let field = barrel.waves.field(f64::from(alpha));
        let ring = |i: usize| -> [Vertex; 56] {
            let radius = BARREL_RADIUS as f32 * i as f32 / 12.0;
            std::array::from_fn(|j| {
                let (sine, cosine) = (TAU * j as f32 / 56.0).sin_cos();
                skin(
                    radius * cosine,
                    radius * sine,
                    field[i][j],
                    barrel.film.coverage(i, j, alpha),
                )
            })
        };
        let mut a = ring(1);
        for j in 0..56 {
            out.extend([
                skin(0.0, 0.0, field[0][0], barrel.film.coverage(0, 0, alpha)),
                a[j],
                a[(j + 1) % 56],
            ]);
        }
        for i in 2..=12 {
            let b = ring(i);
            strip(out, a, b);
            a = b;
        }
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
