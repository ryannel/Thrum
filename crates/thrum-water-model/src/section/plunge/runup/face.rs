//! Spread a compressive jump over a rolling face. The finite volume
//! solution still advances on its fine grid. Its last cycle supplies
//! the height, velocity and release seen by all consumers.
use super::G;

type Sample = [f32; 4];

// Keep the signed, partially flooded shore reconstruction intact.
// A gravity roller also needs a water layer thicker than the two
// capillary interfaces. Stop before the terminal sheet.
pub(super) struct Station {
    bed: f64,
    level: f64,
    speed: f64,
    release: f64,
    film: f64,
}

impl Station {
    pub(super) fn new(bed: f64, relief: f64, sample: [f64; 4]) -> Self {
        let film = (0.5 * relief).max(2. * (crate::CAPILLARY_COEFFICIENT / G).sqrt());
        Self {
            bed,
            level: bed + sample[0],
            speed: sample[1],
            release: sample[3],
            film,
        }
    }
}

// A parcel falling at constant gravity traces y = 1 - t². Its area
// equals a step at t = 2/3. Integrate the difference up to a face x
// in cells from that step. This is the volume crossing the face per
// unit of drop and cell width, zero outside the roller.
fn across(x: f64, width: f64) -> f64 {
    let t = (2. / 3. + x / width).clamp(0., 1.);
    let shape = if x <= 0. {
        t * t * t
    } else {
        (1. - t) * (1. - t) * (2. + t)
    };
    shape * (width / 3.)
}

// Transport liquid, both momenta and the share of release in that
// liquid. Mixing cannot increase kinetic energy. Stop at equal levels
// so gravity can only release energy. Never recruit a dry cell.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the shared phase table stores single precision"
)]
fn carry(old: &[Station], line: &mut [Sample], a: usize, b: usize, wanted: f64) {
    let left = line[a].map(f64::from);
    let right = line[b].map(f64::from);
    let drop = left[0] + old[a].bed - right[0] - old[b].bed;
    let room = (left[0] - old[a].film).min(right[0] - old[b].film);
    let moved = wanted.min(0.5 * drop).min(0.5 * room);
    if moved <= 0. || right[0] <= 0. {
        return;
    }
    line[a][0] = (left[0] - moved) as f32;
    line[b][0] = (right[0] + moved) as f32;
    for k in [1, 2] {
        line[b][k] = (right[k] + (left[k] - right[k]) * (moved / (right[0] + moved))) as f32;
    }
    let release = left[3] * (moved / left[0]);
    line[a][3] = (left[3] - release) as f32;
    line[b][3] = (right[3] + release) as f32;
}

// Pair equal portions of the integrated volume on either side of a
// step. Walk outwards once, keeping the endpoints of the strip fixed.
fn roll(old: &[Station], line: &mut [Sample], edge: usize, width: f64, height: f64) {
    let (mut a, mut b) = (edge, edge + 1);
    let mut carried = across(0., width);
    while a > 0 && b + 1 < line.len() && carried > 0. {
        if f64::from(line[a][0]) <= old[a].film || f64::from(line[b][0]) <= old[b].film {
            break;
        }
        let l = across(-((edge + 1 - a) as f64), width);
        let r = across((b - edge) as f64, width);
        let next = l.max(r);
        carry(old, line, a, b, height * (carried - next));
        carried = next;
        if l >= r {
            a -= 1;
        }
        if r >= l {
            b += 1;
        }
    }
}

pub(super) fn spread(step: f64, old: &[Station], line: &mut [Sample]) {
    let level = |i: usize| old[i].level;
    let falling = |i: usize| {
        let a = &old[i];
        let b = &old[i + 1];
        a.level > a.bed + a.film
            && b.level > b.bed + b.film
            && a.speed > b.speed
            && a.level > b.level
    };
    let mut i = 0;
    while i + 1 < old.len() {
        if !falling(i) {
            i += 1;
            continue;
        }
        let start = i;
        while i + 1 < old.len() && falling(i) {
            i += 1;
        }
        let height = level(start) - level(i);
        // Approximate a developed roller by three wave heights.
        // Weak compressions carry only their fraction of the gravity
        // speed squared. Leave expansion fans and the dry front alone.
        let width = 3. * height / step;
        if width <= 1. || old[start].speed <= 0. {
            continue;
        }
        let closing = old[start].speed - old[i].speed;
        let strength = (closing * closing / (G * height)).min(1.);
        for face in start..i {
            if old[face].release + old[face + 1].release > 0. {
                roll(
                    old,
                    line,
                    face,
                    width,
                    strength * (level(face) - level(face + 1)),
                );
            }
        }
    }
}

