//! The visible skin is built from accepted transfers. Each section of a jet
//! follows the velocity at release, retaining its tail after the port dries.
use crate::floating::dock::{
    BARREL_RADIUS, BASE, Dock, FLOOR, HOLE_X, PORT_WIDTH, RAIL, SIDE, Snapshot,
};
use glam::{Vec3, vec3};
use std::f32::consts::{PI, TAU};
use thrum_water::liquid::Vertex;

const G: f32 = 9.81;
const SIDES: usize = 16;

#[derive(Clone, Copy)]
struct Impact {
    point: Vec3,
    energy: f32,
}

fn point(position: Vec3, normal: Vec3, thickness: f32, aeration: f32, curved: f32) -> Vertex {
    Vertex {
        position: position.to_array(),
        material: [position.x, position.z],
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
        out.extend([a[i], a[j], b[i], a[j], b[j], b[i]]);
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

fn section(
    centre: Vec3,
    velocity: Vec3,
    axes: [f32; 2],
    slotted: bool,
    age: f32,
    birth: f32,
    dt: f32,
) -> [Vertex; SIDES] {
    // All three streams have a fixed transverse X axis. This avoids twisting
    // adjacent rings as the tangent turns through the vertical.
    let tangent = velocity.normalize();
    let across = tangent.cross(Vec3::X);
    let churn = (age * 2.5).min(1.0);
    let twist = 2.2 * (birth * 7.0).sin();
    std::array::from_fn(|i| {
        let phase = TAU * i as f32 / SIDES as f32;
        let (s, c) = phase.sin_cos();
        let [a, b] = axes;
        // The freshly torn slot is rounded only at the four corners.
        // Its fourth-power section and the cylindrical outlet both
        // transmit the accepted area as the stream contracts.
        let shape = |v: f32| {
            if slotted {
                v.signum() * v.abs().sqrt()
            } else {
                v
            }
        };
        let (u, w) = (shape(c), shape(s));
        let gradient = |v: f32| if slotted { v * v * v } else { v };
        let n = (b * gradient(u) * Vec3::X + a * gradient(w) * across).normalize_or_zero();
        let lump = 0.052 * (phase * 3.0 + twist).sin()
            + 0.14 * (birth * 49.0 + phase).sin()
            + 0.086 * (birth * 82.0 + phase * 4.0).cos();
        let pos = centre + (u * a * Vec3::X + w * b * across) * (1.0 + lump * (0.2 + churn));
        let air =
            0.015 + churn * (0.038 + 0.28 * (birth * 66.0 + phase * 2.0).sin().max(0.0).powi(3));
        let motion = dt.min(age);
        let mut v = moving(
            point(
                pos,
                (n + tangent * (1.26 * lump)).normalize(),
                b * 2.0,
                air,
                1.0,
            ),
            (velocity + Vec3::Y * (0.5 * G * motion)) * motion,
        );
        // Each streamwise material label is fixed at release. The mesh
        // stretching below the opening therefore stretches its striations.
        v.material = [pos.x, birth * 1.65];
        v
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "local world coordinates and bounded display clock"
)]
fn jet(
    out: &mut Vec<Vertex>,
    dock: &Dock,
    s: Snapshot,
    index: Option<usize>,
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
            None if parcel.supply_m3_s > 0.0 => (
                vec3(-0.15, 1.74, 0.0),
                -Vec3::Y * 7.7,
                parcel.supply_m3_s as f32 / 7.7,
            ),
            Some(i) if dock.boat && parcel.speeds[i] > 0.0 && parcel.areas[i] > 1e-8 => (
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
            Some(0) if !dock.boat && parcel.speeds[0] < 0.0 => (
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
        let flight = if !dock.boat && index.is_some() {
            parcel.landed.map_or(f32::INFINITY, |t| t as f32)
        } else {
            (velocity.y + (velocity.y * velocity.y + 2.0 * G * height).sqrt()) / G
        };
        let elapsed = age.min(flight);
        let speed = velocity - Vec3::Y * (G * elapsed);
        let wave = vec3(
            (birth * 37.0).sin(),
            (birth * 28.0).cos(),
            (birth * 31.0).cos(),
        ) * elapsed
            * 0.023;
        let centre = origin + elapsed * (velocity - Vec3::Y * (0.5 * G * elapsed)) + wave;
        // Continuity contracts the stream as it accelerates.
        let radius = (area * velocity.length() / (PI * speed.length())).sqrt();
        let major = if dock.boat {
            PORT_WIDTH as f32 * 0.5
        } else {
            radius
        };
        let area_factor = if dock.boat { PI / 3.708_149_4 } else { 1.0 };
        let axes = [major, area_factor * radius * radius / major];
        let next = section(centre, speed, axes, dock.boat, elapsed, birth, dt);
        if index.is_some() && age == 0.0 {
            let from = next.map(|mut p| {
                // Extend through the cut to the source water.
                let throat = if dock.boat { 0.098 } else { 0.028 };
                p.position =
                    (Vec3::from_array(p.position) - throat * velocity.normalize()).to_array();
                p
            });
            strip(out, from, next);
        }
        if elapsed > 0.065 && radius > 0.008 {
            let tangent = speed.normalize();
            for j in 0..3 {
                let phase = birth * 157.1 + 2.094_395 * j as f32;
                let (s, c) = phase.sin_cos();
                let radial = c * Vec3::X + s * tangent.cross(Vec3::X);
                let kick = radial * (0.07 + 0.32 * (phase * 1.31).sin().abs());
                let off = c * Vec3::X * axes[0]
                    + s * tangent.cross(Vec3::X) * axes[1]
                    + kick * elapsed * 0.64;
                let bead = radius * (0.05 + 0.12 * (phase * 0.256).cos().max(0.0));
                drop(out, centre + off, speed + kick, bead, 0.25, dt.min(elapsed));
            }
        }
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
                point: if !dock.boat && index.is_some() {
                    centre - wave
                } else {
                    centre.with_y(water)
                },
                energy: (0.44 * speed.length()).clamp(
                    0.52,
                    if dock.boat {
                        1.15
                    } else if index.is_none() {
                        1.68
                    } else {
                        2.32
                    },
                ),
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
            *hit = jet(out, dock, s, Some(i), surface.y, dt);
        }
    } else {
        impacts[0] = jet(out, dock, s, None, BASE as f32 + y, dt);
        if let Some(hit) = jet(out, dock, s, Some(0), s.sea as f32, dt) {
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
    let wave_number = 74.0_f32;
    let rate = (G * wave_number * (wave_number * s.depth as f32).tanh()).sqrt();
    let skin = |x: f32, z: f32, field: [f64; 3], air: f32| {
        let local = vec3(x, y, z);
        let p = pose.transform_point3(local);
        let mut h = field[1] as f32;
        let mut slope = vec3(field[0] as f32, 0.0, field[2] as f32);
        let mut bubbles = air;
        for hit in impacts.into_iter().flatten() {
            let delta = p - hit.point;
            let r = delta.length();
            let strength = hit.energy * (-6.7 * r).exp();
            if !dock.boat {
                let (sine, cosine) = (r * wave_number - t * rate).sin_cos();
                h += 0.008 * sine * strength;
                slope += delta.normalize_or_zero()
                    * (0.008 * (wave_number * cosine - 6.7 * sine) * strength);
            }
            bubbles += strength * (1.0 - smooth(0.03, 0.19, r)) * 0.7;
        }
        let mut v = moving(
            point(
                p + pose.y_axis.truncate() * h,
                pose.transform_vector3((Vec3::Y - slope).normalize()),
                s.depth as f32,
                bubbles,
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
        let ring = |i: usize| -> [Vertex; 56] {
            let radius = BARREL_RADIUS as f32 * i as f32 / 12.0;
            std::array::from_fn(|j| {
                let (sine, cosine) = (TAU * j as f32 / 56.0).sin_cos();
                skin(radius * cosine, radius * sine, [0.0; 3], 0.0)
            })
        };
        let mut a = ring(1);
        for j in 0..56 {
            out.extend([skin(0.0, 0.0, [0.0; 3], 0.0), a[j], a[(j + 1) % 56]]);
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
