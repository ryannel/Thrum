//! Propagate one zero-mean pulse from the incident swell, switch equations
//! at first contact, and sample the response for a travelling wave train.
use super::{Contact, G, Node, Response, bore::Bore, impact, mesh, potential::Tank};
use crate::WaterError;
use std::f64::consts::{PI, TAU};

/// Solve the finite-depth dispersion relation. k tanh(kh) is monotone.
pub(super) fn wavenumber(omega: f64, depth: f64) -> f64 {
    let target = omega * omega / G;
    let (mut lo, mut hi) = (target, target + 1.0 / depth);
    for _ in 0..50 {
        let k = f64::midpoint(lo, hi);
        if k * (k * depth).tanh() < target {
            lo = k;
        } else {
            hi = k;
        }
    }
    f64::midpoint(lo, hi)
}

pub(super) struct Solve {
    pub(super) entry: f64,
    pub(super) values: Vec<Response>,
    pub(super) impact: Option<(f64, Contact)>,
    pub(super) vent: Vec<[f64; 4]>,
    pub(super) roller: Vec<[f64; 4]>,
}
pub(super) fn integrate(
    floors: &[f64],
    step: f64,
    omega: f64,
    amplitude: f64,
    steps: usize,
) -> Result<Solve, WaterError> {
    // Extend the wet line into an absorbing half wavelength. The rigid
    // end is outside the returned section, so its reflection cannot drive
    // a second breaker in the measured reach.
    let core = floors.len();
    let terminal = floors[core - 1];
    let length = step * core as f64;
    let outgoing = wavenumber(omega, -terminal);
    let depth = -floors[0];

    let dt = TAU / (omega * steps as f64);

    let error = || {
        WaterError::new(
            "surf packet",
            "unresolved or dry free surface in the integration reach",
        )
    };
    if depth <= 0. || amplitude >= 0.5 * depth {
        return Err(error());
    }
    let train = super::train::Train::solve(omega, depth, amplitude, wavenumber(omega, depth))
        .ok_or_else(error)?;
    let k = train.wavenumber();
    let half_wave = PI / k;
    let relax = depth.min(0.5 * length - half_wave).min(0.5 * half_wave);
    let entry = half_wave + relax;
    if relax < step || k * step > 0.25 {
        return Err(error());
    }
    let extension = (1..=core)
        .find(|&m| m as f64 * step * outgoing >= PI)
        .ok_or_else(error)?;
    let n = core + extension.next_multiple_of(3);
    let end = step * n as f64;
    let padding = end - length;
    let mut extended = floors.to_vec();
    extended.resize(n, terminal);
    let floors = &extended;
    let mut top = train.initial(n, step, entry);
    let period = dt * steps as f64;
    let mut travel = super::cycle::Travel::new(&floors[..core], step, entry, omega, dt);
    let mut area = Node::area(&top);
    let bed: Vec<_> = (0..=n)
        .step_by(3)
        .map(|i| {
            let z = f64::midpoint(floors[i.saturating_sub(1)], floors[i.min(n - 1)]);
            Node::new(i as f64 * step, z, 0.0)
        })
        .collect();
    let mut tank = Tank::new(bed, 18);
    let mut bore: Option<Bore> = None;
    let mut emitted = 0;
    let mut until_next = dt;
    let mut collision: Option<(f64, Contact)> = None;
    let mut vent = vec![[0.; 4]; steps];
    let mut roller = Vec::new();
    let mut values: Vec<Response> = Vec::with_capacity((n + 1) * (steps + 1));
    for i in 0..=steps * 4 {
        if i > steps && travel.covered((i - 1) as f64 * dt, period) {
            break;
        }
        if i == steps * 4 {
            return Err(error());
        }
        if let Some(flow) = bore.as_mut() {
            // Account for any full samples emitted on the final
            // material trajectory. Advance only the remaining fraction.
            if emitted > 0 {
                emitted -= 1;
                continue;
            }
            if !flow.advance(std::mem::replace(&mut until_next, dt)) {
                return Err(error());
            }
            // Integrate in fixed horizontal coordinates. These rates
            // deposit bubbles underneath the falling water, not at the
            // material rest coordinate from which the lip was thrown.
            for (sum, v) in vent[(i - 1) % steps].iter_mut().zip(flow.released()) {
                *sum += v;
            }
            roller.resize(values.len(), [0.; 4]);
            roller.extend(flow.roller(core, dt));
            water_motion(&mut values, &flow.profile(), core, step, dt);
            continue;
        }
        let v = tank.solve(&top);
        if !tank.resid.is_finite() || tank.resid > 1.0 || !v.iter().all(|p| p.p.is_finite()) {
            return Err(error());
        }
        for (j, (p, d)) in top[..=core].iter().zip(&v).enumerate() {
            values.push([p.x - j as f64 * step, p.y, d.x, d.y]);
        }
        if let Some((lead, mut hit)) = impact::impact(&top, &v, step, dt) {
            let time = i as f64 * dt + lead;
            let mut remaining = lead;
            while remaining >= dt {
                hit.y += impact::travel(&mut top, &v, dt);
                for (j, (p, d)) in top[..=core].iter().zip(&v).enumerate() {
                    values.push([p.x - j as f64 * step, p.y, d.x, d.y]);
                }
                remaining -= dt;
                emitted += 1;
            }
            until_next = dt - remaining;
            hit.y += impact::travel(&mut top, &v, remaining);
            travel.match_strike(time, hit.x);
            collision = Some((time, hit));
            bore = Some(Bore::project(
                &top,
                &impact::normals(&top, &v),
                floors,
                step,
            ));
            continue;
        }
        let half: Vec<_> = top
            .iter()
            .zip(&v)
            .map(|(&p, &a)| p.add(a, 0.5 * dt))
            .collect();
        let mid = tank.solve(&half);
        if !tank.resid.is_finite() || tank.resid > 1.0 {
            return Err(error());
        }
        for (p, w) in top.iter_mut().zip(mid) {
            *p = p.add(w, dt);
        }
        top = mesh::remesh(&top, 0.28, area);
        let reference = top[n].p;
        // Integrate a quadratic absorber over one transit for 60 dB.
        let rate = 3.0 * std::f64::consts::LN_10 * 3.0 * omega / outgoing / padding;
        for q in top.iter_mut().rev() {
            if q.x <= length {
                break;
            }
            let r = (q.x - length) / padding;
            let a = (-dt * rate * r * r).exp();
            q.y *= a;
            q.p = reference + (q.p - reference) * a;
        }
        area = Node::area(&top);
    }
    let values = travel.period(&values, steps, |s, t| train.before(s, t, entry));
    if !roller.is_empty() {
        roller = travel.period(&roller, steps, |_, _| [0.; 4]);
    }
    for row in &mut vent {
        let [area, first, second, closure] = *row;
        if area > 0. {
            let centre = first / area;
            let sigma = (second / area - centre * centre)
                .max(step * step / 12.)
                .sqrt();
            *row = [area / dt, centre, sigma, closure / area];
        }
    }
    vent.push(vent[0]);
    Ok(Solve {
        entry,
        vent,
        roller,
        values,
        impact: collision,
    })
}

