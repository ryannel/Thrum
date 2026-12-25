//! Where the plants of a wood stand, how the wind leans them, and which of them a view draws as what.
//!
//! Plants lie in squares of the ground. A square near the eye is gone through plant by plant: each
//! leans in the wind and is drawn as its model, as a card, or as both while one gives way to the
//! other. A square farther off is one run of cards that stand still, so ten thousand far trees cost
//! the processor a few hundred boxes.

use std::ops::Range;
use std::sync::Arc;

use glam::{Vec2, Vec3};
use thrum_render::contribution::ShadowBounds;

/// Metres along a side of a square of plants.
pub(super) const SQUARE: f32 = 32.0;
/// Metres to the eye for each metre of a plant's height past which it does not lean.
const LEANS: f32 = 30.0;
/// Pixels of a picture that a height is measured in, whatever it is drawn at.
const REFERENCE: f32 = 720.0;
/// The share of the height at which a card takes over that it goes on taking over in.
const GIVES_WAY: f32 = 0.72;
/// Seconds after which what swings by itself does so again.
pub(super) const BEAT: f64 = 64.0;

/// Where one plant stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planted {
    /// Its foot.
    pub at: [f32; 3],
    /// The cosine and the sine that it is turned by, to the left about its foot.
    pub turn: [f32; 2],
    /// Its size beside its model's.
    pub scale: f32,
}

/// The air over a wood in one picture.
#[derive(Clone)]
pub struct WoodAir {
    /// The wind in metres a second along x and z, at a point along x and z.
    pub wind: Arc<dyn Fn([f64; 2]) -> [f32; 2] + Send + Sync>,
    /// Seconds of the game, for what swings by itself.
    pub seconds: f64,
}

impl Default for WoodAir {
    fn default() -> Self {
        Self {
            wind: Arc::new(|_| [0.0; 2]),
            seconds: 0.0,
        }
    }
}

impl std::fmt::Debug for WoodAir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WoodAir({} s)", self.seconds)
    }
}

/// How the wind holds one plant.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Lean {
    /// How far its top is from where it stands in still air, in metres along x and z.
    pub(super) top: Vec2,
    /// How hard its branches are shaken, from 0 to 1.
    pub(super) force: f32,
}

/// The lean of a plant so tall in a wind. `own` is a number from 0 to 1 of its own.
///
/// A gust bends it at once and it swings about that, the slower the taller it is.
pub(super) fn lean(wind: Vec2, seconds: f64, tall: f32, own: f32) -> Lean {
    let speed = wind.length();
    if speed < 0.05 {
        return Lean::default();
    }
    let way = wind / speed;
    let press = speed * speed;
    let bent = 0.13 * tall * press / (press + 19.0 * 19.0);
    // As many whole swings in a beat, which a long game ends exactly.
    let swings = (BEAT / f64::from(1.1 + 0.19 * tall)) * f64::from(0.88 + 0.24 * own);
    let turns = |swings: f64, from: f32| {
        #[expect(clippy::cast_possible_truncation, reason = "a part of a turn")]
        let turns = (seconds / BEAT * swings.round() + f64::from(from)).rem_euclid(1.0) as f32;
        (turns * std::f32::consts::TAU).sin()
    };
    let along = bent * (1.0 + 0.24 * turns(swings, own) + 0.1 * turns(1.7 * swings, 3.1 * own));
    let across = bent * 0.17 * turns(0.83 * swings, 5.3 * own);
    Lean {
        top: way * along + way.perp() * across,
        force: speed / (speed + 9.0),
    }
}

/// How high a plant is, how far it reaches and how it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Kind {
    /// Its highest and its lowest point over its foot, and how far it is from its middle line.
    pub(super) top: f32,
    pub(super) low: f32,
    pub(super) reach: f32,
    /// How many pixels of 720 it is high when its card begins to take over.
    pub(super) model_from: f32,
}

impl Kind {
    /// The height in pixels at which a card takes over from so many triangles: where a triangle is
    /// about as small as a pixel, and never where its pictures would be drawn larger than they are.
    pub(super) fn takes_over(triangles: u32) -> f32 {
        #[expect(clippy::cast_precision_loss, reason = "a rough measure")]
        let many = triangles.max(1) as f32;
        (0.9 * many).sqrt().clamp(20.0, 150.0)
    }
}

/// A square of plants.
#[derive(Clone)]
pub(super) struct Square {
    /// Its plants among all, in order.
    pub(super) plants: Range<u32>,
    /// Round all of them, however they lean.
    pub(super) bounds: ShadowBounds,
}

/// The plants of one planting in the order of their squares.
#[derive(Clone)]
pub(super) struct Stand {
    pub(super) plants: Vec<Planted>,
    pub(super) squares: Vec<Square>,
    pub(super) bounds: ShadowBounds,
}

