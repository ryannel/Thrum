//! Condensation in a lifted moist layer. Sample the horizontal forcing
//! once per column. Both the vertical profile at a point and the packed
//! field follow this surface through the same weather tick.
use super::{Front, smooth};
use crate::{Error, State, field::lattice_random};
use std::sync::Arc;

const SIDE: usize = 96;
const AREA: usize = SIDE * SIDE;
type Pair = [f32; 2];

/// A wedge of cool air below the moving warm air of the column.
/// The leading line at time t satisfies n·xz = offset + speed*t.
/// The cold sector lies ahead of that line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overrun {
    /// Horizontal direction of propagation, unit length.
    pub normal: [f64; 2],
    /// Initial position along that direction in metres.
    pub offset: f64,
    /// Ground-relative advance in metres per second.
    pub speed: f64,
    /// Height gained per horizontal metre over the cold sector.
    pub slope: f64,
    /// Limit of the moist layer, metres above the datum.
    pub ceiling: f64,
    /// Temperature minus dew point in the cooler air underneath, kelvin.
    pub below: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Supply {
    front: Overrun,
    // Periodic, advected perturbations to parcel lift and moisture.
    patches: Arc<[Pair]>,
}

/// Bounds and transport of a deck sampled at the current weather time.
/// The horizontal lattice is fixed to the site. Its material moves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck {
    width: f64,
    travel: [f64; 2],
    evaporation: f64,
    columns: Vec<[f32; 4]>,
}

impl Deck {
    /// Number of columns along each side, including a clear apron.
    pub const SIDE: usize = SIDE;

    /// Width of the site in metres, centred on the horizontal origin.
    pub fn width(&self) -> f64 {
        self.width
    }

    /// Displacement of the air through the site in metres.
    pub fn travel(&self) -> [f64; 2] {
        self.travel
    }

    /// Reciprocal distance to complete evaporation in the lower air, m⁻¹.
    pub fn evaporation(&self) -> f64 {
        self.evaporation
    }

    /// Cloud base, top (metres), peak liquid and rain at base (fractions).
    /// Row major in world X then Z. The samples lie at cell centres.
    pub fn columns(&self) -> &[[f32; 4]] {
        &self.columns
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the bounds check leaves room for both neighbouring columns"
    )]
    pub(super) fn concentrations(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let scale = f64::from(SIDE as u32) / self.width;
        let cell = |v: f64| v * scale + f64::from((SIDE - 1) as u32) * 0.5;
        let (u, v) = (cell(x), cell(z));
        let support = 0.0..f64::from((SIDE - 1) as u32);
        if !support.contains(&u) || !support.contains(&v) {
            return [0.; 3];
        }
        let at = v as usize * SIDE + u as usize;
        let sample = |i: usize| {
            let [base, top, peak, rain] = self.columns[i].map(f64::from);
            if top <= base || y >= top {
                return [0.; 2];
            }
            let t = (y - base) / (top - base);
            let liquid = peak * smooth(5.0 * t) * smooth(4.0 * (1.0 - t));
            let area = (1.0 - (base - y).max(0.0) * self.evaporation).max(0.);
            let falling = rain * area * area.sqrt() * smooth(1.0 - 6.0 * t);
            [liquid, falling]
        };
        let [a, b, c, d] = [at, at + 1, at + SIDE, at + SIDE + 1].map(sample);
        let mix = |i: usize| {
            let top = a[i] + (b[i] - a[i]) * u.fract();
            let bottom = c[i] + (d[i] - c[i]) * u.fract();
            top + (bottom - top) * v.fract()
        };
        [mix(0), 0., mix(1)]
    }
}

// One shared tile. Difference in length scales separates a broad
// moist band from narrower variations in condensation height.
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded, seeded noise tile"
)]
fn patches(seed: u32) -> Arc<[Pair]> {
    let at = |x: usize, z: usize, period: usize, stream: u32| {
        let locate = |i: usize| {
            let span = SIDE / period;
            (
                i / span,
                smooth(f64::from((i % span) as u32) / f64::from(span as u32)),
            )
        };
        let (u, a) = locate(x);
        let (v, b) = locate(z);
        let node = |i, j| {
            lattice_random(
                seed,
                (i % period) as u32,
                (j % period) as u32,
                period as u32,
                stream,
            ) - 0.5
        };
        let row = |j| node(u, j) * (1.0 - a) + node(u + 1, j) * a;
        row(v) * (1.0 - b) + row(v + 1) * b
    };
    (0..AREA)
        .map(|i| {
            [182, 187].map(|stream| {
                let wave = |n| at(i % SIDE, i / SIDE, n, stream);
                (wave(4) + 0.66 * wave(12) + 0.34 * wave(32)) as f32
            })
        })
        .collect()
}