// The polyline redistributes by arc length. That movement is not the
// water speed. Match its normal velocity while keeping the tangential
// projection of the depth-averaged flow. This remains finite at a fold.
fn water_motion(values: &mut Vec<Response>, profile: &[Node], core: usize, step: f64, dt: f64) {
    let last = values.len() - (core + 1);
    for (j, p) in profile[..=core].iter().enumerate() {
        let rest = j as f64 * step;
        let old = values[last + j];
        let motion = [(p.x - rest - old[0]) / dt, (p.y - old[1]) / dt];
        let tangent = profile[j + 1].add(profile[j.saturating_sub(1)], -1.);
        let scale = (tangent.x * tangent.x + tangent.y * tangent.y).max(1.0e-12);
        let residual = (tangent.x * motion[1] - tangent.y * (motion[0] - p.p)) / scale;
        values.push([
            p.x - rest,
            p.y,
            p.p - tangent.y * residual,
            tangent.x * residual,
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arc_length_motion_does_not_impart_speed() {
        let mut values = vec![[0., 0., 0., 0.], [0., 1., 0., 0.], [0., 2., 0., 0.]];
        let xz = [0., 0.65, 2.1, 3.0].map(|x| Node::new(x, x, 0.));
        water_motion(&mut values, &xz, 2, 1., 0.01);
        for p in &values[3..] {
            assert!(p[2].hypot(p[3]) < 1.0e-12);
        }
    }
}