// In one gravity fall the faster top catches the returning water.
// Centre the motion by the drop across each vertex. Those are exactly
// the weights of horizontal offsets in the signed area of a polyline.
// Hence the tip can turn over without creating a column of liquid.
#[expect(
    clippy::cast_possible_truncation,
    reason = "single precision like the phase samples"
)]
pub(super) fn turn(step: f64, old: &[Station], line: &[Sample], reach: f64, out: &mut [f32]) {
    let y = |k: usize| old[k].bed + f64::from(line[k][0]);
    let u = |k: usize| f64::from(line[k][1]);
    let drop = |k: usize| 0.5 * (y(k - 1) - y(k + 1));
    let share = |k: usize| {
        // Fade at both shoulders and above the last flooded centres.
        let floor = old[k - 1..=k + 1]
            .iter()
            .map(|p| p.bed + p.film)
            .fold(f64::NEG_INFINITY, f64::max);
        (3. * drop(k) / step)
            .min(1.)
            .min((y(k) - floor) / step)
            .max(0.)
    };
    let mut i = 1;
    while i + 1 < line.len() {
        if drop(i) <= 0. || share(i) <= 0. {
            i += 1;
            continue;
        }
        let start = i;
        let (mut depth, mut weight, mut flow, mut power) = (0., 0., 0., 0.);
        while i + 1 < line.len() && drop(i) > 0. && share(i) > 0. {
            let g = share(i) * drop(i);
            weight += g;
            flow += g * u(i);
            depth += drop(i);
            power += g * f64::from(line[i][3]);
            i += 1;
        }
        let closing = u(start) - u(i - 1);
        if closing <= 0. || power <= 0. || weight <= 0. {
            continue;
        }
        let centre = flow / weight;
        let speed = |k: usize| share(k) * (u(k) - centre);
        let fastest = (start..i).map(|k| speed(k).abs()).fold(0., f64::max);
        if fastest == 0. {
            continue;
        }
        let duration = (2. * depth / G).sqrt() * (closing * closing / (G * depth)).min(1.);
        let time = duration.min(depth.min(reach).min(2. * step) / fastest);
        for (k, offset) in (start..i).zip(&mut out[start..i]) {
            *offset = (time * speed(k)) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(row: &[Sample]) -> Vec<Station> {
        row.iter()
            .map(|q| Station::new(0., 0.02, q.map(f64::from)))
            .collect()
    }

    fn budget(row: &[Sample]) -> [f64; 5] {
        let mut total = [0.; 5];
        for q in row {
            let [h, u, v, p] = q.map(f64::from);
            for (dst, x) in
                total
                    .iter_mut()
                    .zip([h, h * u, h * v, p, 0.5 * h * (u * u + v * v + G * h)])
            {
                *dst += x;
            }
        }
        total
    }

    #[test]
    fn closing_flow_rolls_over_without_creating_water_or_momentum() {
        let mut line = [[0.4, -1.7, -0.2, 0.]; 24];
        line[..12].fill([1.2, 1.7, 0.31, 2.4]);
        let old = station(&line);
        let before = budget(&line);
        let dx = 0.25;
        spread(dx, &old, &mut line);
        let after = budget(&line);
        for k in 0..4 {
            assert!(
                (before[k] - after[k]).abs() < 3e-6,
                "{k}: {before:?} to {after:?}"
            );
        }
        assert!(after[4] < before[4]);
        assert!(line[10][0] < 1.2 && line[12][0] > 0.4);
        let mut offset = [0.; 24];
        turn(dx, &old, &line, 1., &mut offset);
        let mut area = 0.;
        let mut reverse = 0.;
        for (i, pair) in line.windows(2).enumerate() {
            let a = dx * i as f64 + f64::from(offset[i]);
            let b = dx * (i + 1) as f64 + f64::from(offset[i + 1]);
            area += (b - a - dx) * f64::midpoint(f64::from(pair[0][0]), f64::from(pair[1][0]));
            reverse += (a - b).max(0.);
        }
        assert!(reverse > 0.02, "{offset:?}");
        assert!(area.abs() < 1e-6, "{area}");
        assert!(offset.iter().all(|q| q.abs() <= 0.5));
    }

    #[test]
    fn no_turn_in_an_expansion_or_across_a_partial_cell() {
        let full = [0.6, 1.5, 0., 1.];
        let back = [0.2, -1.5, 0., 1.];
        let film = [0.003, 0., 0., 0.];
        let dry = [-0.01, 0., 0., 0.];
        for mut line in [
            [back, back, full, full],
            [full, full, film, dry],
            [full, full, dry, back],
        ] {
            let initial = line;
            let old = station(&line);
            spread(0.1, &old, &mut line);
            let mut turns = [0.; 4];
            turn(0.1, &old, &line, 1., &mut turns);
            assert_eq!(initial, line);
            assert_eq!(turns, [0.; 4]);
        }
    }
}