/// Round one plant, with this much room for its lean.
pub(super) fn round(plant: &Planted, kind: &Kind, leans: f32) -> ShadowBounds {
    let [x, y, z] = plant.at;
    let aside = kind.reach * plant.scale + leans;
    ShadowBounds::new(
        [x - aside, y + kind.low * plant.scale - 0.1, z - aside],
        [x + aside, y + kind.top * plant.scale + 0.1, z + aside],
    )
    .expect("a plant stands in the world")
}

/// The most that any plant leans, in metres.
fn farthest_lean(plant: &Planted, kind: &Kind) -> f32 {
    0.18 * kind.top * plant.scale
}

impl Stand {
    /// None where nothing stands.
    pub(super) fn new(places: &[Planted], kind: &Kind) -> Option<Self> {
        let square = |plant: &Planted| {
            #[expect(clippy::cast_possible_truncation, reason = "a world is 65 km across")]
            let [x, z] = [plant.at[0], plant.at[2]].map(|at| (at / SQUARE).floor() as i32);
            // There and back, so that squares beside each other are drawn together.
            (z, if z & 1 == 0 { x } else { -x })
        };
        let mut plants = places.to_vec();
        plants.sort_by_key(square);
        let mut squares: Vec<Square> = Vec::new();
        let mut last = None;
        for (index, plant) in (0..).zip(&plants) {
            let bounds = round(plant, kind, farthest_lean(plant, kind));
            let own = Some(square(plant));
            if own != last {
                last = own;
                squares.push(Square {
                    plants: index..index,
                    bounds,
                });
            }
            if let Some(square) = squares.last_mut() {
                square.plants.end = index + 1;
                square.bounds = square.bounds.union(bounds);
            }
        }
        let all = squares.iter().map(|square| square.bounds);
        let bounds = all.reduce(ShadowBounds::union)?;
        Some(Self {
            plants,
            squares,
            bounds,
        })
    }
}

/// Where a picture is seen from, and how large it shows things.
#[derive(Clone, Copy, Debug)]
pub(super) struct Eye {
    pub(super) at: Vec3,
    /// How many of [`REFERENCE`] pixels a metre is at a metre from the eye.
    zoom: f32,
}

impl Eye {
    /// `quality` is how large the plants count as they stand there, as a share.
    pub(super) fn new(at: [f32; 3], view: [[f32; 4]; 4], quality: f32) -> Self {
        let up = glam::Mat4::from_cols_array_2d(&view).row(1).truncate();
        Self {
            at: at.into(),
            zoom: 0.5 * REFERENCE * up.length().max(1e-3) * quality,
        }
    }

    /// How far off a square lies: from its nearest point.
    pub(super) fn off(&self, bounds: ShadowBounds) -> f32 {
        let [low, high] = bounds.corners().map(Vec3::from);
        self.at.distance(self.at.clamp(low, high))
    }

    /// The distance at which a plant of a kind, of its own size, is so many pixels high.
    fn away(&self, kind: &Kind, scale: f32, pixels: f32) -> f32 {
        self.zoom * (kind.top - kind.low) * scale / pixels
    }

    fn distance(&self, plant: &Planted, kind: &Kind) -> f32 {
        let middle = f32::midpoint(kind.top, kind.low) * plant.scale;
        self.at.distance(Vec3::from(plant.at) + Vec3::Y * middle)
    }
}

/// Which pixels of a plant its model has, as `[from, to)` of a steady noise. Its card has the rest.
pub(super) fn model_share(eye: &Eye, plant: &Planted, kind: &Kind) -> f32 {
    let pixels = kind.top - kind.low;
    let high = eye.zoom * pixels * plant.scale / eye.distance(plant, kind).max(0.1);
    let (from, to) = (kind.model_from * GIVES_WAY, kind.model_from);
    ((high - from) / (to - from)).clamp(0.0, 1.0)
}

/// How much of its lean a plant shows, which it loses with distance.
pub(super) fn lean_share(eye: &Eye, plant: &Planted, kind: &Kind) -> f32 {
    let far = LEANS * kind.top * plant.scale;
    let share = (eye.distance(plant, kind) / far).clamp(0.7, 1.0);
    (1.0 - share) / 0.3
}

/// Whether some plant of a square may lean, or be drawn as its model.
pub(super) fn is_near(eye: &Eye, square: &Square, kind: &Kind) -> bool {
    // The largest that a plant is beside its model.
    const LARGEST: f32 = 1.5;
    let model = eye.away(kind, LARGEST, kind.model_from * GIVES_WAY);
    eye.off(square.bounds) < model.max(LEANS * LARGEST * kind.top)
}

/// One after another where they follow, so that a pass draws as few runs as there can be.
pub(super) fn add(runs: &mut Vec<Range<u32>>, run: Range<u32>) {
    match runs.last_mut() {
        Some(last) if last.end == run.start => last.end = run.end,
        _ if run.is_empty() => {}
        _ => runs.push(run),
    }
}