impl Front {
    /// Lift this air over an advancing cold wedge. Requires a stratified
    /// column. The air must move faster than the wedge to keep condensing.
    ///
    /// # Errors
    /// Refuses a cold pool, non-unit direction, slope above 1 in 30,
    /// a ceiling above the cap or unsupported speed, reach or humidity.
    pub fn with_overrun(mut self, front: Overrun) -> Result<Self, Error> {
        let [x, z] = front.normal;
        if !self.cells.is_empty()
            || !(0.999_999..=1.000_001).contains(&x.hypot(z))
            || !(0.0..=50.).contains(&front.speed)
            || !(0.0..=1.0 / 30.0).contains(&front.slope)
            || !(500.0..=self.air.cap).contains(&front.ceiling)
            || !(0.0..=60.).contains(&front.below)
            || !(-1e6..=1e6).contains(&front.offset)
        {
            return Err(Error::Invalid);
        }
        self.deck = Some(Supply {
            front,
            patches: patches(self.seed),
        });
        Ok(self)
    }

    /// True when a lifted layer supplies cloud in place of a convective line.
    pub fn has_deck(&self) -> bool {
        self.deck.is_some()
    }

    pub(super) fn sample_deck(&self, state: &State, deck: &mut Deck) {
        deck.columns.clear();
        let Some(supply) = &self.deck else {
            deck.width = 0.;
            deck.travel = [0.; 2];
            deck.evaporation = 0.;
            return;
        };
        let movement = state.travel();
        let controls = state.parameters();
        let f = supply.front;
        let [nx, nz] = f.normal;
        let relative = nx * controls.wind[0] + nz * controls.wind[1] - f.speed;
        let ascent = f.slope * relative.max(0.);
        let position = f.offset + state.time() * f.speed;
        let base = self.air.base();
        let moisture = smooth(controls.coverage);
        // Ventilated small drops lose squared radius in proportion
        // to the saturation deficit. Use a single representative size
        // with 290 m fall length in completely dry air.
        deck.evaporation = (1.0 - (-0.066 * f.below).exp()) / 290.0;
        deck.width = Supply::WIDTH;
        deck.travel = movement;
        let retention = ascent / (ascent + 0.07);
        let profile = |x: f64, z: f64, [lift, humidity]: [f64; 2]| {
            let rise = (nx * x + nz * z - position).max(0.) * f.slope;
            let floor = (rise + base - 240. * lift - 155. * humidity).max(0.);
            let top = f.ceiling + 185. * lift;
            let depth = (top - floor).max(0.);
            // A dilute column with an effective condensate gradient
            // of 0.18 g/m³ per km. Shed excess condensate as rain once
            // a column supports sustained coalescence.
            let condensate = moisture * retention * depth * 0.00018 * (1.0 + 0.64 * humidity);
            let peak = 0.52 * smooth(condensate / 0.145).sqrt();
            let falling = 0.65 * smooth((condensate - 0.125) / 0.28);
            [floor, top, peak, falling]
        };
        supply.sample(deck, profile);
    }
}

impl Supply {
    const WIDTH: f64 = 96000.0;
    pub(super) fn bounds(&self) -> [[f64; 3]; 2] {
        let w = Self::WIDTH * 0.5;
        [[-w, -420., -w], [w, self.front.ceiling + 450., w]]
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the advected patch wraps into a fixed tile and finite profiles fit f32"
    )]
    fn sample(&self, deck: &mut Deck, model: impl Fn(f64, f64, [f64; 2]) -> [f64; 4]) {
        let side = f64::from(SIDE as u32);
        let step = Self::WIDTH / side;
        let [u, v] = deck.travel.map(|a| (-a / step).rem_euclid(side));
        let coord = |i: usize| (f64::from(i as u32) + 0.5 - side * 0.5) * step;
        let field = &self.patches;
        deck.columns.resize(AREA, [0.; 4]);
        for j in 0..SIDE {
            let z = coord(j);
            let near = ((j + v as usize) % SIDE) * SIDE;
            let far = (near + SIDE) % AREA;
            for i in 0..SIDE {
                // A zero outer ring lets clamped interpolation reach clear air.
                let border = i.min(j).min(SIDE - 1 - i.max(j));
                let a = (i + u as usize) % SIDE;
                let b = (a + 1) % SIDE;
                let noise = std::array::from_fn(|k: usize| {
                    let row = |at: usize| {
                        f64::from(field[at + a][k]) * (1. - u.fract())
                            + f64::from(field[at + b][k]) * u.fract()
                    };
                    row(near) * (1. - v.fract()) + row(far) * v.fract()
                });
                let mut value = model(coord(i), z, noise);
                let fade = smooth(f64::from(border as u32) / 5.);
                value[2] *= fade;
                value[3] *= fade;
                deck.columns[i + SIDE * j] = value.map(|p| p as f32);
            }
        }
    }
}