/// A plant's own number, from its place.
pub(super) fn number(plant: &Planted) -> u32 {
    let [x, _, z] = plant.at.map(f32::to_bits);
    let mut mixed = x.wrapping_mul(0x9e37_79b1) ^ z.rotate_left(16).wrapping_mul(0x85eb_ca77);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0xc2b2_ae3d);
    mixed ^ (mixed >> 13)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PINE: Kind = Kind {
        top: 10.0,
        low: 0.0,
        reach: 2.0,
        model_from: 60.0,
    };

    fn places() -> Vec<Planted> {
        (0..2_500_u16)
            .map(|index| {
                let [x, z] = [index % 50, index / 50].map(|at| 8.0 * f32::from(at) - 200.0);
                Planted {
                    at: [x, 0.02 * x, z],
                    turn: [1.0, 0.0],
                    scale: 0.8 + 0.4 * f32::from(index % 7) / 6.0,
                }
            })
            .collect()
    }

    fn eye(at: [f32; 3]) -> Eye {
        let view = glam::camera::rh::proj::directx::perspective(1.0, 1.6, 0.1, 4_000.0);
        Eye::new(at, view.to_cols_array_2d(), 1.0)
    }

    #[test]
    fn every_plant_is_in_one_square_and_a_far_square_has_no_model_and_no_lean() {
        let stand = Stand::new(&places(), &PINE).expect("a wood");
        assert_eq!(stand.plants.len(), 2_500);
        let mut next = 0;
        let eye = eye([0.0, 2.0, 0.0]);
        let mut near = 0;
        for square in &stand.squares {
            assert_eq!(square.plants.start, next);
            next = square.plants.end;
            let own = &stand.plants[square.plants.start as usize..next as usize];
            let [low, high] = square.bounds.corners();
            assert!(high[0] - low[0] < SQUARE + 10.0);
            for plant in own {
                let [own_low, own_high] = round(plant, &PINE, 0.0).corners();
                for axis in 0..3 {
                    assert!(own_low[axis] >= low[axis] && own_high[axis] <= high[axis]);
                }
                if is_near(&eye, square, &PINE) {
                    near += 1;
                } else {
                    assert_eq!(model_share(&eye, plant, &PINE), 0.0);
                    assert_eq!(lean_share(&eye, plant, &PINE), 0.0);
                }
            }
        }
        assert_eq!(next, 2_500);
        assert!(near > 100 && near <= 2_500, "{near}");
        assert!(Stand::new(&[], &PINE).is_none());
    }

    #[test]
    fn a_card_takes_over_little_by_little_as_the_eye_goes_away() {
        let plant = Planted {
            at: [0.0; 3],
            turn: [1.0, 0.0],
            scale: 1.0,
        };
        let mut last = 1.0;
        let mut both = 0;
        for step in 1..400_u16 {
            let share = model_share(&eye([0.0, 5.0, 0.5 * f32::from(step)]), &plant, &PINE);
            assert!(share <= last && last - share < 0.05, "{share} after {last}");
            both += usize::from(share > 0.0 && share < 1.0);
            last = share;
        }
        assert!(last <= 0.0 && both > 40, "{both}");
        assert!(Kind::takes_over(100) < 25.0);
        assert!(Kind::takes_over(5_000) > 60.0 && Kind::takes_over(200_000) < 160.0);
    }

    #[test]
    fn a_tree_leans_with_the_wind_and_swings_without_a_jump() {
        assert_eq!(lean(Vec2::ZERO, 3.0, 10.0, 0.4), Lean::default());
        let gale = Vec2::new(18.0, -12.0);
        let mut before = lean(gale, 1e6, 10.0, 0.4).top;
        let (mut least, mut most) = (f32::INFINITY, 0.0_f32);
        for tick in 1..2_000_u16 {
            let held = lean(gale, 1e6 + f64::from(tick) / 60.0, 10.0, 0.4);
            assert!(held.top.distance(before) < 0.03, "a jump at tick {tick}");
            before = held.top;
            least = least.min(held.top.dot(gale.normalize()));
            most = most.max(held.top.length());
            assert!(held.force > 0.6 && held.force < 0.8);
        }
        assert!(least > 0.3 && most < 1.4, "{least} to {most} m");
        assert!(most - least > 0.2);
        assert!(lean(Vec2::new(3.0, 0.0), 5.0, 10.0, 0.4).top.length() < 0.06);
        // The beat ends where it began.
        let [first, second] = [100.0, 100.0 + BEAT].map(|at| lean(gale, at, 14.0, 0.7).top);
        assert!(first.distance(second) < 1e-3);
    }

    #[test]
    fn runs_that_follow_are_drawn_as_one() {
        let mut runs = Vec::new();
        for run in [0..4, 4..9, 9..9, 12..13, 13..20] {
            add(&mut runs, run);
        }
        assert_eq!(runs, [0..9, 12..20]);
    }
}
